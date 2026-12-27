//! Tree and dendrogram series (`DataRenderType::Tree`, #646) through the
//! public renderer API: a tree column's layout drawn as elbow or slanted
//! edges, aligned tips, node markers, collapsed wedges and a circular tree,
//! picked, highlighted and stepped, at 1x and 2x.
//!
//! House pattern (mirrors `genomic_render.rs`): one process-wide device, a
//! renderer per test, and assertions that name the pixel an edge passes
//! through from the tree's own layout (leaf `r` in slot `r`, an internal
//! node at the midpoint of its first and last child), so a wrong parent,
//! depth or slot fails rather than passes.

#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{
    BLUE, GREEN, MAGENTA, RED, col, count, data_to_px, export, is_blue, is_green, is_magenta,
    is_red_soft as is_red, pixel_at, renderer_bgra as renderer, save,
};

use harness::ShowForPick as _;
use renderer::config::{Category, DataSelectionsConfig, PickedDataRef, TickVisibility};
use renderer::data_config::{DataLineStyleConfig, DataRenderType, LineInterpolation};
use renderer::hierarchy::{
    TreeAxis, TreeColors, TreeDepth, TreeNodeSet, TreeNodes, TreeSeries, TreeShape,
};
use renderer::layout::{ChartArea, Rect};
use renderer::{Chart, Config, Renderer, SeriesConfig, TREE_ROOT, TreeSource};
use test_gpu::BlockOn as _;

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;

/// Seven nodes in pre-order: the root (0), A (1) with leaves a1 (2) and
/// a2 (3), B (4) with leaves b1 (5) and b2 (6). Leaves sit in slots 0..3;
/// A at 0.5, B at 2.5, the root at 1.5.
const PARENTS: [u32; 7] = [TREE_ROOT, 0, 1, 1, 0, 4, 4];
/// Each node's distance from the root.
const DISTANCES: [f64; 7] = [0.0, 1.0, 3.0, 2.0, 2.0, 4.0, 3.0];
/// Each node's leaf-axis coordinate under the layout.
const SLOTS: [f64; 7] = [1.5, 0.5, 0.0, 1.0, 2.5, 2.0, 3.0];

fn line(color: renderer::Color, width: f32) -> DataLineStyleConfig {
    DataLineStyleConfig::new()
        .with_line_style(renderer::line::LineStylePreset::Solid)
        .with_line_color(color)
        .with_line_width(width)
        .with_fill(None)
        .with_interpolation(LineInterpolation::Linear)
}

/// A chart with no grid, legend, axes or labels, so the only ink is the
/// tree's: depth 0..5 along x, leaf slots −0.5..3.5 along y.
fn bare_config() -> Config {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    config.legend.visible = false;
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
    for axis in [&mut config.bottom_x, &mut config.left_y] {
        axis.label_style.visible = false;
        axis.line_visible = false;
        axis.tick = TickVisibility::None;
        axis.title_option.visible = false;
    }
    config.bottom_x.min = -0.5;
    config.bottom_x.max = 5.0;
    config.left_y.min = -0.5;
    config.left_y.max = 3.5;
    config
}

fn upload(r: &mut Renderer, parents: &[u32], distances: &[f64]) {
    r.remove_tree("tree").expect("remove tree");
    r.remove_column("distance").expect("remove distance");
    let parents = parents.to_vec();
    r.upsert_tree("tree", &TreeSource { parent: &parents })
        .expect("tree upload");
    r.add_columns(&[(
        "distance",
        &col(distances.to_vec()) as &dyn renderer::ColumnSource,
    )])
    .expect("distance upload");
}

fn tree_series(tree: TreeSeries) -> SeriesConfig {
    let (x, y) = match tree.depth_axis {
        TreeAxis::Y => ("tree", "distance"),
        _ => ("distance", "tree"),
    };
    SeriesConfig::new("tree", x, y, DataRenderType::Tree(tree))
}

fn red_tree() -> TreeSeries {
    TreeSeries::new(line(RED, 3.0))
}

/// The pixel of data point `(depth, slot)` at `scale`.
fn at(chart: &Chart, depth: f64, slot: f64, scale: f32) -> (f64, f64) {
    data_to_px(chart, depth, slot, f64::from(scale))
}

/// Every elbow edge is drawn where the layout puts it, at 1x and 2x: each
/// node's depth leg along its own slot from its parent's depth, and each
/// parent's riser at its depth between its first and last child. Nothing
/// is drawn where no edge runs.
#[test]
fn elbow_edges_run_where_the_layout_puts_them() {
    let mut r = renderer();
    upload(&mut r, &PARENTS, &DISTANCES);
    let chart = Chart::new(bare_config());
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &[tree_series(red_tree())], scale);
        save(&format!("tree-elbow-{scale}x"), &img);
        for v in 1..PARENTS.len() {
            let parent = PARENTS[v] as usize;
            let mid = (DISTANCES[parent] + DISTANCES[v]) * 0.5;
            let p = at(&chart, mid, SLOTS[v], scale);
            assert!(
                is_red(&pixel_at(&img, p)[..]),
                "node {v}'s depth leg at {p:?} ({scale}x)"
            );
        }
        // The risers: the root's at depth 0 from A to B, A's at 1, B's at 2.
        for (depth, from, to) in [(0.0, 0.5, 2.5), (1.0, 0.0, 1.0), (2.0, 2.0, 3.0)] {
            let p = at(&chart, depth, (from + to) * 0.5, scale);
            assert!(
                is_red(&pixel_at(&img, p)[..]),
                "riser at {depth} ({scale}x)"
            );
        }
        // No edge passes here: between a2's tip (2) and b1's slot.
        for (depth, slot) in [(4.0, 1.0), (3.5, 0.5), (0.5, 0.0)] {
            let p = at(&chart, depth, slot, scale);
            assert!(
                !is_red(&pixel_at(&img, p)[..]),
                "ink at ({depth}, {slot}) ({scale}x)"
            );
        }
    }
}

/// A slanted tree joins each node to its parent with one straight edge,
/// not an elbow; aligned tips extend every leaf to the deepest one.
#[test]
fn slanted_edges_and_aligned_tips() {
    let mut r = renderer();
    upload(&mut r, &PARENTS, &DISTANCES);
    let chart = Chart::new(bare_config());
    let slanted = red_tree().with_shape(TreeShape::Slanted);
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &[tree_series(slanted.clone())], scale);
        save(&format!("tree-slanted-{scale}x"), &img);
        // a1's edge from A (1, 0.5) to (3, 0): its midpoint (2, 0.25).
        assert!(is_red(&pixel_at(&img, at(&chart, 2.0, 0.25, scale))[..]));
        // The elbow's corner at A's depth and a1's slot is not drawn.
        assert!(!is_red(&pixel_at(&img, at(&chart, 1.0, 0.0, scale))[..]));
        let aligned = red_tree().with_align_tips(true);
        let img = export(&mut r, &chart, &[tree_series(aligned)], scale);
        save(&format!("tree-aligned-{scale}x"), &img);
        // a2 (tip at 2) and b2 (tip at 3) extend to the deepest tip, 4.
        for (depth, slot) in [(3.5, 1.0), (3.5, 3.0)] {
            assert!(
                is_red(&pixel_at(&img, at(&chart, depth, slot, scale))[..]),
                "aligned tip at ({depth}, {slot}) ({scale}x)"
            );
        }
    }
}

/// A cladogram (`TreeDepth::Topology`) places each node at its edge count
/// with no distance column; markers sit on the chosen nodes.
#[test]
fn a_cladogram_places_nodes_by_edge_count_with_markers() {
    let mut r = renderer();
    upload(&mut r, &PARENTS, &DISTANCES);
    let chart = Chart::new(bare_config());
    let mut series = tree_series(red_tree().with_depth(TreeDepth::Topology).with_nodes(Some(
        TreeNodes::new(TreeNodeSet::Internal, 6.0).with_color(Some(GREEN)),
    )));
    series.x_column = "".into();
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, std::slice::from_ref(&series), scale);
        save(&format!("tree-cladogram-{scale}x"), &img);
        // a1 and b1 are both two edges deep: their legs end at 2.
        assert!(is_red(&pixel_at(&img, at(&chart, 1.5, 0.0, scale))[..]));
        assert!(is_red(&pixel_at(&img, at(&chart, 1.5, 2.0, scale))[..]));
        assert!(!is_red(&pixel_at(&img, at(&chart, 2.5, 0.0, scale))[..]));
        // Internal nodes carry a green marker, leaves none.
        for (depth, slot) in [(0.0, 1.5), (1.0, 0.5), (1.0, 2.5)] {
            assert!(
                is_green(&pixel_at(&img, at(&chart, depth, slot, scale))[..]),
                "marker at ({depth}, {slot}) ({scale}x)"
            );
        }
        assert!(!is_green(&pixel_at(&img, at(&chart, 2.0, 0.0, scale))[..]));
    }
}

/// A collapsed node draws a wedge over its leaf span out to its clade's
/// deepest tip, and none of its descendants' edges.
#[test]
fn a_collapsed_node_draws_a_wedge_in_place_of_its_clade() {
    let mut r = renderer();
    upload(&mut r, &PARENTS, &DISTANCES);
    let chart = Chart::new(bare_config());
    let tree = red_tree()
        .with_collapsed(Some(vec![4u32].into()))
        .with_wedge_color(Some(BLUE));
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &[tree_series(tree.clone())], scale);
        save(&format!("tree-collapsed-{scale}x"), &img);
        // The wedge from B (2, 2.5) to (4, 2..3): its interior near the tip.
        assert!(is_blue(&pixel_at(&img, at(&chart, 3.5, 2.5, scale))[..]));
        // b1's leg (y = 2 from 2 to 4) is outside the wedge before its tip
        // and is not drawn; B's own edge is.
        assert!(!is_red(&pixel_at(&img, at(&chart, 2.6, 2.0, scale))[..]));
        assert!(is_red(&pixel_at(&img, at(&chart, 1.0, 2.5, scale))[..]));
        // A's clade is untouched.
        assert!(is_red(&pixel_at(&img, at(&chart, 2.0, 0.0, scale))[..]));
    }
}

/// Colours by node (#664): each node's edge, dot and collapsed wedge take
/// the colour its code picks from the table, at 1x and 2x. A code past the
/// table, a code that is not a whole number and a node past the code
/// column keep the line colour, and the picked subtree keeps the
/// selection's colour.
#[test]
fn node_colours_paint_each_node_edge_dot_and_wedge() {
    let mut r = renderer();
    upload(&mut r, &PARENTS, &DISTANCES);
    // Root, A's clade green (0), B's clade blue (1), a2 past the table.
    r.add_columns(&[(
        "clade",
        &col(vec![0.0, 0.0, 0.0, 9.0, 1.0, 1.0, 1.0]) as &dyn renderer::ColumnSource,
    )])
    .unwrap();
    let colors = TreeColors::new(vec![GREEN, BLUE], "clade");
    let tree = red_tree()
        .with_node_colors(Some(colors.clone()))
        .with_nodes(Some(TreeNodes::new(TreeNodeSet::Leaves, 6.0)));
    let chart = Chart::new(bare_config());
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &[tree_series(tree.clone())], scale);
        save(&format!("tree-node-colors-{scale}x"), &img);
        let px = |depth, slot| pixel_at(&img, at(&chart, depth, slot, scale));
        // A's leg and a1's leg are green, B's and b1's blue.
        assert!(is_green(&px(0.5, 0.5)[..]), "A ({scale}x)");
        assert!(is_green(&px(2.0, 0.0)[..]), "a1 ({scale}x)");
        assert!(is_blue(&px(1.0, 2.5)[..]), "B ({scale}x)");
        assert!(is_blue(&px(3.0, 2.0)[..]), "b1 ({scale}x)");
        // a2's code is past the table: its leg keeps the line colour.
        assert!(is_red(&px(1.5, 1.0)[..]), "a2 ({scale}x)");
        // The leaves' dots take their node's colour: a1 green at its tip.
        assert!(is_green(&px(3.0, 0.0)[..]), "a1 dot ({scale}x)");
        assert!(is_red(&px(2.0, 1.0)[..]), "a2 dot ({scale}x)");
    }

    // A collapsed B without its own wedge colour fills in B's colour, faded.
    let collapsed = tree.clone().with_collapsed(Some(vec![4u32].into()));
    let img = export(&mut r, &chart, &[tree_series(collapsed)], 1.0);
    save("tree-node-colors-wedge", &img);
    let p = pixel_at(&img, at(&chart, 3.5, 2.5, 1.0));
    // Blue at the default fill alpha over the clear background.
    assert!(
        p[0] < 10 && p[1] < 10 && p[2] > 240 && (54..=74).contains(&p[3]),
        "{p:?}"
    );

    // Codes that are not whole numbers, and a column shorter than the
    // tree, keep the line colour.
    r.remove_column("clade").unwrap();
    r.add_columns(&[(
        "clade",
        &col(vec![0.0, 0.5, 0.0]) as &dyn renderer::ColumnSource,
    )])
    .unwrap();
    let img = export(&mut r, &chart, &[tree_series(tree.clone())], 1.0);
    let px = |depth, slot| pixel_at(&img, at(&chart, depth, slot, 1.0));
    assert!(is_red(&px(0.5, 0.5)[..]), "A, code 0.5");
    assert!(is_green(&px(2.0, 0.0)[..]), "a1, code 0");
    assert!(is_red(&px(1.0, 2.5)[..]), "B, past the column");

    // The picked subtree is drawn in the selection's colour over the
    // node colours.
    let mut config = bare_config();
    config.picked_data = Some(
        DataSelectionsConfig::new()
            .with_refs(vec![PickedDataRef::Point {
                source_id: None,
                series_id: "tree".into(),
                point_index: 1,
            }])
            .with_highlight_color(MAGENTA)
            .with_outline_width_px(3.0),
    );
    let picked = Chart::new(config);
    let img = export(&mut r, &picked, &[tree_series(tree)], 1.0);
    assert!(is_magenta(&pixel_at(&img, at(&picked, 2.0, 0.0, 1.0))[..]));
}

/// Tip leaders (#664) draw every leaf's extension to the deepest tip in
/// their own colour, width and dash, with or without `align_tips`, at 1x
/// and 2x; the edges keep the line's style, and a click on a leader picks
/// its leaf.
#[test]
fn tip_leaders_draw_dashed_in_their_own_style_and_pick_their_leaf() {
    let mut r = renderer();
    upload(&mut r, &PARENTS, &DISTANCES);
    let config = bare_config();
    let chart = Chart::new(config.clone());
    let leader = line(BLUE, 2.0).with_line_style(renderer::line::LineStylePreset::Dash);
    for aligned in [false, true] {
        let tree = red_tree()
            .with_align_tips(aligned)
            .with_tip_leaders(Some(leader.clone()));
        for scale in [1.0f32, 2.0] {
            let img = export(&mut r, &chart, &[tree_series(tree.clone())], scale);
            save(&format!("tree-leaders-{aligned}-{scale}x"), &img);
            // a2's leg (slot 1, depth 1 to 2) keeps the edges' red.
            assert!(is_red(&pixel_at(&img, at(&chart, 1.5, 1.0, scale))[..]));
            // Its leader, depth 2 to 4: blue dashes with gaps, no red.
            let (from, to) = (at(&chart, 2.1, 1.0, scale), at(&chart, 3.9, 1.0, scale));
            let (mut ink, mut gap) = (0, 0);
            let mut x = from.0;
            while x <= to.0 {
                let p = pixel_at(&img, (x, from.1));
                assert!(
                    !is_red(&p[..]),
                    "red on the leader at x {x} ({aligned}, {scale}x)"
                );
                if is_blue(&p[..]) {
                    ink += 1;
                } else {
                    gap += 1;
                }
                x += 1.0;
            }
            assert!(
                ink > 0 && gap > 0,
                "leader dashes {ink} ink, {gap} gap ({aligned}, {scale}x)"
            );
            // b1 is the deepest tip: no leader past it.
            assert!(!is_blue(&pixel_at(&img, at(&chart, 4.5, 2.0, scale))[..]));
        }
    }
    let series = [tree_series(red_tree().with_tip_leaders(Some(leader)))];
    for scale in [1.0f32, 2.0] {
        assert_eq!(
            pick(&mut r, &config, &series, scale, at(&chart, 3.5, 1.0, scale)),
            Some(("tree".into(), 3)),
            "a2's leader at {scale}x"
        );
    }
}

/// The GPU pick at `at` (canvas pixels at `scale`): the series and row hit.
fn pick(
    r: &mut Renderer,
    config: &Config,
    series: &[SeriesConfig],
    scale: f32,
    at: (f64, f64),
) -> Option<(String, usize)> {
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r.register_chart(config.clone(), series.to_vec()).unwrap();
    let request = renderer::GpuPickRequest::new(
        [at.0 as f32, at.1 as f32],
        Rect {
            x: 0,
            y: 0,
            width: (WIDTH as f32 * scale) as u32,
            height: (HEIGHT as f32 * scale) as u32,
        },
        scale,
        6.0,
    );
    let hit = test_gpu::block_on(
        r.shown(id, &request)
            .chart_mut(id)
            .unwrap()
            .pick_data(request)
            .unwrap()
            .resolve(),
    )
    .unwrap();
    r.chart_mut(id).unwrap().remove().unwrap();
    match hit {
        Some(renderer::PickedData::Point {
            series_id,
            point_index,
            ..
        }) => Some((series_id, point_index)),
        None => None,
        Some(other) => panic!("picked {other:?}"),
    }
}

/// A click on an edge picks the node the edge leads to, at 1x and 2x; a
/// click where no edge runs picks nothing.
#[test]
fn an_edge_picks_the_node_it_leads_to() {
    let mut r = renderer();
    upload(&mut r, &PARENTS, &DISTANCES);
    let config = bare_config();
    let chart = Chart::new(config.clone());
    let series = [tree_series(red_tree())];
    for scale in [1.0f32, 2.0] {
        for v in 1..PARENTS.len() {
            let parent = PARENTS[v] as usize;
            let mid = (DISTANCES[parent] + DISTANCES[v]) * 0.5;
            assert_eq!(
                pick(
                    &mut r,
                    &config,
                    &series,
                    scale,
                    at(&chart, mid, SLOTS[v], scale)
                ),
                Some(("tree".into(), v)),
                "node {v} at {scale}x"
            );
        }
        assert_eq!(
            pick(&mut r, &config, &series, scale, at(&chart, 4.5, 1.0, scale)),
            None
        );
    }
}

/// The picked node's subtree is redrawn in the selection's colour, and
/// nothing outside it; stepping the selection moves to the next row.
#[test]
fn the_picked_subtree_is_highlighted_and_steps() {
    let mut r = renderer();
    upload(&mut r, &PARENTS, &DISTANCES);
    let mut config = bare_config();
    config.picked_data = Some(
        DataSelectionsConfig::new()
            .with_refs(vec![PickedDataRef::Point {
                source_id: None,
                series_id: "tree".into(),
                point_index: 4,
            }])
            .with_highlight_color(MAGENTA)
            .with_outline_width_px(3.0),
    );
    let chart = Chart::new(config.clone());
    let series = tree_series(red_tree());
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, std::slice::from_ref(&series), scale);
        save(&format!("tree-picked-{scale}x"), &img);
        // B's edge and its leaves' legs are magenta.
        for (depth, slot) in [(1.0, 2.5), (3.0, 2.0), (2.5, 3.0)] {
            assert!(
                is_magenta(&pixel_at(&img, at(&chart, depth, slot, scale))[..]),
                "subtree at ({depth}, {slot}) ({scale}x)"
            );
        }
        // A's clade is not.
        assert!(!is_magenta(
            &pixel_at(&img, at(&chart, 2.0, 0.0, scale))[..]
        ));
        assert!(is_red(&pixel_at(&img, at(&chart, 2.0, 0.0, scale))[..]));
    }
    // The registered chart steps through the tree column's rows and stops
    // at the last node.
    let id = r.register_chart(config.clone(), vec![series]).unwrap();
    let selected = |r: &Renderer| match r
        .chart(id)
        .unwrap()
        .config()
        .picked_data
        .as_ref()
        .unwrap()
        .refs[0]
    {
        PickedDataRef::Point { point_index, .. } => point_index,
        ref other => panic!("selected {other:?}"),
    };
    assert!(r.chart_mut(id).unwrap().step_selection(1, 0).unwrap());
    assert_eq!(selected(&r), 5);
    assert!(r.chart_mut(id).unwrap().step_selection(1, 0).unwrap());
    assert_eq!(selected(&r), 6);
    assert_eq!(
        r.chart_mut(id).unwrap().step_selection(1, 0).unwrap(),
        false
    );
    assert_eq!(selected(&r), 6);
}

/// The nodes a row set highlights (#651) draw their own pieces in the
/// selection's look: a clade's rows draw exactly the picked subtree, at 1x
/// and 2x; one node draws only its own edge; a row past the tree draws
/// nothing; and a hidden selection layer hides the highlight.
#[test]
fn highlighted_nodes_draw_their_own_edges() {
    let mut r = renderer();
    upload(&mut r, &PARENTS, &DISTANCES);
    let look = DataSelectionsConfig::new()
        .with_highlight_color(MAGENTA)
        .with_outline_width_px(3.0);
    let mut picked = bare_config();
    picked.picked_data = Some(look.clone().with_refs(vec![PickedDataRef::Point {
        source_id: None,
        series_id: "tree".into(),
        point_index: 4,
    }]));
    let mut linked = bare_config();
    linked.picked_data = Some(look.clone());
    let mut hidden = bare_config();
    hidden.picked_data = Some(look.with_visible(false));
    let plain = tree_series(red_tree());
    let mut highlighted = plain.clone();
    highlighted.highlight_rows = Some("sel".into());
    let set = |r: &mut Renderer, rows: &[u32]| {
        r.upsert_row_set("sel", &renderer::RowSetSource { rows: &rows })
            .unwrap();
    };
    for scale in [1.0f32, 2.0] {
        let draw = |r: &mut Renderer, config: &Config, series: &SeriesConfig| {
            export(
                r,
                &Chart::new(config.clone()),
                std::slice::from_ref(series),
                scale,
            )
        };
        // The clade's rows in the picked draw's order (node order), so the
        // overlapping antialiased ends blend in the same order: byte equal
        // on every backend.
        set(&mut r, &[4, 5, 6, 99]);
        let want = draw(&mut r, &picked, &plain);
        let before = draw(&mut r, &bare_config(), &plain);
        let got = draw(&mut r, &linked, &highlighted);
        // The rows come in another order than the subtree's pre-order, so
        // where two legs' anti-aliased ends overlap the blend may round one
        // step apart.
        let worst = got
            .rgba
            .iter()
            .zip(&want.rgba)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap_or(0);
        assert!(
            worst <= 1,
            "{scale}x: the clade's rows draw the picked subtree (a channel {worst} apart)"
        );
        // In another order the same pieces draw: where two pieces' edges
        // overlap, blending them in another order may round a channel
        // differently (WARP does), so the colours agree within 2 / 255 and
        // the covered pixels are the same.
        set(&mut r, &[6, 4, 5, 99]);
        let got = draw(&mut r, &linked, &highlighted);
        for (i, (a, b)) in got.rgba.chunks(4).zip(want.rgba.chunks(4)).enumerate() {
            assert_eq!(
                a[3] == 0,
                b[3] == 0,
                "{scale}x: pixel {i} is covered in either order"
            );
            assert!(
                a.iter().zip(b).all(|(x, y)| x.abs_diff(*y) <= 2),
                "{scale}x: pixel {i} {a:?} vs {b:?} in another order"
            );
        }
        let got = draw(&mut r, &hidden, &highlighted);
        assert!(got.rgba == before.rgba, "{scale}x: a hidden layer hides it");
        set(&mut r, &[5]);
        let img = draw(&mut r, &linked, &highlighted);
        save(&format!("tree-highlighted-node-{scale}x"), &img);
        let chart = Chart::new(linked.clone());
        assert!(
            is_magenta(&pixel_at(&img, at(&chart, 3.0, 2.0, scale))[..]),
            "{scale}x: the node's own leg"
        );
        for (depth, slot) in [(1.0, 2.5), (2.5, 3.0)] {
            assert!(
                is_red(&pixel_at(&img, at(&chart, depth, slot, scale))[..]),
                "{scale}x: ({depth}, {slot}) is not highlighted"
            );
        }
    }
}

/// A circular tree on a polar chart: the leaves round a categorical angle
/// axis, the depth along the radius. It draws at 1x and 2x, and its edges
/// pick their nodes.
#[test]
fn a_circular_tree_draws_on_a_polar_chart() {
    let mut r = renderer();
    upload(&mut r, &PARENTS, &DISTANCES);
    let mut config = bare_config();
    config.bottom_x.categories = Some(
        (0..4)
            .map(|i| Category::new(format!("leaf{i}"), format!("leaf {i}")))
            .collect::<Vec<_>>()
            .into(),
    );
    config.bottom_x.min = 0.0;
    config.bottom_x.max = 4.0;
    config.left_y.min = 0.0;
    config.left_y.max = 4.5;
    config
        .set_polar(Some(renderer::PolarOptions::new().with_interpolation(
            renderer::PolarInterpolation::Arc { pieces: 16 },
        )));
    let chart = Chart::new(config.clone());
    let series = tree_series(red_tree().with_depth_axis(TreeAxis::Y));
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, std::slice::from_ref(&series), scale);
        save(&format!("tree-circular-{scale}x"), &img);
        assert!(count(&img, is_red) > 100, "{scale}x");
    }
}

/// A million-node tree (rule 10): a caterpillar whose spine, half a
/// million nodes deep, has a leaf at every step, drawn with nothing capped.
#[test]
fn a_million_node_tree_draws() {
    let mut r = renderer();
    const SPINE: usize = 500_000;
    let mut parents = Vec::with_capacity(SPINE * 2);
    let mut distances = Vec::with_capacity(SPINE * 2);
    // Spine node k at row 2k, its leaf at row 2k + 1; the spine continues
    // from row 2k to 2k + 2.
    for k in 0..SPINE {
        parents.push(if k == 0 {
            TREE_ROOT
        } else {
            (2 * k - 2) as u32
        });
        distances.push(k as f64);
        parents.push((2 * k) as u32);
        distances.push(k as f64 + 1.0);
    }
    upload(&mut r, &parents, &distances);
    let mut config = bare_config();
    config.bottom_x.min = -1.0;
    config.bottom_x.max = SPINE as f64 + 1.0;
    config.left_y.min = -1.0;
    config.left_y.max = SPINE as f64;
    let chart = Chart::new(config.clone());
    let img = export(&mut r, &chart, &[tree_series(red_tree())], 1.0);
    save("tree-million", &img);
    assert!(count(&img, is_red) > 1000);
}

/// Replacing a registered chart's tree column redraws the new layout: the
/// chart reads the column through the pool, so an upload under the same id
/// invalidates what it drew. Node 6 moves from B to the root, so its leg
/// now starts at depth 0.
#[test]
fn a_replaced_tree_redraws_its_new_layout() {
    use harness::screen_rgba;
    let mut r = renderer();
    upload(&mut r, &PARENTS, &DISTANCES);
    let config = bare_config();
    let chart = Chart::new(config.clone());
    let id = r
        .register_chart(config.clone(), vec![tree_series(red_tree())])
        .unwrap();
    let request = renderer::GpuPickRequest::new(
        [0.0, 0.0],
        Rect {
            x: 0,
            y: 0,
            width: WIDTH,
            height: HEIGHT,
        },
        1.0,
        6.0,
    );
    let moved = at(&chart, 1.0, 3.0, 1.0);
    let before = screen_rgba(&mut r, id, &request);
    assert!(!is_red(&pixel_at(&before, moved)[..]));
    assert!(is_red(&pixel_at(&before, at(&chart, 2.5, 3.0, 1.0))[..]));
    let parents = vec![TREE_ROOT, 0, 1, 1, 0, 4, 0];
    r.upsert_tree("tree", &TreeSource { parent: &parents })
        .unwrap();
    let after = screen_rgba(&mut r, id, &request);
    save("tree-replaced", &after);
    assert!(is_red(&pixel_at(&after, moved)[..]));
    // B keeps one child, so it sits on it: its old riser above slot 2 is
    // gone.
    assert!(!is_red(&pixel_at(&after, at(&chart, 2.0, 2.75, 1.0))[..]));
}

/// A tree on an overlay that links x and one in a subplot draw on their
/// own axes, at 1x and 2x.
#[test]
fn overlays_and_subplots_draw_their_trees() {
    let mut r = renderer();
    upload(&mut r, &PARENTS, &DISTANCES);
    let base = bare_config();
    let mut sub = base.clone();
    sub.chart_area.0.y = HEIGHT;
    let mut overlay = renderer::OverlayLayer::default();
    overlay.y_axis.min = -1.0;
    overlay.y_axis.max = 7.0;
    overlay.series = vec!["ov".into()];
    overlay.link_x = true;
    let mut document = base.clone();
    document.overlays.push(overlay);
    document
        .subplots
        .push(renderer::Subplot::new(sub.clone(), &["sub"]).with_text_scale(Default::default()));
    let tree = |id: &str, color| {
        SeriesConfig::new(
            id,
            "distance",
            "tree",
            DataRenderType::Tree(TreeSeries::new(line(color, 3.0))),
        )
    };
    let series = [tree("tree", RED), tree("ov", BLUE), tree("sub", GREEN)];
    let chart = Chart::new(document.clone());
    let sub_chart = Chart::new(sub);
    for scale in [1.0f32, 2.0] {
        let img = r
            .export_rgba(
                renderer::ExportSource::chart(&chart, &series),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        save(&format!("tree-overlay-subplot-{scale}x"), &img);
        // b1's leg (slot 2, depth 2..4) on each panel. On the overlay, slot
        // 2 of −1..7 is the parent's 1.0, where the base tree has no ink
        // at depth 3.
        assert!(
            is_red(&pixel_at(&img, at(&chart, 3.0, 2.0, scale))[..]),
            "{scale}x"
        );
        assert!(
            is_blue(&pixel_at(&img, at(&chart, 3.0, 1.0, scale))[..]),
            "{scale}x"
        );
        assert!(
            is_green(&pixel_at(&img, at(&sub_chart, 3.0, 2.0, scale))[..]),
            "{scale}x"
        );
    }
}

/// The fit spans the leaf slots `0..leaves - 1` and the depth from 0 to
/// the farthest distance, or to the deepest edge count for a cladogram;
/// with the depth along y the axes swap.
#[test]
fn the_fit_spans_the_leaves_and_the_depth() {
    use renderer::LayerRef;
    let mut r = renderer();
    upload(&mut r, &PARENTS, &DISTANCES);
    let fitted = |r: &Renderer, tree: TreeSeries| {
        let mut chart = Chart::new(bare_config());
        chart
            .auto_fit_layer_union(r, LayerRef::Base, &[tree_series(tree)], 0.0)
            .unwrap();
        let c = chart.config();
        (
            (c.bottom_x.min, c.bottom_x.max),
            (c.left_y.min, c.left_y.max),
        )
    };
    assert_eq!(fitted(&r, red_tree()), ((0.0, 4.0), (0.0, 3.0)));
    assert_eq!(
        fitted(&r, red_tree().with_depth(TreeDepth::Topology)),
        ((0.0, 2.0), (0.0, 3.0))
    );
    assert_eq!(
        fitted(&r, red_tree().with_depth_axis(TreeAxis::Y)),
        ((0.0, 3.0), (0.0, 4.0))
    );
}

/// A registered tree drawn into a larger panel (the host resized it) keeps
/// its edges on the layout's positions in the resized plot.
#[test]
fn a_resized_panel_keeps_the_edges_on_their_positions() {
    use harness::screen_rgba;
    let mut r = renderer();
    upload(&mut r, &PARENTS, &DISTANCES);
    let id = r
        .register_chart(bare_config(), vec![tree_series(red_tree())])
        .unwrap();
    let request = renderer::GpuPickRequest::new(
        [0.0, 0.0],
        Rect {
            x: 0,
            y: 0,
            width: 720,
            height: 480,
        },
        1.0,
        6.0,
    );
    let img = screen_rgba(&mut r, id, &request);
    save("tree-resized", &img);
    let (config, _, _) = r.chart(id).unwrap().display_config();
    let chart = Chart::new(config.into_owned());
    assert_eq!(chart.config().chart_area.0.width, 720);
    for (row, &slot) in SLOTS.iter().enumerate().skip(1) {
        let parent = PARENTS[row] as usize;
        let mid = (DISTANCES[parent] + DISTANCES[row]) / 2.0;
        assert!(
            is_red(&pixel_at(&img, at(&chart, mid, slot, 1.0))[..]),
            "row {row}"
        );
    }
}

/// A picked subtree's outline and a row set's outlines are as wide in
/// logical pixels in a 2x export as at 1x: `picked_data` widths arrive
/// scaled with the config and are not scaled again.
#[test]
fn tree_highlights_keep_their_width_at_2x() {
    let mut r = renderer();
    upload(&mut r, &PARENTS, &DISTANCES);
    harness::check_highlight_scales(
        "tree",
        &mut r,
        &bare_config(),
        &tree_series(red_tree()),
        &[],
        PickedDataRef::Point {
            source_id: None,
            series_id: "tree".into(),
            point_index: 4,
        },
        Some(&[2, 5]),
    );
}

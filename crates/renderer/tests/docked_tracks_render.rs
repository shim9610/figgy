//! Docked tracks (#647) through the public renderer API: tracks drawn by
//! existing series beside a parent's plot line up with its categories at 1x
//! and 2x, follow the parent's plot, stack outward, pick their own marks
//! and export the same bytes twice.
#![cfg(feature = "tracks")]
use test_gpu::BlockOn as _;

#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{BLUE, GREEN, RED, col, flat_style, is_blue, is_green, is_red, pixel};
use test_gpu::shared_device;

use renderer::config::Category;
use renderer::data_config::{BarGroups, CategoryBarDirection, CategoryBarMode};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    CategoryBarSeries, CellRef, Chart, Color, ColumnSource, Config, DataRenderType, DockSide,
    LayerRef, RasterImage, Renderer, RendererDevice, SeriesConfig, Subplot, TrackDock,
};

const WIDTH: u32 = 560;
const HEIGHT: u32 = 360;
/// Rows of the heatmap stand-in, bottom to top.
const ROWS: usize = 5;

fn renderer() -> Renderer {
    let (device, queue) = shared_device();
    let mut r = Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        4 * 1024 * 1024,
    )
    .expect("renderer init");
    r.add_columns(&[
        (
            "row",
            &col((0..ROWS).map(|i| i as f64).collect()) as &dyn ColumnSource,
        ),
        (
            "value",
            &col((0..ROWS).map(|i| 2.0 + i as f64).collect()) as &dyn ColumnSource,
        ),
        (
            "count",
            &col((0..ROWS).map(|i| 1.0 + (i % 3) as f64).collect()) as &dyn ColumnSource,
        ),
    ])
    .unwrap();
    r
}

fn hbars(id: &str, value: &str, color: Color) -> SeriesConfig {
    SeriesConfig::new(
        id,
        value,
        "row",
        DataRenderType::CategoryBars(
            CategoryBarSeries::new(color)
                .with_style(flat_style())
                .with_labels(Default::default())
                .with_label_format(Default::default()),
        ),
    )
}

/// A chart of horizontal bars over `ROWS` categories on `left_y`, values
/// `0..max` across: no grid, legend or title.
fn bar_chart(max: f64) -> Config {
    bar_chart_rows(max, ROWS)
}

/// [`bar_chart`] over `rows` categories.
fn bar_chart_rows(max: f64, rows: usize) -> Config {
    let mut config = renderer::default::default_config();
    config.legend.visible = false;
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
    config.chart_title.visible = false;
    config.left_y.categories = Some(
        (0..rows)
            .map(|i| Category::new(format!("g{i}"), format!("Gene {i}")))
            .collect(),
    );
    config.bottom_x.min = 0.0;
    config.bottom_x.max = max;
    config.set_bar_groups(Some(
        BarGroups::new()
            .with_mode(CategoryBarMode::Grouped)
            .with_direction(CategoryBarDirection::Horizontal)
            .with_group_width(0.95)
            .with_bar_gap(0.0),
    ));
    config
}

/// A track drawing horizontal bars, its own axes reduced to their lines.
fn track(series: &str, side: DockSide, thickness: f32, gap: f32) -> Subplot {
    let mut chart = bar_chart(4.0);
    chart.bottom_x.out_margin = 0.0;
    chart.left_y.out_margin = 0.0;
    chart.right_y.out_margin = 0.0;
    chart.top_x.out_margin = 0.0;
    chart.left_y.label_style.visible = false;
    chart.bottom_x.label_style.visible = false;
    Subplot::docked(chart, CellRef::Parent, side, thickness)
        .with_dock(Some(
            TrackDock::new(CellRef::Parent, side, thickness).with_gap(gap),
        ))
        .with_series(vec![series.into()])
}

/// The parent (red bars) with a green track on its left and two on its
/// right (blue, then green again further out).
fn document() -> (Chart, Vec<SeriesConfig>) {
    let mut config = bar_chart(8.0);
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    config.left_y.out_margin = 110.0;
    config.right_y.out_margin = 120.0;
    config
        .subplots
        .push(track("left", DockSide::Left, 40.0, 0.0));
    config
        .subplots
        .push(track("right", DockSide::Right, 30.0, 6.0));
    config
        .subplots
        .push(track("outer", DockSide::Right, 24.0, 4.0));
    let series = vec![
        hbars("heat", "value", RED),
        hbars("left", "count", GREEN),
        hbars("right", "count", BLUE),
        hbars("outer", "value", GREEN),
    ];
    (Chart::new(config), series)
}

fn bbox(
    img: &RasterImage,
    region: (u32, u32, u32, u32),
    pred: fn(&[u8]) -> bool,
) -> Option<(u32, u32, u32, u32)> {
    let mut found: Option<(u32, u32, u32, u32)> = None;
    for y in region.1..region.3.min(img.height) {
        for x in region.0..region.2.min(img.width) {
            if pred(pixel(img, x, y)) {
                let b = found.get_or_insert((x, y, x, y));
                *b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
            }
        }
    }
    found
}

fn export(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], scale: f32) -> RasterImage {
    r.export_rgba(
        renderer::ExportSource::chart(chart, series),
        renderer::ExportOptions::document(scale),
    )
    .block_on()
    .unwrap()
}

/// Each row's bar in every track spans the same rows as the parent's bar
/// of that row, at 1x and 2x; the tracks sit beside the plot in stacking
/// order, and a second export is byte-equal.
#[test]
fn track_marks_line_up_with_the_parent_rows_at_1x_and_2x() {
    let mut r = renderer();
    let (chart, series) = document();
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &series, scale);
        harness::save_png(&format!("docked_tracks_{scale}x"), &img);
        assert_eq!(img.rgba, export(&mut r, &chart, &series, scale).rgba);
        let mut placed = chart.config().clone();
        placed.place_docked_tracks();
        // Export pixels start at the document's corner.
        let origin = chart.config().document_area();
        assert_eq!(origin, placed.document_area());
        let mut da = placed.data_area().unwrap().0;
        da.x -= origin.x;
        da.y -= origin.y;
        let s = |v: u32| (v as f32 * scale).round() as u32;
        let (x0, x1) = (s(da.x), s(da.x + da.width));
        let row_h = da.height as f32 / ROWS as f32;
        for row in 0..ROWS {
            // Row 0 at the bottom; probe the middle half of the slot.
            let top = da.y as f32 + row_h * (ROWS - 1 - row) as f32;
            let (y0, y1) = (
                ((top + row_h * 0.25) * scale) as u32,
                ((top + row_h * 0.75) * scale) as u32,
            );
            let heat = bbox(&img, (x0, y0, x1, y1), is_red).expect("parent bar");
            let left = bbox(&img, (0, y0, x0, y1), is_green).expect("left track bar");
            let right = bbox(&img, (x1, y0, x1 + s(36), y1), is_blue).expect("right track bar");
            let outer =
                bbox(&img, (x1 + s(36), y0, img.width, y1), is_green).expect("outer track bar");
            // Full rows: every track's bar covers the row as the parent's.
            for (name, b) in [("left", left), ("right", right), ("outer", outer)] {
                assert_eq!((b.1, b.3), (heat.1, heat.3), "{scale}x row {row} {name}");
            }
            // The left track ends at the plot; the right ones start past
            // their gaps, the outer past the first.
            assert!(left.2 < x0, "{scale}x {left:?} {x0}");
            assert!(left.0 >= x0 - s(40) - 1, "{scale}x {left:?}");
            assert!(
                right.0 >= x1 + s(6) - 1 && right.2 <= x1 + s(36),
                "{scale}x {right:?}"
            );
            assert!(outer.0 >= x1 + s(40) - 1, "{scale}x {outer:?}");
        }
    }
}

/// Moving the parent's plot carries the tracks: a registered chart whose
/// plot is dragged redraws its tracks on the new plot, and the pick finds a
/// track's bar on the track's layer.
#[test]
fn tracks_follow_the_parent_and_pick_their_own_bars() {
    let mut r = renderer();
    let (chart, series) = document();
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r
        .register_chart(chart.config().clone(), series.clone())
        .unwrap();
    let measure = renderer::CpuTextMeasure::for_style(&chart.config().draw_style);
    let mut moved = r.chart(id).unwrap().config().clone();
    assert_eq!(
        moved.nudge(
            renderer::layout::Element::DataAreaEdge(renderer::layout::Side::Top),
            &measure,
            0.0,
            30.0
        ),
        renderer::layout::NudgeResult::Moved
    );
    r.chart_mut(id).unwrap().set_config(moved.clone()).unwrap();
    let stored = r.chart(id).unwrap().config().clone();
    let da = stored.data_area().unwrap().0;
    let left = stored.subplot_config(0).unwrap().data_area().unwrap().0;
    assert_eq!((left.y, left.height), (da.y, da.height));
    assert_eq!(left.x + left.width, da.x);

    // Pick the left track's bar of the top row on the track's layer.
    r.chart_mut(id)
        .unwrap()
        .set_active_layer(LayerRef::Subplot(0))
        .unwrap();
    let row_h = da.height as f32 / ROWS as f32;
    let at = [left.x as f32 + 2.5, da.y as f32 + row_h * 0.5];
    let request = renderer::GpuPickRequest::new(at, stored.document_area(), 1.0, 0.0);
    harness::show_for_pick(&mut r, id, &request);
    let picked = test_gpu::block_on(
        r.chart_mut(id)
            .unwrap()
            .pick_data(request)
            .unwrap()
            .resolve(),
    )
    .unwrap();
    match picked {
        Some(renderer::PickedData::HistogramBin {
            series_id,
            bin_index: index,
            ..
        }) => {
            assert_eq!(series_id, "left");
            assert_eq!(index, ROWS - 1);
        }
        other => panic!("expected the left track's top bar, got {other:?}"),
    }
}

/// The document's rows drawn in `order` (slot `s` shows category
/// `order[s]`) through the parent's `category_order`, which every linked
/// track shares.
fn ordered_document(order: &[u32]) -> (Chart, Vec<SeriesConfig>) {
    let (chart, series) = document();
    let mut config = chart.config().clone();
    config.left_y.category_order = Some(order.into());
    (Chart::new(config), series)
}

/// The same picture drawn in data order: the categories listed in slot
/// order and each bar's position column holding its category's slot.
fn permuted_document(r: &mut Renderer, order: &[u32]) -> (Chart, Vec<SeriesConfig>) {
    let mut slot = vec![0u32; order.len()];
    for (s, &c) in order.iter().enumerate() {
        slot[c as usize] = s as u32;
    }
    r.upsert_column(
        "row_slot",
        &col((0..ROWS).map(|c| slot[c] as f64).collect()),
    )
    .unwrap();
    let (chart, series) = document();
    let mut config = chart.config().clone();
    let slots = |names: &Option<std::sync::Arc<[Category]>>| {
        let names = names.as_deref().unwrap();
        Some(order.iter().map(|&c| names[c as usize].clone()).collect())
    };
    config.left_y.categories = slots(&config.left_y.categories);
    for subplot in &mut config.subplots {
        subplot.config.left_y.categories = slots(&subplot.config.left_y.categories);
    }
    let series = series
        .into_iter()
        .map(|s| {
            SeriesConfig::new(
                s.series_id.clone(),
                s.x_column.clone(),
                "row_slot",
                s.render_type,
            )
        })
        .collect();
    (Chart::new(config), series)
}

/// A category order on the parent moves its bars and every docked track's
/// bars into the order's slots (#647): the export equals the same document
/// drawn in data order from permuted columns, at 1x and 2x. The parent and
/// its three tracks read one shared order table, and a reorder replaces it
/// without a column upload.
#[test]
fn a_reorder_moves_the_parent_and_track_bars_into_their_slots() {
    let mut r = renderer();
    let order = [3u32, 0, 4, 1, 2];
    let (chart, series) = ordered_document(&order);
    let expected: Vec<RasterImage> = {
        let mut fresh = renderer();
        let (c, s) = permuted_document(&mut fresh, &order);
        [1.0f32, 2.0]
            .iter()
            .map(|&scale| export(&mut fresh, &c, &s, scale))
            .collect()
    };
    for (k, scale) in [1.0f32, 2.0].into_iter().enumerate() {
        let img = export(&mut r, &chart, &series, scale);
        harness::save_png(&format!("docked_tracks_ordered_{scale}x"), &img);
        assert!(
            img.rgba == expected[k].rgba,
            "{scale}x: the ordered export differs from the permuted one"
        );
    }
    assert_eq!(r.pool().order_table_count(), 1, "one table for four panels");
    let row = r.pool().slot("row").unwrap().clone();
    // A reorder: the old order's table goes once nothing holds it, the
    // new one's comes in, and no column moves.
    drop(chart);
    let (reordered, _) = ordered_document(&[4, 3, 2, 1, 0]);
    export(&mut r, &reordered, &series, 1.0);
    assert_eq!(
        r.pool().order_table_count(),
        1,
        "the old table was not freed"
    );
    assert_eq!(r.pool().slot("row").unwrap().offset, row.offset);
}

/// Ten tracks on one ordered axis keep one table (#647, rule 10: no count
/// of tracks), however many draw on it.
#[test]
fn ten_tracks_on_one_order_share_one_table() {
    let mut r = renderer();
    let (chart, mut series) = ordered_document(&[2, 0, 1, 4, 3]);
    let mut config = chart.config().clone();
    config.subplots.clear();
    config.left_y.out_margin = 260.0;
    for k in 0..10 {
        let id = format!("track{k}");
        config.subplots.push(track(&id, DockSide::Left, 20.0, 2.0));
        series.push(hbars(&id, "count", GREEN));
    }
    series.retain(|s| s.series_id == "heat" || s.series_id.starts_with("track"));
    let chart = Chart::new(config);
    let img = export(&mut r, &chart, &series, 1.0);
    harness::save_png("docked_tracks_ten_ordered", &img);
    assert_eq!(r.pool().order_table_count(), 1);
    assert_eq!(r.pool().order_table_values(), ROWS, "one slot per category");
}

/// Rule 10 (#647): a million ordered categories draw as the parent's bars
/// and as a docked strip track (a dense tile matrix one cell wide), both
/// reading one shared table of a million slots.
#[cfg(feature = "tile_matrix")]
#[test]
fn a_million_ordered_rows_draw_as_bars_and_a_strip_track() {
    use renderer::data_config::{PointColorMap, TileGlyph, TileMatrixSeries};
    const N: usize = 1_000_000;
    let (device, queue) = shared_device();
    let mut r = Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        64 * 1024 * 1024,
    )
    .expect("renderer init");
    r.add_columns(&[
        (
            "row",
            &col((0..N).map(|i| i as f64).collect()) as &dyn ColumnSource,
        ),
        (
            "value",
            &col((0..N).map(|i| 1.0 + (i % 7) as f64).collect()) as &dyn ColumnSource,
        ),
        (
            "strip",
            &col((0..N).map(|i| (i % 2) as f64).collect()) as &dyn ColumnSource,
        ),
    ])
    .unwrap();
    let mut config = bar_chart_rows(8.0, N);
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    config.right_y.out_margin = 80.0;
    config.left_y.label_style.visible = false;
    let order: std::sync::Arc<[u32]> = (0..N as u32).rev().collect();
    config.left_y.category_order = Some(order);
    let mut strip = track("strip", DockSide::Right, 30.0, 4.0).config;
    strip.bottom_x.categories = None;
    strip.bottom_x.min = -0.5;
    strip.bottom_x.max = 0.5;
    let mut bar = renderer::default::default_colorbar_options();
    bar.visible = false;
    bar.colormap = renderer::ColorMap::Custom {
        stops: vec![BLUE, GREEN],
    };
    bar.axis.min = 0.0;
    bar.axis.max = 1.0;
    strip.colorbar = Some(bar);
    config.subplots.push(
        Subplot::docked(strip, CellRef::Parent, DockSide::Right, 30.0)
            .with_series(vec!["strip".into()]),
    );
    let series = vec![
        hbars("heat", "value", RED),
        SeriesConfig::new(
            "strip",
            "",
            "",
            DataRenderType::TileMatrix(
                TileMatrixSeries::new(vec![TileGlyph::new("value", RED)])
                    .with_dense_columns(Some(1))
                    .with_color_map(Some(PointColorMap::new("strip"))),
            ),
        ),
    ];
    let chart = Chart::new(config);
    let img = export(&mut r, &chart, &series, 1.0);
    harness::save_png("docked_tracks_million_ordered", &img);
    assert_eq!(r.pool().order_table_count(), 1);
    assert_eq!(r.pool().order_table_values(), N, "one slot per category");
    let mut placed = chart.config().clone();
    placed.place_docked_tracks();
    let da = placed.data_area().unwrap().0;
    let (x1, y0, y1) = (da.x + da.width, da.y, da.y + da.height);
    assert!(
        bbox(&img, (da.x, y0, x1, y1), is_red).is_some(),
        "parent bars"
    );
    let strip_ink = |p: &[u8]| is_blue(p) || is_green(p) || (p[1] > 60 && p[2] > 60 && p[0] < 60);
    assert!(
        bbox(&img, (x1 + 4, y0, x1 + 34, y1), strip_ink).is_some(),
        "strip track cells"
    );
}

/// A dendrogram track on the left of the document, its five leaves in
/// slots `0..5` of the shared row axis: the clustered order's leaves.
#[cfg(feature = "hierarchy")]
fn tree_document(
    r: &mut Renderer,
    order: Option<&[u32]>,
    parents: &[u32],
) -> (Chart, Vec<SeriesConfig>) {
    use renderer::hierarchy::{TreeAxis, TreeSeries};
    let distances: Vec<f64> = parents
        .iter()
        .enumerate()
        .map(|(row, &parent)| match parent {
            renderer::TREE_ROOT => 0.0,
            0 => 1.0 + row as f64 * 0.1,
            _ => 3.0,
        })
        .collect();
    r.upsert_tree(
        "tree",
        &renderer::TreeSource {
            parent: &parents.to_vec(),
        },
    )
    .unwrap();
    r.upsert_column("distance", &col(distances)).unwrap();
    let (chart, mut series) = match order {
        Some(order) => ordered_document(order),
        None => document(),
    };
    let mut config = chart.config().clone();
    config.subplots[0] = track("tree", DockSide::Left, 60.0, 0.0);
    if let Some(order) = order {
        config.left_y.category_order = Some(order.into());
    }
    series[1] = SeriesConfig::new(
        "tree",
        "distance",
        "tree",
        DataRenderType::Tree(
            TreeSeries::new(
                renderer::data_config::DataLineStyleConfig::new()
                    .with_line_style(renderer::line::LineStylePreset::Solid)
                    .with_line_color(BLUE)
                    .with_line_width(3.0)
                    .with_fill(None),
            )
            .with_depth_axis(TreeAxis::X),
        ),
    );
    (Chart::new(config), series)
}

/// A dendrogram docked beside an ordered heatmap keeps leaf `r` in slot `r`
/// (#647): its pixels are the same with and without the order, while the
/// parent's bars move into the order's slots, at 1x and 2x. A tree whose
/// leaf count is not the axis' category count is refused on an ordered
/// axis.
#[cfg(feature = "hierarchy")]
#[test]
fn a_dendrogram_track_keeps_its_leaves_in_the_ordered_slots() {
    use renderer::TREE_ROOT;
    // Root (0); A (1) over leaves 2, 3; B (4) over leaves 5, 6, 7.
    let five = [TREE_ROOT, 0, 1, 1, 0, 4, 4, 4];
    let order = [3u32, 0, 4, 1, 2];
    let mut plain = renderer();
    let (unordered, unordered_series) = tree_document(&mut plain, None, &five);
    let mut r = renderer();
    let (chart, series) = tree_document(&mut r, Some(&order), &five);
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &series, scale);
        harness::save_png(&format!("docked_tracks_ordered_tree_{scale}x"), &img);
        let before = export(&mut plain, &unordered, &unordered_series, scale);
        let s = |v: u32| (v as f32 * scale) as u32;
        let track = (0, 0, s(110), s(HEIGHT));
        let ink = bbox(&img, track, is_blue).expect("the tree draws in its track");
        assert_eq!(
            bbox(&before, track, is_blue),
            Some(ink),
            "{scale}x: the order moved the tree"
        );
        for y in ink.1..=ink.3 {
            for x in ink.0..=ink.2 {
                assert_eq!(
                    is_blue(pixel(&img, x, y)),
                    is_blue(pixel(&before, x, y)),
                    "{scale}x: tree pixel ({x}, {y}) moved"
                );
            }
        }
        let heat = (s(120), 0, s(WIDTH), s(HEIGHT));
        assert_ne!(
            bbox(&img, heat, is_red).map(|b| b.1),
            None,
            "{scale}x: the parent bars draw"
        );
    }
    // Four leaves for five ordered categories.
    let four = [TREE_ROOT, 0, 1, 1, 0, 4, 4];
    let mut short = renderer();
    let (chart, series) = tree_document(&mut short, Some(&order), &four);
    let err = short
        .register_chart(chart.config().clone(), series)
        .err()
        .expect("a short tree is refused");
    assert!(
        err.to_string().contains("4 leaves for 5 categories"),
        "{err}"
    );
}

/// A left track whose own margins reach past the document's left edge,
/// exported from a chart that was never registered (#647): `Chart::new`
/// places it, shifting the document by the overshoot, so the export draws
/// what the placed document draws, and the track's bars stand left of the
/// parent's plot instead of over it in the track's stored frame.
#[test]
fn an_unregistered_export_places_a_track_past_the_left_edge() {
    let mut config = bar_chart(8.0);
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    config.left_y.out_margin = 90.0;
    // The track keeps its default margins: its frame starts left of x = 0.
    let chart = bar_chart(4.0);
    config.subplots.push(
        Subplot::docked(chart, CellRef::Parent, DockSide::Left, 60.0)
            .with_dock(Some(
                TrackDock::new(CellRef::Parent, DockSide::Left, 60.0).with_gap(4.0),
            ))
            .with_series(vec!["left".into()]),
    );
    let series = vec![hbars("heat", "value", RED), hbars("left", "count", GREEN)];
    let mut placed = config.clone();
    placed.place_docked_tracks();
    assert!(
        placed.chart_area.0.x > 0,
        "the track did not reach past the edge"
    );
    let mut r = renderer();
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &Chart::new(config.clone()), &series, scale);
        harness::save_png(&format!("docked_tracks_past_left_{scale}x"), &img);
        let expected = export(&mut r, &Chart::as_given(placed.clone()), &series, scale);
        assert!(
            img.rgba == expected.rgba,
            "{scale}x: the unregistered export differs from the placed document"
        );
        let plot = placed.data_area().unwrap().0;
        let green = bbox(&img, (0, 0, img.width, img.height), is_green).expect("track bars");
        assert!(
            (green.2 as f32) < plot.x as f32 * scale,
            "{scale}x: track bars {green:?} reach into the parent plot at {}",
            plot.x
        );
    }
}

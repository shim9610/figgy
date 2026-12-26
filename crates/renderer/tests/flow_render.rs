//! Flow layouts (#678 Sankey, #677 chord): a flow column laid out once at
//! upload, its nodes placed by the node series' layout and its links
//! stacked inside their nodes in row order, at 1x and 2x; links and nodes
//! pick and step as ribbon rows; a column-backed flow draws past any size.
#![cfg(all(feature = "ribbon", not(target_arch = "wasm32")))]

#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{
    BLUE, RED, data_to_px, export, is_blue, is_red_soft as is_red, pixel_at,
    renderer_bgra as renderer, save,
};

use harness::ShowForPick as _;
use renderer::config::{DataSelectionsConfig, PickedDataRef, TickVisibility};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    Chart, ChordLayout, Color, Config, DataRenderType, FlowColor, FlowLayout, FlowNode, FlowPart,
    FlowSource, PolarOptions, Renderer, RibbonSeries, SankeyLayout, SeriesConfig,
};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;
const GREEN: Color = Color::new(0.0, 0.6, 0.0, 1.0);

fn is_green(p: &[u8]) -> bool {
    p[3] > 180 && p[1] > 110 && p[0] < 60 && p[2] < 60
}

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
    config
}

fn upload_flow(r: &mut Renderer, id: &str, links: &[(u32, u32, f64)]) {
    let from: Vec<u32> = links.iter().map(|l| l.0).collect();
    let to: Vec<u32> = links.iter().map(|l| l.1).collect();
    let weight: Vec<f64> = links.iter().map(|l| l.2).collect();
    r.upsert_flow(
        id,
        &FlowSource {
            from: &from,
            to: &to,
            weight: &weight,
        },
    )
    .expect("flow upload");
}

/// Two stages: A (red) and B (green) on the left, C (green) and D (red)
/// on the right; A sends 30 to C and 10 to D, B sends 20 to C.
const SANKEY_LINKS: [(u32, u32, f64); 3] = [(0, 2, 30.0), (0, 3, 10.0), (1, 2, 20.0)];

fn sankey_series(color: FlowColor) -> [SeriesConfig; 2] {
    let nodes = vec![
        FlowNode::new("A", RED),
        FlowNode::new("B", GREEN),
        FlowNode::new("C", GREEN).with_stage(1),
        FlowNode::new("D", RED).with_stage(1),
    ];
    let mut layout = SankeyLayout::new();
    layout.node_width = 0.2;
    layout.gap_fraction = 0.1;
    let mut links = RibbonSeries::flow_links("flow", "nodes", BLUE);
    if let Some(flow) = links.flow.as_mut()
        && let FlowPart::Links { color: c, .. } = &mut flow.part
    {
        *c = color;
    }
    [
        SeriesConfig::of_kind("links", "", "", DataRenderType::Ribbon(links)),
        SeriesConfig::of_kind(
            "nodes",
            "",
            "",
            DataRenderType::Ribbon(RibbonSeries::flow_nodes(
                "flow",
                nodes,
                FlowLayout::Sankey(layout),
            )),
        ),
    ]
}

/// Stage sums 60 each, the gap 6: both stages 66 tall. A spans 26..66,
/// B 0..20, C 16..66 and D 0..10.
fn sankey_config() -> Config {
    let mut config = bare_config();
    config.bottom_x.min = 0.0;
    config.bottom_x.max = 1.2;
    config.left_y.min = 0.0;
    config.left_y.max = 66.0;
    config
}

/// The nodes stand where the layout puts them, and each link leaves its
/// source's right side at its place in the source's outflow and reaches
/// its target's left side at its place in the target's inflow.
#[test]
fn sankey_nodes_stack_by_stage_and_links_stack_inside_them() {
    let mut r = renderer();
    upload_flow(&mut r, "flow", &SANKEY_LINKS);
    let chart = Chart::new(sankey_config());
    let series = sankey_series(FlowColor::Series);
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &chart, &series, scale);
        save(&format!("flow-sankey-{scale}x"), &img);
        let at = |x: f64, y: f64| pixel_at(&img, data_to_px(&chart, x, y, s));
        // Nodes.
        assert!(is_red(&at(0.1, 46.0)[..]), "A at {scale}x");
        assert!(is_green(&at(0.1, 10.0)[..]), "B at {scale}x");
        assert!(is_green(&at(1.1, 41.0)[..]), "C at {scale}x");
        assert!(is_red(&at(1.1, 5.0)[..]), "D at {scale}x");
        // The gaps between nodes of a stage.
        assert!(!is_red(&at(0.1, 23.0)[..]), "A..B gap at {scale}x");
        assert!(!is_green(&at(0.1, 23.0)[..]), "A..B gap at {scale}x");
        assert!(!is_green(&at(1.1, 13.0)[..]), "C..D gap at {scale}x");
        // A -> C runs level at 36..66 from A's top; B -> C arrives under
        // it at 16..36; A -> D leaves A at 26..36 and lands on D at 0..10.
        assert!(is_blue(&at(0.6, 51.0)[..]), "A -> C at {scale}x");
        assert!(is_blue(&at(0.25, 31.0)[..]), "A -> D leaving at {scale}x");
        assert!(is_blue(&at(0.95, 5.0)[..]), "A -> D arriving at {scale}x");
        assert!(is_blue(&at(0.95, 26.0)[..]), "B -> C arriving at {scale}x");
        assert!(!is_blue(&at(0.25, 23.0)[..]), "A..B gap beside at {scale}x");
    }
}

/// A link coloured by its source takes its source node's colour.
#[test]
fn sankey_links_take_their_source_colour() {
    let mut r = renderer();
    upload_flow(&mut r, "flow", &SANKEY_LINKS);
    let chart = Chart::new(sankey_config());
    let series = sankey_series(FlowColor::Source);
    let img = export(&mut r, &chart, &series, 1.0);
    let at = |x: f64, y: f64| pixel_at(&img, data_to_px(&chart, x, y, 1.0));
    assert!(is_red(&at(0.6, 51.0)[..]), "A -> C in A's red");
    assert!(is_green(&at(0.95, 26.0)[..]), "B -> C in B's green");
}

/// Three groups around a circle: 0 -> 1 (10), 1 -> 2 (20), 2 -> 0 (30).
/// Sizes 40, 30, 50 of 120 fill a turn (360 degrees) with the gaps, which
/// take a tenth of it: 2.7 degrees per weight, 12 degrees per gap, sectors
/// from half a gap.
const CHORD_LINKS: [(u32, u32, f64); 3] = [(0, 1, 10.0), (1, 2, 20.0), (2, 0, 30.0)];
const TURN: f64 = 360.0;
const PER_WEIGHT: f64 = 360.0 * 0.9 / 120.0;
const CHORD_STARTS: [(f64, f64); 3] = [
    (6.0, 40.0 * PER_WEIGHT),
    (6.0 + 40.0 * PER_WEIGHT + 12.0, 30.0 * PER_WEIGHT),
    (6.0 + 70.0 * PER_WEIGHT + 24.0, 50.0 * PER_WEIGHT),
];

fn chord_series() -> [SeriesConfig; 2] {
    let nodes = vec![
        FlowNode::new("x", RED),
        FlowNode::new("y", GREEN),
        FlowNode::new("z", RED),
    ];
    let mut layout = ChordLayout::new();
    layout.gap_fraction = 0.1;
    layout.inner = 90.0;
    layout.outer = 100.0;
    [
        SeriesConfig::of_kind(
            "links",
            "",
            "",
            DataRenderType::Ribbon(RibbonSeries::flow_links("flow", "nodes", BLUE)),
        ),
        SeriesConfig::of_kind(
            "nodes",
            "",
            "",
            DataRenderType::Ribbon(RibbonSeries::flow_nodes(
                "flow",
                nodes,
                FlowLayout::Chord(layout),
            )),
        ),
    ]
}

fn chord_config() -> Config {
    let mut config = bare_config();
    config.set_polar(Some(PolarOptions::default()));
    config.bottom_x.min = 0.0;
    config.bottom_x.max = TURN;
    config.left_y.min = 0.0;
    config.left_y.max = 100.0;
    config.left_y.line_visible = false;
    config
}

/// Each group is a ring sector following the circle; the links end on the
/// inner radius at their place: a group's outflow first, then its inflow.
#[test]
fn chord_groups_are_ring_sectors_and_links_end_inside_them() {
    let mut r = renderer();
    upload_flow(&mut r, "flow", &CHORD_LINKS);
    let chart = Chart::new(chord_config());
    let series = chord_series();
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &series, scale);
        save(&format!("flow-chord-{scale}x"), &img);
        let scaled = chart.config().scaled(scale);
        let g = scaled.polar_geometry().unwrap();
        let map = scaled.polar_angle_map().unwrap();
        let at = |value: f64, radius: f64| {
            let angle = map.screen_angle(value);
            let radius = f64::from(g.radius) * radius / 100.0;
            pixel_at(
                &img,
                (
                    f64::from(g.center[0]) + angle.cos() * radius,
                    f64::from(g.center[1]) - angle.sin() * radius,
                ),
            )
        };
        for (k, &(start, size)) in CHORD_STARTS.iter().enumerate() {
            // Along the ring a quarter and three quarters in: the sector
            // follows the circle, not a chord.
            for f in [0.25, 0.5, 0.75] {
                let p = at(start + f * size, 95.0);
                let ok = if k == 1 {
                    is_green(&p[..])
                } else {
                    is_red(&p[..])
                };
                assert!(ok, "group {k} at {f} at {scale}x: {p:?}");
            }
            // Each group's out part and in part hold a link end.
            assert!(
                is_blue(&at(start + 0.1 * size, 86.0)[..]),
                "{k} out at {scale}x"
            );
            assert!(
                is_blue(&at(start + 0.9 * size, 86.0)[..]),
                "{k} in at {scale}x"
            );
        }
        // The gaps: no ring.
        let gap = (CHORD_STARTS[0].0 + CHORD_STARTS[0].1 + CHORD_STARTS[1].0) / 2.0;
        let p = at(gap, 95.0);
        assert!(!is_red(&p[..]) && !is_green(&p[..]), "gap at {scale}x");
    }
}

/// A node and a link pick as their rows, and step along their series.
#[test]
fn flow_nodes_and_links_pick_and_step() {
    let mut r = renderer();
    upload_flow(&mut r, "flow", &SANKEY_LINKS);
    let config = sankey_config();
    let chart = Chart::new(config.clone());
    let series = sankey_series(FlowColor::Series);
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    for scale in [1.0f32, 2.0] {
        let id = r.register_chart(config.clone(), series.to_vec()).unwrap();
        for ((x, y), want) in [
            ((0.1, 10.0), ("nodes", 1usize)),
            ((1.1, 5.0), ("nodes", 3)),
            ((0.6, 51.0), ("links", 0)),
            ((0.95, 5.0), ("links", 1)),
        ] {
            let p = data_to_px(&chart, x, y, f64::from(scale));
            let request = renderer::GpuPickRequest::new(
                [p.0 as f32, p.1 as f32],
                Rect {
                    x: 0,
                    y: 0,
                    width: (WIDTH as f32 * scale) as u32,
                    height: (HEIGHT as f32 * scale) as u32,
                },
                scale,
                2.0,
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
            match hit {
                Some(renderer::PickedData::HistogramBin {
                    series_id,
                    bin_index,
                    ..
                }) => assert_eq!((series_id.as_str(), bin_index), want, "{scale}x"),
                other => panic!("{want:?} at {scale}x picked {other:?}"),
            }
        }
        // Step: the node series over its four nodes, the links over three.
        let mut chart_mut = r.chart_mut(id).unwrap();
        for (series_id, rows) in [("nodes", 4usize), ("links", 3)] {
            let mut picked = config.clone();
            picked.picked_data =
                Some(
                    DataSelectionsConfig::new().with_refs(vec![PickedDataRef::HistogramBin {
                        source_id: None,
                        series_id: series_id.into(),
                        bin_index: 0,
                        half: None,
                    }]),
                );
            chart_mut.set_config(picked).unwrap();
            for k in 1..rows {
                assert!(chart_mut.step_selection(1, 0).unwrap(), "{series_id} {k}");
            }
            assert!(!chart_mut.step_selection(1, 0).unwrap(), "{series_id} end");
        }
        chart_mut.remove().unwrap();
    }
}

/// A bad flow is refused by row at upload; a node series that lists
/// fewer nodes than the column names is refused at registration.
#[test]
fn bad_flows_are_refused() {
    let mut r = renderer();
    let from = vec![0u32, 1];
    let to = vec![1u32, 2];
    let weight = vec![1.0, -2.0];
    let err = r
        .upsert_flow(
            "bad",
            &FlowSource {
                from: &from,
                to: &to,
                weight: &weight,
            },
        )
        .unwrap_err();
    assert!(err.to_string().contains("link 1"), "{err}");
    upload_flow(&mut r, "flow", &SANKEY_LINKS);
    let mut series = sankey_series(FlowColor::Series);
    if let DataRenderType::Ribbon(ribbon) = &mut series[1].render_type
        && let Some(flow) = ribbon.flow.as_mut()
        && let FlowPart::Nodes { nodes, .. } = &mut flow.part
    {
        *nodes = nodes[..2].to_vec().into();
    }
    let err = r
        .register_chart(sankey_config(), series.to_vec())
        .unwrap_err();
    assert!(err.to_string().contains("lists 2 nodes"), "{err}");
}

/// A fit spans the layout: the stages and the tallest stage (Sankey),
/// the turn and the outer radius (chord).
#[test]
fn a_fit_spans_the_layout() {
    use renderer::LayerRef;
    let mut r = renderer();
    upload_flow(&mut r, "flow", &SANKEY_LINKS);
    let mut chart = Chart::new(bare_config());
    chart
        .auto_fit_layer_union(&r, LayerRef::Base, &sankey_series(FlowColor::Series), 0.0)
        .unwrap();
    let c = chart.config();
    assert!(
        c.bottom_x.min <= 0.0 && c.bottom_x.max >= 1.2 && c.bottom_x.max < 2.0,
        "x {} .. {}",
        c.bottom_x.min,
        c.bottom_x.max
    );
    assert!(
        c.left_y.min <= 0.0 && c.left_y.max >= 66.0 && c.left_y.max < 100.0,
        "y {} .. {}",
        c.left_y.min,
        c.left_y.max
    );
    upload_flow(&mut r, "flow", &CHORD_LINKS);
    let mut chart = Chart::new(chord_config());
    chart.config_mut().bottom_x.max = 1.0;
    chart
        .auto_fit_layer_union(&r, LayerRef::Base, &chord_series(), 0.0)
        .unwrap();
    let c = chart.config();
    assert!(c.bottom_x.max >= TURN - 1e-9, "turn {}", c.bottom_x.max);
    assert!(c.left_y.max >= 100.0, "radius {}", c.left_y.max);
}

/// Rule 10: 200,000 nodes in 2 stages and 1,000,000 links draw, the last
/// link where the layout puts it.
#[test]
fn a_million_links_over_two_hundred_thousand_nodes_draw() {
    let mut r = renderer();
    let half = 100_000u32;
    let links = 1_000_000usize;
    let mut from: Vec<u32> = (0..links).map(|k| (k as u32) % half).collect();
    let mut to: Vec<u32> = (0..links).map(|k| half + (k as u32 * 7) % half).collect();
    let mut weight = vec![1.0f64; links];
    // The last link: the first node to the last, heavy, so it is wide.
    *from.last_mut().unwrap() = 0;
    *to.last_mut().unwrap() = 2 * half - 1;
    *weight.last_mut().unwrap() = 50_000.0;
    r.upsert_flow(
        "big",
        &FlowSource {
            from: &from,
            to: &to,
            weight: &weight,
        },
    )
    .unwrap();
    let nodes: Vec<FlowNode> = (0..2 * half)
        .map(|k| FlowNode::new(format!("n{k}"), GREEN).with_stage(u32::from(k >= half)))
        .collect();
    let mut layout = SankeyLayout::new();
    layout.gap_fraction = 0.0;
    let series = [
        SeriesConfig::of_kind(
            "links",
            "",
            "",
            DataRenderType::Ribbon(RibbonSeries::flow_links("big", "nodes", BLUE)),
        ),
        SeriesConfig::of_kind(
            "nodes",
            "",
            "",
            DataRenderType::Ribbon(RibbonSeries::flow_nodes(
                "big",
                nodes,
                FlowLayout::Sankey(layout),
            )),
        ),
    ];
    // Both stages are 1,049,999 tall (every weight counted once each
    // side, no gap).
    let height = 1_049_999.0;
    let mut config = bare_config();
    config.bottom_x.min = 0.0;
    config.bottom_x.max = 1.2;
    config.left_y.min = 0.0;
    config.left_y.max = height;
    let chart = Chart::new(config);
    let img = export(&mut r, &chart, &series, 1.0);
    save("flow-sankey-scale", &img);
    // Node 0 is stage 0's top node; its last link leaves under its ten
    // others, 10..50,010 below its top.
    let p = data_to_px(&chart, 0.22, height - 25_010.0, 1.0);
    assert!(is_blue(&pixel_at(&img, p)[..]), "{:?}", pixel_at(&img, p));
}

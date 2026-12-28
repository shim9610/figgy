//! End-to-end verification of the edge series (#669), through the public
//! renderer API, the headless `export_rgba` and the typed GPU pick.
//!
//! Nodes sit on known data points, so each assertion names the pixel an
//! edge must paint (or leave alone) from the node centres, the marker
//! radius and the gap.
#![cfg(feature = "network")]

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::to8;
use test_gpu::shared_device;

use renderer::data_config::{PointColorMap, PointSizeMap, SizeScale};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    Chart, Color, ColorBarOptions, ColorMap, DataRenderType, DataScatterStyleConfig, EdgeHead,
    EdgeSeries, FiggyError, RasterImage, Renderer, RendererDevice, RuleKind, SeriesConfig,
    XySeries, encode_png,
};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;
const RED: Color = Color {
    r: 1.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};
const GREEN: Color = Color {
    r: 0.0,
    g: 1.0,
    b: 0.0,
    a: 1.0,
};
const BLUE: Color = Color {
    r: 0.0,
    g: 0.0,
    b: 1.0,
    a: 1.0,
};
const CLEAR: Color = Color {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 0.0,
};
/// The node marker radius, logical pixels.
const NODE_RADIUS: f32 = 6.0;

/// The nodes: `A (2, 5)`, `B (8, 5)`, `C (5, 8)`, `D (5, 2)`.
const NODES: [(f64, f64); 4] = [(2.0, 5.0), (8.0, 5.0), (5.0, 8.0), (5.0, 2.0)];

fn renderer_with_pool(pool_bytes: u64) -> Renderer {
    let (device, queue) = shared_device();
    Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Bgra8Unorm,
        pool_bytes,
    )
    .expect("renderer init")
}

fn renderer() -> Renderer {
    renderer_with_pool(64 * 1024 * 1024)
}

fn picking_renderer() -> Renderer {
    let mut renderer = renderer();
    renderer
        .enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .expect("GPU picking");
    renderer
}

fn colorbar(z_min: f64, z_max: f64) -> ColorBarOptions {
    let mut bar = renderer::default::default_colorbar_options();
    bar.colormap = ColorMap::Custom {
        stops: vec![RED, GREEN],
    };
    bar.axis.min = z_min;
    bar.axis.max = z_max;
    bar.axis.major_spacing = (z_max - z_min) / 5.0;
    bar
}

/// Grid and legend off over `0..10 × 0..10`, axes hidden.
fn chart(bar: Option<ColorBarOptions>) -> Chart {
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
    config.colorbar = bar;
    let mut chart = Chart::new(config);
    chart.set_x_range(0.0, 10.0);
    chart.set_y_range(0.0, 10.0);
    chart
}

/// The node columns `nx` / `ny` and the edge columns `src` / `dst`.
fn upload(renderer: &mut Renderer, edges: &[(u32, u32)]) {
    let (xs, ys): (Vec<f64>, Vec<f64>) = NODES.iter().copied().unzip();
    renderer.upsert_column("nx", &xs).unwrap();
    renderer.upsert_column("ny", &ys).unwrap();
    let src: Vec<u32> = edges.iter().map(|e| e.0).collect();
    let dst: Vec<u32> = edges.iter().map(|e| e.1).collect();
    renderer.upsert_column("src", &src).unwrap();
    renderer.upsert_column("dst", &dst).unwrap();
}

fn nodes(color: Color) -> SeriesConfig {
    SeriesConfig::new(
        "nodes",
        "nx",
        "ny",
        DataRenderType::Xy(XySeries::scatter(
            DataScatterStyleConfig::new()
                .with_point_color(color)
                .with_point_size(NODE_RADIUS),
        )),
    )
}

fn edges(style: EdgeSeries) -> SeriesConfig {
    SeriesConfig::new("edges", "src", "dst", DataRenderType::Edges(style))
}

/// Invisible nodes and `style`'s edges.
fn scene(style: EdgeSeries) -> Vec<SeriesConfig> {
    vec![edges(style), nodes(CLEAR)]
}

fn export(
    renderer: &mut Renderer,
    chart: &Chart,
    series: &[SeriesConfig],
    scale: f32,
) -> RasterImage {
    renderer
        .export_rgba(
            renderer::ExportSource::chart(chart, series),
            renderer::ExportOptions::panel(scale),
        )
        .block_on()
        .unwrap()
}

fn export_registered(renderer: &mut Renderer, id: renderer::ChartId, scale: f32) -> RasterImage {
    renderer
        .export_rgba(
            renderer::ExportSource::Registered(id),
            renderer::ExportOptions::panel(scale),
        )
        .block_on()
        .unwrap()
}

fn pixel(img: &RasterImage, x: u32, y: u32) -> [i32; 4] {
    let i = ((y * img.width + x) * 4) as usize;
    let p = &img.rgba[i..i + 4];
    [p[0] as i32, p[1] as i32, p[2] as i32, p[3] as i32]
}

/// Data `(x, y)` → pixel position (not rounded) at `scale`.
fn data_to_pxf(chart: &Chart, x: f64, y: f64, scale: f64) -> (f64, f64) {
    let cfg = chart.config();
    let da = cfg.data_area().expect("data area");
    let tx = (x - cfg.bottom_x.min) / (cfg.bottom_x.max - cfg.bottom_x.min);
    let ty = (y - cfg.left_y.min) / (cfg.left_y.max - cfg.left_y.min);
    (
        (da.x as f64 + tx * da.width as f64) * scale,
        ((da.y + da.height) as f64 - ty * da.height as f64) * scale,
    )
}

fn px_at(img: &RasterImage, at: (f64, f64)) -> [i32; 4] {
    pixel(img, at.0.floor() as u32, at.1.floor() as u32)
}

fn is(img: &RasterImage, at: (f64, f64), want: Color, tol: i32) -> bool {
    let got = px_at(img, at);
    let expected = [to8(want.r), to8(want.g), to8(want.b), to8(want.a)];
    got.iter().zip(expected).all(|(g, e)| (*g - e).abs() <= tol)
}

fn assert_colour(img: &RasterImage, at: (f64, f64), want: Color, tol: i32, what: &str) {
    let got = px_at(img, at);
    assert!(
        is(img, at, want, tol),
        "{what} at {at:?}: got {got:?}, want {want:?}"
    );
}

/// Nothing painted: the panel export clears to transparent.
fn assert_blank(img: &RasterImage, at: (f64, f64), what: &str) {
    let got = px_at(img, at);
    assert!(got[3] <= 2, "{what} at {at:?}: got {got:?}, want nothing");
}

fn probe_dir() -> String {
    let dir = std::env::var("FIGGY_PROBE_DIR")
        .unwrap_or_else(|_| env!("CARGO_TARGET_TMPDIR").to_string());
    std::fs::create_dir_all(&dir).expect("create probe directory");
    dir
}

fn save_probe(name: &str, img: &RasterImage) {
    let png = encode_png(img).expect("encode png");
    std::fs::write(format!("{}/probe_edges_{name}.png", probe_dir()), png).expect("write png");
}

fn pick_request(x: f32, y: f32, scale: f32, max: f32) -> renderer::GpuPickRequest {
    renderer::GpuPickRequest::new(
        [x, y],
        Rect {
            x: 0,
            y: 0,
            width: (WIDTH as f32 * scale).round() as u32,
            height: (HEIGHT as f32 * scale).round() as u32,
        },
        scale,
        max,
    )
}

/// The pick at `(x, y)`, after the on-screen prepare a registered chart's
/// pick reads its ink from (#381).
fn pick_at(
    renderer: &mut Renderer,
    id: renderer::ChartId,
    (x, y): (f64, f64),
    scale: f32,
    max: f32,
) -> Option<renderer::PickedData> {
    let request = pick_request(x as f32, y as f32, scale, max);
    harness::show_for_pick(renderer, id, &request);
    renderer
        .chart_mut(id)
        .unwrap()
        .pick_data(request)
        .unwrap()
        .resolve()
        .block_on()
        .unwrap()
}

fn expect_edge(hit: Option<renderer::PickedData>, what: &str) -> usize {
    match hit {
        Some(renderer::PickedData::Edge {
            edge_index,
            series_id,
            ..
        }) if series_id == "edges" => edge_index,
        other => panic!("{what}: expected an edge, got {other:?}"),
    }
}

// ───── Drawing ──────────────────────────────────────────────────────────────

/// A straight edge runs between its nodes' markers: it stops `radius + gap`
/// short of each centre, so nothing is drawn under a node.
#[test]
fn straight_edges_stop_at_the_node_markers_at_1x_and_2x() {
    let mut renderer = renderer();
    upload(&mut renderer, &[(0, 1)]);
    let chart = chart(None);
    let series = scene(EdgeSeries::new("nodes", BLUE, 3.0).with_gap_px(2.0));
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut renderer, &chart, &series, scale);
        save_probe(&format!("straight-{scale}x"), &img);
        let a = data_to_pxf(&chart, 2.0, 5.0, s);
        let b = data_to_pxf(&chart, 8.0, 5.0, s);
        let mid = ((a.0 + b.0) / 2.0, a.1);
        assert_colour(&img, mid, BLUE, 2, &format!("{scale}x middle"));
        // Under the invisible markers and in the gap: nothing.
        let cut = f64::from(NODE_RADIUS + 2.0) * s;
        for (x, what) in [
            (a.0, "A centre"),
            (a.0 + cut - 2.0 * s, "A gap"),
            (b.0, "B centre"),
            (b.0 - cut + 2.0 * s, "B gap"),
        ] {
            assert_blank(&img, (x, a.1), &format!("{scale}x {what}"));
        }
        // Just past the cut: drawn.
        assert_colour(
            &img,
            (a.0 + cut + 2.0 * s, a.1),
            BLUE,
            2,
            &format!("{scale}x past A"),
        );
        assert_colour(
            &img,
            (b.0 - cut - 2.0 * s, a.1),
            BLUE,
            2,
            &format!("{scale}x before B"),
        );
        // Across the stroke: 3 px wide, centred.
        assert_blank(&img, (mid.0, mid.1 + 3.0 * s), &format!("{scale}x beside"));
    }
}

/// An arrowhead is wider than the shaft just before the target's cut; a
/// bar is wider still at the cut and thin along the edge; no head leaves
/// the stroke's width.
#[test]
fn heads_draw_an_arrow_or_a_bar_at_the_target() {
    let mut renderer = renderer();
    upload(&mut renderer, &[(0, 1)]);
    let chart = chart(None);
    let style = |head| {
        EdgeSeries::new("nodes", BLUE, 2.0)
            .with_gap_px(2.0)
            .with_head(head)
            .with_head_size(12.0, 10.0)
    };
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let b = data_to_pxf(&chart, 8.0, 5.0, s);
        let tip = b.0 - f64::from(NODE_RADIUS + 2.0) * s;
        // 3 px off the axis: outside a 2 px shaft, inside a 10 px head.
        let off = 3.0 * s;
        let none = export(&mut renderer, &chart, &scene(style(EdgeHead::None)), scale);
        let arrow = export(&mut renderer, &chart, &scene(style(EdgeHead::Arrow)), scale);
        let bar = export(&mut renderer, &chart, &scene(style(EdgeHead::Bar)), scale);
        save_probe(&format!("arrow-{scale}x"), &arrow);
        save_probe(&format!("bar-{scale}x"), &bar);
        // The arrow's base, 10 px before the tip: wide.
        let base = (tip - 10.0 * s, b.1 + off);
        assert_blank(&none, base, &format!("{scale}x no head"));
        assert_colour(&arrow, base, BLUE, 4, &format!("{scale}x arrow base"));
        // The bar: 4 px thick at the cut, 10 px across.
        let across = (tip - 2.0 * s, b.1 + off);
        assert_colour(&bar, across, BLUE, 4, &format!("{scale}x bar"));
        assert_blank(&bar, base, &format!("{scale}x behind the bar"));
        // Nothing past the tip.
        for img in [&none, &arrow, &bar] {
            assert_blank(img, (tip + 2.0 * s, b.1), &format!("{scale}x past the tip"));
        }
    }
}

/// A bent edge bows to the right of its direction: from `A` to `B`
/// (rightwards) its middle is below the chord by half the bend times the
/// chord, and the reverse edge bows above.
#[test]
fn a_bent_pair_bows_apart() {
    let mut renderer = renderer();
    upload(&mut renderer, &[(0, 1), (1, 0)]);
    let chart = chart(None);
    let series = scene(EdgeSeries::new("nodes", BLUE, 3.0).with_bend(0.2));
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut renderer, &chart, &series, scale);
        save_probe(&format!("bent-{scale}x"), &img);
        let a = data_to_pxf(&chart, 2.0, 5.0, s);
        let b = data_to_pxf(&chart, 8.0, 5.0, s);
        let chord = b.0 - a.0;
        let mid = (a.0 + b.0) / 2.0;
        // Screen y grows downwards: "below" is +y.
        assert_colour(
            &img,
            (mid, a.1 + 0.1 * chord),
            BLUE,
            4,
            &format!("{scale}x lower"),
        );
        assert_colour(
            &img,
            (mid, a.1 - 0.1 * chord),
            BLUE,
            4,
            &format!("{scale}x upper"),
        );
        assert_blank(&img, (mid, a.1), &format!("{scale}x the chord"));
    }
}

/// A colour column maps each edge through the colourbar, and a width
/// column sizes its stroke.
#[test]
fn colour_and_width_columns_map_each_edge() {
    let mut renderer = renderer();
    upload(&mut renderer, &[(0, 1), (2, 3)]);
    renderer
        .upsert_column("weight", &vec![0.0f64, 1.0])
        .unwrap();
    renderer
        .upsert_column("width", &vec![2.0f64, 10.0])
        .unwrap();
    let chart = chart(Some(colorbar(0.0, 1.0)));
    let style = EdgeSeries::new("nodes", BLUE, 2.0)
        .with_color_map(Some(PointColorMap::new("weight")))
        .with_width_map(Some(
            PointSizeMap::new("width", 0.0, 10.0, 0.0, 10.0).with_scale(SizeScale::Radius),
        ));
    let series = scene(style);
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut renderer, &chart, &series, scale);
        save_probe(&format!("mapped-{scale}x"), &img);
        // Edge 0 is horizontal, red (value 0), 2 px wide; edge 1 is
        // vertical, green (value 1), 10 px wide. Away from the crossing:
        let left = data_to_pxf(&chart, 3.5, 5.0, s);
        assert_colour(&img, left, RED, 4, &format!("{scale}x edge 0"));
        assert_blank(
            &img,
            (left.0, left.1 + 3.0 * s),
            &format!("{scale}x edge 0 thin"),
        );
        let up = data_to_pxf(&chart, 5.0, 3.5, s);
        assert_colour(&img, up, GREEN, 4, &format!("{scale}x edge 1"));
        assert_colour(
            &img,
            (up.0 + 4.0 * s, up.1),
            GREEN,
            4,
            &format!("{scale}x edge 1 wide"),
        );
    }
}

// ───── Interactions ─────────────────────────────────────────────────────────

/// The pick answers the edge under the cursor, a node where its marker
/// paints over the edges, and nothing away from both.
#[test]
fn picks_answer_the_edge_under_the_cursor() {
    let mut renderer = picking_renderer();
    upload(&mut renderer, &[(0, 1), (2, 3)]);
    let chart = chart(None);
    let series = vec![
        edges(EdgeSeries::new("nodes", BLUE, 3.0).with_head(EdgeHead::Arrow)),
        nodes(GREEN),
    ];
    let id = renderer
        .register_chart(chart.config().clone(), series.clone())
        .unwrap();
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let on0 = data_to_pxf(&chart, 3.5, 5.0, s);
        assert_eq!(
            expect_edge(pick_at(&mut renderer, id, on0, scale, 0.0), "on 0"),
            0
        );
        let on1 = data_to_pxf(&chart, 5.0, 3.0, s);
        assert_eq!(
            expect_edge(pick_at(&mut renderer, id, on1, scale, 0.0), "on 1"),
            1
        );
        // Near edge 1 within the pick distance.
        let near = (on1.0 + 5.0 * s, on1.1);
        assert_eq!(
            expect_edge(pick_at(&mut renderer, id, near, scale, 8.0), "near 1"),
            1
        );
        assert_eq!(
            pick_at(&mut renderer, id, near, scale, 1.0),
            None,
            "{scale}x too far"
        );
        // On a node: the node series, drawn over its edges.
        let node = data_to_pxf(&chart, 8.0, 5.0, s);
        match pick_at(&mut renderer, id, node, scale, 0.0) {
            Some(renderer::PickedData::Point {
                series_id,
                point_index,
                ..
            }) => assert_eq!((series_id.as_str(), point_index), ("nodes", 1)),
            other => panic!("{scale}x node: {other:?}"),
        }
    }
    renderer.chart_mut(id).unwrap().remove().unwrap();
}

/// The picked edge is redrawn in the highlight colour, and stepping moves
/// the selection to the next edge.
#[test]
fn the_highlight_redraws_the_picked_edge_and_steps() {
    let mut renderer = renderer();
    upload(&mut renderer, &[(0, 1), (2, 3)]);
    let highlight = Color {
        r: 1.0,
        g: 0.5,
        b: 0.0,
        a: 1.0,
    };
    let series = scene(EdgeSeries::new("nodes", BLUE, 2.0));
    let selected = |index: usize| {
        let mut chart = chart(None);
        chart.config_mut().picked_data = Some(
            renderer::DataSelectionsConfig::new()
                .with_refs(vec![renderer::PickedDataRef::Edge {
                    source_id: None,
                    series_id: "edges".into(),
                    edge_index: index,
                }])
                .with_highlight_color(highlight)
                .with_outline_width_px(3.0),
        );
        chart
    };
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let chart = selected(0);
        let img = export(&mut renderer, &chart, &series, scale);
        save_probe(&format!("highlight-{scale}x"), &img);
        let on0 = data_to_pxf(&chart, 3.5, 5.0, s);
        assert_colour(&img, on0, highlight, 4, &format!("{scale}x picked"));
        // Widened by the outline width: 2 + 3 px.
        assert_colour(
            &img,
            (on0.0, on0.1 + 1.5 * s),
            highlight,
            4,
            &format!("{scale}x wide"),
        );
        let on1 = data_to_pxf(&chart, 5.0, 3.5, s);
        assert_colour(&img, on1, BLUE, 4, &format!("{scale}x other"));
    }
    let id = renderer
        .register_chart(selected(0).config().clone(), series.clone())
        .unwrap();
    assert!(
        renderer
            .chart_mut(id)
            .unwrap()
            .step_selection(1, 0)
            .unwrap()
    );
    let refs = renderer
        .chart(id)
        .unwrap()
        .config()
        .picked_data
        .as_ref()
        .unwrap()
        .refs
        .clone();
    assert!(
        matches!(
            &refs[0],
            renderer::PickedDataRef::Edge { edge_index: 1, .. }
        ),
        "{refs:?}"
    );
    let img = export_registered(&mut renderer, id, 1.0);
    let base = chart(None);
    assert_colour(
        &img,
        data_to_pxf(&base, 5.0, 3.5, 1.0),
        highlight,
        4,
        "stepped",
    );
    assert_colour(&img, data_to_pxf(&base, 3.5, 5.0, 1.0), BLUE, 4, "unpicked");
    renderer.chart_mut(id).unwrap().remove().unwrap();
}

/// A new upload of a node column moves the edges with it (SSOT
/// invalidation), and a new edge column rewires them.
/// The edges a row set highlights (#651) redraw exactly as the same edge
/// picked, straight and bent, at 1x and 2x; a row past the edges draws
/// nothing, a hidden selection layer hides the highlight, and the picked
/// edge exports as its row.
#[test]
fn highlighted_edges_redraw_as_the_picked_edge() {
    let mut renderer = renderer();
    upload(&mut renderer, &[(0, 1), (2, 3)]);
    let look = renderer::DataSelectionsConfig::new()
        .with_highlight_color(Color {
            r: 1.0,
            g: 0.5,
            b: 0.0,
            a: 1.0,
        })
        .with_outline_width_px(3.0);
    let picked = |edge_index: usize| {
        let mut chart = chart(None);
        chart.config_mut().picked_data =
            Some(look.clone().with_refs(vec![renderer::PickedDataRef::Edge {
                source_id: None,
                series_id: "edges".into(),
                edge_index,
            }]));
        chart
    };
    let mut linked = chart(None);
    linked.config_mut().picked_data = Some(look.clone());
    let mut hidden = chart(None);
    hidden.config_mut().picked_data = Some(look.clone().with_visible(false));
    for style in [
        EdgeSeries::new("nodes", BLUE, 2.0),
        EdgeSeries::new("nodes", BLUE, 2.0).with_bend(0.2),
    ] {
        let plain = scene(style);
        let mut highlighted = plain.clone();
        highlighted[0].highlight_rows = Some("sel".into());
        for edge in [0u32, 1] {
            renderer
                .upsert_row_set(
                    "sel",
                    &renderer::RowSetSource {
                        rows: &&[edge, 7][..],
                    },
                )
                .unwrap();
            for scale in [1.0f32, 2.0] {
                let want = export(&mut renderer, &picked(edge as usize), &plain, scale);
                let before = export(&mut renderer, &chart(None), &plain, scale);
                assert!(want.rgba != before.rgba, "{scale}x: the picked edge draws");
                let got = export(&mut renderer, &linked, &highlighted, scale);
                assert!(
                    got.rgba == want.rgba,
                    "{scale}x: highlighted edge {edge} redraws as the picked one"
                );
                let got = export(&mut renderer, &hidden, &highlighted, scale);
                assert!(got.rgba == before.rgba, "{scale}x: a hidden layer hides it");
            }
        }
    }
    let id = renderer
        .register_chart(
            picked(1).config().clone(),
            scene(EdgeSeries::new("nodes", BLUE, 2.0)),
        )
        .unwrap();
    let rows: Vec<u32> = renderer
        .chart(id)
        .unwrap()
        .selected_rows("edges")
        .unwrap()
        .collect();
    assert_eq!(rows, [1]);
}

#[test]
fn moving_a_node_moves_its_edges() {
    let mut renderer = renderer();
    upload(&mut renderer, &[(0, 1)]);
    let chart = chart(None);
    let id = renderer
        .register_chart(
            chart.config().clone(),
            scene(EdgeSeries::new("nodes", BLUE, 3.0)),
        )
        .unwrap();
    let img = export_registered(&mut renderer, id, 1.0);
    assert_colour(&img, data_to_pxf(&chart, 5.0, 5.0, 1.0), BLUE, 2, "before");
    renderer
        .upsert_column("ny", &vec![5.0f64, 9.0, 8.0, 2.0])
        .unwrap();
    let img = export_registered(&mut renderer, id, 1.0);
    assert_colour(
        &img,
        data_to_pxf(&chart, 5.0, 7.0, 1.0),
        BLUE,
        2,
        "after the node moved",
    );
    assert_blank(&img, data_to_pxf(&chart, 5.0, 5.0, 1.0), "the old place");
    renderer.upsert_column("dst", &vec![3u32]).unwrap();
    let img = export_registered(&mut renderer, id, 1.0);
    assert_colour(
        &img,
        data_to_pxf(&chart, 3.5, 3.5, 1.0),
        BLUE,
        2,
        "rewired to D",
    );
    // A node style change (the radius) is SSOT too: a larger marker cuts
    // the edge back further.
    let mut series = scene(EdgeSeries::new("nodes", BLUE, 3.0));
    if let DataRenderType::Xy(xy) = &mut series[1].render_type {
        xy.scatter.as_mut().unwrap().point_size = 40.0;
    }
    renderer.chart_mut(id).unwrap().set_series(series).unwrap();
    let img = export_registered(&mut renderer, id, 1.0);
    let a = data_to_pxf(&chart, 2.0, 5.0, 1.0);
    let d = data_to_pxf(&chart, 5.0, 2.0, 1.0);
    let dir = ((d.0 - a.0), (d.1 - a.1));
    let len = (dir.0 * dir.0 + dir.1 * dir.1).sqrt();
    let at = (a.0 + dir.0 / len * 30.0, a.1 + dir.1 / len * 30.0);
    assert_blank(&img, at, "inside the larger marker");
    renderer.chart_mut(id).unwrap().remove().unwrap();
}

/// Registration refuses an edge series without its node series, and a
/// streamed source.
#[test]
fn registration_refuses_what_the_edges_cannot_draw() {
    let mut renderer = renderer();
    upload(&mut renderer, &[(0, 1)]);
    let reason = |result: Result<renderer::ChartId, FiggyError>| match result {
        Err(FiggyError::InvalidSeriesConfig { kind, .. }) => kind,
        Err(FiggyError::InvalidConfig { kind, .. }) => kind,
        other => panic!("expected a refusal, got {other:?}"),
    };
    let alone = vec![edges(EdgeSeries::new("nodes", BLUE, 2.0))];
    assert_eq!(
        reason(renderer.register_chart(chart(None).config().clone(), alone)),
        RuleKind::EdgeNodes
    );
    let mapped =
        scene(EdgeSeries::new("nodes", BLUE, 2.0).with_color_map(Some(PointColorMap::new("src"))));
    assert_eq!(
        reason(renderer.register_chart(chart(None).config().clone(), mapped)),
        RuleKind::EdgeColorbar
    );
}

/// The series round-trips through the document JSON and draws the same
/// image before and after.
#[cfg(feature = "serde")]
#[test]
fn the_series_round_trips_through_json() {
    let mut renderer = renderer();
    upload(&mut renderer, &[(0, 1), (2, 3)]);
    let chart = chart(None);
    let series = scene(
        EdgeSeries::new("nodes", BLUE, 2.0)
            .with_head(EdgeHead::Bar)
            .with_bend(0.25),
    );
    let json = serde_json::to_string(&series).unwrap();
    let back: Vec<SeriesConfig> = serde_json::from_str(&json).unwrap();
    assert_eq!(back, series);
    assert!(json.contains("\"bend\""), "{json}");
    for scale in [1.0f32, 2.0] {
        let before = export(&mut renderer, &chart, &series, scale);
        let after = export(&mut renderer, &chart, &back, scale);
        assert!(before.rgba == after.rgba, "{scale}x");
    }
    // A straight edge without a head writes neither.
    let plain = serde_json::to_string(&edges(EdgeSeries::new("nodes", BLUE, 2.0))).unwrap();
    assert!(
        !plain.contains("\"bend\"") && !plain.contains("\"head\""),
        "{plain}"
    );
}

fn axis_px(
    config: &renderer::Config,
    y_axis: &renderer::config::AxisOptions,
    x: f64,
    y: f64,
    scale: f32,
) -> (f64, f64) {
    let da = config.scaled(scale).data_area().unwrap().0;
    let fx = renderer::layout::axis_fraction(x, &config.scaled(scale).bottom_x, da.width as f32);
    let fy = renderer::layout::axis_fraction(y, y_axis, da.height as f32);
    (
        da.x as f64 + da.width as f64 * f64::from(fx),
        da.y as f64 + da.height as f64 * (1.0 - f64::from(fy)),
    )
}

fn chrome_px(config: &renderer::Config, x: f64, y: f64, scale: f32) -> (f64, f64) {
    axis_px(config, &config.left_y, x, y, scale)
}

/// Points on edge 0 (`A → B`) and edge 1 (`C → D`), away from the nodes.
const ON_EDGES: [((f64, f64), usize); 2] = [((3.5, 5.0), 0), ((5.0, 3.5), 1)];

/// A moved and resized plot area, an overlay layer and a subplot cell each
/// draw and pick the edges where their axes put them, at 1x and 2x.
#[test]
fn plot_area_drags_overlays_and_subplots_draw_and_pick() {
    use renderer::layout::{Element, NudgeResult, Side};
    let mut renderer = picking_renderer();
    upload(&mut renderer, &[(0, 1), (2, 3)]);
    let series = scene(EdgeSeries::new("nodes", BLUE, 3.0));

    // A moved and resized plot area.
    let mut moved = chart(None);
    let measure = renderer::CpuTextMeasure::for_style(&moved.config().draw_style);
    let config = moved.config_mut();
    assert_eq!(
        config.nudge(Element::DataArea, &measure, 12.0, -8.0),
        NudgeResult::Moved
    );
    assert_eq!(
        config.nudge(Element::DataAreaEdge(Side::Right), &measure, -40.0, 0.0),
        NudgeResult::Moved
    );
    let id = renderer
        .register_chart(moved.config().clone(), series.clone())
        .unwrap();
    for scale in [1.0f32, 2.0] {
        let img = export(&mut renderer, &moved, &series, scale);
        for ((x, y), want) in ON_EDGES {
            let at = chrome_px(moved.config(), x, y, scale);
            assert_colour(&img, at, BLUE, 4, &format!("moved ({x}, {y}) {scale}x"));
            let hit = pick_at(&mut renderer, id, at, scale, 0.0);
            assert_eq!(expect_edge(hit, "moved"), want);
        }
    }
    renderer.chart_mut(id).unwrap().remove().unwrap();

    // An overlay layer with its own y axis.
    let mut over = chart(None);
    let mut overlay =
        renderer::OverlayLayer::new().with_series(vec!["edges".into(), "nodes".into()]);
    overlay.y_axis.min = -10.0;
    overlay.y_axis.max = 10.0;
    overlay.y_axis.out_margin = 60.0;
    over.config_mut().overlays.push(overlay);
    let axis = over.config().overlays[0].y_axis.clone();
    let mut active = over.config().clone();
    active.set_active_layer(renderer::LayerRef::Overlay(0));
    let id = renderer.register_chart(active, series.clone()).unwrap();
    for scale in [1.0f32, 2.0] {
        let img = renderer
            .export_rgba(
                renderer::ExportSource::chart(&over, &series),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        save_probe(&format!("overlay-{scale}x"), &img);
        // Edge 0 is horizontal at y = 5 on the overlay's axis; edge 1
        // spans y = 2..8, so its point at 3.5 is on it too.
        for ((x, y), want) in ON_EDGES {
            let at = axis_px(over.config(), &axis, x, y, scale);
            assert_colour(&img, at, BLUE, 4, &format!("overlay ({x}, {y}) {scale}x"));
            let request = pick_request(at.0 as f32, at.1 as f32, scale, 0.0);
            harness::show_for_pick(&mut renderer, id, &request);
            let hit = renderer
                .chart_mut(id)
                .unwrap()
                .pick_data(request)
                .unwrap()
                .resolve()
                .block_on()
                .unwrap();
            assert_eq!(expect_edge(hit, "overlay"), want);
        }
    }
    renderer.chart_mut(id).unwrap().remove().unwrap();

    // A subplot cell below the root.
    let parent = chart(None);
    let mut cell = chart(None).config().clone();
    cell.chart_area = ChartArea(Rect {
        x: 0,
        y: HEIGHT,
        width: WIDTH,
        height: HEIGHT,
    });
    let mut document = parent.config().clone();
    document.subplots.push(
        renderer::Subplot::new(cell.clone(), &["edges", "nodes"])
            .with_text_scale(Default::default()),
    );
    let doc = Chart::new(document.clone());
    document.set_active_layer(renderer::LayerRef::Subplot(0));
    let id = renderer.register_chart(document, series.clone()).unwrap();
    for scale in [1.0f32, 2.0] {
        let img = renderer
            .export_rgba(
                renderer::ExportSource::chart(&doc, &series),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        for ((x, y), want) in ON_EDGES {
            let at = chrome_px(&cell, x, y, scale);
            assert_colour(&img, at, BLUE, 4, &format!("subplot ({x}, {y}) {scale}x"));
            let request = renderer::GpuPickRequest::new(
                [at.0 as f32, at.1 as f32],
                Rect {
                    x: 0,
                    y: 0,
                    width: (WIDTH as f32 * scale).round() as u32,
                    height: (2.0 * HEIGHT as f32 * scale).round() as u32,
                },
                scale,
                0.0,
            );
            harness::show_for_pick(&mut renderer, id, &request);
            let hit = renderer
                .chart_mut(id)
                .unwrap()
                .pick_data(request)
                .unwrap()
                .resolve()
                .block_on()
                .unwrap();
            assert_eq!(expect_edge(hit, "subplot"), want);
        }
    }
    renderer.chart_mut(id).unwrap().remove().unwrap();
}

/// An annotation draws over the edges, and dragging the axis titles and
/// detaching an axis line leave the edges in place.
#[test]
fn annotations_and_decoration_drags_leave_the_edges_in_place() {
    use renderer::layout::{Element, NudgeResult, Side};
    use renderer::{Anchor, Annotation, AnnotationKind, BoxStyle};
    let mut renderer = renderer();
    upload(&mut renderer, &[(0, 1), (2, 3)]);
    let series = scene(EdgeSeries::new("nodes", BLUE, 3.0));
    let mut noted = chart(None);
    noted.config_mut().annotations.items = vec![Annotation::new(AnnotationKind::Text {
        anchor: Anchor::Data { x: 3.5, y: 5.0 },
        text: renderer::text::RichText::plain("note", Color::BLACK, 14.0, ""),
        box_style: Some(
            BoxStyle::new()
                .with_fill(Color::WHITE)
                .with_border_color(Color::BLACK)
                .with_border_width(1.0)
                .with_padding(6.0),
        ),
        align: Default::default(),
        angle_degrees: None,
    })];
    let mut dragged = chart(None);
    let base = chart(None);
    let measure = renderer::CpuTextMeasure::for_style(&dragged.config().draw_style);
    let config = dragged.config_mut();
    for (element, dx, dy) in [
        (Element::AxisLabel(Side::Left), -6.0, 0.0),
        (Element::AxisLabel(Side::Bottom), 0.0, 6.0),
        (Element::Axis(Side::Left), -4.0, 0.0),
    ] {
        assert_eq!(
            config.nudge(element.clone(), &measure, dx, dy),
            NudgeResult::Moved,
            "{element:?}"
        );
    }
    for scale in [1.0f32, 2.0] {
        let img = renderer
            .export_rgba(
                renderer::ExportSource::chart(&noted, &series),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        // The note's white box at its anchor, over the plot.
        let (cx, cy) = chrome_px(noted.config(), 3.5, 5.0, scale);
        let reach = (20.0 * scale) as i64;
        let white = (-reach..=reach).any(|dy| {
            (-reach..=reach).any(|dx| {
                let (x, y) = ((cx as i64 + dx) as u32, (cy as i64 + dy) as u32);
                pixel(&img, x, y).iter().all(|c| *c > 240)
            })
        });
        assert!(white, "the note's white box over the edge at {scale}x");
        let before = export(&mut renderer, &base, &series, scale);
        let after = export(&mut renderer, &dragged, &series, scale);
        assert!(
            before.rgba != after.rgba,
            "the drags moved something at {scale}x"
        );
        for ((x, y), _) in ON_EDGES {
            let at = chrome_px(base.config(), x, y, scale);
            assert_eq!(
                px_at(&after, at),
                px_at(&before, at),
                "({x}, {y}) at {scale}x"
            );
        }
    }
}

/// The legend shows the edge series as a line in its colour.
#[test]
fn the_legend_shows_the_edges() {
    let edges = edges(EdgeSeries::new("nodes", BLUE, 3.0));
    let symbol = renderer::legend::series_legend_entry(&edges, None);
    assert!(
        symbol
            .iter()
            .any(|segment| format!("{segment:?}").contains("b: 1.0")),
        "{symbol:?}"
    );
}

// ───── Sizes past any cap (rule 10) ─────────────────────────────────────────

/// Six million edges, past STRING's 5.4 million human links, draw from
/// `f32` index columns and the pick answers the last one; the series
/// reports every edge drawn.
#[test]
fn six_million_edges_draw_and_pick_the_last() {
    const N: usize = 6_000_000;
    const NODES_N: usize = 20_000;
    let mut renderer = renderer_with_pool(512 * 1024 * 1024);
    renderer
        .enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    // Nodes on a 200 × 100 lattice over 0..10 × 0..10; edge k joins node
    // k mod 20000 to its right neighbour (the last column to the first).
    let xs: Vec<f32> = (0..NODES_N).map(|i| (i % 200) as f32 * 0.05).collect();
    let ys: Vec<f32> = (0..NODES_N).map(|i| (i / 200) as f32 * 0.1).collect();
    let src: Vec<f32> = (0..N).map(|k| (k % NODES_N) as f32).collect();
    let dst: Vec<f32> = (0..N)
        .map(|k| {
            let i = k % NODES_N;
            (if i % 200 == 199 { i - 199 } else { i + 1 }) as f32
        })
        .collect();
    renderer.upsert_column("nx", &xs).unwrap();
    renderer.upsert_column("ny", &ys).unwrap();
    renderer.upsert_column("src", &src).unwrap();
    renderer.upsert_column("dst", &dst).unwrap();
    drop((xs, ys, src, dst));
    let mut chart = chart(None);
    let mut node_series = nodes(CLEAR);
    if let DataRenderType::Xy(xy) = &mut node_series.render_type {
        xy.scatter.as_mut().unwrap().point_size = 0.0;
    }
    let series = vec![
        edges(EdgeSeries::new("nodes", BLUE, 1.0).with_gap_px(0.0)),
        node_series,
    ];
    let id = renderer
        .register_chart(chart.config().clone(), series.clone())
        .unwrap();
    assert_eq!(
        renderer
            .chart(id)
            .unwrap()
            .series_draw_info("edges")
            .unwrap()
            .drawn_count,
        N as u64
    );
    let start = std::time::Instant::now();
    let img = export(&mut renderer, &chart, &series, 1.0);
    println!(
        "{N} edges: export at 1x in {:.1} ms",
        start.elapsed().as_secs_f64() * 1e3
    );
    save_probe("six-million", &img);
    // The top row of nodes is joined: blue between its nodes.
    let top = px_at(&img, data_to_pxf(&chart, 5.025, 9.9, 1.0));
    assert!(
        top[2] > 200 && top[3] > 200,
        "the top row is drawn: {top:?}"
    );
    renderer.chart_mut(id).unwrap().remove().unwrap();

    // Zoomed onto the top row between two nodes: the row's edge and the
    // last row's (which wraps from the row's end to its start) both lie
    // there, and the pick answers the later, the last edge.
    let last = N - 1;
    chart.set_x_range(5.0, 5.05);
    chart.set_y_range(9.85, 9.95);
    let id = renderer
        .register_chart(chart.config().clone(), series)
        .unwrap();
    let start = std::time::Instant::now();
    let at = data_to_pxf(&chart, 5.025, 9.9, 1.0);
    let hit = pick_at(&mut renderer, id, at, 1.0, 2.0);
    println!(
        "{N} edges: pick in {:.1} ms",
        start.elapsed().as_secs_f64() * 1e3
    );
    assert_eq!(expect_edge(hit, "last"), last);
    renderer.chart_mut(id).unwrap().remove().unwrap();
}

/// A streamed edge column is refused (rule 8).
#[cfg(feature = "streaming")]
#[test]
fn a_streamed_column_is_refused() {
    let mut renderer = renderer();
    upload(&mut renderer, &[(0, 1)]);
    renderer
        .register_streamed_columns(vec![renderer::StreamColumn {
            id: "st_dst".into(),
            len: 10,
            revision: 1,
            encoding: renderer::StreamEncoding::ScalarF32,
            replay: renderer::StreamReplay::RandomAccess,
            statistics: renderer::StreamStatistics::Unknown,
        }])
        .unwrap();
    let mut streamed = scene(EdgeSeries::new("nodes", BLUE, 2.0));
    streamed[0].y_column = "st_dst".into();
    match renderer.register_chart(chart(None).config().clone(), streamed) {
        Err(FiggyError::InvalidSeriesConfig { kind, .. }) => {
            assert_eq!(kind, RuleKind::StreamedEdges)
        }
        other => panic!("expected the streamed refusal, got {:?}", other.map(|_| ())),
    }
}

/// A picked edge's outline and a row set's outlines are as wide in
/// logical pixels in a 2x export as at 1x: `picked_data` widths arrive
/// scaled with the config and are not scaled again.
#[test]
fn edge_highlights_keep_their_width_at_2x() {
    let mut renderer = renderer();
    upload(&mut renderer, &[(0, 1), (2, 3)]);
    harness::check_highlight_scales(
        "edges",
        &mut renderer,
        chart(None).config(),
        &edges(EdgeSeries::new("nodes", BLUE, 2.0)),
        &[nodes(CLEAR)],
        renderer::PickedDataRef::Edge {
            source_id: None,
            series_id: "edges".into(),
            edge_index: 0,
        },
        Some(&[0, 1]),
    );
}

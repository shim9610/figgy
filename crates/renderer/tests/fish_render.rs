//! End-to-end verification of the fish series (#674), through the public
//! renderer API, the headless `export_rgba` and the typed GPU pick.
//!
//! The clones here hold their fractions over a last time segment, so the
//! bands are flat there and every assertion names the colour a band must
//! paint at a point its layout places exactly.
#![cfg(feature = "hierarchy")]

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::to8;
use test_gpu::shared_device;

use std::sync::Arc;

use renderer::layout::{ChartArea, Rect};
use renderer::{
    Chart, Color, DataRenderType, FiggyError, FishLayout, FishSeries, FishSource, PolygonCategory,
    PolygonColor, PolygonOutline, RasterImage, Renderer, RendererDevice, RuleKind, SeriesConfig,
    TREE_ROOT, encode_png,
};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;

const ROOT: f64 = TREE_ROOT as f64;

const GREY: Color = Color {
    r: 0.5,
    g: 0.5,
    b: 0.5,
    a: 1.0,
};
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
/// The panel export's background where nothing is drawn.
const CLEAR: Color = Color {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 0.0,
};
const WHITE: Color = Color {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 1.0,
};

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

/// Grid and legend off over `0..10 × 0..1`: the only ink besides the
/// bands is the deco frame and the white background.
fn chart() -> Chart {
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
    let mut chart = Chart::new(config);
    chart.set_x_range(0.0, 10.0);
    chart.set_y_range(0.0, 1.0);
    chart
}

/// The times of [`upload_scene`].
const TIMES: [f64; 4] = [0.0, 4.0, 8.0, 10.0];

/// A founder (row 0) with two children, A (row 1) and B (row 3), and A's
/// child A1 (row 2), over [`TIMES`]; the fractions are inclusive and hold
/// from time 8 to time 10. Each clone's category is its row.
fn upload_scene(renderer: &mut Renderer) {
    #[rustfmt::skip]
    let rows: &[f64] = &[
        ROOT, 1.0, 1.0, 1.0, 1.0,
        0.0,  0.0, 0.5, 0.8, 0.8,
        1.0,  0.0, 0.0, 0.4, 0.4,
        0.0,  0.0, 0.2, 0.1, 0.1,
    ];
    renderer
        .upsert_fish(
            "fish",
            &FishSource {
                rows: &rows,
                times: 4,
            },
        )
        .unwrap();
    let times: &[f64] = &TIMES;
    renderer.upsert_column("time", &times).unwrap();
    let clone: &[f64] = &[0.0, 1.0, 2.0, 3.0];
    renderer.upsert_column("clone", &clone).unwrap();
}

fn categories() -> PolygonColor {
    PolygonColor::Category {
        column: "clone".into(),
        categories: Arc::from([
            PolygonCategory::new("founder", GREY),
            PolygonCategory::new("A", RED),
            PolygonCategory::new("A1", GREEN),
            PolygonCategory::new("B", BLUE),
        ]),
    }
}

fn series(fish: FishSeries) -> SeriesConfig {
    SeriesConfig::new("clones", "time", "fish", DataRenderType::Fish(fish))
}

fn coloured(layout: FishLayout) -> SeriesConfig {
    series(
        FishSeries::new(WHITE)
            .with_color_by(categories())
            .with_layout(layout),
    )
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

fn data_to_px(chart: &Chart, x: f64, y: f64, scale: f64) -> (u32, u32) {
    let (x, y) = data_to_pxf(chart, x, y, scale);
    (x as u32, y as u32)
}

fn assert_colour(img: &RasterImage, px: (u32, u32), want: Color, tol: i32, what: &str) {
    let got = pixel(img, px.0, px.1);
    let expected = [to8(want.r), to8(want.g), to8(want.b), to8(want.a)];
    assert!(
        got.iter().zip(expected).all(|(g, e)| (*g - e).abs() <= tol),
        "{what} at px {px:?}: got {got:?}, expected {expected:?} (tol {tol})"
    );
}

fn probe_dir() -> String {
    let dir = std::env::var("FIGGY_PROBE_DIR")
        .unwrap_or_else(|_| env!("CARGO_TARGET_TMPDIR").to_string());
    std::fs::create_dir_all(&dir).expect("create probe directory");
    dir
}

fn save_probe(name: &str, img: &RasterImage) {
    let png = encode_png(img).expect("encode png");
    std::fs::write(format!("{}/probe_fish_{name}.png", probe_dir()), png).expect("write png");
}

/// The layout of [`upload_scene`] at time 9, each band's `(lower, upper)`:
/// founder, A, A1, B.
fn bands(layout: FishLayout) -> [(f64, f64); 4] {
    match layout {
        FishLayout::Centered => {
            // The founder's free room 0.1 in three gaps; A's 0.4 in two.
            let gap = 0.1 / 3.0;
            let a = gap;
            let a1 = a + 0.2;
            let b = a + 0.8 + gap;
            [(0.0, 1.0), (a, a + 0.8), (a1, a1 + 0.4), (b, b + 0.1)]
        }
        _ => [(0.0, 1.0), (0.0, 0.8), (0.0, 0.4), (0.8, 0.9)],
    }
}

/// The colour every band's middle and every gap paints at time 9.
fn assert_layout(img: &RasterImage, chart: &Chart, layout: FishLayout, scale: f64, what: &str) {
    let [founder, a, a1, b] = bands(layout);
    let at = |y: f64| data_to_px(chart, 9.0, y, scale);
    // A1 in A's lower part, A above it, B above A, the founder's own room
    // in every gap.
    assert_colour(
        img,
        at((a1.0 + a1.1) / 2.0),
        GREEN,
        2,
        &format!("{what}: A1"),
    );
    assert_colour(
        img,
        at((a1.1 + a.1) / 2.0),
        RED,
        2,
        &format!("{what}: A over A1"),
    );
    assert_colour(img, at((b.0 + b.1) / 2.0), BLUE, 2, &format!("{what}: B"));
    assert_colour(
        img,
        at((b.1 + founder.1) / 2.0),
        GREY,
        2,
        &format!("{what}: founder above B"),
    );
    if layout == FishLayout::Centered {
        assert_colour(
            img,
            at((a.0 + a1.0) / 2.0),
            RED,
            2,
            &format!("{what}: A below A1"),
        );
        assert_colour(
            img,
            at(a.0 / 2.0),
            GREY,
            2,
            &format!("{what}: founder below A"),
        );
        assert_colour(
            img,
            at((a.1 + b.0) / 2.0),
            GREY,
            2,
            &format!("{what}: founder between"),
        );
    }
}

#[test]
fn bands_nest_in_their_parents_in_both_layouts_at_1x_and_2x() {
    let mut renderer = renderer();
    upload_scene(&mut renderer);
    let chart = chart();
    for layout in [FishLayout::Centered, FishLayout::Stacked] {
        for scale in [1.0f32, 2.0] {
            let img = export(&mut renderer, &chart, &[coloured(layout)], scale);
            save_probe(&format!("{layout:?}_{scale}x"), &img);
            assert_layout(
                &img,
                &chart,
                layout,
                scale as f64,
                &format!("{layout:?} {scale}x"),
            );
        }
    }
}

fn kind<T: std::fmt::Debug>(result: renderer::Result<T>) -> RuleKind {
    match result {
        Err(FiggyError::InvalidSeriesConfig { kind, .. })
        | Err(FiggyError::InvalidConfig { kind, .. }) => kind,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// A fish column is laid out as the host's rows say or refused, before
/// anything is published.
#[test]
fn the_fish_source_is_refused_when_it_cannot_be_laid_out() {
    let mut renderer = renderer();
    let upsert = |renderer: &mut Renderer, rows: &[f64], times: usize| {
        let rows: &[f64] = rows;
        renderer.upsert_fish("bad", &FishSource { rows: &rows, times })
    };
    assert_eq!(kind(upsert(&mut renderer, &[], 2)), RuleKind::FishEmpty);
    assert_eq!(
        kind(upsert(&mut renderer, &[ROOT, 1.0], 1)),
        RuleKind::FishTimes
    );
    assert_eq!(
        kind(upsert(&mut renderer, &[ROOT, 1.0, 1.0, 0.0], 2)),
        RuleKind::FishRowsOrder
    );
    assert_eq!(
        kind(upsert(&mut renderer, &[0.0, 1.0, 1.0], 2)),
        RuleKind::FishFirstNotRoot
    );
    assert_eq!(
        kind(upsert(&mut renderer, &[0.5, 1.0, 1.0], 2)),
        RuleKind::FishParentIndex { row: 0 }
    );
    // Row 2 names row 3, after it: not pre-order.
    assert_eq!(
        kind(upsert(
            &mut renderer,
            &[ROOT, 1.0, 1.0, 0.0, 0.1, 0.1, 3.0, 0.1, 0.1, 0.0, 0.2, 0.2],
            2
        )),
        RuleKind::FishNotPreOrder { row: 2 }
    );
    assert_eq!(
        kind(upsert(&mut renderer, &[ROOT, 1.0, -0.5], 2)),
        RuleKind::FishFraction { row: 0, time: 1 }
    );
    assert_eq!(
        kind(upsert(&mut renderer, &[ROOT, 1.0, f64::NAN], 2)),
        RuleKind::FishFraction { row: 0, time: 1 }
    );
    // Two children of 0.6 in a clone of 1 at time 1.
    assert_eq!(
        kind(upsert(
            &mut renderer,
            &[ROOT, 1.0, 1.0, 0.0, 0.1, 0.6, 0.0, 0.1, 0.6],
            2
        )),
        RuleKind::FishChildrenExceed { row: 0, time: 1 }
    );
    // Children that add up to exactly their parent are laid out.
    upsert(
        &mut renderer,
        &[ROOT, 0.3, 0.3, 0.0, 0.1, 0.2, 0.0, 0.2, 0.1],
        2,
    )
    .unwrap();
    // A tree column's id is not a fish column's, and the other way round.
    renderer
        .upsert_tree(
            "tree",
            &renderer::TreeSource {
                parent: &[ROOT].as_slice(),
            },
        )
        .unwrap();
    assert!(matches!(
        kind(renderer.upsert_fish(
            "tree",
            &FishSource {
                rows: &[ROOT, 1.0, 1.0].as_slice(),
                times: 2
            }
        )),
        RuleKind::IdInUse { .. }
    ));
    assert!(matches!(
        kind(renderer.upsert_tree(
            "bad",
            &renderer::TreeSource {
                parent: &[ROOT].as_slice()
            }
        )),
        RuleKind::IdInUse { .. }
    ));
    assert!(renderer.remove_fish("bad").unwrap());
    assert!(!renderer.remove_fish("tree").unwrap());
}

/// A series reads a registered fish column, one time per time and one
/// colour row per clone, and refuses streamed columns (rule 8).
#[test]
fn registration_refuses_what_the_series_cannot_draw() {
    let mut renderer = renderer();
    upload_scene(&mut renderer);
    let config = || chart().config().clone();
    let id = renderer
        .register_chart(config(), vec![coloured(FishLayout::Centered)])
        .unwrap();
    assert_eq!(
        renderer
            .chart(id)
            .unwrap()
            .series_draw_info("clones")
            .unwrap()
            .drawn_count,
        4
    );
    renderer.chart_mut(id).unwrap().remove().unwrap();
    let mut missing = coloured(FishLayout::Centered);
    missing.y_column = "time".into();
    assert!(renderer.register_chart(config(), vec![missing]).is_err());
    renderer
        .upsert_column("time3", &[0.0, 1.0, 2.0].as_slice())
        .unwrap();
    let mut short = coloured(FishLayout::Centered);
    short.x_column = "time3".into();
    assert_eq!(
        kind(renderer.register_chart(config(), vec![short])),
        RuleKind::FishTimeColumn
    );
    let mut colours = coloured(FishLayout::Centered);
    colours.render_type = DataRenderType::Fish(FishSeries::new(WHITE).with_color_by(
        PolygonColor::Category {
            column: "time3".into(),
            categories: Arc::from([]),
        },
    ));
    assert_eq!(
        kind(renderer.register_chart(config(), vec![colours])),
        RuleKind::FishColumnLength
    );
    renderer
        .register_streamed_columns(vec![renderer::StreamColumn {
            id: "st_time".into(),
            len: 4,
            revision: 1,
            encoding: renderer::StreamEncoding::ScalarF32,
            replay: renderer::StreamReplay::RandomAccess,
            statistics: renderer::StreamStatistics::Unknown,
        }])
        .unwrap();
    let mut streamed = coloured(FishLayout::Centered);
    streamed.x_column = "st_time".into();
    assert_eq!(
        kind(renderer.register_chart(config(), vec![streamed])),
        RuleKind::StreamedFish
    );
}

/// The auto-fit spans the times and, from 0, the shared band.
#[test]
fn auto_fit_spans_the_times_and_the_band() {
    let mut renderer = renderer();
    upload_scene(&mut renderer);
    let mut chart = chart();
    let mut series = vec![coloured(FishLayout::Centered)];
    renderer.fit_ranges(&mut chart, &mut series).unwrap();
    let config = chart.config();
    let (x, y) = (&config.bottom_x, &config.left_y);
    assert!(
        x.min <= 0.0 && x.min > -2.0 && x.max >= 10.0 && x.max < 12.0,
        "{} {}",
        x.min,
        x.max
    );
    assert!(
        y.min <= 0.0 && y.min > -0.2 && y.max >= 1.0 && y.max < 1.2,
        "{} {}",
        y.min,
        y.max
    );
}

/// Before a clone emerges nothing of it is drawn; halfway to the time it
/// is first seen, it is a thin band growing from a point inside its parent.
#[test]
fn a_clone_emerges_from_a_point_inside_its_parent() {
    let mut renderer = renderer();
    upload_scene(&mut renderer);
    let chart = chart();
    let img = export(
        &mut renderer,
        &chart,
        &[coloured(FishLayout::Centered)],
        1.0,
    );
    // At time 0 only the founder has a fraction: A emerges at the middle of
    // the founder's band, B above it.
    let column = |x: f64| -> Vec<[i32; 4]> {
        (0..=100)
            .map(|k| {
                let (px, py) = data_to_px(&chart, x, k as f64 / 100.0, 1.0);
                pixel(&img, px, py.min(HEIGHT - 1))
            })
            .collect()
    };
    let red = [to8(1.0), 0, 0, 255];
    let green = [0, to8(1.0), 0, 255];
    assert!(!column(0.05).contains(&red), "A before it emerges");
    assert!(!column(4.0).contains(&green), "A1 before time 4");
    assert!(column(2.0).contains(&red), "A while it grows");
    assert!(column(6.0).contains(&green), "A1 while it grows");
}

/// Between the times each edge follows a monotone cubic through the sample
/// levels: a fraction that rises by the same step at every time draws a
/// straight edge, and one that turns stays between its two levels.
#[test]
fn edges_pass_through_every_sample_without_overshoot() {
    let mut renderer = renderer();
    #[rustfmt::skip]
    let rows: &[f64] = &[
        ROOT, 0.1, 0.3, 0.5, 0.7, 0.9, 0.5,
    ];
    renderer
        .upsert_fish(
            "fish",
            &FishSource {
                rows: &rows,
                times: 6,
            },
        )
        .unwrap();
    let times: &[f64] = &[0.0, 2.0, 4.0, 6.0, 8.0, 10.0];
    renderer.upsert_column("time", &times).unwrap();
    let chart = chart();
    let fish = series(FishSeries::new(RED).with_layout(FishLayout::Stacked));
    for scale in [1.0, 2.0] {
        let img = export(&mut renderer, &chart, std::slice::from_ref(&fish), scale);
        save_probe(&format!("curve_{scale}x"), &img);
        let s = f64::from(scale);
        // The upper edge at a quarter and three quarters of an interior
        // segment lies on the line through the samples, 0.35 and 0.65 (a
        // smooth step would sit at 0.331 and 0.669), and at the samples
        // on their levels.
        for (x, y) in [(2.5, 0.35), (5.5, 0.65), (2.0, 0.3), (6.0, 0.7)] {
            assert_colour(&img, data_to_px(&chart, x, y - 0.01, s), RED, 2, "below");
            assert_colour(&img, data_to_px(&chart, x, y + 0.01, s), CLEAR, 2, "above");
        }
        // Past the turn at time 8 the edge stays between 0.9 and 0.5.
        for k in 0..20 {
            let x = 8.0 + k as f64 * 0.1;
            assert_colour(&img, data_to_px(&chart, x, 0.93, s), CLEAR, 2, "overshoot");
            assert_colour(&img, data_to_px(&chart, x, 0.47, s), RED, 2, "undershoot");
        }
    }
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

fn pick_at(
    renderer: &mut Renderer,
    id: renderer::ChartId,
    (x, y): (f32, f32),
    scale: f32,
    max: f32,
) -> Option<renderer::PickedData> {
    renderer
        .chart_mut(id)
        .unwrap()
        .pick_data(pick_request(x, y, scale, max))
        .unwrap()
        .resolve()
        .block_on()
        .unwrap()
}

fn pick_data_point(
    renderer: &mut Renderer,
    id: renderer::ChartId,
    chart: &Chart,
    (x, y): (f64, f64),
    max: f32,
) -> Option<renderer::PickedData> {
    let (px, py) = data_to_pxf(chart, x, y, 1.0);
    pick_at(renderer, id, (px as f32, py as f32), 1.0, max)
}

fn expect_clone(hit: Option<renderer::PickedData>, what: &str) -> usize {
    match hit {
        Some(renderer::PickedData::Polygon {
            polygon_index,
            series_id,
            ..
        }) => {
            assert_eq!(series_id, "clones", "{what}");
            polygon_index
        }
        other => panic!("{what}: expected a clone, got {other:?}"),
    }
}

// ───── Interactions (rule 6) ────────────────────────────────────────────────

/// The pick answers the topmost band under the cursor, the clone row, in
/// both layouts; nothing above the shared band.
#[test]
fn picks_answer_the_clone_the_band_paints() {
    let mut renderer = picking_renderer();
    upload_scene(&mut renderer);
    let mut chart = chart();
    chart.set_y_range(0.0, 1.5);
    for layout in [FishLayout::Centered, FishLayout::Stacked] {
        let id = renderer
            .register_chart(chart.config().clone(), vec![coloured(layout)])
            .unwrap();
        let [founder, a, a1, b] = bands(layout);
        let mut at = |y: f64| pick_data_point(&mut renderer, id, &chart, (9.0, y), 0.0);
        assert_eq!(expect_clone(at((a1.0 + a1.1) / 2.0), "A1"), 2);
        assert_eq!(expect_clone(at((a1.1 + a.1) / 2.0), "A"), 1);
        assert_eq!(expect_clone(at((b.0 + b.1) / 2.0), "B"), 3);
        assert_eq!(expect_clone(at((b.1 + founder.1) / 2.0), "founder"), 0);
        assert_eq!(at(1.3), None, "{layout:?}: above the band");
        renderer.chart_mut(id).unwrap().remove().unwrap();
    }
}

/// The outline strokes both edges of every band; an outline-only series
/// picks on its edges only.
#[test]
fn the_outline_strokes_the_band_edges() {
    let mut renderer = picking_renderer();
    upload_scene(&mut renderer);
    let chart = chart();
    let outlined = series(
        FishSeries::new(WHITE)
            .with_color_by(categories())
            .with_outline(Some(
                PolygonOutline::new(2.0).with_color(Some(Color::BLACK)),
            )),
    );
    let [_, a, a1, b] = bands(FishLayout::Centered);
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(
            &mut renderer,
            &chart,
            std::slice::from_ref(&outlined),
            scale,
        );
        save_probe(&format!("outline_{scale}x"), &img);
        for y in [a.1, b.0] {
            let (px, py) = data_to_pxf(&chart, 9.0, y, s);
            let dark = (-1..=1).any(|d: i32| {
                pixel(&img, px as u32, (py as i32 + d) as u32)[..3]
                    .iter()
                    .all(|c| *c < 60)
            });
            assert!(dark, "{scale}x edge at {y}");
        }
        assert_colour(
            &img,
            data_to_px(&chart, 9.0, (a1.1 + a.1) / 2.0, s),
            RED,
            2,
            "fill inside",
        );
    }
    let edges_only = series(
        FishSeries::new(Color::BLACK)
            .with_fill_opacity(0.0)
            .with_outline(Some(PolygonOutline::new(2.0))),
    );
    let id = renderer
        .register_chart(chart.config().clone(), vec![edges_only])
        .unwrap();
    assert_eq!(
        pick_data_point(&mut renderer, id, &chart, (9.0, (b.0 + b.1) / 2.0), 0.0),
        None,
        "inside an outline-only band"
    );
    assert_eq!(
        expect_clone(
            pick_data_point(&mut renderer, id, &chart, (9.0, b.0), 2.0),
            "on B's lower edge"
        ),
        3
    );
}

/// A value colouring maps each clone's value through the colourbar.
#[test]
fn values_colour_clones_through_the_colourbar() {
    let mut renderer = renderer();
    upload_scene(&mut renderer);
    let mut chart = chart();
    let mut bar = renderer::default::default_colorbar_options();
    bar.colormap = renderer::ColorMap::Custom {
        stops: vec![RED, BLUE],
    };
    bar.axis.min = 0.0;
    bar.axis.max = 3.0;
    bar.axis.major_spacing = 1.0;
    chart.config_mut().colorbar = Some(bar);
    let valued = series(FishSeries::new(WHITE).with_color_by(PolygonColor::Value {
        column: "clone".into(),
    }));
    let img = export(&mut renderer, &chart, &[valued], 1.0);
    let [_, _, _, b] = bands(FishLayout::Centered);
    assert_colour(&img, data_to_px(&chart, 9.0, 0.985, 1.0), RED, 2, "value 0");
    assert_colour(
        &img,
        data_to_px(&chart, 9.0, (b.0 + b.1) / 2.0, 1.0),
        BLUE,
        2,
        "value 3",
    );
}

/// The picked clone's bands are stroked in the highlight colour and
/// `step_selection` walks the clones in row order.
#[test]
fn the_highlight_strokes_the_picked_clone_and_steps() {
    let mut renderer = renderer();
    upload_scene(&mut renderer);
    let highlight = Color {
        r: 1.0,
        g: 0.5,
        b: 0.0,
        a: 1.0,
    };
    let series = vec![coloured(FishLayout::Centered)];
    let selected = |index: usize| {
        let mut chart = chart();
        chart.config_mut().picked_data = Some(
            renderer::DataSelectionsConfig::new()
                .with_refs(vec![renderer::PickedDataRef::Polygon {
                    source_id: None,
                    series_id: "clones".into(),
                    polygon_index: index,
                }])
                .with_highlight_color(highlight)
                .with_outline_width_px(3.0),
        );
        chart
    };
    let [_, a, a1, b] = bands(FishLayout::Centered);
    let near = |img: &RasterImage, chart: &Chart, y: f64, s: f64| {
        let (px, py) = data_to_pxf(chart, 9.0, y, s);
        let want = [to8(1.0), to8(0.5), 0];
        (-2..=2).any(|d: i32| {
            let got = pixel(img, px as u32, (py as i32 + d) as u32);
            got[..3].iter().zip(want).all(|(g, e)| (*g - e).abs() <= 8)
        })
    };
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let chart = selected(1);
        let img = export(&mut renderer, &chart, &series, scale);
        save_probe(&format!("highlight_{scale}x"), &img);
        assert!(near(&img, &chart, a.0, s), "{scale}x A's lower edge");
        assert!(near(&img, &chart, a.1, s), "{scale}x A's upper edge");
        assert!(!near(&img, &chart, b.0, s), "{scale}x B is not stroked");
        assert!(
            !near(&img, &chart, (a1.0 + a1.1) / 2.0, s),
            "{scale}x inside"
        );
    }
    let id = renderer
        .register_chart(selected(1).config().clone(), series.clone())
        .unwrap();
    assert!(
        renderer
            .chart_mut(id)
            .unwrap()
            .step_selection(1, 0)
            .unwrap()
    );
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
        .clone()
        .unwrap()
        .refs;
    assert!(
        matches!(
            &refs[0],
            renderer::PickedDataRef::Polygon {
                polygon_index: 3,
                ..
            }
        ),
        "{refs:?}"
    );
    // Clamped at the last clone.
    assert!(
        !renderer
            .chart_mut(id)
            .unwrap()
            .step_selection(1, 0)
            .unwrap()
    );
    let img = export_registered(&mut renderer, id, 1.0);
    assert!(near(&img, &chart(), b.1, 1.0), "stepped to B");
    renderer.chart_mut(id).unwrap().remove().unwrap();
}

/// A new upload of the fish column redraws the registered chart (SSOT
/// invalidation), and its JSON reads back as the same series.
#[test]
fn a_new_upload_redraws_and_the_series_round_trips() {
    let mut renderer = renderer();
    upload_scene(&mut renderer);
    let chart = chart();
    let id = renderer
        .register_chart(chart.config().clone(), vec![coloured(FishLayout::Stacked)])
        .unwrap();
    let img = export_registered(&mut renderer, id, 1.0);
    assert_colour(&img, data_to_px(&chart, 9.0, 0.2, 1.0), GREEN, 2, "before");
    // A1 gone, B larger.
    #[rustfmt::skip]
    let rows: &[f64] = &[
        ROOT, 1.0, 1.0, 1.0, 1.0,
        0.0,  0.0, 0.5, 0.8, 0.8,
        1.0,  0.0, 0.0, 0.0, 0.0,
        0.0,  0.0, 0.2, 0.2, 0.2,
    ];
    renderer
        .upsert_fish(
            "fish",
            &FishSource {
                rows: &rows,
                times: 4,
            },
        )
        .unwrap();
    let img = export_registered(&mut renderer, id, 1.0);
    assert_colour(&img, data_to_px(&chart, 9.0, 0.2, 1.0), RED, 2, "after: A");
    assert_colour(
        &img,
        data_to_px(&chart, 9.0, 0.95, 1.0),
        BLUE,
        2,
        "after: B",
    );
    renderer.chart_mut(id).unwrap().remove().unwrap();

    let series = coloured(FishLayout::Stacked);
    let json = serde_json::to_string(&series).unwrap();
    let back: SeriesConfig = serde_json::from_str(&json).unwrap();
    assert_eq!(back, series);
    let a = export(&mut renderer, &chart, &[series], 2.0);
    let b = export(&mut renderer, &chart, &[back], 2.0);
    assert!(a.rgba == b.rgba, "the read-back series draws the same");
}

fn axis_px(
    config: &renderer::Config,
    y_axis: &renderer::config::AxisOptions,
    x: f64,
    y: f64,
    scale: f32,
) -> (u32, u32) {
    let da = config.scaled(scale).data_area().unwrap().0;
    let fx = renderer::layout::axis_fraction(x, &config.scaled(scale).bottom_x, da.width as f32);
    let fy = renderer::layout::axis_fraction(y, y_axis, da.height as f32);
    (
        (da.x as f64 + da.width as f64 * f64::from(fx)) as u32,
        (da.y as f64 + da.height as f64 * (1.0 - f64::from(fy))) as u32,
    )
}

fn chrome_px(config: &renderer::Config, x: f64, y: f64, scale: f32) -> (u32, u32) {
    axis_px(config, &config.left_y, x, y, scale)
}

/// A moved and resized plot area, an overlay layer and a subplot cell each
/// draw and pick the bands where their axes put them, at 1x and 2x.
#[test]
fn plot_area_drags_overlays_and_subplots_draw_and_pick() {
    use renderer::layout::{Element, NudgeResult, Side};
    let mut renderer = picking_renderer();
    upload_scene(&mut renderer);
    let series = vec![coloured(FishLayout::Stacked)];
    let inside = [((9.0, 0.2), 2usize, GREEN), ((9.0, 0.85), 3, BLUE)];
    let check = |renderer: &mut Renderer,
                 id: renderer::ChartId,
                 img: &RasterImage,
                 at: (u32, u32),
                 scale: f32,
                 height: u32,
                 want: (usize, Color),
                 what: &str| {
        assert_colour(img, at, want.1, 2, what);
        let request = renderer::GpuPickRequest::new(
            [at.0 as f32 + 0.5, at.1 as f32 + 0.5],
            Rect {
                x: 0,
                y: 0,
                width: (WIDTH as f32 * scale).round() as u32,
                height: (height as f32 * scale).round() as u32,
            },
            scale,
            0.0,
        );
        let hit = renderer
            .chart_mut(id)
            .unwrap()
            .pick_data(request)
            .unwrap()
            .resolve()
            .block_on()
            .unwrap();
        assert_eq!(expect_clone(hit, what), want.0, "{what}");
    };

    let mut moved = chart();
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
        for ((x, y), clone, colour) in inside {
            let at = chrome_px(moved.config(), x, y, scale);
            check(
                &mut renderer,
                id,
                &img,
                at,
                scale,
                HEIGHT,
                (clone, colour),
                &format!("moved {scale}x"),
            );
        }
    }
    renderer.chart_mut(id).unwrap().remove().unwrap();

    let mut over = chart();
    let mut overlay = renderer::OverlayLayer::new().with_series(vec!["clones".into()]);
    overlay.y_axis.min = -1.0;
    overlay.y_axis.max = 2.0;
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
        for ((x, y), clone, colour) in inside {
            let at = axis_px(over.config(), &axis, x, y, scale);
            check(
                &mut renderer,
                id,
                &img,
                at,
                scale,
                HEIGHT,
                (clone, colour),
                &format!("overlay {scale}x"),
            );
        }
    }
    renderer.chart_mut(id).unwrap().remove().unwrap();

    let parent = chart();
    let mut cell = chart().config().clone();
    cell.chart_area = ChartArea(Rect {
        x: 0,
        y: HEIGHT,
        width: WIDTH,
        height: HEIGHT,
    });
    let mut document = parent.config().clone();
    document.subplots.push(
        renderer::Subplot::new(cell.clone(), &["clones"]).with_text_scale(Default::default()),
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
        for ((x, y), clone, colour) in inside {
            let at = chrome_px(&cell, x, y, scale);
            check(
                &mut renderer,
                id,
                &img,
                at,
                scale,
                2 * HEIGHT,
                (clone, colour),
                &format!("subplot {scale}x"),
            );
        }
    }
    renderer.chart_mut(id).unwrap().remove().unwrap();
}

/// An annotation draws over the bands, and dragging the title, the legend
/// and the axis titles leaves the bands where they were.
#[test]
fn annotations_and_decoration_drags_leave_the_bands_in_place() {
    use renderer::layout::{Element, NudgeResult, Side};
    use renderer::{Anchor, Annotation, AnnotationKind, BoxStyle};
    let mut renderer = renderer();
    upload_scene(&mut renderer);
    let series = vec![coloured(FishLayout::Centered)];
    let mut noted = chart();
    noted.config_mut().annotations.items = vec![Annotation::new(AnnotationKind::Text {
        anchor: Anchor::Data { x: 6.0, y: 0.5 },
        text: renderer::text::RichText::plain("TP53", Color::BLACK, 14.0, ""),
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
    let plain = chart();
    let mut dragged = chart();
    let measure = renderer::CpuTextMeasure::for_style(&dragged.config().draw_style);
    let config = dragged.config_mut();
    for (element, dx, dy) in [
        (Element::AxisLabel(Side::Left), -6.0, 0.0),
        (Element::AxisLabel(Side::Bottom), 0.0, 6.0),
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
        let (cx, cy) = chrome_px(noted.config(), 6.0, 0.5, scale);
        let reach = (20.0 * scale) as i64;
        let white = (-reach..=reach).any(|dy| {
            (-reach..=reach).any(|dx| {
                let (x, y) = ((cx as i64 + dx) as u32, (cy as i64 + dy) as u32);
                pixel(&img, x, y).iter().all(|c| *c > 240)
            })
        });
        assert!(white, "the note's white box over the bands at {scale}x");
        let before = export(&mut renderer, &plain, &series, scale);
        let after = export(&mut renderer, &dragged, &series, scale);
        assert!(
            before.rgba != after.rgba,
            "the drags moved something at {scale}x"
        );
        for (x, y) in [(9.0, 0.2), (9.0, 0.95), (2.0, 0.5)] {
            let at = chrome_px(plain.config(), x, y, scale);
            assert_eq!(
                pixel(&after, at.0, at.1),
                pixel(&before, at.0, at.1),
                "({x}, {y}) at {scale}x"
            );
        }
    }
}

// ───── Sizes past any cap (rule 10) ─────────────────────────────────────────

/// A million clones under one founder (a lineage-tracking scale) register,
/// draw and pick the last clone; the series reports every clone drawn.
#[test]
fn a_million_clones_draw_and_pick_the_last() {
    const N: usize = 1_000_000;
    let mut renderer = renderer_with_pool(512 * 1024 * 1024);
    renderer
        .enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    // The founder holds 1 at both times; its N - 1 children share half of
    // it evenly.
    let f = 0.5 / (N - 1) as f64;
    let mut rows = Vec::with_capacity(3 * N);
    rows.extend_from_slice(&[ROOT, 1.0, 1.0]);
    for _ in 1..N {
        rows.extend_from_slice(&[0.0, f, f]);
    }
    let start = std::time::Instant::now();
    renderer
        .upsert_fish(
            "fish",
            &FishSource {
                rows: &rows,
                times: 2,
            },
        )
        .unwrap();
    println!(
        "{N} clones: upsert in {:.1} ms",
        start.elapsed().as_secs_f64() * 1e3
    );
    drop(rows);
    renderer
        .upsert_column("time", &[0.0, 10.0].as_slice())
        .unwrap();
    let mut chart = chart();
    let series = vec![series(FishSeries::new(BLUE))];
    let id = renderer
        .register_chart(chart.config().clone(), series.clone())
        .unwrap();
    assert_eq!(
        renderer
            .chart(id)
            .unwrap()
            .series_draw_info("clones")
            .unwrap()
            .drawn_count,
        N as u64
    );
    let start = std::time::Instant::now();
    let img = export(&mut renderer, &chart, &series, 1.0);
    println!(
        "{N} clones: export at 1x in {:.1} ms",
        start.elapsed().as_secs_f64() * 1e3
    );
    save_probe("million", &img);
    renderer.chart_mut(id).unwrap().remove().unwrap();

    // Zoomed onto the last clone's band, the pick answers it.
    let k = (N - 1) as f64;
    let gap = 0.5 / (k + 1.0);
    let lower = gap * k + (k - 1.0) * f;
    chart.set_y_range(lower - f, lower + 2.0 * f);
    let id = renderer
        .register_chart(chart.config().clone(), series)
        .unwrap();
    let start = std::time::Instant::now();
    let hit = pick_data_point(&mut renderer, id, &chart, (5.0, lower + 0.5 * f), 0.0);
    println!(
        "{N} clones: pick in {:.1} ms",
        start.elapsed().as_secs_f64() * 1e3
    );
    assert_eq!(expect_clone(hit, "last"), N - 1);
    renderer.chart_mut(id).unwrap().remove().unwrap();
}

/// A row set a fish series highlights (#651) strokes each named clone's
/// bands: at 1x exactly as picking it does, at 2x too (picked or not);
/// a row past the clones draws nothing, and `selected_rows` reports a
/// picked clone's row.
#[test]
fn highlighted_clones_draw_as_picked_clones() {
    let mut renderer = renderer();
    upload_scene(&mut renderer);
    let rows = vec![1u32, 99, 3];
    renderer
        .upsert_row_set("sel", &renderer::RowSetSource { rows: &rows })
        .unwrap();
    let series = coloured(FishLayout::Centered);
    let linked_series = series.clone().with_highlight_rows(Some("sel".into()));
    let mut picked_chart = chart();
    picked_chart.config_mut().picked_data = Some(
        renderer::DataSelectionsConfig::new().with_refs(
            [1, 3]
                .into_iter()
                .map(|polygon_index| renderer::PickedDataRef::Polygon {
                    source_id: None,
                    series_id: "clones".into(),
                    polygon_index,
                })
                .collect(),
        ),
    );
    let mut picked_none = chart();
    picked_none.config_mut().picked_data = Some(renderer::DataSelectionsConfig::new());
    let picked = renderer
        .register_chart(picked_chart.config().clone(), vec![series.clone()])
        .unwrap();
    let linked = renderer
        .register_chart(chart().config().clone(), vec![linked_series.clone()])
        .unwrap();
    // The same look, with the chart's own (empty) selection.
    let linked_look = renderer
        .register_chart(picked_none.config().clone(), vec![linked_series])
        .unwrap();
    let plain = renderer
        .register_chart(chart().config().clone(), vec![series])
        .unwrap();
    for scale in [1.0, 2.0] {
        let want = export_registered(&mut renderer, picked, scale);
        let bare = export_registered(&mut renderer, plain, scale);
        let got = export_registered(&mut renderer, linked, scale);
        save_probe(&format!("row_set_{scale}x"), &got);
        assert!(
            want.rgba != bare.rgba,
            "the picked clones are stroked at {scale}x"
        );
        assert!(
            got.rgba != bare.rgba,
            "the highlighted clones are stroked at {scale}x"
        );
        assert!(
            want.rgba == export_registered(&mut renderer, linked_look, scale).rgba,
            "highlighted clones draw as picked clones at {scale}x"
        );
        if scale == 1.0 {
            assert!(want.rgba == got.rgba, "the default look at 1x");
        }
    }
    assert_eq!(
        renderer
            .chart(picked)
            .unwrap()
            .selected_rows("clones")
            .unwrap()
            .collect::<Vec<_>>(),
        [1, 3]
    );
}

/// A picked clone's outline and a row set's outlines are as wide in
/// logical pixels in a 2x export as at 1x: `picked_data` widths arrive
/// scaled with the config and are not scaled again.
#[test]
fn clone_highlights_keep_their_width_at_2x() {
    let mut renderer = renderer();
    upload_scene(&mut renderer);
    harness::check_highlight_scales(
        "fish",
        &mut renderer,
        chart().config(),
        &coloured(FishLayout::Centered),
        &[],
        renderer::PickedDataRef::Polygon {
            source_id: None,
            series_id: "clones".into(),
            polygon_index: 1,
        },
        Some(&[1, 3]),
    );
}

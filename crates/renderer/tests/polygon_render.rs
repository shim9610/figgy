//! End-to-end verification of the polygon series (#650), through the public
//! renderer API, the headless `export_rgba` and the typed GPU pick.
//!
//! Every polygon here is axis-aligned or has a known pixel-space geometry,
//! so each assertion names the colour the series must paint at a point and
//! the coverage a CPU reference computes for an antialiased edge pixel.
#![cfg(feature = "polygon")]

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
    Chart, Color, ColorBarOptions, ColorMap, DataRenderType, FiggyError, PolygonCategory,
    PolygonColor, PolygonOutline, PolygonSeries, RaggedSource, RasterImage, Renderer,
    RendererDevice, RuleKind, SeriesConfig, encode_png,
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
const BLACK_FILL: Color = Color {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};
const NAN_PAINT: Color = Color {
    r: 1.0,
    g: 0.0,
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

fn colorbar(z_min: f64, z_max: f64) -> ColorBarOptions {
    let mut bar = renderer::default::default_colorbar_options();
    bar.colormap = ColorMap::Custom {
        stops: vec![RED, GREEN],
    };
    bar.nan_color = NAN_PAINT;
    bar.axis.min = z_min;
    bar.axis.max = z_max;
    bar.axis.major_spacing = (z_max - z_min) / 5.0;
    bar
}

/// Grid and legend off over `0..10 × 0..10`: the only non-polygon ink is
/// the black deco frame.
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

/// Upload polygons as the ragged column `px` (x values, one group per
/// polygon) and the column `py`. Each polygon is a list of rings; rings are
/// joined by a NaN vertex.
fn upload(renderer: &mut Renderer, polygons: &[&[&[(f64, f64)]]]) {
    let (mut xs, mut ys, mut offsets) = (Vec::new(), Vec::new(), vec![0.0]);
    for rings in polygons {
        for (k, ring) in rings.iter().enumerate() {
            if k > 0 {
                xs.push(f64::NAN);
                ys.push(f64::NAN);
            }
            for &(x, y) in ring.iter() {
                xs.push(x);
                ys.push(y);
            }
        }
        offsets.push(xs.len() as f64);
    }
    renderer
        .upsert_ragged(
            "px",
            &RaggedSource {
                values: &xs,
                offsets: &offsets,
            },
        )
        .unwrap();
    renderer.upsert_column("py", &ys).unwrap();
}

fn square(x0: f64, y0: f64, x1: f64, y1: f64) -> [(f64, f64); 4] {
    [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

fn series(polygons: PolygonSeries) -> SeriesConfig {
    SeriesConfig::new("poly", "px", "py", DataRenderType::Polygons(polygons))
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

fn pixel_at(img: &RasterImage, at: (u32, u32)) -> [i32; 4] {
    pixel(img, at.0, at.1)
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
    let got = pixel_at(img, px);
    let expected = [to8(want.r), to8(want.g), to8(want.b), to8(want.a)];
    assert!(
        got.iter().zip(expected).all(|(g, e)| (*g - e).abs() <= tol),
        "{what} at px {px:?}: got {got:?}, expected {expected:?} (tol {tol})"
    );
}

/// Whether some pixel within `reach` of `at` is `want` within `tol`: an
/// outline pixel, wherever the stroke's centre falls in the pixel grid.
fn assert_colour_near(
    img: &RasterImage,
    at: (f64, f64),
    reach: i32,
    want: Color,
    tol: i32,
    what: &str,
) {
    let expected = [to8(want.r), to8(want.g), to8(want.b), to8(want.a)];
    let (cx, cy) = (at.0.floor() as i32, at.1.floor() as i32);
    let found = (-reach..=reach).any(|dy| {
        (-reach..=reach).any(|dx| {
            let got = pixel(img, (cx + dx) as u32, (cy + dy) as u32);
            got.iter().zip(expected).all(|(g, e)| (*g - e).abs() <= tol)
        })
    });
    assert!(found, "{what}: no {expected:?} within {reach} px of {at:?}");
}

fn probe_dir() -> String {
    let dir = std::env::var("FIGGY_PROBE_DIR")
        .unwrap_or_else(|_| env!("CARGO_TARGET_TMPDIR").to_string());
    std::fs::create_dir_all(&dir).expect("create probe directory");
    dir
}

fn save_probe(name: &str, img: &RasterImage) {
    let png = encode_png(img).expect("encode png");
    std::fs::write(format!("{}/probe_polygon_{name}.png", probe_dir()), png).expect("write png");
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

/// The pick at the centre of the pixel of data `(x, y)` at 1x.
fn pick_data_point(
    renderer: &mut Renderer,
    id: renderer::ChartId,
    chart: &Chart,
    (x, y): (f64, f64),
    max: f32,
) -> Option<renderer::PickedData> {
    let (px, py) = data_to_px(chart, x, y, 1.0);
    pick_at(renderer, id, (px as f32 + 0.5, py as f32 + 0.5), 1.0, max)
}

fn expect_polygon(hit: Option<renderer::PickedData>, what: &str) -> usize {
    match hit {
        Some(renderer::PickedData::Polygon { polygon_index, .. }) => polygon_index,
        other => panic!("{what}: expected a polygon, got {other:?}"),
    }
}

/// The square `1..5 × 1..5` with the hole `2..4 × 2..4`, and the square
/// `6..9 × 2..8`.
fn holed_scene(renderer: &mut Renderer) {
    upload(
        renderer,
        &[
            &[&square(1.0, 1.0, 5.0, 5.0), &square(2.0, 2.0, 4.0, 4.0)],
            &[&square(6.0, 2.0, 9.0, 8.0)],
        ],
    );
}

// ───── Fill, holes, colour ──────────────────────────────────────────────────

/// The even-odd fill paints the ring and leaves its hole as the background,
/// at 1x and 2x.
#[test]
fn a_ring_inside_a_polygon_is_a_hole_at_1x_and_2x() {
    let mut renderer = renderer();
    holed_scene(&mut renderer);
    let chart = chart(None);
    let series = [series(PolygonSeries::new(BLUE))];
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let blank = export(&mut renderer, &chart, &[], scale);
        let img = export(&mut renderer, &chart, &series, scale);
        save_probe(&format!("holed-{scale}x"), &img);
        for (x, y) in [(1.5, 1.5), (4.5, 3.0), (3.0, 4.5), (7.5, 5.0), (6.2, 7.8)] {
            assert_colour(
                &img,
                data_to_px(&chart, x, y, s),
                BLUE,
                1,
                &format!("{scale}x ({x}, {y})"),
            );
        }
        for (x, y) in [(3.0, 3.0), (2.2, 3.8), (5.5, 5.0), (0.5, 0.5), (9.5, 9.0)] {
            let at = data_to_px(&chart, x, y, s);
            assert_eq!(
                pixel_at(&img, at),
                pixel_at(&blank, at),
                "{scale}x ({x}, {y}) untouched"
            );
        }
    }
}

/// The ring order and orientation do not matter: a hole drawn clockwise
/// first and the outer ring second paint the same image.
#[test]
fn ring_order_and_orientation_do_not_change_the_fill() {
    let mut renderer = renderer();
    let chart = chart(None);
    let series = [series(PolygonSeries::new(BLUE))];
    holed_scene(&mut renderer);
    let first = export(&mut renderer, &chart, &series, 1.0);
    let mut hole = square(2.0, 2.0, 4.0, 4.0);
    hole.reverse();
    upload(
        &mut renderer,
        &[
            &[&hole, &square(1.0, 1.0, 5.0, 5.0)],
            &[&square(6.0, 2.0, 9.0, 8.0)],
        ],
    );
    let second = export(&mut renderer, &chart, &series, 1.0);
    let differing = first
        .rgba
        .chunks(4)
        .zip(second.rgba.chunks(4))
        .filter(|(a, b)| a.iter().zip(b.iter()).any(|(a, b)| a.abs_diff(*b) > 1))
        .count();
    assert_eq!(differing, 0, "pixels differing by more than 1");
}

/// The covered fraction of pixel `(px, py)` (the square `px..px + 1`) by
/// the polygon `verts` in pixel space, by 64 × 64 samples and even-odd.
fn supersampled_coverage(verts: &[(f64, f64)], px: u32, py: u32) -> f64 {
    const N: u32 = 64;
    let mut inside = 0u32;
    for j in 0..N {
        for i in 0..N {
            let x = f64::from(px) + (f64::from(i) + 0.5) / f64::from(N);
            let y = f64::from(py) + (f64::from(j) + 0.5) / f64::from(N);
            let mut odd = false;
            for k in 0..verts.len() {
                let (a, b) = (verts[k], verts[(k + 1) % verts.len()]);
                if (a.1 > y) != (b.1 > y) && x < a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0) {
                    odd = !odd;
                }
            }
            inside += u32::from(odd);
        }
    }
    f64::from(inside) / f64::from(N * N)
}

/// Antialiasing is area coverage: an edge pixel of a slanted edge blends
/// the fill over the background by the fraction of the pixel the polygon
/// covers, as a 64 × 64 CPU supersampling of the pixel measures it.
#[test]
fn edge_pixels_blend_by_the_covered_area() {
    let mut renderer = renderer();
    let tri = [(1.0, 1.0), (9.0, 1.0), (1.0, 8.3)];
    upload(&mut renderer, &[&[&tri]]);
    let chart = chart(None);
    let series = [series(PolygonSeries::new(BLACK_FILL))];
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let blank = export(&mut renderer, &chart, &[], scale);
        let img = export(&mut renderer, &chart, &series, scale);
        let verts = [
            data_to_pxf(&chart, tri[0].0, tri[0].1, s),
            data_to_pxf(&chart, tri[1].0, tri[1].1, s),
            data_to_pxf(&chart, tri[2].0, tri[2].1, s),
        ];
        let (a, b) = (verts[1], verts[2]);
        let (mut checked, mut partial, mut worst) = (0, 0, 0.0f64);
        for k in 1..40 {
            let t = f64::from(k) / 40.0;
            let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            for (dx, dy) in [(0i32, 0i32), (1, 0), (0, 1), (-1, 0), (0, -1)] {
                let (px, py) = (
                    (x.floor() as i32 + dx) as u32,
                    (y.floor() as i32 + dy) as u32,
                );
                let coverage = supersampled_coverage(&verts, px, py);
                let bg = pixel(&blank, px, py);
                let got = pixel(&img, px, py);
                // Black over the background: each channel is bg × (1 - c).
                let want = f64::from(bg[0]) * (1.0 - coverage);
                worst = worst.max((f64::from(got[0]) - want).abs());
                checked += 1;
                partial += usize::from(coverage > 0.05 && coverage < 0.95);
            }
        }
        assert!(checked > 100 && partial > 30, "{checked} {partial}");
        assert!(worst <= 4.0, "{scale}x: worst channel error {worst}");
    }
}

/// Later polygons paint over earlier ones, each in its category colour; an
/// index without a category, or NaN, takes the series colour.
#[test]
fn categories_colour_polygons_in_painter_order() {
    let mut renderer = renderer();
    upload(
        &mut renderer,
        &[
            &[&square(1.0, 1.0, 5.0, 5.0)],
            &[&square(3.0, 3.0, 7.0, 7.0)],
            &[&square(7.5, 1.0, 9.0, 2.5)],
            &[&square(7.5, 7.5, 9.0, 9.0)],
        ],
    );
    renderer
        .upsert_column("cat", &vec![1.0, 0.0, 7.0, f64::NAN])
        .unwrap();
    let categories: Arc<[PolygonCategory]> = Arc::from([
        PolygonCategory::new("first", RED),
        PolygonCategory::new("second", GREEN),
    ]);
    let chart = chart(None);
    let series = [series(PolygonSeries::new(BLUE).with_color_by(
        PolygonColor::Category {
            column: "cat".into(),
            categories,
        },
    ))];
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut renderer, &chart, &series, scale);
        save_probe(&format!("categories-{scale}x"), &img);
        let at = |x, y| data_to_px(&chart, x, y, s);
        assert_colour(&img, at(2.0, 2.0), GREEN, 1, "polygon 0");
        assert_colour(&img, at(4.0, 4.0), RED, 1, "overlap: polygon 1 on top");
        assert_colour(&img, at(6.0, 6.0), RED, 1, "polygon 1");
        assert_colour(&img, at(8.2, 1.7), BLUE, 1, "index past the table");
        assert_colour(&img, at(8.2, 8.2), BLUE, 1, "NaN index");
    }
}

/// A value colouring maps each polygon's value through the colourbar; a
/// NaN value paints `nan_color`.
#[test]
fn values_colour_polygons_through_the_colourbar() {
    let mut renderer = renderer();
    upload(
        &mut renderer,
        &[
            &[&square(1.0, 1.0, 3.0, 3.0)],
            &[&square(4.0, 1.0, 6.0, 3.0)],
            &[&square(7.0, 1.0, 9.0, 3.0)],
        ],
    );
    renderer
        .upsert_column("val", &vec![0.0, 3.0, f64::NAN])
        .unwrap();
    let bar = colorbar(0.0, 6.0);
    let chart = chart(Some(bar.clone()));
    let series = [series(PolygonSeries::new(BLUE).with_color_by(
        PolygonColor::Value {
            column: "val".into(),
        },
    ))];
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut renderer, &chart, &series, scale);
        save_probe(&format!("values-{scale}x"), &img);
        let at = |x, y| data_to_px(&chart, x, y, s);
        assert_colour(&img, at(2.0, 2.0), bar.color_for_z(0.0), 2, "value 0");
        assert_colour(&img, at(5.0, 2.0), bar.color_for_z(3.0), 2, "value 3");
        assert_colour(&img, at(8.0, 2.0), NAN_PAINT, 1, "NaN value");
    }
}

/// An outline-only series (fill opacity 0) strokes the rings, its holes
/// included, and leaves the insides as they were.
#[test]
fn an_outline_only_series_strokes_every_ring() {
    let mut renderer = renderer();
    holed_scene(&mut renderer);
    let chart = chart(None);
    let series = [series(
        PolygonSeries::new(BLUE)
            .with_fill_opacity(0.0)
            .with_outline(Some(PolygonOutline::new(3.0).with_color(Some(RED)))),
    )];
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let blank = export(&mut renderer, &chart, &[], scale);
        let img = export(&mut renderer, &chart, &series, scale);
        save_probe(&format!("outline-{scale}x"), &img);
        for (x, y) in [
            (1.0, 3.0),
            (5.0, 3.0),
            (3.0, 1.0),
            (2.0, 3.0),
            (4.0, 3.0),
            (3.0, 4.0),
            (6.0, 5.0),
        ] {
            assert_colour_near(
                &img,
                data_to_pxf(&chart, x, y, s),
                1,
                RED,
                8,
                &format!("{scale}x edge ({x}, {y})"),
            );
        }
        for (x, y) in [(1.5, 1.5), (3.0, 3.0), (7.5, 5.0)] {
            let at = data_to_px(&chart, x, y, s);
            assert_eq!(
                pixel_at(&img, at),
                pixel_at(&blank, at),
                "{scale}x inside ({x}, {y})"
            );
        }
    }
}

/// A polygon with fewer than three placed vertices draws nothing.
#[test]
fn degenerate_polygons_draw_nothing() {
    let mut renderer = renderer();
    let empty: [(f64, f64); 0] = [];
    upload(
        &mut renderer,
        &[&[&[(1.0, 1.0), (5.0, 5.0)]], &[&[(6.0, 6.0)]], &[&empty]],
    );
    let chart = chart(None);
    let blank = export(&mut renderer, &chart, &[], 1.0);
    let img = export(
        &mut renderer,
        &chart,
        &[series(
            PolygonSeries::new(BLUE).with_outline(Some(PolygonOutline::new(2.0))),
        )],
        1.0,
    );
    assert!(img.rgba == blank.rgba, "a degenerate polygon drew ink");
}

// ───── Registration ─────────────────────────────────────────────────────────

/// Registration refuses what the series cannot draw, naming the rule.
#[test]
fn registration_refuses_what_the_series_cannot_draw() {
    let mut renderer = renderer();
    holed_scene(&mut renderer);
    let reason = |result: renderer::Result<renderer::ChartId>| match result {
        Err(FiggyError::InvalidSeriesConfig { kind, .. }) => kind,
        other => panic!("expected InvalidSeriesConfig, got {other:?}"),
    };
    let plain = || series(PolygonSeries::new(BLUE));
    let id = renderer
        .register_chart(chart(None).config().clone(), vec![plain()])
        .unwrap();
    renderer.chart_mut(id).unwrap().remove().unwrap();
    // The y column is one vertex short.
    renderer.upsert_column("py_short", &vec![1.0; 5]).unwrap();
    let mut short = plain();
    short.y_column = "py_short".into();
    assert_eq!(
        reason(renderer.register_chart(chart(None).config().clone(), vec![short])),
        RuleKind::PolygonVertices
    );
    // x is a plain column, not a ragged one.
    let mut flat = plain();
    flat.x_column = "py".into();
    assert_eq!(
        reason(renderer.register_chart(chart(None).config().clone(), vec![flat])),
        RuleKind::PolygonVertices
    );
    // Three values for two polygons.
    renderer
        .upsert_column("val3", &vec![1.0, 2.0, 3.0])
        .unwrap();
    let valued = series(PolygonSeries::new(BLUE).with_color_by(PolygonColor::Value {
        column: "val3".into(),
    }));
    assert_eq!(
        reason(renderer.register_chart(
            chart(Some(colorbar(0.0, 1.0))).config().clone(),
            vec![valued]
        )),
        RuleKind::PolygonColumnLength
    );
    // A value colouring without a colourbar.
    renderer.upsert_column("val2", &vec![1.0, 2.0]).unwrap();
    let valued = series(PolygonSeries::new(BLUE).with_color_by(PolygonColor::Value {
        column: "val2".into(),
    }));
    let error = renderer
        .register_chart(chart(None).config().clone(), vec![valued])
        .unwrap_err();
    assert!(
        matches!(
            &error,
            FiggyError::InvalidSeriesConfig {
                kind: RuleKind::PolygonNeedsColorbar,
                ..
            } | FiggyError::InvalidConfig {
                kind: RuleKind::PolygonNeedsColorbar,
                ..
            }
        ),
        "{error}"
    );
}

/// A streamed column is refused at registration (rule 8).
#[test]
fn a_streamed_column_is_refused() {
    let mut renderer = renderer();
    holed_scene(&mut renderer);
    renderer
        .register_streamed_columns(vec![renderer::StreamColumn {
            id: "st_y".into(),
            len: 10,
            revision: 1,
            encoding: renderer::StreamEncoding::ScalarF32,
            replay: renderer::StreamReplay::RandomAccess,
            statistics: renderer::StreamStatistics::Unknown,
        }])
        .unwrap();
    let mut streamed = series(PolygonSeries::new(BLUE));
    streamed.y_column = "st_y".into();
    match renderer.register_chart(chart(None).config().clone(), vec![streamed]) {
        Err(FiggyError::InvalidSeriesConfig { kind, .. }) => {
            assert_eq!(kind, RuleKind::StreamedPolygons)
        }
        other => panic!("expected the streamed refusal, got {:?}", other.map(|_| ())),
    }
}

/// The auto-fit covers every vertex, the NaN ring separators aside.
#[test]
fn auto_fit_covers_every_vertex() {
    let mut renderer = renderer();
    upload(
        &mut renderer,
        &[
            &[&square(-3.0, 2.0, 1.0, 4.0), &square(-2.0, 2.5, 0.0, 3.5)],
            &[&square(5.0, -7.0, 12.0, 1.0)],
        ],
    );
    let mut chart = chart(None);
    let mut series = vec![series(PolygonSeries::new(BLUE))];
    renderer.fit_ranges(&mut chart, &mut series).unwrap();
    let config = chart.config();
    let (x, y) = (&config.bottom_x, &config.left_y);
    assert!(
        x.min <= -3.0 && x.min > -6.0 && x.max >= 12.0 && x.max < 15.0,
        "{} {}",
        x.min,
        x.max
    );
    assert!(
        y.min <= -7.0 && y.min > -10.0 && y.max >= 4.0 && y.max < 7.0,
        "{} {}",
        y.min,
        y.max
    );
}

// ───── Interactions (rule 6) ────────────────────────────────────────────────

/// The pick answers the polygon whose fill covers the cursor, the later of
/// two overlapping ones, nothing in a hole, the edge within the pick
/// distance outside, and only the outline of an outline-only series.
#[test]
fn picks_answer_where_the_polygons_paint() {
    let mut renderer = picking_renderer();
    upload(
        &mut renderer,
        &[
            &[&square(1.0, 1.0, 5.0, 5.0), &square(2.0, 2.0, 4.0, 4.0)],
            &[&square(4.0, 4.0, 8.0, 8.0)],
        ],
    );
    let chart = chart(None);
    let filled = vec![series(PolygonSeries::new(BLUE))];
    let id = renderer
        .register_chart(chart.config().clone(), filled)
        .unwrap();
    let at =
        |renderer: &mut Renderer, x, y, max| pick_data_point(renderer, id, &chart, (x, y), max);
    assert_eq!(expect_polygon(at(&mut renderer, 1.5, 1.5, 0.0), "ring"), 0);
    assert_eq!(
        expect_polygon(at(&mut renderer, 4.5, 4.5, 0.0), "overlap"),
        1
    );
    assert_eq!(
        expect_polygon(at(&mut renderer, 7.0, 7.0, 0.0), "second"),
        1
    );
    assert_eq!(at(&mut renderer, 3.0, 3.0, 0.0), None, "hole");
    assert_eq!(at(&mut renderer, 9.0, 2.0, 4.0), None, "off");
    // Within reach of the edge, outside the fill: the edge distance answers.
    let (ex, ey) = data_to_pxf(&chart, 8.0, 6.0, 1.0);
    let hit = pick_at(&mut renderer, id, (ex as f32 + 3.0, ey as f32), 1.0, 5.0);
    match hit {
        Some(renderer::PickedData::Polygon {
            series_id,
            polygon_index,
            distance_px,
            ..
        }) => {
            assert_eq!(series_id.as_str(), "poly");
            assert_eq!(polygon_index, 1);
            assert!((distance_px - 3.0).abs() < 1.0, "{distance_px}");
        }
        other => panic!("near the edge: {other:?}"),
    }
    renderer.chart_mut(id).unwrap().remove().unwrap();

    let outline = vec![series(
        PolygonSeries::new(BLUE)
            .with_fill_opacity(0.0)
            .with_outline(Some(PolygonOutline::new(2.0))),
    )];
    let id = renderer
        .register_chart(chart.config().clone(), outline)
        .unwrap();
    assert_eq!(
        pick_data_point(&mut renderer, id, &chart, (6.0, 6.0), 2.0),
        None,
        "outline-only inside"
    );
    let (ex, ey) = data_to_pxf(&chart, 8.0, 6.0, 1.0);
    let hit = pick_at(&mut renderer, id, (ex as f32 + 0.5, ey as f32), 1.0, 2.0);
    assert_eq!(expect_polygon(hit, "on the outline"), 1);
    renderer.chart_mut(id).unwrap().remove().unwrap();
}

/// The picked highlight strokes the selected polygon's rings in the
/// highlight colour and leaves its inside and the other polygon unchanged;
/// `step_selection` moves it to the next polygon.
#[test]
fn the_highlight_strokes_the_picked_polygon_and_steps() {
    let mut renderer = renderer();
    holed_scene(&mut renderer);
    let highlight = Color {
        r: 1.0,
        g: 0.5,
        b: 0.0,
        a: 1.0,
    };
    let series = vec![series(PolygonSeries::new(BLUE))];
    let selected = |index: usize| {
        let mut chart = chart(None);
        chart.config_mut().picked_data = Some(
            renderer::DataSelectionsConfig::new()
                .with_refs(vec![renderer::PickedDataRef::Polygon {
                    source_id: None,
                    series_id: "poly".into(),
                    polygon_index: index,
                }])
                .with_highlight_color(highlight)
                .with_outline_width_px(3.0),
        );
        chart
    };
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let before = export(&mut renderer, &chart(None), &series, scale);
        let chart = selected(0);
        let img = export(&mut renderer, &chart, &series, scale);
        save_probe(&format!("highlight-{scale}x"), &img);
        // On the outer and the inner ring.
        for (x, y) in [(1.0, 3.0), (3.0, 5.0), (2.0, 3.0), (3.0, 4.0)] {
            assert_colour_near(
                &img,
                data_to_pxf(&chart, x, y, s),
                1,
                highlight,
                8,
                &format!("{scale}x ring ({x}, {y})"),
            );
        }
        for (x, y) in [(1.5, 1.5), (3.0, 3.0), (7.5, 5.0), (6.0, 5.0)] {
            let at = data_to_px(&chart, x, y, s);
            assert_eq!(
                pixel_at(&img, at),
                pixel_at(&before, at),
                "{scale}x ({x}, {y}) unchanged"
            );
        }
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
            renderer::PickedDataRef::Polygon {
                polygon_index: 1,
                ..
            }
        ),
        "{refs:?}"
    );
    let img = export_registered(&mut renderer, id, 1.0);
    assert_colour_near(
        &img,
        data_to_pxf(&chart(None), 9.0, 5.0, 1.0),
        1,
        highlight,
        8,
        "stepped to polygon 1",
    );
    renderer.chart_mut(id).unwrap().remove().unwrap();
}

/// The polygons a row set highlights (#651) are stroked exactly as the
/// same polygons picked, at 1x and 2x; a row past the series draws
/// nothing, and a hidden selection layer hides the highlight.
#[test]
fn highlighted_rows_stroke_as_picked_polygons() {
    let mut renderer = renderer();
    holed_scene(&mut renderer);
    let rows = [0u32, 1, 7];
    renderer
        .upsert_row_set("sel", &renderer::RowSetSource { rows: &&rows[..] })
        .unwrap();
    let look = renderer::DataSelectionsConfig::new()
        .with_highlight_color(GREEN)
        .with_outline_width_px(3.0);
    let plain = vec![series(PolygonSeries::new(BLUE))];
    let mut highlighted = plain.clone();
    highlighted[0].highlight_rows = Some("sel".into());
    let mut picked = chart(None);
    picked.config_mut().picked_data = Some(
        look.clone().with_refs(
            (0..2)
                .map(|polygon_index| renderer::PickedDataRef::Polygon {
                    source_id: None,
                    series_id: "poly".into(),
                    polygon_index,
                })
                .collect(),
        ),
    );
    let mut linked = chart(None);
    linked.config_mut().picked_data = Some(look.clone());
    let mut hidden = chart(None);
    hidden.config_mut().picked_data = Some(look.with_visible(false));
    for scale in [1.0f32, 2.0] {
        let want = export(&mut renderer, &picked, &plain, scale);
        let before = export(&mut renderer, &chart(None), &plain, scale);
        assert!(
            want.rgba != before.rgba,
            "the picked strokes draw at {scale}x"
        );
        let got = export(&mut renderer, &linked, &highlighted, scale);
        assert!(
            got.rgba == want.rgba,
            "highlighted polygons stroke as picked ones at {scale}x"
        );
        let got = export(&mut renderer, &hidden, &highlighted, scale);
        assert!(
            got.rgba == before.rgba,
            "a hidden layer hides the highlight at {scale}x"
        );
    }
}

/// Polygons long enough for the edge index (more than
/// `POLYGON_INDEX_CHUNK + 1` vertices) take the indexed selection entry:
/// highlighted rows stroke there as the picked ones do too, at 1x and 2x.
#[test]
fn highlighted_long_polygons_stroke_as_picked_ones() {
    let mut renderer = renderer();
    let ring = |cx: f64, cy: f64| -> Vec<(f64, f64)> {
        (0..96)
            .map(|k| {
                let a = k as f64 * std::f64::consts::TAU / 96.0;
                (cx + 1.5 * a.cos(), cy + 1.5 * a.sin())
            })
            .collect()
    };
    let (a, b, c) = (ring(2.5, 2.5), ring(7.5, 2.5), ring(5.0, 7.5));
    upload(&mut renderer, &[&[&a], &[&b], &[&c]]);
    let rows = [2u32, 0];
    renderer
        .upsert_row_set("sel", &renderer::RowSetSource { rows: &&rows[..] })
        .unwrap();
    let look = renderer::DataSelectionsConfig::new()
        .with_highlight_color(GREEN)
        .with_outline_width_px(3.0);
    let plain = vec![series(PolygonSeries::new(BLUE))];
    let mut highlighted = plain.clone();
    highlighted[0].highlight_rows = Some("sel".into());
    let mut picked = chart(None);
    picked.config_mut().picked_data = Some(
        look.clone().with_refs(
            rows.iter()
                .map(|&row| renderer::PickedDataRef::Polygon {
                    source_id: None,
                    series_id: "poly".into(),
                    polygon_index: row as usize,
                })
                .collect(),
        ),
    );
    let mut linked = chart(None);
    linked.config_mut().picked_data = Some(look);
    for scale in [1.0f32, 2.0] {
        let want = export(&mut renderer, &picked, &plain, scale);
        let before = export(&mut renderer, &chart(None), &plain, scale);
        assert!(
            want.rgba != before.rgba,
            "the picked strokes draw at {scale}x"
        );
        let got = export(&mut renderer, &linked, &highlighted, scale);
        save_probe(&format!("polygon_long_highlight_{scale}x"), &got);
        assert!(
            got.rgba == want.rgba,
            "highlighted long polygons stroke as picked ones at {scale}x"
        );
    }
}

/// A new upload of the vertex column redraws the registered chart (SSOT
/// invalidation): the polygon moves with its data.
#[test]
fn a_new_upload_moves_the_polygon() {
    let mut renderer = renderer();
    upload(&mut renderer, &[&[&square(1.0, 1.0, 3.0, 3.0)]]);
    let chart = chart(None);
    let id = renderer
        .register_chart(
            chart.config().clone(),
            vec![series(PolygonSeries::new(BLUE))],
        )
        .unwrap();
    let img = export_registered(&mut renderer, id, 1.0);
    assert_colour(&img, data_to_px(&chart, 2.0, 2.0, 1.0), BLUE, 1, "before");
    renderer
        .upsert_column("py", &vec![6.0, 6.0, 8.0, 8.0])
        .unwrap();
    let img = export_registered(&mut renderer, id, 1.0);
    assert_colour(&img, data_to_px(&chart, 2.0, 7.0, 1.0), BLUE, 1, "after");
    assert_ne!(
        pixel_at(&img, data_to_px(&chart, 2.0, 2.0, 1.0)),
        [0, 0, 255, 255],
        "the old place is empty"
    );
    renderer.chart_mut(id).unwrap().remove().unwrap();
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
/// draw and pick the polygons where their axes put them, at 1x and 2x.
#[test]
fn plot_area_drags_overlays_and_subplots_draw_and_pick() {
    use renderer::layout::{Element, NudgeResult, Side};
    let mut renderer = picking_renderer();
    holed_scene(&mut renderer);
    let series = vec![series(PolygonSeries::new(BLUE))];
    let inside = [((1.5, 1.5), 0usize), ((7.5, 5.0), 1)];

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
        for ((x, y), want) in inside {
            let at = chrome_px(moved.config(), x, y, scale);
            assert_colour(&img, at, BLUE, 1, &format!("moved ({x}, {y}) {scale}x"));
            let hit = pick_at(
                &mut renderer,
                id,
                (at.0 as f32 + 0.5, at.1 as f32 + 0.5),
                scale,
                0.0,
            );
            assert_eq!(expect_polygon(hit, "moved"), want);
        }
    }
    renderer.chart_mut(id).unwrap().remove().unwrap();

    // An overlay layer with its own y axis.
    let mut over = chart(None);
    let mut overlay = renderer::OverlayLayer::new().with_series(vec!["poly".into()]);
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
        for ((x, y), want) in inside {
            let at = axis_px(over.config(), &axis, x, y, scale);
            assert_colour(&img, at, BLUE, 1, &format!("overlay ({x}, {y}) {scale}x"));
            let hit = pick_at(
                &mut renderer,
                id,
                (at.0 as f32 + 0.5, at.1 as f32 + 0.5),
                scale,
                0.0,
            );
            assert_eq!(expect_polygon(hit, "overlay"), want);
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
    document
        .subplots
        .push(renderer::Subplot::new(cell.clone(), &["poly"]).with_text_scale(Default::default()));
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
        for ((x, y), want) in inside {
            let at = chrome_px(&cell, x, y, scale);
            assert_colour(&img, at, BLUE, 1, &format!("subplot ({x}, {y}) {scale}x"));
            let request = renderer::GpuPickRequest::new(
                [at.0 as f32 + 0.5, at.1 as f32 + 0.5],
                Rect {
                    x: 0,
                    y: 0,
                    width: (WIDTH as f32 * scale).round() as u32,
                    height: (2.0 * HEIGHT as f32 * scale).round() as u32,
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
            assert_eq!(expect_polygon(hit, "subplot"), want);
        }
    }
    renderer.chart_mut(id).unwrap().remove().unwrap();
}

/// An annotation draws over the polygons, and dragging the axis titles
/// leaves the polygons where they were.
#[test]
fn annotations_and_decoration_drags_leave_the_polygons_in_place() {
    use renderer::layout::{Element, NudgeResult, Side};
    use renderer::{Anchor, Annotation, AnnotationKind, BoxStyle};
    let mut renderer = renderer();
    holed_scene(&mut renderer);
    let series = vec![series(PolygonSeries::new(BLUE))];
    let mut noted = chart(None);
    noted.config_mut().annotations.items = vec![Annotation::new(AnnotationKind::Text {
        anchor: Anchor::Data { x: 7.5, y: 5.0 },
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
    let plain = chart(None);
    let mut dragged = chart(None);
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
        let (cx, cy) = chrome_px(noted.config(), 7.5, 5.0, scale);
        let reach = (20.0 * scale) as i64;
        let white = (-reach..=reach).any(|dy| {
            (-reach..=reach).any(|dx| {
                let (x, y) = ((cx as i64 + dx) as u32, (cy as i64 + dy) as u32);
                pixel(&img, x, y).iter().all(|c| *c > 240)
            })
        });
        assert!(white, "the note's white box over the polygon at {scale}x");

        let before = export(&mut renderer, &plain, &series, scale);
        let after = export(&mut renderer, &dragged, &series, scale);
        assert!(
            before.rgba != after.rgba,
            "the drags moved something at {scale}x"
        );
        for (x, y) in [(1.5, 1.5), (3.0, 3.0), (7.5, 5.0)] {
            let at = chrome_px(plain.config(), x, y, scale);
            assert_eq!(
                pixel_at(&after, at),
                pixel_at(&before, at),
                "({x}, {y}) at {scale}x"
            );
        }
    }
}

// ───── Sizes past any cap (rule 10) ─────────────────────────────────────────

/// Two million polygons draw to the last one, which the pick answers; the
/// series reports every polygon drawn.
#[test]
fn two_million_polygons_draw_and_pick_the_last() {
    const N: usize = 2_000_000;
    const COLS: usize = 2000;
    let mut renderer = renderer_with_pool(512 * 1024 * 1024);
    renderer
        .enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    // A 2000 × 1000 grid of small triangles over 0..10 × 0..10: triangle p
    // sits in cell (p mod 2000, p / 2000).
    let (cell_w, cell_h) = (10.0 / COLS as f64, 10.0 / (N / COLS) as f64);
    let mut xs = Vec::with_capacity(3 * N);
    let mut ys = Vec::with_capacity(3 * N);
    let mut offsets = Vec::with_capacity(N + 1);
    offsets.push(0.0);
    for p in 0..N {
        let (x0, y0) = ((p % COLS) as f64 * cell_w, (p / COLS) as f64 * cell_h);
        xs.extend_from_slice(&[x0, x0 + cell_w, x0]);
        ys.extend_from_slice(&[y0, y0, y0 + cell_h]);
        offsets.push(xs.len() as f64);
    }
    renderer
        .upsert_ragged(
            "px",
            &RaggedSource {
                values: &xs,
                offsets: &offsets,
            },
        )
        .unwrap();
    renderer.upsert_column("py", &ys).unwrap();
    drop((xs, ys, offsets));
    let mut chart = chart(None);
    let series = vec![series(PolygonSeries::new(BLUE))];
    let id = renderer
        .register_chart(chart.config().clone(), series.clone())
        .unwrap();
    assert_eq!(
        renderer
            .chart(id)
            .unwrap()
            .series_draw_info("poly")
            .unwrap()
            .drawn_count,
        N as u64
    );
    let start = std::time::Instant::now();
    let img = export(&mut renderer, &chart, &series, 1.0);
    println!(
        "{N} polygons: export at 1x in {:.1} ms",
        start.elapsed().as_secs_f64() * 1e3
    );
    save_probe("two-million", &img);
    // The top rows, the last polygons, are drawn: each triangle covers
    // about 2 % of a pixel, and the ~44 over a pixel darken its red and
    // green channels by about 60 % (blue over white).
    let top = pixel_at(&img, data_to_px(&chart, 5.0, 9.9, 1.0));
    assert!(
        top[0] < 160 && top[2] > 240,
        "the top row is drawn: {top:?}"
    );
    renderer.chart_mut(id).unwrap().remove().unwrap();

    // Zoomed onto the last cell, the pick answers the last polygon.
    let (x0, y0) = ((COLS - 1) as f64 * cell_w, (N / COLS - 1) as f64 * cell_h);
    chart.set_x_range(x0, x0 + cell_w);
    chart.set_y_range(y0, y0 + cell_h);
    let id = renderer
        .register_chart(chart.config().clone(), series)
        .unwrap();
    let start = std::time::Instant::now();
    let hit = pick_data_point(
        &mut renderer,
        id,
        &chart,
        (x0 + 0.2 * cell_w, y0 + 0.2 * cell_h),
        0.0,
    );
    println!(
        "{N} polygons: pick in {:.1} ms",
        start.elapsed().as_secs_f64() * 1e3
    );
    assert_eq!(expect_polygon(hit, "last"), N - 1);
    renderer.chart_mut(id).unwrap().remove().unwrap();
}

/// One polygon of a million vertices (a fine circle) fills its inside and
/// picks; its 100,001st category colours it, past any table size.
#[test]
fn a_million_vertex_polygon_and_a_hundred_thousand_categories() {
    const V: usize = 1_000_000;
    const C: usize = 100_001;
    let mut renderer = renderer_with_pool(256 * 1024 * 1024);
    renderer
        .enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    // A small circle, so the walk over a million edges stays cheap per
    // pixel: radius 0.15 around (5, 5).
    let (mut xs, mut ys) = (Vec::with_capacity(V), Vec::with_capacity(V));
    for k in 0..V {
        let a = std::f64::consts::TAU * k as f64 / V as f64;
        xs.push(5.0 + 0.15 * a.cos());
        ys.push(5.0 + 0.15 * a.sin());
    }
    renderer
        .upsert_ragged(
            "px",
            &RaggedSource {
                values: &xs,
                offsets: &vec![0.0, V as f64],
            },
        )
        .unwrap();
    renderer.upsert_column("py", &ys).unwrap();
    renderer
        .upsert_column("cat", &vec![(C - 1) as f64])
        .unwrap();
    let categories: Arc<[PolygonCategory]> = (0..C)
        .map(|k| PolygonCategory::new(format!("c{k}"), if k == C - 1 { GREEN } else { RED }))
        .collect();
    let chart = chart(None);
    let series = vec![series(PolygonSeries::new(BLUE).with_color_by(
        PolygonColor::Category {
            column: "cat".into(),
            categories,
        },
    ))];
    let id = renderer
        .register_chart(chart.config().clone(), series.clone())
        .unwrap();
    let start = std::time::Instant::now();
    let img = export(&mut renderer, &chart, &series, 1.0);
    println!(
        "{V} vertices: export at 1x in {:.1} ms",
        start.elapsed().as_secs_f64() * 1e3
    );
    save_probe("million-vertices", &img);
    assert_colour(
        &img,
        data_to_px(&chart, 5.0, 5.0, 1.0),
        GREEN,
        1,
        "the last category",
    );
    assert_eq!(
        expect_polygon(
            pick_data_point(&mut renderer, id, &chart, (5.0, 5.0), 0.0),
            "circle"
        ),
        0
    );
    renderer.chart_mut(id).unwrap().remove().unwrap();
}

// ───── Edge index ───────────────────────────────────────────────────────────

/// A circle a few pixels across of a million vertices: every pixel of its
/// outline lies within reach of tens of thousands of edges, so the walk
/// draws the runs smaller than a sixteenth of a pixel as their chords (Metal
/// reset the GPU on the full walk and returned an empty frame). The image
/// matches the same circle of 200 vertices, whose runs are walked edge by
/// edge, within one level, fill and outline, at 1x and 2x.
#[test]
fn a_small_circle_of_a_million_vertices_draws_as_a_coarse_one() {
    let draw = |vertices: usize, scale: f32| -> RasterImage {
        let mut renderer = renderer();
        let (mut xs, mut ys) = (Vec::with_capacity(vertices), Vec::with_capacity(vertices));
        for k in 0..vertices {
            let a = std::f64::consts::TAU * k as f64 / vertices as f64;
            xs.push(5.0 + 0.15 * a.cos());
            ys.push(5.0 + 0.15 * a.sin());
        }
        renderer
            .upsert_ragged(
                "px",
                &RaggedSource {
                    values: &xs,
                    offsets: &vec![0.0, vertices as f64],
                },
            )
            .unwrap();
        renderer.upsert_column("py", &ys).unwrap();
        let chart = chart(None);
        let series = vec![series(
            PolygonSeries::new(BLUE)
                .with_outline(Some(PolygonOutline::new(1.0).with_color(Some(RED)))),
        )];
        let img = export(&mut renderer, &chart, &series, scale);
        save_probe(&format!("small-circle-{vertices}-{scale}x"), &img);
        img
    };
    for scale in [1.0, 2.0] {
        let dense = draw(1_000_000, scale);
        let coarse = draw(200, scale);
        assert_eq!((dense.width, dense.height), (coarse.width, coarse.height));
        let worst = dense
            .rgba
            .iter()
            .zip(&coarse.rgba)
            .map(|(a, b)| (*a as i32 - *b as i32).abs())
            .max()
            .unwrap();
        assert!(
            worst <= 1,
            "{scale}x: the dense circle differs by {worst} levels"
        );
        let centre = data_to_px(&chart(None), 5.0, 5.0, scale as f64);
        assert_colour(&dense, centre, BLUE, 1, "the dense circle's centre");
    }
}

/// One polygon of many rings whose ends fall on, before and after the edge
/// index's runs (32 and 1,024 vertices): an outer star of 3,000 vertices, a
/// hole of 1,100, an island in the hole, a triangle and a two-vertex ring,
/// joined by one or two NaN vertices.
fn many_ring_polygon() -> Vec<(f64, f64)> {
    let mut verts = Vec::new();
    let ring = |verts: &mut Vec<(f64, f64)>, n: usize, f: &dyn Fn(f64) -> (f64, f64)| {
        for k in 0..n {
            verts.push(f(std::f64::consts::TAU * k as f64 / n as f64));
        }
    };
    let nan = (f64::NAN, f64::NAN);
    ring(&mut verts, 3_000, &|a| {
        let r = 3.6 + 0.4 * (a * 37.0).sin();
        (5.0 + r * a.cos(), 5.0 + r * a.sin())
    });
    verts.push(nan);
    ring(&mut verts, 1_100, &|a| {
        (5.0 + 1.6 * a.cos(), 5.0 + 1.6 * a.sin())
    });
    verts.push(nan);
    verts.push(nan);
    verts.extend(square(4.6, 4.6, 5.4, 5.4));
    verts.push(nan);
    verts.extend([(8.5, 8.5), (9.5, 8.5), (9.0, 9.6)]);
    verts.push(nan);
    verts.extend([(1.0, 9.0), (2.0, 9.5)]);
    verts
}

/// Upload `polygon` after `lead` vertices of a first polygon far outside
/// the view, so the polygon's vertices fall at other places in the edge
/// index's runs.
fn upload_shifted(renderer: &mut Renderer, polygon: &[(f64, f64)], lead: usize) {
    let mut xs = Vec::with_capacity(lead + polygon.len());
    let mut ys = Vec::with_capacity(lead + polygon.len());
    let mut offsets = vec![0.0];
    if lead > 0 {
        for k in 0..lead {
            let a = std::f64::consts::TAU * k as f64 / lead as f64;
            xs.push(-50.0 + a.cos());
            ys.push(-50.0 + a.sin());
        }
        offsets.push(lead as f64);
    }
    for &(x, y) in polygon {
        xs.push(x);
        ys.push(y);
    }
    offsets.push(xs.len() as f64);
    renderer
        .upsert_ragged(
            "px",
            &RaggedSource {
                values: &xs,
                offsets: &offsets,
            },
        )
        .unwrap();
    renderer.upsert_column("py", &ys).unwrap();
}

/// The edge index only skips edges that give a pixel nothing: the same
/// polygon draws byte-equal wherever its vertices fall in the index's
/// runs, with its fill, its outline and its picked highlight, at 1x and
/// 2x, and the pick answers it the same.
#[test]
fn the_edge_index_draws_the_same_pixels_wherever_the_runs_fall() {
    let mut renderer = picking_renderer();
    let polygon = many_ring_polygon();
    let chart = chart(None);
    let styled = || {
        series(
            PolygonSeries::new(BLUE)
                .with_fill_opacity(0.8)
                .with_outline(Some(PolygonOutline::new(3.0).with_color(Some(BLACK_FILL)))),
        )
    };
    let mut reference: Vec<RasterImage> = Vec::new();
    for lead in [0usize, 1, 17, 31, 32, 33, 1_000, 1_023, 1_025] {
        upload_shifted(&mut renderer, &polygon, lead);
        let index = usize::from(lead > 0);
        let mut selected = Chart::new(chart.config().clone());
        selected.config_mut().picked_data = Some(
            renderer::DataSelectionsConfig::new()
                .with_refs(vec![renderer::PickedDataRef::Polygon {
                    source_id: None,
                    series_id: "poly".into(),
                    polygon_index: index,
                }])
                .with_outline_width_px(2.0),
        );
        let series = [styled()];
        for (k, scale) in [1.0f32, 2.0].into_iter().enumerate() {
            let img = export(&mut renderer, &chart, &series, scale);
            let highlighted = export(&mut renderer, &selected, &series, scale);
            if lead == 0 {
                save_probe(&format!("index-runs-{scale}x"), &img);
                assert_colour(
                    &img,
                    data_to_px(&chart, 5.0, 7.5, f64::from(scale)),
                    Color { a: 0.8, ..BLUE },
                    40,
                    "the ring's fill",
                );
                assert_ne!(
                    pixel_at(&img, data_to_px(&chart, 4.0, 5.0, f64::from(scale))),
                    pixel_at(&img, data_to_px(&chart, 5.0, 7.5, f64::from(scale))),
                    "the hole"
                );
                assert_ne!(img.rgba, highlighted.rgba, "the highlight draws");
                reference.push(img);
                reference.push(highlighted);
            } else {
                assert!(
                    img.rgba == reference[2 * k].rgba,
                    "{lead} leading vertices at {scale}x: the fill moved"
                );
                assert!(
                    highlighted.rgba == reference[2 * k + 1].rgba,
                    "{lead} leading vertices at {scale}x: the highlight moved"
                );
            }
        }
        let id = renderer
            .register_chart(chart.config().clone(), vec![styled()])
            .unwrap();
        assert_eq!(
            expect_polygon(
                pick_data_point(&mut renderer, id, &chart, (5.0, 7.5), 0.0),
                "the ring"
            ),
            index
        );
        assert_eq!(
            pick_data_point(&mut renderer, id, &chart, (4.0, 5.0), 0.0),
            None,
            "the hole"
        );
        assert_eq!(
            expect_polygon(
                pick_data_point(&mut renderer, id, &chart, (5.0, 5.0), 0.0),
                "the island"
            ),
            index
        );
        renderer.chart_mut(id).unwrap().remove().unwrap();
    }
}

/// A polygon of a million vertices that fills most of the plot draws and
/// picks at 1x and 2x: through the edge index each pixel walks the runs
/// near its row, not every edge (#650; a real GPU's watchdog stopped the
/// full walk).
#[test]
fn a_large_million_vertex_polygon_with_a_hole_draws_and_picks() {
    const V: usize = 1_000_000;
    let mut renderer = renderer_with_pool(256 * 1024 * 1024);
    renderer
        .enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let (mut xs, mut ys) = (Vec::with_capacity(V + 1_001), Vec::with_capacity(V + 1_001));
    for k in 0..V {
        let a = std::f64::consts::TAU * k as f64 / V as f64;
        xs.push(5.0 + 4.5 * a.cos());
        ys.push(5.0 + 4.5 * a.sin());
    }
    xs.push(f64::NAN);
    ys.push(f64::NAN);
    for k in 0..1_000 {
        let a = std::f64::consts::TAU * k as f64 / 1_000.0;
        xs.push(5.0 + 1.5 * a.cos());
        ys.push(5.0 + 1.5 * a.sin());
    }
    let len = xs.len() as f64;
    renderer
        .upsert_ragged(
            "px",
            &RaggedSource {
                values: &xs,
                offsets: &vec![0.0, len],
            },
        )
        .unwrap();
    renderer.upsert_column("py", &ys).unwrap();
    let chart = chart(None);
    let series = vec![series(
        PolygonSeries::new(BLUE).with_outline(Some(PolygonOutline::new(2.0))),
    )];
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let start = std::time::Instant::now();
        let img = export(&mut renderer, &chart, &series, scale);
        println!(
            "{V} vertices over the plot: export at {scale}x in {:.1} ms",
            start.elapsed().as_secs_f64() * 1e3
        );
        save_probe(&format!("large-million-{scale}x"), &img);
        assert_colour(&img, data_to_px(&chart, 5.0, 8.0, s), BLUE, 1, "the fill");
        assert_colour(&img, data_to_px(&chart, 1.5, 5.0, s), BLUE, 1, "the fill");
        let blank = export(&mut renderer, &chart, &[], scale);
        for (x, y, what) in [(5.0, 5.0, "the hole"), (9.8, 9.8, "outside")] {
            let at = data_to_px(&chart, x, y, s);
            assert_eq!(pixel_at(&img, at), pixel_at(&blank, at), "{what}");
        }
    }
    let id = renderer
        .register_chart(chart.config().clone(), series)
        .unwrap();
    assert_eq!(
        expect_polygon(
            pick_data_point(&mut renderer, id, &chart, (5.0, 8.0), 0.0),
            "the fill"
        ),
        0
    );
    assert_eq!(
        pick_data_point(&mut renderer, id, &chart, (5.0, 5.0), 0.0),
        None,
        "the hole"
    );
    // Within reach of the outer edge, outside it.
    let (ex, ey) = data_to_pxf(&chart, 9.5, 5.0, 1.0);
    let hit = pick_at(&mut renderer, id, (ex as f32 + 3.0, ey as f32), 1.0, 5.0);
    assert_eq!(expect_polygon(hit, "near the edge"), 0);
    renderer.chart_mut(id).unwrap().remove().unwrap();
}

/// A picked polygon's outline and a row set's outlines are as wide in
/// logical pixels in a 2x export as at 1x: `picked_data` widths arrive
/// scaled with the config and are not scaled again (the double scale of
/// the first polygon selection, #650).
#[test]
fn polygon_highlights_keep_their_width_at_2x() {
    let mut renderer = renderer();
    let a = square(1.0, 1.0, 4.0, 4.0);
    let b = square(6.0, 6.0, 9.0, 9.0);
    upload(&mut renderer, &[&[&a], &[&b]]);
    harness::check_highlight_scales(
        "polygon",
        &mut renderer,
        chart(None).config(),
        &series(PolygonSeries::new(BLUE)),
        &[],
        renderer::PickedDataRef::Polygon {
            source_id: None,
            series_id: "poly".into(),
            polygon_index: 0,
        },
        Some(&[0, 1]),
    );
}

//! Marker outlines, grounds and the tick (#821), and the marker stroke that
//! follows the scale (#822).
//!
//! - A filled marker with an outline colour or width draws its outline over
//!   its fill; an open marker's ground fills its inside under the stroke;
//!   the tick is an upright stroke. The SVG and PDF exports with vector
//!   marks draw the PNG's picture at 1x and 2x.
//! - The stroke is `outline_width` logical pixels (1.5 by default) at the
//!   export or display scale: a 2x export doubles it.
//! - Per-point outlines and grounds come through the style table.
//! - A pick reaches the outline's outer edge; the picked ring stands
//!   outside it.
//! - The fields round-trip through the document and are left out when
//!   unset; a negative or non-finite width is refused.
#![cfg(not(target_arch = "wasm32"))]

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/pdf_raster.rs"]
#[allow(dead_code)]
mod pdf_raster;
#[path = "support/pdf_structure.rs"]
#[allow(dead_code)]
mod pdf_structure;
#[path = "support/svg_parts.rs"]
#[allow(dead_code)]
mod svg_parts;
#[path = "support/svg_raster.rs"]
#[allow(dead_code)]
mod svg_raster;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{SCALES, renderer_with};

use renderer::data_config::{
    DataRenderType, DataScatterPointStyleConfig, DataScatterStyleConfig, ScatterShape, XySeries,
};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    Chart, Color, ExportOptions, ExportSource, GpuPickRequest, RasterImage, Renderer, SeriesConfig,
    VectorData,
};

const POOL_BYTES: u64 = 64 * 1024 * 1024;
const FILL: Color = Color::from_rgb8(220, 40, 40);
const OUTLINE: Color = Color::from_rgb8(20, 20, 200);
const GROUND: Color = Color::from_rgb8(250, 220, 0);

fn chart() -> Chart {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: 360,
        height: 240,
    });
    config.legend.visible = false;
    let mut chart = Chart::new(config);
    chart.set_x_range(-0.5, 4.5);
    chart.set_y_range(-0.5, 2.5);
    chart
}

fn upload(r: &mut Renderer, name: &str, values: Vec<f64>) {
    match r.add_columns(&[(name, &values as &dyn renderer::ColumnSource)]) {
        Ok(_) | Err(renderer::FiggyError::Pool(_)) => {}
        Err(e) => panic!("{e:?}"),
    }
}

fn scatter(id: &str, x: &str, y: &str, style: DataScatterStyleConfig) -> SeriesConfig {
    SeriesConfig::new(id, x, y, DataRenderType::Xy(XySeries::scatter(style)))
}

/// One point at (`x`, `y`) in its own columns.
fn point(
    r: &mut Renderer,
    id: &str,
    x: f64,
    y: f64,
    style: DataScatterStyleConfig,
) -> SeriesConfig {
    upload(r, &format!("{id}x"), vec![x]);
    upload(r, &format!("{id}y"), vec![y]);
    scatter(id, &format!("{id}x"), &format!("{id}y"), style)
}

fn style(shape: ScatterShape, size: f32) -> DataScatterStyleConfig {
    DataScatterStyleConfig::new()
        .with_point_shape(shape)
        .with_point_size(size)
        .with_point_color(FILL)
}

/// A filled circle with a wide outline, a filled square with only an
/// outline colour, an open square with a ground, an open circle with a
/// ground and a wide stroke, a tick, and a filled diamond with a zero
/// outline (no outline drawn).
fn gallery(r: &mut Renderer) -> Vec<SeriesConfig> {
    vec![
        point(
            r,
            "a",
            0.0,
            0.0,
            style(ScatterShape::CircleFilled, 10.0)
                .with_outline_color(Some(OUTLINE))
                .with_outline_width(Some(4.0)),
        ),
        point(
            r,
            "b",
            1.0,
            0.0,
            style(ScatterShape::SquareFilled, 10.0).with_outline_color(Some(OUTLINE)),
        ),
        point(
            r,
            "c",
            2.0,
            0.0,
            style(ScatterShape::Square, 10.0).with_ground(Some(GROUND)),
        ),
        point(
            r,
            "d",
            3.0,
            0.0,
            style(ScatterShape::Circle, 10.0)
                .with_ground(Some(GROUND))
                .with_outline_color(Some(OUTLINE))
                .with_outline_width(Some(3.0)),
        ),
        point(r, "e", 0.0, 2.0, style(ScatterShape::Tick, 10.0)),
        point(
            r,
            "f",
            1.0,
            2.0,
            style(ScatterShape::DiamondFilled, 10.0).with_outline_width(Some(0.0)),
        ),
    ]
}

fn png(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], scale: f32) -> RasterImage {
    r.export_rgba(
        ExportSource::chart(chart, series),
        ExportOptions::document(scale).with_clear(Color::WHITE),
    )
    .block_on()
    .expect("PNG export")
}

fn marks(scale: f32) -> ExportOptions {
    ExportOptions::document(scale).with_vector_data(VectorData::Marks)
}

/// Whether pixel `p` is colour `c`, within a small tolerance.
fn is(p: [u8; 4], c: Color) -> bool {
    let [r, g, b] = [c.r, c.g, c.b].map(|v| (v * 255.0).round() as i32);
    p[3] > 240
        && (p[0] as i32 - r).abs() < 24
        && (p[1] as i32 - g).abs() < 24
        && (p[2] as i32 - b).abs() < 24
}

/// The pixel at chart point (`x`, `y`) moved by `dx` device pixels.
fn at(img: &RasterImage, chart: &Chart, x: f64, y: f64, dx: f64, scale: f32) -> [u8; 4] {
    let (px, py) = harness::data_to_px(chart, x, y, scale as f64);
    harness::pixel_at(img, (px + dx, py))
}

/// Whether pixel `p` is mostly colour `c`: an antialiased stroke's pixel
/// still reads as its colour among this file's distinct colours.
fn mostly(p: [u8; 4], c: Color) -> bool {
    let [r, g, b] = [c.r, c.g, c.b].map(|v| (v * 255.0).round() as i32);
    p[3] > 200
        && (p[0] as i32 - r).abs() < 90
        && (p[1] as i32 - g).abs() < 90
        && (p[2] as i32 - b).abs() < 90
}

/// How many pixels mostly of colour `c` a horizontal run through chart
/// point (`x`, `y`) holds: a stroke crossed twice, or a fill's width.
fn run(img: &RasterImage, chart: &Chart, x: f64, y: f64, c: Color, scale: f32) -> u32 {
    let (px, py) = harness::data_to_px(chart, x, y, scale as f64);
    let reach = (18.0 * scale) as i64;
    (-reach..=reach)
        .filter(|dx| mostly(harness::pixel_at(img, (px + *dx as f64, py)), c))
        .count() as u32
}

#[test]
fn outlines_grounds_and_ticks_draw_and_export_alike() {
    let mut r = renderer_with(POOL_BYTES);
    let series = gallery(&mut r);
    let chart = chart();
    for scale in SCALES {
        let img = png(&mut r, &chart, &series, scale);
        img.save_png(&format!("/tmp/marker_outline_{scale}x.png"))
            .ok();
        let s = scale as f64;
        // a: filled centre, outline at the rim (radius 10, half-width 2).
        assert!(
            is(at(&img, &chart, 0.0, 0.0, 0.0, scale), FILL),
            "{scale}x a centre"
        );
        assert!(
            is(at(&img, &chart, 0.0, 0.0, 10.0 * s, scale), OUTLINE),
            "{scale}x a rim"
        );
        // b: the default 1.5 px outline over the fill.
        assert!(
            is(at(&img, &chart, 1.0, 0.0, 0.0, scale), FILL),
            "{scale}x b centre"
        );
        assert!(
            run(&img, &chart, 1.0, 0.0, OUTLINE, scale) > 0,
            "{scale}x b outline"
        );
        // c: the ground inside, the stroke in the point colour.
        assert!(
            is(at(&img, &chart, 2.0, 0.0, 0.0, scale), GROUND),
            "{scale}x c ground"
        );
        assert!(
            run(&img, &chart, 2.0, 0.0, FILL, scale) > 0,
            "{scale}x c stroke"
        );
        // d: ground inside an outline-coloured stroke.
        assert!(
            is(at(&img, &chart, 3.0, 0.0, 0.0, scale), GROUND),
            "{scale}x d ground"
        );
        assert!(
            run(&img, &chart, 3.0, 0.0, OUTLINE, scale) > 0,
            "{scale}x d stroke"
        );
        assert_eq!(
            run(&img, &chart, 3.0, 0.0, FILL, scale),
            0,
            "{scale}x d no fill"
        );
        // e: the tick is an upright stroke: ink at the centre, none to the
        // side.
        assert!(
            mostly(at(&img, &chart, 0.0, 2.0, 0.0, scale), FILL),
            "{scale}x tick centre"
        );
        assert!(
            run(&img, &chart, 0.0, 2.0, FILL, scale) <= (4.0 * scale) as u32,
            "{scale}x tick thin"
        );
        let (tx, ty) = harness::data_to_px(&chart, 0.0, 2.0, s);
        assert!(
            mostly(harness::pixel_at(&img, (tx, ty - 8.0 * s)), FILL),
            "{scale}x tick reaches up"
        );
        // f: a zero outline draws the plain fill.
        assert_eq!(run(&img, &chart, 1.0, 2.0, OUTLINE, scale), 0, "{scale}x f");
        assert!(
            run(&img, &chart, 1.0, 2.0, FILL, scale) > 0,
            "{scale}x f fill"
        );

        let text = r
            .export_svg(ExportSource::chart(&chart, &series), marks(scale))
            .block_on()
            .expect("SVG export");
        let drawn = r
            .export_rgba(
                ExportSource::chart(&chart, &series),
                ExportOptions::document(scale),
            )
            .block_on()
            .expect("PNG export");
        let reach = scale.ceil() as u32 + 1;
        svg_raster::assert_same_picture(
            &drawn,
            &svg_raster::rasterize(&text),
            reach,
            8,
            &format!("outlines at {scale}x"),
        );
        let size = (drawn.width, drawn.height);
        svg_raster::assert_same_picture(
            &drawn,
            &pdf_raster::marks_picture(&mut r, &chart, &series, scale, &text, size),
            reach,
            8,
            &format!("outlines at {scale}x, PDF"),
        );
    }
}

/// How much of `FILL`'s ink a horizontal run through chart point (`x`,
/// `y`) holds over white, in pixels of full cover: a stroke crossed twice
/// gives twice its width.
fn red_ink(img: &RasterImage, chart: &Chart, x: f64, y: f64, scale: f32) -> f32 {
    let (px, py) = harness::data_to_px(chart, x, y, scale as f64);
    let reach = (40.0 * scale) as i64;
    (-reach..=reach)
        .map(|dx| {
            // Red over white or grey: the red channel's lead over green.
            let p = harness::pixel_at(img, (px + dx as f64, py));
            ((p[0] as f32 - p[1] as f32) / (220.0 - 40.0)).max(0.0)
        })
        .sum()
}

/// #822: an open marker's stroke is 1.5 logical px, so a 2x export draws
/// it twice as wide (it stayed 1.5 device px before).
#[test]
fn the_stroke_follows_the_export_scale() {
    let mut r = renderer_with(POOL_BYTES);
    let series = vec![point(
        &mut r,
        "o",
        2.0,
        1.0,
        style(ScatterShape::Circle, 20.0),
    )];
    let chart = chart();
    let widths: Vec<f32> = SCALES
        .iter()
        .map(|&scale| {
            red_ink(
                &png(&mut r, &chart, &series, scale),
                &chart,
                2.0,
                1.0,
                scale,
            )
        })
        .collect();
    // Crossed twice: 2 × 1.5 px at 1x, 2 × 3 px at 2x.
    assert!((widths[0] - 3.0).abs() < 0.6, "1x stroke: {widths:?}");
    assert!(
        (widths[1] - 6.0).abs() < 1.0,
        "the 2x stroke doubles: {widths:?}"
    );
    // A 4.5 px outline width is three times the default.
    let wide = vec![point(
        &mut r,
        "w",
        2.0,
        1.0,
        style(ScatterShape::Circle, 20.0).with_outline_width(Some(4.5)),
    )];
    let w = red_ink(&png(&mut r, &chart, &wide, 1.0), &chart, 2.0, 1.0, 1.0);
    assert!((w - 9.0).abs() < 1.0, "a 4.5 px outline: {w}");
}

/// Per-point outlines and grounds through the style table, drawn by the
/// mapped path, and the same picture in the SVG.
#[test]
fn style_table_rows_carry_outlines_and_grounds() {
    let mut r = renderer_with(POOL_BYTES);
    upload(&mut r, "mx", vec![0.0, 1.5, 3.0]);
    upload(&mut r, "my", vec![1.0, 1.0, 1.0]);
    upload(&mut r, "mi", vec![0.0, 1.0, 2.0]);
    let table = vec![
        DataScatterPointStyleConfig::new()
            .with_point_shape(Some(ScatterShape::CircleFilled))
            .with_outline_color(Some(OUTLINE))
            .with_outline_width(Some(4.0)),
        DataScatterPointStyleConfig::new()
            .with_point_shape(Some(ScatterShape::Square))
            .with_ground(Some(GROUND)),
        DataScatterPointStyleConfig::new().with_point_shape(Some(ScatterShape::Tick)),
    ];
    let series = vec![scatter(
        "mapped",
        "mx",
        "my",
        style(ScatterShape::CircleFilled, 10.0)
            .with_point_style_table(Some(table))
            .with_point_style_index_column(Some("mi".into())),
    )];
    let chart = chart();
    for scale in SCALES {
        let img = png(&mut r, &chart, &series, scale);
        let s = scale as f64;
        assert!(
            is(at(&img, &chart, 0.0, 1.0, 0.0, scale), FILL),
            "{scale}x row 0 fill"
        );
        assert!(
            is(at(&img, &chart, 0.0, 1.0, 10.0 * s, scale), OUTLINE),
            "{scale}x row 0 rim"
        );
        assert!(
            is(at(&img, &chart, 1.5, 1.0, 0.0, scale), GROUND),
            "{scale}x row 1 ground"
        );
        assert!(
            mostly(at(&img, &chart, 3.0, 1.0, 0.0, scale), FILL),
            "{scale}x row 2 tick"
        );
        assert!(
            !is(at(&img, &chart, 3.0, 1.0, 5.0 * s, scale), FILL),
            "{scale}x row 2 tick is thin"
        );
        let text = r
            .export_svg(ExportSource::chart(&chart, &series), marks(scale))
            .block_on()
            .expect("SVG export");
        let drawn = r
            .export_rgba(
                ExportSource::chart(&chart, &series),
                ExportOptions::document(scale),
            )
            .block_on()
            .expect("PNG export");
        svg_raster::assert_same_picture(
            &drawn,
            &svg_raster::rasterize(&text),
            scale.ceil() as u32 + 1,
            8,
            &format!("mapped outlines at {scale}x"),
        );
    }
}

/// A pick reaches the outline's outer edge and no further; the picked
/// ring stands outside the outline.
#[test]
fn a_pick_reaches_the_outline_and_the_ring_clears_it() {
    let mut r = renderer_with(POOL_BYTES);
    let series = vec![point(
        &mut r,
        "p",
        2.0,
        1.0,
        style(ScatterShape::CircleFilled, 8.0)
            .with_outline_color(Some(OUTLINE))
            .with_outline_width(Some(10.0)),
    )];
    let chart = chart();
    let id = r
        .register_chart(chart.config().clone(), series.clone())
        .expect("register");
    let document = chart.config().document_area();
    let request = GpuPickRequest::new([0.0, 0.0], document, 1.0, 0.0);
    harness::show_for_pick(&mut r, id, &request);
    let (cx, cy) = harness::data_to_px(&chart, 2.0, 1.0, 1.0);
    let pick = |r: &mut Renderer, dx: f64| {
        r.chart_mut(id)
            .unwrap()
            .pick(GpuPickRequest::new(
                [(cx + dx) as f32, cy as f32],
                document,
                1.0,
                0.0,
            ))
            .unwrap()
            .resolve_blocking()
            .unwrap()
            .map(|hit| hit.series_id)
    };
    // Radius 8, outline half-width 5: ink out to 13 px.
    assert_eq!(pick(&mut r, 11.5).as_deref(), Some("p"), "on the outline");
    assert_eq!(pick(&mut r, 16.0), None, "past the outline");

    // The picked ring: its ink lies outside the outline.
    let config = harness::picked(chart.config().clone(), "p", 0);
    let picked_chart = Chart::new(config);
    let img = png(&mut r, &picked_chart, &series, 1.0);
    img.save_png("/tmp/marker_outline_ring.png").ok();
    let ring = picked_chart
        .config()
        .picked_data
        .as_ref()
        .unwrap()
        .highlight_color;
    let first_ring = (0..40)
        .find(|dx| is(harness::pixel_at(&img, (cx + *dx as f64, cy)), ring))
        .expect("the ring draws");
    assert!(
        first_ring >= 13,
        "the ring starts at {first_ring} px, outside the outline"
    );
}

#[test]
fn the_fields_round_trip_and_are_left_out_when_unset() {
    let with = style(ScatterShape::Tick, 12.0)
        .with_outline_color(Some(OUTLINE))
        .with_outline_width(Some(2.5))
        .with_ground(Some(GROUND))
        .with_point_style_table(Some(vec![
            DataScatterPointStyleConfig::new().with_outline_width(Some(1.0)),
        ]));
    let text = serde_json::to_string(&with).unwrap();
    assert!(text.contains("\"outline_color\""), "{text}");
    assert!(text.contains("\"ground\""), "{text}");
    let back: DataScatterStyleConfig = serde_json::from_str(&text).unwrap();
    assert_eq!(back, with);
    assert_eq!(serde_json::to_string(&back).unwrap(), text);

    let plain = serde_json::to_string(&style(ScatterShape::Circle, 12.0)).unwrap();
    for field in ["outline_color", "outline_width", "ground"] {
        assert!(!plain.contains(field), "{field} left out: {plain}");
    }
}

#[test]
fn a_negative_or_non_finite_outline_width_is_refused() {
    for width in [-1.0, f32::NAN, f32::INFINITY] {
        let mut r = renderer_with(POOL_BYTES);
        let series = vec![point(
            &mut r,
            "bad",
            1.0,
            1.0,
            style(ScatterShape::Circle, 12.0).with_outline_width(Some(width)),
        )];
        assert!(
            r.register_chart(chart().config().clone(), series).is_err(),
            "{width} refused"
        );
        let mut r = renderer_with(POOL_BYTES);
        let row = DataScatterPointStyleConfig::new().with_outline_width(Some(width));
        let series = vec![point(
            &mut r,
            "bad",
            1.0,
            1.0,
            style(ScatterShape::Circle, 12.0).with_point_style_table(Some(vec![row])),
        )];
        assert!(
            r.register_chart(chart().config().clone(), series).is_err(),
            "{width} in a table row refused"
        );
    }
}

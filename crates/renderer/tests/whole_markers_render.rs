//! Markers drawn whole at the plot edge (#895).
//!
//! With `Config::clip_markers` set to `false`:
//!
//! - a marker whose centre is inside the axis ranges is drawn whole, also
//!   where it reaches past the data area; a marker whose centre is outside
//!   them stays hidden;
//! - lines are clipped to the data area as before;
//! - on a broken axis the same rule holds per piece: a marker at a piece's
//!   end reaches into the gap, a marker inside a cut is hidden;
//! - a pick reaches the part drawn past the edge and never a hidden marker;
//! - the SVG and PDF exports with vector marks draw the PNG's picture at
//!   1x and 2x.
//!
//! Without the setting nothing changes: the markers are cut at the edge.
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

use renderer::config::{AxisBreak, AxisBreakStyle, AxisBreaks, BreakMark};
use renderer::data_config::{
    DataLineStyleConfig, DataRenderType, DataScatterStyleConfig, ScatterShape, XySeries,
};
use renderer::layout::{ChartArea, Rect};
use renderer::line::LineStylePreset;
use renderer::{
    Chart, Color, Config, ExportOptions, ExportSource, GpuPickRequest, RasterImage, Renderer,
    SeriesConfig, VectorData,
};

const POOL_BYTES: u64 = 64 * 1024 * 1024;
const RED: Color = Color::from_rgb8(220, 40, 40);
const GREEN: Color = Color::from_rgb8(20, 170, 60);
const BLUE: Color = Color::from_rgb8(30, 60, 220);

/// The issue's chart: 400 by 300, both axes 0 to 4.
fn config(clip_markers: Option<bool>) -> Config {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: 400,
        height: 300,
    });
    config.legend.visible = false;
    config.chart_title.visible = false;
    config.bottom_x.min = 0.0;
    config.bottom_x.max = 4.0;
    config.left_y.min = 0.0;
    config.left_y.max = 4.0;
    config.clip_markers = clip_markers;
    config
}

fn upload(r: &mut Renderer, name: &str, values: Vec<f64>) {
    match r.add_columns(&[(name, &values as &dyn renderer::ColumnSource)]) {
        Ok(_) | Err(renderer::FiggyError::Pool(_)) => {}
        Err(e) => panic!("{e:?}"),
    }
}

fn markers(
    r: &mut Renderer,
    id: &str,
    xs: Vec<f64>,
    ys: Vec<f64>,
    color: Color,
    size: f32,
) -> SeriesConfig {
    upload(r, &format!("{id}x"), xs);
    upload(r, &format!("{id}y"), ys);
    SeriesConfig::new(
        id,
        format!("{id}x"),
        format!("{id}y"),
        DataRenderType::Xy(XySeries::scatter(
            DataScatterStyleConfig::new()
                .with_point_shape(ScatterShape::CircleFilled)
                .with_point_size(size)
                .with_point_color(color),
        )),
    )
}

fn line(r: &mut Renderer, id: &str, xs: Vec<f64>, ys: Vec<f64>, color: Color) -> SeriesConfig {
    upload(r, &format!("{id}x"), xs);
    upload(r, &format!("{id}y"), ys);
    SeriesConfig::new(
        id,
        format!("{id}x"),
        format!("{id}y"),
        DataRenderType::Xy(XySeries::line(
            DataLineStyleConfig::new()
                .with_line_style(LineStylePreset::Solid)
                .with_line_color(color)
                .with_line_width(3.0),
        )),
    )
}

/// The issue's five points, a point just past the x range, and a line
/// that starts left of the data area.
fn issue_series(r: &mut Renderer) -> Vec<SeriesConfig> {
    vec![
        line(r, "edge_line", vec![-1.0, 1.0], vec![3.0, 3.0], BLUE),
        markers(
            r,
            "pts",
            vec![0.0, 1.0, 2.0, 3.0, 4.0],
            vec![0.0, 2.0, 1.0, 3.0, 4.0],
            RED,
            10.0,
        ),
        markers(r, "outside", vec![4.15], vec![2.0], GREEN, 10.0),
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

/// Whether pixel `p` is colour `c`, within a small tolerance.
fn is(p: [u8; 4], c: Color) -> bool {
    let [r, g, b] = [c.r, c.g, c.b].map(|v| (v * 255.0).round() as i32);
    p[3] > 240
        && (p[0] as i32 - r).abs() < 24
        && (p[1] as i32 - g).abs() < 24
        && (p[2] as i32 - b).abs() < 24
}

/// How many pixels of `img` are colour `c`.
fn count(img: &RasterImage, c: Color) -> usize {
    img.rgba
        .chunks_exact(4)
        .filter(|p| is([p[0], p[1], p[2], p[3]], c))
        .count()
}

/// The pixel at chart point (`x`, `y`) moved by (`dx`, `dy`) logical
/// pixels (down is positive).
fn at(
    img: &RasterImage,
    chart: &Chart,
    (x, y): (f64, f64),
    (dx, dy): (f64, f64),
    scale: f32,
) -> [u8; 4] {
    let s = f64::from(scale);
    let (px, py) = harness::data_to_px(chart, x, y, s);
    harness::pixel_at(img, (px + dx * s, py + dy * s))
}

#[test]
fn markers_at_the_axis_ends_are_drawn_whole() {
    let mut r = renderer_with(POOL_BYTES);
    let series = issue_series(&mut r);
    let whole = Chart::new(config(Some(false)));
    let clipped = Chart::new(config(None));
    for scale in SCALES {
        let img = png(&mut r, &whole, &series, scale);
        img.save_png(&format!("/tmp/whole_markers_{scale}x.png"))
            .ok();
        // (0, 0): the quarter left and below the data area draws.
        assert!(
            is(at(&img, &whole, (0.0, 0.0), (-6.0, 6.0), scale), RED),
            "{scale}x: (0, 0) whole"
        );
        // (4, 4): the quarter right and above it draws.
        assert!(
            is(at(&img, &whole, (4.0, 4.0), (6.0, -6.0), scale), RED),
            "{scale}x: (4, 4) whole"
        );
        // A point outside the x range stays hidden, also where it would
        // reach back over the edge.
        assert_eq!(
            count(&img, GREEN),
            0,
            "{scale}x: the outside point is hidden"
        );
        // The line is clipped as before.
        assert!(
            !is(at(&img, &whole, (0.0, 3.0), (-8.0, 0.0), scale), BLUE),
            "{scale}x: the line stays clipped"
        );
        assert!(
            is(at(&img, &whole, (0.5, 3.0), (0.0, 0.0), scale), BLUE),
            "{scale}x: the line draws inside"
        );

        // Without the setting the markers are cut at the edge, as before.
        let cut = png(&mut r, &clipped, &series, scale);
        assert!(
            !is(at(&cut, &clipped, (0.0, 0.0), (-6.0, 6.0), scale), RED),
            "{scale}x: clipped by default"
        );
        assert!(
            is(at(&cut, &clipped, (0.0, 0.0), (6.0, -6.0), scale), RED),
            "{scale}x: the inside quarter draws by default"
        );
        assert_eq!(count(&cut, GREEN), 0, "{scale}x: hidden by default");
    }
}

#[test]
fn vector_exports_draw_the_png_picture() {
    let mut r = renderer_with(POOL_BYTES);
    let series = issue_series(&mut r);
    let chart = Chart::new(config(Some(false)));
    for scale in SCALES {
        let text = r
            .export_svg(
                ExportSource::chart(&chart, &series),
                ExportOptions::document(scale).with_vector_data(VectorData::Marks),
            )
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
        let svg = svg_raster::rasterize(&text);
        svg_raster::assert_same_picture(&drawn, &svg, reach, 8, &format!("SVG at {scale}x"));
        let (px, py) = harness::data_to_px(&chart, 0.0, 0.0, f64::from(scale));
        let s = f64::from(scale);
        assert!(
            is(harness::pixel_at(&svg, (px - 6.0 * s, py + 6.0 * s)), RED),
            "{scale}x: the SVG draws the corner marker whole"
        );
        let size = (drawn.width, drawn.height);
        svg_raster::assert_same_picture(
            &drawn,
            &pdf_raster::marks_picture(&mut r, &chart, &series, scale, &text, size),
            reach,
            8,
            &format!("PDF at {scale}x"),
        );
    }
}

/// The x axis 0 to 4 cut from 1.6 to 2.4, drawn `style`, with a 20 px gap.
fn broken(style: AxisBreakStyle) -> Config {
    let mut config = config(Some(false));
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
    config.bottom_x.breaks = Some(
        AxisBreaks::new()
            .with_ranges(vec![AxisBreak::new(1.6, 2.4)])
            .with_style(style)
            .with_gap_px(20.0)
            .with_mark(BreakMark::None)
            .with_frame_each_panel(false)
            .with_sizing(Default::default()),
    );
    config
}

/// The image column of x value `v` and the row of y value `w`, where the
/// axis chrome places them.
fn place(config: &Config, v: f64, w: f64, scale: f32) -> (f64, f64) {
    let scaled = config.scaled(scale);
    let da = scaled.data_area().unwrap().0;
    let fx = renderer::layout::axis_fraction(v, &scaled.bottom_x, da.width as f32);
    let fy = renderer::layout::axis_fraction(w, &scaled.left_y, da.height as f32);
    (
        f64::from(da.x) + f64::from(fx) * f64::from(da.width),
        f64::from(da.y) + f64::from(da.height) * (1.0 - f64::from(fy)),
    )
}

#[test]
fn a_broken_axis_keeps_the_rule_per_piece() {
    for style in [AxisBreakStyle::Continuous, AxisBreakStyle::Panels] {
        let mut r = renderer_with(POOL_BYTES);
        let series = vec![
            markers(&mut r, "ends", vec![1.6, 2.4], vec![2.0, 2.0], RED, 6.0),
            markers(&mut r, "cut", vec![2.0], vec![2.0], GREEN, 6.0),
        ];
        let config = broken(style);
        let chart = Chart::new(config.clone());
        for scale in SCALES {
            let img = png(&mut r, &chart, &series, scale);
            img.save_png(&format!("/tmp/whole_markers_broken_{style:?}_{scale}x.png"))
                .ok();
            let s = f64::from(scale);
            // The end of the first piece reaches into the gap.
            let (x0, y) = place(&config, 1.6, 2.0, scale);
            assert!(
                is(harness::pixel_at(&img, (x0 + 4.0 * s, y)), RED),
                "{style:?} {scale}x: the first piece's end marker reaches into the gap"
            );
            // The start of the second piece reaches back into it.
            let (x1, _) = place(&config, 2.4, 2.0, scale);
            assert!(
                is(harness::pixel_at(&img, (x1 - 4.0 * s, y)), RED),
                "{style:?} {scale}x: the second piece's first marker reaches into the gap"
            );
            // A marker inside the cut is hidden.
            assert_eq!(
                count(&img, GREEN),
                0,
                "{style:?} {scale}x: the cut marker is hidden"
            );

            let text = r
                .export_svg(
                    ExportSource::chart(&chart, &series),
                    ExportOptions::document(scale).with_vector_data(VectorData::Marks),
                )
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
                &format!("{style:?} SVG at {scale}x"),
            );
        }
    }
}

#[test]
fn a_pick_reaches_the_part_past_the_edge() {
    for clip_markers in [Some(false), None] {
        let mut r = renderer_with(POOL_BYTES);
        let series = issue_series(&mut r);
        let chart = Chart::new(config(clip_markers));
        let id = r
            .register_chart(chart.config().clone(), series.clone())
            .expect("register");
        let document = chart.config().document_area();
        let request = GpuPickRequest::new([0.0, 0.0], document, 1.0, 0.0);
        harness::show_for_pick(&mut r, id, &request);
        let pick = |r: &mut Renderer, (x, y): (f64, f64), (dx, dy): (f64, f64)| {
            let (cx, cy) = harness::data_to_px(&chart, x, y, 1.0);
            r.chart_mut(id)
                .unwrap()
                .pick(GpuPickRequest::new(
                    [(cx + dx) as f32, (cy + dy) as f32],
                    document,
                    1.0,
                    0.0,
                ))
                .unwrap()
                .resolve_blocking()
                .unwrap()
                .map(|hit| (hit.series_id, hit.point_index))
        };
        let corner = pick(&mut r, (0.0, 0.0), (-6.0, 6.0));
        let hidden = pick(&mut r, (4.15, 2.0), (0.0, 0.0));
        let hidden_over_edge = pick(&mut r, (4.0, 2.0), (2.0, 0.0));
        if clip_markers == Some(false) {
            assert_eq!(
                corner,
                Some(("pts".to_string(), 0)),
                "the part past the edge picks"
            );
        } else {
            assert_eq!(corner, None, "nothing is drawn past the edge by default");
        }
        assert_eq!(
            hidden, None,
            "{clip_markers:?}: a hidden marker never picks"
        );
        assert_eq!(
            hidden_over_edge, None,
            "{clip_markers:?}: nor where it would reach over the edge"
        );
    }
}

#[test]
fn the_setting_round_trips_and_is_left_out_when_unset() {
    let text = serde_json::to_string(&config(Some(false))).unwrap();
    assert!(text.contains("\"clip_markers\":false"), "{text}");
    let back: Config = serde_json::from_str(&text).unwrap();
    assert_eq!(back.clip_markers, Some(false));
    assert_eq!(serde_json::to_string(&back).unwrap(), text);
    let plain = serde_json::to_string(&config(None)).unwrap();
    assert!(!plain.contains("clip_markers"), "{plain}");
}

#[test]
fn only_a_rectangular_chart_takes_the_setting() {
    let mut r = renderer_with(POOL_BYTES);
    let series = vec![markers(&mut r, "p", vec![1.0], vec![1.0], RED, 10.0)];
    let mut polar = config(Some(false));
    polar.set_polar(Some(Default::default()));
    assert!(
        r.register_chart(polar, series.clone()).is_err(),
        "a polar chart refuses whole markers"
    );
    let mut ternary = config(Some(false));
    ternary.set_ternary(Some(Default::default()));
    assert!(
        r.register_chart(ternary, series.clone()).is_err(),
        "a ternary chart refuses whole markers"
    );
    assert!(r.register_chart(config(Some(true)), series).is_ok());
}

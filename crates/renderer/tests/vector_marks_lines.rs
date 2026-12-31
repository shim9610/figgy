//! Vector data marks in the SVG export (#752, phase 2: lines, area fills,
//! step modes, dashes, error bars and stems).
//!
//! - The file's own picture (`support/svg_raster.rs` paints its elements in
//!   order, independently of the renderer) is the PNG export of the same
//!   document at 1x and 2x: solid, translucent and dashed lines in every
//!   step mode with a gap and a point past the plot, fills to a baseline
//!   (crossing it) and to another series, error bars in both directions with
//!   a mapped style, and stems both ways, solid and dashed.
//! - A line past one chunk of records is written whole, every segment a
//!   stroke (rule 10).
#![cfg(not(target_arch = "wasm32"))]

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/pdf_raster.rs"]
mod pdf_raster;
#[path = "support/pdf_structure.rs"]
mod pdf_structure;
#[path = "support/svg_parts.rs"]
mod svg_parts;
#[path = "support/svg_raster.rs"]
mod svg_raster;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{SCALES, renderer_with};

use renderer::data_config::{
    CategoryBarDirection, DataErrorBarPointStyleConfig, DataErrorBarStyleConfig,
    DataLineStyleConfig, DataScatterStyleConfig, ErrorBars, ErrorRef, ScatterShape, Stem, XySeries,
};
use renderer::layout::{ChartArea, Rect};
use renderer::line::LineStylePreset;
use renderer::{
    Chart, Color, DataRenderType, ExportOptions, ExportSource, LineFill, LineInterpolation,
    Renderer, SeriesConfig, VectorData,
};

const POOL_BYTES: u64 = 64 * 1024 * 1024;

fn chart(width: u32, height: u32) -> Chart {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width,
        height,
    });
    config.legend.visible = false;
    let mut chart = Chart::new(config);
    chart.set_x_range(-0.5, 6.5);
    chart.set_y_range(-0.5, 4.5);
    chart
}

fn upload(r: &mut Renderer, name: &str, values: Vec<f64>) {
    r.add_columns(&[(name, &values as &dyn renderer::ColumnSource)])
        .expect("upload");
}

fn marks(scale: f32) -> ExportOptions {
    ExportOptions::document(scale).with_vector_data(VectorData::Marks)
}

fn svg(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], options: ExportOptions) -> String {
    r.export_svg(ExportSource::Chart { chart, series }, options)
        .block_on()
        .expect("SVG export")
}

fn png(
    r: &mut Renderer,
    chart: &Chart,
    series: &[SeriesConfig],
    scale: f32,
) -> renderer::RasterImage {
    r.export_rgba(
        ExportSource::Chart { chart, series },
        ExportOptions::document(scale),
    )
    .block_on()
    .expect("PNG export")
}

/// How far an independent rasterizer's edges may lie from the PNG's.
fn reach(scale: f32) -> u32 {
    scale.ceil() as u32 + 1
}

/// Check that the marks export of `series` paints the PNG's translucent
/// insides in the same colour and alpha at 1x and 2x, SVG and PDF (#936).
fn assert_translucent_written_as_drawn(
    r: &mut Renderer,
    chart: &Chart,
    series: &[SeriesConfig],
    name: &str,
) {
    for scale in SCALES {
        let text = svg(r, chart, series, marks(scale));
        let drawn = png(r, chart, series, scale);
        svg_raster::assert_same_translucent(
            &drawn,
            &svg_raster::rasterize(&text),
            4,
            &format!("{name} at {scale}x"),
        );
        let size = (drawn.width, drawn.height);
        svg_raster::assert_same_translucent(
            &drawn,
            &pdf_raster::marks_picture(r, chart, series, scale, &text, size),
            4,
            &format!("{name} at {scale}x, PDF"),
        );
    }
}

/// Check that the marks export of `series` writes no image and paints the
/// PNG's picture at 1x and 2x.
fn assert_written_as_drawn(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], name: &str) {
    for scale in SCALES {
        let text = svg(r, chart, series, marks(scale));
        if let Ok(dir) = std::env::var("FIGGY_PICTURE_DUMP") {
            std::fs::write(format!("{dir}/{name}_{scale}.svg"), &text).unwrap();
        }
        assert!(
            !text.contains("<image"),
            "{name} at {scale}x: a marks export embeds no data image"
        );
        let drawn = png(r, chart, series, scale);
        svg_raster::assert_same_picture(
            &drawn,
            &svg_raster::rasterize(&text),
            reach(scale),
            8,
            &format!("{name} at {scale}x"),
        );
        let size = (drawn.width, drawn.height);
        svg_raster::assert_same_picture(
            &drawn,
            &pdf_raster::marks_picture(r, chart, series, scale, &text, size),
            reach(scale),
            8,
            &format!("{name} at {scale}x, PDF"),
        );
    }
}

fn line(id: &str, x: &str, y: &str, style: DataLineStyleConfig) -> SeriesConfig {
    SeriesConfig::new(id, x, y, DataRenderType::Xy(XySeries::line(style)))
}

#[test]
fn lines_in_every_step_mode_and_dash_are_written_as_the_png_draws_them() {
    let mut r = renderer_with(POOL_BYTES);
    let n = 14;
    let xs: Vec<f64> = (0..n).map(|i| i as f64 * 0.45).collect();
    upload(&mut r, "x", xs);
    let wave = |phase: f64, lift: f64| -> Vec<f64> {
        (0..n)
            .map(|i| lift + 0.9 * (i as f64 * 0.7 + phase).sin())
            .collect()
    };
    // A gap, and a point past the top of the plot.
    let mut solid = wave(0.0, 3.4);
    solid[5] = f64::NAN;
    solid[9] = 5.6;
    upload(&mut r, "solid", solid);
    upload(&mut r, "post", wave(1.0, 2.2));
    upload(&mut r, "mid", wave(2.0, 1.2));
    upload(&mut r, "pre", wave(3.0, 0.3));
    let series = vec![
        line(
            "solid",
            "x",
            "solid",
            DataLineStyleConfig::new()
                .with_line_color(Color::from_rgb8(200, 40, 40))
                .with_line_width(3.0),
        ),
        line(
            "post",
            "x",
            "post",
            DataLineStyleConfig::new()
                .with_line_color(Color::new(0.1, 0.3, 0.8, 0.55))
                .with_line_width(6.0)
                .with_line_style(LineStylePreset::Dash)
                .with_interpolation(LineInterpolation::StepPost),
        ),
        SeriesConfig::new(
            "mid",
            "x",
            "mid",
            DataRenderType::Xy(XySeries::new(
                Some(
                    DataScatterStyleConfig::new()
                        .with_point_shape(ScatterShape::CircleFilled)
                        .with_point_size(7.0)
                        .with_point_color(Color::from_rgb8(30, 30, 30)),
                ),
                Some(
                    DataLineStyleConfig::new()
                        .with_line_color(Color::from_rgb8(20, 140, 60))
                        .with_line_width(2.0)
                        .with_line_style(LineStylePreset::DashDot)
                        .with_interpolation(LineInterpolation::StepMid),
                ),
            )),
        ),
        line(
            "pre",
            "x",
            "pre",
            DataLineStyleConfig::new()
                .with_line_color(Color::new(0.6, 0.2, 0.7, 0.7))
                .with_line_width(4.0)
                .with_interpolation(LineInterpolation::StepPre),
        ),
    ];
    // The opaque lines (sparse: each piece blended once, as written) match
    // the PNG as it is drawn.
    let opaque = [series[0].clone(), series[2].clone()];
    assert_written_as_drawn(&mut r, &chart(420, 300), &opaque, "lines opaque");
    // A translucent line is drawn as one shape (#1028), while the SVG and
    // PDF write its pieces as separate paths, whose overlaps (joints, step
    // corners) blend twice. The whole chart matches the PNG drawn the way
    // the vector files write lines.
    r.draw_lines_as_pieces_for_test(true);
    assert_written_as_drawn(&mut r, &chart(420, 300), &series, "lines");
    r.draw_lines_as_pieces_for_test(false);
}

#[test]
fn area_fills_are_written_as_the_png_draws_them() {
    let mut r = renderer_with(POOL_BYTES);
    let n = 16;
    upload(&mut r, "x", (0..n).map(|i| i as f64 * 0.4).collect());
    // Crosses its baseline at 1.0 several times.
    upload(
        &mut r,
        "wave",
        (0..n).map(|i| 1.0 + 0.9 * (i as f64 * 0.8).sin()).collect(),
    );
    upload(
        &mut r,
        "hi",
        (0..n).map(|i| 3.6 + 0.5 * (i as f64 * 0.5).cos()).collect(),
    );
    upload(
        &mut r,
        "lo",
        (0..n).map(|i| 2.6 + 0.4 * (i as f64 * 0.9).sin()).collect(),
    );
    let series = vec![
        line(
            "wave",
            "x",
            "wave",
            DataLineStyleConfig::new()
                .with_line_color(Color::from_rgb8(40, 90, 200))
                .with_line_width(5.0)
                .with_fill(Some(LineFill::ToBaseline(1.0))),
        ),
        line(
            "lo",
            "x",
            "lo",
            DataLineStyleConfig::new()
                .with_line_color(Color::from_rgb8(200, 120, 20))
                .with_line_width(1.5),
        ),
        line(
            "hi",
            "x",
            "hi",
            DataLineStyleConfig::new()
                .with_line_color(Color::from_rgb8(20, 150, 90))
                .with_line_width(1.5)
                .with_interpolation(LineInterpolation::StepMid)
                .with_fill(Some(LineFill::ToSeries("lo".into())))
                .with_fill_color(Some(Color::new(0.1, 0.7, 0.4, 0.35))),
        ),
    ];
    assert_written_as_drawn(&mut r, &chart(420, 300), &series, "fills");
}

/// A line fill's pattern (#901) is written as a tiling pattern over the
/// fill, to a baseline it crosses with an opaque fill and between two
/// series with a translucent fill and a coloured pattern: painted as the PNG draws it at 1x and 2x.
#[test]
fn patterned_area_fills_are_written_as_the_png_draws_them() {
    use renderer::{FillPattern, FillPatternKind};
    let mut r = renderer_with(POOL_BYTES);
    let n = 16;
    upload(&mut r, "x", (0..n).map(|i| i as f64 * 0.4).collect());
    upload(
        &mut r,
        "wave",
        (0..n).map(|i| 1.0 + 0.9 * (i as f64 * 0.8).sin()).collect(),
    );
    upload(
        &mut r,
        "hi",
        (0..n).map(|i| 3.6 + 0.5 * (i as f64 * 0.5).cos()).collect(),
    );
    upload(
        &mut r,
        "lo",
        (0..n).map(|i| 2.6 + 0.4 * (i as f64 * 0.9).sin()).collect(),
    );
    let series = vec![
        line(
            "wave",
            "x",
            "wave",
            DataLineStyleConfig::new()
                .with_line_color(Color::from_rgb8(40, 90, 200))
                .with_line_width(5.0)
                .with_fill(Some(LineFill::ToBaseline(1.0)))
                .with_fill_color(Some(Color::from_rgb8(170, 195, 240)))
                .with_fill_pattern(Some(
                    FillPattern::new(FillPatternKind::DiagonalCross)
                        .with_spacing(16.0)
                        .with_line_width(1.5),
                )),
        ),
        line(
            "lo",
            "x",
            "lo",
            DataLineStyleConfig::new()
                .with_line_color(Color::from_rgb8(200, 120, 20))
                .with_line_width(1.5),
        ),
        line(
            "hi",
            "x",
            "hi",
            DataLineStyleConfig::new()
                .with_line_color(Color::from_rgb8(20, 150, 90))
                .with_line_width(1.5)
                .with_fill(Some(LineFill::ToSeries("lo".into())))
                .with_fill_color(Some(Color::new(0.1, 0.7, 0.4, 0.5)))
                .with_fill_pattern(Some(
                    FillPattern::new(FillPatternKind::Horizontal)
                        .with_spacing(14.0)
                        .with_color(Some(Color::from_rgb8(20, 20, 120))),
                )),
        ),
    ];
    assert_written_as_drawn(&mut r, &chart(420, 300), &series, "pattern_fills");
}

#[test]
fn error_bars_and_stems_are_written_as_the_png_draws_them() {
    let mut r = renderer_with(POOL_BYTES);
    let n = 7;
    upload(&mut r, "ex", (0..n).map(|i| i as f64 * 0.9 + 0.2).collect());
    upload(
        &mut r,
        "ey",
        (0..n).map(|i| 2.6 + 0.3 * (i as f64).sin()).collect(),
    );
    upload(
        &mut r,
        "sy",
        (0..n).map(|i| 0.2 + 0.08 * i as f64).collect(),
    );
    upload(
        &mut r,
        "sx_lo",
        (0..n).map(|i| 0.1 + 0.03 * i as f64).collect(),
    );
    upload(
        &mut r,
        "sx_hi",
        (0..n).map(|i| 0.25 - 0.02 * i as f64).collect(),
    );
    upload(&mut r, "style", (0..n).map(|i| (i % 3) as f64).collect());
    let table = vec![
        DataErrorBarPointStyleConfig::new(),
        DataErrorBarPointStyleConfig::new()
            .with_error_bar_color(Some(Color::new(0.8, 0.1, 0.1, 0.6)))
            .with_error_bar_width(Some(4.0)),
        DataErrorBarPointStyleConfig::new()
            .with_error_bar_cap_size(Some(14.0))
            .with_cap_width(Some(3.0)),
    ];
    let errors = ErrorBars::new(
        Some(ErrorRef::Asymmetric {
            lower: "sx_lo".into(),
            upper: "sx_hi".into(),
        }),
        Some(ErrorRef::Symmetric {
            column: "sy".into(),
        }),
        DataErrorBarStyleConfig::new()
            .with_error_bar_color(Color::from_rgb8(40, 40, 40))
            .with_error_bar_width(2.0)
            .with_error_bar_cap_size(8.0)
            .with_cap_width(2.0)
            .with_error_bar_style_table(Some(table))
            .with_error_bar_style_index_column(Some("style".into())),
    );
    let markers = DataScatterStyleConfig::new()
        .with_point_shape(ScatterShape::SquareFilled)
        .with_point_size(7.0)
        .with_point_color(Color::from_rgb8(30, 100, 200));
    upload(
        &mut r,
        "stem_y",
        (0..n).map(|i| 0.4 + 0.2 * i as f64).collect(),
    );
    upload(&mut r, "hx", (0..n).map(|i| 1.0 + 0.6 * i as f64).collect());
    upload(
        &mut r,
        "hy",
        (0..n).map(|i| 3.6 + 0.12 * i as f64).collect(),
    );
    let series = vec![
        SeriesConfig::new(
            "bars",
            "ex",
            "ey",
            DataRenderType::Xy(XySeries::scatter(markers.clone()).with_errors(Some(errors))),
        ),
        SeriesConfig::new(
            "stems",
            "ex",
            "stem_y",
            DataRenderType::Xy(
                XySeries::scatter(markers.clone()).with_stem(Some(
                    Stem::new()
                        .with_baseline(0.0)
                        .with_color(Color::new(0.2, 0.6, 0.3, 0.7))
                        .with_width(3.0)
                        .with_line_style(LineStylePreset::Dash),
                )),
            ),
        ),
        SeriesConfig::new(
            "across",
            "hx",
            "hy",
            DataRenderType::Xy(
                XySeries::scatter(markers).with_stem(Some(
                    Stem::new()
                        .with_baseline(0.5)
                        .with_direction(CategoryBarDirection::Horizontal)
                        .with_color(Color::from_rgb8(150, 60, 160))
                        .with_width(2.0),
                )),
            ),
        ),
    ];
    assert_written_as_drawn(&mut r, &chart(420, 300), &series, "errorbars");
}

#[test]
fn a_line_past_one_chunk_is_written_whole() {
    let mut r = renderer_with(POOL_BYTES);
    // Past one chunk of records, so the export reads several chunks.
    let n = (renderer::VECTOR_MARKS_CHUNK_BYTES / 48) as usize * 2 + 1234;
    upload(
        &mut r,
        "bx",
        (0..n).map(|i| i as f64 * 6.0 / n as f64).collect(),
    );
    upload(
        &mut r,
        "by",
        (0..n).map(|i| 2.0 + (i as f64 * 0.01).sin()).collect(),
    );
    let series = vec![line(
        "big",
        "bx",
        "by",
        DataLineStyleConfig::new()
            .with_line_color(Color::from_rgb8(20, 120, 61))
            .with_line_width(1.0),
    )];
    let text = svg(&mut r, &chart(300, 200), &series, marks(1.0));
    // The opaque solid line's segments are the subpaths of its paths.
    let segments: usize = text
        .lines()
        .filter(|l| l.contains("stroke=\"#14783d\""))
        .map(|l| l.matches('M').count())
        .sum();
    assert_eq!(segments, n - 1, "one stroke per segment");
}

/// A fill pattern over a translucent area fill (#936) has one colour in
/// every output: the PNG lays the ink, at the fill's alpha, over the fill,
/// as the SVG and PDF tiles do. The issue's colours, a coloured pattern
/// and the automatic contrast, at 1x and 2x.
#[test]
fn patterns_over_translucent_area_fills_are_written_as_drawn() {
    use renderer::{FillPattern, FillPatternKind};
    let mut r = renderer_with(POOL_BYTES);
    upload(&mut r, "x", vec![0.0, 4.0]);
    upload(&mut r, "y", vec![3.0, 3.0]);
    let lines = FillPattern::new(FillPatternKind::Vertical)
        .with_spacing(16.0)
        .with_line_width(5.0);
    for (pattern, label) in [
        (
            lines.with_color(Some(Color::from_rgb8(118, 46, 11))),
            "coloured",
        ),
        (lines, "auto"),
    ] {
        let series = vec![line(
            "area",
            "x",
            "y",
            DataLineStyleConfig::new()
                .with_line_color(Color::from_rgb8(40, 90, 200))
                .with_line_width(1.0)
                .with_fill(Some(LineFill::ToBaseline(0.5)))
                .with_fill_color(Some(Color::new(0.839, 0.329, 0.078, 0.35)))
                .with_fill_pattern(Some(pattern)),
        )];
        assert_translucent_written_as_drawn(
            &mut r,
            &chart(420, 300),
            &series,
            &format!("area_{label}"),
        );
    }
}

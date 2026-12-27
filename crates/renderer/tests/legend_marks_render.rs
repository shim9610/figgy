//! Legend marks drawn as their series draw (#921, #924), in the PNG at 1x
//! and 2x and in the SVG and PDF exports, each painted back:
//!
//! - a white filled marker with a red outline shows the red ring, and an
//!   open marker with an outline colour and a ground shows both, never the
//!   point colour (#921);
//! - a swatch widened to 2 em draws its fill, pattern and outline across
//!   the whole width, and a swatch without the width keeps its square
//!   (#924).
//!
//! The series' points lie outside the axis ranges, so every coloured pixel
//! of a picture is the legend's.
#![cfg(not(target_arch = "wasm32"))]

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/pdf_raster.rs"]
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
use harness::renderer_with;

use renderer::data_config::{
    DataLineStyleConfig, DataRenderType, DataScatterStyleConfig, ScatterShape, XySeries,
};
use renderer::text::SwatchOutline;
use renderer::{
    Chart, Color, ExportOptions, ExportSource, FillPattern, FillPatternKind, RasterImage, Renderer,
    SeriesConfig,
};

const POOL_BYTES: u64 = 64 * 1024 * 1024;
const WHITE: Color = Color::from_rgb8(255, 255, 255);
const RED: Color = Color::from_rgb8(220, 20, 20);
const BLUE: Color = Color::from_rgb8(20, 20, 230);
const YELLOW: Color = Color::from_rgb8(250, 200, 0);
const GREEN: Color = Color::from_rgb8(0, 150, 0);
const MAGENTA: Color = Color::from_rgb8(200, 0, 200);
const TEAL: Color = Color::from_rgb8(0, 170, 170);
const ORANGE: Color = Color::from_rgb8(240, 120, 0);
const SIZE: (u32, u32) = (420, 330);
const LEGEND_FONT_PX: f32 = 14.0;

fn upload(r: &mut Renderer) {
    for (id, values) in [("x", vec![100.0, 101.0]), ("y", vec![100.0, 101.0])] {
        match r.add_columns(&[(id, &values as &dyn renderer::ColumnSource)]) {
            Ok(_) | Err(renderer::FiggyError::Pool(_)) => {}
            Err(e) => panic!("{e:?}"),
        }
    }
}

fn markers(
    id: &str,
    shape: ScatterShape,
    point: Color,
    outline: Option<(Color, f32)>,
    ground: Option<Color>,
    line: Option<Color>,
) -> SeriesConfig {
    let style = DataScatterStyleConfig::new()
        .with_point_color(point)
        .with_point_shape(shape)
        .with_point_size(6.0)
        .with_point_style_table(None)
        .with_point_style_index_column(None)
        .with_point_style_overrides(None)
        .with_point_color_map(None)
        .with_point_size_map(None)
        .with_outline_color(outline.map(|(c, _)| c))
        .with_outline_width(outline.map(|(_, w)| w))
        .with_ground(ground);
    let render_type = match line {
        None => DataRenderType::Xy(XySeries::scatter(style)),
        Some(color) => DataRenderType::Xy(
            XySeries::line(DataLineStyleConfig::new().with_line_color(color))
                .with_scatter(Some(style)),
        ),
    };
    SeriesConfig::new(id, "x", "y", render_type).with_label(Some(renderer::text::RichText::plain(
        id,
        Color::BLACK,
        12.0,
        "",
    )))
}

fn chart_of(series: &[SeriesConfig]) -> Chart {
    let mut chart = Chart::sized(SIZE.0, SIZE.1).with_legend_from(series);
    chart.set_x_range(0.0, 10.0);
    chart.set_y_range(0.0, 10.0);
    chart.config_mut().legend.content.font_size = LEGEND_FONT_PX;
    chart
}

/// The chart at `scale` as the PNG, the SVG and the PDF draw it.
fn pictures(
    r: &mut Renderer,
    chart: &Chart,
    series: &[SeriesConfig],
    scale: f32,
) -> [(&'static str, RasterImage); 3] {
    let options = || ExportOptions::document(scale).with_clear(Color::WHITE);
    let png = r
        .export_rgba(ExportSource::chart(chart, series), options())
        .block_on()
        .expect("PNG export");
    let svg = r
        .export_svg(ExportSource::chart(chart, series), options())
        .block_on()
        .expect("SVG export");
    let pdf = r
        .export_pdf(ExportSource::chart(chart, series), options())
        .block_on()
        .expect("PDF export");
    let size = (png.width, png.height);
    let pdf = pdf_raster::rasterize(&pdf_structure::read(&pdf), size);
    [
        ("PNG", png),
        ("SVG", svg_raster::rasterize(&svg)),
        ("PDF", pdf),
    ]
}

fn near(p: &[u8], c: Color) -> bool {
    let [r, g, b] = [c.r, c.g, c.b].map(|v| (v * 255.0).round() as i32);
    p[3] > 200
        && (p[0] as i32 - r).abs() < 40
        && (p[1] as i32 - g).abs() < 40
        && (p[2] as i32 - b).abs() < 40
}

/// The pixels of `img` drawn in `c` itself: a fill, which is solid.
fn count_solid(img: &RasterImage, c: Color) -> usize {
    img.rgba.chunks_exact(4).filter(|p| near(p, c)).count()
}

/// The pixels of `img` tinted toward `c`: `c` itself, or `c` blended with
/// the white ground by antialiasing, which a thin unhinted stroke (an open
/// glyph in a vector export) is throughout. A pixel is tinted when each
/// channel lies between `c`'s and white's and it is at least a third of
/// the way from white to `c`.
fn count(img: &RasterImage, c: Color) -> usize {
    let target = [c.r, c.g, c.b].map(|v| v * 255.0);
    img.rgba
        .chunks_exact(4)
        .filter(|p| {
            if p[3] < 200 {
                return false;
            }
            // The share of the way from white to `c` per channel, where
            // `c` differs from white.
            let shares: Vec<f32> = (0..3)
                .filter(|&k| 255.0 - target[k] > 60.0)
                .map(|k| (255.0 - p[k] as f32) / (255.0 - target[k]))
                .collect();
            let lo = shares.iter().cloned().fold(f32::INFINITY, f32::min);
            let hi = shares.iter().cloned().fold(0.0, f32::max);
            // Channels where `c` is white stay near white, scaled by share.
            let white_ok = (0..3)
                .filter(|&k| 255.0 - target[k] <= 60.0)
                .all(|k| p[k] as f32 >= 255.0 - 60.0 - (255.0 - target[k]));
            !shares.is_empty() && lo > 0.33 && hi - lo < 0.35 && white_ok
        })
        .count()
}

/// The widest run of `c` on any row of `img`.
fn widest_run(img: &RasterImage, c: Color) -> u32 {
    let mut best = 0;
    for y in 0..img.height {
        let mut run = 0;
        for x in 0..img.width {
            let i = ((y * img.width + x) * 4) as usize;
            if near(&img.rgba[i..i + 4], c) {
                run += 1;
                best = best.max(run);
            } else {
                run = 0;
            }
        }
    }
    best
}

/// #921, the issue's two series, alone and on a line: the legend shows the
/// red ring of the white marker, the blue outline and the yellow ground of
/// the open square, and never the open square's green point colour, at
/// 1x and 2x, in the PNG, the SVG and the PDF.
#[test]
fn outlined_and_grounded_markers_show_their_colours_in_the_legend() {
    let mut r = renderer_with(POOL_BYTES);
    upload(&mut r);
    for line in [None, Some(Color::from_rgb8(90, 90, 90))] {
        let series = vec![
            markers(
                "ringed",
                ScatterShape::CircleFilled,
                WHITE,
                Some((RED, 2.0)),
                None,
                line,
            ),
            markers(
                "grounded",
                ScatterShape::Square,
                GREEN,
                Some((BLUE, 1.5)),
                Some(YELLOW),
                line,
            ),
        ];
        let chart = chart_of(&series);
        for scale in [1.0, 2.0] {
            let area = (scale * scale) as usize;
            for (kind, img) in pictures(&mut r, &chart, &series, scale) {
                let at = format!("{kind} {scale}x, line {}", line.is_some());
                assert!(count(&img, RED) > 20 * area, "{at}: the red ring");
                assert!(count(&img, BLUE) > 10 * area, "{at}: the blue outline");
                assert!(count(&img, YELLOW) > 10 * area, "{at}: the yellow ground");
                assert_eq!(count_solid(&img, GREEN), 0, "{at}: no point colour");
            }
        }
    }
}

/// #921: a marker without the outline fields draws its glyph in its point
/// colour alone, as before: no ring and no ground.
#[test]
fn markers_without_outline_fields_draw_their_point_colour_alone() {
    let mut r = renderer_with(POOL_BYTES);
    upload(&mut r);
    let series = vec![
        markers("filled", ScatterShape::CircleFilled, RED, None, None, None),
        markers("open", ScatterShape::Square, BLUE, None, None, None),
    ];
    let chart = chart_of(&series);
    for scale in [1.0, 2.0] {
        for (kind, img) in pictures(&mut r, &chart, &series, scale) {
            assert!(count(&img, RED) > 0, "{kind} {scale}x");
            assert!(count(&img, BLUE) > 0, "{kind} {scale}x");
            assert_eq!(count_solid(&img, YELLOW), 0, "{kind} {scale}x");
        }
    }
}

/// #924: a swatch 2 em wide draws its outline across the full width, its
/// fill and its pattern inside, at 1x and 2x, in the PNG, the SVG and the
/// PDF; without the width the same swatch keeps its square.
#[test]
fn a_wide_swatch_draws_fill_pattern_and_outline_across_its_width() {
    let mut r = renderer_with(POOL_BYTES);
    let swatch = |width: Option<f32>| {
        let mut chart = Chart::sized(SIZE.0, SIZE.1).with_legend_swatch("bars", TEAL);
        chart.config_mut().legend.content.font_size = LEGEND_FONT_PX;
        for segment in chart
            .config_mut()
            .legend
            .content
            .segments
            .iter_mut()
            .filter(|s| s.field_em.is_some())
        {
            *segment = segment
                .clone()
                .with_swatch_pattern(Some(
                    FillPattern::new(FillPatternKind::Vertical).with_color(Some(ORANGE)),
                ))
                .with_swatch_outline(Some(SwatchOutline {
                    color: MAGENTA,
                    width_em: 0.12,
                }))
                .with_swatch_width(width);
        }
        chart
    };
    let wide = swatch(Some(2.0));
    let square = swatch(None);
    for scale in [1.0, 2.0] {
        let want = 2.0 * LEGEND_FONT_PX * scale;
        let squares = pictures(&mut r, &square, &[], scale);
        for (kind, img) in pictures(&mut r, &wide, &[], scale) {
            let at = format!("{kind} {scale}x");
            let run = widest_run(&img, MAGENTA) as f32;
            assert!(
                (run - want).abs() <= 2.0 * scale,
                "{at}: outline {run} px, want {want}"
            );
            assert!(count(&img, TEAL) > 0, "{at}: the fill");
            assert!(count(&img, ORANGE) > 0, "{at}: the pattern");
            let square = &squares.iter().find(|(k, _)| *k == kind).unwrap().1;
            let square_run = widest_run(square, MAGENTA) as f32;
            assert!(
                square_run > 0.0 && square_run < LEGEND_FONT_PX * scale,
                "{at}: the square keeps its width, {square_run} px"
            );
            assert!(
                count(&img, TEAL) > count(square, TEAL),
                "{at}: the wide fill is larger"
            );
        }
    }
}

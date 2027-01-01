//! Legend marks drawn as their series draw (#921, #924), in the PNG at 1x
//! and 2x and in the SVG and PDF exports, each painted back:
//!
//! - a white filled marker with a red outline shows the red ring, and an
//!   open marker with an outline colour and a ground shows both, never the
//!   point colour (#921);
//! - a swatch widened to 2 em draws its fill, pattern and outline across
//!   the whole width, and a swatch without the width keeps its square
//!   (#924);
//! - a swatch given a height draws its outline that high, as a square when
//!   it has no width and as a rectangle when it has one (#1054).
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
    img.rgba.chunks_exact(4).filter(|p| tinted(p, c)).count()
}

/// Whether `p` is `c` or `c` blended with the white ground ([`count`]).
fn tinted(p: &[u8], c: Color) -> bool {
    let target = [c.r, c.g, c.b].map(|v| v * 255.0);
    if p[3] < 200 {
        return false;
    }
    // The share of the way from white to `c` per channel, where `c`
    // differs from white.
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

/// The tallest run of `c` in any column of `img`.
fn tallest_run(img: &RasterImage, c: Color) -> u32 {
    let mut best = 0;
    for x in 0..img.width {
        let mut run = 0;
        for y in 0..img.height {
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

/// #1054: a swatch given a height draws its outline that high and its
/// fill and pattern inside, at 1x and 2x, in the PNG, the SVG and the PDF:
/// a square that high without a width, a rectangle with one. Without the
/// height the mark keeps the glyph's ink height, about half an em.
#[test]
fn a_swatch_height_sets_the_marks_height() {
    let mut r = renderer_with(POOL_BYTES);
    let swatch = |width: Option<f32>, height: Option<f32>| {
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
                .with_swatch_width(width)
                .with_swatch_height(height);
        }
        assert!(chart.config().legend.content.spacing_and_swatches_valid());
        chart
    };
    let cases = [
        // (width, height): the mark's width and height in em.
        (None, Some(0.75), 0.75, 0.75),
        (Some(2.0), Some(1.0), 2.0, 1.0),
    ];
    for scale in [1.0, 2.0] {
        let em = LEGEND_FONT_PX * scale;
        let plain = pictures(&mut r, &swatch(None, None), &[], scale);
        for (width, height, want_w, want_h) in cases {
            let chart = swatch(width, height);
            for (kind, img) in pictures(&mut r, &chart, &[], scale) {
                let at = format!("{kind} {scale}x {width:?}x{height:?}");
                let (w, h) = (
                    widest_run(&img, MAGENTA) as f32,
                    tallest_run(&img, MAGENTA) as f32,
                );
                assert!(
                    (w - want_w * em).abs() <= 2.0 * scale,
                    "{at}: outline {w} px wide, want {}",
                    want_w * em
                );
                assert!(
                    (h - want_h * em).abs() <= 2.0 * scale,
                    "{at}: outline {h} px high, want {}",
                    want_h * em
                );
                assert!(count(&img, TEAL) > 0, "{at}: the fill");
                // A square 10 px across at 1x blends its pattern's thin
                // lines with the fill; the larger marks show them.
                if want_w * em >= 20.0 {
                    assert!(count(&img, ORANGE) > 0, "{at}: the pattern");
                }
                let old = &plain.iter().find(|(k, _)| *k == kind).unwrap().1;
                let old_h = tallest_run(old, MAGENTA) as f32;
                assert!(
                    old_h > 0.0 && old_h < 0.6 * em,
                    "{at}: without a height the mark keeps its glyph's, {old_h} px"
                );
            }
        }
    }
}

/// Whether `p` is the white ground: no ink.
fn blank(p: &[u8]) -> bool {
    p[3] < 40 || (p[0] > 235 && p[1] > 235 && p[2] > 235)
}

/// The mark's unbroken length on `img`: on the row where `line` runs
/// longest, the longest run of inked pixels through `line`'s ink. A line
/// with a gap beside its marker breaks into runs shorter than its field.
fn unbroken_mark(img: &RasterImage, line: Color) -> u32 {
    let (mut row, mut best) = (0, 0);
    for y in 0..img.height {
        let n = (0..img.width)
            .filter(|&x| {
                let i = ((y * img.width + x) * 4) as usize;
                tinted(&img.rgba[i..i + 4], line)
            })
            .count();
        if n > best {
            (row, best) = (y, n);
        }
    }
    let (mut longest, mut run, mut has_line) = (0, 0, false);
    for x in 0..img.width {
        let i = ((row * img.width + x) * 4) as usize;
        let p = &img.rgba[i..i + 4];
        if blank(p) {
            (run, has_line) = (0, false);
        } else {
            run += 1;
            has_line |= tinted(p, line);
            if has_line {
                longest = longest.max(run);
            }
        }
    }
    longest
}

/// #951: the line of a series with markers runs up to its marker, as the
/// plot draws it, for filled and open markers, with and without an
/// outline, at 1x and 2x, in the PNG, the SVG and the PDF: the line's row
/// runs unbroken across the field. Before, a fixed
/// 0.7 em field around the glyph left blank on both sides of it.
#[test]
fn a_lines_marker_meets_the_line() {
    let mut r = renderer_with(POOL_BYTES);
    upload(&mut r);
    let line = BLUE;
    for (shape, outline, ground) in [
        (ScatterShape::CircleFilled, None, None),
        (ScatterShape::SquareFilled, None, None),
        (ScatterShape::TriangleFilled, None, None),
        (ScatterShape::DiamondFilled, None, None),
        (ScatterShape::Square, None, None),
        (ScatterShape::Circle, None, Some(YELLOW)),
        (ScatterShape::CircleFilled, Some((RED, 2.0)), None),
    ] {
        let series = vec![markers(
            "m",
            shape.clone(),
            RED,
            outline,
            ground,
            Some(line),
        )];
        let chart = chart_of(&series);
        for scale in [1.0, 2.0] {
            for (kind, img) in pictures(&mut r, &chart, &series, scale) {
                let run = unbroken_mark(&img, line) as f32;
                assert!(
                    run >= 1.9 * LEGEND_FONT_PX * scale,
                    "{shape:?} {kind} {scale}x: the line and its marker run unbroken {run} px"
                );
            }
        }
    }
}

/// #951, checked in the other mark of a rule and a glyph: a vector
/// series' shaft already runs up to its head (its head's field is as wide
/// as its ink), and keeps doing so.
#[test]
fn an_arrows_shaft_meets_its_head() {
    let mut r = renderer_with(POOL_BYTES);
    let arrows = SeriesConfig::vectors("v", "x", "y", "u", "w").with_label(Some(
        renderer::text::RichText::plain("v", Color::BLACK, 12.0, ""),
    ));
    let mut chart = Chart::sized(SIZE.0, SIZE.1).with_legend_from(std::slice::from_ref(&arrows));
    chart.config_mut().legend.content.font_size = LEGEND_FONT_PX;
    for segment in chart.config_mut().legend.content.segments.iter_mut() {
        if segment.color.is_some() {
            segment.color = Some(BLUE);
        }
    }
    for scale in [1.0, 2.0] {
        for (kind, img) in pictures(&mut r, &chart, &[], scale) {
            let run = unbroken_mark(&img, BLUE) as f32;
            assert!(
                run >= 1.8 * LEGEND_FONT_PX * scale,
                "{kind} {scale}x: the shaft and head run unbroken {run} px"
            );
        }
    }
}

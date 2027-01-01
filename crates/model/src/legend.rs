//! Legend model — the whole legend is **one rich inline document**
//! ([`Legend::content`]).
//!
//! Design points:
//! - **Symbols are fixed-width rich segments.** A line sample is a drawn
//!   horizontal rule whose em dash text is only a fallback, while a scatter
//!   sample is a geometric-shape glyph (`●`, `■`, …) centered in its field.
//!   Each symbol form occupies the same 2 em total advance and carries a
//!   per-segment `RichSegment.color` override, so marks line up and use the
//!   same layout path on screen and in PNG export.
//! - **Everything is explicit in the SSoT.** Line breaks are `'\n'` segments,
//!   and symbols remain inline segment sequences, so a one-line legend,
//!   mid-text symbols, and any custom arrangement are all explicit.
//! - **Font and font size are live.** `content.font` / `content.font_size`
//!   (and per-segment overrides) are consumed at draw time, so SSoT edits
//!   after composition still apply.
//!
//! Composition helpers cover the common cases: [`symbol_segments`] /
//! [`series_symbol_segments`] build a colored symbol, [`append_legend_entry`]
//! appends "fixed-width symbol + space + tab + label" as a new line. Fully
//! custom layouts edit `content.segments` directly.

use crate::color::Color;
use crate::colormap::ColorMap;
use crate::data_config::{
    BoxSeries, CategoryBarSeries, DataRenderType, HistogramSeries, ParallelSeries, RangeBarSeries,
    ScatterShape, SeriesConfig, StreamlineSeries, TernarySeries, VectorSeries,
};
use crate::line::LineStylePreset;
use crate::text::{CharSet, RichSegment, RichText, rich_segments_from_text};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum LegendCorner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Sample kinds for the convenience builders (mirrors what a series draws).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum LegendEntryKind {
    /// Line sample only.
    Line,
    /// Point sample only.
    Scatter,
    /// Line + point sample.
    LineScatter,
}

/// The compact legend character for a [`ScatterShape`]. Exact geometric
/// glyphs are used where a bundled face covers them: Liberation Sans has the
/// filled triangles, and the open ones (`△ ▽ ◁ ▷`) draw from the bundled
/// math face through the per-character fallback (#824), so an open and a
/// filled triangle differ in the legend as they do in the chart.
/// Pentagon/hexagon/octagon fall back to familiar marker-code letters.
pub fn scatter_shape_char(shape: &ScatterShape) -> char {
    match shape {
        ScatterShape::Circle => '○',
        ScatterShape::CircleFilled => '●',
        ScatterShape::Square => '□',
        ScatterShape::SquareFilled => '■',
        ScatterShape::Triangle => '△',
        ScatterShape::TriangleFilled => '▲',
        ScatterShape::TriangleDown => '▽',
        ScatterShape::TriangleDownFilled => '▼',
        ScatterShape::TriangleLeft => '◁',
        ScatterShape::TriangleLeftFilled => '◄',
        ScatterShape::TriangleRight => '▷',
        ScatterShape::TriangleRightFilled => '►',
        ScatterShape::Diamond => '◊',
        ScatterShape::DiamondFilled => '♦',
        ScatterShape::Cross => '×',
        ScatterShape::CrossFilled => '×',
        ScatterShape::Plus => '+',
        ScatterShape::PlusFilled => '+',
        ScatterShape::Pentagon => 'p',
        ScatterShape::PentagonFilled => 'p',
        ScatterShape::Hexagon => 'h',
        ScatterShape::HexagonFilled => 'h',
        ScatterShape::Octagon => '8',
        ScatterShape::OctagonFilled => '8',
        ScatterShape::Star => '*',
        ScatterShape::StarFilled => '*',
        ScatterShape::Tick => '|',
    }
}

/// Every symbol form spans exactly this many em (× legend font size), so
/// marks line up regardless of shape: a lone line, a lone glyph, and a
/// line-through-glyph all advance the pen by the same fixed field.
pub const SYMBOL_FIELD_EM: f32 = 2.0;
/// The legend font size, in px, that series marks are scaled for: a dash
/// pattern or stroke width of `w` px is stored as `w / 14` em, so the mark
/// matches its series exactly at the documented 14 px legend and keeps its
/// proportions at any other legend size.
const LEGEND_NOMINAL_FONT_PX: f32 = 14.0;

/// The thickest rule a series mark stores, in em: the
/// [`RichText::within_limits`] bound.
const MAX_RULE_THICKNESS_EM: f32 = 4.0;

/// The rule thickness, in em, of the mark of a series stroked `width_px`
/// wide: the stroke at the nominal legend size, and never thinner than the
/// rule every legend drew before marks took their series' width
/// ([`crate::text::RULE_THICKNESS_EM`]), so a hairline series keeps a
/// readable mark.
fn rule_thickness_em(width_px: f32) -> f32 {
    let em = if width_px.is_finite() {
        width_px / LEGEND_NOMINAL_FONT_PX
    } else {
        0.0
    };
    em.clamp(crate::text::RULE_THICKNESS_EM, MAX_RULE_THICKNESS_EM)
}

fn rule_dash_em(style: LineStylePreset) -> Option<Vec<f32>> {
    let pattern = style.pattern();
    if pattern.is_empty() {
        None
    } else {
        Some(pattern.iter().map(|v| v / LEGEND_NOMINAL_FONT_PX).collect())
    }
}

#[cfg(test)]
mod legend_update_tests {
    use super::*;
    use crate::data_config::DataLineStyleConfig;
    use crate::line::LineStylePreset;
    use crate::text::TextAlign;

    fn line_cfg(color: Color, line_style: LineStylePreset) -> SeriesConfig {
        SeriesConfig {
            series_id: "s".into(),
            source_id: None,
            label: None,
            x_column: "x".into(),
            y_column: "y".into(),
            z_column: None,
            x_segment_column: None,
            y_segment_column: None,
            highlight_rows: None,
            draw_order: None,
            pixel_offset: [0.0, 0.0],
            render_type: DataRenderType::Xy(crate::data_config::XySeries {
                scatter: None,
                line: Some(DataLineStyleConfig {
                    line_style,
                    line_color: color,
                    line_width: 1.0,
                    fill: None,
                    fill_color: None,
                    fill_pattern: None,
                    interpolation: crate::data_config::LineInterpolation::Linear,
                }),
                errors: None,
                stem: None,
            }),
        }
    }

    fn empty_content() -> RichText {
        RichText {
            line_height_em: None,
            segments: Vec::new(),
            color: Color::BLACK,
            font_size: 14.0,
            font: String::new(),
            align: TextAlign::Left,
        }
    }

    #[test]
    fn dashed_series_symbol_carries_rule_dash() {
        let red = Color::new(1.0, 0.0, 0.0, 1.0);
        let segs = series_symbol_segments(&line_cfg(red, LineStylePreset::Dash), None);
        assert_eq!(segs.len(), 1);
        assert!(segs[0].rule);
        assert_eq!(segs[0].color, Some(red));
        assert_eq!(
            segs[0].rule_dash.as_deref(),
            Some(&[8.0 / 14.0, 4.0 / 14.0][..])
        );
    }

    // A line mark is as thick as its series stroke at the nominal 14 px
    // legend, and never thinner than the legacy rule (#357).
    #[test]
    fn line_mark_takes_the_series_stroke_width() {
        let mut cfg = line_cfg(Color::BLACK, LineStylePreset::Solid);
        let thickness = |cfg: &SeriesConfig| {
            let segs = series_symbol_segments(cfg, None);
            assert!(segs[0].rule);
            segs[0].rule_thickness_em
        };
        let set_width = |cfg: &mut SeriesConfig, width: f32| {
            if let DataRenderType::Xy(xy) = &mut cfg.render_type {
                xy.line.as_mut().unwrap().line_width = width;
            }
        };
        // 1 px is thinner than the legacy bar: the legacy bar is kept.
        assert_eq!(thickness(&cfg), Some(crate::text::RULE_THICKNESS_EM));
        set_width(&mut cfg, 3.0);
        assert_eq!(thickness(&cfg), Some(3.0 / 14.0));
        // The stored value stays inside the document limits.
        set_width(&mut cfg, 1000.0);
        assert_eq!(thickness(&cfg), Some(MAX_RULE_THICKNESS_EM));
        // A dashed series keeps its dash with the new thickness.
        let mut dashed = line_cfg(Color::BLACK, LineStylePreset::Dash);
        set_width(&mut dashed, 3.0);
        let segs = series_symbol_segments(&dashed, None);
        assert!(segs[0].rule_dash.is_some());
        assert_eq!(segs[0].rule_thickness_em, Some(3.0 / 14.0));
        // The builder with no series stores none: the default bar.
        let plain = symbol_segments(&LegendEntryKind::Line, Color::BLACK);
        assert_eq!(plain[0].rule_thickness_em, None);
    }

    // Both rules of a line-and-marker mark take the series stroke width.
    #[test]
    fn line_and_marker_rules_take_the_series_stroke_width() {
        let mut cfg = line_cfg(Color::BLACK, LineStylePreset::Solid);
        if let DataRenderType::Xy(xy) = &mut cfg.render_type {
            xy.line.as_mut().unwrap().line_width = 2.8;
            // A literal, not `Default`: the model's tests also build
            // without the `helpers` feature (#266).
            xy.scatter = Some(crate::data_config::DataScatterStyleConfig {
                outline_color: None,
                outline_width: None,
                ground: None,
                point_color: Color::BLACK,
                point_shape: crate::data_config::ScatterShape::CircleFilled,
                point_size: 6.0,
                point_style_table: None,
                point_style_index_column: None,
                point_style_overrides: None,
                point_color_map: None,
                point_size_map: None,
            });
        }
        let segs = series_symbol_segments(&cfg, None);
        let rules: Vec<_> = segs.iter().filter(|s| s.rule).collect();
        assert_eq!(rules.len(), 2);
        assert!(rules.iter().all(|s| s.rule_thickness_em == Some(0.2)));
    }

    #[test]
    fn symbol_update_preserves_user_text_and_label_newlines() {
        let red = Color::new(1.0, 0.0, 0.0, 1.0);
        let blue = Color::new(0.0, 0.0, 1.0, 1.0);
        let green = Color::new(0.0, 0.8, 0.0, 1.0);
        let mut content = empty_content();
        append_legend_entry(
            &mut content,
            series_symbol_segments(&line_cfg(red, LineStylePreset::Solid), None),
            "line 1\nline 2",
        );
        append_legend_entry(
            &mut content,
            series_symbol_segments(&line_cfg(blue, LineStylePreset::Solid), None),
            "beta",
        );

        let series = [
            line_cfg(green, LineStylePreset::Dash),
            line_cfg(red, LineStylePreset::Dot),
        ];
        assert_eq!(
            update_legend_symbols_preserving_text(&mut content, &series, None),
            2
        );
        let text: String = content.segments.iter().map(|s| s.text).collect();

        assert_eq!(legend_entry_count(&content), 2);
        assert!(text.contains("line 1\nline 2"));
        assert!(text.contains("beta"));
        assert_eq!(content.segments[0].color, Some(green));
        assert!(content.segments[0].rule_dash.is_some());
    }

    #[test]
    fn label_update_and_remove_touch_only_target_entry() {
        let mut content = empty_content();
        append_legend_entry(
            &mut content,
            series_symbol_segments(&line_cfg(Color::BLACK, LineStylePreset::Solid), None),
            "alpha",
        );
        append_legend_entry(
            &mut content,
            series_symbol_segments(&line_cfg(Color::BLACK, LineStylePreset::Solid), None),
            "beta",
        );

        set_legend_entry_label(
            &mut content,
            1,
            series_symbol_segments(&line_cfg(Color::BLACK, LineStylePreset::Solid), None),
            rich_segments_from_text("gamma"),
        );
        let text: String = content.segments.iter().map(|s| s.text).collect();
        assert!(text.contains("alpha"));
        assert!(text.contains("gamma"));
        assert!(!text.contains("beta"));

        assert!(remove_legend_entry(&mut content, 0));
        let text: String = content.segments.iter().map(|s| s.text).collect();
        assert!(!text.contains("alpha"));
        assert!(text.contains("gamma"));
        assert_eq!(legend_entry_count(&content), 1);
    }

    #[test]
    fn custom_legend_without_auto_entry_shape_is_left_untouched() {
        let mut content = RichText::plain("custom legend text", Color::BLACK, 14.0, "");
        let before = content.clone();
        assert_eq!(
            update_legend_symbols_preserving_text(
                &mut content,
                &[line_cfg(Color::BLACK, LineStylePreset::Solid)],
                None,
            ),
            0
        );
        assert_eq!(content, before);
        assert!(!remove_legend_entry(&mut content, 0));
    }
}

/// A rule `width_em` long in `color` and `style`, `width_px` thick when
/// it has a series stroke ([`rule_thickness_em`]), over `band`.
fn styled_rule(
    width_em: f32,
    color: Color,
    style: LineStylePreset,
    band: Option<Color>,
    width_px: Option<f32>,
) -> RichSegment {
    match rule_dash_em(style) {
        Some(dash) => RichSegment::dashed_rule(width_em, Some(color), dash),
        None => RichSegment::rule(width_em, Some(color)),
    }
    .with_rule_thickness(width_px.map(rule_thickness_em))
    .with_rule_band(band)
}

/// Line sample: a drawn rule filling the whole symbol field — exact length,
/// unlike any dash glyph — as thick as the series stroke `width_px`.
/// `band` paints the fill colour under the rule, inside the same fixed
/// field, for a series that fills the area under its line.
fn line_symbol(
    color: Color,
    style: LineStylePreset,
    band: Option<Color>,
    width_px: Option<f32>,
) -> Vec<RichSegment> {
    vec![styled_rule(SYMBOL_FIELD_EM, color, style, band, width_px)]
}

/// Point sample: the shape's glyph centered in the symbol field.
fn scatter_symbol(shape: &ScatterShape, color: Color) -> Vec<RichSegment> {
    vec![RichSegment::fielded(
        scatter_shape_char(shape),
        SYMBOL_FIELD_EM,
        Some(color),
    )]
}

/// The legend glyph of a marker drawn with `scatter`'s style, `field_em`
/// wide (#921), as the size legend draws the same marker: a filled shape
/// in its point colour, ringed by its outline when the series sets one; an
/// open shape, a cross, a plus and a tick in the outline colour (the point
/// colour when none is set), an open shape over its ground.
fn marker_segment(
    scatter: &crate::data_config::DataScatterStyleConfig,
    field_em: f32,
) -> RichSegment {
    let shape = &scatter.point_shape;
    let (base, filled) = crate::internal::chrome::marker_base_shape(shape);
    let outline_color = scatter.outline_color.unwrap_or(scatter.point_color);
    if filled {
        let outlined = scatter.outline_color.is_some() || scatter.outline_width.is_some();
        RichSegment::fielded(
            scatter_shape_char(shape),
            field_em,
            Some(scatter.point_color),
        )
        .with_swatch_outline(swatch_outline(
            outlined,
            scatter
                .outline_width
                .unwrap_or(crate::internal::chrome::MARKER_OUTLINE_WIDTH_PX),
            outline_color,
        ))
    } else {
        // A cross, a plus and a tick have no inside.
        let ground = scatter.ground.filter(|_| !matches!(base, 4 | 8 | 13));
        RichSegment::fielded(scatter_shape_char(shape), field_em, Some(outline_color))
            .with_swatch_ground(ground)
    }
}

/// A marker sample: the marker's glyph centered in the symbol field, with
/// its outline and ground (#921).
fn marker_symbol(scatter: &crate::data_config::DataScatterStyleConfig) -> Vec<RichSegment> {
    vec![marker_segment(scatter, SYMBOL_FIELD_EM)]
}

/// A filled swatch: the filled square glyph, with the series' fill pattern
/// drawn over it (#790) and its outline around it (#825).
fn swatch_symbol(
    color: Color,
    pattern: Option<crate::FillPattern>,
    outline: Option<crate::text::SwatchOutline>,
) -> Vec<RichSegment> {
    scatter_symbol(&ScatterShape::SquareFilled, color)
        .into_iter()
        .map(|segment| {
            segment
                .with_swatch_pattern(pattern)
                .with_swatch_outline(outline)
        })
        .collect()
}

/// The swatch outline of a polygon or fish series whose polygons are
/// `fill`ed and outlined by `outline` (#921): the outline's colour, or the
/// fill's when it names none, at the outline's opacity.
fn polygon_swatch_outline(
    outline: Option<&crate::polygon::PolygonOutline>,
    fill: Color,
) -> Option<crate::text::SwatchOutline> {
    let outline = outline?;
    let color = outline.color.unwrap_or(fill);
    let alpha = (color.a * outline.opacity).clamp(0.0, 1.0);
    swatch_outline(alpha > 0.0, outline.width_px, Color { a: alpha, ..color })
}

/// The swatch outline of a tile matrix glyph outlined by `outline` (#921).
fn tile_swatch_outline(
    outline: Option<&crate::data_config::TileOutline>,
) -> Option<crate::text::SwatchOutline> {
    outline.and_then(|outline| swatch_outline(true, outline.width, outline.color))
}

/// The swatch outline of a series outlined `width_px` wide in `color`
/// (#825): the stroke at the nominal legend size, kept inside the limits a
/// rich text holds ([`RichText::within_limits`]). `None` when the series
/// draws no outline or a zero width.
fn swatch_outline(on: bool, width_px: f32, color: Color) -> Option<crate::text::SwatchOutline> {
    (on && width_px.is_finite() && width_px > 0.0).then(|| crate::text::SwatchOutline {
        color,
        width_em: (width_px / LEGEND_NOMINAL_FONT_PX).clamp(0.01, 1.0),
    })
}

/// Line + point sample (#951): the line's two halves meeting at the middle
/// of the field and the marker's glyph centred there in a field of no
/// width, so the line runs up to the marker's edge (and, through an open
/// marker without a ground, across it) as the plot draws it. The rules
/// sum to exactly [`SYMBOL_FIELD_EM`], so the mark is as long as a lone
/// line mark; the renderer draws a cell's rules under its glyphs and
/// continues a dash pattern across the marker, so the line is one stroke.
///
/// The rules take the line's colour and the glyph the points' colour, so a
/// series whose line and points differ shows both (#824).
fn line_scatter_symbol_with_style(
    marker: impl FnOnce(f32) -> RichSegment,
    line_color: Color,
    style: LineStylePreset,
    band: Option<Color>,
    width_px: Option<f32>,
) -> Vec<RichSegment> {
    let rule_em = SYMBOL_FIELD_EM * 0.5;
    let rule = |width_em| styled_rule(width_em, line_color, style, band, width_px);
    vec![rule(rule_em), marker(0.0), rule(rule_em)]
}

/// Arrow sample: a rule for the shaft, as thick as the series' shaft
/// `width_px`, and the right-pointing head glyph, the two fields summing to
/// exactly [`SYMBOL_FIELD_EM`] like the other marks.
fn vector_symbol(color: Color, width_px: f32) -> Vec<RichSegment> {
    let glyph_em = 0.6;
    vec![
        RichSegment::rule(SYMBOL_FIELD_EM - glyph_em, Some(color))
            .with_rule_thickness(Some(rule_thickness_em(width_px))),
        RichSegment::fielded(
            scatter_shape_char(&ScatterShape::TriangleRightFilled),
            glyph_em,
            Some(color),
        ),
    ]
}

/// Symbol segments for the convenience-builder [`LegendEntryKind`]: each
/// segment carries `color: Some(color)` so the mark keeps the series color
/// independent of the document-level text color. No series stroke is known
/// here, so a line rule stores no thickness and draws the default
/// [`crate::text::RULE_THICKNESS_EM`].
pub fn symbol_segments(kind: &LegendEntryKind, color: Color) -> Vec<RichSegment> {
    match kind {
        LegendEntryKind::Line => line_symbol(color, LineStylePreset::Solid, None, None),
        LegendEntryKind::Scatter => scatter_symbol(&ScatterShape::CircleFilled, color),
        LegendEntryKind::LineScatter => line_scatter_symbol_with_style(
            |em| {
                RichSegment::fielded(
                    scatter_shape_char(&ScatterShape::CircleFilled),
                    em,
                    Some(color),
                )
            },
            color,
            LineStylePreset::Solid,
            None,
            None,
        ),
    }
}

/// Blank mark of exactly [`SYMBOL_FIELD_EM`] — a label-only legend row.
///
/// Used for a heatmap when no colour map is known: its colours are a ramp,
/// not a single swatch. It is a spacer rather than an empty vec because every series
/// must still produce exactly one entry: legend entry `i` **is** series `i`
/// (`update_legend_symbols_preserving_text` zips the two positionally, and the
/// web layer passes series indices to `set_legend_entry_label`), so a skipped
/// entry would re-point every later row's symbol at the wrong series. Full field
/// width also keeps the tab-aligned symbol column the same width on every row.
fn blank_symbol() -> Vec<RichSegment> {
    vec![RichSegment::fielded(' ', SYMBOL_FIELD_EM, None)]
}

/// Steps of a colour map swatch across the symbol field.
const COLORMAP_SWATCH_STEPS: usize = 6;

/// Colour map swatch: the map's ramp, low to high, as equal flat bands
/// filling [`SYMBOL_FIELD_EM`], each band a rule over a fill band of its
/// colour. The colours are the colourbar's, not dimmed by a fill opacity, so
/// the row reads as "this series is drawn with that map".
fn colormap_symbol(map: &ColorMap) -> Vec<RichSegment> {
    let width = SYMBOL_FIELD_EM / COLORMAP_SWATCH_STEPS as f32;
    (0..COLORMAP_SWATCH_STEPS)
        .map(|step| {
            let color = map.sample((step as f32 + 0.5) / COLORMAP_SWATCH_STEPS as f32);
            RichSegment::rule(width, Some(color)).with_rule_band(Some(color))
        })
        .collect()
}

/// Symbol segments matching a series declaration: line / scatter / combined,
/// shape and color taken from the render type's sub-styles.
///
/// A line with a fill carries a band of the fill colour under its rule
/// ([`DataLineStyleConfig::effective_fill_color`]), inside the same fixed
/// symbol field. A heatmap shows a swatch of `colormap`, the colour map that
/// draws it (its chart's colourbar map); without one the mark is blank.
///
/// [`DataLineStyleConfig::effective_fill_color`]: crate::data_config::DataLineStyleConfig::effective_fill_color
pub fn series_symbol_segments(cfg: &SeriesConfig, colormap: Option<&ColorMap>) -> Vec<RichSegment> {
    let mut symbol = series_mark(cfg, colormap);
    // The symbol names its series, so updates pair it by id (`series_id`).
    for segment in &mut symbol {
        segment.series_id = Some(cfg.series_id.clone());
    }
    symbol
}

/// The mark that stands for `cfg`, before it is tagged with its series:
/// [`series_mark_unpatterned`], with a line's fill pattern over the band
/// of every rule that has one (#901).
fn series_mark(cfg: &SeriesConfig, colormap: Option<&ColorMap>) -> Vec<RichSegment> {
    let mut mark = series_mark_unpatterned(cfg, colormap);
    let pattern = match &cfg.render_type {
        DataRenderType::Xy(crate::data_config::XySeries {
            line: Some(line), ..
        }) => line.fill_pattern,
        DataRenderType::MonotonicLine(series) => series.line.fill_pattern,
        _ => None,
    };
    if pattern.is_some() {
        for segment in mark.iter_mut().filter(|s| s.rule_band.is_some()) {
            segment.swatch_pattern = pattern;
        }
    }
    mark
}

/// The mark that stands for `cfg`, without a line fill's pattern.
fn series_mark_unpatterned(cfg: &SeriesConfig, colormap: Option<&ColorMap>) -> Vec<RichSegment> {
    match &cfg.render_type {
        DataRenderType::Xy(crate::data_config::XySeries {
            scatter: None,
            line: Some(line),
            ..
        }) => line_symbol(
            line.line_color,
            line.line_style,
            line_fill_band(line),
            Some(line.line_width),
        ),
        // Neither markers nor a line: nothing is drawn, so nothing stands
        // for it (`XySeries::validate` refuses it).
        DataRenderType::Xy(crate::data_config::XySeries {
            scatter: None,
            line: None,
            ..
        }) => blank_symbol(),
        // A bar reads as a filled swatch; the glyph is already in the shape
        // table, so no new symbol machinery.
        // A bar reads as a filled swatch, ringed by the bar's border (#921).
        DataRenderType::Histogram(HistogramSeries { bar }) => swatch_symbol(
            bar.fill_color,
            None,
            swatch_outline(bar.border_color.a > 0.0, bar.border_width, bar.border_color),
        ),
        // Contour lines are lines. When a fill is under them the line is still
        // the mark — the fill's colours belong to the colourbar.
        DataRenderType::Field(crate::data_config::FieldSeries {
            contour: Some(contour),
            ..
        }) => line_symbol(
            contour.line.line_color,
            contour.line.line_style,
            None,
            Some(contour.line.line_width),
        ),
        DataRenderType::Field(crate::data_config::FieldSeries { contour: None, .. }) => {
            colormap.map_or_else(blank_symbol, colormap_symbol)
        }
        // A mesh reads as a field (#210): its contour line, or the
        // colourbar's ramp under a fill alone.
        DataRenderType::TriMesh(crate::tri_mesh::TriMeshSeries {
            contour: Some(contour),
            ..
        }) => line_symbol(
            contour.line.line_color,
            contour.line.line_style,
            None,
            Some(contour.line.line_width),
        ),
        DataRenderType::TriMesh(crate::tri_mesh::TriMeshSeries { contour: None, .. }) => {
            colormap.map_or_else(blank_symbol, colormap_symbol)
        }
        // An image's colours are its data: no mark stands for them.
        DataRenderType::RgbImage(_) => blank_symbol(),
        // Neither are a channel image's: each channel's entry is its colour
        // swatch, written by the host (#662).
        DataRenderType::ChannelImage(_) => blank_symbol(),
        // A polygon series reads as a filled swatch of its colour, or the
        // colourbar's ramp when a value colours it (#650).
        DataRenderType::Polygons(polygons) => match polygons.color_by {
            crate::polygon::PolygonColor::Value { .. } => {
                colormap.map_or_else(blank_symbol, colormap_symbol)
            }
            _ => swatch_symbol(
                polygons.color,
                None,
                polygon_swatch_outline(polygons.outline.as_ref(), polygons.color),
            ),
        },
        // A fish series reads as its polygons do (#674).
        DataRenderType::Fish(fish) => match fish.color_by {
            crate::polygon::PolygonColor::Value { .. } => {
                colormap.map_or_else(blank_symbol, colormap_symbol)
            }
            _ => swatch_symbol(
                fish.color,
                None,
                polygon_swatch_outline(fish.outline.as_ref(), fish.color),
            ),
        },
        // An edge series reads as its stroke, or the colourbar's ramp when a
        // value colours it (#669).
        DataRenderType::Edges(edges) => match edges.color_map {
            Some(_) => colormap.map_or_else(blank_symbol, colormap_symbol),
            None => line_symbol(
                edges.color,
                LineStylePreset::Solid,
                None,
                Some(edges.width_px),
            ),
        },
        // A level reads as its stroke (#203).
        DataRenderType::EnergyLevels(levels) => line_symbol(
            levels.style.level.color,
            LineStylePreset::Solid,
            None,
            Some(levels.style.level.width),
        ),
        // A diagram reads as its line (#234).
        DataRenderType::Feynman(diagram) => line_symbol(
            diagram.style.color,
            LineStylePreset::Solid,
            None,
            Some(diagram.style.width),
        ),
        // A molecule reads as a ball (#560): its uniform colour, or the
        // carbon grey its element colours start from.
        DataRenderType::Molecule(molecule) => {
            let color = match molecule.resolved_style().color {
                crate::molecule::MoleculeColor::Uniform(color) => color,
                _ => Color::from_rgb8(144, 144, 144),
            };
            scatter_symbol(&ScatterShape::CircleFilled, color)
        }
        // A cartoon reads as its tube (#562): its uniform colour, or the
        // helix red of its structure colours.
        DataRenderType::Cartoon(cartoon) => {
            let color = match cartoon.resolved_style().color {
                crate::cartoon::CartoonColor::Uniform(color) => color,
                _ => Color::from_rgb8(230, 64, 82),
            };
            line_symbol(color, LineStylePreset::Solid, None, Some(4.0))
        }
        // A monotonic channel reads as its line (#271), with the band of
        // its fill to a baseline under it (#532).
        DataRenderType::MonotonicLine(series) => line_symbol(
            series.line.line_color,
            series.line.line_style,
            line_fill_band(&series.line),
            Some(series.line.line_width),
        ),
        // An arrow: a rule for the shaft and the right-pointing head glyph,
        // in the series colour. A colour map's colours belong to the colourbar.
        DataRenderType::Vector(VectorSeries { style, .. }) => {
            vector_symbol(style.color, style.width_px)
        }
        // Streamlines read as their line; with arrowheads, as an arrow in
        // the line colour. A colour map's colours belong to the colourbar.
        DataRenderType::Streamlines(StreamlineSeries { line, arrows, .. }) => match arrows {
            Some(_) => vector_symbol(line.line_color, line.line_width),
            None => line_symbol(
                line.line_color,
                line.line_style,
                None,
                Some(line.line_width),
            ),
        },
        // A parallel series reads as its rows' line; a colour column's
        // colours belong to the colourbar.
        DataRenderType::Parallel(ParallelSeries { line, .. }) => line_symbol(
            line.line_color,
            line.line_style,
            None,
            Some(line.line_width),
        ),
        // A tree reads as its edges' line (#646).
        DataRenderType::Tree(tree) => line_symbol(
            tree.line.line_color,
            tree.line.line_style,
            None,
            Some(tree.line.line_width),
        ),
        // A category bar is a filled swatch like a histogram bar.
        DataRenderType::CategoryBars(CategoryBarSeries { color, style, .. }) => swatch_symbol(
            *color,
            style.pattern,
            swatch_outline(style.outline, style.outline_width, style.outline_color),
        ),
        // A box is a filled swatch in the box colour, like a bar, with the
        // box's pattern, else its first violin half's (#901).
        DataRenderType::BoxPlot(BoxSeries {
            color,
            style,
            violin,
            ..
        }) => swatch_symbol(
            *color,
            style.pattern.or_else(|| {
                violin
                    .as_ref()
                    .and_then(|v| v.halves().next())
                    .and_then(|(_, half)| half.style.pattern)
            }),
            swatch_outline(style.outline, style.outline_width, style.outline_color),
        ),
        // A range bar is a filled swatch in the series colour, like a bar;
        // direction and state colours are read from the bars.
        DataRenderType::RangeBars(RangeBarSeries { color, style, .. }) => swatch_symbol(
            *color,
            style.pattern,
            swatch_outline(style.outline, style.outline_width, style.outline_color),
        ),
        // A ribbon band reads as a filled swatch and a ribbon stroke as the
        // line it is drawn with (#649).
        DataRenderType::Ribbon(ribbon) => match ribbon.mode {
            crate::ribbon::RibbonMode::Band => swatch_symbol(
                ribbon.color,
                None,
                ribbon
                    .outline
                    .as_ref()
                    .and_then(|outline| swatch_outline(true, outline.width, outline.color)),
            ),
            crate::ribbon::RibbonMode::Stroke => {
                line_symbol(ribbon.color, ribbon.line_style, None, Some(ribbon.width))
            }
        },
        // A tile matrix reads as its first glyph (#648): a filled swatch for
        // a tile, the marker for a marker glyph. A host lists the other
        // glyphs with `symbol_segments`.
        DataRenderType::TileMatrix(tiles) => match tiles.glyphs.first() {
            Some(crate::data_config::TileGlyph {
                shape: crate::data_config::TileShape::Marker(shape),
                color,
                outline,
                ..
            }) => vec![
                RichSegment::fielded(scatter_shape_char(shape), SYMBOL_FIELD_EM, Some(*color))
                    .with_swatch_outline(tile_swatch_outline(outline.as_ref())),
            ],
            Some(glyph) => swatch_symbol(
                glyph.color,
                None,
                tile_swatch_outline(glyph.outline.as_ref()),
            ),
            None => blank_symbol(),
        },
        // A dependency link reads as the line it is drawn with (#357).
        DataRenderType::RangeLinks(links) => {
            line_symbol(links.color, LineStylePreset::Solid, None, Some(links.width))
        }
        // A radar series reads as the line it is drawn with: its outline
        // over its fill band, with its vertex marker when it has one.
        DataRenderType::Radar(radar) => {
            let line = radar.line_style();
            let band = line_fill_band(&line);
            match radar.scatter_style() {
                Some(scatter) => line_scatter_symbol_with_style(
                    |em| marker_segment(&scatter, em),
                    radar.color,
                    LineStylePreset::Solid,
                    band,
                    Some(line.line_width),
                ),
                None => line_symbol(
                    radar.color,
                    LineStylePreset::Solid,
                    band,
                    Some(line.line_width),
                ),
            }
        }
        DataRenderType::Xy(crate::data_config::XySeries {
            scatter: Some(scatter),
            line: None,
            ..
        }) => marker_symbol(scatter),
        DataRenderType::Xy(crate::data_config::XySeries {
            scatter: Some(scatter),
            line: Some(line),
            ..
        }) => line_scatter_symbol_with_style(
            |em| marker_segment(scatter, em),
            line.line_color,
            line.line_style,
            line_fill_band(line),
            Some(line.line_width),
        ),
        // A ternary series reads as what it draws: markers, a line, or both,
        // over its region fill's band when it has one; a fill alone is a
        // band under an invisible rule.
        DataRenderType::Ternary(TernarySeries {
            scatter,
            line,
            region,
            ..
        }) => {
            let band = region.as_ref().map(|region| {
                let [r, g, b, a] = region.color_premul();
                if a > 0.0 {
                    Color::new(r / a, g / a, b / a, a)
                } else {
                    Color::new(0.0, 0.0, 0.0, 0.0)
                }
            });
            match (scatter, line) {
                (Some(scatter), Some(line)) => line_scatter_symbol_with_style(
                    |em| marker_segment(scatter, em),
                    line.line_color,
                    line.line_style,
                    band,
                    Some(line.line_width),
                ),
                (Some(scatter), None) => marker_symbol(scatter),
                (None, Some(line)) => line_symbol(
                    line.line_color,
                    line.line_style,
                    band,
                    Some(line.line_width),
                ),
                (None, None) => match band {
                    Some(band) => {
                        vec![
                            RichSegment::rule(SYMBOL_FIELD_EM, Some(band))
                                .with_rule_band(Some(band)),
                        ]
                    }
                    None => blank_symbol(),
                },
            }
        }
    }
}

/// Append one "entry" to the legend document: a `'\n'` segment when content
/// already exists, then the symbol segments, one space, a `'\t'` column
/// separator, then the label (sub/superscript unicode and `'\n'` are
/// interpreted by the segment mapper).
///
/// The `'\t'` makes the symbol field a table column: the text engine sizes
/// each label column consistently across rows. The symbol sequence itself
/// always totals [`SYMBOL_FIELD_EM`], whether it is a rule, a centered glyph,
/// or rule + glyph + rule. Callers wanting a one-line legend can extend
/// `content.segments` themselves without the `'\n'`.
pub fn append_legend_entry(content: &mut RichText, symbol: Vec<RichSegment>, label: &str) {
    append_legend_entry_rich(content, symbol, rich_segments_from_text(label));
}

/// The legend of a radial chart (#825): one entry per drawn slice of the
/// main ring (visible, with a value above zero; #832), in order, each the slice's filled swatch
/// (its colour, its style's fill pattern, and its outline when the style
/// outlines the rim or the separators) and the slice's label, in the
/// chart's font, size and label colour. A host puts it in
/// [`crate::radial::RadialChart::legend`]'s `content` and may edit it as
/// any legend text.
pub fn radial_legend_content(chart: &crate::radial::RadialChart) -> RichText {
    let mut content = RichText::plain(
        "",
        chart.label_color,
        chart.font_size,
        chart.font_family.clone(),
    );
    for slice in chart.slices.iter().filter(|s| s.visible && s.value > 0.0) {
        let style = slice.style.as_ref().unwrap_or(&chart.style);
        let outline = &style.outline;
        let symbol = swatch_symbol(
            slice.color,
            style.pattern,
            swatch_outline(
                outline.rim || outline.separators,
                outline.width,
                outline.color,
            ),
        );
        append_legend_entry(&mut content, symbol, &slice.label);
    }
    content
}

/// The legend band colour of a line series: its fill colour when it has a
/// fill, nothing otherwise.
fn line_fill_band(line: &crate::data_config::DataLineStyleConfig) -> Option<Color> {
    line.fill.as_ref().map(|_| line.effective_fill_color())
}

/// Append one legend entry using already-styled label segments.
pub fn append_legend_entry_rich(
    content: &mut RichText,
    symbol: Vec<RichSegment>,
    label: Vec<RichSegment>,
) {
    if !content.segments.is_empty() {
        content.segments.push(RichSegment::plain('\n'));
    }
    content.segments.extend(symbol);
    content.segments.push(RichSegment::plain(' '));
    content.segments.push(RichSegment::plain('\t'));
    content.segments.extend(label);
}

/// The one legend entry that stands for `cfg`, as the auto legend writes
/// it ([`append_legend_entry_rich`] into an empty legend): the series'
/// symbol ([`series_symbol_segments`] with the chart's colourbar map
/// `colormap`, so the symbol names the series), one space, the `'\t'` column
/// separator and the series' label (none when it has no
/// [`SeriesConfig::label`]). A host appending it after existing entries puts
/// a `'\n'` segment before it; [`update_legend_symbols_preserving_text`]
/// and [`legend_entry_of_series`] then find it by the series it names
/// (#312).
pub fn series_legend_entry(cfg: &SeriesConfig, colormap: Option<&ColorMap>) -> Vec<RichSegment> {
    // Only the segments are returned; the document style is a placeholder.
    let mut row = RichText {
        line_height_em: None,
        segments: Vec::new(),
        color: Color::BLACK,
        font_size: 0.0,
        font: String::new(),
        align: crate::text::TextAlign::Left,
    };
    append_legend_entry_rich(
        &mut row,
        series_symbol_segments(cfg, colormap),
        cfg.label
            .as_ref()
            .map_or_else(Vec::new, |label| label.segments.clone()),
    );
    row.segments
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LegendEntrySpan {
    symbol: Range<usize>,
    text: Range<usize>,
    remove: Range<usize>,
}

impl LegendEntrySpan {
    /// The series this entry's symbol names; `None` for a symbol that names
    /// none (a hand-made symbol, or one written before symbols named their
    /// series).
    fn series_id<'a>(&self, content: &'a RichText) -> Option<&'a str> {
        content.segments[self.symbol.start].series_id.as_deref()
    }
}

/// The series entry `position` stands for: the series its symbol names, or,
/// for a symbol that names none, the series at the same position (how every
/// entry was paired before symbols named their series).
fn entry_series<'s>(
    named: Option<&str>,
    position: usize,
    series: &'s [SeriesConfig],
) -> Option<&'s SeriesConfig> {
    match named {
        Some(id) => series.iter().find(|cfg| cfg.series_id == id),
        None => series.get(position),
    }
}

fn is_plain_space(seg: &RichSegment) -> bool {
    seg.text == ' '
        && !seg.bold
        && !seg.italic
        && !seg.underline
        && !seg.superscript
        && !seg.subscript
        && seg.char_set == CharSet::Text
        && seg.color.is_none()
        && seg.font_size.is_none()
        && seg.field_em.is_none()
        && !seg.rule
        && seg.rule_dash.is_none()
}

fn symbol_anchor(segments: &[RichSegment], start: usize) -> Option<(usize, usize)> {
    if start >= segments.len() || segments[start].field_em.is_none() {
        return None;
    }

    let mut i = start;
    while i < segments.len() && segments[i].field_em.is_some() {
        i += 1;
    }
    let symbol_end = i;
    while i < segments.len() && is_plain_space(&segments[i]) {
        i += 1;
    }
    (i < segments.len() && segments[i].text == '\t').then_some((symbol_end, i))
}

fn legend_entry_spans(content: &RichText) -> Vec<LegendEntrySpan> {
    let segments = &content.segments;
    let mut anchors = Vec::new();
    let mut i = 0;
    while i < segments.len() {
        if let Some((symbol_end, tab)) = symbol_anchor(segments, i) {
            anchors.push((i, symbol_end, tab));
            i = tab + 1;
        } else {
            i += 1;
        }
    }

    let mut spans = Vec::with_capacity(anchors.len());
    for (idx, &(symbol_start, symbol_end, tab)) in anchors.iter().enumerate() {
        let next_start = anchors.get(idx + 1).map(|(start, _, _)| *start);
        let mut text_end = next_start.unwrap_or(segments.len());
        if next_start.is_some() && text_end > tab + 1 && segments[text_end - 1].text == '\n' {
            text_end -= 1;
        }

        let remove_start = if symbol_start > 0 && segments[symbol_start - 1].text == '\n' {
            symbol_start - 1
        } else {
            symbol_start
        };
        let remove_end = if idx == 0 {
            next_start
                .filter(|&start| start > 0 && segments[start - 1].text == '\n')
                .unwrap_or(text_end)
        } else {
            text_end
        };

        spans.push(LegendEntrySpan {
            symbol: symbol_start..symbol_end,
            text: tab + 1..text_end,
            remove: remove_start..remove_end,
        });
    }
    spans
}

/// Number of auto-format legend entries recognized in a rich legend document.
pub fn legend_entry_count(content: &RichText) -> usize {
    legend_entry_spans(content).len()
}

/// Replace each recognized entry's symbol with its series' current mark and
/// keep every user text segment untouched. An entry is paired with the
/// series its symbol names ([`RichSegment::series_id`]), so series order and
/// series without an entry do not matter; a symbol that names no series is
/// paired by position. An entry whose series is gone keeps its symbol.
/// Custom layouts that do not expose the auto symbol+tab shape are left
/// unchanged. `colormap` is the chart's colourbar map, which a heatmap mark
/// shows ([`series_symbol_segments`]). Returns the number of symbols
/// replaced.
pub fn update_legend_symbols_preserving_text(
    content: &mut RichText,
    series: &[SeriesConfig],
    colormap: Option<&ColorMap>,
) -> usize {
    let spans = legend_entry_spans(content);
    let mut replaced = 0;
    // From the last entry, so a splice leaves earlier spans in place.
    for (position, span) in spans.into_iter().enumerate().rev() {
        let Some(cfg) = entry_series(span.series_id(content), position, series) else {
            continue;
        };
        let mut symbol = series_symbol_segments(cfg, colormap);
        keep_swatch_size(&content.segments[span.symbol.clone()], &mut symbol);
        content.segments.splice(span.symbol, symbol);
        replaced += 1;
    }
    replaced
}

/// Give the swatch of `symbol` the width (#924) and height (#1054) the host
/// chose for the swatch of `old`, the symbol it replaces: they are the
/// host's, not the series'.
fn keep_swatch_size(old: &[RichSegment], symbol: &mut [RichSegment]) {
    let width = old.iter().find_map(|segment| segment.swatch_width_em);
    let height = old.iter().find_map(|segment| segment.swatch_height_em);
    if width.is_none() && height.is_none() {
        return;
    }
    for segment in symbol.iter_mut().filter(|segment| !segment.rule) {
        segment.swatch_width_em = width;
        segment.swatch_height_em = height;
    }
}

/// The entry that stands for series `series_id`: the one whose symbol names
/// it, or, when no symbol names it, the entry at the series' position in
/// `series` if that entry's symbol names no series (a legend written before
/// symbols named their series). `None` when the series has no entry.
pub fn legend_entry_of_series(
    content: &RichText,
    series: &[SeriesConfig],
    series_id: &str,
) -> Option<usize> {
    let spans = legend_entry_spans(content);
    if let Some(index) = spans
        .iter()
        .position(|span| span.series_id(content) == Some(series_id))
    {
        return Some(index);
    }
    let position = series.iter().position(|cfg| cfg.series_id == series_id)?;
    spans
        .get(position)
        .filter(|span| span.series_id(content).is_none())
        .map(|_| position)
}

/// The series entry `entry_index`'s symbol names, if it names one.
pub fn legend_entry_series_id(content: &RichText, entry_index: usize) -> Option<&str> {
    legend_entry_spans(content)
        .get(entry_index)
        .and_then(|span| span.series_id(content))
}

/// Set one recognized legend entry label while preserving the surrounding
/// document. If the entry does not exist, append a new auto-format entry.
pub fn set_legend_entry_label(
    content: &mut RichText,
    entry_index: usize,
    symbol: Vec<RichSegment>,
    label: Vec<RichSegment>,
) {
    let spans = legend_entry_spans(content);
    if let Some(span) = spans.get(entry_index) {
        content.segments.splice(span.text.clone(), label);
    } else {
        append_legend_entry_rich(content, symbol, label);
    }
}

/// Remove one recognized auto-format legend entry. Returns false when the
/// document does not expose that entry shape.
pub fn remove_legend_entry(content: &mut RichText, entry_index: usize) -> bool {
    let spans = legend_entry_spans(content);
    let Some(span) = spans.get(entry_index) else {
        return false;
    };
    content.segments.drain(span.remove.clone());
    true
}

/// How a legend symbol that names a series differs from that series' mark
/// ([`legend_symbol_mismatches`], #483).
///
/// New reasons may be added as new variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LegendMismatch {
    /// The symbol names a `series_id` that no series in the list has.
    UnknownSeries,
    /// The symbol draws a colour the series' mark does not, or leaves out
    /// one it does (`RichSegment::color` and `RichSegment::rule_band`).
    ColorDiffers,
    /// The colours match, but the mark is another one: another glyph, a
    /// rule where the mark has a glyph (or the reverse), another dash,
    /// stroke thickness or field width, or another number of segments.
    MarkDiffers,
}

/// One legend entry whose symbol does not match the series it names.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegendSymbolMismatch {
    /// The entry's index, as [`legend_entry_count`] counts entries.
    pub entry: usize,
    /// The series the symbol names.
    pub series_id: String,
    /// How it differs.
    pub reason: LegendMismatch,
}

impl LegendSymbolMismatch {
    /// Every field, for the renderer and the web crate that build this
    /// result; hosts read it. Not a host API (#551).
    #[doc(hidden)]
    #[allow(clippy::too_many_arguments)]
    pub fn new(entry: usize, series_id: String, reason: LegendMismatch) -> Self {
        Self {
            entry,
            series_id,
            reason,
        }
    }
}

/// The colours a symbol draws: each segment's ink and rule band.
fn symbol_colors(symbol: &[RichSegment]) -> impl Iterator<Item = Color> + '_ {
    symbol
        .iter()
        .flat_map(|segment| [segment.color, segment.rule_band])
        .flatten()
}

/// Whether every colour of `a` is one of `b`'s.
fn colors_within(a: &[RichSegment], b: &[RichSegment]) -> bool {
    symbol_colors(a).all(|color| symbol_colors(b).any(|other| other == color))
}

/// Whether two symbol segments draw the same mark: the same glyph or rule,
/// dash, thickness, field width, swatch fill pattern (#790), swatch
/// outline (#825) and ground (#921). Text style, the series tag and the
/// host's swatch width (#924) and height (#1054) are not part of the mark.
fn same_mark_segment(a: &RichSegment, b: &RichSegment) -> bool {
    a.text == b.text
        && a.swatch_ground == b.swatch_ground
        && a.rule == b.rule
        && a.rule_dash == b.rule_dash
        && a.rule_thickness_em == b.rule_thickness_em
        && a.field_em == b.field_em
        && a.swatch_pattern == b.swatch_pattern
        && a.swatch_outline == b.swatch_outline
}

/// The entries of `content` whose symbol names a series but does not draw
/// that series' mark (#483): a `series_id` no series in `series` has, or a
/// symbol whose colours or mark differ from [`series_symbol_segments`] of
/// the series it names, with `colormap` the chart's colourbar map as there.
///
/// Symbols that name no series (built with [`symbol_segments`], or written
/// before symbols named their series) are free-form and never reported.
/// Every entry is visited; nothing is changed. The result is empty when the
/// legend matches its series, as one built by [`series_legend_entry`] or
/// refreshed by [`update_legend_symbols_preserving_text`] does.
pub fn legend_symbol_mismatches(
    content: &RichText,
    series: &[SeriesConfig],
    colormap: Option<&ColorMap>,
) -> Vec<LegendSymbolMismatch> {
    let mut out = Vec::new();
    for (entry, span) in legend_entry_spans(content).into_iter().enumerate() {
        let Some(id) = span.series_id(content) else {
            continue;
        };
        let mismatch = |reason| LegendSymbolMismatch {
            entry,
            series_id: id.to_owned(),
            reason,
        };
        let Some(cfg) = series.iter().find(|cfg| cfg.series_id == id) else {
            out.push(mismatch(LegendMismatch::UnknownSeries));
            continue;
        };
        let drawn = &content.segments[span.symbol];
        let expected = series_symbol_segments(cfg, colormap);
        if !colors_within(drawn, &expected) || !colors_within(&expected, drawn) {
            out.push(mismatch(LegendMismatch::ColorDiffers));
        } else if drawn.len() != expected.len()
            || !drawn
                .iter()
                .zip(&expected)
                .all(|(a, b)| same_mark_segment(a, b))
        {
            out.push(mismatch(LegendMismatch::MarkDiffers));
        }
    }
    out
}

/// A legend entry of a chart whose symbol does not match the series it
/// names ([`crate::config::Config::legend_warnings`], #483).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegendWarning {
    /// The layer whose legend it is: [`crate::LayerRef::Base`] for
    /// `Config::legend`, `Overlay(i)` for `overlays[i].legend`,
    /// `Subplot(i)` for `subplots[i].config.legend` and
    /// `SubplotOverlay(i, j)` for that subplot's `overlays[j].legend`.
    pub layer: crate::LayerRef,
    /// The entry and how its symbol differs.
    pub mismatch: LegendSymbolMismatch,
}

impl LegendWarning {
    /// Every field, for the renderer and the web crate that build this
    /// result; hosts read it. Not a host API (#551).
    #[doc(hidden)]
    #[allow(clippy::too_many_arguments)]
    pub fn new(layer: crate::LayerRef, mismatch: LegendSymbolMismatch) -> Self {
        Self { layer, mismatch }
    }
}

impl LegendWarning {
    /// The `Config` field path of the legend (`legend`,
    /// `overlays[0].legend`, `subplots[1].config.legend`, ...).
    pub fn legend_path(&self) -> String {
        match self.layer {
            crate::LayerRef::Overlay(i) => format!("overlays[{i}].legend"),
            crate::LayerRef::Subplot(i) => format!("subplots[{i}].config.legend"),
            crate::LayerRef::SubplotOverlay(i, j) => {
                format!("subplots[{i}].config.overlays[{j}].legend")
            }
            crate::LayerRef::Base | crate::LayerRef::Annotations => "legend".to_owned(),
        }
    }
}

impl std::fmt::Display for LegendWarning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let LegendSymbolMismatch {
            entry,
            series_id,
            reason,
        } = &self.mismatch;
        write!(
            f,
            "{}.content entry {entry} names series {series_id:?} but {}",
            self.legend_path(),
            match reason {
                LegendMismatch::UnknownSeries => "no series has that id",
                LegendMismatch::ColorDiffers => "its symbol colour differs from the series' mark",
                LegendMismatch::MarkDiffers => "its symbol is another mark than the series'",
            }
        )
    }
}

impl crate::config::Config {
    /// Every legend entry of this chart whose symbol names a series but
    /// does not draw that series' mark (#483): the base legend, each
    /// overlay's legend and each subplot's, overlays included, checked
    /// against `series` with [`legend_symbol_mismatches`]. Overlay legends
    /// use the chart's colourbar map and a subplot's legends its own, as
    /// [`crate::config::Config::apply_palette`] redraws them.
    ///
    /// Warnings, not errors: a host may draw a legend in another colour on
    /// purpose, and [`crate::config::Config::validate_series`] still accepts
    /// the chart. Nothing is changed.
    pub fn legend_warnings(&self, series: &[SeriesConfig]) -> Vec<LegendWarning> {
        let mut out = Vec::new();
        push_legend_warnings(&mut out, self, series, None);
        out
    }
}

/// [`crate::config::Config::legend_warnings`] of `config`, which is subplot
/// `subplot` of the document when that is `Some`.
fn push_legend_warnings(
    out: &mut Vec<LegendWarning>,
    config: &crate::config::Config,
    series: &[SeriesConfig],
    subplot: Option<usize>,
) {
    let colormap = config.colorbar.as_ref().map(|bar| &bar.colormap);
    let own = subplot.map_or(crate::LayerRef::Base, crate::LayerRef::Subplot);
    let legends = std::iter::once((own, Some(&config.legend))).chain(
        config.overlays.iter().enumerate().map(|(j, overlay)| {
            let layer = match subplot {
                Some(i) => crate::LayerRef::SubplotOverlay(i, j),
                None => crate::LayerRef::Overlay(j),
            };
            (layer, overlay.legend.as_ref())
        }),
    );
    for (layer, legend) in legends {
        let Some(legend) = legend else {
            continue;
        };
        out.extend(
            legend_symbol_mismatches(&legend.content, series, colormap)
                .into_iter()
                .map(|mismatch| LegendWarning { layer, mismatch }),
        );
    }
    if subplot.is_none() {
        for (i, sub) in config.subplots.iter().enumerate() {
            push_legend_warnings(out, &sub.config, series, Some(i));
        }
    }
}

/// Legend box rendered in one corner of the chart's data area.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct Legend {
    pub visible: bool,
    /// The whole legend as one rich document. `'\n'` segments break lines;
    /// symbol fields are fixed-width inline segments with color overrides.
    /// Line symbols draw rules across their fields and retain an em dash only
    /// as fallback text; scatter glyphs are centered in their fields. Thus
    /// line breaks, symbol positions, and mid-text symbols remain explicit in
    /// the SSoT. Font + font_size of this RichText are consumed at draw time.
    pub content: RichText,
    pub corner: LegendCorner,
    /// Visual offset from the corner anchor (drag-to-move lands here).
    pub offset_x: f32,
    pub offset_y: f32,
    /// Inset from the data_area inner corner + padding inside the box.
    pub padding: f32,
    /// Box background and border.
    pub bg_color: Color,
    pub border_color: Color,
}

impl Legend {
    /// The documented default, built without the `helpers` feature: the
    /// value `Legend::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::legend()
    }

    /// Sets [`Self::visible`], for chained construction.
    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// Sets [`Self::content`], for chained construction.
    pub fn with_content(mut self, content: RichText) -> Self {
        self.content = content;
        self
    }

    /// Sets [`Self::corner`], for chained construction.
    pub fn with_corner(mut self, corner: LegendCorner) -> Self {
        self.corner = corner;
        self
    }

    /// Sets [`Self::offset_x`], for chained construction.
    pub fn with_offset_x(mut self, offset_x: f32) -> Self {
        self.offset_x = offset_x;
        self
    }

    /// Sets [`Self::offset_y`], for chained construction.
    pub fn with_offset_y(mut self, offset_y: f32) -> Self {
        self.offset_y = offset_y;
        self
    }

    /// Sets [`Self::padding`], for chained construction.
    pub fn with_padding(mut self, padding: f32) -> Self {
        self.padding = padding;
        self
    }

    /// Sets [`Self::bg_color`], for chained construction.
    pub fn with_bg_color(mut self, bg_color: Color) -> Self {
        self.bg_color = bg_color;
        self
    }

    /// Sets [`Self::border_color`], for chained construction.
    pub fn with_border_color(mut self, border_color: Color) -> Self {
        self.border_color = border_color;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_config::DataLineStyleConfig;
    use crate::line::LineStylePreset;
    use crate::text::TextAlign;

    /// An open triangle's legend sign differs from the filled one's, in
    /// every direction, as circles, squares and diamonds already did (#824).
    #[test]
    fn open_and_filled_shapes_have_their_own_signs() {
        for (open, filled) in [
            (ScatterShape::Triangle, ScatterShape::TriangleFilled),
            (ScatterShape::TriangleDown, ScatterShape::TriangleDownFilled),
            (ScatterShape::TriangleLeft, ScatterShape::TriangleLeftFilled),
            (
                ScatterShape::TriangleRight,
                ScatterShape::TriangleRightFilled,
            ),
            (ScatterShape::Circle, ScatterShape::CircleFilled),
            (ScatterShape::Square, ScatterShape::SquareFilled),
            (ScatterShape::Diamond, ScatterShape::DiamondFilled),
        ] {
            assert_ne!(
                scatter_shape_char(&open),
                scatter_shape_char(&filled),
                "{open:?} and {filled:?}"
            );
        }
    }

    /// A line with markers shows the line's colour on its rules and the
    /// points' colour on its glyph, not one colour for both (#824).
    #[test]
    fn line_with_markers_keeps_both_colours() {
        let (line, points) = (
            Color::new(0.0, 0.0, 1.0, 1.0),
            Color::new(1.0, 0.0, 0.0, 1.0),
        );
        let cfg = SeriesConfig {
            render_type: DataRenderType::Xy(crate::data_config::XySeries {
                scatter: Some(crate::data_config::DataScatterStyleConfig {
                    outline_color: None,
                    outline_width: None,
                    ground: None,
                    point_color: points,
                    point_shape: ScatterShape::Circle,
                    point_size: 3.0,
                    point_style_table: None,
                    point_style_index_column: None,
                    point_style_overrides: None,
                    point_color_map: None,
                    point_size_map: None,
                }),
                line: Some(DataLineStyleConfig {
                    line_color: line,
                    ..crate::defaults::data_line_style_config()
                }),
                errors: None,
                stem: None,
            }),
            ..line_cfg(line)
        };
        let segs = series_symbol_segments(&cfg, None);
        assert_eq!(segs.len(), 3);
        assert_eq!(segs[0].color, Some(line), "left rule");
        assert_eq!(segs[1].color, Some(points), "glyph");
        assert_eq!(segs[2].color, Some(line), "right rule");
    }

    fn line_cfg(color: Color) -> SeriesConfig {
        line_cfg_style(color, LineStylePreset::Solid)
    }

    fn line_cfg_style(color: Color, line_style: LineStylePreset) -> SeriesConfig {
        SeriesConfig {
            series_id: "s".into(),
            source_id: None,
            label: None,
            x_column: "x".into(),
            y_column: "y".into(),
            z_column: None,
            x_segment_column: None,
            y_segment_column: None,
            highlight_rows: None,
            draw_order: None,
            pixel_offset: [0.0, 0.0],
            render_type: DataRenderType::Xy(crate::data_config::XySeries {
                scatter: None,
                line: Some(DataLineStyleConfig {
                    line_style,
                    line_color: color,
                    line_width: 1.0,
                    fill: None,
                    fill_color: None,
                    fill_pattern: None,
                    interpolation: crate::data_config::LineInterpolation::Linear,
                }),
                errors: None,
                stem: None,
            }),
        }
    }

    fn empty_content() -> RichText {
        RichText {
            line_height_em: None,
            segments: Vec::new(),
            color: Color::BLACK,
            font_size: 14.0,
            font: String::new(),
            align: TextAlign::Left,
        }
    }

    /// One series' entry is the row the auto legend appends for it, found
    /// again by the series its symbol names (#312).
    #[test]
    fn series_legend_entry_is_the_auto_row() {
        let red = Color::new(1.0, 0.0, 0.0, 1.0);
        let mut cfg = line_cfg(red);
        cfg.label = Some(RichText::plain("Signal", Color::BLACK, 14.0, ""));
        let row = series_legend_entry(&cfg, None);
        let mut auto = empty_content();
        append_legend_entry_rich(
            &mut auto,
            series_symbol_segments(&cfg, None),
            cfg.label.clone().unwrap().segments,
        );
        assert_eq!(row, auto.segments);
        assert_eq!(row[0].series_id.as_deref(), Some("s"));
        let mut content = empty_content();
        append_legend_entry(
            &mut content,
            symbol_segments(&LegendEntryKind::Line, red),
            "user",
        );
        content.segments.push(RichSegment::plain('\n'));
        content.segments.extend(row);
        assert_eq!(legend_entry_count(&content), 2);
        assert_eq!(
            legend_entry_of_series(&content, std::slice::from_ref(&cfg), "s"),
            Some(1)
        );
        cfg.label = None;
        let unlabelled = series_legend_entry(&cfg, None);
        assert_eq!(unlabelled.last().map(|s| s.text), Some('\t'));
    }

    #[test]
    fn series_symbol_takes_series_color_as_override() {
        let red = Color::new(1.0, 0.0, 0.0, 1.0);
        let segs = series_symbol_segments(&line_cfg(red), None);
        assert_eq!(segs.len(), 1); // "—"
        assert_eq!(segs[0].text, '—');
        assert_eq!(segs[0].color, Some(red));
        assert_eq!(segs[0].font_size, None); // size stays live via the document
    }

    // A monotonic line filled to a baseline carries the band of its fill as
    // an x-y line does (#532); unfilled, it carries none.
    #[cfg(feature = "helpers")]
    #[test]
    fn a_filled_monotonic_line_carries_the_fill_band() {
        let red = Color::new(1.0, 0.0, 0.0, 1.0);
        let blue = Color::new(0.0, 0.0, 1.0, 0.5);
        let plain = SeriesConfig::monotonic_line("m", "g", 0).color(red);
        assert_eq!(series_symbol_segments(&plain, None)[0].rule_band, None);
        let filled = plain.clone().fill_to(0.0).fill_color(blue);
        let segs = series_symbol_segments(&filled, None);
        assert!(segs[0].rule);
        assert_eq!(segs[0].color, Some(red));
        assert_eq!(segs[0].rule_band, Some(blue));
    }

    // A filled line carries its fill colour as a band under the rule, and a
    // line without a fill carries none: the band is the legend's only
    // difference between the two, so the symbol field keeps its width.
    #[test]
    fn filled_line_symbols_carry_the_fill_band_under_every_rule() {
        use crate::data_config::{DataLineStyleConfig, DataScatterStyleConfig, LineFill};

        let red = Color::new(1.0, 0.0, 0.0, 1.0);
        let mut filled = line_cfg(red);
        let DataRenderType::Xy(crate::data_config::XySeries {
            scatter: None,
            line: Some(line),
            errors: None,
            ..
        }) = &mut filled.render_type
        else {
            unreachable!()
        };
        line.fill = Some(LineFill::ToBaseline(0.0));
        let segs = series_symbol_segments(&filled, None);
        assert_eq!(segs.len(), 1);
        assert!(segs[0].rule);
        assert_eq!(segs[0].color, Some(red));
        assert_eq!(
            segs[0].rule_band,
            Some(Color::new(
                1.0,
                0.0,
                0.0,
                DataLineStyleConfig::DEFAULT_FILL_ALPHA
            )),
            "the default band is the line colour at the default fill alpha"
        );
        assert_eq!(
            series_symbol_segments(&line_cfg(red), None)[0].rule_band,
            None
        );

        // An explicit fill colour wins, and a line + marker mark bands both
        // half rules while the glyph between them stays plain.
        let blue = Color::new(0.0, 0.0, 1.0, 0.5);
        let combined = SeriesConfig {
            render_type: DataRenderType::Xy(crate::data_config::XySeries {
                scatter: Some(DataScatterStyleConfig {
                    outline_color: None,
                    outline_width: None,
                    ground: None,
                    point_color: red,
                    point_shape: ScatterShape::CircleFilled,
                    point_size: 3.0,
                    point_style_table: None,
                    point_style_index_column: None,
                    point_style_overrides: None,
                    point_color_map: None,
                    point_size_map: None,
                }),
                line: Some(DataLineStyleConfig {
                    fill: Some(LineFill::ToSeries("other".into())),
                    fill_color: Some(blue),
                    ..crate::defaults::data_line_style_config()
                }),
                errors: None,
                stem: None,
            }),
            ..line_cfg(red)
        };
        let segs = series_symbol_segments(&combined, None);
        assert_eq!(segs.len(), 3);
        assert_eq!(segs[0].rule_band, Some(blue));
        assert_eq!(segs[1].rule_band, None);
        assert_eq!(segs[2].rule_band, Some(blue));
    }

    #[test]
    fn scatter_symbols_map_every_shape_to_a_glyph() {
        for shape in [
            ScatterShape::Circle,
            ScatterShape::Square,
            ScatterShape::Triangle,
            ScatterShape::TriangleDown,
            ScatterShape::TriangleLeft,
            ScatterShape::TriangleRight,
            ScatterShape::Diamond,
            ScatterShape::Cross,
            ScatterShape::Plus,
            ScatterShape::Pentagon,
            ScatterShape::Hexagon,
            ScatterShape::Octagon,
            ScatterShape::Star,
            ScatterShape::CircleFilled,
            ScatterShape::SquareFilled,
            ScatterShape::TriangleFilled,
            ScatterShape::TriangleDownFilled,
            ScatterShape::TriangleLeftFilled,
            ScatterShape::TriangleRightFilled,
            ScatterShape::DiamondFilled,
            ScatterShape::CrossFilled,
            ScatterShape::PlusFilled,
            ScatterShape::PentagonFilled,
            ScatterShape::HexagonFilled,
            ScatterShape::OctagonFilled,
            ScatterShape::StarFilled,
        ] {
            let c = scatter_shape_char(&shape);
            assert!(!c.is_control(), "{shape:?} → {c}");
        }
    }

    #[test]
    fn kind_symbols_carry_color_override_on_every_segment() {
        let blue = Color::new(0.0, 0.0, 1.0, 1.0);
        for kind in [
            LegendEntryKind::Line,
            LegendEntryKind::Scatter,
            LegendEntryKind::LineScatter,
        ] {
            let segs = symbol_segments(&kind, blue);
            assert!(!segs.is_empty());
            assert!(segs.iter().all(|s| s.color == Some(blue)), "{kind:?}");
        }
    }

    #[test]
    fn two_appends_put_explicit_newline_between_entries() {
        let mut content = empty_content();
        append_legend_entry(
            &mut content,
            symbol_segments(&LegendEntryKind::Line, Color::BLACK),
            "a",
        );
        append_legend_entry(
            &mut content,
            symbol_segments(&LegendEntryKind::Line, Color::BLACK),
            "b",
        );

        let newlines = content.segments.iter().filter(|s| s.text == '\n').count();
        assert_eq!(newlines, 1);
        // Entry shape: symbol, space, '\t' column break, label — twice.
        // The tab gives every entry the same symbol-field width at draw time.
        let texts: String = content.segments.iter().map(|s| s.text).collect();
        assert_eq!(texts, "— \ta\n— \tb");
        // Labels inherit the document color (no override).
        assert!(
            content
                .segments
                .iter()
                .filter(|s| s.text == 'a')
                .all(|s| s.color.is_none())
        );
    }

    #[test]
    fn label_newlines_stay_explicit_in_content() {
        let mut content = empty_content();
        append_legend_entry(
            &mut content,
            symbol_segments(&LegendEntryKind::Line, Color::BLACK),
            "line 1\nline 2",
        );
        let newlines = content.segments.iter().filter(|s| s.text == '\n').count();
        assert_eq!(newlines, 1);
    }

    #[test]
    fn one_line_composition_when_caller_joins_without_newline() {
        // A fully one-line legend: the caller extends the document directly
        // instead of letting `append_legend_entry` insert the '\n'.
        let red = Color::new(1.0, 0.0, 0.0, 1.0);
        let mut content = empty_content();
        append_legend_entry(
            &mut content,
            symbol_segments(&LegendEntryKind::Line, red),
            "a",
        );
        content.segments.push(RichSegment::plain(' '));
        content
            .segments
            .extend(symbol_segments(&LegendEntryKind::Scatter, red));
        content.segments.push(RichSegment::plain(' '));
        content.segments.extend(rich_segments_from_text("b"));

        assert!(content.segments.iter().all(|s| s.text != '\n'));
        let texts: String = content.segments.iter().map(|s| s.text).collect();
        assert_eq!(texts, "— \ta ● b");
    }

    fn field_series(render_type: DataRenderType) -> SeriesConfig {
        SeriesConfig {
            series_id: "f".into(),
            source_id: None,
            label: None,
            x_column: "x".into(),
            y_column: "y".into(),
            z_column: None,
            x_segment_column: None,
            y_segment_column: None,
            highlight_rows: None,
            draw_order: None,
            pixel_offset: [0.0, 0.0],
            render_type,
        }
    }

    fn bar(color: Color) -> DataRenderType {
        DataRenderType::Histogram(HistogramSeries {
            bar: crate::data_config::DataBarStyleConfig {
                fill_color: color,
                border_color: Color::BLACK,
                border_width: 1.0,
                baseline: 0.0,
                gap_px: 1.0,
                width_ratio: 1.0,
                orientation: crate::data_config::BarOrientation::Vertical,
                bar_style_overrides: None,
            },
        })
    }

    fn contour(color: Color) -> crate::data_config::ContourConfig {
        crate::data_config::ContourConfig {
            levels: vec![1.0],
            line: DataLineStyleConfig {
                line_style: LineStylePreset::Dash,
                line_color: color,
                line_width: 1.0,
                fill: None,
                fill_color: None,
                fill_pattern: None,
                interpolation: crate::data_config::LineInterpolation::Linear,
            },
            per_level_color: None,
            labels: None,
        }
    }

    fn matrix() -> crate::data_config::MatrixRef {
        crate::data_config::MatrixRef {
            columns: vec!["z0".into()],
            orientation: crate::data_config::MatrixOrientation::ColumnsAreX,
            grid_layout: crate::data_config::GridLayout::Centers,
        }
    }

    fn fill() -> crate::data_config::FieldFillConfig {
        crate::data_config::FieldFillConfig {
            mode: crate::data_config::FillMode::Continuous,
            shading: crate::data_config::Shading::Flat,
            opacity: 1.0,
            cell_border: None,
            cell_gaps: None,
            outlined_cells: None,
        }
    }

    // A bar reads as a swatch, a contour as a line — in the colours those
    // primitives are actually drawn with.
    #[test]
    fn field_series_symbols_come_from_the_primitive_that_is_drawn() {
        let swatch = series_symbol_segments(&field_series(bar(Color::from_rgb8(1, 2, 3))), None);
        assert_eq!(swatch.len(), 1);
        assert_eq!(swatch[0].color, Some(Color::from_rgb8(1, 2, 3)));
        assert_eq!(
            swatch[0].text,
            scatter_shape_char(&crate::data_config::ScatterShape::SquareFilled)
        );

        let level_color = Color::from_rgb8(4, 5, 6);
        for render_type in [
            DataRenderType::Field(crate::data_config::FieldSeries {
                matrix: matrix(),
                fill: None,
                contour: Some(contour(level_color)),
                surface: None,
                projection: crate::data_config::FieldProjection::Grid,
            }),
            DataRenderType::Field(crate::data_config::FieldSeries {
                matrix: matrix(),
                fill: Some(fill()),
                contour: Some(contour(level_color)),
                surface: None,
                projection: crate::data_config::FieldProjection::Grid,
            }),
        ] {
            let mark = series_symbol_segments(&field_series(render_type), None);
            assert_eq!(mark.len(), 1, "a contour mark is one rule");
            assert_eq!(mark[0].color, Some(level_color));
            // Dashed, because the contour line is — the mark reports the style
            // the line is drawn with, not a generic rule.
            assert!(mark[0].rule, "a contour mark is a drawn rule");
            assert!(mark[0].rule_dash.is_some(), "dashed contour, dashed mark");
        }
    }

    // With its chart's colour map, a heatmap's mark is that map's ramp: equal
    // bands across the symbol field, low to high, in the colourbar's colours
    // whatever the fill opacity. The bands form one symbol, so the entry is
    // still one entry.
    #[test]
    fn a_heatmap_with_a_colormap_shows_a_swatch_of_it() {
        let heatmap = field_series(DataRenderType::Field(crate::data_config::FieldSeries {
            matrix: matrix(),
            fill: Some(crate::data_config::FieldFillConfig {
                opacity: 0.5,
                ..fill()
            }),
            contour: None,
            surface: None,
            projection: crate::data_config::FieldProjection::Grid,
        }));
        let map = ColorMap::Viridis;
        let mark = series_symbol_segments(&heatmap, Some(&map));
        assert_eq!(mark.len(), COLORMAP_SWATCH_STEPS);
        let width: f32 = mark.iter().map(|seg| seg.field_em.unwrap()).sum();
        assert!((width - SYMBOL_FIELD_EM).abs() < 1e-5, "{width}");
        let low = map.sample(0.5 / COLORMAP_SWATCH_STEPS as f32);
        let high = map.sample(1.0 - 0.5 / COLORMAP_SWATCH_STEPS as f32);
        for (seg, expected) in [(mark.first(), low), (mark.last(), high)] {
            let seg = seg.unwrap();
            assert!(seg.rule);
            assert_eq!(seg.color, seg.rule_band);
            assert_eq!(seg.color, Some(expected));
        }

        let series = [line_cfg(Color::from_rgb8(10, 0, 0)), heatmap];
        let mut content = RichText {
            line_height_em: None,
            segments: Vec::new(),
            color: Color::BLACK,
            font_size: 12.0,
            font: String::new(),
            align: TextAlign::Left,
        };
        for cfg in &series {
            append_legend_entry(
                &mut content,
                series_symbol_segments(cfg, Some(&map)),
                "label",
            );
        }
        assert_eq!(legend_entry_count(&content), series.len());
        let before = content.clone();
        assert_eq!(
            update_legend_symbols_preserving_text(&mut content, &series, Some(&map)),
            series.len()
        );
        assert_eq!(content, before);
    }

    // Without a colour map a heatmap has no swatch to show. The
    // mark is blank — but it is still exactly one full-width segment, because
    // legend entry `i` is series `i` and the symbol column is tab-aligned across
    // rows. An empty vec would re-point every later row at the wrong series.
    #[test]
    fn a_heatmap_gets_a_blank_full_width_mark_not_no_entry() {
        let heatmap = field_series(DataRenderType::Field(crate::data_config::FieldSeries {
            matrix: matrix(),
            fill: Some(fill()),
            contour: None,
            surface: None,
            projection: crate::data_config::FieldProjection::Grid,
        }));
        let mark = series_symbol_segments(&heatmap, None);
        assert_eq!(mark.len(), 1);
        assert_eq!(mark[0].field_em, Some(SYMBOL_FIELD_EM));
        assert_eq!(mark[0].text, ' ');

        // One entry per series, in series order, with the heatmap in the middle.
        let series = [
            line_cfg(Color::from_rgb8(10, 0, 0)),
            heatmap,
            field_series(bar(Color::from_rgb8(0, 10, 0))),
        ];
        let mut content = RichText {
            line_height_em: None,
            segments: Vec::new(),
            color: Color::BLACK,
            font_size: 12.0,
            font: String::new(),
            align: TextAlign::Left,
        };
        for cfg in &series {
            append_legend_entry(&mut content, series_symbol_segments(cfg, None), "label");
        }
        assert_eq!(legend_entry_count(&content), series.len());
        assert_eq!(
            update_legend_symbols_preserving_text(&mut content, &series, None),
            series.len(),
            "every series must own exactly one entry, or later symbols shift"
        );
    }

    fn named(id: &str, color: Color) -> SeriesConfig {
        SeriesConfig {
            series_id: id.into(),
            ..line_cfg(color)
        }
    }

    /// The colour of entry `i`'s symbol.
    fn entry_color(content: &RichText, i: usize) -> Option<Color> {
        legend_entry_spans(content)
            .get(i)
            .and_then(|span| content.segments[span.symbol.start].color)
    }

    fn entry_label(content: &RichText, i: usize) -> String {
        let span = &legend_entry_spans(content)[i];
        content.segments[span.text.clone()]
            .iter()
            .map(|seg| seg.text)
            .collect()
    }

    // The auto legend lists only the series that have a label. With an
    // unlabeled series first, the one entry is the second series', and a
    // restyle must give it the second series' symbol, not the first's.
    #[test]
    fn a_restyle_keeps_each_symbol_with_its_series_when_one_has_no_entry() {
        let red = Color::new(1.0, 0.0, 0.0, 1.0);
        let blue = Color::new(0.0, 0.0, 1.0, 1.0);
        let green = Color::new(0.0, 1.0, 0.0, 1.0);
        let unlabeled = named("a", red);
        let labeled = named("b", blue);
        let mut content = empty_content();
        append_legend_entry(&mut content, series_symbol_segments(&labeled, None), "B");

        let restyled = named("b", green);
        update_legend_symbols_preserving_text(&mut content, &[unlabeled, restyled], None);

        assert_eq!(legend_entry_count(&content), 1);
        assert_eq!(entry_label(&content, 0), "B");
        assert_eq!(entry_color(&content, 0), Some(green));
    }

    // Reordering the series does not move symbols between entries.
    #[test]
    fn a_reorder_keeps_each_symbol_with_its_series() {
        let red = Color::new(1.0, 0.0, 0.0, 1.0);
        let blue = Color::new(0.0, 0.0, 1.0, 1.0);
        let a = named("a", red);
        let b = named("b", blue);
        let mut content = empty_content();
        append_legend_entry(&mut content, series_symbol_segments(&a, None), "A");
        append_legend_entry(&mut content, series_symbol_segments(&b, None), "B");

        update_legend_symbols_preserving_text(&mut content, &[b, a], None);

        assert_eq!(entry_label(&content, 0), "A");
        assert_eq!(entry_color(&content, 0), Some(red));
        assert_eq!(entry_label(&content, 1), "B");
        assert_eq!(entry_color(&content, 1), Some(blue));
    }

    // A symbol names its series, and the entry is found by that name.
    #[test]
    fn an_entry_is_found_by_the_series_its_symbol_names() {
        let a = named("a", Color::BLACK);
        let b = named("b", Color::BLACK);
        let c = named("c", Color::BLACK);
        let mut content = empty_content();
        append_legend_entry(&mut content, series_symbol_segments(&c, None), "C");
        append_legend_entry(&mut content, series_symbol_segments(&a, None), "A");
        let series = [a, b, c];

        assert_eq!(legend_entry_of_series(&content, &series, "a"), Some(1));
        assert_eq!(legend_entry_of_series(&content, &series, "c"), Some(0));
        assert_eq!(legend_entry_of_series(&content, &series, "b"), None);
        assert_eq!(legend_entry_series_id(&content, 0), Some("c"));
        assert_eq!(legend_entry_series_id(&content, 5), None);
    }

    // A legend written before symbols named their series pairs by position,
    // as it always did, and a restyle names the series from then on.
    #[test]
    fn symbols_that_name_no_series_pair_by_position() {
        let red = Color::new(1.0, 0.0, 0.0, 1.0);
        let blue = Color::new(0.0, 0.0, 1.0, 1.0);
        let a = named("a", red);
        let b = named("b", blue);
        let mut content = empty_content();
        append_legend_entry(
            &mut content,
            symbol_segments(&LegendEntryKind::Line, Color::BLACK),
            "A",
        );
        append_legend_entry(
            &mut content,
            symbol_segments(&LegendEntryKind::Line, Color::BLACK),
            "B",
        );
        let series = [a, b];
        assert_eq!(legend_entry_series_id(&content, 0), None);
        assert_eq!(legend_entry_of_series(&content, &series, "b"), Some(1));

        assert_eq!(
            update_legend_symbols_preserving_text(&mut content, &series, None),
            2
        );
        assert_eq!(entry_color(&content, 0), Some(red));
        assert_eq!(entry_color(&content, 1), Some(blue));
        assert_eq!(legend_entry_series_id(&content, 1), Some("b"));
    }

    // An entry whose series is gone keeps its symbol and its text.
    #[test]
    fn an_entry_whose_series_is_gone_keeps_its_symbol() {
        let red = Color::new(1.0, 0.0, 0.0, 1.0);
        let gone = named("gone", red);
        let mut content = empty_content();
        append_legend_entry(&mut content, series_symbol_segments(&gone, None), "Gone");
        let before = content.clone();

        let replaced =
            update_legend_symbols_preserving_text(&mut content, &[named("x", Color::BLACK)], None);

        assert_eq!(replaced, 0);
        assert_eq!(content, before);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn the_series_id_round_trips_and_is_absent_from_other_segments() {
        let mut content = empty_content();
        append_legend_entry(
            &mut content,
            series_symbol_segments(&named("a", Color::BLACK), None),
            "A",
        );
        let json = serde_json::to_string(&content).unwrap();
        assert_eq!(json.matches("\"series_id\":\"a\"").count(), 1);
        let back: RichText = serde_json::from_str(&json).unwrap();
        assert_eq!(back, content);
        // A document written before the field still parses: no id.
        let plain = serde_json::to_string(&RichSegment::plain('x')).unwrap();
        assert!(!plain.contains("series_id"));
        let parsed: RichSegment = serde_json::from_str(&plain).unwrap();
        assert_eq!(parsed.series_id, None);
    }
}

#[cfg(test)]
mod mismatch_tests {
    //! The legend guard (#483): symbols that name a series and do not draw
    //! its mark.
    use super::*;
    use crate::data_config::{DataLineStyleConfig, XySeries};
    use crate::text::TextAlign;

    fn line(id: &str, color: Color) -> SeriesConfig {
        SeriesConfig {
            series_id: id.into(),
            source_id: None,
            label: None,
            x_column: "x".into(),
            y_column: "y".into(),
            z_column: None,
            x_segment_column: None,
            y_segment_column: None,
            highlight_rows: None,
            draw_order: None,
            pixel_offset: [0.0, 0.0],
            render_type: DataRenderType::Xy(XySeries {
                scatter: None,
                line: Some(DataLineStyleConfig {
                    line_style: LineStylePreset::Solid,
                    line_color: color,
                    line_width: 2.0,
                    fill: None,
                    fill_color: None,
                    fill_pattern: None,
                    interpolation: crate::data_config::LineInterpolation::Linear,
                }),
                errors: None,
                stem: None,
            }),
        }
    }

    fn content() -> RichText {
        RichText {
            line_height_em: None,
            segments: Vec::new(),
            color: Color::BLACK,
            font_size: 12.0,
            font: String::new(),
            align: TextAlign::Left,
        }
    }

    /// A legend of one entry per series, as `series_legend_entry` builds it.
    fn derived(series: &[SeriesConfig]) -> RichText {
        let mut text = content();
        for (i, cfg) in series.iter().enumerate() {
            if i > 0 {
                text.segments.push(RichSegment::plain('\n'));
            }
            text.segments.extend(series_legend_entry(cfg, None));
        }
        text
    }

    /// `symbol` tagged with `series_id`, as a hand-made entry would carry it.
    fn tagged(mut symbol: Vec<RichSegment>, series_id: &str) -> Vec<RichSegment> {
        for segment in &mut symbol {
            segment.series_id = Some(series_id.into());
        }
        symbol
    }

    const RED: Color = Color::from_rgb8(255, 0, 0);
    const BLUE: Color = Color::from_rgb8(0, 0, 255);

    #[test]
    fn a_derived_legend_reports_nothing() {
        let series = [line("a", RED), line("b", BLUE)];
        assert!(legend_symbol_mismatches(&derived(&series), &series, None).is_empty());
    }

    #[test]
    fn a_symbol_naming_no_series_is_reported() {
        let series = [line("a", RED)];
        let mut text = content();
        append_legend_entry(
            &mut text,
            tagged(series_symbol_segments(&line("gone", RED), None), "gone"),
            "Gone",
        );
        assert_eq!(
            legend_symbol_mismatches(&text, &series, None),
            [LegendSymbolMismatch {
                entry: 0,
                series_id: "gone".into(),
                reason: LegendMismatch::UnknownSeries,
            }]
        );
    }

    #[test]
    fn a_recoloured_symbol_is_reported() {
        let series = [line("a", RED), line("b", BLUE)];
        let mut text = derived(&series[..1]);
        text.segments.push(RichSegment::plain('\n'));
        // Entry 1 names `b` but draws `b`'s mark in red.
        text.segments
            .extend(series_legend_entry(&line("b", RED), None));
        assert_eq!(
            legend_symbol_mismatches(&text, &series, None),
            [LegendSymbolMismatch {
                entry: 1,
                series_id: "b".into(),
                reason: LegendMismatch::ColorDiffers,
            }]
        );
    }

    #[test]
    fn another_mark_in_the_right_colour_is_reported() {
        let series = [line("a", RED)];
        let mut text = content();
        append_legend_entry(
            &mut text,
            tagged(symbol_segments(&LegendEntryKind::Scatter, RED), "a"),
            "A",
        );
        let found = legend_symbol_mismatches(&text, &series, None);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].reason, LegendMismatch::MarkDiffers);
        // A rule without the series' stroke thickness is another mark too.
        let mut text = content();
        append_legend_entry(
            &mut text,
            tagged(symbol_segments(&LegendEntryKind::Line, RED), "a"),
            "A",
        );
        assert_eq!(
            legend_symbol_mismatches(&text, &series, None)[0].reason,
            LegendMismatch::MarkDiffers
        );
    }

    /// A line's fill pattern is drawn over its band (#901): every rule with
    /// a band carries it, the glyph between two rules does not, and a line
    /// without a fill carries none. A monotonic line's fill does the same.
    #[test]
    #[cfg(feature = "helpers")]
    fn a_patterned_line_fill_carries_its_pattern_on_the_band() {
        let pattern = crate::FillPattern::new(crate::FillPatternKind::Diagonal);
        let red = Color::new(1.0, 0.0, 0.0, 1.0);
        let filled = SeriesConfig::line("l", "x", "y")
            .marker(ScatterShape::CircleFilled, 6.0)
            .fill_to(0.0);
        let mut patterned = filled.clone();
        let DataRenderType::Xy(xy) = &mut patterned.render_type else {
            unreachable!()
        };
        xy.line.as_mut().unwrap().fill_pattern = Some(pattern);
        let segs = series_symbol_segments(&patterned, None);
        assert!(segs.iter().any(|s| s.rule));
        for s in &segs {
            let expected = s.rule_band.is_some().then_some(pattern);
            assert_eq!(s.swatch_pattern, expected);
        }
        assert!(
            series_symbol_segments(&filled, None)
                .iter()
                .all(|s| s.swatch_pattern.is_none())
        );
        // Without a fill, the pattern draws nothing and the mark has none.
        let DataRenderType::Xy(xy) = &mut patterned.render_type else {
            unreachable!()
        };
        xy.line.as_mut().unwrap().fill = None;
        assert!(
            series_symbol_segments(&patterned, None)
                .iter()
                .all(|s| s.swatch_pattern.is_none())
        );

        let mut monotonic = SeriesConfig::monotonic_line("m", "g", 0)
            .color(red)
            .fill_to(0.0);
        let DataRenderType::MonotonicLine(m) = &mut monotonic.render_type else {
            unreachable!()
        };
        m.line.fill_pattern = Some(pattern);
        assert_eq!(
            series_symbol_segments(&monotonic, None)[0].swatch_pattern,
            Some(pattern)
        );
    }

    /// A box plot without a box pattern takes its first violin half's
    /// (#901); the box's own pattern wins.
    #[cfg(feature = "bar")]
    #[test]
    fn a_violin_pattern_marks_the_box_swatch() {
        use crate::data_config::{Violin, ViolinBody, ViolinHalf, ViolinStyle};
        let dots = crate::FillPattern::new(crate::FillPatternKind::Dots);
        let cross = crate::FillPattern::new(crate::FillPatternKind::Cross);
        let mut boxes = SeriesConfig::box_plot("b", "x", "r");
        let DataRenderType::BoxPlot(b) = &mut boxes.render_type else {
            unreachable!()
        };
        b.violin = Some(Violin::new(ViolinBody::Symmetric(
            ViolinHalf::new("curve", "density", 1.0)
                .with_style(ViolinStyle::new().with_pattern(Some(dots))),
        )));
        assert!(
            series_symbol_segments(&boxes, None)
                .iter()
                .all(|s| s.swatch_pattern == Some(dots))
        );
        let DataRenderType::BoxPlot(b) = &mut boxes.render_type else {
            unreachable!()
        };
        b.style.pattern = Some(cross);
        assert!(
            series_symbol_segments(&boxes, None)
                .iter()
                .all(|s| s.swatch_pattern == Some(cross))
        );
    }

    /// A patterned bar's, box's or range bar's swatch carries the series'
    /// fill pattern (#790); a legend built before the pattern was set reads
    /// as a mark that differs, and a refresh brings the pattern in.
    #[cfg(feature = "bar")]
    #[test]
    fn patterned_swatches_carry_the_series_pattern() {
        let pattern = crate::FillPattern::new(crate::FillPatternKind::Cross);
        let plain = SeriesConfig::category_bars("a", "x", "y");
        let mut patterned = plain.clone();
        let DataRenderType::CategoryBars(bars) = &mut patterned.render_type else {
            unreachable!()
        };
        bars.style.pattern = Some(pattern);
        let symbol = series_symbol_segments(&patterned, None);
        assert!(symbol.iter().all(|s| s.swatch_pattern == Some(pattern)));
        assert!(
            series_symbol_segments(&plain, None)
                .iter()
                .all(|s| s.swatch_pattern.is_none())
        );
        let mut boxes = SeriesConfig::box_plot("b", "x", "r");
        let DataRenderType::BoxPlot(b) = &mut boxes.render_type else {
            unreachable!()
        };
        b.style.pattern = Some(pattern);
        assert!(
            series_symbol_segments(&boxes, None)
                .iter()
                .all(|s| s.swatch_pattern == Some(pattern))
        );

        let mut text = derived(std::slice::from_ref(&plain));
        let series = [patterned];
        assert_eq!(
            legend_symbol_mismatches(&text, &series, None)[0].reason,
            LegendMismatch::MarkDiffers
        );
        update_legend_symbols_preserving_text(&mut text, &series, None);
        assert!(legend_symbol_mismatches(&text, &series, None).is_empty());
    }

    /// #825: an outlined bar, box or range bar's swatch carries its
    /// outline (colour, width in em of the nominal legend size), a plain
    /// one none, and a changed outline makes the legend mark stale.
    #[cfg(feature = "bar")]
    #[test]
    fn outlined_swatches_carry_the_series_outline() {
        let blue = Color::new(0.0, 0.0, 1.0, 1.0);
        let plain = SeriesConfig::category_bars("a", "x", "y");
        let mut outlined = plain.clone();
        let DataRenderType::CategoryBars(bars) = &mut outlined.render_type else {
            unreachable!()
        };
        bars.style.outline = true;
        bars.style.outline_width = 2.8;
        bars.style.outline_color = blue;
        let want = Some(crate::text::SwatchOutline {
            color: blue,
            width_em: 2.8 / LEGEND_NOMINAL_FONT_PX,
        });
        let symbol = series_symbol_segments(&outlined, None);
        assert!(symbol.iter().all(|s| s.swatch_outline == want));
        assert!(
            series_symbol_segments(&plain, None)
                .iter()
                .all(|s| s.swatch_outline.is_none())
        );
        let mut boxes = SeriesConfig::box_plot("b", "x", "r");
        let DataRenderType::BoxPlot(b) = &mut boxes.render_type else {
            unreachable!()
        };
        b.style.outline = true;
        b.style.outline_width = 2.8;
        b.style.outline_color = blue;
        assert!(
            series_symbol_segments(&boxes, None)
                .iter()
                .all(|s| s.swatch_outline == want)
        );
        let mut text = derived(std::slice::from_ref(&plain));
        let series = [outlined];
        assert_eq!(
            legend_symbol_mismatches(&text, &series, None)[0].reason,
            LegendMismatch::MarkDiffers
        );
        update_legend_symbols_preserving_text(&mut text, &series, None);
        assert!(legend_symbol_mismatches(&text, &series, None).is_empty());
    }

    /// Every marker shape, in declaration order.
    const ALL_SHAPES: [ScatterShape; 27] = [
        ScatterShape::Circle,
        ScatterShape::CircleFilled,
        ScatterShape::Square,
        ScatterShape::SquareFilled,
        ScatterShape::Triangle,
        ScatterShape::TriangleFilled,
        ScatterShape::TriangleDown,
        ScatterShape::TriangleDownFilled,
        ScatterShape::TriangleLeft,
        ScatterShape::TriangleLeftFilled,
        ScatterShape::TriangleRight,
        ScatterShape::TriangleRightFilled,
        ScatterShape::Diamond,
        ScatterShape::DiamondFilled,
        ScatterShape::Cross,
        ScatterShape::CrossFilled,
        ScatterShape::Plus,
        ScatterShape::PlusFilled,
        ScatterShape::Pentagon,
        ScatterShape::PentagonFilled,
        ScatterShape::Hexagon,
        ScatterShape::HexagonFilled,
        ScatterShape::Octagon,
        ScatterShape::OctagonFilled,
        ScatterShape::Star,
        ScatterShape::StarFilled,
        ScatterShape::Tick,
    ];

    fn marker_series(
        shape: ScatterShape,
        point: Color,
        outline: Option<(Color, f32)>,
        ground: Option<Color>,
        line_color: Option<Color>,
    ) -> SeriesConfig {
        let scatter = crate::data_config::DataScatterStyleConfig {
            point_color: point,
            point_shape: shape,
            ..crate::defaults::data_scatter_style_config()
        }
        .with_outline_color(outline.map(|(c, _)| c))
        .with_outline_width(outline.map(|(_, w)| w))
        .with_ground(ground);
        SeriesConfig {
            render_type: DataRenderType::Xy(crate::data_config::XySeries {
                scatter: Some(scatter),
                line: line_color.map(|line_color| DataLineStyleConfig {
                    line_color,
                    ..crate::defaults::data_line_style_config()
                }),
                errors: None,
                stem: None,
            }),
            ..line("s", Color::BLACK)
        }
    }

    /// The marker glyph of a series' legend symbol: the lone glyph, or the
    /// one between the rules of a line with markers.
    fn marker_glyph(cfg: &SeriesConfig) -> RichSegment {
        let symbol = series_symbol_segments(cfg, None);
        let glyphs: Vec<_> = symbol.into_iter().filter(|s| !s.rule).collect();
        assert_eq!(glyphs.len(), 1);
        glyphs.into_iter().next().unwrap()
    }

    /// #921: the legend mark of a marker carries the outline and the ground
    /// the plot draws, alone and on a line, for every shape: a filled
    /// shape in its point colour ringed by its outline, an open shape, a
    /// cross, a plus and a tick in the outline colour, an open shape over
    /// its ground. Before, every mark was the glyph in the point colour.
    #[test]
    fn marker_marks_carry_the_outline_and_ground_the_plot_draws() {
        let white = Color::new(1.0, 1.0, 1.0, 1.0);
        let red = Color::new(0.8, 0.0, 0.0, 1.0);
        let grey = Color::new(0.6, 0.6, 0.6, 1.0);
        let blue = Color::new(0.0, 0.0, 1.0, 1.0);
        for shape in ALL_SHAPES {
            let shape = &shape;
            let (base, filled) = crate::internal::chrome::marker_base_shape(shape);
            let has_inside = !matches!(base, 4 | 8 | 13);
            for line_color in [None, Some(blue)] {
                // Without the #821 fields: the glyph in the point colour.
                let plain =
                    marker_glyph(&marker_series(shape.clone(), white, None, None, line_color));
                assert_eq!(plain.color, Some(white), "{shape:?}");
                assert_eq!(plain.swatch_outline, None, "{shape:?}");
                assert_eq!(plain.swatch_ground, None, "{shape:?}");
                let mark = marker_glyph(&marker_series(
                    shape.clone(),
                    white,
                    Some((red, 2.0)),
                    Some(grey),
                    line_color,
                ));
                assert_eq!(mark.text, scatter_shape_char(shape));
                if filled {
                    assert_eq!(mark.color, Some(white), "{shape:?}");
                    assert_eq!(
                        mark.swatch_outline,
                        Some(crate::text::SwatchOutline {
                            color: red,
                            width_em: 2.0 / LEGEND_NOMINAL_FONT_PX,
                        }),
                        "{shape:?}"
                    );
                    assert_eq!(mark.swatch_ground, None, "{shape:?}");
                } else {
                    assert_eq!(mark.color, Some(red), "{shape:?}");
                    assert_eq!(mark.swatch_outline, None, "{shape:?}");
                    assert_eq!(mark.swatch_ground, has_inside.then_some(grey), "{shape:?}");
                }
                // An outline width alone rings a filled shape in its point
                // colour; an outline colour alone at the default width.
                let mut width_only = marker_series(shape.clone(), white, None, None, line_color);
                if let DataRenderType::Xy(xy) = &mut width_only.render_type {
                    xy.scatter.as_mut().unwrap().outline_width = Some(3.5);
                }
                let width_only = marker_glyph(&width_only);
                if filled {
                    assert_eq!(
                        width_only.swatch_outline.map(|o| (o.color, o.width_em)),
                        Some((white, 3.5 / LEGEND_NOMINAL_FONT_PX)),
                        "{shape:?}"
                    );
                }
                let mut colour_only = marker_series(shape.clone(), white, None, None, line_color);
                if let DataRenderType::Xy(xy) = &mut colour_only.render_type {
                    let s = xy.scatter.as_mut().unwrap();
                    s.outline_color = Some(red);
                }
                let colour_only = marker_glyph(&colour_only);
                if filled {
                    assert_eq!(
                        colour_only.swatch_outline.map(|o| (o.color, o.width_em)),
                        Some((red, 1.5 / LEGEND_NOMINAL_FONT_PX)),
                        "{shape:?}"
                    );
                }
            }
        }
    }

    /// #951: a line's marker sits in a field of no width between the
    /// line's two halves, each half the symbol field, so the line reaches
    /// the marker; before, a 0.7 em field around the glyph left blank on
    /// both sides of its ink.
    #[test]
    fn a_lines_marker_sits_between_its_halves() {
        let series = marker_series(
            ScatterShape::CircleFilled,
            Color::new(1.0, 0.0, 0.0, 1.0),
            None,
            None,
            Some(Color::new(0.0, 0.0, 1.0, 1.0)),
        );
        let symbol = series_symbol_segments(&series, None);
        let fields: Vec<_> = symbol.iter().map(|s| (s.rule, s.field_em)).collect();
        assert_eq!(
            fields,
            [
                (true, Some(SYMBOL_FIELD_EM * 0.5)),
                (false, Some(0.0)),
                (true, Some(SYMBOL_FIELD_EM * 0.5)),
            ]
        );
    }

    /// #921: the marks of a legend refreshed from outlined markers match
    /// their series, and a stale mark without the ground is reported.
    #[test]
    fn a_mark_without_the_markers_ground_is_reported() {
        let grey = Color::new(0.6, 0.6, 0.6, 1.0);
        let blue = Color::new(0.0, 0.0, 1.0, 1.0);
        let plain = marker_series(ScatterShape::Square, blue, None, None, None);
        let mut text = derived(std::slice::from_ref(&plain));
        let mut grounded = plain.clone();
        if let DataRenderType::Xy(xy) = &mut grounded.render_type {
            xy.scatter.as_mut().unwrap().ground = Some(grey);
        }
        let series = [grounded];
        assert_eq!(
            legend_symbol_mismatches(&text, &series, None)[0].reason,
            LegendMismatch::MarkDiffers
        );
        update_legend_symbols_preserving_text(&mut text, &series, None);
        assert!(legend_symbol_mismatches(&text, &series, None).is_empty());
    }

    /// #921, the same loss in other marks: a histogram's border, a polygon
    /// or fish series' outline (its own colour when it names none, at its
    /// opacity), a ribbon band's outline and a tile glyph's outline ring
    /// their swatches as the plot does.
    #[test]
    fn swatches_carry_the_outline_every_series_draws() {
        let fill = Color::new(0.2, 0.6, 0.2, 1.0);
        let ink = Color::new(0.1, 0.1, 0.1, 1.0);
        let outline_of = |render_type: DataRenderType| {
            let cfg = SeriesConfig {
                render_type,
                ..line("s", Color::BLACK)
            };
            let symbol = series_symbol_segments(&cfg, None);
            assert_eq!(symbol.len(), 1);
            symbol[0].swatch_outline.map(|o| (o.color, o.width_em))
        };
        let em = |px: f32| px / LEGEND_NOMINAL_FONT_PX;
        let bar = crate::data_config::DataBarStyleConfig {
            fill_color: fill,
            border_color: ink,
            border_width: 2.0,
            ..crate::defaults::data_bar_style_config()
        };
        assert_eq!(
            outline_of(DataRenderType::Histogram(HistogramSeries {
                bar: bar.clone()
            })),
            Some((ink, em(2.0)))
        );
        let borderless = crate::data_config::DataBarStyleConfig {
            border_width: 0.0,
            ..bar
        };
        assert_eq!(
            outline_of(DataRenderType::Histogram(HistogramSeries {
                bar: borderless
            })),
            None
        );
        let own = crate::polygon::PolygonOutline {
            opacity: 0.5,
            ..crate::polygon::PolygonOutline::new(3.0)
        };
        assert_eq!(
            outline_of(DataRenderType::Polygons(
                crate::polygon::PolygonSeries::new(fill).with_outline(Some(own))
            )),
            Some((Color { a: 0.5, ..fill }, em(3.0)))
        );
        assert_eq!(
            outline_of(DataRenderType::Polygons(
                crate::polygon::PolygonSeries::new(fill)
            )),
            None
        );
        let inked = crate::polygon::PolygonOutline {
            color: Some(ink),
            ..crate::polygon::PolygonOutline::new(1.0)
        };
        assert_eq!(
            outline_of(DataRenderType::Fish(
                crate::fish::FishSeries::new(fill).with_outline(Some(inked))
            )),
            Some((ink, em(1.0)))
        );
        let end = crate::ribbon::RibbonEnd::new(
            "a",
            Some("b".into()),
            crate::ribbon::RibbonLane::Fixed(0.0),
        );
        assert_eq!(
            outline_of(DataRenderType::Ribbon(
                crate::ribbon::RibbonSeries::new(
                    end.clone(),
                    end,
                    crate::ribbon::RibbonMode::Band,
                    fill
                )
                .with_outline(Some(crate::ribbon::RibbonOutline::new(ink, 1.4)))
            )),
            Some((ink, em(1.4)))
        );
        let outline = Some(crate::data_config::TileOutline::new(ink, 2.8));
        for shape in [
            crate::data_config::TileShape::Rect,
            crate::data_config::TileShape::Marker(ScatterShape::CircleFilled),
        ] {
            assert_eq!(
                outline_of(DataRenderType::TileMatrix(
                    crate::data_config::TileMatrixSeries::new(vec![
                        crate::data_config::TileGlyph::new("g", fill)
                            .with_shape(shape)
                            .with_outline(outline),
                    ])
                )),
                Some((ink, em(2.8)))
            );
        }
    }

    /// #924: a swatch's width is the host's: a refresh of the legend keeps
    /// it on the new mark, it is not a mismatch, and it round-trips and
    /// holds its range.
    #[cfg(feature = "bar")]
    #[test]
    fn a_hosts_swatch_width_survives_a_refresh() {
        let mut bars = SeriesConfig::category_bars("a", "x", "y");
        let mut text = derived(std::slice::from_ref(&bars));
        for segment in text.segments.iter_mut().filter(|s| s.field_em.is_some()) {
            segment.swatch_width_em = Some(2.0);
        }
        assert!(legend_symbol_mismatches(&text, std::slice::from_ref(&bars), None).is_empty());
        let DataRenderType::CategoryBars(b) = &mut bars.render_type else {
            unreachable!()
        };
        b.color = Color::new(0.0, 0.0, 1.0, 1.0);
        assert_eq!(
            update_legend_symbols_preserving_text(&mut text, std::slice::from_ref(&bars), None),
            1
        );
        let marks: Vec<_> = text
            .segments
            .iter()
            .filter(|s| s.field_em.is_some())
            .collect();
        assert!(!marks.is_empty());
        assert!(marks.iter().all(|s| s.swatch_width_em == Some(2.0)));
        assert!(
            marks
                .iter()
                .all(|s| s.color == Some(Color::new(0.0, 0.0, 1.0, 1.0)))
        );
        assert!(text.spacing_and_swatches_valid());
        for bad in [0.05, 9.0, f32::NAN] {
            let mut wide = text.clone();
            for segment in wide.segments.iter_mut().filter(|s| s.field_em.is_some()) {
                segment.swatch_width_em = Some(bad);
            }
            assert!(!wide.spacing_and_swatches_valid(), "{bad}");
        }
        let mut grounded = text.clone();
        grounded.segments[0].swatch_ground = Some(Color::new(2.0, 0.0, 0.0, 1.0));
        assert!(!grounded.spacing_and_swatches_valid());
    }

    /// #1054: a swatch's height is the host's too: a refresh keeps it with
    /// the width, it is not a mismatch, it round-trips, and it holds its
    /// range of 0.1 to 4 em.
    #[cfg(feature = "bar")]
    #[test]
    fn a_hosts_swatch_height_survives_a_refresh() {
        let bars = SeriesConfig::category_bars("a", "x", "y");
        let mut text = derived(std::slice::from_ref(&bars));
        for segment in text.segments.iter_mut().filter(|s| s.field_em.is_some()) {
            segment.swatch_height_em = Some(0.75);
        }
        assert!(legend_symbol_mismatches(&text, std::slice::from_ref(&bars), None).is_empty());
        assert_eq!(
            update_legend_symbols_preserving_text(&mut text, std::slice::from_ref(&bars), None),
            1
        );
        let marks: Vec<_> = text
            .segments
            .iter()
            .filter(|s| s.field_em.is_some())
            .collect();
        assert!(!marks.is_empty());
        assert!(
            marks
                .iter()
                .all(|s| s.swatch_height_em == Some(0.75) && s.swatch_width_em.is_none())
        );
        assert!(text.spacing_and_swatches_valid());
        #[cfg(feature = "serde")]
        {
            let json = serde_json::to_string(&text).unwrap();
            assert!(json.contains("\"swatch_height_em\":0.75"), "{json}");
            let back: RichText = serde_json::from_str(&json).unwrap();
            assert_eq!(back, text);
            let plain = derived(std::slice::from_ref(&bars));
            assert!(
                !serde_json::to_string(&plain)
                    .unwrap()
                    .contains("swatch_height_em")
            );
        }
        for bad in [0.05, 4.5, f32::NAN] {
            let mut tall = text.clone();
            for segment in tall.segments.iter_mut().filter(|s| s.field_em.is_some()) {
                segment.swatch_height_em = Some(bad);
            }
            assert!(!tall.spacing_and_swatches_valid(), "{bad}");
        }
    }

    /// #825: a legend's line height out of range is refused with the chart.
    #[test]
    fn a_legend_line_height_out_of_range_is_refused() {
        let mut cfg = crate::config::Config::new();
        cfg.legend.content.line_height_em = Some(1.4);
        cfg.validate_chart().unwrap();
        cfg.legend.content.line_height_em = Some(9.0);
        assert_eq!(
            cfg.validate_chart().unwrap_err().kind,
            crate::RuleKind::TextLineSpacing
        );
    }

    /// #825: the radial legend lists the drawn slices of the main ring in
    /// order, each in its colour, pattern and outline.
    #[test]
    fn the_radial_legend_lists_the_drawn_slices() {
        use crate::radial::{RadialChart, RadialSlice};
        let pattern = crate::FillPattern::new(crate::FillPatternKind::Diagonal);
        let mut chart = RadialChart::new().with_slices(vec![
            RadialSlice::new("a", 2.0, RED),
            RadialSlice::new("zero", 0.0, Color::BLACK),
            RadialSlice::new("hidden", 3.0, Color::BLACK).with_visible(false),
            RadialSlice::new("b", 1.0, Color::WHITE),
        ]);
        chart.style.pattern = Some(pattern);
        chart.style.outline.rim = true;
        let content = radial_legend_content(&chart);
        assert_eq!(legend_entry_count(&content), 2);
        let text: String = content.segments.iter().map(|s| s.text).collect();
        assert!(text.contains('a') && text.contains('b') && !text.contains("zero"));
        assert!(
            !text.contains("hidden"),
            "a hidden slice (#832) has no entry"
        );
        let swatches: Vec<_> = content
            .segments
            .iter()
            .filter(|s| s.swatch_pattern.is_some())
            .collect();
        assert_eq!(swatches.len(), 2);
        assert_eq!(swatches[0].color, Some(RED));
        assert!(swatches.iter().all(|s| s.swatch_outline.is_some()));
        assert_eq!(content.font_size, chart.font_size);
    }

    #[test]
    fn symbols_that_name_no_series_are_not_checked() {
        let series = [line("a", RED)];
        let mut text = content();
        append_legend_entry(
            &mut text,
            symbol_segments(&LegendEntryKind::Scatter, BLUE),
            "free-form",
        );
        assert!(legend_symbol_mismatches(&text, &series, None).is_empty());
    }

    #[test]
    fn text_styling_of_a_symbol_is_not_a_mismatch() {
        let series = [line("a", RED)];
        let mut text = derived(&series);
        for segment in &mut text.segments {
            segment.font_size = Some(20.0);
            segment.bold = true;
        }
        assert!(legend_symbol_mismatches(&text, &series, None).is_empty());
    }

    /// Rule 10: every entry and series is checked, past any size a fixed
    /// array could hold.
    #[test]
    fn every_entry_of_a_large_legend_is_checked() {
        const COUNT: usize = 5000;
        let series: Vec<_> = (0..COUNT)
            .map(|i| line(&format!("s{i}"), Color::from_rgb8((i % 251) as u8, 0, 0)))
            .collect();
        let mut text = derived(&series);
        assert!(legend_symbol_mismatches(&text, &series, None).is_empty());
        // Recolour the last entry's symbol.
        let last = series.last().unwrap();
        let start = text
            .segments
            .iter()
            .position(|s| s.series_id.as_deref() == Some(last.series_id.as_str()))
            .unwrap();
        text.segments[start].color = Some(BLUE);
        let found = legend_symbol_mismatches(&text, &series, None);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].entry, COUNT - 1);
        assert_eq!(found[0].reason, LegendMismatch::ColorDiffers);
    }

    #[cfg(feature = "helpers")]
    #[test]
    fn config_warnings_name_every_legend() {
        let series = [line("a", RED)];
        let mut stale = content();
        append_legend_entry(
            &mut stale,
            tagged(series_symbol_segments(&line("a", BLUE), None), "a"),
            "A",
        );
        let mut config = crate::default::default_config();
        config.legend.content = derived(&series);
        let mut overlay = crate::layer::OverlayLayer::default();
        let mut legend = config.legend.clone();
        legend.content = stale.clone();
        overlay.legend = Some(legend.clone());
        config.overlays.push(overlay);
        let mut sub = crate::layer::Subplot::default();
        sub.config.legend.content = stale.clone();
        let mut sub_overlay = crate::layer::OverlayLayer::default();
        sub_overlay.legend = Some(legend);
        sub.config.overlays.push(sub_overlay);
        config.subplots.push(sub);

        let warnings = config.legend_warnings(&series);
        let layers: Vec<_> = warnings.iter().map(|w| w.layer).collect();
        assert_eq!(
            layers,
            [
                crate::LayerRef::Overlay(0),
                crate::LayerRef::Subplot(0),
                crate::LayerRef::SubplotOverlay(0, 0),
            ]
        );
        let paths: Vec<_> = warnings.iter().map(LegendWarning::legend_path).collect();
        assert_eq!(
            paths,
            [
                "overlays[0].legend",
                "subplots[0].config.legend",
                "subplots[0].config.overlays[0].legend",
            ]
        );
        assert_eq!(
            warnings[0].to_string(),
            "overlays[0].legend.content entry 0 names series \"a\" but its symbol colour \
             differs from the series' mark"
        );
        // A warning, not an error: the chart is still accepted.
        assert!(config.validate_series(&series).is_ok());
    }

    #[cfg(all(feature = "serde", feature = "helpers"))]
    #[test]
    fn a_mismatched_legend_round_trips_unchanged() {
        let series = [line("a", RED)];
        let mut config = crate::default::default_config();
        append_legend_entry(
            &mut config.legend.content,
            tagged(series_symbol_segments(&line("a", BLUE), None), "a"),
            "A",
        );
        let before = config.legend_warnings(&series);
        assert_eq!(before.len(), 1);
        let json = serde_json::to_string(&config).unwrap();
        let back: crate::config::Config = serde_json::from_str(&json).unwrap();
        assert_eq!(back, config);
        assert_eq!(serde_json::to_string(&back).unwrap(), json);
        assert_eq!(back.legend_warnings(&series), before);
    }
}

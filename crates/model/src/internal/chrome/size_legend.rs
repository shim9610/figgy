//! The size legend (#798): its placement, drawing, hit test and drag.
//!
//! Every call borrows the chart's series and reads the named series'
//! `point_size_map`, shape and colour where it is: nothing of the map is
//! stored with the legend. Each sample marker has the radius the map gives
//! its value, at the display scale, so it is the size the series draws
//! that value.

use crate::color::Color;
use crate::config::{AxisScale, Config};
use crate::data_config::{
    DataRenderType, DataScatterStyleConfig, PointSizeMap, ScatterShape, SeriesConfig,
};
use crate::layout::{LEGEND_INSET, NudgeResult, RectF, legend_rect, legend_rect_in};
use crate::legend::LegendCorner;
use crate::sink::{Border, PlacedText, Sink, Slot, StrokeStyle, TextRef};
use crate::size_legend::{SizeLegend, SizeLegendDirection, SizeLegendPart, SizeLegendRef};
use crate::text::{MeasureText, TextExtents};
use crate::tick::{LooseRange, nice_linear_step};

use super::format_tick_value;

/// The markers of series `series_id` when they are sized by a map: the
/// scatter style of an x/y or ternary series. Borrowed, never copied.
fn sized_markers<'a>(
    series: &'a [SeriesConfig],
    series_id: &str,
) -> Option<(&'a DataScatterStyleConfig, &'a PointSizeMap)> {
    let series = series.iter().find(|s| s.series_id == series_id)?;
    let scatter = match &series.render_type {
        DataRenderType::Xy(xy) => xy.scatter.as_ref(),
        DataRenderType::Ternary(ternary) => ternary.scatter.as_ref(),
        _ => None,
    }?;
    Some((scatter, scatter.point_size_map.as_ref()?))
}

/// The size map, marker shape and colour the size legend of `cfg` draws
/// with, read from its series in `series`: what a cache of the drawn legend
/// must compare besides `cfg`. `None` when it draws nothing.
pub fn size_legend_markers<'a>(
    cfg: &'a Config,
    series: &'a [SeriesConfig],
) -> Option<(&'a PointSizeMap, &'a ScatterShape, Color)> {
    let legend = cfg.size_legend.as_ref().filter(|legend| legend.visible)?;
    let (scatter, map) = sized_markers(series, &legend.series_id)?;
    Some((
        map,
        &scatter.point_shape,
        legend.color.unwrap_or(scatter.point_color),
    ))
}

/// The values one legend draws: the host's, or at most
/// [`SizeLegend::MAX_COUNT`] chosen ones in a fixed array.
enum Values<'a> {
    Host(&'a [f64]),
    Chosen([f64; SizeLegend::MAX_COUNT as usize], usize),
}

impl Values<'_> {
    fn as_slice(&self) -> &[f64] {
        match self {
            Values::Host(values) => values,
            Values::Chosen(values, n) => &values[..*n],
        }
    }
}

/// Round values inside `min..=max`, `count` of them at most, spread over
/// the range: the multiples of the round step (1, 2, 2.5 or 5 times a
/// power of ten) that puts the most of them inside without passing
/// `count`. The two ends when no round step puts two inside.
fn chosen_values(min: f64, max: f64, count: u8) -> Values<'static> {
    let count = count.clamp(SizeLegend::MIN_COUNT, SizeLegend::MAX_COUNT) as usize;
    let mut out = [0.0; SizeLegend::MAX_COUNT as usize];
    let span = max - min;
    // The best step so far: its first multiple's index and their count.
    let mut best: Option<(f64, f64, usize)> = None;
    if span.is_finite() && span > 0.0 {
        let decade = (span / (count - 1) as f64).log10().floor();
        for power in [decade - 1.0, decade, decade + 1.0] {
            for mantissa in [1.0, 2.0, 2.5, 5.0] {
                let step = mantissa * 10f64.powf(power);
                let first = (min / step - 1e-9).ceil();
                let last = (max / step + 1e-9).floor();
                if !(first.is_finite() && last.is_finite()) || last < first + 1.0 {
                    continue;
                }
                let n = (last - first) as usize + 1;
                if n <= count && best.is_none_or(|(_, _, m)| n > m) {
                    best = Some((step, first, n));
                }
            }
        }
    }
    let Some((step, first, n)) = best else {
        out[0] = min;
        out[1] = max;
        return Values::Chosen(out, 2);
    };
    for (k, slot) in out.iter_mut().take(n).enumerate() {
        // `+ 0.0` turns a negative zero into the zero it reads as.
        *slot = (first + k as f64) * step + 0.0;
    }
    Values::Chosen(out, n)
}

/// The values [`chosen_values`] gives, as a list. Test support.
#[cfg(test)]
pub(crate) fn chosen(min: f64, max: f64, count: u8) -> Vec<f64> {
    chosen_values(min, max, count).as_slice().to_vec()
}

/// One drawable size legend: the legend, the map it explains and the
/// marker shape and colour it draws with.
struct Source<'a> {
    legend: &'a SizeLegend,
    map: &'a PointSizeMap,
    shape: &'a ScatterShape,
    color: Color,
    /// The series' outline (#821): its colour, its width in logical pixels
    /// and the ground of an open shape.
    outline_color: Color,
    outline_width: f32,
    ground: Option<Color>,
    /// Whether the series sets an outline, which a filled shape draws.
    outlined: bool,
    values: Values<'a>,
    /// The step the labels are formatted with, and the values' range.
    step: f64,
    range: (f64, f64),
}

/// A map's markers (#1041): filled circles without an outline.
static MAP_MARKER: ScatterShape = ScatterShape::CircleFilled;

impl<'a> Source<'a> {
    fn of(cfg: &'a Config, series: &'a [SeriesConfig]) -> Option<Self> {
        let legend = cfg.size_legend.as_ref().filter(|legend| legend.visible)?;
        let (scatter, map) = sized_markers(series, &legend.series_id)?;
        let color = legend.color.unwrap_or(scatter.point_color);
        Some(Self::new(
            legend,
            map,
            &scatter.point_shape,
            color,
            Outline {
                color: scatter.outline_color.unwrap_or(color),
                width: scatter.outline_width.unwrap_or(MARKER_OUTLINE_WIDTH_PX),
                ground: scatter.ground,
                outlined: scatter.outline_color.is_some() || scatter.outline_width.is_some(),
            },
        ))
    }

    /// A map chart's legend for `map` (#1041): filled circles in
    /// `legend.color`, else `color`.
    fn of_map(legend: &'a SizeLegend, map: &'a PointSizeMap, color: Color) -> Option<Self> {
        if !legend.visible {
            return None;
        }
        let color = legend.color.unwrap_or(color);
        Some(Self::new(
            legend,
            map,
            &MAP_MARKER,
            color,
            Outline {
                color,
                width: 0.0,
                ground: None,
                outlined: false,
            },
        ))
    }

    fn new(
        legend: &'a SizeLegend,
        map: &'a PointSizeMap,
        shape: &'a ScatterShape,
        color: Color,
        outline: Outline,
    ) -> Self {
        let values = match &legend.values {
            Some(values) if !values.is_empty() => Values::Host(values),
            _ => chosen_values(map.domain_min, map.domain_max, legend.count),
        };
        let (lo, hi) = values
            .as_slice()
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(*v), hi.max(*v))
            });
        // The labels read as tick labels of the values' finest spacing:
        // the smallest gap between neighbours as given.
        let step = values
            .as_slice()
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).abs())
            .filter(|gap| gap.is_finite() && *gap > 0.0)
            .reduce(f64::min)
            .or_else(|| nice_linear_step(map.domain_max - map.domain_min, 3, LooseRange::AtLeast))
            .unwrap_or(1.0);
        Self {
            legend,
            map,
            shape,
            color,
            outline_color: outline.color,
            outline_width: outline.width,
            ground: outline.ground,
            outlined: outline.outlined,
            values,
            step,
            range: (lo, hi),
        }
    }

    /// The label of `value`, formatted as a tick label of the legend's
    /// label style.
    fn label(&self, value: f64) -> String {
        let ls = &self.legend.label_style;
        format_tick_value(
            value,
            &ls.format,
            ls.significant_digits,
            &AxisScale::Linear,
            self.step,
            self.range.0,
            self.range.1,
        )
    }

    /// The extents of `value`'s label; zero when labels are hidden.
    fn label_extents(&self, text: &str, measure: &dyn MeasureText) -> TextExtents {
        let ls = &self.legend.label_style;
        if !ls.label_visible {
            return TextExtents {
                width: 0.0,
                ascent: 0.0,
                descent: 0.0,
            };
        }
        measure.measure_plain(text, &ls.label_font, ls.font_size)
    }

    /// The radius `value`'s marker is drawn with at `scale`.
    fn radius(&self, value: f64, scale: f32) -> f32 {
        self.map.radius_px(value).unwrap_or(0.0).max(0.0) * scale
    }
}

/// The outline a legend's markers take from their series (#821).
struct Outline {
    color: Color,
    width: f32,
    ground: Option<Color>,
    outlined: bool,
}

/// Where the legend's parts stand.
struct Placement {
    rect: RectF,
    /// The title's baseline origin and extents, when it draws.
    title: Option<((f32, f32), TextExtents)>,
    /// The top-left corner of the markers and labels.
    content: (f32, f32),
    /// The largest marker radius.
    max_radius: f32,
}

fn gaps(font: f32) -> (f32, f32, f32) {
    // Marker to label, between entries, title to entries.
    (font * 0.5, font * 0.35, font * 0.4)
}

fn place(
    cfg: &Config,
    source: &Source<'_>,
    measure: &dyn MeasureText,
    scale: f32,
) -> Option<Placement> {
    let da = cfg.data_area().ok()?;
    let area = RectF::from_rect(&da.0);
    // Beside the ordinary legend in the same corner: right after it.
    let other = &cfg.legend;
    let beside = (other.visible
        && !other.content.segments.is_empty()
        && other.corner == source.legend.corner)
        .then(|| {
            let m = measure.measure_rich(&other.content);
            legend_rect(
                &da,
                other.corner,
                other.padding,
                (other.offset_x, other.offset_y),
                m,
            )
        });
    place_in(area, beside, source, measure, scale)
}

/// The legend's placement in the region `area`, after the box `beside`
/// when another legend shares its corner.
fn place_in(
    area: RectF,
    beside: Option<RectF>,
    source: &Source<'_>,
    measure: &dyn MeasureText,
    scale: f32,
) -> Option<Placement> {
    let legend = source.legend;
    let (gap, between, title_gap) = gaps(legend.label_style.font_size);
    let values = source.values.as_slice();
    let max_radius = values
        .iter()
        .map(|v| source.radius(*v, scale))
        .fold(0.0_f32, f32::max);
    let (mut width, mut height) = (0.0_f32, 0.0_f32);
    let mut label_width = 0.0_f32;
    let mut label_height = 0.0_f32;
    for (i, value) in values.iter().enumerate() {
        let r = source.radius(*value, scale);
        let m = source.label_extents(&source.label(*value), measure);
        label_width = label_width.max(m.width);
        label_height = label_height.max(m.height());
        let sep = if i == 0 { 0.0 } else { between };
        match legend.direction {
            SizeLegendDirection::Horizontal => width += sep + (2.0 * r).max(m.width),
            _ => height += sep + (2.0 * r).max(m.height()),
        }
    }
    match legend.direction {
        SizeLegendDirection::Horizontal => height = 2.0 * max_radius + gap + label_height,
        _ => width = 2.0 * max_radius + gap + label_width,
    }
    let title = (!legend.title.segments.is_empty()).then(|| measure.measure_rich(&legend.title));
    if let Some(m) = title {
        width = width.max(m.width);
        height += m.height() + title_gap;
    }
    let content = TextExtents {
        width,
        ascent: height,
        descent: 0.0,
    };
    let mut rect = legend_rect_in(
        area,
        legend.corner,
        legend.padding,
        (legend.offset_x, legend.offset_y),
        content,
    );
    if let Some(beside) = beside {
        let inset = LEGEND_INSET * scale;
        rect.y = match legend.corner {
            LegendCorner::TopLeft | LegendCorner::TopRight => {
                beside.y + beside.height + inset + legend.offset_y
            }
            _ => beside.y - inset - rect.height + legend.offset_y,
        };
    }
    let p = legend.padding;
    let mut top = rect.y + p;
    let title = title.map(|m| {
        let origin = (
            rect.x + p + legend.title_offset_x,
            top + m.ascent + legend.title_offset_y,
        );
        top += m.height() + title_gap;
        (origin, m)
    });
    Some(Placement {
        rect,
        title,
        content: (rect.x + p, top),
        max_radius,
    })
}

/// Each entry of a placed legend: its value's label text, the marker's
/// centre and radius, and the label's baseline origin and extents.
fn each_entry(
    source: &Source<'_>,
    placement: &Placement,
    measure: &dyn MeasureText,
    scale: f32,
    mut each: impl FnMut(&str, (f32, f32), f32, (f32, f32), TextExtents),
) {
    let legend = source.legend;
    let (gap, between, _) = gaps(legend.label_style.font_size);
    let (x0, y0) = placement.content;
    let rmax = placement.max_radius;
    let mut cursor = 0.0_f32;
    for value in source.values.as_slice() {
        let r = source.radius(*value, scale);
        let text = source.label(*value);
        let m = source.label_extents(&text, measure);
        match legend.direction {
            SizeLegendDirection::Horizontal => {
                let w = (2.0 * r).max(m.width);
                let cx = x0 + cursor + w * 0.5;
                let center = (cx, y0 + 2.0 * rmax - r);
                let origin = (cx - m.width * 0.5, y0 + 2.0 * rmax + gap + m.ascent);
                each(&text, center, r, origin, m);
                cursor += w + between;
            }
            _ => {
                let h = (2.0 * r).max(m.height());
                let cy = y0 + cursor + h * 0.5;
                let center = (x0 + rmax, cy);
                let origin = (x0 + 2.0 * rmax + gap, cy - m.height() * 0.5 + m.ascent);
                each(&text, center, r, origin, m);
                cursor += h + between;
            }
        }
    }
}

/// Draw the size legend of `cfg` for its series in `series`, or only
/// `part` of it, at the display `scale` `cfg`'s pixels carry (#798).
/// Returns whether anything was placed: `false` without a shown legend, or
/// when its series is missing or has no size map.
pub fn emit_size_legend(
    cfg: &Config,
    series: &[SeriesConfig],
    part: Option<SizeLegendPart>,
    measure: &dyn MeasureText,
    sink: &mut dyn Sink,
    scale: f32,
) -> bool {
    let Some(source) = Source::of(cfg, series) else {
        return false;
    };
    let Some(placement) = place(cfg, &source, measure, scale) else {
        return false;
    };
    emit_placed(&source, &placement, part, measure, sink, scale)
}

/// A map chart's size legend (#1041), explaining `map` with filled circles
/// in `legend.color` or `color`, in its corner of the map's region `area`
/// (logical pixels), after the box `beside` when the map's own legend
/// shares that corner; only `part` of it with `Some`. The general chart's
/// placement and drawing. `false` when it is hidden.
#[allow(clippy::too_many_arguments)]
pub fn emit_map_size_legend(
    legend: &SizeLegend,
    map: &PointSizeMap,
    color: Color,
    area: RectF,
    beside: Option<RectF>,
    part: Option<SizeLegendPart>,
    measure: &dyn MeasureText,
    sink: &mut dyn Sink,
) -> bool {
    let Some(source) = Source::of_map(legend, map, color) else {
        return false;
    };
    let Some(placement) = place_in(area, beside, &source, measure, 1.0) else {
        return false;
    };
    emit_placed(&source, &placement, part, measure, sink, 1.0)
}

/// Draw a placed legend, or only `part` of it.
fn emit_placed(
    source: &Source<'_>,
    placement: &Placement,
    part: Option<SizeLegendPart>,
    measure: &dyn MeasureText,
    sink: &mut dyn Sink,
    scale: f32,
) -> bool {
    let legend = source.legend;
    if part != Some(SizeLegendPart::Title) {
        sink.rect(Slot::Above, placement.rect, Some(legend.bg_color), None);
        let (stroked, width) = crate::layout::legend_border(placement.rect, scale);
        sink.rect(
            Slot::Above,
            stroked,
            None,
            Some(Border {
                color: legend.border_color,
                width,
                tag: "size_legend_box",
            }),
        );
        let ls = &legend.label_style;
        each_entry(
            source,
            placement,
            measure,
            scale,
            |text, center, r, origin, m| {
                draw_marker(sink, source, center, r, scale);
                if ls.label_visible {
                    sink.text(
                        Slot::Above,
                        &PlacedText {
                            text: TextRef::Plain {
                                text,
                                family: &ls.label_font,
                                size: ls.font_size,
                                color: ls.color,
                            },
                            origin: (origin.0 + ls.label_offset_x, origin.1 + ls.label_offset_y),
                            extents: m,
                            rotation: None,
                            outline: None,
                        },
                    );
                }
            },
        );
    }
    if part != Some(SizeLegendPart::Box)
        && let Some((origin, extents)) = placement.title
    {
        sink.text(
            Slot::Above,
            &PlacedText {
                text: TextRef::Rich(&legend.title),
                origin,
                extents,
                rotation: None,
                outline: None,
            },
        );
    }
    true
}

/// The box `part` of `cfg`'s own size legend takes, as drawn.
fn part_bounds(
    cfg: &Config,
    series: &[SeriesConfig],
    part: SizeLegendPart,
    measure: &dyn MeasureText,
    scale: f32,
) -> Option<RectF> {
    let source = Source::of(cfg, series)?;
    let placement = place(cfg, &source, measure, scale)?;
    match part {
        SizeLegendPart::Box => {
            // A title dragged out of the box is the title's own; markers
            // and labels lie inside the box.
            Some(placement.rect)
        }
        SizeLegendPart::Title => {
            let (origin, m) = placement.title?;
            Some(RectF {
                x: origin.0,
                y: origin.1 - m.ascent,
                width: m.width,
                height: m.height(),
            })
        }
    }
}

/// The box `target` takes, as drawn: the legend box with everything in it
/// for [`SizeLegendPart::Box`], the title's text box for
/// [`SizeLegendPart::Title`], in the chart or in the subplot `target`
/// names (measured on [`Config::subplot_config`], as the subplot is drawn).
/// `None` where it draws nothing.
pub fn size_legend_bounds(
    cfg: &Config,
    series: &[SeriesConfig],
    target: SizeLegendRef,
    measure: &dyn MeasureText,
    scale: f32,
) -> Option<RectF> {
    match target.subplot {
        None => part_bounds(cfg, series, target.part, measure, scale),
        Some(index) => part_bounds(
            &cfg.subplot_config(index)?,
            series,
            target.part,
            measure,
            scale,
        ),
    }
}

/// The selection box of `target`, as drawn at `scale`: its bounds
/// ([`size_legend_bounds`]) padded as every element's box is.
pub fn size_legend_selection_box(
    cfg: &Config,
    series: &[SeriesConfig],
    target: SizeLegendRef,
    measure: &dyn MeasureText,
    scale: f32,
) -> Option<crate::select::SelectionBox> {
    size_legend_bounds(cfg, series, target, measure, scale)
        .map(crate::select::SelectionBox::of_bounds)
}

/// The part of `cfg`'s own size legend at `(x, y)`.
fn part_hit(
    cfg: &Config,
    series: &[SeriesConfig],
    measure: &dyn MeasureText,
    scale: f32,
    x: f32,
    y: f32,
) -> Option<SizeLegendPart> {
    let pad = crate::select::SELECTION_PADDING;
    [SizeLegendPart::Title, SizeLegendPart::Box]
        .into_iter()
        .find(|part| {
            part_bounds(cfg, series, *part, measure, scale).is_some_and(|r| {
                x >= r.x - pad
                    && x <= r.x + r.width + pad
                    && y >= r.y - pad
                    && y <= r.y + r.height + pad
            })
        })
}

/// The size legend part at `(x, y)` on `cfg`'s active layer, in `cfg`'s
/// pixels at `scale`: the title first, where it lies over the box, then
/// the box, each grabbed within [`crate::select::SELECTION_PADDING`] of its
/// edge. On the base layer the subplot under the pointer
/// ([`Config::subplot_at`]) answers first, as its elements do (#205), then
/// the chart; on a subplot's layer (or one of its overlays) only that
/// subplot's legend answers. Other layers have none.
pub fn size_legend_hit(
    cfg: &Config,
    series: &[SeriesConfig],
    measure: &dyn MeasureText,
    scale: f32,
    x: f32,
    y: f32,
) -> Option<SizeLegendRef> {
    use crate::layer::LayerRef;
    let in_subplot = |index: usize| {
        let chart = cfg.subplot_config(index)?;
        part_hit(&chart, series, measure, scale, x, y)
            .map(|part| SizeLegendRef::subplot(index, part))
    };
    match cfg.active_layer() {
        LayerRef::Base => cfg
            .subplot_at(x, y)
            .and_then(in_subplot)
            .or_else(|| part_hit(cfg, series, measure, scale, x, y).map(SizeLegendRef::chart)),
        LayerRef::Subplot(index) | LayerRef::SubplotOverlay(index, _) => in_subplot(index),
        _ => None,
    }
}

impl Config {
    /// Move `target` by a screen delta (#798): the box through `offset_x` /
    /// `offset_y`, the title through `title_offset_x` / `title_offset_y`,
    /// of the chart's own size legend or of the subplot's `target` names.
    /// Rejected, changing nothing, when the part draws nothing or its
    /// centre would leave its chart's area. A move fixes the layout, as
    /// every drag does.
    pub fn nudge_size_legend(
        &mut self,
        target: SizeLegendRef,
        series: &[SeriesConfig],
        measure: &dyn MeasureText,
        dx: f32,
        dy: f32,
    ) -> NudgeResult {
        match target.subplot {
            None => self.nudge_own_size_legend(target.part, series, measure, dx, dy),
            Some(index) => crate::select::edit_subplot(self, index, |chart| {
                chart.nudge_own_size_legend(target.part, series, measure, dx, dy)
            }),
        }
    }

    fn nudge_own_size_legend(
        &mut self,
        part: SizeLegendPart,
        series: &[SeriesConfig],
        measure: &dyn MeasureText,
        dx: f32,
        dy: f32,
    ) -> NudgeResult {
        use crate::layout::NudgeReject;
        if part_bounds(self, series, part, measure, 1.0).is_none() {
            return NudgeResult::Rejected(NudgeReject::OutOfBounds);
        }
        let Some(legend) = self.size_legend.as_mut() else {
            return NudgeResult::Rejected(NudgeReject::OutOfBounds);
        };
        let field = match part {
            SizeLegendPart::Title => (&mut legend.title_offset_x, &mut legend.title_offset_y),
            _ => (&mut legend.offset_x, &mut legend.offset_y),
        };
        let before = (*field.0, *field.1);
        *field.0 += dx;
        *field.1 += dy;
        let area = RectF::from_rect(&self.chart_area.0);
        let inside = part_bounds(self, series, part, measure, 1.0).is_some_and(|r| {
            let (cx, cy) = r.center();
            area.contains(cx, cy)
        });
        if !inside {
            if let Some(legend) = self.size_legend.as_mut() {
                let field = match part {
                    SizeLegendPart::Title => {
                        (&mut legend.title_offset_x, &mut legend.title_offset_y)
                    }
                    _ => (&mut legend.offset_x, &mut legend.offset_y),
                };
                (*field.0, *field.1) = before;
            }
            return NudgeResult::Rejected(NudgeReject::OutOfBounds);
        }
        self.layout_state = crate::config::LayoutState::Fixed;
        NudgeResult::Moved
    }
}

/// How the series' shader sizes shape `base` against the circle of the
/// same radius: the marker shaders' `visual_shape_radius`, whose filled
/// polygons are area-matched to the circle. A shader consistency test
/// holds the two tables equal.
pub const MARKER_SHAPE_SCALE: [(u8, f32); 9] = [
    (1, 0.886_226_95),
    (2, 1.555_120_3),
    (3, 1.253_314_1),
    (5, 1.555_120_3),
    (6, 1.555_120_3),
    (7, 1.555_120_3),
    (9, 1.149_139_9),
    (10, 1.099_636_1),
    (11, 1.053_907_4),
];
/// The star's scale ([`MARKER_SHAPE_SCALE`]).
pub const MARKER_STAR_SCALE: f32 = 1.462_850_3;
/// Half the default width of a marker's outline in logical pixels, as the
/// marker shaders draw it, before the display or export scale (#822).
const MARKER_STROKE_HALF_PX: f32 = 0.75;

/// A marker outline's width when its series sets none (#821), in logical
/// pixels.
pub(crate) const MARKER_OUTLINE_WIDTH_PX: f32 = 2.0 * MARKER_STROKE_HALF_PX;
/// The points of a circle marker's outline.
const CIRCLE_POINTS: usize = 64;

/// The base shape the marker shaders draw `shape` with, and whether it is
/// filled.
pub(crate) fn base_shape(shape: &ScatterShape) -> (u8, bool) {
    match shape {
        ScatterShape::Circle => (0, false),
        ScatterShape::CircleFilled => (0, true),
        ScatterShape::Square => (1, false),
        ScatterShape::SquareFilled => (1, true),
        ScatterShape::Triangle => (2, false),
        ScatterShape::TriangleFilled => (2, true),
        ScatterShape::Diamond => (3, false),
        ScatterShape::DiamondFilled => (3, true),
        ScatterShape::Cross => (4, false),
        ScatterShape::CrossFilled => (4, true),
        ScatterShape::TriangleDown => (5, false),
        ScatterShape::TriangleDownFilled => (5, true),
        ScatterShape::TriangleLeft => (6, false),
        ScatterShape::TriangleLeftFilled => (6, true),
        ScatterShape::TriangleRight => (7, false),
        ScatterShape::TriangleRightFilled => (7, true),
        ScatterShape::Plus => (8, false),
        ScatterShape::PlusFilled => (8, true),
        ScatterShape::Pentagon => (9, false),
        ScatterShape::PentagonFilled => (9, true),
        ScatterShape::Hexagon => (10, false),
        ScatterShape::HexagonFilled => (10, true),
        ScatterShape::Octagon => (11, false),
        ScatterShape::OctagonFilled => (11, true),
        ScatterShape::Star => (12, false),
        ScatterShape::StarFilled => (12, true),
        ScatterShape::Tick => (13, false),
    }
}

fn shape_scale(base: u8) -> f32 {
    if base == 12 {
        return MARKER_STAR_SCALE;
    }
    MARKER_SHAPE_SCALE
        .iter()
        .find(|(b, _)| *b == base)
        .map_or(1.0, |(_, s)| *s)
}

/// Draw one sample marker of the source's shape at `center` with radius
/// `r`, as the marker shaders draw it: a filled shape filled, outlined only
/// when its series sets an outline; an open shape stroked over its ground.
/// The stroke is the series' outline width at `scale` (#822). Fixed-size
/// point arrays only.
fn draw_marker(sink: &mut dyn Sink, source: &Source<'_>, center: (f32, f32), r: f32, scale: f32) {
    if r <= 0.0 {
        return;
    }
    let color = source.color;
    let (base, filled) = base_shape(source.shape);
    let rv = r * shape_scale(base);
    let half = (source.outline_width.max(0.0) * 0.5 * scale).max(0.0);
    let stroke = StrokeStyle {
        width: 2.0 * half,
        color: source.outline_color,
        dash: &[],
        tag: "size_legend_marker",
    };
    let outlined_fill = filled && source.outlined;
    // Shape points are y-up, as the shaders read them; the screen is y-down.
    let at = |x: f32, y: f32| [center.0 + x, center.1 - y];
    let mut draw = |points: &[[f32; 2]]| {
        if filled {
            sink.polygon(
                Slot::Above,
                points,
                Some(color),
                outlined_fill.then_some(&stroke),
            );
        } else {
            sink.polygon(Slot::Above, points, source.ground, Some(&stroke));
        }
    };
    let regular = |n: usize, rot: f32, radius: f32, out: &mut [[f32; 2]]| {
        for (i, p) in out.iter_mut().take(n).enumerate() {
            let a = rot + i as f32 * std::f32::consts::TAU / n as f32;
            *p = at(a.cos() * radius, a.sin() * radius);
        }
    };
    let half_pi = std::f32::consts::FRAC_PI_2;
    match base {
        0 => {
            let mut p = [[0.0; 2]; CIRCLE_POINTS];
            regular(CIRCLE_POINTS, 0.0, rv, &mut p);
            draw(&p);
        }
        1 => draw(&[at(rv, rv), at(-rv, rv), at(-rv, -rv), at(rv, -rv)]),
        2 | 5 | 6 | 7 => {
            // The point-up triangle, turned for the other three.
            let turn = match base {
                5 => std::f32::consts::PI,
                6 => half_pi,
                7 => -half_pi,
                _ => 0.0,
            };
            let mut p = [[0.0; 2]; 3];
            regular(3, half_pi + turn, rv, &mut p);
            draw(&p);
        }
        3 => draw(&[at(rv, 0.0), at(0.0, rv), at(-rv, 0.0), at(0.0, -rv)]),
        9 | 10 | 11 => {
            let n = [5, 6, 8][(base - 9) as usize];
            let mut p = [[0.0; 2]; 8];
            regular(n, half_pi, rv, &mut p);
            draw(&p[..n]);
        }
        12 => {
            let mut p = [[0.0; 2]; 10];
            for (i, point) in p.iter_mut().enumerate() {
                let radius = if i % 2 == 0 { rv } else { rv * 0.5 };
                let a = half_pi + i as f32 * std::f32::consts::PI / 5.0;
                *point = at(a.cos() * radius, a.sin() * radius);
            }
            draw(&p);
        }
        // Cross (4) and plus (8): strokes when open, a filled bar cross
        // when filled, the cross turned by a quarter of a right angle.
        _ => {
            let turn = if base == 4 {
                std::f32::consts::FRAC_PI_4
            } else {
                0.0
            };
            let (s, c) = turn.sin_cos();
            let rot = |x: f32, y: f32| at(x * c - y * s, x * s + y * c);
            if filled {
                let arm = (rv * 0.32).max(MARKER_STROKE_HALF_PX);
                let outline = [
                    (rv, arm),
                    (arm, arm),
                    (arm, rv),
                    (-arm, rv),
                    (-arm, arm),
                    (-rv, arm),
                    (-rv, -arm),
                    (-arm, -arm),
                    (-arm, -rv),
                    (arm, -rv),
                    (arm, -arm),
                    (rv, -arm),
                ];
                let mut p = [[0.0; 2]; 12];
                for (point, (x, y)) in p.iter_mut().zip(outline) {
                    *point = rot(x, y);
                }
                sink.polygon(
                    Slot::Above,
                    &p,
                    Some(color),
                    outlined_fill.then_some(&stroke),
                );
            } else if base == 13 {
                // The tick: an upright stroke of the marker's height.
                sink.stroke(Slot::Above, at(0.0, -rv), at(0.0, rv), &stroke);
            } else {
                let ends = if base == 4 {
                    [((-rv, -rv), (rv, rv)), ((-rv, rv), (rv, -rv))]
                } else {
                    [((-rv, 0.0), (rv, 0.0)), ((0.0, -rv), (0.0, rv))]
                };
                for ((ax, ay), (bx, by)) in ends {
                    sink.stroke(Slot::Above, at(ax, ay), at(bx, by), &stroke);
                }
            }
        }
    }
}

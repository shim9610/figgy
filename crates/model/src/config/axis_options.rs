//! Axis options: scales, breaks, labels, units and categories.

use super::*;

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum AxisScale {
    Linear,
    Logarithmic,
    /// Probability paper (#209): the range and the values are cumulative
    /// probabilities in `(0, 1)`, placed at `F⁻¹(p)` of the scale
    /// ([`crate::probability`]). JSON `{"Probability": "Normal"}`.
    Probability(ProbabilityScale),
    /// Web Mercator latitude (#699): the range and the values are
    /// latitudes in degrees, placed at `atanh(sin φ)`, the y of the map
    /// chart's projection, so series on this axis line up with a map
    /// ([`crate::map::mercator`] projects the map itself). A y axis only;
    /// the range lies within ±[`AxisScale::MERCATOR_MAX_LATITUDE`]. JSON
    /// `"WebMercator"`.
    WebMercator,
}

impl AxisScale {
    /// One value of every variant, in declaration order, with placeholder
    /// payloads: the list the renderer's tests drive through each `match`
    /// that takes a wildcard arm outside this crate. Not a host API (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[
        Self::Linear,
        Self::Logarithmic,
        Self::Probability(crate::probability::ProbabilityScale::Normal),
        Self::Probability(crate::probability::ProbabilityScale::Weibull),
        Self::Probability(crate::probability::ProbabilityScale::Logistic),
        Self::WebMercator,
    ];

    /// The latitude where Web Mercator's square world ends, in degrees:
    /// `atan(sinh π)`. A [`Self::WebMercator`] axis range lies within ±
    /// this.
    pub const MERCATOR_MAX_LATITUDE: f64 = 85.051_128_779_806_59;
}

/// [`AxisScale::ALL`] lists every variant once, in declaration order. A new
/// variant fails to compile here until it is added to `ALL` and given the
/// next position, and `ARMS` counts the arms (#551).
#[cfg(test)]
#[test]
fn axis_scale_all_lists_every_variant() {
    const ARMS: usize = 6;
    let position = |value: &AxisScale| match value {
        AxisScale::Linear => 0,
        AxisScale::Logarithmic => 1,
        AxisScale::Probability(crate::probability::ProbabilityScale::Normal) => 2,
        AxisScale::Probability(crate::probability::ProbabilityScale::Weibull) => 3,
        AxisScale::Probability(crate::probability::ProbabilityScale::Logistic) => 4,
        AxisScale::WebMercator => 5,
    };
    let positions: Vec<usize> = AxisScale::ALL.iter().map(position).collect();
    assert_eq!(positions, (0..ARMS).collect::<Vec<_>>());
}

impl AxisScale {
    /// The transformed position of `value` on this scale, in which the axis
    /// is linear: the value itself on a linear axis, `log10` on a
    /// logarithmic one, `F⁻¹(p)` on a probability axis, `atanh(sin φ)` of
    /// the latitude `φ` on a Web Mercator one. `None` for a value with no
    /// position: non-finite, non-positive on a logarithmic axis, outside
    /// `(0, 1)` on a probability axis, or at or past a pole on a Web
    /// Mercator axis. The one CPU scale map: the
    /// geometry, the ticks, the annotation space and the range helpers read
    /// it.
    pub fn forward(&self, value: f64) -> Option<f64> {
        if !value.is_finite() {
            return None;
        }
        match self {
            AxisScale::Linear => Some(value),
            AxisScale::Logarithmic => (value > 0.0).then(|| value.log10()),
            AxisScale::Probability(scale) => scale.forward(value),
            AxisScale::WebMercator => mercator_forward(value),
        }
    }

    /// The value at transformed position `t`, the inverse of
    /// [`Self::forward`]. `None` for a non-finite `t` or result.
    pub fn inverse(&self, t: f64) -> Option<f64> {
        let value = match self {
            AxisScale::Linear => t,
            AxisScale::Logarithmic => 10f64.powf(t),
            AxisScale::Probability(scale) => return scale.inverse(t),
            AxisScale::WebMercator => t.sinh().atan().to_degrees(),
        };
        (t.is_finite() && value.is_finite()).then_some(value)
    }
}

/// `atanh(sin φ)` of latitude `value` in degrees, `None` at or past a pole.
fn mercator_forward(value: f64) -> Option<f64> {
    (value.abs() < 90.0).then(|| value.to_radians().sin().atanh())
}

/// The base of a logarithmic axis' ticks and labels ([`AxisOptions::log_base`],
/// #820). Positions do not depend on it: a logarithm of any base places
/// the values on the same line, so only the ticks (whole powers of the base)
/// and the power labels (`2³`, `e²`) follow it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum LogBase {
    /// Decades, `10^k`: every axis before the option existed.
    #[default]
    Ten,
    /// Powers of two, `2^k`: fold changes on log2.
    Two,
    /// Powers of e, `e^k`: natural logarithms.
    E,
}

impl LogBase {
    /// The base as a number.
    pub fn value(self) -> f64 {
        match self {
            LogBase::Ten => 10.0,
            LogBase::Two => 2.0,
            LogBase::E => std::f64::consts::E,
        }
    }

    /// Whether this is [`LogBase::Ten`], omitted from JSON.
    #[cfg(feature = "serde")]
    fn is_ten(&self) -> bool {
        *self == LogBase::Ten
    }
}

/// Which major ticks a logarithmic axis draws ([`AxisOptions::log_ticks`]).
///
/// The major set is a function of the axis range alone, so linked charts and
/// every output scale place the same ticks; which of them carry a label is
/// decided by the renderer's label pruning. A linear axis ignores the policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum LogTickPolicy {
    /// Every `major_spacing`-th whole decade (`10^k`), the floored step at
    /// least 1, as every axis drew before the policy existed.
    Decades,
    /// Majors from the range: whole decades (every `n`-th one on a range of
    /// more than six decades), or on a narrower range the first of the
    /// decades, the 1, 2 and 5 × 10^k ladder and the 1 to 9 × 10^k ladder
    /// that puts at least [`crate::tick::LOG_LADDER_MIN_MAJORS`] majors
    /// inside it. `major_spacing` is ignored.
    Adaptive,
}

/// Where an axis whose line `cross_at` moves draws its ticks or its tick
/// labels (#797).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum AxisPlace {
    /// At the plot edge, where the axis stands without `cross_at` (the
    /// default).
    #[default]
    Edge,
    /// On the line `cross_at` moved, on its outer side: below a bottom
    /// axis' line, left of a left axis' line.
    Line,
}

impl AxisPlace {
    /// `true` for the default, `Edge`: kept out of serialized JSON.
    #[cfg(feature = "serde")]
    fn is_edge(&self) -> bool {
        *self == AxisPlace::Edge
    }
}

/// Where an axis whose line `cross_at` moves draws its title (#797).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum AxisTitlePlace {
    /// In the axis' margin band at the plot edge (the default).
    #[default]
    Edge,
    /// At the far end of the moved line, not rotated: an x title
    /// right-aligned above the line's right end (below it for a top axis),
    /// a y title right of the line's top end (left of it for a right axis).
    End,
}

impl AxisTitlePlace {
    /// `true` for the default, `Edge`: kept out of serialized JSON.
    #[cfg(feature = "serde")]
    fn is_edge(&self) -> bool {
        *self == AxisTitlePlace::Edge
    }
}

/// What an axis whose labels stand on its moved line does with the label
/// where the other axis' line crosses it (#797).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum CrossingLabel {
    /// Leave it out (the default): the other line runs through it.
    #[default]
    Omit,
    /// Draw it beside the crossing, past the other axis' line on the
    /// low side: an x label left of the other line, a y label below it.
    /// Where both axes keep it, the x axis' label stands for both, so the
    /// crossing's value is drawn once.
    Keep,
}

impl CrossingLabel {
    /// `true` for the default, `Omit`: kept out of serialized JSON.
    #[cfg(feature = "serde")]
    fn is_omit(&self) -> bool {
        *self == CrossingLabel::Omit
    }
}

impl LogTickPolicy {
    /// `true` for the default, `Decades`. Used to keep it out of serialized
    /// JSON.
    #[cfg(feature = "serde")]
    fn is_decades(&self) -> bool {
        *self == LogTickPolicy::Decades
    }
}

/// The most ranges one axis may cut out ([`AxisBreaks::ranges`], #200). A
/// bound on configuration, not on data: three cuts leave four pieces, past
/// what still reads as one axis, and the bound sizes the break tables of the
/// renderer's transform.
pub const MAX_AXIS_BREAKS: usize = 3;

/// The widest gap a cut range may be drawn as, in logical pixels
/// ([`AxisBreaks::gap_px`], #249). An axis too short for its gaps is drawn
/// unbroken.
pub const MAX_AXIS_BREAK_GAP_PX: f32 = 200.0;

/// Ranges cut out of a value axis (#200): the axis draws the rest, each cut
/// shown as a gap of [`Self::gap_px`] logical pixels, marked by
/// [`Self::mark`]. The pieces between the cuts share the axis length as
/// [`Self::sizing`] says: by default in proportion to their spans (in
/// decades on a logarithmic axis).
///
/// A cut outside the axis' current range (after a zoom or an auto-fit) has
/// no effect; one that overlaps an end is cut at the end. See
/// [`AxisBreakStyle`] for how a mark that crosses a gap is drawn.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::axis_breaks")
)]
#[non_exhaustive]
pub struct AxisBreaks {
    /// The cut ranges, in data units, sorted and not overlapping; at most
    /// [`MAX_AXIS_BREAKS`].
    pub ranges: Vec<AxisBreak>,
    pub style: AxisBreakStyle,
    /// The width of each gap in logical pixels, in
    /// `0..=`[`MAX_AXIS_BREAK_GAP_PX`] (#249), so the gaps of two broken
    /// axes of different lengths are equally wide. The export scale scales
    /// it, so the 2x export is the 1x layout doubled.
    pub gap_px: f32,
    /// What marks each gap on the axis line.
    pub mark: BreakMark,
    /// Whether each piece draws its own frame along the gaps: a line across
    /// the plot at each edge of each gap, in the axis line's style, so the
    /// pieces read as separate panels. Default `true`, in both styles.
    pub frame_each_panel: bool,
    /// How the pieces share the axis length (#205). Omitted from JSON when
    /// it is [`PieceSizing::ByValue`], the default.
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::defaults::piece_sizing",
            skip_serializing_if = "PieceSizing::is_by_value"
        )
    )]
    pub sizing: PieceSizing,
}

impl AxisBreaks {
    /// The documented default, built without the `helpers` feature: the
    /// value `AxisBreaks::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::axis_breaks()
    }

    /// Sets [`Self::ranges`], for chained construction.
    pub fn with_ranges(mut self, ranges: Vec<AxisBreak>) -> Self {
        self.ranges = ranges;
        self
    }

    /// Sets [`Self::style`], for chained construction.
    pub fn with_style(mut self, style: AxisBreakStyle) -> Self {
        self.style = style;
        self
    }

    /// Sets [`Self::gap_px`], for chained construction.
    pub fn with_gap_px(mut self, gap_px: f32) -> Self {
        self.gap_px = gap_px;
        self
    }

    /// Sets [`Self::mark`], for chained construction.
    pub fn with_mark(mut self, mark: BreakMark) -> Self {
        self.mark = mark;
        self
    }

    /// Sets [`Self::frame_each_panel`], for chained construction.
    pub fn with_frame_each_panel(mut self, frame_each_panel: bool) -> Self {
        self.frame_each_panel = frame_each_panel;
        self
    }

    /// Sets [`Self::sizing`], for chained construction.
    pub fn with_sizing(mut self, sizing: PieceSizing) -> Self {
        self.sizing = sizing;
        self
    }
}

/// How the pieces of a broken axis share its length (#205), the gaps
/// aside. With `Equal` or `Weights` each piece has a scale of its own (a
/// short span can get room to read) and walks its own tick spacing; a mark
/// that crosses a gap is still the straight line between its drawn points.
/// Only a `Continuous` axis takes them: a `Panels` axis is refused.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[non_exhaustive]
pub enum PieceSizing {
    /// In proportion to the pieces' spans: one scale for the whole axis.
    ByValue,
    /// Every piece the same length.
    Equal,
    /// In proportion to one positive weight per piece, in axis order: one
    /// more weight than cut ranges.
    Weights(Vec<f32>),
}

impl PieceSizing {
    pub fn is_by_value(&self) -> bool {
        matches!(self, Self::ByValue)
    }
}

/// One range cut out of an axis: the values from `from` to `to` are not
/// drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AxisBreak {
    pub from: f64,
    pub to: f64,
    /// The major tick interval of the piece above this cut in value, in the
    /// units the axis shows (#831). Once any cut of a linear axis sets one,
    /// every piece walks ticks of its own: a piece whose cut sets an
    /// interval walks it, the lowest piece walks the axis'
    /// `major_spacing` when that suits its length, and any other piece the
    /// nice step for its own span. An interval the piece cannot walk
    /// (non-finite, not positive, or too many ticks) falls back the same
    /// way. `None` (the default, omitted from JSON) leaves the axis'
    /// tick plan as it was. Linear axes only: on any other scale, whose
    /// majors follow a ladder of their own, an interval is refused
    /// ([`crate::RuleKind::BreakIntervalScale`]).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub interval_after: Option<f64>,
    /// The minor ticks per major interval of the piece above this cut in
    /// value, on a linear axis (#938): `Some(0)` draws none there. The
    /// lowest piece, which has no cut below, draws the axis' `minor_count`,
    /// and so does a piece whose cut leaves this `None` (the default,
    /// omitted from JSON). Clamped as `minor_count` is; the grid lines
    /// follow the ticks. On a logarithmic axis, whose minors come from the
    /// decade, the count only turns the piece's minors on (above 0) or off,
    /// as `minor_count` does for the lowest piece.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub minor_count_after: Option<usize>,
}

impl AxisBreak {
    pub fn new(from: f64, to: f64) -> Self {
        Self {
            from,
            to,
            interval_after: None,
            minor_count_after: None,
        }
    }

    /// This cut with the tick interval of the piece above it (#831).
    pub fn with_interval_after(mut self, interval: f64) -> Self {
        self.interval_after = Some(interval);
        self
    }

    /// This cut with the minor tick count of the piece above it (#938).
    pub fn with_minor_count_after(mut self, count: usize) -> Self {
        self.minor_count_after = Some(count);
        self
    }
}

/// How a broken axis draws a mark that crosses a gap (#200). Marks aligned
/// with the axes (markers, bars, cells, error bars) look the same in both;
/// lines, fills, contours and arrows differ in slope.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum AxisBreakStyle {
    /// One axis, linear (or logarithmic) within each piece: a line that
    /// crosses a gap is the straight line between its two drawn points,
    /// hidden inside the gap.
    Continuous,
    /// Every piece is an axis of its own, drawn as a panel of its own: a
    /// line that crosses a gap is drawn in each piece at that piece's scale
    /// and clipped at the piece's edge.
    Panels,
}

/// What marks a gap of a broken axis on the axis line.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum BreakMark {
    None,
    /// Two parallel diagonal strokes across the axis line at the gap's edges,
    /// `size` pixels long, `width` wide, in `color` or, when it is `None`
    /// (the default, omitted from JSON), the axis line's colour. The marks
    /// are part of the axis that draws them.
    Slash {
        size: f32,
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        color: Option<Color>,
        width: f32,
    },
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TickVisibility {
    None,
    Outside,
    Inside,
    Both,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct AxisTitleOptions {
    pub text: RichText,
    pub visible: bool,
    pub offset_x: f32,
    pub offset_y: f32,
    /// The title's angle in degrees, clockwise on screen, `-90..=90`
    /// (#819): `0` stands the title upright, `-90` reads it bottom to top.
    /// `None` (the default, omitted from JSON) keeps the side's own angle:
    /// level on an x axis, `-90` on the left and `90` on the right. The
    /// title turns about its centre; its offsets keep the side's frame, so
    /// a drag moves a turned title as it moves an untouched one. Drawn on a
    /// rectangular chart's own axes; the colourbar's title keeps its side's
    /// angle.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub angle_degrees: Option<f32>,
}

impl AxisTitleOptions {
    /// The documented default, built without the `helpers` feature: the
    /// value `AxisTitleOptions::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::axis_title_options()
    }

    /// Sets [`Self::text`], for chained construction.
    pub fn with_text(mut self, text: RichText) -> Self {
        self.text = text;
        self
    }

    /// Sets [`Self::visible`], for chained construction.
    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// Sets [`Self::angle_degrees`], for chained construction.
    pub fn with_angle_degrees(mut self, angle_degrees: Option<f32>) -> Self {
        self.angle_degrees = angle_degrees;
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
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct LabelStyle {
    pub visible: bool,
    pub color: Color,
    pub font_size: f32,
    pub label_visible: bool,
    pub label_font: String,
    pub label_offset_x: f32,
    pub label_offset_y: f32,
    pub format: LabelFormat,
    pub significant_digits: u8,
    /// Whether this axis' tick labels make way where they collide with the
    /// labels of the axis across them at a corner or with a break mark's
    /// slash (#272). [`LabelClearanceMode::Auto`] (the default, omitted
    /// from JSON) drops a label whose box comes within a small visual gap
    /// of the other box (2 px in total at the default 18 px tick label
    /// font); [`LabelClearanceMode::Keep`] never drops one. A categorical axis never drops a label at a corner
    /// in either mode.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "LabelClearanceMode::is_auto")
    )]
    pub clearance: LabelClearanceMode,
    /// The tick labels' angle in degrees, clockwise on screen, `-90..=90`
    /// (#819). Each turned label meets its tick with the end nearest it:
    /// on an x axis, `-45` reads up toward the tick from the lower left
    /// (the usual look for long category names) and `45` reads down from
    /// it; on a y axis the labels turn about their end at the tick. `None`
    /// or `0` (the default, omitted from JSON when `None`) keeps them
    /// level. The margins hold the turned labels. Drawn on a rectangular
    /// chart and its colourbar only.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub angle_degrees: Option<f32>,
}

impl LabelStyle {
    /// A new chart's x axis tick labels: [`AxisOptions::new_x`]'s
    /// `label_style`. Built without the `helpers` feature.
    pub fn new_x() -> Self {
        crate::defaults::host_axis_options_x().label_style
    }

    /// A new chart's y axis tick labels: [`AxisOptions::new_y`]'s
    /// `label_style`. Built without the `helpers` feature.
    pub fn new_y() -> Self {
        crate::defaults::host_axis_options_y().label_style
    }

    /// Sets [`Self::visible`], for chained construction.
    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::font_size`], for chained construction.
    pub fn with_font_size(mut self, font_size: f32) -> Self {
        self.font_size = font_size;
        self
    }

    /// Sets [`Self::label_visible`], for chained construction.
    pub fn with_label_visible(mut self, label_visible: bool) -> Self {
        self.label_visible = label_visible;
        self
    }

    /// Sets [`Self::label_font`], for chained construction.
    pub fn with_label_font(mut self, label_font: String) -> Self {
        self.label_font = label_font;
        self
    }

    /// Sets [`Self::angle_degrees`], for chained construction.
    pub fn with_angle_degrees(mut self, angle_degrees: Option<f32>) -> Self {
        self.angle_degrees = angle_degrees;
        self
    }

    /// Sets [`Self::label_offset_x`], for chained construction.
    pub fn with_label_offset_x(mut self, label_offset_x: f32) -> Self {
        self.label_offset_x = label_offset_x;
        self
    }

    /// Sets [`Self::label_offset_y`], for chained construction.
    pub fn with_label_offset_y(mut self, label_offset_y: f32) -> Self {
        self.label_offset_y = label_offset_y;
        self
    }

    /// Sets [`Self::format`], for chained construction.
    pub fn with_format(mut self, format: LabelFormat) -> Self {
        self.format = format;
        self
    }

    /// Sets [`Self::significant_digits`], for chained construction.
    pub fn with_significant_digits(mut self, significant_digits: u8) -> Self {
        self.significant_digits = significant_digits;
        self
    }

    /// Sets [`Self::clearance`], for chained construction.
    pub fn with_clearance(mut self, clearance: LabelClearanceMode) -> Self {
        self.clearance = clearance;
        self
    }
}

/// How an axis' tick labels make way where they collide with the labels of
/// the axis across them or with a break mark ([`LabelStyle::clearance`],
/// #272).
///
/// Where two axes meet, one of them yields: a y axis to the x axis, an x
/// axis only to a categorical y axis
/// (`crate::chrome::yields_corner`). The yielding axis' setting decides:
/// `Auto` drops its labels whose box overlaps the other axis' label
/// nearest the corner, `Keep` drops none.
///
/// Two boxes overlap here when they come within a small visual gap of each
/// other, closer than it both across and along the screen: 2 px in total
/// between two labels in the default 18 px tick label font, each box's half
/// read as that share of its own font, so the gap between a label in an
/// `a` px font and one in a `b` px font is `(a + b) / 18` px and it scales
/// with the display or export scale. Boxes 1 px apart at 18 px overlap;
/// boxes the gap apart or more do not, so labels that look separate stay.
/// The other axis' setting does not matter there. A break mark is the axis' own, so its own setting
/// decides there too. Which labels go is decided at rest (a drag moves the
/// kept set as one), the same at every export scale, and never leaves an
/// axis with fewer than two labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum LabelClearanceMode {
    /// Drop a label whose box comes within the visual gap (2 px in total
    /// at the default 18 px tick label font) of the corner label of the
    /// axis it yields to or of a break mark's slash. Labels the gap apart
    /// or more stay.
    #[default]
    Auto,
    /// Never drop a label for a corner or a break mark.
    Keep,
}

impl LabelClearanceMode {
    /// `true` for the default, `Auto`. Used to keep it out of serialized
    /// JSON.
    #[cfg(feature = "serde")]
    fn is_auto(&self) -> bool {
        *self == LabelClearanceMode::Auto
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct AxisOptions {
    pub scale: AxisScale,
    pub min: f64,
    pub max: f64,
    pub major_spacing: f64,
    pub minor_count: usize,
    pub inverted: bool,
    pub label_style: LabelStyle,
    pub tick: TickVisibility,
    pub title_option: AxisTitleOptions,
    /// Outer margin past the axis title band. Always counted, regardless of title visibility.
    pub out_margin: f32,

    /// Detached-axis offset: shifts the axis line + ticks + tick labels
    /// perpendicular to the axis (Δx for y-axes, Δy for x-axes) away from the
    /// data-area edge they normally sit on. Margin-noncontributing visual
    /// offset — the data area, grid, and data transform are unaffected, so
    /// tick positions along the axis stay aligned with the data.
    pub line_offset: f32,

    // Axis line appearance. Tick marks reuse these (color / width / style).
    pub line_visible: bool,
    pub line_color: Color,
    pub line_width: f32,
    pub line_style: LineStylePreset,

    // Tick mark lengths. `margins()` uses `major_tick_length`.
    pub major_tick_length: f32,
    pub minor_tick_length: f32,

    /// The categories of a categorical axis, in axis order; `None` (the
    /// default) is a numeric axis.
    ///
    /// A categorical axis with `n` categories maps the data range
    /// `[-0.5, n - 0.5]`: category `i` sits at `i`, with a major tick at every
    /// integer and no minor ticks, and its tick label is `categories[i].label`
    /// in the axis' `label_style` (font, colour, offsets and visibility),
    /// thinned to every 2nd, 5th, 10th... label when neighbours crowd, like
    /// numeric labels. The grid draws its major lines at the category
    /// positions when that axis' major grid is on.
    ///
    /// On a categorical axis `min`, `max`, `major_spacing` and `minor_count`
    /// are ignored (they keep their values and their numeric meaning for when
    /// `categories` is removed again), `label_style.format` and
    /// `label_style.significant_digits` are ignored, the `auto_fit_*` family
    /// leaves the axis unchanged, the helpers that move a view set its
    /// [`AxisOptions::category_window`] (#205), and the renderer rejects a logarithmic `scale` and
    /// lists outside [`AxisOptions::validate_categories`]' limits. `inverted`
    /// flips the walk: the first category sits at the far end, and the ticks,
    /// labels, grid, data and picks follow the same `axis_fraction`. A polar chart's angle and radius axes and the colourbar axis
    /// cannot be categorical yet.
    ///
    /// The list is shared storage (#442): cloning a document, scaling it for
    /// display or placing it for a pick shares the one list instead of
    /// copying every category, and the renderer tells an unchanged list by
    /// its allocation (`Arc::ptr_eq`). Build it from a `Vec` with `.into()`
    /// or `collect()` it; edit one category through `Arc::make_mut`, which
    /// copies the list only while another document still shares it.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub categories: Option<std::sync::Arc<[Category]>>,

    /// The slots a categorical axis shows (#205): `[from, to]` in category
    /// coordinates, where category `i` is centred at `i` and its slot runs
    /// `i - 0.5..i + 0.5`. `None` (the default, omitted from JSON) shows
    /// every slot, `-0.5..n - 0.5`. Ignored on a numeric axis, where `min` /
    /// `max` are the range. The helpers that move a view
    /// (`Chart::set_x_range`, a view state, zoom and pan) set it; the
    /// `auto_fit_*` family leaves it. Ticks, labels, grid, data, picks and
    /// annotations follow it through [`AxisOptions::data_range`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub category_window: Option<[f64; 2]>,

    /// The drawing order of a categorical axis' categories (#648): slot `s`
    /// draws category `category_order[s]`, so a dendrogram's leaf order or a
    /// sort by frequency is a configuration edit and re-uploads no column.
    /// It names every category exactly once. Data, picks and the tick labels
    /// follow it; `category_window` counts slots. Only tile matrix and
    /// category bar series (#647) are drawn on an axis with an order, and
    /// a tree whose leaf axis it is: leaf `r` stands in slot `r`, so the
    /// tree has one leaf per category. It has no category groups. Docked tracks share it through their
    /// link, and the renderer keeps one GPU table per order.
    /// `None` (the default, omitted from JSON) draws category `i` in slot
    /// `i`. Shared storage, like `categories`.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub category_order: Option<std::sync::Arc<[u32]>>,

    /// Group headers over runs of this axis' categories (#203). Drawn on a
    /// categorical `bottom_x` or `top_x`; refused on a numeric axis and on
    /// the y axes. `None` (omitted from JSON) draws none.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub category_groups: Option<CategoryGroups>,

    /// Where this axis' line crosses the perpendicular axis, as a value of
    /// that axis: `Some(0.0)` on `bottom_x` draws the bottom axis line at
    /// `left_y = 0`, the zero line of a bar chart with negative values, and
    /// on `left_y` it draws the left line at `bottom_x = 0`. `None` (the
    /// default) keeps the line on the plot edge. A value outside the
    /// perpendicular axis' range puts the line on the nearer edge, and the
    /// line keeps its half-pixel snap. The ticks, tick labels and axis
    /// title stay at the edge unless [`Self::tick_place`],
    /// [`Self::label_place`] and [`Self::title_place`] move them to the
    /// line (#797). A polar chart ignores it; the renderer rejects a value
    /// that is not finite.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub cross_at: Option<f64>,

    /// Which major ticks the axis draws when it is logarithmic (#42).
    /// `Decades` (the default, omitted from JSON) walks every
    /// `major_spacing`-th decade; `Adaptive` chooses decades, the 1-2-5
    /// ladder or the 1..9 ladder from the range and ignores `major_spacing`
    /// ([`crate::tick::log_ladder`]). The minors are the multiples 2 to 9
    /// that are not majors. A linear or categorical axis ignores it; the
    /// range helpers and a view state leave it as it is, so a zoom re-plans
    /// the ticks from the new range.
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::defaults::log_tick_policy",
            skip_serializing_if = "LogTickPolicy::is_decades"
        )
    )]
    pub log_ticks: LogTickPolicy,

    /// The base of a logarithmic axis' ticks and power labels (#820):
    /// majors at whole powers of the base (every `major_spacing`-th power
    /// under [`LogTickPolicy::Decades`], a step from the range under
    /// [`LogTickPolicy::Adaptive`]), no minor ticks for base 2 and e, and
    /// `Power` labels written `2³` or `e²`. [`LogBase::Ten`] (the default,
    /// omitted from JSON) is every axis before the option. A linear axis
    /// ignores it.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "LogBase::is_ten")
    )]
    pub log_base: LogBase,

    /// Ranges cut out of a value axis (#200). `None` (the default, omitted
    /// from JSON) draws the whole range. Allowed on `bottom_x`, `left_y` and
    /// an overlay's `y_axis` of a rectangular chart; a categorical axis,
    /// polar, ternary and 3D charts and streamed series refuse it.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub breaks: Option<AxisBreaks>,

    /// The unit the axis prints its values in (#273): a tick label reads
    /// `shown = scale * value + offset`, so raw counts can read as volts or
    /// kelvin as degrees Celsius without the host converting the data.
    /// `None` (the default, omitted from JSON) prints the data values.
    ///
    /// Only what the axis prints changes. `min`, `max`, the data, `breaks`,
    /// `cross_at`, annotations and picks stay in data units. The ticks are
    /// planned in shown units over the shown range, so the labels are round
    /// numbers after the conversion, and `major_spacing` is read in shown
    /// units ([`AxisOptions::shown_range`], [`crate::tick::major_ticks`]);
    /// each tick sits at `value = (shown - offset) / scale`. The range
    /// helpers (`Chart::set_x_range`, the `auto_fit_*` family, a view state)
    /// choose the spacing for the shown range. A linked subplot axis takes
    /// its target's unit with its spacing.
    ///
    /// `scale` is finite and non-zero (a negative one prints values that
    /// decrease along the axis) and `offset` finite. A logarithmic axis
    /// takes `offset == 0` and `scale > 0`, and its ticks are decades of the
    /// shown value. A probability axis, a categorical axis and an axis
    /// with `LabelFormat::Timestamp` labels refuse a unit
    /// ([`AxisOptions::validate_unit`]).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub unit: Option<AxisUnit>,

    /// Bands across the plot behind alternate categories (#357), a
    /// timeline's or a table's row striping. Drawn on a categorical
    /// `bottom_x` or `left_y` of a rectangular chart, under the grid and the
    /// data; any other axis draws none. `None` (the default, omitted from
    /// JSON) draws no bands. Reads the categories only: every category
    /// draws, with no count limit.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub category_bands: Option<CategoryBands>,

    /// The segment table of a genomic coordinate axis (#645): named
    /// segments (chromosomes, contigs) laid end to end, each series naming
    /// a row's segment in its segment column
    /// ([`crate::data_config::SeriesConfig::x_segment_column`]) and its
    /// position in base pairs in its value column. `min` and `max` are
    /// values of the drawn genome coordinate ([`crate::genomic`]). `None`
    /// (the default, omitted from JSON) is an ordinary axis.
    ///
    /// Over two or more segments the axis ticks their boundaries and names
    /// each at its midpoint. When its range overlaps one drawn segment only
    /// (#665) it ticks positions in that segment at nice steps, labelled in
    /// Mb, kb or bp, the first led by the segment's name (`chr7:55.10 Mb`);
    /// `major_spacing` is not read.
    ///
    /// Taken by `bottom_x` and `left_y` of a rectangular chart and by the
    /// angle axis (`bottom_x`) of a polar one, on a linear scale, with no
    /// categories, breaks or unit; streamed series refuse it.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub genomic: Option<crate::genomic::GenomicAxis>,

    /// Ticks at chosen values (#772), on top of the ticks the axis walks:
    /// a cutoff, an EC50, a control's place on a log dose axis. An extra
    /// tick at the value of a walked tick replaces it, so an extra tick
    /// with an empty text hides one label. Empty (the default, omitted from
    /// JSON) adds none. See [`ExtraTick`] for what each entry draws and
    /// [`AxisOptions::validate_extra_ticks`] for the axes that take them.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub extra_ticks: Vec<ExtraTick>,

    /// Where the ticks stand when [`Self::cross_at`] moves the line (#797):
    /// at the plot edge (the default, omitted from JSON) or on the line,
    /// their [`TickVisibility`] read from it. Without `cross_at`, or on a
    /// polar, ternary or 3D chart, the axis stands at its edge and this
    /// changes nothing.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "AxisPlace::is_edge")
    )]
    pub tick_place: AxisPlace,
    /// Where the tick labels stand when [`Self::cross_at`] moves the line
    /// (#797): at the plot edge (the default, omitted from JSON) or on the
    /// line's outer side, as far from it as from the edge. On the line a
    /// label the other axis' moved line runs through is left out (see
    /// [`Self::crossing_label`]), and where both axes' labels meet the
    /// labels of a y axis yield as they do at a corner. The margins still
    /// hold the edge band, so the data area does not move.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "AxisPlace::is_edge")
    )]
    pub label_place: AxisPlace,
    /// Where the title stands when [`Self::cross_at`] moves the line
    /// (#797): in the margin band (the default, omitted from JSON) or at
    /// the line's far end. Its offsets and drag apply either way.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "AxisTitlePlace::is_edge")
    )]
    pub title_place: AxisTitlePlace,
    /// With [`Self::label_place`] `Line`: the label where the other axis'
    /// moved line crosses this axis, left out (the default, omitted from
    /// JSON) or kept beside the crossing (#797).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "CrossingLabel::is_omit")
    )]
    pub crossing_label: CrossingLabel,
}

/// A tick at a chosen value of an axis ([`AxisOptions::extra_ticks`],
/// #772).
///
/// It is a major tick: it draws its mark, its label and its grid line as a
/// walked tick does, each of them switchable. Its label is always kept: a
/// walked label that crowds it is left out instead. Two extra ticks that
/// crowd each other both stay. An extra tick outside the axis range,
/// inside a cut of a broken axis or, on a logarithmic axis, at a value
/// that is not positive is not drawn.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct ExtraTick {
    /// The tick's place on the axis, in data units; finite.
    pub value: f64,
    /// The label's own text. `None` (the default, omitted from JSON)
    /// prints the value as a walked tick would, in the axis' format and
    /// unit; an empty text draws no label.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub text: Option<crate::text::RichText>,
    /// Draw the tick mark (`true` by default, omitted from JSON).
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::config::axis_options::yes",
            skip_serializing_if = "is_yes"
        )
    )]
    pub mark: bool,
    /// Draw a major grid line at the value where the axis' major grid is
    /// on (`true` by default, omitted from JSON).
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::config::axis_options::yes",
            skip_serializing_if = "is_yes"
        )
    )]
    pub grid: bool,
}

#[cfg(feature = "serde")]
pub(crate) fn yes() -> bool {
    true
}

#[cfg(feature = "serde")]
fn is_yes(value: &bool) -> bool {
    *value
}

impl ExtraTick {
    /// A tick at `value` that prints the value, with its mark and grid
    /// line.
    pub fn new(value: f64) -> Self {
        Self {
            value,
            text: None,
            mark: true,
            grid: true,
        }
    }

    /// Sets [`Self::text`], for chained construction.
    pub fn with_text(mut self, text: Option<crate::text::RichText>) -> Self {
        self.text = text;
        self
    }

    /// Sets [`Self::mark`], for chained construction.
    pub fn with_mark(mut self, mark: bool) -> Self {
        self.mark = mark;
        self
    }

    /// Sets [`Self::grid`], for chained construction.
    pub fn with_grid(mut self, grid: bool) -> Self {
        self.grid = grid;
        self
    }

    /// Whether the label draws nothing: an empty own text.
    pub fn hides_label(&self) -> bool {
        self.text
            .as_ref()
            .is_some_and(|text| text.segments.is_empty())
    }
}

impl AxisOptions {
    /// A new chart's x axis (`bottom_x`, `top_x`): the axis line, inside
    /// ticks, labels and title on, the tick labels in the
    /// [`LabelFormat::Auto`](crate::format::LabelFormat::Auto) format and a
    /// `0..1` placeholder range. Built without the `helpers` feature; the
    /// same value as `default::default_axis_options_x()`.
    pub fn new_x() -> Self {
        crate::defaults::host_axis_options_x()
    }

    /// A new chart's y axis (`left_y`, `right_y`), as [`AxisOptions::new_x`]
    /// is for x; the same value as `default::default_axis_options_y()`.
    pub fn new_y() -> Self {
        crate::defaults::host_axis_options_y()
    }

    /// Sets [`Self::scale`], for chained construction.
    pub fn with_scale(mut self, scale: AxisScale) -> Self {
        self.scale = scale;
        self
    }

    /// Sets [`Self::min`], for chained construction.
    pub fn with_min(mut self, min: f64) -> Self {
        self.min = min;
        self
    }

    /// Sets [`Self::max`], for chained construction.
    pub fn with_max(mut self, max: f64) -> Self {
        self.max = max;
        self
    }

    /// Sets [`Self::major_spacing`], for chained construction.
    pub fn with_major_spacing(mut self, major_spacing: f64) -> Self {
        self.major_spacing = major_spacing;
        self
    }

    /// Sets [`Self::minor_count`], for chained construction.
    pub fn with_minor_count(mut self, minor_count: usize) -> Self {
        self.minor_count = minor_count;
        self
    }

    /// Sets [`Self::inverted`], for chained construction.
    pub fn with_inverted(mut self, inverted: bool) -> Self {
        self.inverted = inverted;
        self
    }

    /// Sets [`Self::label_style`], for chained construction.
    pub fn with_label_style(mut self, label_style: LabelStyle) -> Self {
        self.label_style = label_style;
        self
    }

    /// Sets [`Self::tick`], for chained construction.
    pub fn with_tick(mut self, tick: TickVisibility) -> Self {
        self.tick = tick;
        self
    }

    /// Sets [`Self::title_option`], for chained construction.
    pub fn with_title_option(mut self, title_option: AxisTitleOptions) -> Self {
        self.title_option = title_option;
        self
    }

    /// Sets [`Self::out_margin`], for chained construction.
    pub fn with_out_margin(mut self, out_margin: f32) -> Self {
        self.out_margin = out_margin;
        self
    }

    /// Sets [`Self::line_offset`], for chained construction.
    pub fn with_line_offset(mut self, line_offset: f32) -> Self {
        self.line_offset = line_offset;
        self
    }

    /// Sets [`Self::line_visible`], for chained construction.
    pub fn with_line_visible(mut self, line_visible: bool) -> Self {
        self.line_visible = line_visible;
        self
    }

    /// Sets [`Self::line_color`], for chained construction.
    pub fn with_line_color(mut self, line_color: Color) -> Self {
        self.line_color = line_color;
        self
    }

    /// Sets [`Self::line_width`], for chained construction.
    pub fn with_line_width(mut self, line_width: f32) -> Self {
        self.line_width = line_width;
        self
    }

    /// Sets [`Self::line_style`], for chained construction.
    pub fn with_line_style(mut self, line_style: LineStylePreset) -> Self {
        self.line_style = line_style;
        self
    }

    /// Sets [`Self::major_tick_length`], for chained construction.
    pub fn with_major_tick_length(mut self, major_tick_length: f32) -> Self {
        self.major_tick_length = major_tick_length;
        self
    }

    /// Sets [`Self::minor_tick_length`], for chained construction.
    pub fn with_minor_tick_length(mut self, minor_tick_length: f32) -> Self {
        self.minor_tick_length = minor_tick_length;
        self
    }

    /// Sets [`Self::categories`], for chained construction.
    pub fn with_categories(mut self, categories: Option<std::sync::Arc<[Category]>>) -> Self {
        self.categories = categories;
        self
    }

    /// Sets [`Self::category_window`], for chained construction.
    pub fn with_category_window(mut self, category_window: Option<[f64; 2]>) -> Self {
        self.category_window = category_window;
        self
    }

    /// Sets [`Self::category_order`], for chained construction.
    pub fn with_category_order(mut self, order: Option<std::sync::Arc<[u32]>>) -> Self {
        self.category_order = order;
        self
    }

    /// The category drawn in slot `slot`: `category_order[slot]`, or `slot`
    /// without an order.
    pub fn category_in_slot(&self, slot: usize) -> usize {
        match &self.category_order {
            Some(order) => order.get(slot).map_or(slot, |&c| c as usize),
            None => slot,
        }
    }

    /// Sets [`Self::category_groups`], for chained construction.
    pub fn with_category_groups(mut self, category_groups: Option<CategoryGroups>) -> Self {
        self.category_groups = category_groups;
        self
    }

    /// Sets [`Self::cross_at`], for chained construction.
    pub fn with_cross_at(mut self, cross_at: Option<f64>) -> Self {
        self.cross_at = cross_at;
        self
    }

    /// Sets [`Self::tick_place`], for chained construction.
    pub fn with_tick_place(mut self, tick_place: AxisPlace) -> Self {
        self.tick_place = tick_place;
        self
    }

    /// Sets [`Self::label_place`], for chained construction.
    pub fn with_label_place(mut self, label_place: AxisPlace) -> Self {
        self.label_place = label_place;
        self
    }

    /// Sets [`Self::title_place`], for chained construction.
    pub fn with_title_place(mut self, title_place: AxisTitlePlace) -> Self {
        self.title_place = title_place;
        self
    }

    /// Sets [`Self::crossing_label`], for chained construction.
    pub fn with_crossing_label(mut self, crossing_label: CrossingLabel) -> Self {
        self.crossing_label = crossing_label;
        self
    }

    /// Sets [`Self::log_base`], for chained construction (#820).
    pub fn with_log_base(mut self, log_base: LogBase) -> Self {
        self.log_base = log_base;
        self
    }

    /// Sets [`Self::log_ticks`], for chained construction.
    pub fn with_log_ticks(mut self, log_ticks: LogTickPolicy) -> Self {
        self.log_ticks = log_ticks;
        self
    }

    /// Sets [`Self::breaks`], for chained construction.
    pub fn with_breaks(mut self, breaks: Option<AxisBreaks>) -> Self {
        self.breaks = breaks;
        self
    }

    /// Sets [`Self::unit`], for chained construction.
    pub fn with_unit(mut self, unit: Option<AxisUnit>) -> Self {
        self.unit = unit;
        self
    }

    /// Sets [`Self::category_bands`], for chained construction.
    pub fn with_category_bands(mut self, category_bands: Option<CategoryBands>) -> Self {
        self.category_bands = category_bands;
        self
    }

    /// Sets [`Self::genomic`], for chained construction.
    pub fn with_genomic(mut self, genomic: Option<crate::genomic::GenomicAxis>) -> Self {
        self.genomic = genomic;
        self
    }
}

/// The bands of [`AxisOptions::category_bands`]: a fill across the plot
/// over the slot of each category `every` picks, one category wide.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct CategoryBands {
    /// The band colour, every channel in `0..=1`; a translucent fill tints
    /// the plot background.
    pub fill: crate::color::Color,
    /// Which categories carry a band.
    pub every: CategoryBandEvery,
}

impl CategoryBands {
    /// Bands of `fill` behind every other category.
    pub fn new(fill: crate::color::Color) -> Self {
        Self {
            fill,
            every: CategoryBandEvery::Alternate,
        }
    }

    /// Sets [`Self::fill`], for chained construction.
    pub fn with_fill(mut self, fill: crate::color::Color) -> Self {
        self.fill = fill;
        self
    }

    /// Sets [`Self::every`], for chained construction.
    pub fn with_every(mut self, every: CategoryBandEvery) -> Self {
        self.every = every;
        self
    }
}

/// Which categories [`CategoryBands`] fill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum CategoryBandEvery {
    /// Every other category, starting at the second (indices 1, 3, 5, …
    /// of the axis' categories): the first row stays clear.
    Alternate,
}

impl CategoryBandEvery {
    /// Whether the category at `index` (its place in the axis'
    /// categories) carries a band.
    pub fn fills(self, index: usize) -> bool {
        match self {
            Self::Alternate => index % 2 == 1,
        }
    }
}

/// The affine unit an axis prints its values in ([`AxisOptions::unit`],
/// #273): `shown = scale * value + offset`.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AxisUnit {
    /// Shown units per data unit: finite and non-zero, positive on a
    /// logarithmic axis.
    pub scale: f64,
    /// The shown value of data value 0: finite, 0 on a logarithmic axis.
    pub offset: f64,
}

impl AxisUnit {
    /// The unit that prints `scale * value + offset`.
    pub const fn new(scale: f64, offset: f64) -> Self {
        Self { scale, offset }
    }

    /// The value printed for data value `value`: `scale * value + offset`.
    pub fn shown(&self, value: f64) -> f64 {
        self.scale * value + self.offset
    }

    /// The data value printed as `shown`: `(shown - offset) / scale`.
    pub fn value(&self, shown: f64) -> f64 {
        (shown - self.offset) / self.scale
    }
}

/// One category of a categorical axis ([`AxisOptions::categories`]): a stable
/// `id` that names it in edits and selections, and the `label` its tick
/// shows.
///
/// `crate::categorical::Category` is the same type, re-exported from its
/// earlier home.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct Category {
    pub id: String,
    pub label: String,
    /// The tick label drawn as rich text (scripts, TeX math) in place of
    /// `label`, such as a term symbol `$^3P^o$` (#203); `label` stays the
    /// plain name. `None` (omitted from JSON) draws `label`.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub rich_label: Option<crate::text::RichText>,
    /// This category's own label offset, logical pixels, written by a drag
    /// of [`Element::CategoryLabel`](crate::layout::Element::CategoryLabel)
    /// (#309). On a polar angle axis it is `[along, across]` the category's
    /// spoke, outward and then a quarter turn counter-clockwise on screen,
    /// added after the axis' shared radial offset, so the label keeps its
    /// place relative to the spoke when the chart turns. Straight
    /// categorical axes do not read it. Zero (omitted from JSON) keeps the
    /// label where the axis places it.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "is_zero_offset")
    )]
    pub label_offset: [f32; 2],
}

impl Category {
    /// Sets [`Self::id`], for chained construction.
    pub fn with_id(mut self, id: String) -> Self {
        self.id = id;
        self
    }

    /// Sets [`Self::label`], for chained construction.
    pub fn with_label(mut self, label: String) -> Self {
        self.label = label;
        self
    }

    /// Sets [`Self::rich_label`], for chained construction.
    pub fn with_rich_label(mut self, rich_label: Option<crate::text::RichText>) -> Self {
        self.rich_label = rich_label;
        self
    }

    /// Sets [`Self::label_offset`], for chained construction.
    pub fn with_label_offset(mut self, label_offset: [f32; 2]) -> Self {
        self.label_offset = label_offset;
        self
    }
}

impl Category {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            rich_label: None,
            label_offset: [0.0, 0.0],
        }
    }
}

/// Group headers of a categorical axis (#203): a label centred under (or,
/// on a top axis, over) a run of neighbouring categories, past the tick
/// labels, with an optional bracket spanning the run: "Singlets" over the
/// singlet term columns of an energy-level diagram.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct CategoryGroups {
    /// The groups, in axis order; runs do not overlap. No count limit.
    pub groups: Vec<CategoryGroup>,
    /// The headers' drag offset from their drawn place, logical pixels,
    /// written by a drag of
    /// [`Element::CategoryGroupLabel`](crate::layout::Element::CategoryGroupLabel).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "is_zero_offset")
    )]
    pub offset: [f32; 2],
}

impl CategoryGroups {
    /// A row of `groups`, in place.
    pub fn new(groups: Vec<CategoryGroup>) -> Self {
        Self {
            groups,
            offset: [0.0; 2],
        }
    }

    /// Sets [`Self::groups`], for chained construction.
    pub fn with_groups(mut self, groups: Vec<CategoryGroup>) -> Self {
        self.groups = groups;
        self
    }

    /// Sets [`Self::offset`], for chained construction.
    pub fn with_offset(mut self, offset: [f32; 2]) -> Self {
        self.offset = offset;
        self
    }
}

/// One group header of [`CategoryGroups`].
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct CategoryGroup {
    /// The drawn header.
    pub label: crate::text::RichText,
    /// The id of the run's first category.
    pub first: String,
    /// The id of the run's last category (the first again for a run of
    /// one).
    pub last: String,
    /// Draw a bracket along the run between the tick labels and the header,
    /// in the header's colour.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_not"))]
    pub bracket: bool,
}

impl CategoryGroup {
    /// A group `label` over the categories `first` through `last`, without a
    /// bracket.
    pub fn new(
        label: crate::text::RichText,
        first: impl Into<String>,
        last: impl Into<String>,
    ) -> Self {
        Self {
            label,
            first: first.into(),
            last: last.into(),
            bracket: false,
        }
    }

    /// Sets [`Self::label`], for chained construction.
    pub fn with_label(mut self, label: crate::text::RichText) -> Self {
        self.label = label;
        self
    }

    /// Sets [`Self::first`], for chained construction.
    pub fn with_first(mut self, first: String) -> Self {
        self.first = first;
        self
    }

    /// Sets [`Self::last`], for chained construction.
    pub fn with_last(mut self, last: String) -> Self {
        self.last = last;
        self
    }

    /// Sets [`Self::bracket`], for chained construction.
    pub fn with_bracket(mut self, bracket: bool) -> Self {
        self.bracket = bracket;
        self
    }
}

#[cfg(feature = "serde")]
fn is_not(v: &bool) -> bool {
    !*v
}

#[cfg(feature = "serde")]
fn is_zero_offset(offset: &[f32; 2]) -> bool {
    *offset == [0.0; 2]
}

impl CategoryGroups {
    /// The rules group headers are held to on an axis with `categories`:
    /// every run names categories of the axis, first not after last, the
    /// runs in axis order without overlap, valid rich text headers and a
    /// finite offset within [`crate::data_config::MAX_VALUE_LABEL_OFFSET`].
    pub fn validate(&self, categories: &[Category]) -> Result<(), crate::ConfigError> {
        self.validate_rule(categories)
            .map_err(|kind| crate::ConfigError::chart("category_groups", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self, categories: &[Category]) -> Result<(), crate::RuleKind> {
        let position = |id: &str| categories.iter().position(|c| c.id == id);
        let mut end: Option<usize> = None;
        for group in &self.groups {
            let (Some(first), Some(last)) = (position(&group.first), position(&group.last)) else {
                return Err(crate::RuleKind::CategoryGroupCategories);
            };
            if first > last {
                return Err(crate::RuleKind::CategoryGroupOrder);
            }
            if end.is_some_and(|end| first <= end) {
                return Err(crate::RuleKind::CategoryGroupOverlap);
            }
            end = Some(last);
            group
                .label
                .validate_math()
                .map_err(|error| crate::RuleKind::InvalidMath { error })?;
            if !group.label.within_limits() {
                return Err(crate::RuleKind::CategoryGroupLabel);
            }
        }
        if !self
            .offset
            .iter()
            .all(|v| v.is_finite() && v.abs() <= crate::data_config::MAX_VALUE_LABEL_OFFSET)
        {
            return Err(crate::RuleKind::CategoryGroupOffset);
        }
        Ok(())
    }
}

/// The most characters a category id or label may have.
pub(crate) const MAX_CATEGORY_TEXT_CHARS: usize = 80;

/// Whether `text` is one line of at most [`MAX_CATEGORY_TEXT_CHARS`]
/// characters.
fn category_text_ok(text: &str) -> bool {
    text.chars().count() <= MAX_CATEGORY_TEXT_CHARS && !text.chars().any(char::is_control)
}

impl AxisOptions {
    /// The number of categories of a categorical axis, `None` for a numeric
    /// one.
    pub fn category_count(&self) -> Option<usize> {
        self.categories.as_deref().map(<[Category]>::len)
    }

    /// The range the axis maps: its [`Self::category_window`] on a
    /// categorical axis with `n` categories, `[-0.5, n - 0.5]` without one,
    /// and `min..max` on a numeric one.
    pub fn data_range(&self) -> (f64, f64) {
        match self.category_count() {
            Some(n) => match self.category_window {
                Some([from, to]) => (from, to),
                None => (-0.5, n as f64 - 0.5),
            },
            None => (self.min, self.max),
        }
    }

    /// Why the axis does not print in its [`Self::unit`], or `None` when it
    /// does or has none (#273). The one decision behind both
    /// [`Self::validate_unit`] and [`Self::effective_unit`], so the tick
    /// walk never uses a unit validation refuses.
    pub fn unit_rejection(&self) -> Option<crate::RuleKind> {
        let unit = self.unit?;
        if self.categories.is_some() {
            return Some(crate::RuleKind::AxisUnitCategorical);
        }
        if matches!(self.scale, AxisScale::Probability(_)) {
            return Some(crate::RuleKind::AxisUnitProbability);
        }
        if matches!(self.scale, AxisScale::WebMercator) {
            return Some(crate::RuleKind::AxisUnitWebMercator);
        }
        if matches!(self.label_style.format, LabelFormat::Timestamp(_)) {
            return Some(crate::RuleKind::AxisUnitTimestamp);
        }
        if !unit.scale.is_finite() || unit.scale == 0.0 {
            return Some(crate::RuleKind::AxisUnitScale);
        }
        if !unit.offset.is_finite() {
            return Some(crate::RuleKind::AxisUnitOffset);
        }
        if matches!(self.scale, AxisScale::Logarithmic) && (unit.offset != 0.0 || unit.scale < 0.0)
        {
            return Some(crate::RuleKind::AxisUnitLog);
        }
        None
    }

    /// The rules [`Self::unit`] is held to (#273); an axis without a unit
    /// always passes. A finite, non-zero scale and a finite offset; on a
    /// logarithmic axis offset 0 and a positive scale; and no unit on a
    /// categorical axis, a probability axis or an axis with timestamp
    /// labels.
    pub fn validate_unit(&self) -> Result<(), crate::ConfigError> {
        self.validate_unit_rule()
            .map_err(|kind| crate::ConfigError::chart("unit", kind))
    }

    /// The rule behind [`Self::validate_unit`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_unit_rule(&self) -> Result<(), crate::RuleKind> {
        self.unit_rejection().map_or(Ok(()), Err)
    }

    /// The unit the axis prints in: [`Self::unit`] when it passes
    /// [`Self::validate_unit`], otherwise `None` (the data values are
    /// printed).
    pub fn effective_unit(&self) -> Option<AxisUnit> {
        self.unit.filter(|_| self.unit_rejection().is_none())
    }

    /// The value the axis prints for data value `value`
    /// ([`Self::effective_unit`]); `value` itself without a unit.
    pub fn shown_value(&self, value: f64) -> f64 {
        match self.effective_unit() {
            Some(unit) => unit.shown(value),
            None => value,
        }
    }

    /// The shown values of the data interval `a..b`, low then high: the
    /// interval the tick plan walks (#273). `(a, b)` as given without a
    /// unit.
    pub fn shown_interval(&self, a: f64, b: f64) -> (f64, f64) {
        match self.effective_unit() {
            Some(unit) => {
                let (p, q) = (unit.shown(a), unit.shown(b));
                if p <= q { (p, q) } else { (q, p) }
            }
            None => (a, b),
        }
    }

    /// The data values of the shown interval `a..b`, low then high: the
    /// inverse of [`Self::shown_interval`].
    pub fn data_interval(&self, a: f64, b: f64) -> (f64, f64) {
        match self.effective_unit() {
            Some(unit) => {
                let (p, q) = (unit.value(a), unit.value(b));
                if p <= q { (p, q) } else { (q, p) }
            }
            None => (a, b),
        }
    }

    /// The axis range `min..max` in shown units, low then high
    /// ([`Self::shown_interval`]): `(min, max)` without a unit.
    pub fn shown_range(&self) -> (f64, f64) {
        self.shown_interval(self.min, self.max)
    }

    /// The rules [`Self::extra_ticks`] is held to (#772); an axis without
    /// extra ticks always passes. A linear or logarithmic value axis
    /// (not categorical, genomic, probability, Web Mercator or with timestamp
    /// labels), each value finite and each own text within
    /// [`crate::text::RichText::within_limits`]. The chart adds that the
    /// colourbar and the axes of a polar, ternary, 3D or parallel chart take
    /// none. The list has no length limit.
    pub fn validate_extra_ticks(&self) -> Result<(), crate::ConfigError> {
        self.validate_extra_ticks_rule()
            .map_err(|kind| crate::ConfigError::chart("extra_ticks", kind))
    }

    /// The rule behind [`Self::validate_extra_ticks`], as a bare
    /// [`crate::RuleKind`].
    pub(crate) fn validate_extra_ticks_rule(&self) -> Result<(), crate::RuleKind> {
        if self.extra_ticks.is_empty() {
            return Ok(());
        }
        // A genomic axis (#645) labels its segments, not values.
        if self.categories.is_some()
            || self.genomic.is_some()
            || !matches!(self.scale, AxisScale::Linear | AxisScale::Logarithmic)
            || matches!(
                self.label_style.format,
                crate::format::LabelFormat::Timestamp(_)
            )
        {
            return Err(crate::RuleKind::ExtraTicksAxis);
        }
        for tick in &self.extra_ticks {
            if !tick.value.is_finite() {
                return Err(crate::RuleKind::ExtraTickValue);
            }
            if tick.text.as_ref().is_some_and(|text| !text.within_limits()) {
                return Err(crate::RuleKind::ExtraTickText);
            }
        }
        Ok(())
    }

    /// The rules [`Self::breaks`] is held to (#200); an axis without breaks
    /// always passes. At most [`MAX_AXIS_BREAKS`] finite ranges with
    /// `from < to`, sorted and not touching, positive on a logarithmic
    /// axis; a gap in `0..=`[`MAX_AXIS_BREAK_GAP_PX`] px; a mark of finite size in
    /// `0..=64` px and width in `0..=16` px with a colour in range; and a
    /// numeric axis, since a categorical axis has no range to cut.
    pub fn validate_breaks(&self) -> Result<(), crate::ConfigError> {
        self.validate_breaks_rule()
            .map_err(|kind| crate::ConfigError::chart("breaks", kind))
    }

    /// The rule behind [`Self::validate_breaks`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_breaks_rule(&self) -> Result<(), crate::RuleKind> {
        let Some(breaks) = &self.breaks else {
            return Ok(());
        };
        if self.categories.is_some() {
            return Err(crate::RuleKind::BreakCategorical);
        }
        if breaks.ranges.len() > MAX_AXIS_BREAKS {
            return Err(crate::RuleKind::BreakCount);
        }
        let log = matches!(self.scale, AxisScale::Logarithmic);
        let probability = matches!(self.scale, AxisScale::Probability(_));
        let mut last = f64::NEG_INFINITY;
        for cut in &breaks.ranges {
            if !cut.from.is_finite() || !cut.to.is_finite() || cut.from >= cut.to {
                return Err(crate::RuleKind::BreakRange);
            }
            if log && cut.from <= 0.0 {
                return Err(crate::RuleKind::BreakLogRange);
            }
            if probability && !(cut.from > 0.0 && cut.to < 1.0) {
                return Err(crate::RuleKind::BreakProbabilityRange);
            }
            // A cut on a Web Mercator axis (#699) lies in the square world.
            if matches!(self.scale, AxisScale::WebMercator)
                && !(cut.from >= -AxisScale::MERCATOR_MAX_LATITUDE
                    && cut.to <= AxisScale::MERCATOR_MAX_LATITUDE)
            {
                return Err(crate::RuleKind::WebMercatorAxisBounds);
            }
            // A piece's major interval (#831) is a step of a linear grid;
            // logarithmic, probability and Web Mercator majors follow their
            // own ladders and would ignore it (#938).
            if cut.interval_after.is_some() && self.scale != AxisScale::Linear {
                return Err(crate::RuleKind::BreakIntervalScale);
            }
            if cut.from <= last {
                return Err(crate::RuleKind::BreakOrder);
            }
            last = cut.to;
        }
        if !(0.0..=MAX_AXIS_BREAK_GAP_PX).contains(&breaks.gap_px) {
            return Err(crate::RuleKind::BreakGap);
        }
        if !breaks.sizing.is_by_value() && breaks.style == AxisBreakStyle::Panels {
            return Err(crate::RuleKind::BreakSizing);
        }
        if let PieceSizing::Weights(weights) = &breaks.sizing {
            if weights.len() != breaks.ranges.len() + 1 {
                return Err(crate::RuleKind::BreakWeightCount);
            }
            if !weights.iter().all(|w| w.is_finite() && *w > 0.0) {
                return Err(crate::RuleKind::BreakWeights);
            }
        }
        if let BreakMark::Slash { size, color, width } = &breaks.mark {
            let channels = color.map_or([0.0; 4], |c| [c.r, c.g, c.b, c.a]);
            if !(0.0..=64.0).contains(size)
                || !(0.0..=16.0).contains(width)
                || !channels.iter().all(|c| (0.0..=1.0).contains(c))
            {
                return Err(crate::RuleKind::BreakMark);
            }
        }
        Ok(())
    }

    /// The rules a categorical axis is held to; a numeric axis always passes.
    /// At least one category, with no upper count, ids non-empty and
    /// unique, ids and labels single-line and at most
    /// `MAX_CATEGORY_TEXT_CHARS` characters, and a linear scale. An
    /// inverted categorical axis is valid.
    pub fn validate_categories(&self) -> Result<(), crate::ConfigError> {
        self.validate_categories_rule()
            .map_err(|kind| crate::ConfigError::chart("categories", kind))
    }

    /// The rule behind [`Self::validate_categories`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_categories_rule(&self) -> Result<(), crate::RuleKind> {
        let Some(categories) = &self.categories else {
            // An order needs categories to order (#648).
            if self.category_order.is_some() {
                return Err(crate::RuleKind::CategoryOrderLength);
            }
            return Ok(());
        };
        if categories.is_empty() {
            return Err(crate::RuleKind::CategoriesEmpty);
        }
        // The ids seen so far, borrowed (#450): a repeated id is found in
        // one pass, at the same category the pairwise check finds it.
        let mut seen: std::collections::HashSet<&str> =
            std::collections::HashSet::with_capacity(categories.len());
        for category in categories.iter() {
            if category.id.is_empty()
                || !category_text_ok(&category.id)
                || !seen.insert(category.id.as_str())
            {
                return Err(crate::RuleKind::CategoryIds);
            }
            if !category_text_ok(&category.label) {
                return Err(crate::RuleKind::CategoryLabels);
            }
            if let Some(rich) = &category.rich_label {
                rich.validate_math()
                    .map_err(|error| crate::RuleKind::InvalidMath { error })?;
                if !rich.within_limits() {
                    return Err(crate::RuleKind::CategoryRichLabel);
                }
            }
        }
        if let Some(order) = &self.category_order {
            if order.len() != categories.len() {
                return Err(crate::RuleKind::CategoryOrderLength);
            }
            // Each category once: a transient mark per category (rule 3,
            // dropped on return).
            let mut seen = vec![false; categories.len()];
            for &category in order.iter() {
                match seen.get_mut(category as usize) {
                    Some(mark) if !*mark => *mark = true,
                    _ => return Err(crate::RuleKind::CategoryOrderLength),
                }
            }
            if self.category_groups.is_some() {
                return Err(crate::RuleKind::CategoryOrderGroups);
            }
        }
        if let Some(groups) = &self.category_groups {
            groups.validate_rule(categories)?;
        }
        match self.scale {
            AxisScale::Linear => {}
            AxisScale::Logarithmic => return Err(crate::RuleKind::CategoricalLogAxis),
            AxisScale::Probability(_) => {
                return Err(crate::RuleKind::CategoricalProbabilityAxis);
            }
            AxisScale::WebMercator => return Err(crate::RuleKind::WebMercatorAxis),
        }
        Ok(())
    }
}

// The categorical axis (`AxisOptions::categories`): its limits, its range
// and walk, and its additive wire form.
#[cfg(test)]
pub(super) mod category_axis_tests {
    use super::{AxisOptions, AxisScale, Category};
    use crate::layout::axis_fraction;
    use crate::tick::{major_ticks, minor_ticks};

    fn categorical(n: usize) -> AxisOptions {
        let mut axis = crate::defaults::axis_options_x();
        axis.categories = Some(
            (0..n)
                .map(|i| Category::new(format!("c{i}"), format!("Category {i}")))
                .collect(),
        );
        axis
    }

    #[test]
    fn the_old_category_path_is_the_same_type() {
        let a: crate::categorical::Category = Category::new("a", "A");
        let b: super::Category = a.clone();
        assert_eq!(a, b);
    }

    #[test]
    fn a_numeric_axis_always_passes_and_maps_its_own_range() {
        let mut axis = crate::defaults::axis_options_x();
        axis.min = 3.0;
        axis.max = 7.0;
        axis.scale = AxisScale::Logarithmic;
        axis.inverted = true;
        assert_eq!(axis.validate_categories_rule(), Ok(()));
        assert_eq!(axis.category_count(), None);
        assert_eq!(axis.data_range(), (3.0, 7.0));
    }

    #[test]
    fn any_nonzero_category_count_passes() {
        // No upper count (#107): the old 64-category cap is gone.
        for n in [1, 2, 7, 64, 65, 300, 5000] {
            assert_eq!(categorical(n).validate_categories_rule(), Ok(()), "{n}");
        }
        assert_eq!(
            categorical(0).validate_categories_rule(),
            Err(crate::RuleKind::CategoriesEmpty)
        );
        // Every category keeps its tick past the numeric tick budget.
        let ticks: Vec<f64> = major_ticks(&categorical(5000)).collect();
        assert_eq!(ticks.len(), 5000);
        assert_eq!(ticks.last(), Some(&4999.0));
    }

    /// The pairwise check `validate_categories` used before #450, kept as
    /// the oracle of the one-pass check: the same rules in the same order.
    fn pairwise_validate(axis: &AxisOptions) -> Result<(), crate::RuleKind> {
        let Some(categories) = &axis.categories else {
            return Ok(());
        };
        if categories.is_empty() {
            return Err(crate::RuleKind::CategoriesEmpty);
        }
        for (index, category) in categories.iter().enumerate() {
            if category.id.is_empty()
                || !super::category_text_ok(&category.id)
                || categories[..index].iter().any(|c| c.id == category.id)
            {
                return Err(crate::RuleKind::CategoryIds);
            }
            if !super::category_text_ok(&category.label) {
                return Err(crate::RuleKind::CategoryLabels);
            }
            if let Some(rich) = &category.rich_label {
                rich.validate_math()
                    .map_err(|error| crate::RuleKind::InvalidMath { error })?;
                if !rich.within_limits() {
                    return Err(crate::RuleKind::CategoryRichLabel);
                }
            }
        }
        if let Some(groups) = &axis.category_groups {
            groups.validate_rule(categories)?;
        }
        match axis.scale {
            AxisScale::Linear => Ok(()),
            AxisScale::Logarithmic => Err(crate::RuleKind::CategoricalLogAxis),
            AxisScale::Probability(_) => Err(crate::RuleKind::CategoricalProbabilityAxis),
            AxisScale::WebMercator => Err(crate::RuleKind::WebMercatorAxis),
        }
    }

    /// #450: the one-pass duplicate check returns exactly the pairwise
    /// check's `Result` over random lists with and without duplicates,
    /// duplicates at either end, and an empty id or a two-line label before
    /// or after the first duplicate.
    #[test]
    fn the_one_pass_id_check_matches_the_pairwise_check() {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = |bound: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % bound as u64) as usize
        };
        let mut failures = 0;
        let mut checked = [0usize; 3];
        for case in 0..4000 {
            let n = 1 + next(40);
            let mut categories: Vec<Category> = (0..n)
                .map(|i| Category::new(format!("c{i}"), format!("C{i}")))
                .collect();
            match case % 8 {
                // A duplicate anywhere.
                0..=2 => {
                    let (a, b) = (next(n), next(n));
                    categories[b].id = categories[a].id.clone();
                }
                // A duplicate of the first id at the last place.
                3 => categories[n - 1].id = "c0".into(),
                // The last id repeated at the first place.
                4 => categories[0].id = format!("c{}", n - 1),
                // Several duplicates, an empty id or a bad label too.
                5 => {
                    for _ in 0..3 {
                        let (a, b) = (next(n), next(n));
                        categories[b].id = categories[a].id.clone();
                    }
                    let at = next(n);
                    if next(2) == 0 {
                        categories[at].id.clear();
                    } else {
                        categories[at].label = "two\nlines".into();
                    }
                }
                // No duplicate.
                _ => {}
            }
            let mut axis = crate::defaults::axis_options_x();
            axis.categories = Some(categories.into());
            let (one_pass, pairwise) = (axis.validate_categories_rule(), pairwise_validate(&axis));
            checked[match &pairwise {
                Ok(()) => 0,
                Err(crate::RuleKind::CategoryIds) => 1,
                Err(_) => 2,
            }] += 1;
            if one_pass != pairwise {
                failures += 1;
                eprintln!("case {case}: one pass {one_pass:?}, pairwise {pairwise:?}");
            }
        }
        assert_eq!(failures, 0);
        assert!(checked.iter().all(|&count| count > 100), "{checked:?}");
    }

    #[test]
    fn ids_must_be_unique_non_empty_single_line_and_short() {
        let ids = crate::RuleKind::CategoryIds;
        let labels = crate::RuleKind::CategoryLabels;
        let edit = |f: &dyn Fn(&mut Vec<Category>)| {
            let mut axis = categorical(3);
            let mut categories = axis.categories.take().unwrap().to_vec();
            f(&mut categories);
            axis.categories = Some(categories.into());
            axis.validate_categories_rule()
        };
        assert_eq!(edit(&|c| c[1].id.clear()), Err(ids.clone()));
        assert_eq!(edit(&|c| c[2].id = "c0".into()), Err(ids.clone()));
        assert_eq!(edit(&|c| c[0].id = "a\nb".into()), Err(ids.clone()));
        assert_eq!(edit(&|c| c[0].id = "x".repeat(81)), Err(ids.clone()));
        assert_eq!(edit(&|c| c[0].id = "x".repeat(80)), Ok(()));
        assert_eq!(
            edit(&|c| c[1].label = "two\nlines".into()),
            Err(labels.clone())
        );
        assert_eq!(edit(&|c| c[1].label = "é".repeat(81)), Err(labels.clone()));
        assert_eq!(edit(&|c| c[1].label = "é".repeat(80)), Ok(()));
        // An empty label is a category without tick text.
        assert_eq!(edit(&|c| c[1].label.clear()), Ok(()));
    }

    #[test]
    fn a_logarithmic_categorical_axis_is_rejected_and_an_inverted_one_is_valid() {
        let mut axis = categorical(3);
        axis.scale = AxisScale::Logarithmic;
        assert_eq!(
            axis.validate_categories_rule(),
            Err(crate::RuleKind::CategoricalLogAxis)
        );
        let mut axis = categorical(3);
        axis.inverted = true;
        assert_eq!(axis.validate_categories_rule(), Ok(()));
    }

    /// An inverted categorical axis walks its categories from the far end:
    /// category `i` lands where category `n - 1 - i` lands on the upright
    /// axis, and the range and the major ticks stay the category positions.
    #[test]
    fn an_inverted_categorical_axis_walks_from_the_far_end() {
        let upright = categorical(3);
        let mut inverted = categorical(3);
        inverted.inverted = true;
        assert_eq!(inverted.data_range(), upright.data_range());
        for i in 0..3 {
            let a = crate::layout::axis_fraction(i as f64, &inverted, 100.0);
            let b = crate::layout::axis_fraction((2 - i) as f64, &upright, 100.0);
            assert!((a - b).abs() < 1e-6, "category {i}: {a} vs {b}");
        }
        // The first category's slot is the far end of the axis.
        assert!((crate::layout::axis_fraction(-0.5, &inverted, 100.0) - 1.0).abs() < 1e-6);
        assert!((crate::layout::axis_fraction(0.0, &inverted, 100.0) - 5.0 / 6.0).abs() < 1e-6);
    }

    /// Category `i` at `i`, majors at every category, no minors, whatever
    /// `min`, `max`, `major_spacing` and `minor_count` say.
    #[test]
    fn the_walk_of_a_categorical_axis_is_its_category_positions() {
        let mut axis = categorical(7);
        axis.min = 100.0;
        axis.max = 50.0;
        axis.major_spacing = 0.0;
        axis.minor_count = 9;
        assert_eq!(axis.data_range(), (-0.5, 6.5));
        let majors: Vec<f64> = major_ticks(&axis).collect();
        assert_eq!(majors, vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        assert_eq!(minor_ticks(&axis).count(), 0);
        let single = categorical(1);
        assert_eq!(major_ticks(&single).collect::<Vec<_>>(), vec![0.0]);
        // An empty list (rejected by validation) walks nothing.
        assert_eq!(major_ticks(&categorical(0)).count(), 0);
        // The positions sit in the middle of equal slots.
        for (i, expected) in [(0, 0.5 / 7.0), (3, 3.5 / 7.0), (6, 6.5 / 7.0)] {
            let t = axis_fraction(f64::from(i), &axis, 100.0);
            assert!((t - expected as f32).abs() < 1e-6, "{i}: {t}");
        }
        assert_eq!(axis_fraction(-0.5, &axis, 100.0), 0.0);
        assert_eq!(axis_fraction(6.5, &axis, 100.0), 1.0);
    }

    #[test]
    fn removing_the_categories_restores_the_numeric_axis() {
        let mut axis = categorical(4);
        axis.min = 2.0;
        axis.max = 4.0;
        axis.major_spacing = 1.0;
        axis.categories = None;
        assert_eq!(major_ticks(&axis).collect::<Vec<_>>(), vec![2.0, 3.0, 4.0]);
    }

    #[test]
    fn scaling_keeps_the_categories() {
        let mut cfg = crate::defaults::config();
        cfg.bottom_x = categorical(5);
        let scaled = cfg.scaled(2.0);
        assert_eq!(scaled.bottom_x.categories, cfg.bottom_x.categories);
    }

    /// Run by `serde_tests`' one test (#938): a cut's minor count is
    /// omitted when unset, so documents without one keep their JSON.
    #[cfg(feature = "serde")]
    pub(in crate::config) fn a_cuts_minor_count_is_additive_on_the_wire() {
        let plain = super::AxisBreak::new(1.0, 10.0);
        let json = serde_json::to_value(&plain).expect("serialize");
        assert!(json.get("minor_count_after").is_none(), "{json}");
        let old: super::AxisBreak =
            serde_json::from_value(serde_json::json!({"from": 1.0, "to": 10.0})).expect("parse");
        assert_eq!(old, plain);
        let set = plain.with_minor_count_after(0);
        let json = serde_json::to_value(&set).expect("serialize");
        assert_eq!(json["minor_count_after"], serde_json::json!(0));
        let back: super::AxisBreak = serde_json::from_value(json).expect("parse");
        assert_eq!(back, set);
    }

    /// Run by `serde_tests`' one test.
    #[cfg(feature = "serde")]
    pub(in crate::config) fn categories_are_additive_on_the_wire() {
        let axis = crate::defaults::axis_options_x();
        let json = serde_json::to_value(&axis).expect("serialize");
        assert!(json.get("categories").is_none(), "{json}");
        let back: AxisOptions = serde_json::from_value(json).expect("parse");
        assert_eq!(back, axis);

        let axis = categorical(3);
        let json = serde_json::to_value(&axis).expect("serialize");
        assert_eq!(
            json["categories"],
            serde_json::json!([
                {"id": "c0", "label": "Category 0"},
                {"id": "c1", "label": "Category 1"},
                {"id": "c2", "label": "Category 2"},
            ])
        );
        let back: AxisOptions = serde_json::from_value(json).expect("parse");
        assert_eq!(back, axis);

        let mut cfg = crate::defaults::config();
        cfg.left_y = categorical(2);
        let text = serde_json::to_string(&cfg).expect("serialize");
        let back: super::Config = serde_json::from_str(&text).expect("parse");
        assert_eq!(back, cfg);
        assert_eq!(serde_json::to_string(&back).expect("serialize"), text);
    }
}

#[cfg(test)]
mod axis_break_config_tests {
    //! The rules and the serialized form of [`AxisBreaks`] (#200).
    use super::{AxisBreak, AxisBreaks, BreakMark, Color};
    #[cfg(feature = "serde")]
    use super::{AxisBreakStyle, Config};

    fn broken() -> AxisBreaks {
        AxisBreaks {
            ranges: vec![AxisBreak::new(10.0, 20.0), AxisBreak::new(40.0, 50.0)],
            ..crate::defaults::axis_breaks()
        }
    }

    #[test]
    fn breaks_are_validated_on_the_axis() {
        let mut config = crate::defaults::config();
        config.left_y.min = 0.0;
        config.left_y.max = 100.0;
        config.left_y.breaks = Some(broken());
        assert_eq!(config.validate_chart(), Ok(()));
        let cases: [(fn(&mut AxisBreaks), &str); 6] = [
            (|b| b.ranges.push(AxisBreak::new(60.0, 61.0)), ""),
            (|b| b.ranges.reverse(), "sorted"),
            (|b| b.ranges[1].from = 20.0, "touch"),
            (|b| b.ranges[0].to = 5.0, "from < to"),
            (|b| b.gap_px = 300.0, "gap"),
            (
                |b| {
                    b.mark = BreakMark::Slash {
                        size: 100.0,
                        color: Some(Color::BLACK),
                        width: 1.0,
                    }
                },
                "mark",
            ),
        ];
        for (index, (edit, reason)) in cases.into_iter().enumerate() {
            let mut config = config.clone();
            edit(config.left_y.breaks.as_mut().unwrap());
            let result = config.validate_chart();
            if index == 0 {
                // Three cuts are allowed; a fourth is not.
                assert_eq!(result, Ok(()));
                config
                    .left_y
                    .breaks
                    .as_mut()
                    .unwrap()
                    .ranges
                    .push(AxisBreak::new(70.0, 71.0));
                let error = config.validate_chart().unwrap_err();
                assert!(matches!(error.kind, crate::RuleKind::BreakCount), "{error}");
                continue;
            }
            let error = result.unwrap_err();
            assert_eq!(error.field, "left_y");
            assert!(error.kind.to_string().contains(reason), "{error}");
        }
    }

    #[test]
    fn breaks_go_only_on_the_data_axes_of_a_rectangular_chart() {
        for field in ["top_x", "right_y"] {
            let mut config = crate::defaults::config();
            match field {
                "top_x" => config.top_x.breaks = Some(broken()),
                _ => config.right_y.breaks = Some(broken()),
            }
            assert_eq!(config.validate_chart().unwrap_err().field, field);
        }
        let mut config = crate::defaults::config();
        config.bottom_x.categories = Some(vec![super::Category::new("a", "A")].into());
        config.bottom_x.breaks = Some(broken());
        assert!(
            config
                .validate_chart()
                .unwrap_err()
                .kind
                .to_string()
                .contains("categorical")
        );
        let mut config = crate::defaults::config();
        config.left_y.min = 0.0;
        config.left_y.max = 100.0;
        config.left_y.breaks = Some(broken());
        config.coordinates =
            crate::coordinates::Coordinates::Polar(crate::defaults::polar_options());
        assert_eq!(config.validate_chart().unwrap_err().field, "coordinates");
        let mut log = crate::defaults::config();
        log.left_y.scale = super::AxisScale::Logarithmic;
        log.left_y.min = 1.0;
        log.left_y.max = 1e6;
        log.left_y.breaks = Some(AxisBreaks {
            ranges: vec![AxisBreak::new(-1.0, 10.0)],
            ..crate::defaults::axis_breaks()
        });
        assert!(
            log.validate_chart()
                .unwrap_err()
                .kind
                .to_string()
                .contains("positive")
        );
    }

    #[cfg(feature = "serde")]
    #[test]
    fn breaks_round_trip_and_are_omitted_when_absent() {
        let config: Config = crate::defaults::config();
        let json = serde_json::to_value(&config).unwrap();
        assert!(json["left_y"].get("breaks").is_none());
        let mut config = config;
        config.left_y.breaks = Some(AxisBreaks {
            style: AxisBreakStyle::Panels,
            frame_each_panel: false,
            ..broken()
        });
        let text = serde_json::to_string(&config).unwrap();
        let back: Config = serde_json::from_str(&text).unwrap();
        assert_eq!(back, config);
        assert_eq!(serde_json::to_string(&back).unwrap(), text);
        // A document naming only the ranges takes the defaults.
        let mut json = serde_json::to_value(crate::defaults::config()).unwrap();
        json["left_y"]["breaks"] = serde_json::json!({"ranges": [{"from": 1.0, "to": 2.0}]});
        let parsed: Config = serde_json::from_value(json).unwrap();
        let breaks = parsed.left_y.breaks.unwrap();
        assert_eq!(breaks.style, AxisBreakStyle::Continuous);
        assert_eq!(breaks.gap_px, crate::defaults::axis_breaks().gap_px);
    }

    #[test]
    fn the_export_scale_scales_the_mark_and_the_gap() {
        let mut config = crate::defaults::config();
        config.left_y.breaks = Some(broken());
        let mut scaled = config.clone();
        scaled.scale_in_place(2.0);
        let (a, b) = (
            config.left_y.breaks.as_ref().unwrap(),
            scaled.left_y.breaks.as_ref().unwrap(),
        );
        assert_eq!(b.gap_px, a.gap_px * 2.0);
        let (
            BreakMark::Slash { size, width, .. },
            BreakMark::Slash {
                size: s2,
                width: w2,
                ..
            },
        ) = (&a.mark, &b.mark)
        else {
            panic!("slash marks")
        };
        assert_eq!((*s2, *w2), (size * 2.0, width * 2.0));
    }
}

#[cfg(test)]
mod axis_unit_tests {
    //! The unit an axis prints in (#273): ticks planned in shown units and
    //! mapped back to their data positions, the labels that print them, the
    //! rules and the serialized form.
    use super::{AxisOptions, AxisScale, AxisUnit, Config};
    use crate::format::LabelFormat;
    use crate::layout::Side;
    use crate::text::{MeasureText, RichText, TextExtents};
    use crate::tick::{major_ticks, minor_ticks, shown_tick_value};

    struct NoMeasure;
    impl MeasureText for NoMeasure {
        fn measure_rich(&self, _: &RichText) -> TextExtents {
            TextExtents {
                width: 0.0,
                ascent: 0.0,
                descent: 0.0,
            }
        }
    }

    fn linear(min: f64, max: f64, spacing: f64, unit: AxisUnit) -> AxisOptions {
        let mut axis = crate::defaults::axis_options_y();
        axis.min = min;
        axis.max = max;
        axis.major_spacing = spacing;
        axis.unit = Some(unit);
        axis.label_style.format = LabelFormat::Decimal;
        axis.label_style.significant_digits = 1;
        axis
    }

    /// The labels the axis draws, in data order, all of them kept (the
    /// ticks are placed far apart).
    fn labels(axis: &AxisOptions) -> Vec<String> {
        let majors: Vec<f64> = major_ticks(axis).collect();
        let span = axis.max - axis.min;
        crate::chrome::visible_numeric_labels(axis, Side::Left, &NoMeasure, &majors, |v| {
            (0.0, ((v - axis.min) / span * 10_000.0) as f32)
        })
        .into_iter()
        .map(|label| match label.text {
            crate::chrome::NumericTickText::Plain(text) => text,
            crate::chrome::NumericTickText::Power(rich) => {
                rich.segments.iter().map(|segment| segment.text).collect()
            }
        })
        .collect()
    }

    /// Every major is the shown grid `shown` mapped back exactly, in
    /// increasing data order, and prints its walked shown value.
    fn assert_plan(axis: &AxisOptions, shown: &[f64]) {
        let unit = axis.unit.unwrap();
        let majors: Vec<f64> = major_ticks(axis).collect();
        let mut expected: Vec<f64> = shown.iter().map(|&s| unit.value(s)).collect();
        expected.sort_by(f64::total_cmp);
        assert_eq!(
            majors.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            expected.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            "{majors:?} != {expected:?}"
        );
        for &value in &majors {
            let printed = shown_tick_value(axis, value);
            assert!(
                shown.iter().any(|s| s.to_bits() == printed.to_bits()),
                "{value} prints {printed}, not one of {shown:?}"
            );
            assert_eq!(unit.value(printed).to_bits(), value.to_bits());
        }
    }

    #[test]
    fn counts_print_as_volts_on_round_steps() {
        // A 16-bit ADC over 5 V: 32768 counts read 0 to 5 V.
        let axis = linear(0.0, 32768.0, 0.5, AxisUnit::new(5.0 / 32768.0, 0.0));
        assert_eq!(axis.shown_range(), (0.0, 5.0));
        let shown: Vec<f64> = (0..=10).map(|k| f64::from(k) * 0.5).collect();
        assert_plan(&axis, &shown);
        assert_eq!(
            labels(&axis),
            [
                "0", "0.5", "1.0", "1.5", "2.0", "2.5", "3.0", "3.5", "4.0", "4.5", "5.0"
            ]
        );
        // The minors subdivide the shown spacing and leave the majors out.
        let minors: Vec<f64> = minor_ticks(&axis).collect();
        assert_eq!(minors.len(), 40);
        for value in minors {
            let k = (axis.shown_value(value) / 0.1).round();
            assert_eq!(value, AxisUnit::new(5.0 / 32768.0, 0.0).value(k * 0.1));
            assert_ne!(k.rem_euclid(5.0), 0.0);
        }
        // An unusable spacing falls back to the nice step of the shown range.
        let mut fallback = axis.clone();
        fallback.major_spacing = 0.0;
        assert_eq!(crate::tick::effective_major_spacing(&fallback), 1.0);
        assert_plan(&fallback, &[0.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
    }

    #[test]
    fn kelvin_prints_as_celsius_and_fahrenheit() {
        let celsius = linear(250.0, 400.0, 20.0, AxisUnit::new(1.0, -273.15));
        let shown: Vec<f64> = (-1..=6).map(|k| f64::from(k) * 20.0).collect();
        assert_plan(&celsius, &shown);
        assert_eq!(
            labels(&celsius),
            ["-20", "0", "20", "40", "60", "80", "100", "120"]
        );
        // 1.8 and 459.67 are not exact in binary: the zero tick still
        // prints `0`, not `-0` or `1e-14`.
        let fahrenheit = linear(250.0, 400.0, 50.0, AxisUnit::new(1.8, -459.67));
        let shown: Vec<f64> = (0..=5).map(|k| f64::from(k) * 50.0).collect();
        assert_plan(&fahrenheit, &shown);
        assert_eq!(labels(&fahrenheit), ["0", "50", "100", "150", "200", "250"]);
    }

    #[test]
    fn a_negative_scale_prints_decreasing_values() {
        let axis = linear(0.0, 10.0, 5.0, AxisUnit::new(-2.0, 0.0));
        assert_eq!(axis.shown_range(), (-20.0, 0.0));
        assert_plan(&axis, &[-20.0, -15.0, -10.0, -5.0, 0.0]);
        assert_eq!(
            major_ticks(&axis).collect::<Vec<_>>(),
            [0.0, 2.5, 5.0, 7.5, 10.0]
        );
        assert_eq!(labels(&axis), ["0", "-5", "-10", "-15", "-20"]);
        let minors: Vec<f64> = minor_ticks(&axis).collect();
        assert!(minors.windows(2).all(|w| w[0] < w[1]), "{minors:?}");
        assert_eq!(minors.len(), 16);
    }

    #[test]
    fn a_log_axis_walks_decades_of_the_shown_value() {
        let mut axis = crate::defaults::axis_options_y();
        axis.scale = AxisScale::Logarithmic;
        axis.min = 1.0;
        axis.max = 1e6;
        axis.major_spacing = 1.0;
        axis.unit = Some(AxisUnit::new(1e-3, 0.0));
        let shown: Vec<f64> = (-3..=3).map(|k| 10f64.powf(f64::from(k))).collect();
        assert_plan(&axis, &shown);
        // A scale that is not a power of ten: the data positions are not
        // decades, the printed values are.
        axis.unit = Some(AxisUnit::new(5.0 / 32768.0, 0.0));
        let (low, high) = axis.shown_range();
        let shown: Vec<f64> = (-3..=2).map(|k| 10f64.powf(f64::from(k))).collect();
        assert!(low < shown[0] && *shown.last().unwrap() < high);
        assert_plan(&axis, &shown);
        // The 2..9 minors are multiples of the shown decades too.
        for value in minor_ticks(&axis) {
            let m = crate::tick::log_multiple(shown_tick_value(&axis, value));
            assert!(m.is_some_and(|m| (2..=9).contains(&m)), "{value}");
        }
    }

    #[test]
    fn a_broken_axis_walks_its_pieces_in_shown_units() {
        for scale in [2.0, -2.0] {
            for sizing in [super::PieceSizing::ByValue, super::PieceSizing::Equal] {
                let mut axis = linear(0.0, 100.0, 20.0, AxisUnit::new(scale, 1.0));
                axis.breaks = Some(super::AxisBreaks {
                    ranges: vec![super::AxisBreak::new(40.0, 60.0)],
                    sizing: sizing.clone(),
                    ..crate::defaults::axis_breaks()
                });
                let majors: Vec<f64> = crate::chrome::major_tick_values_for_axis(
                    &axis,
                    Side::Left,
                    &crate::layout::RectF {
                        x: 0.0,
                        y: 0.0,
                        width: 100.0,
                        height: 400.0,
                    },
                    &NoMeasure,
                )
                .into_iter()
                .collect();
                assert!(majors.len() >= 4, "{majors:?}");
                assert!(majors.windows(2).all(|w| w[0] < w[1]), "{majors:?}");
                for value in majors {
                    assert!(!(40.0 < value && value < 60.0), "{value} is in the cut");
                    let printed = shown_tick_value(&axis, value);
                    assert_eq!(printed, printed.round(), "{value} prints {printed}");
                }
            }
        }
    }

    /// A unit of 1 and 0 walks the same ticks as no unit, bit for bit.
    #[test]
    fn the_identity_unit_walks_the_ticks_of_no_unit() {
        let mut axis = crate::defaults::axis_options_y();
        for (min, max, spacing) in [(0.0, 1.0, 0.2), (-3.7, 12.1, 2.0), (1e-9, 3e-9, 5e-10)] {
            axis.min = min;
            axis.max = max;
            axis.major_spacing = spacing;
            axis.unit = None;
            let bare: Vec<u64> = major_ticks(&axis).map(f64::to_bits).collect();
            let bare_minor: Vec<u64> = minor_ticks(&axis).map(f64::to_bits).collect();
            axis.unit = Some(AxisUnit::new(1.0, 0.0));
            assert_eq!(
                major_ticks(&axis).map(f64::to_bits).collect::<Vec<_>>(),
                bare
            );
            assert_eq!(
                minor_ticks(&axis).map(f64::to_bits).collect::<Vec<_>>(),
                bare_minor
            );
        }
    }

    /// `auto_ticks` widens the range to whole shown steps and keeps the
    /// spacing in shown units.
    #[test]
    fn auto_ticks_plans_whole_shown_steps() {
        let mut axis = linear(0.0, 1.0, 1.0, AxisUnit::new(5.0 / 32768.0, 0.0));
        axis.auto_ticks(0.0, 30000.0, 5).unwrap();
        let (low, high) = axis.shown_range();
        let steps = |v: f64| v / axis.major_spacing;
        assert!(axis.min <= 0.0 && axis.max >= 30000.0);
        assert!((steps(low) - steps(low).round()).abs() < 1e-9, "{low}");
        assert!((steps(high) - steps(high).round()).abs() < 1e-9, "{high}");
        assert_eq!(axis.major_spacing, 1.0);
    }

    #[test]
    fn a_unit_is_validated_on_its_axis() {
        let mut config = crate::defaults::config();
        config.left_y.min = 1.0;
        config.left_y.max = 100.0;
        config.left_y.unit = Some(AxisUnit::new(-2.0, 1.0));
        assert_eq!(config.validate_chart(), Ok(()));
        let refused = |edit: fn(&mut Config), field: &str, kind: crate::RuleKind| {
            let mut config = config.clone();
            edit(&mut config);
            let error = config.validate_chart().unwrap_err();
            assert_eq!((error.field, error.kind), (field, kind));
        };
        use crate::RuleKind as K;
        refused(
            |c| c.left_y.unit = Some(AxisUnit::new(0.0, 0.0)),
            "left_y",
            K::AxisUnitScale,
        );
        refused(
            |c| c.left_y.unit = Some(AxisUnit::new(f64::INFINITY, 0.0)),
            "left_y",
            K::AxisUnitScale,
        );
        refused(
            |c| c.left_y.unit = Some(AxisUnit::new(1.0, f64::NAN)),
            "left_y",
            K::AxisUnitOffset,
        );
        // A log axis takes a positive scale and no offset.
        refused(
            |c| {
                c.left_y.scale = AxisScale::Logarithmic;
                c.left_y.unit = Some(AxisUnit::new(2.0, 1.0));
            },
            "left_y",
            K::AxisUnitLog,
        );
        refused(
            |c| {
                c.left_y.scale = AxisScale::Logarithmic;
                c.left_y.unit = Some(AxisUnit::new(-2.0, 0.0));
            },
            "left_y",
            K::AxisUnitLog,
        );
        refused(
            |c| {
                c.left_y.min = 0.1;
                c.left_y.max = 0.9;
                c.left_y.scale =
                    AxisScale::Probability(crate::probability::ProbabilityScale::Normal);
            },
            "left_y",
            K::AxisUnitProbability,
        );
        refused(
            |c| {
                use crate::format::*;
                c.left_y.label_style.format = LabelFormat::Timestamp(TimestampLabelFormat {
                    unit: TimestampUnit::Seconds,
                    timezone: TimestampZone::FixedOffsetMinutes(0),
                    label: TimestampLabelMode::Pattern("%H:%M".into()),
                    fractional: FractionalSecondDigits::Fixed(0),
                    tick_policy: TimestampTickPolicy::NumericSpacing,
                    step: None,
                    period_labels: false,
                })
            },
            "left_y",
            K::AxisUnitTimestamp,
        );
        refused(
            |c| {
                c.bottom_x.categories = Some(vec![super::Category::new("a", "A")].into());
                c.bottom_x.unit = Some(AxisUnit::new(2.0, 0.0));
            },
            "bottom_x",
            K::AxisUnitCategorical,
        );
        // The overlay and colourbar axes are held to the same rules.
        refused(
            |c| {
                let mut y = crate::defaults::axis_options_y();
                y.unit = Some(AxisUnit::new(0.0, 0.0));
                c.overlays.push(crate::layer::OverlayLayer {
                    y_axis: y,
                    ..crate::defaults::overlay_layer()
                });
            },
            "overlays.y_axis",
            K::AxisUnitScale,
        );
        refused(
            |c| {
                let mut bar = crate::defaults::color_bar_options();
                bar.axis.unit = Some(AxisUnit::new(1.0, f64::INFINITY));
                c.colorbar = Some(bar);
            },
            "colorbar.axis",
            K::AxisUnitOffset,
        );
        // A refused unit is not walked: the ticks are the data's.
        let mut log = config.left_y.clone();
        log.scale = AxisScale::Logarithmic;
        log.unit = Some(AxisUnit::new(2.0, 1.0));
        assert_eq!(log.effective_unit(), None);
        let walked: Vec<f64> = major_ticks(&log).collect();
        log.unit = None;
        assert_eq!(major_ticks(&log).collect::<Vec<_>>(), walked);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn a_unit_round_trips_and_is_omitted_when_absent() {
        // An older document has no `unit` and re-serializes unchanged.
        let text = serde_json::to_string(&crate::defaults::config()).unwrap();
        assert!(!text.contains("\"unit\""), "{text}");
        let old: Config = serde_json::from_str(&text).unwrap();
        assert_eq!(old.left_y.unit, None);
        assert_eq!(serde_json::to_string(&old).unwrap(), text);
        // Set, it is written as its two numbers and reads back.
        let mut config = crate::defaults::config();
        config.left_y.unit = Some(AxisUnit::new(5.0 / 32768.0, 0.0));
        config.bottom_x.unit = Some(AxisUnit::new(1.0, -273.15));
        let json = serde_json::to_value(&config).unwrap();
        assert_eq!(
            json["bottom_x"]["unit"],
            serde_json::json!({ "scale": 1.0, "offset": -273.15 })
        );
        assert!(json["top_x"].get("unit").is_none());
        let text = serde_json::to_string(&config).unwrap();
        let back: Config = serde_json::from_str(&text).unwrap();
        assert_eq!(back, config);
        assert_eq!(serde_json::to_string(&back).unwrap(), text);
    }
}

#[cfg(test)]
mod web_mercator_tests {
    //! The Web Mercator scale (#699): its map, its ticks, the rules that
    //! keep it to a continuous Cartesian y axis, and its wire form.
    use super::AxisScale;

    #[test]
    fn forward_and_inverse_are_the_mercator_map() {
        let scale = AxisScale::WebMercator;
        assert_eq!(scale.forward(0.0), Some(0.0));
        // The square world: ±MERCATOR_MAX_LATITUDE is ±π, to an ulp of libm.
        let edge = scale.forward(AxisScale::MERCATOR_MAX_LATITUDE).unwrap();
        assert!((edge - std::f64::consts::PI).abs() < 1e-12, "{edge}");
        for lat in [-85.0, -60.0, -1e-9, 1e-9, 37.566_5, 70.0, 85.05] {
            let m = scale.forward(lat).unwrap();
            let expected = lat.to_radians().tan().asinh();
            assert!((m - expected).abs() < 1e-12, "{lat}: {m} vs {expected}");
            let back = scale.inverse(m).unwrap();
            assert!((back - lat).abs() < 1e-11, "{lat}: back {back}");
        }
        // The poles and past them have no position.
        for lat in [90.0, -90.0, 95.0, f64::NAN, f64::INFINITY] {
            assert_eq!(scale.forward(lat), None, "{lat}");
        }
    }

    #[test]
    fn ticks_are_linear_in_degrees_and_stay_in_the_square_world() {
        let plan =
            super::AxisOptions::compute_nice_ticks(AxisScale::WebMercator, -84.0, 84.0, 6).unwrap();
        let linear =
            super::AxisOptions::compute_nice_ticks(AxisScale::Linear, -84.0, 84.0, 6).unwrap();
        assert_eq!(plan.major_spacing, linear.major_spacing);
        assert!(linear.min < -AxisScale::MERCATOR_MAX_LATITUDE);
        assert_eq!(plan.min, -AxisScale::MERCATOR_MAX_LATITUDE);
        assert_eq!(plan.max, AxisScale::MERCATOR_MAX_LATITUDE);
        // A city window keeps the linear plan.
        let city = super::AxisOptions::compute_nice_ticks(AxisScale::WebMercator, 37.51, 37.53, 5)
            .unwrap();
        let city_linear =
            super::AxisOptions::compute_nice_ticks(AxisScale::Linear, 37.51, 37.53, 5).unwrap();
        assert_eq!(city, city_linear);
        assert!(
            super::AxisOptions::compute_nice_ticks(AxisScale::WebMercator, -86.0, 10.0, 5).is_err()
        );
    }

    #[cfg(feature = "helpers")]
    #[test]
    fn only_a_continuous_cartesian_y_axis_takes_the_scale() {
        use super::AxisUnit;
        use crate::RuleKind;
        let base = || {
            let mut config = crate::default::default_config();
            config.left_y.scale = AxisScale::WebMercator;
            config.left_y.min = -60.0;
            config.left_y.max = 70.0;
            config
        };
        base()
            .validate_chart()
            .expect("a Mercator y axis validates");
        let refused = |config: crate::Config| config.validate_chart().unwrap_err().kind;
        // Bounds outside the square world.
        let mut config = base();
        config.left_y.max = 86.0;
        assert_eq!(refused(config), RuleKind::WebMercatorAxisBounds);
        // An x axis.
        let mut config = base();
        config.bottom_x.scale = AxisScale::WebMercator;
        config.bottom_x.min = -10.0;
        config.bottom_x.max = 10.0;
        assert_eq!(refused(config), RuleKind::WebMercatorAxis);
        // A unit.
        let mut config = base();
        config.left_y.unit = Some(AxisUnit::new(1.0, 0.0));
        assert_eq!(refused(config), RuleKind::AxisUnitWebMercator);
        // A categorical axis.
        let mut config = base();
        config.left_y.categories = Some(
            vec![
                super::Category::new("a", "a"),
                super::Category::new("b", "b"),
            ]
            .into(),
        );
        config.left_y.min = -0.5;
        config.left_y.max = 1.5;
        assert!(config.validate_chart().is_err());
        // Polar coordinates.
        let mut config = base();
        config.set_polar(Some(Default::default()));
        assert!(config.validate_chart().is_err());
    }

    #[cfg(feature = "serde")]
    #[test]
    fn the_wire_form_is_a_bare_string() {
        let json = serde_json::to_string(&AxisScale::WebMercator).unwrap();
        assert_eq!(json, "\"WebMercator\"");
        let back: AxisScale = serde_json::from_str(&json).unwrap();
        assert_eq!(back, AxisScale::WebMercator);
    }
}

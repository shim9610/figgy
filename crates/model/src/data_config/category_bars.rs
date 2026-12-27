//! Categorical bar series, bar groups and the value-label helpers they share.

use super::*;

// ───── Category bars ─────

/// How the bars of one bar group share a category slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum CategoryBarMode {
    /// Side by side, one bar per series in series order.
    Grouped,
    /// On top of each other in series order; positive and negative values
    /// stack away from zero independently.
    Stacked,
    /// Stacked to the share of the category total, `0..=100` on the value
    /// axis. Values must not be negative: the renderer refuses a series
    /// whose value column's minimum is below 0 when it draws or picks the
    /// group (`InvalidSeriesConfig`, naming the series and the mode).
    PercentStacked,
    /// Every series over the whole of the group's slot, each bar from the
    /// baseline to its value, in series order: a later series is drawn in
    /// front of an earlier one and wins a pick where they overlap (#826).
    Superimposed,
}

impl CategoryBarMode {
    /// One value of every variant, in declaration order, with placeholder
    /// payloads: the list the renderer's tests drive through each `match`
    /// that takes a wildcard arm outside this crate. Not a host API (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[
        Self::Grouped,
        Self::Stacked,
        Self::PercentStacked,
        Self::Superimposed,
    ];
}

/// [`CategoryBarMode::ALL`] lists every variant once, in declaration order. A new
/// variant fails to compile here until it is added to `ALL` and given the
/// next position, and `ARMS` counts the arms (#551).
#[cfg(test)]
#[test]
fn category_bar_mode_all_lists_every_variant() {
    const ARMS: usize = 4;
    let position = |value: &CategoryBarMode| match value {
        CategoryBarMode::Grouped => 0,
        CategoryBarMode::Stacked => 1,
        CategoryBarMode::PercentStacked => 2,
        CategoryBarMode::Superimposed => 3,
    };
    let positions: Vec<usize> = CategoryBarMode::ALL.iter().map(position).collect();
    assert_eq!(positions, (0..ARMS).collect::<Vec<_>>());
}

/// The order a stacked group's bars of one category stand in (#671).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum StackOrder {
    /// Series order, the first series nearest the zero line (the default).
    #[default]
    Series,
    /// By size in each category: the bar with the smallest magnitude
    /// nearest the zero line and the largest at the stack's end, equal
    /// ones in series order, as a sequence logo stacks its letters. The
    /// renderer orders the bars on every draw; the values are not moved.
    Ascending,
}

impl StackOrder {
    /// One value of every variant, in declaration order: the list the
    /// renderer's tests drive through each `match` that takes a wildcard
    /// arm outside this crate. Not a host API (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[Self::Series, Self::Ascending];
}

/// [`StackOrder::ALL`] lists every variant once, in declaration order.
#[cfg(test)]
#[test]
fn stack_order_all_lists_every_variant() {
    const ARMS: usize = 2;
    let position = |value: &StackOrder| match value {
        StackOrder::Series => 0,
        StackOrder::Ascending => 1,
    };
    let positions: Vec<usize> = StackOrder::ALL.iter().map(position).collect();
    assert_eq!(positions, (0..ARMS).collect::<Vec<_>>());
}

#[cfg(feature = "serde")]
fn is_series_order(order: &StackOrder) -> bool {
    *order == StackOrder::Series
}

/// The direction bars grow in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum CategoryBarDirection {
    /// Categories along x, values along y.
    Vertical,
    /// Categories along y, values along x.
    Horizontal,
}

/// Where a bar's value label goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum CategoryBarLabels {
    None,
    Inside,
    Outside,
    /// Outside grouped bars, inside stacked ones.
    Auto,
    /// Inside the bar, centred, when the label fits with the bar label
    /// padding on each side and its height; otherwise beside the bar's end,
    /// as `Outside` places it (#357, a timeline's task names). Decided on
    /// every draw from the drawn bar and the measured label: appearance.
    InsideOrBeside,
}

impl CategoryBarLabels {
    /// One value of every variant, in declaration order, with placeholder
    /// payloads: the list the renderer's tests drive through each `match`
    /// that takes a wildcard arm outside this crate. Not a host API (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[
        Self::None,
        Self::Inside,
        Self::Outside,
        Self::Auto,
        Self::InsideOrBeside,
    ];
}

/// [`CategoryBarLabels::ALL`] lists every variant once, in declaration order. A new
/// variant fails to compile here until it is added to `ALL` and given the
/// next position, and `ARMS` counts the arms (#551).
#[cfg(test)]
#[test]
fn category_bar_labels_all_lists_every_variant() {
    const ARMS: usize = 5;
    let position = |value: &CategoryBarLabels| match value {
        CategoryBarLabels::None => 0,
        CategoryBarLabels::Inside => 1,
        CategoryBarLabels::Outside => 2,
        CategoryBarLabels::Auto => 3,
        CategoryBarLabels::InsideOrBeside => 4,
    };
    let positions: Vec<usize> = CategoryBarLabels::ALL.iter().map(position).collect();
    assert_eq!(positions, (0..ARMS).collect::<Vec<_>>());
}

/// What a bar's value label says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum CategoryBarLabelFormat {
    Value,
    /// The bar's share of its category total.
    Percent,
    ValuePercent,
    CategoryValue,
}

/// The look of a bar: [`DataRenderType::CategoryBars`]' `style`, and a
/// complete per-bar override.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::category_bar_style")
)]
#[non_exhaustive]
pub struct CategoryBarStyle {
    /// A bar is a flat body: [`Material::supported_on_flat_body`] decides.
    pub material: Material,
    /// Logical pixels. Only the exposed end of a stack is rounded.
    pub corner_radius: f32,
    pub outline: bool,
    pub outline_width: f32,
    pub outline_color: Color,
    pub texture_strength: f32,
    pub texture_scale: f32,
    pub gloss: f32,
    /// The brightness a picked bar gains. A highlight keeps the bar's data
    /// end; it never grows or lifts the bar.
    pub emphasis_brightness: f32,
    /// A line or dot pattern over the fill and material (#790).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub pattern: Option<crate::FillPattern>,
}

impl CategoryBarStyle {
    /// The documented default, built without the `helpers` feature: the
    /// value `CategoryBarStyle::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::category_bar_style()
    }

    /// Sets [`Self::material`], for chained construction.
    pub fn with_material(mut self, material: Material) -> Self {
        self.material = material;
        self
    }

    /// Sets [`Self::corner_radius`], for chained construction.
    pub fn with_corner_radius(mut self, corner_radius: f32) -> Self {
        self.corner_radius = corner_radius;
        self
    }

    /// Sets [`Self::outline`], for chained construction.
    pub fn with_outline(mut self, outline: bool) -> Self {
        self.outline = outline;
        self
    }

    /// Sets [`Self::outline_width`], for chained construction.
    pub fn with_outline_width(mut self, outline_width: f32) -> Self {
        self.outline_width = outline_width;
        self
    }

    /// Sets [`Self::outline_color`], for chained construction.
    pub fn with_outline_color(mut self, outline_color: Color) -> Self {
        self.outline_color = outline_color;
        self
    }

    /// Sets [`Self::texture_strength`], for chained construction.
    pub fn with_texture_strength(mut self, texture_strength: f32) -> Self {
        self.texture_strength = texture_strength;
        self
    }

    /// Sets [`Self::texture_scale`], for chained construction.
    pub fn with_texture_scale(mut self, texture_scale: f32) -> Self {
        self.texture_scale = texture_scale;
        self
    }

    /// Sets [`Self::gloss`], for chained construction.
    pub fn with_gloss(mut self, gloss: f32) -> Self {
        self.gloss = gloss;
        self
    }

    /// Sets [`Self::emphasis_brightness`], for chained construction.
    pub fn with_emphasis_brightness(mut self, emphasis_brightness: f32) -> Self {
        self.emphasis_brightness = emphasis_brightness;
        self
    }

    /// Sets [`Self::pattern`], for chained construction.
    pub fn with_pattern(mut self, pattern: Option<crate::FillPattern>) -> Self {
        self.pattern = pattern;
        self
    }
}

pub(super) fn finite_in(v: f32, lo: f32, hi: f32) -> bool {
    v.is_finite() && (lo..=hi).contains(&v)
}

/// Every channel in `0..=1`, and opaque when `opaque` is set.
pub(crate) fn valid_bar_color(c: Color, opaque: bool) -> bool {
    [c.r, c.g, c.b, c.a]
        .into_iter()
        .all(|v| finite_in(v, 0.0, 1.0))
        && (!opaque || c.a == 1.0)
}

/// Whether `text` is one line of at most `max` characters.
pub(crate) fn single_line_within(text: &str, max: usize) -> bool {
    text.chars().count() <= max && !text.chars().any(char::is_control)
}

/// The farthest a value label may be dragged from where it is placed, in
/// logical pixels along either axis.
pub const MAX_VALUE_LABEL_OFFSET: f32 = 4096.0;

/// The rules of a series' value label offsets: empty, or one finite offset
/// per category of at most [`MAX_VALUE_LABEL_OFFSET`] along either axis.
pub(crate) fn validate_value_label_offsets(
    offsets: &[[f32; 2]],
    categories: usize,
) -> Result<(), crate::RuleKind> {
    if !offsets.is_empty() && offsets.len() != categories {
        return Err(crate::RuleKind::ValueLabelOffsetCount);
    }
    if offsets
        .iter()
        .flatten()
        .any(|v| !v.is_finite() || v.abs() > MAX_VALUE_LABEL_OFFSET)
    {
        return Err(crate::RuleKind::ValueLabelOffset);
    }
    Ok(())
}

/// The element id of value label `index` of series `series_id`:
/// `"series:<series_id>:label:<index>"`. The id a pick reports for a label
/// hit and the one a host passes back to drag it.
pub fn value_label_id(series_id: &str, index: usize) -> String {
    format!("series:{series_id}:label:{index}")
}

/// The series id and the label index a [`value_label_id`] names, or `None`
/// for any other string. The index is read after the last `":label:"`, so a
/// series id may itself contain one.
pub fn parse_value_label_id(id: &str) -> Option<(&str, usize)> {
    let rest = id.strip_prefix("series:")?;
    let (series_id, index) = rest.rsplit_once(":label:")?;
    if index.is_empty() || !index.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((series_id, index.parse().ok()?))
}

impl SeriesConfig {
    /// The value label offsets of a category bar, box plot, range bar or
    /// radar series (`labels.offsets`), or `None` for every other kind.
    pub fn value_label_offsets(&self) -> Option<&[[f32; 2]]> {
        match &self.render_type {
            DataRenderType::CategoryBars(CategoryBarSeries { labels, .. }) => Some(&labels.offsets),
            DataRenderType::BoxPlot(BoxSeries { labels, .. }) => Some(&labels.offsets),
            DataRenderType::RangeBars(RangeBarSeries { labels, .. }) => Some(&labels.offsets),
            DataRenderType::Radar(RadarPolygonSeries { labels, .. }) => Some(&labels.offsets),
            // A flow node series' names (#678).
            DataRenderType::Ribbon(ribbon) => ribbon.flow_labels().map(|l| l.offsets.as_slice()),
            _ => None,
        }
    }

    /// The drawn strings of a category bar, box plot, range bar or radar
    /// series' value labels (`labels.text`), or `None` for every other kind.
    pub fn value_label_text(&self) -> Option<&[String]> {
        match &self.render_type {
            DataRenderType::CategoryBars(CategoryBarSeries { labels, .. }) => Some(&labels.text),
            DataRenderType::BoxPlot(BoxSeries { labels, .. }) => Some(&labels.text),
            DataRenderType::RangeBars(RangeBarSeries { labels, .. }) => Some(&labels.text),
            DataRenderType::Radar(RadarPolygonSeries { labels, .. }) => Some(&labels.text),
            DataRenderType::Ribbon(ribbon) => ribbon.flow_labels().map(|l| l.text.as_slice()),
            _ => None,
        }
    }

    /// The drag offset of value label `index`, in logical pixels: its
    /// `labels.offsets` entry, or zero when none is stored.
    pub fn value_label_offset(&self, index: usize) -> [f32; 2] {
        self.value_label_offsets()
            .and_then(|offsets| offsets.get(index).copied())
            .unwrap_or([0.0; 2])
    }

    /// Move value label `index` of this series by `(dx, dy)` logical pixels
    /// (x right, y down): its `labels.offsets` entry grows by the delta, the
    /// list filled with zero offsets to `categories` entries on the first
    /// move. Nothing changes and the move is rejected for a series without
    /// value labels, an index past `categories`, a non-finite delta or an
    /// offset past [`MAX_VALUE_LABEL_OFFSET`]. The label's placement is the
    /// renderer's, from the pool, so there is no containment test beyond
    /// that bound.
    ///
    /// A Feynman series (#234) is rejected here: its label is named by
    /// `part` and row (D7), so it moves through
    /// [`FeynmanSeries::drag_label`](crate::feynman::FeynmanSeries::drag_label),
    /// from the selection's `PickedDataRef::FeynmanLabel { part, index }`.
    pub fn drag_value_label(
        &mut self,
        index: usize,
        categories: usize,
        dx: f32,
        dy: f32,
    ) -> crate::layout::NudgeResult {
        use crate::layout::{NudgeReject, NudgeResult};
        let reject = NudgeResult::Rejected(NudgeReject::OutOfBounds);
        let offsets = match &mut self.render_type {
            DataRenderType::CategoryBars(CategoryBarSeries { labels, .. }) => &mut labels.offsets,
            DataRenderType::BoxPlot(BoxSeries { labels, .. }) => &mut labels.offsets,
            DataRenderType::RangeBars(RangeBarSeries { labels, .. }) => &mut labels.offsets,
            DataRenderType::Radar(RadarPolygonSeries { labels, .. }) => &mut labels.offsets,
            DataRenderType::Ribbon(ribbon) => match ribbon.flow_labels_mut() {
                Some(labels) => &mut labels.offsets,
                None => return reject,
            },
            _ => return reject,
        };
        if index >= categories || !dx.is_finite() || !dy.is_finite() {
            return reject;
        }
        let [x, y] = offsets.get(index).copied().unwrap_or([0.0; 2]);
        let moved = [x + dx, y + dy];
        if moved
            .iter()
            .any(|v| !v.is_finite() || v.abs() > MAX_VALUE_LABEL_OFFSET)
        {
            return reject;
        }
        if offsets.len() != categories {
            offsets.resize(categories, [0.0; 2]);
        }
        offsets[index] = moved;
        NudgeResult::Moved
    }
}

impl CategoryBarStyle {
    /// The rules a bar style is held to at every level (series, override):
    /// a material with a look on a flat body, a corner radius in `0..=32`,
    /// an outline width in `0..=8`, an outline colour with channels in
    /// `0..=1`, texture strength and gloss in `0..=1`, a texture scale in
    /// `0.1..=8` and an emphasis brightness in `0..=0.5`.
    pub fn validate(&self) -> Result<(), crate::ConfigError> {
        self.validate_rule()
            .map_err(|kind| crate::ConfigError::chart("style", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        if !self.material.supported_on_flat_body() {
            return Err(crate::RuleKind::CategoricalChartBarMaterial);
        }
        if finite_in(self.corner_radius, 0.0, 32.0)
            && finite_in(self.outline_width, 0.0, 8.0)
            && valid_bar_color(self.outline_color, false)
            && finite_in(self.texture_strength, 0.0, 1.0)
            && finite_in(self.texture_scale, 0.1, 8.0)
            && finite_in(self.gloss, 0.0, 1.0)
            && finite_in(self.emphasis_brightness, 0.0, 0.5)
            && self
                .pattern
                .as_ref()
                .is_none_or(crate::FillPattern::is_valid)
        {
            Ok(())
        } else {
            Err(crate::RuleKind::BarStyle)
        }
    }
}

/// One bar: the id of its category and the id of its series.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CategoryBarTarget {
    pub category_id: String,
    pub series_id: String,
}

impl CategoryBarTarget {
    pub fn new(category: impl Into<String>, series: impl Into<String>) -> Self {
        Self {
            category_id: category.into(),
            series_id: series.into(),
        }
    }
}

/// A per-bar override. `None` fields keep the series' value; `style`
/// replaces the series' style whole.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct CategoryBarOverride {
    pub target: CategoryBarTarget,
    pub color: Option<Color>,
    pub style: Option<CategoryBarStyle>,
    pub labels: Option<CategoryBarLabels>,
    pub label_format: Option<CategoryBarLabelFormat>,
}

impl CategoryBarOverride {
    /// Sets [`Self::target`], for chained construction.
    pub fn with_target(mut self, target: CategoryBarTarget) -> Self {
        self.target = target;
        self
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Option<Color>) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::style`], for chained construction.
    pub fn with_style(mut self, style: Option<CategoryBarStyle>) -> Self {
        self.style = style;
        self
    }

    /// Sets [`Self::labels`], for chained construction.
    pub fn with_labels(mut self, labels: Option<CategoryBarLabels>) -> Self {
        self.labels = labels;
        self
    }

    /// Sets [`Self::label_format`], for chained construction.
    pub fn with_label_format(mut self, label_format: Option<CategoryBarLabelFormat>) -> Self {
        self.label_format = label_format;
        self
    }
}

impl CategoryBarOverride {
    pub fn new(target: CategoryBarTarget) -> Self {
        Self {
            target,
            color: None,
            style: None,
            labels: None,
            label_format: None,
        }
    }
}

/// The most characters one drawn value label may have.
pub(crate) const MAX_CATEGORY_BAR_LABEL_CHARS: usize = 160;

/// The value labels of a [`DataRenderType::CategoryBars`] series: where they
/// go, how a value is written, and the drawn text of every bar.
///
/// `text` is the string each bar shows, one per category in axis order (an
/// empty string draws nothing), or empty when the labels were not written
/// yet. The renderer never formats a value: [`format_labels`] writes `text`
/// at edit time from the values the host holds, `label_format`, `decimals`
/// and `value_suffix`.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::category_bar_series_labels")
)]
#[non_exhaustive]
pub struct CategoryBarSeriesLabels {
    pub placement: CategoryBarLabels,
    /// Fixed decimals of a written value, `0..=6`; trailing zeros are
    /// dropped.
    pub decimals: usize,
    /// Appended to a written value; one line of at most 24 characters.
    pub value_suffix: String,
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Vec::is_empty"))]
    pub text: Vec<String>,
    /// Where each label was dragged to, in logical pixels from where it is
    /// placed (x right, y down), one per category in axis order, or empty
    /// when no label was dragged. The renderer adds the offset to the
    /// label's placement on every draw; a drag writes it
    /// ([`SeriesConfig::drag_value_label`]).
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Vec::is_empty"))]
    pub offsets: Vec<[f32; 2]>,
    /// Contrast ink (#357): `[dark, light]`. When set, each label of a
    /// range bar series is drawn in whichever of the two contrasts more
    /// with what lies under it, chosen per pixel on every draw: the bar's
    /// fill (the finished or the unfinished part of a bar with progress)
    /// for a label inside its bar, the plot background for one beside it.
    /// Nothing is stored per label. `None` (the default, omitted from JSON)
    /// draws every label in the value axis' tick label colour. Only range
    /// bar series take it ([`crate::RuleKind::ContrastInkSeries`]); both
    /// colours are opaque.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub contrast_ink: Option<[Color; 2]>,
}

impl CategoryBarSeriesLabels {
    /// The documented default, built without the `helpers` feature: the
    /// value `CategoryBarSeriesLabels::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::category_bar_series_labels()
    }

    /// Sets [`Self::placement`], for chained construction.
    pub fn with_placement(mut self, placement: CategoryBarLabels) -> Self {
        self.placement = placement;
        self
    }

    /// Sets [`Self::decimals`], for chained construction.
    pub fn with_decimals(mut self, decimals: usize) -> Self {
        self.decimals = decimals;
        self
    }

    /// Sets [`Self::value_suffix`], for chained construction.
    pub fn with_value_suffix(mut self, value_suffix: String) -> Self {
        self.value_suffix = value_suffix;
        self
    }

    /// Sets [`Self::text`], for chained construction.
    pub fn with_text(mut self, text: Vec<String>) -> Self {
        self.text = text;
        self
    }

    /// Sets [`Self::offsets`], for chained construction.
    pub fn with_offsets(mut self, offsets: Vec<[f32; 2]>) -> Self {
        self.offsets = offsets;
        self
    }

    /// Sets [`Self::contrast_ink`], for chained construction.
    pub fn with_contrast_ink(mut self, contrast_ink: Option<[Color; 2]>) -> Self {
        self.contrast_ink = contrast_ink;
        self
    }
}

/// How the [`DataRenderType::CategoryBars`] series of one layer share their
/// categorical axis: `Config::bar_groups`. The property of the set of bar
/// series, not of one series. `None` there reads as the default (grouped,
/// vertical, 0.7 of the slot, 3 px apart). A [`CategoryBarMode::PercentStacked`]
/// group draws only non-negative values; a member series with a negative
/// value is refused when the group is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::bar_groups")
)]
#[non_exhaustive]
pub struct BarGroups {
    pub mode: CategoryBarMode,
    pub direction: CategoryBarDirection,
    /// Fraction of a category slot all bars of the slot cover, `0.1..=0.95`.
    pub group_width: f32,
    /// Logical pixels between grouped bars, `0..=24`.
    pub bar_gap: f32,
    /// Count the bars of this chart's overlay layers into the same slots as
    /// its base layer's (#770), so bars on the left and the right Y axis
    /// stand side by side. `false` (the default, omitted from JSON): each
    /// layer places its bars on its own. See [`Config::bar_slot`] for the
    /// rule; every bar keeps its own layer's value axis.
    ///
    /// [`Config::bar_slot`]: crate::config::Config::bar_slot
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "crate::annotation::is_false")
    )]
    pub across_layers: bool,
    /// The order of a stacked or percent stacked group's bars in each
    /// category (#671). [`StackOrder::Series`] (the default, omitted from
    /// JSON) or [`StackOrder::Ascending`]; a grouped layer ignores it.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "is_series_order")
    )]
    pub stack_order: StackOrder,
    /// The value the bars start from (#826): a grouped or superimposed bar
    /// runs from it to its value, up or down, and a stack stacks away from
    /// it. `None` (the default, omitted from JSON) is 0. Finite; refused on
    /// a [`CategoryBarMode::PercentStacked`] group and on a polar chart.
    /// The fitted value range takes it in as it takes in 0 without one.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub baseline: Option<f64>,
    /// The gap between grouped bars as a share of a bar's slot, `0..1`
    /// (#826): a slot is the group's width over its bars, and a bar takes
    /// the slot less the gap, at any plot size. When set it replaces
    /// [`Self::bar_gap`]. `None` (the default, omitted from JSON) keeps the
    /// pixel gap.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub bar_gap_fraction: Option<f32>,
}

impl BarGroups {
    /// The documented default, built without the `helpers` feature: the
    /// value `BarGroups::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::bar_groups()
    }

    /// Sets [`Self::mode`], for chained construction.
    pub fn with_mode(mut self, mode: CategoryBarMode) -> Self {
        self.mode = mode;
        self
    }

    /// Sets [`Self::direction`], for chained construction.
    pub fn with_direction(mut self, direction: CategoryBarDirection) -> Self {
        self.direction = direction;
        self
    }

    /// Sets [`Self::group_width`], for chained construction.
    pub fn with_group_width(mut self, group_width: f32) -> Self {
        self.group_width = group_width;
        self
    }

    /// Sets [`Self::bar_gap`], for chained construction.
    pub fn with_bar_gap(mut self, bar_gap: f32) -> Self {
        self.bar_gap = bar_gap;
        self
    }

    /// Sets [`Self::across_layers`], for chained construction.
    pub fn with_across_layers(mut self, across_layers: bool) -> Self {
        self.across_layers = across_layers;
        self
    }

    /// Sets [`Self::stack_order`], for chained construction.
    pub fn with_stack_order(mut self, stack_order: StackOrder) -> Self {
        self.stack_order = stack_order;
        self
    }
    /// Sets [`Self::baseline`], for chained construction (#826).
    pub fn with_baseline(mut self, baseline: Option<f64>) -> Self {
        self.baseline = baseline;
        self
    }

    /// Sets [`Self::bar_gap_fraction`], for chained construction (#826).
    pub fn with_bar_gap_fraction(mut self, fraction: Option<f32>) -> Self {
        self.bar_gap_fraction = fraction;
        self
    }

    /// The value bars start from: [`Self::baseline`], or 0.
    pub fn effective_baseline(&self) -> f64 {
        self.baseline.unwrap_or(0.0)
    }
}

impl BarGroups {
    pub fn validate(&self) -> Result<(), crate::ConfigError> {
        self.validate_rule()
            .map_err(|kind| crate::ConfigError::chart("bar_groups", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        if !(finite_in(self.group_width, 0.1, 0.95) && finite_in(self.bar_gap, 0.0, 24.0)) {
            return Err(crate::RuleKind::BarGroups);
        }
        if self
            .bar_gap_fraction
            .is_some_and(|f| !(f.is_finite() && (0.0..1.0).contains(&f)))
        {
            return Err(crate::RuleKind::BarGapFraction);
        }
        match self.baseline {
            Some(b) if !b.is_finite() => Err(crate::RuleKind::BarBaseline),
            Some(_) if self.mode == CategoryBarMode::PercentStacked => {
                Err(crate::RuleKind::BarBaselinePercent)
            }
            _ => Ok(()),
        }
    }
}

/// The fields of a [`DataRenderType::CategoryBars`] series.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct CategoryBarSeries {
    /// The fill colour of the series' bars, alpha allowed (#823).
    pub color: Color,
    /// The look of the bars: material, corner radius, outline, texture,
    /// gloss and the brightness of a picked bar.
    #[cfg_attr(
        feature = "serde",
        serde(default = "crate::defaults::category_bar_style")
    )]
    pub style: CategoryBarStyle,
    /// Where the value labels go, how values are written and the drawn
    /// text of each bar.
    #[cfg_attr(
        feature = "serde",
        serde(default = "crate::defaults::category_bar_series_labels")
    )]
    pub labels: CategoryBarSeriesLabels,
    /// What a value label says.
    #[cfg_attr(
        feature = "serde",
        serde(default = "crate::defaults::category_bar_label_format")
    )]
    pub label_format: CategoryBarLabelFormat,
    /// Sparse per-bar overrides, keyed by category id and this series'
    /// id. At most one per bar; an override's `style` replaces the
    /// series' style whole.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub overrides: Option<Vec<CategoryBarOverride>>,
    /// A letter each bar draws in place of its rectangle (#671): the
    /// bundled bold sans face's outline of the character, stretched to
    /// fill the bar, in the bar's fill colour. A sequence logo is one
    /// series per letter, stacked with [`StackOrder::Ascending`]. The bar
    /// keeps its place, pick, highlight, labels and overrides. `None` (the
    /// default, omitted from JSON) draws bars. Needs the `sequence`
    /// feature; not whitespace or a control character, and only on a
    /// rectangular chart (a character the face cannot draw is refused when
    /// the series is drawn).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub letter: Option<char>,
    /// Error bars on the bars (#902), at the middle of each bar along its
    /// value axis, from its value. `None` (the default, omitted from JSON)
    /// draws none. Only on grouped or superimposed bars of a rectangular
    /// chart.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub errors: Option<BarErrors>,
}

/// Error bars on a bar series (#902): one error column reference along the
/// bars' value axis and the error bar style, drawn at the middle of each
/// bar from its value (a category bar's value, a range bar's end), placed
/// across its slot by the bars' own layout. A bar whose value equals its
/// baseline keeps its error bar. As on every error bar, a bound that
/// equals the value (an error of 0) has no cap.
///
/// The style's colour, stem width, cap size and cap width are read; the
/// per-point style table, style index column and style overrides are
/// refused (a bar has its own per-bar overrides).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct BarErrors {
    /// The error columns: one read as ± the value, or a lower and an
    /// upper one.
    pub values: ErrorRef,
    /// The look of the error bars.
    pub style: DataErrorBarStyleConfig,
}

impl BarErrors {
    /// Error bars from `values`, drawn with `style`.
    pub fn new(values: ErrorRef, style: DataErrorBarStyleConfig) -> Self {
        Self { values, style }
    }

    /// Sets [`Self::values`], for chained construction.
    pub fn with_values(mut self, values: ErrorRef) -> Self {
        self.values = values;
        self
    }

    /// Sets [`Self::style`], for chained construction.
    pub fn with_style(mut self, style: DataErrorBarStyleConfig) -> Self {
        self.style = style;
        self
    }

    /// The `(lower, upper)` error columns: one column twice when the error
    /// is symmetric.
    pub fn columns(&self) -> (&str, &str) {
        match &self.values {
            ErrorRef::Symmetric { column } => (column, column),
            ErrorRef::Asymmetric { lower, upper } => (lower, upper),
        }
    }

    /// The rules the error bars of a bar series are held to: named
    /// columns, and one style with finite widths and cap sizes of at least
    /// 0 (no per-point style table, index column or overrides).
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        let (lower, upper) = self.columns();
        if lower.is_empty() || upper.is_empty() {
            return Err(crate::RuleKind::BarErrorsColumns);
        }
        let style = &self.style;
        let size = |v: f32| v.is_finite() && v >= 0.0;
        if !size(style.error_bar_width)
            || !size(style.error_bar_cap_size)
            || !size(style.cap_width)
            || style.error_bar_style_table.is_some()
            || style.error_bar_style_index_column.is_some()
            || style.error_bar_style_overrides.is_some()
        {
            return Err(crate::RuleKind::BarErrorsStyle);
        }
        Ok(())
    }
}

impl CategoryBarSeries {
    /// Bars in `color` with the default style, labels and label format.
    pub fn new(color: Color) -> Self {
        Self {
            color,
            style: crate::defaults::category_bar_style(),
            labels: crate::defaults::category_bar_series_labels(),
            label_format: crate::defaults::category_bar_label_format(),
            overrides: None,
            letter: None,
            errors: None,
        }
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::style`], for chained construction.
    pub fn with_style(mut self, style: CategoryBarStyle) -> Self {
        self.style = style;
        self
    }

    /// Sets [`Self::labels`], for chained construction.
    pub fn with_labels(mut self, labels: CategoryBarSeriesLabels) -> Self {
        self.labels = labels;
        self
    }

    /// Sets [`Self::label_format`], for chained construction.
    pub fn with_label_format(mut self, label_format: CategoryBarLabelFormat) -> Self {
        self.label_format = label_format;
        self
    }

    /// Sets [`Self::overrides`], for chained construction.
    pub fn with_overrides(mut self, overrides: Option<Vec<CategoryBarOverride>>) -> Self {
        self.overrides = overrides;
        self
    }

    /// Sets [`Self::letter`], for chained construction.
    pub fn with_letter(mut self, letter: Option<char>) -> Self {
        self.letter = letter;
        self
    }

    /// Sets [`Self::errors`], for chained construction.
    pub fn with_errors(mut self, errors: Option<BarErrors>) -> Self {
        self.errors = errors;
        self
    }
}

impl DataRenderType {
    /// The fields of a category bar series, or `None` for every other kind.
    pub fn category_bars(&self) -> Option<&CategoryBarSeries> {
        match self {
            DataRenderType::CategoryBars(bars) => Some(bars),
            _ => None,
        }
    }
}

impl SeriesConfig {
    /// The column of a category bar series that holds the category
    /// positions and the one that holds the values, by `direction`.
    pub fn category_bar_columns(&self, direction: CategoryBarDirection) -> (&str, &str) {
        match direction {
            CategoryBarDirection::Vertical => (&self.x_column, &self.y_column),
            CategoryBarDirection::Horizontal => (&self.y_column, &self.x_column),
        }
    }
}

/// The rules one category bar series is held to against the `categories`
/// of its axis: a colour (its alpha allowed, #823), a valid style, label decimals `0..=6`, a
/// one-line value suffix of at most 24 characters, `labels.text` empty or
/// one one-line string of at most [`MAX_CATEGORY_BAR_LABEL_CHARS`]
/// characters per category, and overrides that name one of the categories
/// and this series, at most one per bar, with a colour and a valid
/// style.
pub(crate) fn validate_category_bar_series(
    series: &SeriesConfig,
    categories: &[Category],
) -> Result<(), crate::RuleKind> {
    let Some(bars) = series.render_type.category_bars() else {
        return Ok(());
    };
    if !valid_bar_color(bars.color, false) {
        return Err(crate::RuleKind::BarColor);
    }
    bars.style.validate_rule()?;
    if bars.labels.decimals > 6 || !single_line_within(&bars.labels.value_suffix, 24) {
        return Err(crate::RuleKind::BarLabelFormat);
    }
    if bars.labels.contrast_ink.is_some() {
        return Err(crate::RuleKind::ContrastInkSeries);
    }
    if !bars.labels.text.is_empty() && bars.labels.text.len() != categories.len() {
        return Err(crate::RuleKind::BarLabelTextCount);
    }
    validate_value_label_offsets(&bars.labels.offsets, categories.len())?;
    if bars
        .labels
        .text
        .iter()
        .any(|text| !single_line_within(text, MAX_CATEGORY_BAR_LABEL_CHARS))
    {
        return Err(crate::RuleKind::BarLabel);
    }
    let overrides = bars.overrides.as_deref().unwrap_or_default();
    for (index, o) in overrides.iter().enumerate() {
        if o.target.series_id != series.series_id
            || !categories.iter().any(|c| c.id == o.target.category_id)
            || overrides[..index].iter().any(|e| e.target == o.target)
        {
            return Err(crate::RuleKind::BarOverride);
        }
        if o.color.is_some_and(|c| !valid_bar_color(c, false)) {
            return Err(crate::RuleKind::BarColor);
        }
        if let Some(style) = &o.style {
            style.validate_rule()?;
        }
    }
    if let Some(errors) = &bars.errors {
        errors.validate_rule()?;
    }
    Ok(())
}

impl crate::config::Config {
    /// The bar group options this chart draws its own category bar series
    /// with: its `bar_groups`, or the documented default when it has none
    /// (#266). The one place an omitted `bar_groups` is resolved.
    pub fn effective_bar_groups(&self) -> BarGroups {
        self.bar_groups.unwrap_or_else(crate::defaults::bar_groups)
    }

    /// The bar group options of `layer`: the `bar_groups` of the chart that
    /// draws it (the parent's for `Base` and an overlay, the subplot's own
    /// for a subplot and its overlays), or the default.
    pub fn bar_groups_of(&self, layer: crate::layer::LayerRef) -> BarGroups {
        use crate::layer::LayerRef;
        let groups = match layer {
            LayerRef::Subplot(index) | LayerRef::SubplotOverlay(index, _) => self
                .subplots
                .get(index)
                .and_then(|subplot| subplot.config.bar_groups.as_ref()),
            LayerRef::Base | LayerRef::Overlay(_) | LayerRef::Annotations => {
                self.bar_groups.as_ref()
            }
        };
        groups.copied().unwrap_or_else(crate::defaults::bar_groups)
    }

    /// The slot `series_id` takes in each category, and the slots there,
    /// when its chart counts bars across layers ([`BarGroups::across_layers`],
    /// #770): `Some((slot, slots))` for a category bar, box plot or range bar
    /// series of a chart (the parent or a subplot) whose `bar_groups` has
    /// the switch on and that has overlays; `None` otherwise, where each
    /// layer places its own bars as before.
    ///
    /// `series` is the document's whole series list, in order. Each kind
    /// keeps slots of its own: category bars, box plots (with their violins
    /// and raw points) and range bars never share them. A series' slot is
    /// its place among the series of its kind that the chart's layers draw,
    /// in list order, whichever layer owns it. Stacked and percent stacked
    /// category bars take one slot per layer that holds them, ordered by
    /// each layer's first bar series; each layer still stacks only its own
    /// series on its own value axis. Walks the list; stores nothing.
    pub fn bar_slot<'s, I>(&self, series: I, series_id: &str) -> Option<(usize, usize)>
    where
        I: IntoIterator<Item = &'s SeriesConfig>,
        I::IntoIter: Clone,
    {
        use crate::layer::LayerRef;
        let layer = self.layer_of_series(series_id);
        if !self.bar_groups_of(layer).across_layers {
            return None;
        }
        let (subplot, overlays) = match layer {
            LayerRef::Base | LayerRef::Overlay(_) => (None, self.overlays.len()),
            LayerRef::Subplot(index) | LayerRef::SubplotOverlay(index, _) => {
                (Some(index), self.subplots.get(index)?.config.overlays.len())
            }
            LayerRef::Annotations => return None,
        };
        if overlays == 0 {
            return None;
        }
        let series = series.into_iter();
        let kind = series
            .clone()
            .find(|s| s.series_id == series_id)
            .and_then(SlotKind::of)?;
        // The chart's layers: its base layer, then its overlays.
        let layer_at = |k: usize| match (subplot, k) {
            (None, 0) => LayerRef::Base,
            (None, k) => LayerRef::Overlay(k - 1),
            (Some(index), 0) => LayerRef::Subplot(index),
            (Some(index), k) => LayerRef::SubplotOverlay(index, k - 1),
        };
        let members = series
            .filter(move |s| SlotKind::of(s) == Some(kind))
            .map(|s| (s, self.layer_of_series(&s.series_id)))
            .filter(move |(_, l)| (0..=overlays).any(|k| layer_at(k) == *l));
        let stacked = kind == SlotKind::CategoryBars
            && self.bar_groups_of(layer).mode != CategoryBarMode::Grouped;
        if stacked {
            // One slot per layer holding bars, by its first bar series.
            let first = |of: LayerRef| members.clone().position(|(_, l)| l == of);
            let own = first(layer)?;
            let (mut slot, mut slots) = (0, 0);
            for k in 0..=overlays {
                if let Some(at) = first(layer_at(k)) {
                    slots += 1;
                    slot += usize::from(at < own);
                }
            }
            return Some((slot, slots));
        }
        let mut slot = None;
        let mut slots = 0;
        for (s, _) in members {
            if slot.is_none() && s.series_id == series_id {
                slot = Some(slots);
            }
            slots += 1;
        }
        Some((slot?, slots))
    }

    /// [`BarGroups::across_layers`] on a chart (the parent or a subplot)
    /// with an overlay that has an X axis of its own (`link_x` off) and
    /// holds category bars, box plots or range bars: refused, since that
    /// layer's categories are its own and cannot share the base layer's
    /// slots.
    fn validate_bar_layers(&self, series: &[SeriesConfig]) -> Result<(), crate::RuleKind> {
        let charts = std::iter::once(self).chain(self.subplots.iter().map(|s| &s.config));
        for chart in charts {
            if !chart.effective_bar_groups().across_layers {
                continue;
            }
            let own_x = chart.overlays.iter().filter(|overlay| !overlay.link_x);
            for overlay in own_x {
                if series
                    .iter()
                    .any(|s| SlotKind::of(s).is_some() && overlay.owns_series(&s.series_id))
                {
                    return Err(crate::RuleKind::BarLayersOwnX);
                }
            }
        }
        Ok(())
    }

    /// The rules the category bar series of a chart are held to, with the
    /// series list it draws.
    ///
    /// Every `bar_groups` (the chart's and each subplot's) passes
    /// [`BarGroups::validate`]. The [`DataRenderType::CategoryBars`] series
    /// of one layer are its bar group: any number of them, each
    /// with its own value column, drawn against a categorical axis
    /// (`bottom_x` for vertical bars, `left_y` for horizontal ones) and a
    /// linear numeric value axis, with any number of bars,
    /// and each series passes [`validate_category_bar_series`] against the
    /// axis' categories. Horizontal bars cannot sit on an overlay layer,
    /// whose own axis is a value axis on y. On a polar chart the bars are
    /// a rose (#133): wedges of the categorical angle axis (`bottom_x`)
    /// along the linear radius axis, so the group is vertical. Whether a
    /// column holds one value per category is data: the renderer checks it
    /// against the pool when it prepares.
    pub(crate) fn validate_category_bars(
        &self,
        series: &[SeriesConfig],
    ) -> Result<(), crate::RuleKind> {
        use crate::layer::LayerRef;
        if let Some(groups) = &self.bar_groups {
            groups.validate_rule()?;
        }
        for subplot in &self.subplots {
            if let Some(groups) = &subplot.config.bar_groups {
                groups.validate_rule()?;
            }
        }
        // Without the `bar` feature `validate_series` has refused every
        // category bar already (#620).
        if !cfg!(feature = "bar") {
            return Ok(());
        }
        self.validate_bar_layers(series)?;
        let bars = || {
            series
                .iter()
                .filter(|s| s.render_type.category_bars().is_some())
        };
        if bars().next().is_none() {
            return Ok(());
        }
        for layer in self.panel_layers() {
            let members = || bars().filter(|s| self.layer_of_series(&s.series_id) == layer);
            if members().next().is_none() {
                continue;
            }
            let groups = self.bar_groups_of(layer);
            let horizontal = groups.direction == CategoryBarDirection::Horizontal;
            let overlay = matches!(layer, LayerRef::Overlay(_) | LayerRef::SubplotOverlay(..));
            if horizontal && overlay {
                return Err(crate::RuleKind::HorizontalBarsOnOverlay);
            }
            // The axes as the layer draws them: a subplot with its links.
            let subplot = match layer {
                LayerRef::Subplot(index) | LayerRef::SubplotOverlay(index, _) => {
                    self.subplot_config(index)
                }
                LayerRef::Base | LayerRef::Overlay(_) | LayerRef::Annotations => None,
            };
            let chart = subplot.as_ref().unwrap_or(self);
            if horizontal && chart.polar().is_some() {
                return Err(crate::RuleKind::RoseDirection);
            }
            if groups.baseline.is_some() && chart.polar().is_some() {
                return Err(crate::RuleKind::RoseBaseline);
            }
            // The axes the layer's series are scaled by: an overlay's own
            // or, linked, its chart's.
            let (x_axis, y_axis) = chart.scaling_axes(match layer {
                LayerRef::Overlay(index) | LayerRef::SubplotOverlay(_, index) => Some(index),
                _ => None,
            });
            let (category_axis, value_axis) = if horizontal {
                (y_axis, x_axis)
            } else {
                (x_axis, y_axis)
            };
            let Some(categories) = category_axis.categories.as_deref() else {
                return Err(crate::RuleKind::CategoryBarsAxis);
            };
            if value_axis.categories.is_some() || value_axis.scale != AxisScale::Linear {
                return Err(crate::RuleKind::CategoryBarsValueAxis);
            }
            for (k, item) in members().enumerate() {
                validate_category_bar_series(item, categories)?;
                // Error bars stand on a bar's value (#902): a stack's
                // parts and a percent share have none of their own.
                if item
                    .render_type
                    .category_bars()
                    .is_some_and(|b| b.errors.is_some())
                {
                    if matches!(
                        groups.mode,
                        CategoryBarMode::Stacked | CategoryBarMode::PercentStacked
                    ) {
                        return Err(crate::RuleKind::BarErrorsStacked);
                    }
                    if chart.polar().is_some() {
                        return Err(crate::RuleKind::BarErrorsPolar);
                    }
                }
                if let Some(letter) = item.render_type.category_bars().and_then(|b| b.letter) {
                    if cfg!(not(feature = "sequence")) {
                        return Err(crate::RuleKind::FeatureDisabled {
                            feature: "sequence".into(),
                        });
                    }
                    if letter.is_whitespace() || letter.is_control() || chart.polar().is_some() {
                        return Err(crate::RuleKind::CategoryBarLetter);
                    }
                }
                let (_, values) = item.category_bar_columns(groups.direction);
                if members()
                    .take(k)
                    .any(|earlier| earlier.category_bar_columns(groups.direction).1 == values)
                {
                    return Err(crate::RuleKind::CategoryBarsValueColumns);
                }
            }
        }
        Ok(())
    }
}

/// The kinds of series that take bar slots (#770), each with slots of its
/// own.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SlotKind {
    CategoryBars,
    BoxPlots,
    RangeBars,
}

impl SlotKind {
    fn of(series: &SeriesConfig) -> Option<Self> {
        let rt = &series.render_type;
        if rt.category_bars().is_some() {
            Some(Self::CategoryBars)
        } else if rt.box_plot().is_some() {
            Some(Self::BoxPlots)
        } else if rt.range_bars().is_some() {
            Some(Self::RangeBars)
        } else {
            None
        }
    }
}

/// Write `labels.text` of every [`DataRenderType::CategoryBars`] series in
/// `series` from the values the host holds for it: the edit-time helper
/// the renderer relies on, since it never formats a value.
///
/// `value(k, i)` is the value of category `i` of the `k`-th category bar
/// series in `series` (`None` for a missing bar). `categories` are the
/// axis' categories, whose order the text follows. A bar's text follows its
/// override's `label_format`, else the series' one: the value with
/// `labels.decimals` fixed decimals (trailing zeros dropped) and
/// `labels.value_suffix`, its share of the category total, both, or the
/// category label with the value. The share is that of the bars of all the
/// category bar series in `series` at that category, and reads `—` where a
/// category has a negative value or no positive total. A missing bar's text
/// is empty. Other series are left alone.
pub fn format_labels(
    series: &mut [SeriesConfig],
    categories: &[Category],
    value: impl Fn(usize, usize) -> Option<f64>,
) {
    let members = series
        .iter()
        .filter(|s| s.render_type.category_bars().is_some())
        .count();
    let share = |k: usize, i: usize| -> Option<f64> {
        let v = value(k, i)?;
        // Normalize before summing so the shares stay finite even when the
        // raw total overflows.
        let mut max = 0.0f64;
        let mut negative = false;
        for m in 0..members {
            if let Some(x) = value(m, i) {
                max = max.max(x);
                negative |= x < 0.0;
            }
        }
        if negative || max <= 0.0 {
            return None;
        }
        let total: f64 = (0..members)
            .filter_map(|m| value(m, i))
            .map(|x| x / max)
            .sum();
        (total > 0.0).then(|| v / max / total * 100.0)
    };
    let mut k = 0;
    for item in series.iter_mut() {
        let series_id = item.series_id.clone();
        let DataRenderType::CategoryBars(CategoryBarSeries {
            labels,
            label_format,
            overrides,
            ..
        }) = &mut item.render_type
        else {
            continue;
        };
        let number = crate::format::PlainNumberFormat::fixed(labels.decimals, true);
        labels.text.clear();
        for (i, category) in categories.iter().enumerate() {
            let Some(v) = value(k, i) else {
                labels.text.push(String::new());
                continue;
            };
            let format = overrides
                .as_deref()
                .unwrap_or(&[])
                .iter()
                .find(|o| o.target.series_id == series_id && o.target.category_id == category.id)
                .and_then(|o| o.label_format)
                .unwrap_or(*label_format);
            let written = format!("{}{}", number.format(v), labels.value_suffix);
            let percent = share(k, i)
                .map(|p| format!("{}%", number.format(p)))
                .unwrap_or_else(|| "—".into());
            labels.text.push(match format {
                CategoryBarLabelFormat::Value => written,
                CategoryBarLabelFormat::Percent => percent,
                CategoryBarLabelFormat::ValuePercent => format!("{written} ({percent})"),
                CategoryBarLabelFormat::CategoryValue => {
                    format!("{}: {written}", category.label)
                }
            });
        }
        k += 1;
    }
}

/// Without the `bar` feature every bar kind (histogram, category bars, box
/// plot, range bars and range links) is refused by name (#620).
#[cfg(all(test, feature = "helpers", not(feature = "bar")))]
#[test]
fn a_bar_series_is_refused_without_the_feature() {
    let config = crate::defaults::config();
    for item in [
        SeriesConfig::histogram("h", "edges", "counts"),
        SeriesConfig::category_bars("c", "positions", "values"),
        SeriesConfig::box_plot("b", "positions", "records"),
        SeriesConfig::range_bars("r", "positions", "start", "end"),
        SeriesConfig::range_links("l", "r", [(0, 1)]),
    ] {
        let error = config
            .validate_series(std::slice::from_ref(&item))
            .unwrap_err();
        assert_eq!(error.series_id.as_deref(), Some(item.series_id.as_str()));
        assert_eq!(
            error.kind,
            crate::RuleKind::FeatureDisabled {
                feature: "bar".into()
            }
        );
    }
}

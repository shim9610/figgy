//! Box plots, violins and their raw points.

use super::*;

// ───── Box plots ─────

/// One box: the id of its category and the id of its series.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BoxPlotTarget {
    pub category_id: String,
    pub series_id: String,
}

impl BoxPlotTarget {
    pub fn new(category: impl Into<String>, series: impl Into<String>) -> Self {
        Self {
            category_id: category.into(),
            series_id: series.into(),
        }
    }
}

/// Which value labels a box shows: none, its median, or its median and its
/// sample count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum BoxPlotLabels {
    None,
    Median,
    MedianAndCount,
}

/// The shape of a box's outlier markers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum BoxOutlierShape {
    Circle,
    Square,
}

impl BoxOutlierShape {
    /// One value of every variant, in declaration order, with placeholder
    /// payloads: the list the renderer's tests drive through each `match`
    /// that takes a wildcard arm outside this crate. Not a host API (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[Self::Circle, Self::Square];
}

/// [`BoxOutlierShape::ALL`] lists every variant once, in declaration order. A new
/// variant fails to compile here until it is added to `ALL` and given the
/// next position, and `ARMS` counts the arms (#551).
#[cfg(test)]
#[test]
fn box_outlier_shape_all_lists_every_variant() {
    const ARMS: usize = 2;
    let position = |value: &BoxOutlierShape| match value {
        BoxOutlierShape::Circle => 0,
        BoxOutlierShape::Square => 1,
    };
    let positions: Vec<usize> = BoxOutlierShape::ALL.iter().map(position).collect();
    assert_eq!(positions, (0..ARMS).collect::<Vec<_>>());
}

/// The look of a box: [`DataRenderType::BoxPlot`]'s `style`, and a complete
/// per-box override. Widths and sizes are logical pixels.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::box_plot_style")
)]
#[non_exhaustive]
pub struct BoxPlotStyle {
    /// A box is a flat body: [`Material::supported_on_flat_body`] decides.
    pub material: Material,
    /// Logical pixels, capped at 3 and at half the actual box extent.
    pub corner_radius: f32,
    pub outline: bool,
    pub outline_width: f32,
    pub outline_color: Color,
    pub median_width: f32,
    pub median_color: Color,
    /// The median line's dash pattern (#901): `Solid` by default and left
    /// out of JSON at that default.
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::defaults::line_style_preset",
            skip_serializing_if = "crate::line::LineStylePreset::is_solid"
        )
    )]
    pub median_line_style: crate::line::LineStylePreset,
    pub whisker_width: f32,
    pub whisker_color: Color,
    pub caps: bool,
    /// The cap's length as a share of the box thickness.
    pub cap_ratio: f32,
    /// Notch the box at the median's confidence interval (`ci_low`,
    /// `ci_high`); a box without one is drawn plain.
    pub notched: bool,
    /// The notch's depth as a share of the box thickness.
    pub notch_depth: f32,
    pub show_mean: bool,
    pub mean_size: f32,
    pub mean_color: Color,
    pub show_outliers: bool,
    pub outlier_size: f32,
    pub outlier_color: Color,
    pub outlier_shape: BoxOutlierShape,
    pub outlier_filled: bool,
    pub texture_strength: f32,
    pub texture_scale: f32,
    pub gloss: f32,
    /// The brightness a picked box gains.
    pub emphasis_brightness: f32,
    /// A line or dot pattern over the fill and material (#790).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub pattern: Option<crate::FillPattern>,
}

impl BoxPlotStyle {
    /// The documented default, built without the `helpers` feature: the
    /// value `BoxPlotStyle::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::box_plot_style()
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

    /// Sets [`Self::median_width`], for chained construction.
    pub fn with_median_width(mut self, median_width: f32) -> Self {
        self.median_width = median_width;
        self
    }

    /// Sets [`Self::median_color`], for chained construction.
    pub fn with_median_color(mut self, median_color: Color) -> Self {
        self.median_color = median_color;
        self
    }

    /// Sets [`Self::median_line_style`], for chained construction (#901).
    pub fn with_median_line_style(
        mut self,
        median_line_style: crate::line::LineStylePreset,
    ) -> Self {
        self.median_line_style = median_line_style;
        self
    }

    /// Sets [`Self::whisker_width`], for chained construction.
    pub fn with_whisker_width(mut self, whisker_width: f32) -> Self {
        self.whisker_width = whisker_width;
        self
    }

    /// Sets [`Self::whisker_color`], for chained construction.
    pub fn with_whisker_color(mut self, whisker_color: Color) -> Self {
        self.whisker_color = whisker_color;
        self
    }

    /// Sets [`Self::caps`], for chained construction.
    pub fn with_caps(mut self, caps: bool) -> Self {
        self.caps = caps;
        self
    }

    /// Sets [`Self::cap_ratio`], for chained construction.
    pub fn with_cap_ratio(mut self, cap_ratio: f32) -> Self {
        self.cap_ratio = cap_ratio;
        self
    }

    /// Sets [`Self::notched`], for chained construction.
    pub fn with_notched(mut self, notched: bool) -> Self {
        self.notched = notched;
        self
    }

    /// Sets [`Self::notch_depth`], for chained construction.
    pub fn with_notch_depth(mut self, notch_depth: f32) -> Self {
        self.notch_depth = notch_depth;
        self
    }

    /// Sets [`Self::show_mean`], for chained construction.
    pub fn with_show_mean(mut self, show_mean: bool) -> Self {
        self.show_mean = show_mean;
        self
    }

    /// Sets [`Self::mean_size`], for chained construction.
    pub fn with_mean_size(mut self, mean_size: f32) -> Self {
        self.mean_size = mean_size;
        self
    }

    /// Sets [`Self::mean_color`], for chained construction.
    pub fn with_mean_color(mut self, mean_color: Color) -> Self {
        self.mean_color = mean_color;
        self
    }

    /// Sets [`Self::show_outliers`], for chained construction.
    pub fn with_show_outliers(mut self, show_outliers: bool) -> Self {
        self.show_outliers = show_outliers;
        self
    }

    /// Sets [`Self::outlier_size`], for chained construction.
    pub fn with_outlier_size(mut self, outlier_size: f32) -> Self {
        self.outlier_size = outlier_size;
        self
    }

    /// Sets [`Self::outlier_color`], for chained construction.
    pub fn with_outlier_color(mut self, outlier_color: Color) -> Self {
        self.outlier_color = outlier_color;
        self
    }

    /// Sets [`Self::outlier_shape`], for chained construction.
    pub fn with_outlier_shape(mut self, outlier_shape: BoxOutlierShape) -> Self {
        self.outlier_shape = outlier_shape;
        self
    }

    /// Sets [`Self::outlier_filled`], for chained construction.
    pub fn with_outlier_filled(mut self, outlier_filled: bool) -> Self {
        self.outlier_filled = outlier_filled;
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

impl BoxPlotStyle {
    /// The rules a box style is held to at every level (series, override):
    /// a material with a look on a flat body, a corner radius in `0..=3`,
    /// outline, median and whisker widths in `0..=8`, a cap ratio in `0..=1`,
    /// a notch depth in `0..=0.45`, mean and outlier sizes in `1..=24`,
    /// texture strength and gloss in `0..=1`, a texture scale in `0.1..=8`,
    /// an emphasis brightness in `0..=0.5` and colours with channels in
    /// `0..=1`.
    pub fn validate(&self) -> Result<(), crate::ConfigError> {
        self.validate_rule()
            .map_err(|kind| crate::ConfigError::chart("style", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        let Self {
            material,
            corner_radius,
            outline: _,
            outline_width,
            outline_color,
            median_width,
            median_color,
            // Every preset is drawable.
            median_line_style: _,
            whisker_width,
            whisker_color,
            caps: _,
            cap_ratio,
            notched: _,
            notch_depth,
            show_mean: _,
            mean_size,
            mean_color,
            show_outliers: _,
            outlier_size,
            outlier_color,
            outlier_shape: _,
            outlier_filled: _,
            texture_strength,
            texture_scale,
            gloss,
            emphasis_brightness,
            pattern,
        } = self;
        if !material.supported_on_flat_body() {
            return Err(crate::RuleKind::BoxMaterial);
        }
        if finite_in(*corner_radius, 0.0, 3.0)
            && finite_in(*outline_width, 0.0, 8.0)
            && finite_in(*median_width, 0.0, 8.0)
            && finite_in(*whisker_width, 0.0, 8.0)
            && finite_in(*cap_ratio, 0.0, 1.0)
            && finite_in(*notch_depth, 0.0, 0.45)
            && finite_in(*mean_size, 1.0, 24.0)
            && finite_in(*outlier_size, 1.0, 24.0)
            && finite_in(*texture_strength, 0.0, 1.0)
            && finite_in(*texture_scale, 0.1, 8.0)
            && finite_in(*gloss, 0.0, 1.0)
            && finite_in(*emphasis_brightness, 0.0, 0.5)
            && [
                *outline_color,
                *median_color,
                *whisker_color,
                *mean_color,
                *outlier_color,
            ]
            .into_iter()
            .all(|c| valid_bar_color(c, false))
            && pattern.as_ref().is_none_or(crate::FillPattern::is_valid)
        {
            Ok(())
        } else {
            Err(crate::RuleKind::BoxStyle)
        }
    }
}

/// A per-box override. `None` fields keep the series' value; `style`
/// replaces the series' style whole.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct BoxPlotOverride {
    pub target: BoxPlotTarget,
    pub color: Option<Color>,
    pub style: Option<BoxPlotStyle>,
    pub labels: Option<BoxPlotLabels>,
    /// The violin of this box's category, both halves (#796): its outline
    /// and, when set, its fill (`None` keeps [`Self::color`], then the
    /// half's own fill). `None` (omitted from JSON) keeps the halves'
    /// styles, with [`Self::color`] as the fill and [`Self::style`]'s
    /// outline as the outline when they are set. A series without a violin
    /// ignores it.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub violin: Option<ViolinStyle>,
    /// On a numeric position axis (#900), the box's row in the series'
    /// positions column; [`Self::target`]'s `category_id` is then empty.
    /// `None` (omitted from JSON) on a categorical axis, where the target
    /// names the box's category.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub row: Option<u64>,
}

impl BoxPlotOverride {
    /// Sets [`Self::target`], for chained construction.
    pub fn with_target(mut self, target: BoxPlotTarget) -> Self {
        self.target = target;
        self
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Option<Color>) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::style`], for chained construction.
    pub fn with_style(mut self, style: Option<BoxPlotStyle>) -> Self {
        self.style = style;
        self
    }

    /// Sets [`Self::labels`], for chained construction.
    pub fn with_labels(mut self, labels: Option<BoxPlotLabels>) -> Self {
        self.labels = labels;
        self
    }

    /// Sets [`Self::violin`], for chained construction.
    pub fn with_violin(mut self, violin: Option<ViolinStyle>) -> Self {
        self.violin = violin;
        self
    }

    /// Sets [`Self::row`], for chained construction.
    pub fn with_row(mut self, row: Option<u64>) -> Self {
        self.row = row;
        self
    }
}

impl BoxPlotOverride {
    pub fn new(target: BoxPlotTarget) -> Self {
        Self {
            target,
            color: None,
            style: None,
            labels: None,
            violin: None,
            row: None,
        }
    }
}

/// The violin of a [`DataRenderType::BoxPlot`] series: one body per
/// category drawn from the host's density curves, behind a box narrowed to
/// `box_width` of the slot.
///
/// The host computes the density (a KDE evaluated on its own grid): the
/// renderer draws the curve it is given, scaled to the slot by each half's
/// `density_scale`, and estimates nothing.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct Violin {
    pub body: ViolinBody,
    /// The share of the slot's thickness the box takes, `0..=1`, centred on
    /// the member's middle; 0 hides the box.
    #[cfg_attr(
        feature = "serde",
        serde(default = "crate::defaults::violin_box_width")
    )]
    pub box_width: f32,
}

impl Violin {
    /// Sets [`Self::body`], for chained construction.
    pub fn with_body(mut self, body: ViolinBody) -> Self {
        self.body = body;
        self
    }

    /// Sets [`Self::box_width`], for chained construction.
    pub fn with_box_width(mut self, box_width: f32) -> Self {
        self.box_width = box_width;
        self
    }
}

impl Violin {
    /// The box takes a quarter of the slot by default.
    pub(crate) const DEFAULT_BOX_WIDTH: f32 = crate::defaults::violin_box_width();

    /// A violin of `body` with the default box width.
    pub fn new(body: ViolinBody) -> Self {
        Self {
            body,
            box_width: Self::DEFAULT_BOX_WIDTH,
        }
    }

    /// The halves the violin draws, low side first: a symmetric body's one
    /// half drawn on both sides, or each present half of a split one.
    pub fn halves(&self) -> impl Iterator<Item = (ViolinSide, &ViolinHalf)> {
        let (both, low, high) = match &self.body {
            ViolinBody::Symmetric(half) => (Some(half), None, None),
            ViolinBody::Split { low, high } => (None, low.as_ref(), high.as_ref()),
        };
        both.map(|h| (ViolinSide::Both, h))
            .into_iter()
            .chain(low.map(|h| (ViolinSide::Low, h)))
            .chain(high.map(|h| (ViolinSide::High, h)))
    }
}

/// The shape of a violin: one curve mirrored about the category position,
/// or a curve per side whose halves differ (a split violin, or a
/// raincloud's half violin with the points on the other side).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum ViolinBody {
    /// One curve drawn on both sides: one scale and one style.
    Symmetric(ViolinHalf),
    /// A curve per side, at least one: `low` below the category position
    /// (left of a vertical violin, under a horizontal one), `high` above
    /// it.
    Split {
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        low: Option<ViolinHalf>,
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        high: Option<ViolinHalf>,
    },
}

/// Which side of the category position a violin half is drawn on. A pick
/// and a selection of a split violin's half name it (`Low` or `High` in
/// [`PickedDataRef::HistogramBin`](crate::config::PickedDataRef::HistogramBin)'s
/// `half`); a symmetric body is `Both` and is never named there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ViolinSide {
    /// A symmetric body, mirrored.
    Both,
    Low,
    High,
}

/// One density curve of a violin.
///
/// `curve` is a ragged column with one group per category: the positions
/// along the value axis the host evaluated its density at, ascending
/// within a group. `density` is a plain column index-aligned with the
/// curve's values: the density at each position, drawn as the half width.
/// A group that does not ascend draws its segments as given and picks
/// undefined; a NaN breaks the outline.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct ViolinHalf {
    pub curve: ColumnId,
    pub density: ColumnId,
    /// The density drawn at the full half width of the slot; a larger
    /// density is drawn wider. Finite and positive ([`Self::fit_density_scale`]).
    pub density_scale: f64,
    #[cfg_attr(feature = "serde", serde(default = "crate::defaults::violin_style"))]
    pub style: ViolinStyle,
}

impl ViolinHalf {
    /// A half drawn from the `curve` and `density` columns at `density_scale`,
    /// in the default [`ViolinStyle`].
    pub fn new(
        curve: impl Into<ColumnId>,
        density: impl Into<ColumnId>,
        density_scale: f64,
    ) -> Self {
        Self {
            curve: curve.into(),
            density: density.into(),
            density_scale,
            style: crate::defaults::violin_style(),
        }
    }

    /// Sets [`Self::curve`], for chained construction.
    pub fn with_curve(mut self, curve: ColumnId) -> Self {
        self.curve = curve;
        self
    }

    /// Sets [`Self::density`], for chained construction.
    pub fn with_density(mut self, density: ColumnId) -> Self {
        self.density = density;
        self
    }

    /// Sets [`Self::density_scale`], for chained construction.
    pub fn with_density_scale(mut self, density_scale: f64) -> Self {
        self.density_scale = density_scale;
        self
    }

    /// Sets [`Self::style`], for chained construction.
    pub fn with_style(mut self, style: ViolinStyle) -> Self {
        self.style = style;
        self
    }
}

impl ViolinHalf {
    /// Set `density_scale` to `max`, typically the density column's maximum
    /// statistic, so the widest point of the series fills the half slot.
    ///
    /// A display helper, like [`PointSizeMap::fit_domain`]: it writes one
    /// value. A non-finite or non-positive `max` leaves the scale unchanged
    /// and returns `false`.
    pub fn fit_density_scale(&mut self, max: f64) -> bool {
        if !max.is_finite() || max <= 0.0 {
            return false;
        }
        self.density_scale = max;
        true
    }
}

/// The look of a violin half. Widths are logical pixels.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::violin_style")
)]
#[non_exhaustive]
pub struct ViolinStyle {
    /// The fill, alpha allowed (#823); `None` takes the series' colour (or a box
    /// override's, for its category).
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub fill: Option<Color>,
    pub outline: bool,
    pub outline_width: f32,
    pub outline_color: Color,
    /// A line or dot pattern over the fill (#901), as a box's
    /// [`BoxPlotStyle::pattern`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub pattern: Option<crate::FillPattern>,
}

impl ViolinStyle {
    /// The outline is 0 to 8 logical pixels wide in an opaque colour, and
    /// the fill any alpha (#823).
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        if !finite_in(self.outline_width, 0.0, 8.0)
            || !valid_bar_color(self.outline_color, false)
            || self.fill.is_some_and(|c| !valid_bar_color(c, false))
        {
            return Err(crate::RuleKind::ViolinOutline);
        }
        if !self
            .pattern
            .as_ref()
            .is_none_or(crate::FillPattern::is_valid)
        {
            return Err(crate::RuleKind::ViolinPattern);
        }
        Ok(())
    }

    /// The documented default, built without the `helpers` feature: the
    /// value `ViolinStyle::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::violin_style()
    }

    /// Sets [`Self::fill`], for chained construction.
    pub fn with_fill(mut self, fill: Option<Color>) -> Self {
        self.fill = fill;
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

    /// Sets [`Self::pattern`], for chained construction (#901).
    pub fn with_pattern(mut self, pattern: Option<crate::FillPattern>) -> Self {
        self.pattern = pattern;
        self
    }
}

/// The raw points of a [`DataRenderType::BoxPlot`] series: one marker per
/// row of two plain columns, at its category's slot, jittered across it.
///
/// `positions` holds each point's category position (the index the
/// series' `x_column` uses) and `values` its value. The jitter is the
/// renderer's: a hash of the point's index, the same on every draw and
/// pick, so a point never moves while the chart is panned or exported.
/// There is no limit on the number of points.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct BoxPoints {
    pub positions: ColumnId,
    pub values: ColumnId,
    #[cfg_attr(
        feature = "serde",
        serde(default = "crate::defaults::box_points_style")
    )]
    pub style: BoxPointsStyle,
}

impl BoxPoints {
    /// Raw points from the `positions` and `values` columns in the default
    /// [`BoxPointsStyle`].
    pub fn new(positions: impl Into<ColumnId>, values: impl Into<ColumnId>) -> Self {
        Self {
            positions: positions.into(),
            values: values.into(),
            style: crate::defaults::box_points_style(),
        }
    }

    /// Sets [`Self::positions`], for chained construction.
    pub fn with_positions(mut self, positions: ColumnId) -> Self {
        self.positions = positions;
        self
    }

    /// Sets [`Self::values`], for chained construction.
    pub fn with_values(mut self, values: ColumnId) -> Self {
        self.values = values;
        self
    }

    /// Sets [`Self::style`], for chained construction.
    pub fn with_style(mut self, style: BoxPointsStyle) -> Self {
        self.style = style;
        self
    }
}

/// The look and the placement of a box plot's raw points. Sizes are
/// logical pixels; `jitter` and `offset` are shares of the half slot.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::box_points_style")
)]
#[non_exhaustive]
pub struct BoxPointsStyle {
    pub color: Color,
    /// The marker's diameter, `1..=24`.
    pub size: f32,
    pub shape: BoxOutlierShape,
    pub filled: bool,
    /// How far a point may move from its centre line, `0..=1` of the half
    /// slot, spread evenly on both sides.
    pub jitter: f32,
    /// Where the centre line sits from the member's middle, `-1..=1` of the
    /// half slot: negative on the low side, positive on the high side.
    pub offset: f32,
}

impl BoxPointsStyle {
    /// The documented default, built without the `helpers` feature: the
    /// value `BoxPointsStyle::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::box_points_style()
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::size`], for chained construction.
    pub fn with_size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    /// Sets [`Self::shape`], for chained construction.
    pub fn with_shape(mut self, shape: BoxOutlierShape) -> Self {
        self.shape = shape;
        self
    }

    /// Sets [`Self::filled`], for chained construction.
    pub fn with_filled(mut self, filled: bool) -> Self {
        self.filled = filled;
        self
    }

    /// Sets [`Self::jitter`], for chained construction.
    pub fn with_jitter(mut self, jitter: f32) -> Self {
        self.jitter = jitter;
        self
    }

    /// Sets [`Self::offset`], for chained construction.
    pub fn with_offset(mut self, offset: f32) -> Self {
        self.offset = offset;
        self
    }
}

/// The most characters one drawn box label may have.
pub(crate) const MAX_BOX_PLOT_LABEL_CHARS: usize = 160;

/// The value labels of a [`DataRenderType::BoxPlot`] series: which labels
/// its boxes show, how a value is written, and the drawn text of every box.
///
/// `text` is the string each box shows, one per category in axis order (an
/// empty string draws nothing), or empty when the labels were not written.
/// The median and the sample count are per-box data the configuration does
/// not hold, so the renderer never writes this text: a host that uploads
/// its own records writes it (for example with
/// [`format_box_plot_labels`] from the statistics it holds), and
/// `Config::from_boxplot` writes it from the document's summaries.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::box_plot_series_labels")
)]
#[non_exhaustive]
pub struct BoxPlotSeriesLabels {
    pub placement: BoxPlotLabels,
    /// Fixed decimals of a written median, `0..=6`.
    pub decimals: usize,
    /// Appended to a written median; one line of at most 24 characters.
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
}

impl BoxPlotSeriesLabels {
    /// The documented default, built without the `helpers` feature: the
    /// value `BoxPlotSeriesLabels::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::box_plot_series_labels()
    }

    /// Sets [`Self::placement`], for chained construction.
    pub fn with_placement(mut self, placement: BoxPlotLabels) -> Self {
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
}

/// The fields of a [`DataRenderType::BoxPlot`] series.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct BoxSeries {
    /// The fill colour of the series' boxes, alpha allowed (#823).
    pub color: Color,
    /// The look of the boxes and their parts.
    #[cfg_attr(feature = "serde", serde(default = "crate::defaults::box_plot_style"))]
    pub style: BoxPlotStyle,
    /// Which labels the boxes show, how a median is written and the
    /// drawn text of each box.
    #[cfg_attr(
        feature = "serde",
        serde(default = "crate::defaults::box_plot_series_labels")
    )]
    pub labels: BoxPlotSeriesLabels,
    /// The ragged column of the outliers, one group per category.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub outliers: Option<ColumnId>,
    /// Sparse per-box overrides, keyed by category id and this series'
    /// id. At most one per box; an override's `style` replaces the
    /// series' style whole.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub overrides: Option<Vec<BoxPlotOverride>>,
    /// The violin drawn behind each box: a host density curve per
    /// category, mirrored or one per side ([`Violin`]). With a violin,
    /// an empty `y_column` draws no box.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub violin: Option<Violin>,
    /// The raw points drawn beside each box, jittered across the slot
    /// ([`BoxPoints`]): a raincloud with a one-sided violin.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub points: Option<BoxPoints>,
    /// The slot of one box along a linear numeric position axis, in data
    /// units (#900), as [`crate::data_config::RangeBarSeries::slot_width`]:
    /// the box stands at its row of the positions column, and its violin
    /// and raw points share the slot. `None` on a categorical axis, where
    /// the slot is one category, and on a logarithmic one, which takes
    /// [`Self::slot_decades`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub slot_width: Option<f64>,
    /// The slot of one box along a logarithmic position axis, in decades
    /// (#900): a box at `x` spans `x·10^(−d/2)..x·10^(d/2)`, so every slot
    /// is equally wide on screen. A slot given as a ratio `r` of its edges
    /// is `log10(r)` decades. `None` on any other axis.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub slot_decades: Option<f64>,
}

impl BoxSeries {
    /// Boxes in `color` with the default style and labels, and no outliers,
    /// overrides, violin or points.
    pub fn new(color: Color) -> Self {
        Self {
            color,
            style: crate::defaults::box_plot_style(),
            labels: crate::defaults::box_plot_series_labels(),
            outliers: None,
            overrides: None,
            violin: None,
            points: None,
            slot_width: None,
            slot_decades: None,
        }
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::style`], for chained construction.
    pub fn with_style(mut self, style: BoxPlotStyle) -> Self {
        self.style = style;
        self
    }

    /// Sets [`Self::labels`], for chained construction.
    pub fn with_labels(mut self, labels: BoxPlotSeriesLabels) -> Self {
        self.labels = labels;
        self
    }

    /// Sets [`Self::outliers`], for chained construction.
    pub fn with_outliers(mut self, outliers: Option<ColumnId>) -> Self {
        self.outliers = outliers;
        self
    }

    /// Sets [`Self::overrides`], for chained construction.
    pub fn with_overrides(mut self, overrides: Option<Vec<BoxPlotOverride>>) -> Self {
        self.overrides = overrides;
        self
    }

    /// Sets [`Self::violin`], for chained construction.
    pub fn with_violin(mut self, violin: Option<Violin>) -> Self {
        self.violin = violin;
        self
    }

    /// Sets [`Self::points`], for chained construction.
    pub fn with_points(mut self, points: Option<BoxPoints>) -> Self {
        self.points = points;
        self
    }

    /// Sets [`Self::slot_width`], for chained construction.
    pub fn with_slot_width(mut self, slot_width: Option<f64>) -> Self {
        self.slot_width = slot_width;
        self
    }

    /// Sets [`Self::slot_decades`], for chained construction.
    pub fn with_slot_decades(mut self, slot_decades: Option<f64>) -> Self {
        self.slot_decades = slot_decades;
        self
    }
}

impl BoxSeries {
    /// The ragged columns the series reads besides its record: the outliers
    /// and each violin half's curve (a symmetric curve once per half it
    /// names).
    pub fn ragged_columns(&self) -> impl Iterator<Item = &str> + '_ {
        self.outliers.as_deref().into_iter().chain(
            self.violin
                .iter()
                .flat_map(Violin::halves)
                .map(|(_, half)| half.curve.as_str()),
        )
    }

    /// The plain columns the series reads besides its positions: each
    /// violin half's density and the points' positions and values.
    pub fn plain_columns(&self) -> impl Iterator<Item = &str> + '_ {
        self.violin
            .iter()
            .flat_map(Violin::halves)
            .map(|(_, half)| half.density.as_str())
            .chain(
                self.points
                    .iter()
                    .flat_map(|p| [p.positions.as_str(), p.values.as_str()]),
            )
    }

    /// Whether the series draws boxes: always without a violin, and with
    /// one only when it names a record and gives the box a width.
    pub fn draws_boxes(&self, record: &str) -> bool {
        !record.is_empty() && self.violin.as_ref().is_none_or(|v| v.box_width > 0.0)
    }
}

impl DataRenderType {
    /// The third component's column of a ternary series, or `None` for every
    /// other kind.
    /// The surface look of a heatmap kind (`Heatmap`, `HeatmapContour`),
    /// `None` for every other kind and for a heatmap without one.
    pub fn surface_style(&self) -> Option<&SurfaceStyle> {
        match self {
            DataRenderType::Field(crate::data_config::FieldSeries {
                fill: Some(_),
                surface,
                ..
            }) => surface.as_ref(),
            _ => None,
        }
    }

    /// A ternary series' third component column, or `None` for every other
    /// kind. Without the `ternary` feature (#620) this is `None`: such a
    /// series is refused (`Config::validate_series`).
    pub fn ternary_c_column(&self) -> Option<&str> {
        if !cfg!(feature = "ternary") {
            return None;
        }
        match self {
            DataRenderType::Ternary(TernarySeries { c_column, .. }) => Some(c_column),
            _ => None,
        }
    }

    /// A parallel series' columns, line and colour column (#141), or
    /// `None` for every other kind. Without the `parallel` feature (#620)
    /// this is `None`: such a series is refused (`Config::validate_series`).
    pub fn parallel(&self) -> Option<&ParallelSeries> {
        if !cfg!(feature = "parallel") {
            return None;
        }
        match self {
            DataRenderType::Parallel(parallel) => Some(parallel),
            _ => None,
        }
    }

    /// The tree series' fields (#646), `None` for every other kind. Without
    /// the `hierarchy` feature (#620) this is `None`: such a series is
    /// refused (`Config::validate_series`).
    pub fn tree(&self) -> Option<&crate::hierarchy::TreeSeries> {
        if !cfg!(feature = "hierarchy") {
            return None;
        }
        match self {
            DataRenderType::Tree(tree) => Some(tree),
            _ => None,
        }
    }

    /// The three channel grids of an [`RgbImage`](DataRenderType::RgbImage)
    /// series, red first, or `None` for every other kind.
    pub fn rgb_image(&self) -> Option<[&MatrixRef; 3]> {
        match self {
            DataRenderType::RgbImage(RgbImageSeries {
                red, green, blue, ..
            }) => Some([red, green, blue]),
            _ => None,
        }
    }

    /// How many grids an image series draws from: three for an
    /// [`RgbImage`](DataRenderType::RgbImage), one per channel for a
    /// [`ChannelImage`](DataRenderType::ChannelImage) (#662), zero for every
    /// other kind.
    pub fn image_grid_count(&self) -> usize {
        match self {
            DataRenderType::RgbImage(_) => 3,
            DataRenderType::ChannelImage(image) => image.channels.len(),
            _ => 0,
        }
    }

    /// Grid `k` of an image series (red, green, blue, or the `k`-th
    /// channel), or `None` past [`Self::image_grid_count`].
    pub fn image_grid(&self, k: usize) -> Option<&MatrixRef> {
        match self {
            DataRenderType::RgbImage(_) => self.rgb_image().and_then(|grids| grids.get(k).copied()),
            DataRenderType::ChannelImage(image) => image.channels.get(k).map(|c| &c.matrix),
            _ => None,
        }
    }

    /// A ternary series' region fill, when it has one.
    pub fn ternary_region(&self) -> Option<&crate::ternary::TernaryRegionStyle> {
        match self {
            DataRenderType::Ternary(TernarySeries { region, .. }) => region.as_ref(),
            _ => None,
        }
    }

    /// The fields of a box plot series, or `None` for every other kind.
    pub fn box_plot(&self) -> Option<&BoxSeries> {
        match self {
            DataRenderType::BoxPlot(boxes) => Some(boxes),
            _ => None,
        }
    }
}

impl SeriesConfig {
    /// The column of a box plot series that holds the category positions
    /// and the id of its record: `x_column` and `y_column`, whatever the
    /// direction.
    pub fn box_plot_columns(&self) -> (&str, &str) {
        (&self.x_column, &self.y_column)
    }
}

/// The rules one box plot series is held to against the `categories` of a
/// categorical position axis, or, with `None`, on a numeric one (#900): a
/// colour (alpha allowed, #823), a valid style, a `slot_width` or
/// `slot_decades` that is finite and positive when set, label decimals
/// `0..=6`, a one-line value suffix of at most 24 characters, `labels.text`
/// one-line strings of at most [`MAX_BOX_PLOT_LABEL_CHARS`] characters
/// (empty or one per category on a categorical axis; one per row of the
/// positions column on a numeric one, whose rows are data), a record id,
/// an outlier column id that is not empty when set, and overrides of this
/// series, at most one per box, each naming one of the categories or, on a
/// numeric axis, a `row` with an empty category id, with a colour and a
/// valid style.
pub(crate) fn validate_box_series(
    series: &SeriesConfig,
    categories: Option<&[Category]>,
) -> Result<(), crate::RuleKind> {
    let Some(boxes) = series.render_type.box_plot() else {
        return Ok(());
    };
    if [boxes.slot_width, boxes.slot_decades]
        .into_iter()
        .flatten()
        .any(|w| !(w.is_finite() && w > 0.0))
    {
        return Err(crate::RuleKind::BoxPlotSlotWidth);
    }
    if !valid_bar_color(boxes.color, false) {
        return Err(crate::RuleKind::BoxColor);
    }
    boxes.style.validate_rule()?;
    if boxes.labels.decimals > 6 || !single_line_within(&boxes.labels.value_suffix, 24) {
        return Err(crate::RuleKind::BoxLabelFormat);
    }
    let labelled = match categories {
        Some(categories) => {
            if !boxes.labels.text.is_empty() && boxes.labels.text.len() != categories.len() {
                return Err(crate::RuleKind::BoxLabelTextCount);
            }
            categories.len()
        }
        None => boxes.labels.text.len(),
    };
    validate_value_label_offsets(&boxes.labels.offsets, labelled)?;
    if boxes
        .labels
        .text
        .iter()
        .any(|text| !single_line_within(text, MAX_BOX_PLOT_LABEL_CHARS))
    {
        return Err(crate::RuleKind::BoxLabel);
    }
    let (positions, record) = series.box_plot_columns();
    if positions.is_empty()
        || (record.is_empty() && boxes.violin.is_none())
        || boxes.outliers.as_deref().is_some_and(str::is_empty)
    {
        return Err(crate::RuleKind::BoxPlotColumns);
    }
    if let Some(violin) = &boxes.violin {
        if !finite_in(violin.box_width, 0.0, 1.0) {
            return Err(crate::RuleKind::ViolinBoxWidth);
        }
        if violin.halves().next().is_none() {
            return Err(crate::RuleKind::ViolinHalves);
        }
        for (_, half) in violin.halves() {
            if half.curve.is_empty() || half.density.is_empty() || half.curve == half.density {
                return Err(crate::RuleKind::ViolinHalfColumns);
            }
            if !half.density_scale.is_finite() || half.density_scale <= 0.0 {
                return Err(crate::RuleKind::ViolinDensityScale);
            }
            half.style.validate_rule()?;
        }
    }
    if let Some(points) = &boxes.points {
        let style = &points.style;
        if points.positions.is_empty()
            || points.values.is_empty()
            || points.positions == points.values
        {
            return Err(crate::RuleKind::BoxPointsColumns);
        }
        if !finite_in(style.size, 1.0, 24.0)
            || !finite_in(style.jitter, 0.0, 1.0)
            || !finite_in(style.offset, -1.0, 1.0)
            || !valid_bar_color(style.color, false)
        {
            return Err(crate::RuleKind::BoxPointsStyle);
        }
    }
    let overrides = boxes.overrides.as_deref().unwrap_or_default();
    for (index, o) in overrides.iter().enumerate() {
        let names_its_box = match categories {
            Some(categories) => {
                o.row.is_none() && categories.iter().any(|c| c.id == o.target.category_id)
            }
            None => o.row.is_some() && o.target.category_id.is_empty(),
        };
        if o.target.series_id != series.series_id
            || !names_its_box
            || overrides[..index]
                .iter()
                .any(|e| e.target == o.target && e.row == o.row)
        {
            return Err(crate::RuleKind::BoxOverride);
        }
        if o.color.is_some_and(|c| !valid_bar_color(c, false)) {
            return Err(crate::RuleKind::BoxColor);
        }
        if let Some(style) = &o.style {
            style.validate_rule()?;
        }
        if let Some(violin) = &o.violin {
            violin.validate_rule()?;
        }
    }
    Ok(())
}

impl crate::config::Config {
    /// The rules the box plot series of a chart are held to, with the series
    /// list it draws.
    ///
    /// The [`DataRenderType::BoxPlot`] series of one layer are its box
    /// group: they stand side by side in series order, laid out by the
    /// layer's `bar_groups` ([`crate::config::Config::bar_groups_of`]), whose mode must be
    /// [`CategoryBarMode::Grouped`] (boxes do not stack). Any number of
    /// them, drawn against a position axis (`bottom_x` for vertical boxes,
    /// `left_y` for horizontal ones) and a linear numeric value axis, with
    /// any number of boxes. The position axis is categorical, with no slot,
    /// linear numeric, with each series' `slot_width`, or logarithmic, with
    /// each series' `slot_decades` (#900); on a numeric one the boxes are
    /// the rows of the positions column. A layer draws either
    /// category bars or box plots. Each series passes
    /// [`validate_box_series`] against the axis' categories, or as rows.
    /// Horizontal boxes cannot sit on an overlay layer, and a polar chart
    /// draws no box plots. Whether the record holds one row per category is
    /// data: the renderer checks it against the pool when it prepares.
    pub(crate) fn validate_box_plots(
        &self,
        series: &[SeriesConfig],
    ) -> Result<(), crate::RuleKind> {
        use crate::layer::LayerRef;
        let boxes = || series.iter().filter(|s| s.render_type.box_plot().is_some());
        // Without the `bar` feature `validate_series` has refused every
        // box plot already (#620).
        if !cfg!(feature = "bar") || boxes().next().is_none() {
            return Ok(());
        }
        if self.polar().is_some() {
            return Err(crate::RuleKind::PolarBoxPlot);
        }
        for layer in self.panel_layers() {
            let members = || boxes().filter(|s| self.layer_of_series(&s.series_id) == layer);
            if members().next().is_none() {
                continue;
            }
            if series.iter().any(|s| {
                s.render_type.category_bars().is_some()
                    && self.layer_of_series(&s.series_id) == layer
            }) {
                return Err(crate::RuleKind::BarsAndBoxesInLayer);
            }
            let groups = self.bar_groups_of(layer);
            if groups.mode != CategoryBarMode::Grouped {
                return Err(crate::RuleKind::BoxPlotsStacked);
            }
            let horizontal = groups.direction == CategoryBarDirection::Horizontal;
            let overlay = matches!(layer, LayerRef::Overlay(_) | LayerRef::SubplotOverlay(..));
            if horizontal && overlay {
                return Err(crate::RuleKind::HorizontalBoxPlotsOnOverlay);
            }
            let subplot = match layer {
                LayerRef::Subplot(index) | LayerRef::SubplotOverlay(index, _) => {
                    self.subplot_config(index)
                }
                LayerRef::Base | LayerRef::Overlay(_) | LayerRef::Annotations => None,
            };
            let chart = subplot.as_ref().unwrap_or(self);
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
            let slot = super::range_bars::PositionSlot::of(category_axis)
                .ok_or(crate::RuleKind::BoxPlotsAxis)?;
            if value_axis.categories.is_some() || value_axis.scale != AxisScale::Linear {
                return Err(crate::RuleKind::BoxPlotsValueAxis);
            }
            for item in members() {
                validate_box_series(item, category_axis.categories.as_deref())?;
                let boxes = item.render_type.box_plot();
                if !slot.fits(
                    boxes.and_then(|b| b.slot_width),
                    boxes.and_then(|b| b.slot_decades),
                ) {
                    return Err(crate::RuleKind::BoxPlotSlotAxis);
                }
            }
        }
        Ok(())
    }
}

/// Write `labels.text` of every [`DataRenderType::BoxPlot`] series in
/// `series` from the statistics the host holds for it: the edit-time helper
/// a host that uploads records uses, since the renderer never formats a
/// value and the configuration holds no per-box statistics.
///
/// `value(k, i)` is the median and the sample count of category `i` of the
/// `k`-th box plot series in `series` (`None` for a missing box).
/// `categories` are the axis' categories, whose order the text follows. A
/// box's text follows its override's `labels`, else the series'
/// `labels.placement`: nothing, the median with `labels.decimals` fixed
/// decimals and `labels.value_suffix`, or that and `(n=<count>)`, `—` for an
/// unknown count. A missing box's text is empty. Other series are left
/// alone.
pub fn format_box_plot_labels(
    series: &mut [SeriesConfig],
    categories: &[Category],
    value: impl Fn(usize, usize) -> Option<(f64, Option<u64>)>,
) {
    let mut k = 0;
    for item in series.iter_mut() {
        let series_id = item.series_id.clone();
        let DataRenderType::BoxPlot(BoxSeries {
            labels, overrides, ..
        }) = &mut item.render_type
        else {
            continue;
        };
        let number = crate::format::PlainNumberFormat::fixed(labels.decimals, false);
        labels.text.clear();
        for (i, category) in categories.iter().enumerate() {
            let mode = overrides
                .as_deref()
                .unwrap_or(&[])
                .iter()
                .find(|o| o.target.series_id == series_id && o.target.category_id == category.id)
                .and_then(|o| o.labels)
                .unwrap_or(labels.placement);
            let text = match (value(k, i), mode) {
                (None, _) | (_, BoxPlotLabels::None) => String::new(),
                (Some((median, _)), BoxPlotLabels::Median) => {
                    format!("{}{}", number.format(median), labels.value_suffix)
                }
                (Some((median, count)), BoxPlotLabels::MedianAndCount) => format!(
                    "{}{} (n={})",
                    number.format(median),
                    labels.value_suffix,
                    count.map_or_else(|| "—".into(), |n| n.to_string())
                ),
            };
            labels.text.push(text);
        }
        k += 1;
    }
}

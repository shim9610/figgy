//! Line, scatter, error-bar and stem series ([`XySeries`]) and their styles.

use super::*;

/// Markers, a line and error bars over a series' x and y columns: the
/// composed form of what were nine render types (#160).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct XySeries {
    /// The markers, or none.
    pub scatter: Option<DataScatterStyleConfig>,
    /// The line through the points, or none.
    pub line: Option<DataLineStyleConfig>,
    /// The error bars, or none. They need markers.
    pub errors: Option<ErrorBars>,
    /// Stems from a baseline to each point (a stem or lollipop plot,
    /// #206), or none. They need markers.
    pub stem: Option<Stem>,
}

impl XySeries {
    /// Markers (`scatter`), a line (`line`) or both, without error bars or
    /// stems. [`Self::validate`] needs at least one of the two.
    pub fn new(scatter: Option<DataScatterStyleConfig>, line: Option<DataLineStyleConfig>) -> Self {
        Self {
            scatter,
            line,
            errors: None,
            stem: None,
        }
    }

    /// Markers alone, drawn with `style`.
    pub fn scatter(style: DataScatterStyleConfig) -> Self {
        Self::new(Some(style), None)
    }

    /// A line alone, drawn with `style`.
    pub fn line(style: DataLineStyleConfig) -> Self {
        Self::new(None, Some(style))
    }

    /// Sets [`Self::scatter`], for chained construction.
    pub fn with_scatter(mut self, scatter: Option<DataScatterStyleConfig>) -> Self {
        self.scatter = scatter;
        self
    }

    /// Sets [`Self::line`], for chained construction.
    pub fn with_line(mut self, line: Option<DataLineStyleConfig>) -> Self {
        self.line = line;
        self
    }

    /// Sets [`Self::errors`], for chained construction.
    pub fn with_errors(mut self, errors: Option<ErrorBars>) -> Self {
        self.errors = errors;
        self
    }

    /// Sets [`Self::stem`], for chained construction.
    pub fn with_stem(mut self, stem: Option<Stem>) -> Self {
        self.stem = stem;
        self
    }
}

/// Stems from a baseline to each point: a stem or lollipop plot (#206).
///
/// A stem is drawn exactly where its marker's sample is valid, from the
/// baseline to the point along the value axis. It reads no column of its
/// own: the baseline is configuration.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct Stem {
    /// Where the stems start, in data units of the value axis (y for
    /// `Vertical`, x for `Horizontal`). Finite. On a logarithmic value
    /// axis a baseline at or below zero is drawn at the axis minimum.
    pub baseline: f64,
    /// `Vertical` (the default, omitted when written): stems along y.
    /// `Horizontal`: stems along x. The column roles never swap.
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::defaults::category_bar_direction",
            skip_serializing_if = "is_vertical_stem"
        )
    )]
    pub direction: CategoryBarDirection,
    /// The stroke colour.
    pub color: Color,
    /// The stroke width in logical pixels, finite and at least 0.
    pub width: f32,
    /// The dash (`Solid`, the default, omitted when written). Every stem's
    /// dash starts at its baseline.
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::defaults::line_style_preset",
            skip_serializing_if = "is_solid_stem"
        )
    )]
    pub line_style: crate::line::LineStylePreset,
}

impl Stem {
    /// The documented default, built without the `helpers` feature: the
    /// value `Stem::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::stem()
    }

    /// Sets [`Self::baseline`], for chained construction.
    pub fn with_baseline(mut self, baseline: f64) -> Self {
        self.baseline = baseline;
        self
    }

    /// Sets [`Self::direction`], for chained construction.
    pub fn with_direction(mut self, direction: CategoryBarDirection) -> Self {
        self.direction = direction;
        self
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::width`], for chained construction.
    pub fn with_width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Sets [`Self::line_style`], for chained construction.
    pub fn with_line_style(mut self, line_style: crate::line::LineStylePreset) -> Self {
        self.line_style = line_style;
        self
    }
}

#[cfg(feature = "serde")]
pub(super) fn is_vertical_stem(direction: &CategoryBarDirection) -> bool {
    *direction == CategoryBarDirection::Vertical
}

#[cfg(feature = "serde")]
pub(super) fn is_solid_stem(style: &crate::line::LineStylePreset) -> bool {
    *style == crate::defaults::line_style_preset()
}

impl Stem {
    /// A stem's own rules: a finite baseline and a finite width of at
    /// least 0.
    pub fn validate(&self) -> Result<(), crate::ConfigError> {
        self.validate_rule()
            .map_err(|kind| crate::ConfigError::chart("stem", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        if !self.baseline.is_finite() {
            return Err(crate::RuleKind::StemBaseline);
        }
        if !(self.width.is_finite() && self.width >= 0.0) {
            return Err(crate::RuleKind::StemWidth);
        }
        Ok(())
    }
}

/// Error bars along x, y or both, with one style.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ErrorBars {
    /// The x error, or none.
    pub x: Option<ErrorRef>,
    /// The y error, or none.
    pub y: Option<ErrorRef>,
    pub style: DataErrorBarStyleConfig,
}

impl ErrorBars {
    /// Error bars along `x`, `y` or both, drawn with `style`.
    pub fn new(x: Option<ErrorRef>, y: Option<ErrorRef>, style: DataErrorBarStyleConfig) -> Self {
        Self { x, y, style }
    }

    /// Sets [`Self::x`], for chained construction.
    pub fn with_x(mut self, x: Option<ErrorRef>) -> Self {
        self.x = x;
        self
    }

    /// Sets [`Self::y`], for chained construction.
    pub fn with_y(mut self, y: Option<ErrorRef>) -> Self {
        self.y = y;
        self
    }

    /// Sets [`Self::style`], for chained construction.
    pub fn with_style(mut self, style: DataErrorBarStyleConfig) -> Self {
        self.style = style;
        self
    }
}

impl XySeries {
    /// The combinations a series can draw: markers or a line (or both),
    /// error bars only with markers, along x, y or both, and stems only
    /// with markers.
    pub fn validate(&self) -> Result<(), crate::ConfigError> {
        self.validate_rule()
            .map_err(|kind| crate::ConfigError::chart("render_type", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        if self.scatter.is_none() && self.line.is_none() {
            return Err(crate::RuleKind::XyNothingDrawn);
        }
        if let Some(errors) = &self.errors {
            if self.scatter.is_none() {
                return Err(crate::RuleKind::ErrorBarsWithoutMarkers);
            }
            if errors.x.is_none() && errors.y.is_none() {
                return Err(crate::RuleKind::ErrorBarsDirection);
            }
        }
        if let Some(stem) = &self.stem {
            if self.scatter.is_none() {
                return Err(crate::RuleKind::StemsWithoutMarkers);
            }
            stem.validate_rule()?;
        }
        if let Some(line) = &self.line {
            line.validate_fill_pattern_rule()?;
        }
        Ok(())
    }
}

/// What a line series fills: the region between the line and a baseline or
/// between the line and another series' line.
///
/// The fill is a property of the line. It picks as part of the line (a hit
/// inside it names the filled segment's nearer sample, and it loses every tie
/// to a stroke, marker or error bar), selecting the line selects its fill,
/// and it is drawn before every series body, in series order, so another
/// series' fill can never cover this series' line. Fills composite over each other in series order; there is no
/// automatic sorting.
///
/// A fill assumes an x-monotonic series. A series whose x runs back on itself
/// produces trapezoids that overlap and blend twice; the renderer documents
/// and tests that outcome rather than masking it.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum LineFill {
    /// Fill between the line and a constant y value in data units. `0.0` is
    /// the usual area chart. On a logarithmic y axis a baseline at or below
    /// zero has no position and is clamped to the axis minimum instead of
    /// masking the whole area — an explicit exception to the rule that
    /// nonpositive samples on a logarithmic axis are omitted.
    ToBaseline(f64),
    /// Fill between this line and another series' line, index-aligned: value
    /// `i` of this series pairs with value `i` of the referenced series, the
    /// way an errorbar reads its extra columns. Both series must share the
    /// same x column; a different x column is an explicit error, because
    /// resampling would be renderer-derived data. Both series' columns must
    /// be GPU resident; streamed sources are rejected.
    ToSeries(SeriesRef),
}

impl LineFill {
    /// One value of every variant, in declaration order, with placeholder
    /// payloads: the list the renderer's tests drive through each `match`
    /// that takes a wildcard arm outside this crate. Not a host API (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[Self::ToBaseline(0.0), Self::ToSeries(String::new())];
}

/// [`LineFill::ALL`] lists every variant once, in declaration order. A new
/// variant fails to compile here until it is added to `ALL` and given the
/// next position, and `ARMS` counts the arms (#551).
#[cfg(test)]
#[test]
fn line_fill_all_lists_every_variant() {
    const ARMS: usize = 2;
    let position = |value: &LineFill| match value {
        LineFill::ToBaseline(_) => 0,
        LineFill::ToSeries(_) => 1,
    };
    let positions: Vec<usize> = LineFill::ALL.iter().map(position).collect();
    assert_eq!(positions, (0..ARMS).collect::<Vec<_>>());
}

/// How consecutive samples of a line series are connected.
///
/// A step mode draws every segment as axis-aligned pieces instead of one
/// straight segment. Dash phase, picking and the arc-length scan all follow the
/// stepped path, so a dashed step line keeps its pattern around every corner
/// and a pick on a riser still resolves to one of the two source indices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum LineInterpolation {
    /// Straight segments between consecutive samples.
    Linear,
    /// The value changes at the *start* of each segment: a vertical riser at
    /// `x[i]` up to `y[i + 1]`, then a horizontal run to `x[i + 1]`.
    StepPre,
    /// The value is held until the *end* of each segment: a horizontal run at
    /// `y[i]` to `x[i + 1]`, then a vertical riser to `y[i + 1]`.
    StepPost,
    /// The value changes halfway: a horizontal run at `y[i]` to the midpoint
    /// of `x[i]` and `x[i + 1]` (in data units), a riser there, then a
    /// horizontal run at `y[i + 1]`.
    StepMid,
}

impl LineInterpolation {
    /// One value of every variant, in declaration order, with placeholder
    /// payloads: the list the renderer's tests drive through each `match`
    /// that takes a wildcard arm outside this crate. Not a host API (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[Self::Linear, Self::StepPre, Self::StepPost, Self::StepMid];
}

/// [`LineInterpolation::ALL`] lists every variant once, in declaration order. A new
/// variant fails to compile here until it is added to `ALL` and given the
/// next position, and `ARMS` counts the arms (#551).
#[cfg(test)]
#[test]
fn line_interpolation_all_lists_every_variant() {
    const ARMS: usize = 4;
    let position = |value: &LineInterpolation| match value {
        LineInterpolation::Linear => 0,
        LineInterpolation::StepPre => 1,
        LineInterpolation::StepPost => 2,
        LineInterpolation::StepMid => 3,
    };
    let positions: Vec<usize> = LineInterpolation::ALL.iter().map(position).collect();
    assert_eq!(positions, (0..ARMS).collect::<Vec<_>>());
}

impl LineInterpolation {
    /// `true` for [`Self::Linear`]. The serde default predicate: the field is
    /// omitted from JSON at its default so existing documents round-trip
    /// byte-identically.
    pub fn is_linear(&self) -> bool {
        matches!(self, Self::Linear)
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct DataLineStyleConfig {
    pub line_style: LineStylePreset,
    pub line_color: Color,
    pub line_width: f32,
    /// Area under the line or between two lines. `None` draws the line alone.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub fill: Option<LineFill>,
    /// Fill colour. `None` derives it from `line_color`: the same hue with
    /// the alpha multiplied by [`Self::DEFAULT_FILL_ALPHA`]; see
    /// [`Self::effective_fill_color`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub fill_color: Option<Color>,
    /// A line or dot pattern over the fill (#901), as a bar's
    /// [`crate::data_config::CategoryBarStyle::pattern`]. Drawn only with a
    /// [`Self::fill`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub fill_pattern: Option<crate::FillPattern>,
    /// How consecutive samples are connected. `Linear` by default and omitted
    /// from JSON at that default.
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::defaults::line_interpolation",
            skip_serializing_if = "LineInterpolation::is_linear"
        )
    )]
    pub interpolation: LineInterpolation,
}

impl DataLineStyleConfig {
    /// The documented default, built without the `helpers` feature: the
    /// value `DataLineStyleConfig::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::data_line_style_config()
    }

    /// Sets [`Self::line_style`], for chained construction.
    pub fn with_line_style(mut self, line_style: LineStylePreset) -> Self {
        self.line_style = line_style;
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

    /// Sets [`Self::fill`], for chained construction.
    pub fn with_fill(mut self, fill: Option<LineFill>) -> Self {
        self.fill = fill;
        self
    }

    /// Sets [`Self::fill_color`], for chained construction.
    pub fn with_fill_color(mut self, fill_color: Option<Color>) -> Self {
        self.fill_color = fill_color;
        self
    }

    /// Sets [`Self::fill_pattern`], for chained construction (#901).
    pub fn with_fill_pattern(mut self, fill_pattern: Option<crate::FillPattern>) -> Self {
        self.fill_pattern = fill_pattern;
        self
    }

    /// Sets [`Self::interpolation`], for chained construction.
    pub fn with_interpolation(mut self, interpolation: LineInterpolation) -> Self {
        self.interpolation = interpolation;
        self
    }
}

impl DataLineStyleConfig {
    /// The fill pattern is a valid [`crate::FillPattern`] (#901).
    pub(crate) fn validate_fill_pattern_rule(&self) -> Result<(), crate::RuleKind> {
        if self
            .fill_pattern
            .as_ref()
            .is_none_or(crate::FillPattern::is_valid)
        {
            Ok(())
        } else {
            Err(crate::RuleKind::LineFillPattern)
        }
    }

    /// Alpha multiplier applied to `line_color` when `fill_color` is `None`.
    pub const DEFAULT_FILL_ALPHA: f32 = 0.25;

    /// The colour the fill is painted with: `fill_color`, or `line_color` with
    /// its alpha multiplied by [`Self::DEFAULT_FILL_ALPHA`]. Meaningful only
    /// when `fill` is `Some`; the legend band and the renderer both read it.
    pub fn effective_fill_color(&self) -> Color {
        self.fill_color.unwrap_or(Color {
            a: self.line_color.a * Self::DEFAULT_FILL_ALPHA,
            ..self.line_color
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct DataScatterStyleConfig {
    pub point_color: Color,
    pub point_shape: ScatterShape,
    pub point_size: f32,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    /// Per-slot colour, shape and size overrides, selected per point by
    /// `point_style_index_column`.
    pub point_style_table: Option<Vec<DataScatterPointStyleConfig>>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    /// A column of slot indices into `point_style_table`, index-aligned
    /// with the series' x/y columns.
    pub point_style_index_column: Option<ColumnId>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    /// Sparse per-index overrides that win over the table and the maps.
    pub point_style_overrides: Option<Vec<DataScatterPointStyleOverride>>,
    /// Color each point by a value column through `Config.colorbar`.
    ///
    /// The colorbar is the only authority on the range, scale, ramp and
    /// `nan_color`, exactly as for heatmaps; a series with this map and no
    /// colorbar is rejected rather than given an invented range. The value
    /// column must be GPU resident; a streamed source is rejected.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub point_color_map: Option<PointColorMap>,
    /// Size each point by a value column (a bubble chart). The value column
    /// must be GPU resident; a streamed source is rejected.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub point_size_map: Option<PointSizeMap>,
    /// The colour of the marker's outline (#821). An open shape's stroke,
    /// a plus, a cross and a tick take it; a filled shape gets an outline
    /// over its fill only when this or `outline_width` is set. `None` is the
    /// point's own colour.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub outline_color: Option<Color>,
    /// The outline's width in logical pixels (#821), multiplied by the
    /// display or export scale like a line's width. `None` is 1.5.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub outline_width: Option<f32>,
    /// The inside of an open shape (#821), drawn under its outline, so a
    /// line behind the marker does not show through. `None` leaves it
    /// empty. A filled shape, a plus, a cross and a tick ignore it.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub ground: Option<Color>,
}

impl DataScatterStyleConfig {
    /// The documented default, built without the `helpers` feature: the
    /// value `DataScatterStyleConfig::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::data_scatter_style_config()
    }

    /// Sets [`Self::point_color`], for chained construction.
    pub fn with_point_color(mut self, point_color: Color) -> Self {
        self.point_color = point_color;
        self
    }

    /// Sets [`Self::point_shape`], for chained construction.
    pub fn with_point_shape(mut self, point_shape: ScatterShape) -> Self {
        self.point_shape = point_shape;
        self
    }

    /// Sets [`Self::point_size`], for chained construction.
    pub fn with_point_size(mut self, point_size: f32) -> Self {
        self.point_size = point_size;
        self
    }

    /// Sets [`Self::point_style_table`], for chained construction.
    pub fn with_point_style_table(
        mut self,
        point_style_table: Option<Vec<DataScatterPointStyleConfig>>,
    ) -> Self {
        self.point_style_table = point_style_table;
        self
    }

    /// Sets [`Self::point_style_index_column`], for chained construction.
    pub fn with_point_style_index_column(
        mut self,
        point_style_index_column: Option<ColumnId>,
    ) -> Self {
        self.point_style_index_column = point_style_index_column;
        self
    }

    /// Sets [`Self::point_style_overrides`], for chained construction.
    pub fn with_point_style_overrides(
        mut self,
        point_style_overrides: Option<Vec<DataScatterPointStyleOverride>>,
    ) -> Self {
        self.point_style_overrides = point_style_overrides;
        self
    }

    /// Sets [`Self::point_color_map`], for chained construction.
    pub fn with_point_color_map(mut self, point_color_map: Option<PointColorMap>) -> Self {
        self.point_color_map = point_color_map;
        self
    }

    /// Checks the outline widths (#821): the series', every style table
    /// slot's and every override's are finite and non-negative
    /// ([`crate::RuleKind::MarkerOutlineWidth`]).
    pub fn validate_outline(&self) -> Result<(), crate::RuleKind> {
        let ok = |width: Option<f32>| width.is_none_or(|w| w.is_finite() && w >= 0.0);
        let table = self.point_style_table.iter().flatten();
        let overrides = self
            .point_style_overrides
            .iter()
            .flatten()
            .map(|o| &o.style);
        if ok(self.outline_width) && table.chain(overrides).all(|s| ok(s.outline_width)) {
            Ok(())
        } else {
            Err(crate::RuleKind::MarkerOutlineWidth)
        }
    }

    /// Sets [`Self::point_size_map`], for chained construction.
    pub fn with_point_size_map(mut self, point_size_map: Option<PointSizeMap>) -> Self {
        self.point_size_map = point_size_map;
        self
    }

    /// Sets [`Self::outline_color`], for chained construction.
    pub fn with_outline_color(mut self, outline_color: Option<Color>) -> Self {
        self.outline_color = outline_color;
        self
    }

    /// Sets [`Self::outline_width`], for chained construction.
    pub fn with_outline_width(mut self, outline_width: Option<f32>) -> Self {
        self.outline_width = outline_width;
        self
    }

    /// Sets [`Self::ground`], for chained construction.
    pub fn with_ground(mut self, ground: Option<Color>) -> Self {
        self.ground = ground;
        self
    }
}

/// A value column mapped to point color through the chart's colorbar.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct PointColorMap {
    /// Index-aligned with the series' x/y columns; never length-inferred.
    pub column: ColumnId,
}

impl PointColorMap {
    /// Colour points by the value column `column`.
    pub fn new(column: impl Into<ColumnId>) -> Self {
        Self {
            column: column.into(),
        }
    }

    /// Sets [`Self::column`], for chained construction.
    pub fn with_column(mut self, column: ColumnId) -> Self {
        self.column = column;
        self
    }
}

/// How a size value becomes a marker radius.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum SizeScale {
    /// The value is proportional to marker area (the radius grows with its
    /// square root), which is how bubble sizes are read.
    Area,
    /// The value is proportional to the radius.
    Radius,
}

/// A value column mapped to the marker radius.
///
/// `domain_min..domain_max` maps onto `min_px..max_px` (logical pixels, the
/// unit of `point_size`); values outside the domain clamp to the ends. The
/// domain is explicit: the renderer never infers it from the column, so
/// appending a point never resizes the others. [`Self::fit_domain`] fills it
/// from statistics the host already has.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct PointSizeMap {
    /// Index-aligned with the series' x/y columns; never length-inferred.
    pub column: ColumnId,
    /// The value mapped to `min_px`; smaller values clamp to it.
    pub domain_min: f64,
    /// The value mapped to `max_px`; larger values clamp to it.
    pub domain_max: f64,
    /// The marker radius at `domain_min`, in logical pixels.
    pub min_px: f32,
    /// The marker radius at `domain_max`, in logical pixels.
    pub max_px: f32,
    /// Whether the value is proportional to marker area or radius.
    #[cfg_attr(feature = "serde", serde(default = "crate::defaults::size_scale"))]
    pub scale: SizeScale,
}

impl PointSizeMap {
    /// Size points by `column`, mapping `domain_min..domain_max` onto radii
    /// `min_px..max_px` in proportion to marker area.
    pub fn new(
        column: impl Into<ColumnId>,
        domain_min: f64,
        domain_max: f64,
        min_px: f32,
        max_px: f32,
    ) -> Self {
        Self {
            column: column.into(),
            domain_min,
            domain_max,
            min_px,
            max_px,
            scale: crate::defaults::size_scale(),
        }
    }

    /// Sets [`Self::column`], for chained construction.
    pub fn with_column(mut self, column: ColumnId) -> Self {
        self.column = column;
        self
    }

    /// Sets [`Self::domain_min`], for chained construction.
    pub fn with_domain_min(mut self, domain_min: f64) -> Self {
        self.domain_min = domain_min;
        self
    }

    /// Sets [`Self::domain_max`], for chained construction.
    pub fn with_domain_max(mut self, domain_max: f64) -> Self {
        self.domain_max = domain_max;
        self
    }

    /// Sets [`Self::min_px`], for chained construction.
    pub fn with_min_px(mut self, min_px: f32) -> Self {
        self.min_px = min_px;
        self
    }

    /// Sets [`Self::max_px`], for chained construction.
    pub fn with_max_px(mut self, max_px: f32) -> Self {
        self.max_px = max_px;
        self
    }

    /// Sets [`Self::scale`], for chained construction.
    pub fn with_scale(mut self, scale: SizeScale) -> Self {
        self.scale = scale;
        self
    }
}

impl PointSizeMap {
    /// The validation reason for a non-finite or empty domain.
    pub const INVALID_DOMAIN_REASON: crate::RuleKind = crate::RuleKind::PointSizeMapDomain;
    /// The validation reason for a non-finite, negative or inverted pixel range.
    pub const INVALID_PIXELS_REASON: crate::RuleKind = crate::RuleKind::PointSizeMapPixels;

    /// Validate invariants owned by the map itself.
    pub fn validate(&self) -> Result<(), crate::ConfigError> {
        self.validate_rule()
            .map_err(|kind| crate::ConfigError::chart("point_size_map", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        if !self.domain_min.is_finite()
            || !self.domain_max.is_finite()
            || self.domain_min >= self.domain_max
        {
            return Err(Self::INVALID_DOMAIN_REASON);
        }
        if !self.min_px.is_finite()
            || !self.max_px.is_finite()
            || self.min_px < 0.0
            || self.min_px > self.max_px
        {
            return Err(Self::INVALID_PIXELS_REASON);
        }
        Ok(())
    }

    /// Set the domain to `min..max`, typically a column's statistics.
    ///
    /// A display helper, like `AxisOptions::auto_ticks`: it only writes the
    /// two bounds. A non-finite or empty range leaves the map unchanged and
    /// returns `false`.
    pub fn fit_domain(&mut self, min: f64, max: f64) -> bool {
        if !min.is_finite() || !max.is_finite() || min >= max {
            return false;
        }
        self.domain_min = min;
        self.domain_max = max;
        true
    }

    /// The marker radius in logical pixels for `value`, or `None` when the
    /// value is not finite (the point is hidden). The draw and pick shaders
    /// follow this formula (`size_map_radius`); the renderer's CPU twin, test
    /// support, checks them against it.
    pub fn radius_px(&self, value: f64) -> Option<f32> {
        if !value.is_finite() {
            return None;
        }
        let span = self.domain_max - self.domain_min;
        let t = ((value - self.domain_min) / span).clamp(0.0, 1.0) as f32;
        let (lo, hi) = (self.min_px, self.max_px);
        Some(match self.scale {
            SizeScale::Radius => lo + (hi - lo) * t,
            SizeScale::Area => (lo * lo + (hi * hi - lo * lo) * t).sqrt(),
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct DataScatterPointStyleConfig {
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub point_color: Option<Color>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub point_shape: Option<ScatterShape>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub point_size: Option<f32>,
    /// The colour of the marker's outline (#821). An open shape's stroke,
    /// a plus, a cross and a tick take it; a filled shape gets an outline
    /// over its fill only when this or `outline_width` is set. `None` is the
    /// point's own colour.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub outline_color: Option<Color>,
    /// The outline's width in logical pixels (#821), multiplied by the
    /// display or export scale like a line's width. `None` is 1.5.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub outline_width: Option<f32>,
    /// The inside of an open shape (#821), drawn under its outline, so a
    /// line behind the marker does not show through. `None` leaves it
    /// empty. A filled shape, a plus, a cross and a tick ignore it.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub ground: Option<Color>,
}

impl DataScatterPointStyleConfig {
    /// The documented default, built without the `helpers` feature: the
    /// value `DataScatterPointStyleConfig::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::data_scatter_point_style_config()
    }

    /// Sets [`Self::point_color`], for chained construction.
    pub fn with_point_color(mut self, point_color: Option<Color>) -> Self {
        self.point_color = point_color;
        self
    }

    /// Sets [`Self::point_shape`], for chained construction.
    pub fn with_point_shape(mut self, point_shape: Option<ScatterShape>) -> Self {
        self.point_shape = point_shape;
        self
    }

    /// Sets [`Self::point_size`], for chained construction.
    pub fn with_point_size(mut self, point_size: Option<f32>) -> Self {
        self.point_size = point_size;
        self
    }

    /// Sets [`Self::outline_color`], for chained construction.
    pub fn with_outline_color(mut self, outline_color: Option<Color>) -> Self {
        self.outline_color = outline_color;
        self
    }

    /// Sets [`Self::outline_width`], for chained construction.
    pub fn with_outline_width(mut self, outline_width: Option<f32>) -> Self {
        self.outline_width = outline_width;
        self
    }

    /// Sets [`Self::ground`], for chained construction.
    pub fn with_ground(mut self, ground: Option<Color>) -> Self {
        self.ground = ground;
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DataScatterPointStyleOverride {
    pub index: usize,
    #[cfg_attr(feature = "serde", serde(flatten))]
    pub style: DataScatterPointStyleConfig,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct DataErrorBarPointStyleConfig {
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub error_bar_color: Option<Color>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub error_bar_width: Option<f32>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub error_bar_cap_size: Option<f32>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub cap_width: Option<f32>,
}

impl DataErrorBarPointStyleConfig {
    /// The documented default, built without the `helpers` feature: the
    /// value `DataErrorBarPointStyleConfig::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::data_error_bar_point_style_config()
    }

    /// Sets [`Self::error_bar_color`], for chained construction.
    pub fn with_error_bar_color(mut self, error_bar_color: Option<Color>) -> Self {
        self.error_bar_color = error_bar_color;
        self
    }

    /// Sets [`Self::error_bar_width`], for chained construction.
    pub fn with_error_bar_width(mut self, error_bar_width: Option<f32>) -> Self {
        self.error_bar_width = error_bar_width;
        self
    }

    /// Sets [`Self::error_bar_cap_size`], for chained construction.
    pub fn with_error_bar_cap_size(mut self, error_bar_cap_size: Option<f32>) -> Self {
        self.error_bar_cap_size = error_bar_cap_size;
        self
    }

    /// Sets [`Self::cap_width`], for chained construction.
    pub fn with_cap_width(mut self, cap_width: Option<f32>) -> Self {
        self.cap_width = cap_width;
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DataErrorBarPointStyleOverride {
    pub index: usize,
    #[cfg_attr(feature = "serde", serde(flatten))]
    pub style: DataErrorBarPointStyleConfig,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct DataErrorBarStyleConfig {
    pub error_bar_color: Color,
    pub error_bar_width: f32,
    pub error_bar_cap_size: f32,
    pub cap_width: f32,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub error_bar_style_table: Option<Vec<DataErrorBarPointStyleConfig>>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub error_bar_style_index_column: Option<ColumnId>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub error_bar_style_overrides: Option<Vec<DataErrorBarPointStyleOverride>>,
}

impl DataErrorBarStyleConfig {
    /// The documented default, built without the `helpers` feature: the
    /// value `DataErrorBarStyleConfig::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::data_error_bar_style_config()
    }

    /// Sets [`Self::error_bar_color`], for chained construction.
    pub fn with_error_bar_color(mut self, error_bar_color: Color) -> Self {
        self.error_bar_color = error_bar_color;
        self
    }

    /// Sets [`Self::error_bar_width`], for chained construction.
    pub fn with_error_bar_width(mut self, error_bar_width: f32) -> Self {
        self.error_bar_width = error_bar_width;
        self
    }

    /// Sets [`Self::error_bar_cap_size`], for chained construction.
    pub fn with_error_bar_cap_size(mut self, error_bar_cap_size: f32) -> Self {
        self.error_bar_cap_size = error_bar_cap_size;
        self
    }

    /// Sets [`Self::cap_width`], for chained construction.
    pub fn with_cap_width(mut self, cap_width: f32) -> Self {
        self.cap_width = cap_width;
        self
    }

    /// Sets [`Self::error_bar_style_table`], for chained construction.
    pub fn with_error_bar_style_table(
        mut self,
        error_bar_style_table: Option<Vec<DataErrorBarPointStyleConfig>>,
    ) -> Self {
        self.error_bar_style_table = error_bar_style_table;
        self
    }

    /// Sets [`Self::error_bar_style_index_column`], for chained construction.
    pub fn with_error_bar_style_index_column(
        mut self,
        error_bar_style_index_column: Option<ColumnId>,
    ) -> Self {
        self.error_bar_style_index_column = error_bar_style_index_column;
        self
    }

    /// Sets [`Self::error_bar_style_overrides`], for chained construction.
    pub fn with_error_bar_style_overrides(
        mut self,
        error_bar_style_overrides: Option<Vec<DataErrorBarPointStyleOverride>>,
    ) -> Self {
        self.error_bar_style_overrides = error_bar_style_overrides;
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum ScatterShape {
    Circle,
    Square,
    Triangle,
    Diamond,
    Cross,
    CircleFilled,
    SquareFilled,
    TriangleFilled,
    DiamondFilled,
    TriangleDown,
    TriangleLeft,
    TriangleRight,
    Plus,
    Pentagon,
    Hexagon,
    Octagon,
    Star,
    TriangleDownFilled,
    TriangleLeftFilled,
    TriangleRightFilled,
    PlusFilled,
    CrossFilled,
    PentagonFilled,
    HexagonFilled,
    OctagonFilled,
    StarFilled,
    /// A short upright line of the marker's height, always stroked (#821):
    /// the usual sign of a censored subject on a survival curve.
    Tick,
}

/// Without the `errorbar` feature a series with error bars is refused by
/// name (#620).
#[cfg(all(test, feature = "helpers", not(feature = "errorbar")))]
#[test]
fn an_error_bar_series_is_refused_without_the_feature() {
    let config = crate::defaults::config();
    let series = vec![SeriesConfig::scatter("e", "x", "y").y_errors("dy")];
    let error = config.validate_series(&series).unwrap_err();
    assert_eq!(error.series_id.as_deref(), Some("e"));
    assert_eq!(
        error.kind,
        crate::RuleKind::FeatureDisabled {
            feature: "errorbar".into()
        }
    );
}

//! Vector fields and streamlines.

use super::*;

/// The arrowheads of a [`DataRenderType::Streamlines`] series: the vector
/// glyph's head, every `spacing_px` along the drawn path. Logical pixels,
/// like `point_size`; an export at a larger scale scales them with it.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct StreamlineArrows {
    /// The arc length between two arrowheads along the drawn path. The
    /// first sits half a spacing from the start of the series.
    pub spacing_px: f32,
    /// Head length along the path; the head is centred on its position.
    pub head_length_px: f32,
    /// Full head width across the path.
    pub head_width_px: f32,
}

impl StreamlineArrows {
    /// The documented default, built without the `helpers` feature: the
    /// value `StreamlineArrows::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::streamline_arrows()
    }

    /// Sets [`Self::spacing_px`], for chained construction.
    pub fn with_spacing_px(mut self, spacing_px: f32) -> Self {
        self.spacing_px = spacing_px;
        self
    }

    /// Sets [`Self::head_length_px`], for chained construction.
    pub fn with_head_length_px(mut self, head_length_px: f32) -> Self {
        self.head_length_px = head_length_px;
        self
    }

    /// Sets [`Self::head_width_px`], for chained construction.
    pub fn with_head_width_px(mut self, head_width_px: f32) -> Self {
        self.head_width_px = head_width_px;
        self
    }
}

impl StreamlineArrows {
    /// The validation reason for a bad arrow size or spacing.
    pub(crate) const INVALID_REASON: crate::RuleKind = crate::RuleKind::StreamlineArrows;

    /// Validate invariants owned by the arrows themselves: finite sizes, a
    /// positive spacing and no head longer than the spacing, so two heads
    /// never overlap along a straight path.
    pub fn validate(&self) -> Result<(), crate::ConfigError> {
        self.validate_rule()
            .map_err(|kind| crate::ConfigError::chart("arrows", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        let finite_non_negative = |v: f32| v.is_finite() && v >= 0.0;
        if !(self.spacing_px.is_finite() && self.spacing_px > 0.0)
            || !finite_non_negative(self.head_length_px)
            || !finite_non_negative(self.head_width_px)
            || self.spacing_px < self.head_length_px
        {
            return Err(Self::INVALID_REASON);
        }
        Ok(())
    }
}

/// The fields of a [`DataRenderType::Streamlines`] series.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct StreamlineSeries {
    /// The line the streamlines are drawn with. `interpolation` must
    /// be `Linear` and `fill` `None`.
    pub line: DataLineStyleConfig,
    /// Arrowheads along the drawn lines, or none.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub arrows: Option<StreamlineArrows>,
    /// Colour the lines and arrowheads by a host column through
    /// `Config.colorbar`.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub color_map: Option<PointColorMap>,
}

impl StreamlineSeries {
    /// Streamlines drawn with `line`, without arrowheads or a colour map.
    pub fn new(line: DataLineStyleConfig) -> Self {
        Self {
            line,
            arrows: None,
            color_map: None,
        }
    }

    /// Sets [`Self::line`], for chained construction.
    pub fn with_line(mut self, line: DataLineStyleConfig) -> Self {
        self.line = line;
        self
    }

    /// Sets [`Self::arrows`], for chained construction.
    pub fn with_arrows(mut self, arrows: Option<StreamlineArrows>) -> Self {
        self.arrows = arrows;
        self
    }

    /// Sets [`Self::color_map`], for chained construction.
    pub fn with_color_map(mut self, color_map: Option<PointColorMap>) -> Self {
        self.color_map = color_map;
        self
    }
}

impl DataRenderType {
    /// The fields of a streamline series, or `None` for every other kind.
    ///
    /// Without the `vector` feature (#620) this is `None`: such a series is
    /// refused (`Config::validate_series`).
    pub fn streamlines(&self) -> Option<&StreamlineSeries> {
        if !cfg!(feature = "vector") {
            return None;
        }
        match self {
            DataRenderType::Streamlines(streamlines) => Some(streamlines),
            _ => None,
        }
    }
}

/// The rules one streamline series is held to on its own: a linearly
/// interpolated line without a fill, valid arrows, and named coordinate and
/// colour columns. The chart rules (no polar chart, a colourbar for a
/// colour map) are checked with the chart.
pub fn validate_streamline_series(series: &SeriesConfig) -> Result<(), crate::ConfigError> {
    validate_streamline_series_rule(series)
        .map_err(|kind| crate::ConfigError::series(&series.series_id, "render_type", kind))
}

/// The rule behind [`validate_streamline_series`], as a bare [`crate::RuleKind`].
pub(crate) fn validate_streamline_series_rule(
    series: &SeriesConfig,
) -> Result<(), crate::RuleKind> {
    let Some(streamlines) = series.render_type.streamlines() else {
        return Ok(());
    };
    if !streamlines.line.interpolation.is_linear() {
        return Err(crate::RuleKind::StreamlineInterpolation);
    }
    if streamlines.line.fill.is_some() {
        return Err(crate::RuleKind::StreamlineFill);
    }
    if let Some(arrows) = &streamlines.arrows {
        arrows.validate_rule()?;
    }
    if series.x_column.is_empty() || series.y_column.is_empty() {
        return Err(crate::RuleKind::StreamlineColumns);
    }
    if streamlines
        .color_map
        .as_ref()
        .is_some_and(|map| map.column.is_empty())
    {
        return Err(crate::RuleKind::StreamlineColorMapColumn);
    }
    Ok(())
}

/// Where a vector series' components come from.
///
/// The anchors are the series' `x_column` / `y_column` in both forms. The grid
/// form shares a heatmap's coordinate columns, orientation and layout, so
/// arrows over a field are one more series naming the same columns.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum VectorComponents {
    /// `u` and `v` are index-aligned with the anchor columns. The draw count
    /// is the shortest of the four columns, or of five with a
    /// [`VectorColorMap::Column`]; nothing is length-inferred.
    Points {
        /// The x component column.
        u: ColumnId,
        /// The y component column.
        v: ColumnId,
        /// The z component column (#211): with the anchor height in
        /// [`SeriesConfig::z_column`], a 3D chart (`Config.view_3d`) draws
        /// each row as an arrow from `(x, y, z)` along `(u, v, w)`. A flat
        /// chart keeps it and draws `(u, v)`. Omitted from JSON when `None`.
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        w: Option<ColumnId>,
    },
    /// `u` and `v` are grids over the coordinate columns, both with the same
    /// orientation and layout. With `Centers` the arrow sits on the
    /// coordinate; with `Edges` it sits at the cell centre, where a heatmap
    /// cell's value sits.
    Grid {
        /// The x component grid.
        u: MatrixRef,
        /// The y component grid.
        v: MatrixRef,
    },
}

impl VectorComponents {
    /// One value of every variant, in declaration order, with placeholder
    /// payloads: the list the renderer's tests drive through each `match`
    /// that takes a wildcard arm outside this crate. Not a host API (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[
        Self::Points {
            u: String::new(),
            v: String::new(),
            w: None,
        },
        Self::Grid {
            u: crate::data_config::MatrixRef {
                columns: Vec::new(),
                orientation: crate::data_config::MatrixOrientation::ColumnsAreX,
                grid_layout: crate::data_config::GridLayout::Edges,
            },
            v: crate::data_config::MatrixRef {
                columns: Vec::new(),
                orientation: crate::data_config::MatrixOrientation::ColumnsAreX,
                grid_layout: crate::data_config::GridLayout::Edges,
            },
        },
    ];
}

/// [`VectorComponents::ALL`] lists every variant once, in declaration order. A new
/// variant fails to compile here until it is added to `ALL` and given the
/// next position, and `ARMS` counts the arms (#551).
#[cfg(test)]
#[test]
fn vector_components_all_lists_every_variant() {
    const ARMS: usize = 2;
    let position = |value: &VectorComponents| match value {
        VectorComponents::Points { .. } => 0,
        VectorComponents::Grid { .. } => 1,
    };
    let positions: Vec<usize> = VectorComponents::ALL.iter().map(position).collect();
    assert_eq!(positions, (0..ARMS).collect::<Vec<_>>());
}

impl VectorComponents {
    /// The grid declarations of the grid form.
    pub fn grid(&self) -> Option<(&MatrixRef, &MatrixRef)> {
        match self {
            Self::Grid { u, v } => Some((u, v)),
            Self::Points { .. } => None,
        }
    }
}

/// How an arrow's length is scaled.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum VectorScale {
    /// The tip is `origin + factor * vector` in data units. Meaningful when
    /// both axes share a unit; the arrows zoom with the data.
    Data {
        /// Data units of tip offset per unit of vector magnitude.
        factor: f64,
    },
    /// The screen length is `px_per_unit * |vector|` logical pixels along the
    /// data-space direction projected through the live transform, so arrows
    /// keep their length under zoom.
    Pixels {
        /// Logical pixels of arrow length per unit of vector magnitude.
        px_per_unit: f64,
    },
}

impl VectorScale {
    /// One value of every variant, in declaration order, with placeholder
    /// payloads: the list the renderer's tests drive through each `match`
    /// that takes a wildcard arm outside this crate. Not a host API (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[
        Self::Data { factor: 1.0 },
        Self::Pixels { px_per_unit: 1.0 },
    ];
}

/// [`VectorScale::ALL`] lists every variant once, in declaration order. A new
/// variant fails to compile here until it is added to `ALL` and given the
/// next position, and `ARMS` counts the arms (#551).
#[cfg(test)]
#[test]
fn vector_scale_all_lists_every_variant() {
    const ARMS: usize = 2;
    let position = |value: &VectorScale| match value {
        VectorScale::Data { .. } => 0,
        VectorScale::Pixels { .. } => 1,
    };
    let positions: Vec<usize> = VectorScale::ALL.iter().map(position).collect();
    assert_eq!(positions, (0..ARMS).collect::<Vec<_>>());
}

/// Which point of the arrow sits on the anchor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum VectorPivot {
    /// The tail sits on the anchor (the default).
    Tail,
    /// The arrow is centred on the anchor.
    Middle,
    /// The tip sits on the anchor.
    Tip,
}

/// A value mapped to arrow colour through `Config.colorbar`, in the same form
/// as the components: a column for [`VectorComponents::Points`], a grid for
/// [`VectorComponents::Grid`].
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum VectorColorMap {
    /// A value column index-aligned with the anchors.
    Column(ColumnId),
    /// A value grid over the coordinate columns.
    Grid(MatrixRef),
}

/// Arrow appearance of a vector series. Pixel sizes are logical pixels, like
/// `point_size`.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct VectorStyle {
    /// The arrow colour when `color_map` is `None`.
    pub color: Color,
    /// Shaft thickness.
    pub width_px: f32,
    /// How the vector's magnitude becomes a length on screen.
    pub scale: VectorScale,
    /// Which point of the arrow sits on the anchor.
    #[cfg_attr(feature = "serde", serde(default = "crate::defaults::vector_pivot"))]
    pub pivot: VectorPivot,
    /// Head length along the shaft. An arrow shorter than its head scales the
    /// head down with it.
    pub head_length_px: f32,
    /// Full head width across the shaft.
    pub head_width_px: f32,
    /// Arrows shorter than this on screen are not drawn.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "VectorStyle::is_zero")
    )]
    pub min_length_px: f32,
    /// Colour each arrow by a value through `Config.colorbar`; the colourbar
    /// is the only authority on the range, scale, ramp and `nan_color`, as for
    /// a heatmap. A series with a colour map and no colourbar is rejected.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub color_map: Option<VectorColorMap>,
    /// Whether a whole-chart fit rewrites [`Self::scale`] from the data
    /// (#357): `Renderer::commit_auto_fit_all` and
    /// `Renderer::fit_vector_scales` set it so the longest vector the
    /// component columns' statistics allow draws about as long as the
    /// spacing between arrows ([`Self::auto_scale_target_px`]). The arrows
    /// always draw at [`Self::scale`]; this flag only says that a fit may
    /// write it. The series constructors turn it on; an explicit scale
    /// ([`Self::fit_scale`], [`Self::fit_scale_3d`], the `vector_scale`
    /// builder) turns it off. A document that omits it reads `false`.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "VectorStyle::is_false")
    )]
    pub auto_scale: bool,
}

impl VectorStyle {
    /// The documented default, built without the `helpers` feature: the
    /// value `VectorStyle::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::vector_style()
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::width_px`], for chained construction.
    pub fn with_width_px(mut self, width_px: f32) -> Self {
        self.width_px = width_px;
        self
    }

    /// Sets [`Self::scale`], for chained construction.
    pub fn with_scale(mut self, scale: VectorScale) -> Self {
        self.scale = scale;
        self
    }

    /// Sets [`Self::pivot`], for chained construction.
    pub fn with_pivot(mut self, pivot: VectorPivot) -> Self {
        self.pivot = pivot;
        self
    }

    /// Sets [`Self::head_length_px`], for chained construction.
    pub fn with_head_length_px(mut self, head_length_px: f32) -> Self {
        self.head_length_px = head_length_px;
        self
    }

    /// Sets [`Self::head_width_px`], for chained construction.
    pub fn with_head_width_px(mut self, head_width_px: f32) -> Self {
        self.head_width_px = head_width_px;
        self
    }

    /// Sets [`Self::min_length_px`], for chained construction.
    pub fn with_min_length_px(mut self, min_length_px: f32) -> Self {
        self.min_length_px = min_length_px;
        self
    }

    /// Sets [`Self::color_map`], for chained construction.
    pub fn with_color_map(mut self, color_map: Option<VectorColorMap>) -> Self {
        self.color_map = color_map;
        self
    }

    /// Sets [`Self::auto_scale`], for chained construction.
    pub fn with_auto_scale(mut self, auto_scale: bool) -> Self {
        self.auto_scale = auto_scale;
        self
    }
}

impl VectorStyle {
    /// The fraction of the spacing between arrows that an auto-scaled
    /// field's longest vector draws ([`Self::auto_scale_target_px`]): a
    /// little short of the spacing, so neighbouring arrows do not touch.
    pub(crate) const AUTO_SCALE_SPACING: f64 = 0.9;

    /// The validation reason for a non-finite or negative pixel size.
    pub const INVALID_PIXELS_REASON: crate::RuleKind = crate::RuleKind::VectorPixels;
    /// The validation reason for a non-finite or zero scale.
    pub const INVALID_SCALE_REASON: crate::RuleKind = crate::RuleKind::VectorScale;

    #[cfg(feature = "serde")]
    fn is_zero(value: &f32) -> bool {
        *value == 0.0
    }

    #[cfg(feature = "serde")]
    fn is_false(value: &bool) -> bool {
        !*value
    }

    /// The length, in logical pixels, that an auto-scaled field fits its
    /// longest vector to (#357): the mean spacing between `arrows` anchors
    /// spread over a `width` × `height` logical-pixel data area,
    /// `sqrt(width * height / arrows)`, times
    /// `Self::AUTO_SCALE_SPACING`, and never shorter than the head
    /// (`head_length_px`), so the smallest fitted arrow still shows one.
    /// A display parameter chosen from the column statistics (rule 1): the
    /// arrow count is the component columns' registered length. `None` for
    /// no arrows or an empty or non-finite area.
    pub fn auto_scale_target_px(&self, arrows: usize, width: f64, height: f64) -> Option<f64> {
        let area = width * height;
        if arrows == 0 || !area.is_finite() || area <= 0.0 {
            return None;
        }
        let spacing = (area / arrows as f64).sqrt() * Self::AUTO_SCALE_SPACING;
        Some(spacing.max(f64::from(self.head_length_px)))
    }

    /// Validate invariants owned by the style itself.
    pub fn validate(&self) -> Result<(), crate::ConfigError> {
        self.validate_rule()
            .map_err(|kind| crate::ConfigError::chart("style", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        let pixels = [
            self.width_px,
            self.head_length_px,
            self.head_width_px,
            self.min_length_px,
        ];
        if pixels.iter().any(|px| !px.is_finite() || *px < 0.0) {
            return Err(Self::INVALID_PIXELS_REASON);
        }
        let scale = match self.scale {
            VectorScale::Data { factor } => factor,
            VectorScale::Pixels { px_per_unit } => px_per_unit,
        };
        if !scale.is_finite() || scale == 0.0 {
            return Err(Self::INVALID_SCALE_REASON);
        }
        Ok(())
    }

    /// Set the scale so the longest vector the bounds allow,
    /// `(max |u|, max |v|)` over `u_bounds` × `v_bounds`, draws `target` long:
    /// logical pixels for [`VectorScale::Pixels`], data units for
    /// [`VectorScale::Data`]. No arrow is longer than `target`; the longest
    /// drawn arrow is shorter when the largest `|u|` and `|v|` come from
    /// different samples. The bounds are the component columns' statistics,
    /// which the host already has.
    ///
    /// An explicit scale: a successful fit turns [`Self::auto_scale`] off,
    /// so a later whole-chart fit keeps it.
    ///
    /// A display helper, like `PointSizeMap::fit_domain`: it writes only the
    /// scale value. A non-finite or zero extent, or a `target` that is not
    /// finite and positive, leaves the style unchanged and returns `false`.
    pub fn fit_scale(&mut self, u_bounds: (f64, f64), v_bounds: (f64, f64), target: f64) -> bool {
        let reach = |(min, max): (f64, f64)| {
            if !min.is_finite() || !max.is_finite() {
                return f64::NAN;
            }
            min.abs().max(max.abs())
        };
        let longest = reach(u_bounds).hypot(reach(v_bounds));
        if !longest.is_finite() || longest <= 0.0 || !target.is_finite() || target <= 0.0 {
            return false;
        }
        match &mut self.scale {
            VectorScale::Data { factor } => *factor = target / longest,
            VectorScale::Pixels { px_per_unit } => *px_per_unit = target / longest,
        }
        self.auto_scale = false;
        true
    }

    /// [`fit_scale`](Self::fit_scale) for a 3D vector field (#211): the
    /// longest vector the bounds allow is `hypot(max |u|, max |v|, max |w|)`
    /// over the three component columns' statistics, and it draws `target`
    /// long. In [`VectorScale::Pixels`] that is its length in the screen plane
    /// at its anchor; an arrow out of that plane is foreshortened by the
    /// camera. The same display helper: a non-finite or zero extent, or a
    /// `target` that is not finite and positive, leaves the style unchanged
    /// and returns `false`.
    pub fn fit_scale_3d(
        &mut self,
        u_bounds: (f64, f64),
        v_bounds: (f64, f64),
        w_bounds: (f64, f64),
        target: f64,
    ) -> bool {
        let reach = |(min, max): (f64, f64)| {
            if !min.is_finite() || !max.is_finite() {
                return f64::NAN;
            }
            min.abs().max(max.abs())
        };
        let (u, v, w) = (reach(u_bounds), reach(v_bounds), reach(w_bounds));
        let longest = (u * u + v * v + w * w).sqrt();
        if !longest.is_finite() || longest <= 0.0 || !target.is_finite() || target <= 0.0 {
            return false;
        }
        match &mut self.scale {
            VectorScale::Data { factor } => *factor = target / longest,
            VectorScale::Pixels { px_per_unit } => *px_per_unit = target / longest,
        }
        self.auto_scale = false;
        true
    }
}

/// The fields of a [`DataRenderType::Vector`] series.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct VectorSeries {
    pub components: VectorComponents,
    pub style: VectorStyle,
}

impl VectorSeries {
    /// Vectors of `components` in the default [`VectorStyle`].
    pub fn new(components: VectorComponents) -> Self {
        Self {
            components,
            style: crate::defaults::vector_style(),
        }
    }

    /// Sets [`Self::components`], for chained construction.
    pub fn with_components(mut self, components: VectorComponents) -> Self {
        self.components = components;
        self
    }

    /// Sets [`Self::style`], for chained construction.
    pub fn with_style(mut self, style: VectorStyle) -> Self {
        self.style = style;
        self
    }
}

/// Without the `vector` feature a vector field or streamlines are refused
/// by name (#620).
#[cfg(all(test, feature = "helpers", not(feature = "vector")))]
#[test]
fn a_vector_series_is_refused_without_the_feature() {
    let config = crate::defaults::config();
    for item in [
        SeriesConfig::vectors("v", "x", "y", "u", "w"),
        SeriesConfig::streamlines("s", "x", "y"),
    ] {
        let error = config
            .validate_series(std::slice::from_ref(&item))
            .unwrap_err();
        assert_eq!(error.series_id.as_deref(), Some(item.series_id.as_str()));
        assert_eq!(
            error.kind,
            crate::RuleKind::FeatureDisabled {
                feature: "vector".into()
            }
        );
    }
}

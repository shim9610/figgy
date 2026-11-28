//! The series, selection and style types of the legacy chart documents
//! ([`crate::categorical::CategoricalChart`], [`crate::box_plot::BoxPlotChart`]
//! and [`crate::radar::RadarChart`]), kept as readers for documents written
//! before 0.13 (#496). A chart is a Cartesian [`crate::Config`] now:
//! `Config::from_categorical`, `Config::from_boxplot` and `Config::from_radar`
//! open these documents as one. New code builds the series kinds of
//! [`crate::data_config`] instead.

use crate::Color;
use crate::data_config::{BoxPlotStyle, CategoryBarStyle, RadarMarker, RadarSeriesStyle};

// Categorical bar charts.

/// Part of the [`CategoricalChart`](crate::categorical::CategoricalChart) reader for documents written before 0.13.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BarSeries {
    pub id: String,
    pub label: String,
    /// Exactly one entry per category. None is missing; Some(0) is a real zero.
    pub values: Vec<Option<f64>>,
    pub color: Color,
    /// Complete override; None inherits the chart style.
    pub style: Option<CategoryBarStyle>,
}

impl BarSeries {
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        values: Vec<Option<f64>>,
        color: Color,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            values,
            color,
            style: None,
        }
    }
}

// Box plots.

/// Actual whisker endpoints, not the theoretical IQR fences. CI endpoints may
/// extend outside Q1/Q3. No sample statistics are inferred by the renderer.
/// Part of the [`BoxPlotChart`](crate::box_plot::BoxPlotChart) reader for documents written before 0.13.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BoxSummary {
    pub q1: f64,
    pub median: f64,
    pub q3: f64,
    pub whisker_low: f64,
    pub whisker_high: f64,
    pub mean: Option<f64>,
    pub sample_count: Option<u64>,
    pub median_ci: Option<[f64; 2]>,
    #[cfg_attr(feature = "serde", serde(default))]
    pub outliers: Vec<f64>,
}

impl BoxSummary {
    pub fn new(low: f64, q1: f64, median: f64, q3: f64, high: f64) -> Self {
        Self {
            q1,
            median,
            q3,
            whisker_low: low,
            whisker_high: high,
            mean: None,
            sample_count: None,
            median_ci: None,
            outliers: vec![],
        }
    }
    pub fn validate(&self) -> Result<(), crate::ConfigError> {
        self.validate_rule()
            .map_err(|kind| crate::ConfigError::chart("box_summary", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        let ordered = [
            self.whisker_low,
            self.q1,
            self.median,
            self.q3,
            self.whisker_high,
        ];
        if ordered.iter().any(|v| !v.is_finite()) || ordered.windows(2).any(|p| p[0] > p[1]) {
            return Err(crate::RuleKind::BoxStatsOrder);
        }
        if self.mean.is_some_and(|v| !v.is_finite()) || self.sample_count == Some(0) {
            return Err(crate::RuleKind::BoxStatsMeanOrCount);
        }
        if self.median_ci.is_some_and(|p| {
            !p[0].is_finite() || !p[1].is_finite() || p[0] > self.median || p[1] < self.median
        }) {
            return Err(crate::RuleKind::BoxStatsMedianCi);
        }
        if self
            .outliers
            .iter()
            .any(|v| !v.is_finite() || (*v >= self.whisker_low && *v <= self.whisker_high))
        {
            return Err(crate::RuleKind::BoxStatsOutliers);
        }
        Ok(())
    }
}

/// Part of the [`BoxPlotChart`](crate::box_plot::BoxPlotChart) reader for documents written before 0.13.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum BoxPlotDirection {
    Vertical,
    Horizontal,
}

/// Part of the [`BoxPlotChart`](crate::box_plot::BoxPlotChart) reader for documents written before 0.13.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BoxPlotSeries {
    pub id: String,
    pub label: String,
    pub values: Vec<Option<BoxSummary>>,
    pub color: Color,
    pub style: Option<BoxPlotStyle>,
}

impl BoxPlotSeries {
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        values: Vec<Option<BoxSummary>>,
        color: Color,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            values,
            color,
            style: None,
        }
    }
}

// Radar charts.

/// One vertex of one series (`category_id` set) or a whole series polygon
/// (`category_id` absent): what hover, selection and hit testing address.
/// Part of the [`RadarChart`](crate::radar::RadarChart) reader for documents written before 0.13.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RadarTarget {
    /// The series the target belongs to.
    pub series_id: String,
    /// The category of the vertex; `None` addresses the whole series.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub category_id: Option<String>,
}

impl RadarTarget {
    /// A whole-series target.
    pub fn series(series: impl Into<String>) -> Self {
        Self {
            series_id: series.into(),
            category_id: None,
        }
    }
    /// The vertex of `series` on `category`'s spoke.
    pub fn vertex(series: impl Into<String>, category: impl Into<String>) -> Self {
        Self {
            series_id: series.into(),
            category_id: Some(category.into()),
        }
    }
}

/// The grid behind the series: rings as regular polygons through the spokes
/// (the classic spider web) or as circles.
/// Part of the [`RadarChart`](crate::radar::RadarChart) reader for documents written before 0.13.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum RadarGridShape {
    /// Rings as regular polygons through the spokes (the default).
    Polygon,
    /// Rings as circles.
    Circle,
}

/// The chart-wide appearance: spoke layout, grid, and the series defaults a
/// `RadarSeriesStyle` can override.
/// Part of the [`RadarChart`](crate::radar::RadarChart) reader for documents written before 0.13.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::radar_style")
)]
pub struct RadarStyle {
    /// Where the first category's spoke points, in degrees; -90 is up.
    pub start_angle_degrees: f32,
    /// Whether the categories follow clockwise on screen.
    pub clockwise: bool,
    /// Polygon or circular rings.
    pub grid_shape: RadarGridShape,
    /// Colour of the spokes.
    pub spoke_color: Color,
    /// Colour of the rings.
    pub ring_color: Color,
    /// Default outline width of a series, in logical pixels.
    pub line_width_px: f32,
    /// Alpha of a series' fill when its style names no fill colour.
    pub fill_opacity: f32,
    /// Default marker at every vertex.
    pub marker: RadarMarker,
    /// Default marker diameter (circle) or side length (square) in logical
    /// pixels.
    pub marker_size_px: f32,
    /// Added to the colour of the hovered or selected series by the former
    /// renderer. [`Config::from_radar`](crate::config::Config::from_radar)
    /// does not carry it: a picked vertex takes the picked ring instead.
    pub emphasis_brightness: f32,
}

/// One series: a closed polygon with one value per category.
/// Part of the [`RadarChart`](crate::radar::RadarChart) reader for documents written before 0.13.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RadarSeries {
    /// Stable identity used by targets and the web wrapper.
    pub id: String,
    /// Legend text.
    pub label: String,
    /// `values[i]` belongs to `categories[i]`. A non-finite value breaks the
    /// outline at that spoke and drops the series' fill.
    pub values: Vec<f64>,
    /// The outline and marker colour; the fill uses it at `fill_opacity`
    /// unless the series style names a fill.
    pub color: Color,
    /// Per-series overrides of the chart style.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub style: Option<RadarSeriesStyle>,
}

impl RadarSeries {
    /// A series in the chart style, with no overrides.
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        values: Vec<f64>,
        color: Color,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            values,
            color,
            style: None,
        }
    }
}

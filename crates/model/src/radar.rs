//! The legacy radar (spider) chart document, kept as a reader.
//!
//! A radar chart is a polar chart now: a `Config` with
//! [`Config::polar`](crate::config::Config::polar), a categorical angle axis
//! ([`crate::config::AxisOptions::categories`] on `bottom_x`) and one
//! [`DataRenderType::Radar`](crate::data_config::DataRenderType::Radar)
//! series per radar series, whose values are a column of the renderer's
//! column pool. A [`RadarChart`] document still parses and validates here,
//! and `Config::from_radar` turns it into that chart and the uploads of its
//! values. Values are the host's; the renderer never normalizes a spoke to
//! its own range. The type is the reader for documents written before 0.13.

use crate::{Color, categorical::Category};
use std::collections::HashSet;

/// The marker, label and series style types live with the series kinds
/// now ([`crate::data_config::DataRenderType::Radar`]); these paths keep
/// working.
pub use crate::data_config::{RadarLabels, RadarMarker, RadarSeriesStyle};

/// The fewest categories (spokes) a radar chart draws.
pub const MIN_RADAR_CATEGORIES: usize = 3;

/// One vertex of one series (`category_id` set) or a whole series polygon
/// (`category_id` absent): what hover, selection and hit testing address.
/// Part of the [`RadarChart`] reader for documents written before 0.13.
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
/// Part of the [`RadarChart`] reader for documents written before 0.13.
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
/// Part of the [`RadarChart`] reader for documents written before 0.13.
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
/// Part of the [`RadarChart`] reader for documents written before 0.13.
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

/// The reader for radar chart documents written before 0.13.
/// [`Self::validate`] checks it, and
/// `Config::from_radar` opens it as a polar chart of radar series.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::radar_chart")
)]
#[non_exhaustive]
pub struct RadarChart {
    /// Editable decoration positions and selection, in logical pixels.
    #[cfg_attr(
        feature = "serde",
        serde(default = "crate::defaults::decoration_layout")
    )]
    pub decorations: crate::DecorationLayout,
    /// Legacy plain title, used only when `chart_title` is absent.
    pub title: String,
    /// Independent rich title. Position remains in `decorations`.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub chart_title: Option<crate::BoundedTitleOptions>,
    /// The layer the document's pointer interaction targeted. The document
    /// has no overlays, so only `Base` and `Annotations` are meaningful here.
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::defaults::layer_ref",
            skip_serializing_if = "crate::LayerRef::is_base"
        )
    )]
    pub active_layer: crate::LayerRef,
    /// The dedicated annotation layer, shared with every chart family.
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::defaults::annotation_layer",
            skip_serializing_if = "crate::AnnotationLayer::is_default"
        )
    )]
    pub annotations: crate::AnnotationLayer,
    /// One spoke per category, in drawing order from `start_angle_degrees`.
    pub categories: Vec<Category>,
    /// The series, drawn in order; every fill before any outline.
    pub series: Vec<RadarSeries>,
    /// Chart-wide appearance and series defaults.
    pub style: RadarStyle,
    /// The hovered vertex or series. The former renderer brightened its
    /// series by `emphasis_brightness` and grew a hovered vertex's marker
    /// like a selected one; `Config::from_radar` does not carry it.
    pub hovered: Option<RadarTarget>,
    /// The selected vertex or series; a selected vertex grows its marker.
    pub selected: Option<RadarTarget>,
    /// Which vertices carry data labels.
    pub labels: RadarLabels,
    /// Decimals of the data labels, at most 6. The value axis labels ignore
    /// it and show each ring value with trailing zeros trimmed.
    pub label_decimals: usize,
    /// Appended to every data label, such as a unit.
    pub value_suffix: String,
    /// The one value axis every spoke shares, from the centre (`[0]`) to the
    /// outer ring (`[1]`): the fixed radius axis of the chart
    /// [`Config::from_radar`](crate::config::Config::from_radar) reads.
    /// `None` leaves the range to the host's fit (the browser wrapper fits
    /// the supplied values with a nice range starting at zero when every
    /// value is non-negative). A value below the start is not drawn, so the
    /// outline breaks there; a value above the end is clipped at the outer
    /// ring.
    pub value_range: Option<[f64; 2]>,
    /// Ring spacing in value units: the radius axis' major spacing, under
    /// that axis' tick limits. `None` picks a nice spacing for about five
    /// rings.
    pub ring_spacing: Option<f64>,
    /// Whether rings and spokes are drawn.
    pub grid: bool,
    /// Whether the legend is drawn.
    pub legend: bool,
    /// Font family of every text; empty for the bundled default.
    pub font_family: String,
    /// Base font size of labels, in logical pixels.
    pub font_size: f32,
    /// The text sizes by role (#357, [`crate::DocumentTextSizes`]): the
    /// title, the axis titles, the tick labels and the legend. `None` (key
    /// absent in JSON, every document written before the field) draws every
    /// text at `font_size` and the title half as large again; the Rust
    /// `Default` sets the documented Cartesian chart's sizes
    /// ([`crate::DocumentTextSizes::CARTESIAN`]).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub text_sizes: Option<crate::DocumentTextSizes>,
    /// Colour of every text.
    pub text_color: Color,
    /// The frame's clear colour.
    pub background: Color,
}

impl RadarChart {
    /// The documented default, built without the `helpers` feature: the
    /// value `RadarChart::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::radar_chart()
    }

    /// Sets [`Self::decorations`], for chained construction.
    pub fn with_decorations(mut self, decorations: crate::DecorationLayout) -> Self {
        self.decorations = decorations;
        self
    }

    /// Sets [`Self::title`], for chained construction.
    pub fn with_title(mut self, title: String) -> Self {
        self.title = title;
        self
    }

    /// Sets [`Self::chart_title`], for chained construction.
    pub fn with_chart_title(mut self, chart_title: Option<crate::BoundedTitleOptions>) -> Self {
        self.chart_title = chart_title;
        self
    }

    /// Sets [`Self::active_layer`], for chained construction.
    pub fn with_active_layer(mut self, active_layer: crate::LayerRef) -> Self {
        self.active_layer = active_layer;
        self
    }

    /// Sets [`Self::annotations`], for chained construction.
    pub fn with_annotations(mut self, annotations: crate::AnnotationLayer) -> Self {
        self.annotations = annotations;
        self
    }

    /// Sets [`Self::categories`], for chained construction.
    pub fn with_categories(mut self, categories: Vec<Category>) -> Self {
        self.categories = categories;
        self
    }

    /// Sets [`Self::series`], for chained construction.
    pub fn with_series(mut self, series: Vec<RadarSeries>) -> Self {
        self.series = series;
        self
    }

    /// Sets [`Self::style`], for chained construction.
    pub fn with_style(mut self, style: RadarStyle) -> Self {
        self.style = style;
        self
    }

    /// Sets [`Self::hovered`], for chained construction.
    pub fn with_hovered(mut self, hovered: Option<RadarTarget>) -> Self {
        self.hovered = hovered;
        self
    }

    /// Sets [`Self::selected`], for chained construction.
    pub fn with_selected(mut self, selected: Option<RadarTarget>) -> Self {
        self.selected = selected;
        self
    }

    /// Sets [`Self::labels`], for chained construction.
    pub fn with_labels(mut self, labels: RadarLabels) -> Self {
        self.labels = labels;
        self
    }

    /// Sets [`Self::label_decimals`], for chained construction.
    pub fn with_label_decimals(mut self, label_decimals: usize) -> Self {
        self.label_decimals = label_decimals;
        self
    }

    /// Sets [`Self::value_suffix`], for chained construction.
    pub fn with_value_suffix(mut self, value_suffix: String) -> Self {
        self.value_suffix = value_suffix;
        self
    }

    /// Sets [`Self::value_range`], for chained construction.
    pub fn with_value_range(mut self, value_range: Option<[f64; 2]>) -> Self {
        self.value_range = value_range;
        self
    }

    /// Sets [`Self::ring_spacing`], for chained construction.
    pub fn with_ring_spacing(mut self, ring_spacing: Option<f64>) -> Self {
        self.ring_spacing = ring_spacing;
        self
    }

    /// Sets [`Self::grid`], for chained construction.
    pub fn with_grid(mut self, grid: bool) -> Self {
        self.grid = grid;
        self
    }

    /// Sets [`Self::legend`], for chained construction.
    pub fn with_legend(mut self, legend: bool) -> Self {
        self.legend = legend;
        self
    }

    /// Sets [`Self::font_family`], for chained construction.
    pub fn with_font_family(mut self, font_family: String) -> Self {
        self.font_family = font_family;
        self
    }

    /// Sets [`Self::font_size`], for chained construction.
    pub fn with_font_size(mut self, font_size: f32) -> Self {
        self.font_size = font_size;
        self
    }

    /// Sets [`Self::text_sizes`], for chained construction.
    pub fn with_text_sizes(mut self, text_sizes: Option<crate::DocumentTextSizes>) -> Self {
        self.text_sizes = text_sizes;
        self
    }

    /// Sets [`Self::text_color`], for chained construction.
    pub fn with_text_color(mut self, text_color: Color) -> Self {
        self.text_color = text_color;
        self
    }

    /// Sets [`Self::background`], for chained construction.
    pub fn with_background(mut self, background: Color) -> Self {
        self.background = background;
        self
    }
}

impl RadarChart {
    /// The layer the document's pointer interaction targeted, as the reader
    /// carries it: the document has no overlays or subplots, so an
    /// `Overlay`, `Subplot` or `SubplotOverlay` value reads as `Base`.
    pub fn active_layer(&self) -> crate::LayerRef {
        self.active_layer.bounded()
    }
    /// The title to draw: `chart_title`, or the legacy `title` in the chart
    /// font and colour.
    /// The text sizes the document draws with (#357): `text_sizes`, or every
    /// role at `font_size` with the title half as large again
    /// ([`crate::DocumentTextSizes::resolved`]).
    pub fn resolved_text_sizes(&self) -> crate::DocumentTextSizes {
        crate::DocumentTextSizes::resolved(self.text_sizes.as_ref(), self.font_size)
    }

    pub fn resolved_title(&self) -> crate::BoundedTitleOptions {
        crate::BoundedTitleOptions::resolved(
            self.chart_title.as_ref(),
            &self.title,
            &self.font_family,
            self.font_size,
            self.text_sizes.as_ref(),
            self.text_color,
        )
    }
    /// The series with `id`.
    pub fn series(&self, id: &str) -> Option<&RadarSeries> {
        self.series.iter().find(|s| s.id == id)
    }
    /// The value at `target`'s vertex, or `None` for a series target, an
    /// unknown id or a category the series has no value for.
    pub fn value(&self, target: &RadarTarget) -> Option<f64> {
        let category = target.category_id.as_deref()?;
        let i = self.categories.iter().position(|c| c.id == category)?;
        self.series(&target.series_id)?.values.get(i).copied()
    }
    /// Whether `target` names something this chart draws.
    pub fn contains(&self, target: &RadarTarget) -> bool {
        match target.category_id.as_deref() {
            None => self.series(&target.series_id).is_some(),
            Some(_) => self.value(target).is_some(),
        }
    }
    /// Check the limits and invariants the renderer relies on: category and
    /// series counts, unique ids, one value per category, finite style
    /// numbers, a valid value axis and targets that exist.
    pub fn validate(&self) -> Result<(), crate::RuleKind> {
        self.decorations.validate()?;
        self.annotations.validate()?;
        self.resolved_title().validate()?;
        let (n, m) = (self.categories.len(), self.series.len());
        if n < MIN_RADAR_CATEGORIES || m == 0 {
            return Err(crate::RuleKind::RadarChartLimits);
        }
        let mut ids = HashSet::new();
        for c in &self.categories {
            if c.id.is_empty() || !text(&c.id, 80) || !text(&c.label, 80) || !ids.insert(&c.id) {
                return Err(crate::RuleKind::BoxPlotChartCategory);
            }
        }
        ids.clear();
        for s in &self.series {
            if s.id.is_empty()
                || !text(&s.id, 80)
                || !text(&s.label, 80)
                || !ids.insert(&s.id)
                || s.values.len() != n
                || !color(s.color)
            {
                return Err(crate::RuleKind::BoxPlotChartSeries);
            }
            if let Some(st) = &s.style {
                st.validate()?;
            }
        }
        let st = &self.style;
        if !st.start_angle_degrees.is_finite()
            || !range(st.line_width_px, 0.0, 12.0)
            || !range(st.fill_opacity, 0.0, 1.0)
            || !range(st.marker_size_px, 1.0, 24.0)
            || !range(st.emphasis_brightness, 0.0, 0.5)
            || !color(st.spoke_color)
            || !color(st.ring_color)
        {
            return Err(crate::RuleKind::RadarChartSeriesStyle);
        }
        if !(range(self.font_size, 8.0, 32.0)
            && self.text_sizes.is_none_or(|sizes| sizes.is_valid()))
            || !color(self.text_color)
            || !color(self.background)
            || self.label_decimals > 6
            || !text(&self.font_family, 160)
            || !text(&self.value_suffix, 24)
            || !text(&self.title, 160)
        {
            return Err(crate::RuleKind::RadarChartStyle);
        }
        if self
            .value_range
            .is_some_and(|r| !r[0].is_finite() || !r[1].is_finite() || r[0] >= r[1])
        {
            return Err(crate::RuleKind::RadarChartValueRange);
        }
        if self
            .ring_spacing
            .is_some_and(|s| !s.is_finite() || s <= 0.0)
        {
            return Err(crate::RuleKind::RadarChartRingSpacing);
        }
        for t in [&self.hovered, &self.selected].into_iter().flatten() {
            if !self.contains(t) {
                return Err(crate::RuleKind::RadarChartInteractionTarget);
            }
        }
        Ok(())
    }
}
fn text(s: &str, max: usize) -> bool {
    s.chars().count() <= max && !s.chars().any(char::is_control)
}
fn range(v: f32, a: f32, b: f32) -> bool {
    v.is_finite() && (a..=b).contains(&v)
}
fn color(c: Color) -> bool {
    [c.r, c.g, c.b, c.a].into_iter().all(|v| range(v, 0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn chart() -> RadarChart {
        RadarChart {
            categories: vec![
                Category::new("a", "A"),
                Category::new("b", "B"),
                Category::new("c", "C"),
            ],
            series: vec![RadarSeries::new(
                "s",
                "S",
                vec![1.0, 2.0, 3.0],
                Color::WHITE,
            )],
            ..crate::defaults::radar_chart()
        }
    }
    #[test]
    fn limits_and_value_counts_are_validated() {
        let mut c = chart();
        assert!(c.validate().is_ok());
        c.categories.pop();
        assert!(c.validate().is_err(), "two categories are not a polygon");
        c = chart();
        c.series[0].values.pop();
        assert!(c.validate().is_err(), "one value per category");
        c = chart();
        // No category cap (#107): 65 and 100 spokes are accepted.
        for n in [64, 65, 100] {
            c.categories = (0..n).map(|i| Category::new(i.to_string(), "A")).collect();
            c.series[0].values = vec![1.0; n];
            assert!(c.validate().is_ok(), "{n} categories");
        }
        c.categories.truncate(64);
        c.series[0].values.truncate(64);
        // No series cap (#107 R3): 17 and 20 series are accepted.
        for m in [17, 20] {
            c.series = (0..m)
                .map(|i| RadarSeries::new(i.to_string(), "S", vec![1.0; 64], Color::WHITE))
                .collect();
            assert!(c.validate().is_ok(), "{m} series");
        }
        c.series.clear();
        assert!(c.validate().is_err(), "no series");
    }
    #[test]
    fn non_finite_values_are_allowed_as_gaps() {
        let mut c = chart();
        c.series[0].values[1] = f64::NAN;
        assert!(c.validate().is_ok());
        assert!(c.value(&RadarTarget::vertex("s", "b")).unwrap().is_nan());
    }
    #[test]
    fn targets_name_a_series_or_one_of_its_vertices() {
        let mut c = chart();
        assert!(c.contains(&RadarTarget::series("s")));
        assert!(c.contains(&RadarTarget::vertex("s", "b")));
        assert!(!c.contains(&RadarTarget::vertex("s", "nope")));
        assert!(!c.contains(&RadarTarget::series("nope")));
        assert_eq!(c.value(&RadarTarget::vertex("s", "c")), Some(3.0));
        assert_eq!(c.value(&RadarTarget::series("s")), None);
        c.selected = Some(RadarTarget::vertex("s", "nope"));
        assert!(c.validate().is_err());
        c.selected = Some(RadarTarget::series("s"));
        assert!(c.validate().is_ok());
    }
    #[test]
    fn ranges_and_style_are_validated() {
        let mut c = chart();
        c.value_range = Some([1.0, 1.0]);
        assert!(c.validate().is_err());
        c.value_range = Some([-1.0, 5.0]);
        assert!(c.validate().is_ok());
        c.ring_spacing = Some(0.0);
        assert!(c.validate().is_err());
        c.ring_spacing = Some(0.5);
        assert!(c.validate().is_ok());
        c.style.fill_opacity = 1.5;
        assert!(c.validate().is_err());
        c = chart();
        c.style.start_angle_degrees = f32::NAN;
        assert!(c.validate().is_err());
    }
    #[cfg(feature = "serde")]
    #[test]
    fn complete_ssot_round_trips_and_omits_defaults() {
        let mut c = chart();
        c.series[0].style = Some(RadarSeriesStyle {
            marker: Some(RadarMarker::Square),
            ..crate::defaults::radar_series_style()
        });
        c.style.grid_shape = RadarGridShape::Circle;
        c.selected = Some(RadarTarget::vertex("s", "b"));
        c.hovered = Some(RadarTarget::series("s"));
        c.value_range = Some([0.0, 5.0]);
        let json = serde_json::to_string(&c).unwrap();
        let back: RadarChart = serde_json::from_str(&json).unwrap();
        assert_eq!(c, back);
        back.validate().unwrap();
        let minimal: RadarChart = serde_json::from_str(
            r#"{"categories":[{"id":"a","label":"A"},{"id":"b","label":"B"},{"id":"c","label":"C"}],
                "series":[{"id":"s","label":"S","values":[1,2,3],"color":{"r":1,"g":1,"b":1,"a":1}}]}"#,
        )
        .unwrap();
        // A document without `text_sizes` keeps the legacy single size
        // (#357); the Rust default carries the Cartesian sizes.
        assert_eq!(minimal.text_sizes, None);
        assert_eq!(
            chart().text_sizes,
            Some(crate::DocumentTextSizes::CARTESIAN)
        );
        assert_eq!(
            minimal,
            RadarChart {
                text_sizes: None,
                ..chart()
            }
        );
        let series_target = serde_json::to_string(&RadarTarget::series("s")).unwrap();
        assert_eq!(series_target, r#"{"series_id":"s"}"#);
    }
}

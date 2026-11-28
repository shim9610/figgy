//! The legacy box plot document, kept as a reader.
//!
//! A box plot is a Cartesian chart now: a `Config` with a categorical axis
//! ([`crate::config::AxisOptions::categories`]), `Config::bar_groups` and one
//! [`DataRenderType::BoxPlot`](crate::data_config::DataRenderType::BoxPlot)
//! series per box series, whose statistics are a record and whose outliers
//! are a ragged column of the renderer's column pool. A [`BoxPlotChart`]
//! document still parses and validates here, and `Config::from_boxplot`
//! turns it into that chart and the uploads of its summaries. Statistical
//! policy belongs to the host: the summaries are precomputed. The type is
//! the reader for documents written before 0.13.

#[cfg(test)]
use crate::Material;
use crate::{Color, categorical::Category};

/// The box types live with the series kinds now
/// ([`crate::data_config::DataRenderType::BoxPlot`]); these paths keep
/// working.
pub use crate::data_config::{
    BoxOutlierShape, BoxPlotLabels, BoxPlotOverride, BoxPlotStyle, BoxPlotTarget,
};
use std::collections::HashSet;

/// Actual whisker endpoints, not the theoretical IQR fences. CI endpoints may
/// extend outside Q1/Q3. No sample statistics are inferred by the renderer.
/// Part of the [`BoxPlotChart`] reader for documents written before 0.13.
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
    pub fn validate(&self) -> Result<(), crate::RuleKind> {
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
/// Part of the [`BoxPlotChart`] reader for documents written before 0.13.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum BoxPlotDirection {
    Vertical,
    Horizontal,
}

/// Part of the [`BoxPlotChart`] reader for documents written before 0.13.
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
/// The reader for box plot documents written before 0.13.
/// [`Self::validate`] checks it, and
/// `Config::from_boxplot` opens it as a Cartesian chart of box plot series.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::box_plot_chart")
)]
#[non_exhaustive]
pub struct BoxPlotChart {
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
    pub categories: Vec<Category>,
    pub series: Vec<BoxPlotSeries>,
    pub direction: BoxPlotDirection,
    pub style: BoxPlotStyle,
    pub overrides: Vec<BoxPlotOverride>,
    pub hovered: Option<BoxPlotTarget>,
    pub selected: Option<BoxPlotTarget>,
    pub labels: BoxPlotLabels,
    pub label_decimals: usize,
    pub value_suffix: String,
    pub value_title: String,
    pub category_title: String,
    /// None fits ALL supplied summary values, including hidden means/outliers/CI.
    /// Some fixes the linear viewport; geometry and picking are clipped to it.
    pub value_range: Option<[f64; 2]>,
    pub grid: bool,
    pub legend: bool,
    pub group_width: f32,
    pub box_gap: f32,
    pub font_family: String,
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
    pub text_color: Color,
    pub background: Color,
}

impl BoxPlotChart {
    /// The documented default, built without the `helpers` feature: the
    /// value `BoxPlotChart::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::box_plot_chart()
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
    pub fn with_series(mut self, series: Vec<BoxPlotSeries>) -> Self {
        self.series = series;
        self
    }

    /// Sets [`Self::direction`], for chained construction.
    pub fn with_direction(mut self, direction: BoxPlotDirection) -> Self {
        self.direction = direction;
        self
    }

    /// Sets [`Self::style`], for chained construction.
    pub fn with_style(mut self, style: BoxPlotStyle) -> Self {
        self.style = style;
        self
    }

    /// Sets [`Self::overrides`], for chained construction.
    pub fn with_overrides(mut self, overrides: Vec<BoxPlotOverride>) -> Self {
        self.overrides = overrides;
        self
    }

    /// Sets [`Self::hovered`], for chained construction.
    pub fn with_hovered(mut self, hovered: Option<BoxPlotTarget>) -> Self {
        self.hovered = hovered;
        self
    }

    /// Sets [`Self::selected`], for chained construction.
    pub fn with_selected(mut self, selected: Option<BoxPlotTarget>) -> Self {
        self.selected = selected;
        self
    }

    /// Sets [`Self::labels`], for chained construction.
    pub fn with_labels(mut self, labels: BoxPlotLabels) -> Self {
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

    /// Sets [`Self::value_title`], for chained construction.
    pub fn with_value_title(mut self, value_title: String) -> Self {
        self.value_title = value_title;
        self
    }

    /// Sets [`Self::category_title`], for chained construction.
    pub fn with_category_title(mut self, category_title: String) -> Self {
        self.category_title = category_title;
        self
    }

    /// Sets [`Self::value_range`], for chained construction.
    pub fn with_value_range(mut self, value_range: Option<[f64; 2]>) -> Self {
        self.value_range = value_range;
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

    /// Sets [`Self::group_width`], for chained construction.
    pub fn with_group_width(mut self, group_width: f32) -> Self {
        self.group_width = group_width;
        self
    }

    /// Sets [`Self::box_gap`], for chained construction.
    pub fn with_box_gap(mut self, box_gap: f32) -> Self {
        self.box_gap = box_gap;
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

impl BoxPlotChart {
    /// The layer the document's pointer interaction targeted, as the reader
    /// carries it: the document has no overlays or subplots, so an
    /// `Overlay`, `Subplot` or `SubplotOverlay` value reads as `Base`.
    pub fn active_layer(&self) -> crate::LayerRef {
        self.active_layer.bounded()
    }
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

    pub fn summary(&self, target: &BoxPlotTarget) -> Option<&BoxSummary> {
        let i = self
            .categories
            .iter()
            .position(|c| c.id == target.category_id)?;
        self.series
            .iter()
            .find(|s| s.id == target.series_id)?
            .values
            .get(i)?
            .as_ref()
    }
    pub fn box_override(&self, target: &BoxPlotTarget) -> Option<&BoxPlotOverride> {
        self.overrides.iter().find(|o| &o.target == target)
    }
    pub fn resolved_style(&self, target: &BoxPlotTarget) -> Option<&BoxPlotStyle> {
        let s = self.series.iter().find(|s| s.id == target.series_id)?;
        self.summary(target)?;
        Some(
            self.box_override(target)
                .and_then(|o| o.style.as_ref())
                .or(s.style.as_ref())
                .unwrap_or(&self.style),
        )
    }
    pub fn validate(&self) -> Result<(), crate::RuleKind> {
        self.decorations.validate()?;
        self.annotations.validate()?;
        self.resolved_title().validate()?;
        let (n, m) = (self.categories.len(), self.series.len());
        if n == 0 || m == 0 {
            return Err(crate::RuleKind::BoxPlotChartLimits);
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
            for v in s.values.iter().flatten() {
                v.validate()?;
            }
        }
        self.style.validate()?;
        if !(range(self.font_size, 8.0, 32.0)
            && self.text_sizes.is_none_or(|sizes| sizes.is_valid()))
            || !range(self.group_width, 0.1, 0.95)
            || !range(self.box_gap, 0.0, 24.0)
            || !color(self.text_color)
            || !color(self.background)
            || self.label_decimals > 6
            || !text(&self.font_family, 160)
            || !text(&self.value_suffix, 24)
        {
            return Err(crate::RuleKind::BoxPlotChartStyle);
        }
        for s in [&self.title, &self.value_title, &self.category_title] {
            if !text(s, 160) {
                return Err(crate::RuleKind::BoxPlotChartTitle);
            }
        }
        if self
            .value_range
            .is_some_and(|r| !r[0].is_finite() || !r[1].is_finite() || r[0] >= r[1])
        {
            return Err(crate::RuleKind::BoxPlotChartValueRange);
        }
        let mut targets = HashSet::new();
        for o in &self.overrides {
            if !self.categories.iter().any(|c| c.id == o.target.category_id)
                || !self.series.iter().any(|s| s.id == o.target.series_id)
                || !targets.insert(&o.target)
                || o.color.is_some_and(|c| !color(c))
            {
                return Err(crate::RuleKind::BoxPlotChartOverride);
            }
            if let Some(st) = &o.style {
                st.validate()?;
            }
        }
        for (i, c) in self.categories.iter().enumerate() {
            for s in &self.series {
                if let Some(v) = &s.values[i] {
                    let target = BoxPlotTarget::new(&c.id, &s.id);
                    // A box with a value always resolves a style: its series
                    // exists and its summary is the value read here.
                    let style = self
                        .resolved_style(&target)
                        .ok_or(crate::RuleKind::BoxPlotChartUnresolvedStyle)?;
                    if style.notched && v.median_ci.is_none() {
                        return Err(crate::RuleKind::BoxPlotChartNotchWithoutCi);
                    }
                }
            }
        }
        for t in [&self.hovered, &self.selected].into_iter().flatten() {
            if self.summary(t).is_none() {
                return Err(crate::RuleKind::BoxPlotChartInteractionTarget);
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
    fn chart() -> BoxPlotChart {
        BoxPlotChart {
            categories: vec![Category::new("a", "A"), Category::new("b", "B")],
            series: vec![BoxPlotSeries::new(
                "s",
                "S",
                vec![Some(BoxSummary::new(1., 2., 3., 4., 5.)), None],
                Color::WHITE,
            )],
            ..crate::defaults::box_plot_chart()
        }
    }
    #[test]
    fn boxes_reject_toon_and_pearl_at_every_style_level() {
        for material in [Material::Toon, Material::Pearl] {
            let mut c = chart();
            c.style.material = material;
            assert_eq!(c.validate(), Err(crate::RuleKind::BoxMaterial));
            let mut c = chart();
            c.series[0].style = Some(BoxPlotStyle {
                material,
                ..crate::defaults::box_plot_style()
            });
            assert_eq!(c.validate(), Err(crate::RuleKind::BoxMaterial));
            let mut c = chart();
            let mut o = BoxPlotOverride::new(BoxPlotTarget::new("a", "s"));
            o.style = Some(BoxPlotStyle {
                material,
                ..crate::defaults::box_plot_style()
            });
            c.overrides.push(o);
            assert_eq!(c.validate(), Err(crate::RuleKind::BoxMaterial));
        }
        for material in [
            Material::Flat,
            Material::Matte,
            Material::Ceramic,
            Material::BrushedMetal,
            Material::Paper,
            Material::Wood,
            Material::SatinMetal,
            Material::Enamel,
            Material::Hatch,
        ] {
            let mut c = chart();
            c.style.material = material;
            assert_eq!(c.validate(), Ok(()), "{material:?}");
        }
        assert_eq!(crate::defaults::box_plot_style().material, Material::Matte);
    }
    #[test]
    fn summaries_reject_invalid_order_nonfinite_and_nonoutliers() {
        let v = BoxSummary::new(1., 2., 3., 4., 5.);
        assert!(v.validate().is_ok());
        for invalid in [
            BoxSummary::new(2., 1., 3., 4., 5.),
            BoxSummary::new(1., 4., 3., 4., 5.),
            BoxSummary::new(1., 2., 3., 2., 5.),
            BoxSummary::new(1., 2., 3., 4., 3.),
            BoxSummary::new(1., 2., f64::NAN, 4., 5.),
        ] {
            assert!(invalid.validate().is_err());
        }
        for value in [1., 3., 5., f64::INFINITY] {
            let mut x = v.clone();
            x.outliers.push(value);
            assert!(x.validate().is_err());
        }
        let mut x = v.clone();
        x.outliers = vec![-1., 9.];
        x.mean = Some(2.5);
        assert!(x.validate().is_ok());
        x.mean = Some(f64::NAN);
        assert!(x.validate().is_err());
        assert!(BoxSummary::new(3., 3., 3., 3., 3.).validate().is_ok());
    }
    #[test]
    fn notches_require_explicit_ci_at_every_style_level_and_keep_extended_ci() {
        let mut c = chart();
        c.style.notched = true;
        assert!(c.validate().is_err());
        c.series[0].values[0].as_mut().unwrap().median_ci = Some([-5., 10.]);
        assert!(c.validate().is_ok());
        assert_eq!(
            c.summary(&BoxPlotTarget::new("a", "s")).unwrap().median_ci,
            Some([-5., 10.])
        );
        c.series[0].values[0].as_mut().unwrap().median_ci = None;
        c.style.notched = false;
        c.series[0].style = Some(BoxPlotStyle {
            notched: true,
            ..crate::defaults::box_plot_style()
        });
        assert!(c.validate().is_err());
        c.series[0].style = None;
        let mut o = BoxPlotOverride::new(BoxPlotTarget::new("a", "s"));
        o.style = Some(BoxPlotStyle {
            notched: true,
            ..crate::defaults::box_plot_style()
        });
        c.overrides.push(o);
        assert!(c.validate().is_err());
        c.series[0].values[0].as_mut().unwrap().median_ci = Some([4., 6.]);
        assert!(c.validate().is_err());
        c.series[0].values[0].as_mut().unwrap().median_ci = Some([3., 3.]);
        assert!(c.validate().is_ok());
    }
    #[test]
    fn series_categories_boxes_and_outliers_are_not_bounded() {
        for (n, m, valid) in [
            (64, 8, true),
            (32, 16, true),
            // No category or box cap (#107): 65 and 300 categories, and
            // 33 x 16 past the old 512 entries, are accepted.
            (65, 1, true),
            (300, 1, true),
            // No series cap (#107 R3): 17 and 20 series are accepted.
            (1, 17, true),
            (4, 20, true),
            (33, 16, true),
            (0, 1, false),
        ] {
            let mut c = chart();
            c.categories = (0..n).map(|i| Category::new(i.to_string(), "A")).collect();
            c.series = (0..m)
                .map(|i| {
                    BoxPlotSeries::new(
                        i.to_string(),
                        "S",
                        vec![Some(BoxSummary::new(1., 2., 3., 4., 5.)); n],
                        Color::WHITE,
                    )
                })
                .collect();
            assert_eq!(c.validate().is_ok(), valid, "{n}x{m}");
        }
        // The outliers become a ragged column (`Config::from_boxplot`), so
        // they have no count cap either (#107): 129 per box and 33 x 128 =
        // 4224 per chart, past the old 128 and 4096, are accepted.
        let mut c = chart();
        let v = c.series[0].values[0].as_mut().unwrap();
        v.outliers = vec![9.; 129];
        assert!(c.validate().is_ok());
        c.categories = (0..33).map(|i| Category::new(i.to_string(), "A")).collect();
        let mut v = BoxSummary::new(1., 2., 3., 4., 5.);
        v.outliers = vec![9.; 128];
        c.series[0].values = vec![Some(v); 33];
        assert!(c.validate().is_ok());
        // The other outlier rules stay.
        c.series[0].values[0].as_mut().unwrap().outliers[0] = 4.5;
        assert!(c.validate().is_err(), "an outlier inside the whiskers");
        c.series[0].values[0].as_mut().unwrap().outliers[0] = f64::NAN;
        assert!(c.validate().is_err(), "a non-finite outlier");
    }
    #[test]
    fn style_ranges_and_override_targets_are_validated() {
        for edit in [
            |s: &mut BoxPlotStyle| s.corner_radius = 4.,
            |s: &mut BoxPlotStyle| s.notch_depth = 0.5,
            |s: &mut BoxPlotStyle| s.gloss = f32::NAN,
            |s: &mut BoxPlotStyle| s.whisker_width = -1.,
            |s: &mut BoxPlotStyle| s.outlier_color.a = 2.,
        ] {
            for level in 0..3 {
                let mut c = chart();
                let mut st = crate::defaults::box_plot_style();
                edit(&mut st);
                match level {
                    0 => c.style = st,
                    1 => c.series[0].style = Some(st),
                    _ => {
                        let mut o = BoxPlotOverride::new(BoxPlotTarget::new("a", "s"));
                        o.style = Some(st);
                        c.overrides.push(o);
                    }
                }
                assert!(c.validate().is_err());
            }
        }
        let mut c = chart();
        c.overrides = vec![BoxPlotOverride::new(BoxPlotTarget::new("a", "s")); 2];
        assert!(c.validate().is_err());
        c.overrides = vec![BoxPlotOverride::new(BoxPlotTarget::new("unknown", "s"))];
        assert!(c.validate().is_err());
        c.overrides.clear();
        c.value_range = Some([1., 1.]);
        assert!(c.validate().is_err());
        c.value_range = Some([-1., 2.]);
        assert!(c.validate().is_ok());
    }
    #[cfg(feature = "serde")]
    #[test]
    fn complete_ssot_round_trips_without_losing_optional_statistics() {
        let minimal: BoxSummary =
            serde_json::from_str(r#"{"whisker_low":1,"q1":2,"median":3,"q3":4,"whisker_high":5}"#)
                .unwrap();
        assert_eq!(minimal, BoxSummary::new(1., 2., 3., 4., 5.));
        let mut c = chart();
        let v = c.series[0].values[0].as_mut().unwrap();
        v.median_ci = Some([2.5, 3.5]);
        v.mean = Some(3.1);
        v.sample_count = Some(21);
        v.outliers = vec![9.];
        c.style.notched = true;
        c.direction = BoxPlotDirection::Horizontal;
        c.selected = Some(BoxPlotTarget::new("a", "s"));
        let json = serde_json::to_string(&c).unwrap();
        let back: BoxPlotChart = serde_json::from_str(&json).unwrap();
        assert_eq!(c, back);
        back.validate().unwrap();
    }
}

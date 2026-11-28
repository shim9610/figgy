//! The legacy categorical bar chart document, kept as a reader.
//!
//! A categorical bar chart is a Cartesian chart now: a `Config` with a
//! categorical axis ([`crate::config::AxisOptions::categories`]),
//! `Config::bar_groups` and one
//! [`DataRenderType::CategoryBars`](crate::data_config::DataRenderType::CategoryBars)
//! series per bar series, whose values are pool columns. A
//! [`CategoricalChart`] document still parses and validates here, and
//! `Config::from_categorical` turns it into that chart and the uploads of its
//! values. Stable category and series ids identify edits and selections;
//! values follow category order. The type is the reader for documents
//! written before 0.13.

use crate::Color;
#[cfg(test)]
use crate::Material;
use std::collections::HashSet;

/// The category type lives with the axis options now
/// ([`crate::config::AxisOptions::categories`]); this path keeps working.
pub use crate::config::Category;
/// The bar types live with the series kinds now
/// ([`crate::data_config::DataRenderType::CategoryBars`]); these paths keep
/// working.
pub use crate::data_config::{
    CategoryBarDirection, CategoryBarLabelFormat, CategoryBarLabels, CategoryBarMode,
    CategoryBarOverride, CategoryBarStyle, CategoryBarTarget,
};

/// Part of the [`CategoricalChart`] reader for documents written before 0.13.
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

/// The reader for categorical bar chart documents written before 0.13.
/// [`Self::validate`] checks it,
/// and `Config::from_categorical` opens it as a Cartesian chart of category
/// bar series.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::categorical_chart")
)]
#[non_exhaustive]
pub struct CategoricalChart {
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
    pub series: Vec<BarSeries>,
    pub mode: CategoryBarMode,
    pub direction: CategoryBarDirection,
    pub style: CategoryBarStyle,
    pub overrides: Vec<CategoryBarOverride>,
    pub hovered: Option<CategoryBarTarget>,
    pub selected: Option<CategoryBarTarget>,
    pub labels: CategoryBarLabels,
    pub label_format: CategoryBarLabelFormat,
    pub label_decimals: usize,
    pub value_suffix: String,
    pub value_title: String,
    pub category_title: String,
    pub grid: bool,
    pub legend: bool,
    /// Fraction of the category slot occupied by all bars, 0.1..0.95.
    pub group_width: f32,
    /// Logical pixels between grouped bars; rejected if bars no longer fit.
    pub bar_gap: f32,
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

impl CategoricalChart {
    /// The documented default, built without the `helpers` feature: the
    /// value `CategoricalChart::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::categorical_chart()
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
    pub fn with_series(mut self, series: Vec<BarSeries>) -> Self {
        self.series = series;
        self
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

    /// Sets [`Self::style`], for chained construction.
    pub fn with_style(mut self, style: CategoryBarStyle) -> Self {
        self.style = style;
        self
    }

    /// Sets [`Self::overrides`], for chained construction.
    pub fn with_overrides(mut self, overrides: Vec<CategoryBarOverride>) -> Self {
        self.overrides = overrides;
        self
    }

    /// Sets [`Self::hovered`], for chained construction.
    pub fn with_hovered(mut self, hovered: Option<CategoryBarTarget>) -> Self {
        self.hovered = hovered;
        self
    }

    /// Sets [`Self::selected`], for chained construction.
    pub fn with_selected(mut self, selected: Option<CategoryBarTarget>) -> Self {
        self.selected = selected;
        self
    }

    /// Sets [`Self::labels`], for chained construction.
    pub fn with_labels(mut self, labels: CategoryBarLabels) -> Self {
        self.labels = labels;
        self
    }

    /// Sets [`Self::label_format`], for chained construction.
    pub fn with_label_format(mut self, label_format: CategoryBarLabelFormat) -> Self {
        self.label_format = label_format;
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

    /// Sets [`Self::bar_gap`], for chained construction.
    pub fn with_bar_gap(mut self, bar_gap: f32) -> Self {
        self.bar_gap = bar_gap;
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

fn text(s: &str, max: usize) -> bool {
    s.chars().count() <= max && !s.chars().any(char::is_control)
}
fn range(v: f32, lo: f32, hi: f32) -> bool {
    v.is_finite() && (lo..=hi).contains(&v)
}
fn color(c: Color, opaque: bool) -> bool {
    [c.r, c.g, c.b, c.a].into_iter().all(|v| range(v, 0.0, 1.0)) && (!opaque || c.a == 1.0)
}
/// A bar is a flat body; see [`crate::Material::supported_on_flat_body`].
fn bar_material(s: &CategoryBarStyle) -> Result<(), crate::RuleKind> {
    if s.material.supported_on_flat_body() {
        Ok(())
    } else {
        Err(crate::RuleKind::CategoricalChartBarMaterial)
    }
}
fn style(s: &CategoryBarStyle) -> bool {
    range(s.corner_radius, 0.0, 32.0)
        && range(s.outline_width, 0.0, 8.0)
        && color(s.outline_color, false)
        && range(s.texture_strength, 0.0, 1.0)
        && range(s.texture_scale, 0.1, 8.0)
        && range(s.gloss, 0.0, 1.0)
        && range(s.emphasis_brightness, 0.0, 0.5)
}
impl CategoricalChart {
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

    pub fn value(&self, target: &CategoryBarTarget) -> Option<f64> {
        let i = self
            .categories
            .iter()
            .position(|c| c.id == target.category_id)?;
        *self
            .series
            .iter()
            .find(|s| s.id == target.series_id)?
            .values
            .get(i)?
    }
    pub fn validate(&self) -> Result<(), crate::RuleKind> {
        self.decorations.validate()?;
        self.annotations.validate()?;
        self.resolved_title().validate()?;
        let n = self.categories.len();
        let m = self.series.len();
        if n == 0 || m == 0 {
            return Err(crate::RuleKind::CategoricalChartLimits);
        }
        let mut ids = HashSet::new();
        for c in &self.categories {
            if c.id.is_empty() || !text(&c.id, 80) || !text(&c.label, 80) || !ids.insert(&c.id) {
                return Err(crate::RuleKind::CategoricalChartCategory);
            }
        }
        ids.clear();
        for s in &self.series {
            if let Some(st) = &s.style {
                bar_material(st)?;
            }
            if s.id.is_empty()
                || !text(&s.id, 80)
                || !text(&s.label, 80)
                || !ids.insert(&s.id)
                || s.values.len() != n
                || !color(s.color, true)
                || s.style.as_ref().is_some_and(|s| !style(s))
            {
                return Err(crate::RuleKind::CategoricalChartSeries);
            }
            if s.values.iter().flatten().any(|v| {
                !v.is_finite() || (self.mode == CategoryBarMode::PercentStacked && *v < 0.0)
            }) {
                return Err(crate::RuleKind::CategoricalChartValues);
            }
        }
        bar_material(&self.style)?;
        if !style(&self.style)
            || !(range(self.font_size, 8.0, 32.0)
                && self.text_sizes.is_none_or(|sizes| sizes.is_valid()))
            || !range(self.group_width, 0.1, 0.95)
            || !range(self.bar_gap, 0.0, 24.0)
            || !color(self.text_color, false)
            || !color(self.background, false)
            || self.label_decimals > 6
        {
            return Err(crate::RuleKind::CategoricalChartStyle);
        }
        for s in [&self.title, &self.value_title, &self.category_title] {
            if !text(s, 160) {
                return Err(crate::RuleKind::CategoricalChartTitles);
            }
        }
        if !text(&self.value_suffix, 24) {
            return Err(crate::RuleKind::CategoricalChartValueSuffix);
        }
        let mut targets = HashSet::new();
        for o in &self.overrides {
            if let Some(st) = &o.style {
                bar_material(st)?;
            }
            if !self.categories.iter().any(|c| c.id == o.target.category_id)
                || !self.series.iter().any(|s| s.id == o.target.series_id)
                || !targets.insert(&o.target)
                || o.color.is_some_and(|c| !color(c, true))
                || o.style.as_ref().is_some_and(|s| !style(s))
            {
                return Err(crate::RuleKind::CategoricalChartOverride);
            }
        }
        for t in [&self.hovered, &self.selected].into_iter().flatten() {
            if self.value(t).is_none() {
                return Err(crate::RuleKind::CategoricalChartInteractionTarget);
            }
        }
        if self.mode == CategoryBarMode::Stacked {
            // Each stack's running total must stay finite; percent stacks
            // normalize per category and cannot overflow.
            for i in 0..n {
                let (mut positive, mut negative) = (0.0f64, 0.0f64);
                for v in self.series.iter().filter_map(|s| s.values[i]) {
                    if v < 0.0 {
                        negative += v;
                    } else {
                        positive += v;
                    }
                }
                if !positive.is_finite() || !negative.is_finite() {
                    return Err(crate::RuleKind::CategoricalChartStackOverflow);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn chart() -> CategoricalChart {
        CategoricalChart {
            categories: vec![Category::new("a", "A"), Category::new("b", "B")],
            series: vec![
                BarSeries::new("s", "S", vec![Some(2.0), None], Color::WHITE),
                BarSeries::new("t", "T", vec![Some(3.0), Some(0.0)], Color::WHITE),
            ],
            ..crate::defaults::categorical_chart()
        }
    }
    #[test]
    fn signed_stacks_and_overflow_have_explicit_rules() {
        let mut c = chart();
        c.mode = CategoryBarMode::Stacked;
        c.series[1].values[0] = Some(-3.0);
        assert_eq!(c.validate(), Ok(()));
        c.mode = CategoryBarMode::PercentStacked;
        assert!(c.validate().is_err());
        c.series[0].values[0] = Some(f64::MAX);
        c.series[1].values[0] = Some(f64::MAX);
        assert_eq!(c.validate(), Ok(()));
        c.mode = CategoryBarMode::Stacked;
        assert_eq!(
            c.validate(),
            Err(crate::RuleKind::CategoricalChartStackOverflow)
        );
    }
    #[test]
    fn malformed_payload_is_rejected() {
        let mut c = chart();
        c.series[0].values.pop();
        assert!(c.validate().is_err());
        let mut c = chart();
        c.categories[1].id = "a".into();
        assert!(c.validate().is_err());
        let mut c = chart();
        c.series[0].values[0] = Some(f64::NAN);
        assert!(c.validate().is_err());
        let mut c = chart();
        c.selected = Some(CategoryBarTarget::new("b", "s"));
        assert!(c.validate().is_err());
    }
    #[test]
    fn bars_reject_toon_and_pearl_at_every_style_level() {
        for material in [Material::Toon, Material::Pearl] {
            let mut c = chart();
            c.style.material = material;
            assert_eq!(
                c.validate(),
                Err(crate::RuleKind::CategoricalChartBarMaterial)
            );
            let mut c = chart();
            c.series[0].style = Some(CategoryBarStyle {
                material,
                ..crate::defaults::category_bar_style()
            });
            assert_eq!(
                c.validate(),
                Err(crate::RuleKind::CategoricalChartBarMaterial)
            );
            let mut c = chart();
            let mut o = CategoryBarOverride::new(CategoryBarTarget::new("a", "s"));
            o.style = Some(CategoryBarStyle {
                material,
                ..crate::defaults::category_bar_style()
            });
            c.overrides.push(o);
            assert_eq!(
                c.validate(),
                Err(crate::RuleKind::CategoricalChartBarMaterial)
            );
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
    }
    #[cfg(feature = "serde")]
    #[test]
    fn serde_preserves_full_edit_state() {
        let mut c = chart();
        c.style.material = Material::Paper;
        c.selected = Some(CategoryBarTarget::new("a", "s"));
        let mut o = CategoryBarOverride::new(CategoryBarTarget::new("a", "t"));
        o.label_format = Some(CategoryBarLabelFormat::ValuePercent);
        c.overrides.push(o);
        assert_eq!(
            c,
            serde_json::from_str::<CategoricalChart>(&serde_json::to_string(&c).unwrap()).unwrap()
        );
    }
    #[test]
    fn independent_limits_and_duplicate_overrides_are_checked() {
        let make = |n: usize, m: usize| CategoricalChart {
            categories: (0..n)
                .map(|i| Category::new(format!("c{i}"), "Category"))
                .collect(),
            series: (0..m)
                .map(|i| BarSeries::new(format!("s{i}"), "Series", vec![Some(1.); n], Color::WHITE))
                .collect(),
            ..crate::defaults::categorical_chart()
        };
        // No category cap (#107): 65 and 300 categories are accepted.
        // No bar cap either: 33 x 16 and 64 x 9 pass the old 512 entries.
        for (n, m) in [
            (64, 8),
            (32, 16),
            (1, 1),
            (65, 1),
            (300, 1),
            (33, 16),
            (64, 9),
            // No series cap (#107 R3): 17 and 40 series are accepted.
            (1, 17),
            (50, 40),
        ] {
            assert!(make(n, m).validate().is_ok(), "{n} categories / {m} series");
        }
        for (n, m) in [(0, 1), (1, 0)] {
            assert!(
                make(n, m).validate().is_err(),
                "accepted {n} categories / {m} series"
            );
        }
        let mut c = make(1, 1);
        let target = CategoryBarTarget::new("c0", "s0");
        c.overrides = vec![
            CategoryBarOverride::new(target.clone()),
            CategoryBarOverride::new(target),
        ];
        assert!(c.validate().is_err());
        c.overrides.truncate(1);
        c.overrides[0].target.category_id = "missing".into();
        assert!(c.validate().is_err());
    }
    #[test]
    fn style_validation_is_identical_at_every_inheritance_level() {
        let edits: Vec<Box<dyn Fn(&mut CategoryBarStyle)>> = vec![
            Box::new(|s| s.corner_radius = -0.1),
            Box::new(|s| s.corner_radius = 32.1),
            Box::new(|s| s.outline_width = 8.1),
            Box::new(|s| s.outline_color.a = -0.1),
            Box::new(|s| s.texture_strength = 1.1),
            Box::new(|s| s.texture_scale = 0.09),
            Box::new(|s| s.texture_scale = 8.1),
            Box::new(|s| s.gloss = f32::NAN),
            Box::new(|s| s.emphasis_brightness = 0.51),
        ];
        for edit in edits {
            let mut invalid = crate::defaults::category_bar_style();
            edit(&mut invalid);
            let mut c = chart();
            c.style = invalid.clone();
            assert!(c.validate().is_err());
            let mut c = chart();
            c.series[0].style = Some(invalid.clone());
            assert!(c.validate().is_err());
            let mut c = chart();
            let mut o = CategoryBarOverride::new(CategoryBarTarget::new("a", "s"));
            o.style = Some(invalid);
            c.overrides.push(o);
            assert!(c.validate().is_err());
        }
    }
}

//! Clonal evolution as fish and Muller plots: [`DataRenderType::Fish`]
//! (#674).
//!
//! A fish series draws the frequencies of clones over time as nested,
//! smooth bands: a child clone grows from a point inside its parent's band
//! and widens as it takes over, every band inside its parent's. The host
//! uploads the clones as a fish column (`Renderer::upsert_fish`): one row
//! per clone, in pre-order (a clone comes before its descendants), each
//! row its parent's row followed by the clone's fraction at each time. A
//! fraction includes the clone's descendants (the `fishplot` convention),
//! so the children of a clone sum to at most its own. The series reads
//!
//! - `x_column`: the times, one value per time of the fish column, in
//!   order;
//! - `y_column`: the fish column;
//! - optionally one value or one category index per clone ([`PolygonColor`]).
//!
//! The host computes every value the reader reads as data: the clones, the
//! parents and the fractions. The renderer lays the bands out as a
//! projection (decided on #674): with [`FishLayout::Centered`] a clone's
//! children sit inside it with equal free room between and around them,
//! with [`FishLayout::Stacked`] they stack up from its lower edge; between
//! two times every edge follows a monotone cubic through the sample levels
//! (flat at the first and last time and where the edge turns), so it never
//! leaves the range of the two levels around it, and a clone whose
//! fraction is 0 at one time and above 0 at the next emerges from a point.
//! The band
//! edges at the sample times are the layout's exact sums; the curves
//! between them are appearance. Several roots share one band, as high as
//! the roots' largest total over the times.
//!
//! [`DataRenderType::Fish`]: crate::data_config::DataRenderType::Fish

use crate::color::Color;
use crate::config::Config;
use crate::data::ColumnId;
use crate::data_config::{DataRenderType, SeriesConfig};
use crate::polygon::{PolygonColor, PolygonOutline};

/// The bands of a fish or Muller plot. See the [module documentation](self).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct FishSeries {
    /// The series colour: the fill of every clone under
    /// [`PolygonColor::Single`], of a clone whose category has no entry,
    /// and the legend swatch.
    pub color: Color,
    /// Where each clone's colour comes from: one value or category index
    /// per clone row. `Single` (the default) is omitted from JSON.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "PolygonColor::is_single")
    )]
    pub color_by: PolygonColor,
    /// The fill's opacity, `0..=1`. 1 (the default) is omitted from JSON.
    #[cfg_attr(
        feature = "serde",
        serde(default = "one", skip_serializing_if = "is_one")
    )]
    pub fill_opacity: f32,
    /// A stroke along every band's two edges, or none (omitted from JSON).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub outline: Option<PolygonOutline>,
    /// Where children sit inside their parent. `Centered` (the fish plot,
    /// omitted from JSON) by default.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "FishLayout::is_centered")
    )]
    pub layout: FishLayout,
}

#[cfg(feature = "serde")]
fn one() -> f32 {
    1.0
}

#[cfg(feature = "serde")]
fn is_one(value: &f32) -> bool {
    *value == 1.0
}

/// Where a clone's children sit inside its band.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum FishLayout {
    /// The fish plot: the parent's free room (its fraction less its
    /// children's) is split into equal gaps below, between and above its
    /// children, so a lone child sits in the middle.
    #[default]
    Centered,
    /// The Muller plot: the children stack up from the parent's lower edge
    /// and its free room is above them.
    Stacked,
}

impl FishLayout {
    /// Whether this is [`Self::Centered`].
    pub fn is_centered(&self) -> bool {
        *self == Self::Centered
    }
}

impl FishSeries {
    /// Opaque bands in `color`, centred, without an outline.
    pub fn new(color: Color) -> Self {
        Self {
            color,
            color_by: PolygonColor::Single,
            fill_opacity: 1.0,
            outline: None,
            layout: FishLayout::Centered,
        }
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::color_by`], for chained construction.
    pub fn with_color_by(mut self, color_by: PolygonColor) -> Self {
        self.color_by = color_by;
        self
    }

    /// Sets [`Self::fill_opacity`], for chained construction.
    pub fn with_fill_opacity(mut self, fill_opacity: f32) -> Self {
        self.fill_opacity = fill_opacity;
        self
    }

    /// Sets [`Self::outline`], for chained construction.
    pub fn with_outline(mut self, outline: Option<PolygonOutline>) -> Self {
        self.outline = outline;
        self
    }

    /// Sets [`Self::layout`], for chained construction.
    pub fn with_layout(mut self, layout: FishLayout) -> Self {
        self.layout = layout;
        self
    }

    /// The per-clone column this series reads besides its fish column: the
    /// value or category column, or `None`.
    pub fn clone_column(&self) -> Option<&ColumnId> {
        match &self.color_by {
            PolygonColor::Single => None,
            PolygonColor::Value { column } | PolygonColor::Category { column, .. } => Some(column),
        }
    }

    /// A fish series' own rules: the fill opacity is in `0..=1`, the series
    /// draws a fill or an outline, an outline has a finite positive width
    /// and an opacity in `0..=1`, and a value or category colouring names
    /// its column.
    pub fn validate(&self) -> Result<(), crate::ConfigError> {
        self.validate_rule()
            .map_err(|kind| crate::ConfigError::chart("render_type", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        if !(0.0..=1.0).contains(&self.fill_opacity) {
            return Err(crate::RuleKind::FishFillOpacity);
        }
        if let Some(outline) = &self.outline {
            if !(outline.width_px.is_finite() && outline.width_px > 0.0) {
                return Err(crate::RuleKind::FishOutlineWidth);
            }
            if !(0.0..=1.0).contains(&outline.opacity) {
                return Err(crate::RuleKind::FishOutlineOpacity);
            }
        }
        if self.fill_opacity == 0.0 && self.outline.is_none() {
            return Err(crate::RuleKind::FishNothingDrawn);
        }
        if self.clone_column().is_some_and(|c| c.is_empty()) {
            return Err(crate::RuleKind::FishColorColumn);
        }
        Ok(())
    }
}

impl DataRenderType {
    /// The fish series' fields, or `None` for every other kind.
    pub fn fish(&self) -> Option<&FishSeries> {
        match self {
            DataRenderType::Fish(fish) => Some(fish),
            _ => None,
        }
    }
}

impl Config {
    /// The chart rules of fish series (#674): each is valid on its own
    /// ([`FishSeries::validate`]), names its time and fish columns, is
    /// coloured by value only with a colourbar, and is drawn on a flat
    /// chart (not polar, ternary, parallel or 3D) with linear axes without
    /// breaks or genomic tables.
    pub(crate) fn validate_fish_series(
        &self,
        series: &[SeriesConfig],
    ) -> Result<(), crate::RuleKind> {
        for item in series {
            let Some(fish) = item.render_type.fish() else {
                continue;
            };
            fish.validate_rule()?;
            if item.x_column.is_empty() || item.y_column.is_empty() {
                return Err(crate::RuleKind::FishColumns);
            }
            let chart = self.series_chart(&item.series_id);
            if matches!(fish.color_by, PolygonColor::Value { .. }) && chart.colorbar.is_none() {
                return Err(crate::RuleKind::FishNeedsColorbar);
            }
            if chart.polar().is_some()
                || chart.view_3d().is_some()
                || chart.ternary().is_some()
                || chart.parallel().is_some()
            {
                return Err(crate::RuleKind::FishCoordinates);
            }
            for axis in [&chart.bottom_x, &chart.left_y] {
                if axis.scale != crate::config::AxisScale::Linear {
                    return Err(crate::RuleKind::FishAxisScale);
                }
                if axis.breaks.is_some() {
                    return Err(crate::RuleKind::FishAxisBreaks);
                }
                if axis.genomic.is_some() {
                    return Err(crate::RuleKind::FishGenomicAxis);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn series(fish: FishSeries) -> SeriesConfig {
        SeriesConfig::new("clones", "time", "fish", DataRenderType::Fish(fish))
    }

    #[test]
    fn a_fish_series_validates_its_own_fields() {
        let ok = FishSeries::new(Color::BLACK);
        assert_eq!(ok.validate_rule(), Ok(()));
        assert_eq!(
            ok.clone().with_fill_opacity(1.5).validate_rule(),
            Err(crate::RuleKind::FishFillOpacity)
        );
        assert_eq!(
            ok.clone().with_fill_opacity(0.0).validate_rule(),
            Err(crate::RuleKind::FishNothingDrawn)
        );
        assert_eq!(
            ok.clone()
                .with_fill_opacity(0.0)
                .with_outline(Some(PolygonOutline::new(1.0)))
                .validate_rule(),
            Ok(())
        );
        for width in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(
                ok.clone()
                    .with_outline(Some(PolygonOutline::new(width)))
                    .validate_rule(),
                Err(crate::RuleKind::FishOutlineWidth)
            );
        }
        assert_eq!(
            ok.clone()
                .with_outline(Some(PolygonOutline::new(1.0).with_opacity(2.0)))
                .validate_rule(),
            Err(crate::RuleKind::FishOutlineOpacity)
        );
        assert_eq!(
            ok.clone()
                .with_color_by(PolygonColor::Value {
                    column: ColumnId::new()
                })
                .validate_rule(),
            Err(crate::RuleKind::FishColorColumn)
        );
    }

    #[test]
    fn a_fish_series_reads_its_times_and_its_fish_column() {
        let item = series(
            FishSeries::new(Color::BLACK).with_color_by(PolygonColor::Value {
                column: "growth".into(),
            }),
        );
        let mut plain = Vec::new();
        item.visit_columns(&mut |c| plain.push(c));
        assert_eq!(plain, ["time", "growth"]);
        let mut composite = Vec::new();
        item.visit_composite_columns(&mut |c| composite.push(c));
        assert_eq!(composite, ["fish"]);
    }

    #[test]
    fn fish_draw_on_a_flat_linear_chart() {
        let config = crate::defaults::config();
        let item = series(FishSeries::new(Color::BLACK));
        assert_eq!(
            config.validate_fish_series(std::slice::from_ref(&item)),
            Ok(())
        );
        let mut unnamed = item.clone();
        unnamed.x_column.clear();
        assert_eq!(
            config.validate_fish_series(&[unnamed]),
            Err(crate::RuleKind::FishColumns)
        );
        let valued = series(
            FishSeries::new(Color::BLACK).with_color_by(PolygonColor::Value { column: "v".into() }),
        );
        assert_eq!(
            config.validate_fish_series(std::slice::from_ref(&valued)),
            Err(crate::RuleKind::FishNeedsColorbar)
        );
        let mut polar = config.clone();
        polar.set_polar(Some(crate::defaults::polar_options()));
        assert_eq!(
            polar.validate_fish_series(std::slice::from_ref(&item)),
            Err(crate::RuleKind::FishCoordinates)
        );
        let mut ternary = config.clone();
        ternary.set_ternary(Some(crate::defaults::ternary_options()));
        assert_eq!(
            ternary.validate_fish_series(std::slice::from_ref(&item)),
            Err(crate::RuleKind::FishCoordinates)
        );
        let mut log = config.clone();
        log.left_y.scale = crate::config::AxisScale::Logarithmic;
        assert_eq!(
            log.validate_fish_series(std::slice::from_ref(&item)),
            Err(crate::RuleKind::FishAxisScale)
        );
        let mut broken = config.clone();
        broken.bottom_x.breaks = Some(crate::defaults::axis_breaks());
        assert_eq!(
            broken.validate_fish_series(std::slice::from_ref(&item)),
            Err(crate::RuleKind::FishAxisBreaks)
        );
    }

    #[test]
    fn a_clone_selection_steps_over_clones_and_across_fish_and_polygon_series() {
        use crate::config::{DataSelectionsConfig, PickedDataRef};
        let fish = |id: &str, column: &str| {
            let mut item = series(FishSeries::new(Color::BLACK));
            item.series_id = id.into();
            item.y_column = column.into();
            item
        };
        let list = [fish("a", "fish.a"), fish("b", "fish.b")];
        let mut config = crate::defaults::config();
        config.picked_data = Some(DataSelectionsConfig {
            refs: vec![PickedDataRef::Polygon {
                source_id: None,
                series_id: "a".into(),
                polygon_index: 2,
            }],
            ..crate::defaults::data_selections_config()
        });
        // A fish column answers its clone count.
        let len = |id: &str| match id {
            "fish.a" => Some(4),
            "fish.b" => Some(2),
            _ => Some(100),
        };
        let at = |config: &Config| match &config.picked_data.as_ref().unwrap().refs[0] {
            PickedDataRef::Polygon {
                series_id,
                polygon_index,
                ..
            } => (series_id.clone(), *polygon_index),
            other => panic!("{other:?}"),
        };
        assert_eq!(config.step_selection(&list, 1, 0, len), Ok(true));
        assert_eq!(at(&config), ("a".into(), 3));
        // Clamped at the last clone, never wrapped.
        assert_eq!(config.step_selection(&list, 1, 0, len), Ok(false));
        assert_eq!(config.step_selection(&list, 0, 1, len), Ok(true));
        assert_eq!(at(&config), ("b".into(), 1));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn a_fish_series_round_trips_and_omits_its_defaults() {
        let plain = series(FishSeries::new(Color::BLACK));
        let json = serde_json::to_string(&plain).unwrap();
        for field in ["color_by", "fill_opacity", "outline", "layout"] {
            assert!(!json.contains(field), "{json}");
        }
        assert_eq!(serde_json::from_str::<SeriesConfig>(&json).unwrap(), plain);

        let full = series(
            FishSeries::new(Color::BLACK)
                .with_fill_opacity(0.8)
                .with_layout(FishLayout::Stacked)
                .with_outline(Some(
                    PolygonOutline::new(1.0).with_color(Some(Color::WHITE)),
                ))
                .with_color_by(PolygonColor::Category {
                    column: "clone".into(),
                    categories: std::sync::Arc::from([
                        crate::polygon::PolygonCategory::new("founder", Color::WHITE),
                        crate::polygon::PolygonCategory::new("TP53", Color::BLACK),
                    ]),
                }),
        );
        let json = serde_json::to_string(&full).unwrap();
        assert!(json.contains("\"layout\":\"Stacked\""), "{json}");
        let back = serde_json::from_str::<SeriesConfig>(&json).unwrap();
        assert_eq!(back, full);
        assert_eq!(serde_json::to_string(&back).unwrap(), json);
    }
}

/// Without the `hierarchy` feature a fish series is refused by name (#674).
#[cfg(all(test, feature = "helpers", not(feature = "hierarchy")))]
#[test]
fn a_fish_series_is_refused_without_the_feature() {
    let config = crate::defaults::config();
    let item = SeriesConfig::new(
        "clones",
        "time",
        "fish",
        DataRenderType::Fish(FishSeries::new(Color::BLACK)),
    );
    let error = config
        .validate_series(std::slice::from_ref(&item))
        .unwrap_err();
    assert_eq!(
        error.kind,
        crate::RuleKind::FeatureDisabled {
            feature: "hierarchy".into()
        }
    );
}

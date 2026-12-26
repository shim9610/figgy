//! Filled polygons from columns: [`DataRenderType::Polygons`] (#650).
//!
//! A polygon series draws many filled polygons the host gives: the cell
//! boundaries of a segmented tissue image, regions of interest, any set of
//! closed shapes. It reads
//!
//! - `x_column`: a ragged column (`Renderer::upsert_ragged`) whose values
//!   are every vertex's x and whose group `p` is polygon `p`;
//! - `y_column`: every vertex's y, an ordinary column index-aligned with
//!   the ragged column's values;
//! - optionally one value or one category index per polygon, an ordinary
//!   column with one row per polygon ([`PolygonColor`]).
//!
//! Inside a polygon's group, a NaN vertex (in x or y) ends a ring and the
//! next vertex starts another, so a polygon may have holes and several
//! parts. Every ring closes from its last vertex to its first; the renderer
//! creates no vertex of its own. A polygon is filled by the even-odd rule
//! over all of its rings, whatever their orientation, so a ring inside
//! another is a hole.
//!
//! Polygons draw in their order, each over the ones before it, so
//! overlapping and nested polygons compose in painter's order, each in its
//! own colour.
//!
//! The host computes every value the reader reads as data: the vertices,
//! the polygon boundaries and the values or categories. The renderer
//! computes appearance only: the vertices' pixel positions, the even-odd
//! coverage of each pixel, the outline stroke and the colour mapping, on
//! every draw and never stored. It computes no area, centroid or count.
//!
//! [`DataRenderType::Polygons`]: crate::data_config::DataRenderType::Polygons

use std::sync::Arc;

use crate::color::Color;
use crate::config::Config;
use crate::data::ColumnId;
use crate::data_config::{DataRenderType, SeriesConfig};

/// A series of filled polygons. See the [module documentation](self).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct PolygonSeries {
    /// The series colour: the fill of every polygon under
    /// [`PolygonColor::Single`], of a polygon whose category has no entry,
    /// and the legend swatch.
    pub color: Color,
    /// Where each polygon's colour comes from. `Single` (the default) is
    /// omitted from JSON.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "PolygonColor::is_single")
    )]
    pub color_by: PolygonColor,
    /// The fill's opacity, `0..=1`; 0 draws the outlines only (cell
    /// boundaries). 1 (the default) is omitted from JSON.
    #[cfg_attr(
        feature = "serde",
        serde(default = "one", skip_serializing_if = "is_one")
    )]
    pub fill_opacity: f32,
    /// The outline of every polygon, or none (omitted from JSON).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub outline: Option<PolygonOutline>,
}

#[cfg(feature = "serde")]
fn one() -> f32 {
    1.0
}

#[cfg(feature = "serde")]
fn is_one(value: &f32) -> bool {
    *value == 1.0
}

impl PolygonSeries {
    /// Polygons filled in `color`, opaque, without an outline.
    pub fn new(color: Color) -> Self {
        Self {
            color,
            color_by: PolygonColor::Single,
            fill_opacity: 1.0,
            outline: None,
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

    /// The per-polygon column this series reads besides its vertices: the
    /// value or category column, or `None`.
    pub fn polygon_column(&self) -> Option<&ColumnId> {
        match &self.color_by {
            PolygonColor::Single => None,
            PolygonColor::Value { column } | PolygonColor::Category { column, .. } => Some(column),
        }
    }

    /// A polygon series' own rules: the fill opacity is in `0..=1`, the
    /// series draws a fill or an outline, an outline has a finite positive
    /// width and an opacity in `0..=1`, and a value or category colouring
    /// names its column.
    pub fn validate(&self) -> Result<(), crate::ConfigError> {
        self.validate_rule()
            .map_err(|kind| crate::ConfigError::chart("render_type", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        if !(0.0..=1.0).contains(&self.fill_opacity) {
            return Err(crate::RuleKind::PolygonFillOpacity);
        }
        if let Some(outline) = &self.outline {
            if !(outline.width_px.is_finite() && outline.width_px > 0.0) {
                return Err(crate::RuleKind::PolygonOutlineWidth);
            }
            if !(0.0..=1.0).contains(&outline.opacity) {
                return Err(crate::RuleKind::PolygonOutlineOpacity);
            }
        }
        if self.fill_opacity == 0.0 && self.outline.is_none() {
            return Err(crate::RuleKind::PolygonNothingDrawn);
        }
        if self.polygon_column().is_some_and(|c| c.is_empty()) {
            return Err(crate::RuleKind::PolygonColorColumn);
        }
        Ok(())
    }
}

/// Where each polygon's colour comes from.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum PolygonColor {
    /// Every polygon in the series colour.
    #[default]
    Single,
    /// By one value per polygon, row `p` of `column`, through
    /// `Config.colorbar`, which owns the range, scale, ramp and
    /// `nan_color`, as for a colour-mapped scatter. A series with a value
    /// colouring and no colourbar is refused.
    Value {
        /// One value per polygon.
        column: ColumnId,
    },
    /// By one category index per polygon, row `p` of `column`: the polygon
    /// takes `categories[k].color` for its index `k` (the value rounded).
    /// A polygon whose index has no entry, or is NaN, takes the series
    /// colour. Any number of categories.
    Category {
        /// One category index per polygon.
        column: ColumnId,
        /// The name (legend and hover) and colour of each category. Shared:
        /// linked charts hold one allocation.
        categories: Arc<[PolygonCategory]>,
    },
}

impl PolygonColor {
    /// Whether this is [`Self::Single`].
    pub fn is_single(&self) -> bool {
        matches!(self, Self::Single)
    }

    /// One value of every variant, in declaration order, with placeholder
    /// payloads: the list the renderer's tests drive through each `match`
    /// that takes a wildcard arm outside this crate. Not a host API (#551).
    #[doc(hidden)]
    pub fn all() -> [Self; 3] {
        [
            Self::Single,
            Self::Value {
                column: ColumnId::new(),
            },
            Self::Category {
                column: ColumnId::new(),
                categories: Arc::from([]),
            },
        ]
    }
}

/// One category of a [`PolygonColor::Category`] colouring.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct PolygonCategory {
    /// The legend and hover name ("T cell", "Tumour").
    pub name: String,
    /// The fill colour of the category's polygons.
    pub color: Color,
}

impl PolygonCategory {
    /// A category `name` drawn in `color`.
    pub fn new(name: impl Into<String>, color: Color) -> Self {
        Self {
            name: name.into(),
            color,
        }
    }
}

/// The outline of a polygon series: a stroke centred on every ring's edges,
/// with round joins.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct PolygonOutline {
    /// The stroke width in logical pixels, finite and positive.
    pub width_px: f32,
    /// The stroke colour; `None` (omitted from JSON) strokes each polygon
    /// in its own fill colour, the usual look of cell boundaries coloured
    /// by cluster.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub color: Option<Color>,
    /// The stroke's opacity, `0..=1`. 1 (the default) is omitted from JSON.
    #[cfg_attr(
        feature = "serde",
        serde(default = "one", skip_serializing_if = "is_one")
    )]
    pub opacity: f32,
}

impl PolygonOutline {
    /// An opaque outline `width_px` wide in the polygon's own colour.
    pub fn new(width_px: f32) -> Self {
        Self {
            width_px,
            color: None,
            opacity: 1.0,
        }
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Option<Color>) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::opacity`], for chained construction.
    pub fn with_opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }
}

impl DataRenderType {
    /// The polygon series' fields, or `None` for every other kind.
    pub fn polygons(&self) -> Option<&PolygonSeries> {
        match self {
            DataRenderType::Polygons(polygons) => Some(polygons),
            _ => None,
        }
    }
}

impl Config {
    /// The chart rules of polygon series (#650): each is valid on its own
    /// ([`PolygonSeries::validate`]), names its vertex columns, is coloured
    /// by value only with a colourbar, and is drawn on an unbroken
    /// rectangular chart: not on polar, ternary, parallel or 3D axes.
    pub(crate) fn validate_polygon_series(
        &self,
        series: &[SeriesConfig],
    ) -> Result<(), crate::RuleKind> {
        for item in series {
            let Some(polygons) = item.render_type.polygons() else {
                continue;
            };
            polygons.validate_rule()?;
            if item.x_column.is_empty() || item.y_column.is_empty() {
                return Err(crate::RuleKind::PolygonVertexColumns);
            }
            if matches!(polygons.color_by, PolygonColor::Value { .. }) && self.colorbar.is_none() {
                return Err(crate::RuleKind::PolygonNeedsColorbar);
            }
            if self.polar().is_some() {
                return Err(crate::RuleKind::PolarPolygons);
            }
            if self.ternary().is_some() {
                return Err(crate::RuleKind::PolygonTernary);
            }
            if self.parallel().is_some() {
                return Err(crate::RuleKind::PolygonParallel);
            }
            if self.view_3d().is_some() {
                return Err(crate::RuleKind::Polygon3d);
            }
            let broken = self.bottom_x.breaks.is_some()
                || self.left_y.breaks.is_some()
                || self
                    .overlays
                    .iter()
                    .any(|o| o.y_axis.breaks.is_some() || o.x_axis.breaks.is_some());
            if broken {
                return Err(crate::RuleKind::PolygonAxisBreaks);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn series(polygons: PolygonSeries) -> SeriesConfig {
        SeriesConfig::new(
            "cells",
            "cell_x",
            "cell_y",
            DataRenderType::Polygons(polygons),
        )
    }

    #[test]
    fn a_polygon_series_validates_its_own_fields() {
        let ok = PolygonSeries::new(Color::BLACK);
        assert_eq!(ok.validate_rule(), Ok(()));
        assert_eq!(
            ok.clone().with_fill_opacity(1.5).validate_rule(),
            Err(crate::RuleKind::PolygonFillOpacity)
        );
        assert_eq!(
            ok.clone().with_fill_opacity(0.0).validate_rule(),
            Err(crate::RuleKind::PolygonNothingDrawn)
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
                Err(crate::RuleKind::PolygonOutlineWidth)
            );
        }
        assert_eq!(
            ok.clone()
                .with_outline(Some(PolygonOutline::new(1.0).with_opacity(-0.1)))
                .validate_rule(),
            Err(crate::RuleKind::PolygonOutlineOpacity)
        );
        assert_eq!(
            ok.clone()
                .with_color_by(PolygonColor::Value {
                    column: ColumnId::new()
                })
                .validate_rule(),
            Err(crate::RuleKind::PolygonColorColumn)
        );
    }

    #[test]
    fn polygons_draw_on_an_unbroken_rectangular_chart() {
        let config = crate::defaults::config();
        let item = series(PolygonSeries::new(Color::BLACK));
        assert_eq!(
            config.validate_polygon_series(std::slice::from_ref(&item)),
            Ok(())
        );
        let mut unnamed = item.clone();
        unnamed.y_column.clear();
        assert_eq!(
            config.validate_polygon_series(&[unnamed]),
            Err(crate::RuleKind::PolygonVertexColumns)
        );
        let valued = series(
            PolygonSeries::new(Color::BLACK)
                .with_color_by(PolygonColor::Value { column: "v".into() }),
        );
        assert_eq!(
            config.validate_polygon_series(std::slice::from_ref(&valued)),
            Err(crate::RuleKind::PolygonNeedsColorbar)
        );
        let mut polar = config.clone();
        polar.set_polar(Some(crate::defaults::polar_options()));
        assert_eq!(
            polar.validate_polygon_series(std::slice::from_ref(&item)),
            Err(crate::RuleKind::PolarPolygons)
        );
        let mut ternary = config.clone();
        ternary.set_ternary(Some(crate::defaults::ternary_options()));
        assert_eq!(
            ternary.validate_polygon_series(std::slice::from_ref(&item)),
            Err(crate::RuleKind::PolygonTernary)
        );
        let mut parallel = config.clone();
        parallel.set_parallel(Some(crate::defaults::parallel_options()));
        assert_eq!(
            parallel.validate_polygon_series(std::slice::from_ref(&item)),
            Err(crate::RuleKind::PolygonParallel)
        );
        let mut broken = config.clone();
        broken.left_y.breaks = Some(crate::defaults::axis_breaks());
        assert_eq!(
            broken.validate_polygon_series(std::slice::from_ref(&item)),
            Err(crate::RuleKind::PolygonAxisBreaks)
        );
    }

    #[test]
    fn a_polygon_selection_steps_over_polygons_and_polygon_series() {
        use crate::config::{DataSelectionsConfig, PickedDataRef};
        let named = |id: &str, x: &str| {
            let mut item = series(PolygonSeries::new(Color::BLACK));
            item.series_id = id.into();
            item.x_column = x.into();
            item
        };
        let mut other = named("points", "px");
        other.render_type = DataRenderType::Xy(crate::data_config::XySeries {
            scatter: Some(crate::defaults::data_scatter_style_config()),
            line: None,
            errors: None,
            stem: None,
        });
        let list = [named("a", "a.v"), other, named("b", "b.v")];
        let mut config = crate::defaults::config();
        let select = |config: &mut Config, series_id: &str, polygon_index| {
            config.picked_data = Some(DataSelectionsConfig {
                refs: vec![PickedDataRef::Polygon {
                    source_id: None,
                    series_id: series_id.into(),
                    polygon_index,
                }],
                ..crate::defaults::data_selections_config()
            });
        };
        // Group counts of the ragged vertex columns.
        let len = |id: &str| match id {
            "a.v" => Some(10),
            "b.v" => Some(4),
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
        select(&mut config, "a", 8);
        assert_eq!(config.step_selection(&list, 1, 0, len), Ok(true));
        assert_eq!(at(&config), ("a".into(), 9));
        // Clamped at the last polygon, never wrapped.
        assert_eq!(config.step_selection(&list, 5, 0, len), Ok(false));
        // `dy` moves across the polygon series only, clamped there.
        assert_eq!(config.step_selection(&list, 0, 1, len), Ok(true));
        assert_eq!(at(&config), ("b".into(), 3));
        assert_eq!(config.step_selection(&list, -2, -1, len), Ok(true));
        assert_eq!(at(&config), ("a".into(), 1));
        // An unregistered vertex column has no polygon to step to.
        assert_eq!(config.step_selection(&list, 1, 0, |_| None), Ok(false));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn a_polygon_selection_has_its_own_tag() {
        use crate::config::PickedDataRef;
        let selection = PickedDataRef::Polygon {
            source_id: None,
            series_id: "cells".into(),
            polygon_index: 7,
        };
        let text = serde_json::to_string(&selection).unwrap();
        assert_eq!(
            text,
            "{\"kind\":\"polygon\",\"series_id\":\"cells\",\"polygon_index\":7}"
        );
        assert_eq!(
            serde_json::from_str::<PickedDataRef>(&text).unwrap(),
            selection
        );
    }

    #[cfg(feature = "serde")]
    #[test]
    fn a_polygon_series_round_trips_and_omits_its_defaults() {
        let plain = series(PolygonSeries::new(Color::BLACK));
        let json = serde_json::to_string(&plain).unwrap();
        assert!(!json.contains("color_by"), "{json}");
        assert!(!json.contains("fill_opacity"), "{json}");
        assert!(!json.contains("outline"), "{json}");
        assert_eq!(serde_json::from_str::<SeriesConfig>(&json).unwrap(), plain);

        let full = series(
            PolygonSeries::new(Color::BLACK)
                .with_fill_opacity(0.5)
                .with_outline(Some(
                    PolygonOutline::new(1.5)
                        .with_color(Some(Color::WHITE))
                        .with_opacity(0.75),
                ))
                .with_color_by(PolygonColor::Category {
                    column: "type".into(),
                    categories: Arc::from([
                        PolygonCategory::new("T cell", Color::WHITE),
                        PolygonCategory::new("Tumour", Color::BLACK),
                    ]),
                }),
        );
        let json = serde_json::to_string(&full).unwrap();
        let back = serde_json::from_str::<SeriesConfig>(&json).unwrap();
        assert_eq!(back, full);
        assert_eq!(serde_json::to_string(&back).unwrap(), json);
    }
}

/// Without the `polygon` feature a polygon series is refused by name (#650).
#[cfg(all(test, feature = "helpers", not(feature = "polygon")))]
#[test]
fn a_polygon_series_is_refused_without_the_feature() {
    let config = crate::defaults::config();
    let item = SeriesConfig::new(
        "cells",
        "cell_x",
        "cell_y",
        DataRenderType::Polygons(PolygonSeries::new(Color::BLACK)),
    );
    let error = config
        .validate_series(std::slice::from_ref(&item))
        .unwrap_err();
    assert_eq!(error.series_id.as_deref(), Some("cells"));
    assert_eq!(
        error.kind,
        crate::RuleKind::FeatureDisabled {
            feature: "polygon".into()
        }
    );
}

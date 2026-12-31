//! Ternary coordinates for the Cartesian chart: `Config.ternary`.
//!
//! With `ternary: Some(..)` the chart draws an equilateral triangle in its
//! data area and places each sample of a [`DataRenderType::Ternary`] series
//! by its three components: `(x·L + y·T + c·R) / (x + y + c)`, the
//! triangle's corners weighted by the component columns. The host supplies
//! the three columns unnormalized; the normalization only places a
//! sample, computed in the vertex stage on every draw and never stored.
//! Hover, selection and the reported values are the original components.
//!
//! The convention is fixed: `x_column` is read on `bottom_x`, whose 100 %
//! corner is the bottom-left (L); `y_column` on `left_y`, the top (T);
//! `c_column` on `right_y`, the bottom-right (R). Each axis increases
//! clockwise towards its own corner: x along the bottom edge from R to L,
//! y along the left edge from L to T, c along the right edge from T to R.
//! The three axes span the whole triangle: `min` 0 and the same `max` (1
//! or 100, which only scales the labels). `top_x` stays in the document
//! but is not drawn.
//!
//! A series may also fill closed regions ([`TernaryRegionStyle`]), drawn
//! under every series' markers and lines through an even-odd stencil.
//!
//! A ternary chart draws only ternary series, in the Precise draw style;
//! overlays, line offsets, the polar system, subplot axis links and
//! streamed sources are rejected. `None` (the default, omitted from JSON)
//! draws the rectangular chart.

use crate::Color;
use crate::config::{AxisOptions, AxisScale, Config};
use crate::data_config::{DataRenderType, LineInterpolation, SeriesConfig, TernarySeries};
use crate::layout::{Side, TitlePlacement};
use crate::text::TextExtents;

/// The ternary coordinate system of a `Config`. It has no field in this
/// release: it is the switch that turns the chart into a triangle, and
/// later options (such as a partial triangle) join it additively.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default = "crate::defaults::ternary_options"))]
#[non_exhaustive]
pub struct TernaryOptions {}

impl TernaryOptions {
    /// The documented default, built without the `helpers` feature: the
    /// value `TernaryOptions::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::ternary_options()
    }
}

/// The fill of the closed regions a ternary series outlines: phase fields,
/// soil-texture classes, rock classification areas. The host gives each
/// polygon's vertices in order in the series' x, y and c columns, a NaN row
/// separating polygons within one series; the renderer closes each polygon
/// from its last vertex to its first and creates no vertex of its own. The
/// fill is painted with an even-odd stencil over the whole series, so a
/// polygon inside another is a hole and two polygons that overlap leave
/// their overlap unfilled: regions that should overlap go in separate
/// series. Drawn under every series' markers and lines, in series order,
/// as a line's area fill is.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(default = "crate::defaults::ternary_region_style")
)]
#[non_exhaustive]
pub struct TernaryRegionStyle {
    /// The fill colour; its alpha multiplies `opacity`.
    pub color: Color,
    /// `0..=1`.
    pub opacity: f32,
}

impl TernaryRegionStyle {
    /// The documented default, built without the `helpers` feature: the
    /// value `TernaryRegionStyle::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::ternary_region_style()
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::opacity`], for chained construction.
    pub fn with_opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }
}

impl TernaryRegionStyle {
    /// The premultiplied colour the fill paints: the colour at its alpha
    /// times `opacity`.
    pub fn color_premul(&self) -> [f32; 4] {
        let a = self.color.a.clamp(0.0, 1.0) * self.opacity.clamp(0.0, 1.0);
        [self.color.r * a, self.color.g * a, self.color.b * a, a]
    }
}

/// The triangle a ternary chart draws into, in the chart's pixel space
/// (y down).
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TernaryGeometry {
    /// The corners L (bottom-left, x's 100 %), T (top, y's 100 %) and R
    /// (bottom-right, c's 100 %).
    pub corners: [[f32; 2]; 3],
    /// The side length.
    pub side: f32,
}

impl TernaryGeometry {
    /// The pixel position of the fractions `[x, y, c]` (summing to 1).
    pub fn point(&self, fractions: [f32; 3]) -> [f32; 2] {
        let [l, t, r] = self.corners;
        [
            fractions[0] * l[0] + fractions[1] * t[0] + fractions[2] * r[0],
            fractions[0] * l[1] + fractions[1] * t[1] + fractions[2] * r[1],
        ]
    }

    /// The centroid.
    pub fn centroid(&self) -> [f32; 2] {
        self.point([1.0 / 3.0; 3])
    }

    /// The edge component `k` (0 x, 1 y, 2 c) is read along, as `[from,
    /// to]`: from its 0 to its 100 % corner. x runs along the bottom edge
    /// from R to L, y along the left edge from L to T, c along the right
    /// edge from T to R.
    pub fn edge(&self, k: usize) -> [[f32; 2]; 2] {
        let [l, t, r] = self.corners;
        match k {
            0 => [r, l],
            1 => [l, t],
            _ => [t, r],
        }
    }

    /// The unit direction of edge `k`, from its 0 to its 100 % corner.
    pub fn edge_direction(&self, k: usize) -> [f32; 2] {
        let [a, b] = self.edge(k);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = dx.hypot(dy).max(f32::EPSILON);
        [dx / len, dy / len]
    }

    /// The unit outward normal of edge `k` (pointing away from the
    /// triangle).
    pub fn outward_normal(&self, k: usize) -> [f32; 2] {
        let [a, b] = self.edge(k);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = dx.hypot(dy).max(f32::EPSILON);
        let mut n = [dy / len, -dx / len];
        let mid = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
        let c = self.centroid();
        if (mid[0] - c[0]) * n[0] + (mid[1] - c[1]) * n[1] < 0.0 {
            n = [-n[0], -n[1]];
        }
        n
    }
}

/// The side of component `k`'s axis: x `Bottom`, y `Left`, c `Right`.
pub(crate) fn component_side(k: usize) -> Side {
    match k {
        0 => Side::Bottom,
        1 => Side::Left,
        _ => Side::Right,
    }
}

/// The component of the axis on `side`, `None` for the undrawn top axis.
pub fn side_component(side: &Side) -> Option<usize> {
    match side {
        Side::Bottom => Some(0),
        Side::Left => Some(1),
        Side::Right => Some(2),
        Side::Top => None,
    }
}

/// The band outside an edge, in pixels: the tick and a line of labels with
/// their clearance, then the axis title. Every term is a size
/// `Config::scaled` scales, so a 2x export is the 1x layout doubled.
fn edge_band(axis: &AxisOptions) -> (f32, f32) {
    let labels = &axis.label_style;
    let font = labels.font_size.max(0.0);
    let tick = axis.major_tick_length.max(0.0);
    let text = if labels.visible && labels.label_visible {
        font * 1.4 + font / 3.0
    } else {
        font / 9.0
    };
    let title = &axis.title_option;
    let title = if title.visible && !title.text.segments.is_empty() {
        title.text.font_size.max(0.0) * 1.4
    } else {
        0.0
    };
    (tick + text, title)
}

/// The axis component `k` is read on: 0 `bottom_x`, 1 `left_y`, 2
/// `right_y`. A 3D box reads its x, y and z directions on the same slots
/// ([`crate::view3d::box_axis`]).
pub fn ternary_axis(config: &Config, k: usize) -> &AxisOptions {
    match k {
        0 => &config.bottom_x,
        1 => &config.left_y,
        _ => &config.right_y,
    }
}

impl TernaryOptions {
    /// Validate against the axes the coordinate system reads.
    pub fn validate(&self, config: &Config) -> Result<(), crate::ConfigError> {
        self.validate_rule(config)
            .map_err(|kind| crate::ConfigError::chart("ternary", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self, config: &Config) -> Result<(), crate::RuleKind> {
        let axes = [&config.bottom_x, &config.left_y, &config.right_y];
        if axes.iter().any(|a| a.scale != AxisScale::Linear) {
            return Err(crate::RuleKind::TernaryAxisScale);
        }
        if axes.iter().any(|a| a.inverted) {
            return Err(crate::RuleKind::TernaryAxisInverted);
        }
        if axes.iter().any(|a| a.categories.is_some()) {
            return Err(crate::RuleKind::TernaryAxisCategorical);
        }
        let max = config.bottom_x.max;
        if axes
            .iter()
            .any(|a| a.min != 0.0 || a.max != max || !(a.max.is_finite() && a.max > 0.0))
        {
            return Err(crate::RuleKind::TernaryAxisSpan);
        }
        if !config.overlays.is_empty() {
            return Err(crate::RuleKind::TernaryOverlay);
        }
        if config
            .line_offsets
            .as_ref()
            .is_some_and(|offsets| !offsets.series.is_empty())
        {
            return Err(crate::RuleKind::TernaryLineOffsets);
        }
        if !config.draw_style.is_precise() {
            return Err(crate::RuleKind::TernaryDrawStyle);
        }
        if config
            .subplots
            .iter()
            .any(|s| s.link_x.is_some() || s.link_y.is_some())
        {
            return Err(crate::RuleKind::TernarySubplotLinks);
        }
        Ok(())
    }
}

impl Config {
    /// The triangle of this ternary chart, when the chart is ternary and has
    /// a data area: the largest equilateral triangle inside the data area
    /// that leaves a band for each edge's ticks, labels and title outside
    /// it, centred with its bands. The GPU transform, the grid and axes, the decoration hit
    /// regions and drags all read this triangle.
    pub fn ternary_geometry(&self) -> Option<TernaryGeometry> {
        self.ternary()?;
        let area = self.data_area().ok()?.0;
        // One band per edge, the widest of the three.
        let band = (0..3)
            .map(|k| {
                let (labels, title) = edge_band(ternary_axis(self, k));
                labels + title
            })
            .fold(0.0f32, f32::max);
        // The band outside each edge reaches past the triangle's bounding
        // box by `band · cos 30°` left and right (the slanted edges), by
        // `band` below and by `band · sin 30°` above the top corner. The
        // triangle is the largest whose box grown by those reaches fits the
        // data area, and that grown box is centred.
        let (cos30, sin30) = (3f32.sqrt() * 0.5, 0.5);
        let width = (area.width as f32 - 2.0 * cos30 * band).max(0.0);
        let height = (area.height as f32 - (1.0 + sin30) * band).max(0.0);
        let side = width.min(height / cos30);
        let h = side * cos30;
        let cx = area.x as f32 + area.width as f32 * 0.5;
        let top =
            area.y as f32 + (area.height as f32 - h - (1.0 + sin30) * band) * 0.5 + sin30 * band;
        Some(TernaryGeometry {
            corners: [
                [cx - side * 0.5, top + h],
                [cx, top],
                [cx + side * 0.5, top + h],
            ],
            side,
        })
    }

    /// Where the title of component `k`'s axis sits: centred past the
    /// edge's tick and label band along the outward normal, parallel to the
    /// edge and reading left to right, moved by the title offsets in screen
    /// space. `label_reach` is how far the drawn tick labels reach along the
    /// normal (the widest label's extent along it, as the chrome measures
    /// it); the title keeps auto_layout's title gap past that (#270, #272),
    /// half the label font and at least `LABEL_GAP`, so a wide label on a
    /// slanted edge does not run into it. `None` when the chart is not
    /// ternary.
    pub fn ternary_title_placement(
        &self,
        k: usize,
        offset: (f32, f32),
        extents: TextExtents,
        label_reach: Option<f32>,
    ) -> Option<TitlePlacement> {
        let g = self.ternary_geometry()?;
        let axis = ternary_axis(self, k);
        let (labels, _) = edge_band(axis);
        let gap = crate::chrome::label_title_gap(axis.label_style.font_size);
        let band = label_reach.map_or(labels, |reach| labels.max(reach + gap));
        let [a, b] = g.edge(k);
        let n = g.outward_normal(k);
        let reach = band + extents.height() * 0.5;
        let center = (
            (a[0] + b[0]) * 0.5 + n[0] * reach + offset.0,
            (a[1] + b[1]) * 0.5 + n[1] * reach + offset.1,
        );
        // The edge's direction, turned to read left to right.
        let (mut dx, mut dy) = (b[0] - a[0], b[1] - a[1]);
        if dx < 0.0 {
            (dx, dy) = (-dx, -dy);
        }
        Some(TitlePlacement {
            origin: (
                center.0 - extents.width * 0.5,
                center.1 + (extents.ascent - extents.descent) * 0.5,
            ),
            rotation_center: center,
            rotation_degrees: dy.atan2(dx).to_degrees(),
        })
    }

    /// Validate `ternary` against the axes it reads; `None` always passes.
    pub fn validate_ternary(&self) -> Result<(), crate::ConfigError> {
        self.validate_ternary_rule()
            .map_err(|kind| crate::ConfigError::chart("ternary", kind))
    }

    /// The rule behind [`Self::validate_ternary`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_ternary_rule(&self) -> Result<(), crate::RuleKind> {
        match self.ternary() {
            Some(ternary) => ternary.validate_rule(self),
            None => Ok(()),
        }
    }

    /// The rules the series of a chart are held to with the ternary system:
    /// a ternary chart draws only [`DataRenderType::Ternary`] series, and a
    /// ternary series needs a ternary chart. A ternary series names three
    /// distinct component columns and draws markers, a line or both; its
    /// line is linear (no step modes) and has no fill.
    pub(crate) fn validate_ternary_series(
        &self,
        series: &[SeriesConfig],
    ) -> Result<(), crate::RuleKind> {
        for item in series {
            let chart = self.series_chart(&item.series_id);
            match (&item.render_type, chart.ternary().is_some()) {
                (DataRenderType::Ternary(_), false) => {
                    return Err(crate::RuleKind::TernarySeriesNotTernary);
                }
                (
                    DataRenderType::Ternary(TernarySeries {
                        c_column,
                        scatter,
                        line,
                        region,
                    }),
                    true,
                ) => {
                    if item.x_column.is_empty()
                        || item.y_column.is_empty()
                        || c_column.is_empty()
                        || item.x_column == item.y_column
                        || item.x_column == *c_column
                        || item.y_column == *c_column
                    {
                        return Err(crate::RuleKind::TernarySeriesColumns);
                    }
                    if scatter.is_none() && line.is_none() && region.is_none() {
                        return Err(crate::RuleKind::TernaryNothingDrawn);
                    }
                    if let Some(region) = region {
                        let finite = |v: f32| v.is_finite() && (0.0..=1.0).contains(&v);
                        if !finite(region.opacity)
                            || !finite(region.color.r)
                            || !finite(region.color.g)
                            || !finite(region.color.b)
                            || !finite(region.color.a)
                        {
                            return Err(crate::RuleKind::TernaryRegionStyle);
                        }
                    }
                    if let Some(line) = line {
                        if line.interpolation != LineInterpolation::Linear {
                            return Err(crate::RuleKind::TernaryStepLine);
                        }
                        if line.fill.is_some() {
                            return Err(crate::RuleKind::TernaryLineFill);
                        }
                    }
                }
                (_, true) => return Err(crate::RuleKind::TernaryChartSeriesKind),
                (_, false) => {}
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{DataSelectionsConfig, PickedDataRef};
    use crate::data_config::{
        DataLineStyleConfig, DataScatterStyleConfig, LineFill, LineInterpolation,
    };

    use crate::line::LineStylePreset;
    use crate::{Color, ScatterShape};

    fn chart() -> Config {
        let mut config = crate::defaults::config();
        for axis in [
            &mut config.bottom_x,
            &mut config.left_y,
            &mut config.right_y,
        ] {
            axis.min = 0.0;
            axis.max = 100.0;
        }
        config.set_ternary(Some(TernaryOptions {}));
        config
    }

    fn scatter() -> DataScatterStyleConfig {
        DataScatterStyleConfig {
            outline_color: None,
            outline_width: None,
            ground: None,
            point_color: Color::BLACK,
            point_shape: ScatterShape::CircleFilled,
            point_size: 4.0,
            point_style_table: None,
            point_style_index_column: None,
            point_style_overrides: None,
            point_color_map: None,
            point_size_map: None,
        }
    }

    fn line() -> DataLineStyleConfig {
        DataLineStyleConfig {
            line_style: LineStylePreset::Solid,
            line_color: Color::BLACK,
            line_width: 1.0,
            fill: None,
            fill_color: None,
            fill_pattern: None,
            interpolation: LineInterpolation::Linear,
        }
    }

    fn series(id: &str, render_type: DataRenderType) -> SeriesConfig {
        SeriesConfig {
            series_id: id.into(),
            source_id: None,
            label: None,
            x_column: "a".into(),
            y_column: "b".into(),
            z_column: None,
            x_segment_column: None,
            y_segment_column: None,
            highlight_rows: None,
            draw_order: None,
            pixel_offset: [0.0, 0.0],
            render_type,
        }
    }

    fn ternary(
        scatter: Option<DataScatterStyleConfig>,
        line: Option<DataLineStyleConfig>,
    ) -> DataRenderType {
        DataRenderType::Ternary(TernarySeries {
            c_column: "c".into(),
            scatter,
            line,
            region: None,
        })
    }

    /// A Cartesian root chart whose one subplot is `cell`, drawing `ids`
    /// (#325).
    fn root_with_subplot(mut cell: Config, ids: &[&str]) -> Config {
        let mut root = crate::defaults::config();
        cell.chart_area = root.chart_area.clone();
        root.subplots.push(crate::layer::Subplot {
            config: cell,
            series: ids.iter().map(|id| id.to_string()).collect(),
            ..crate::defaults::subplot()
        });
        root
    }

    #[test]
    fn a_subplot_draws_ternary_series_on_its_own_ternary_chart() {
        let root = root_with_subplot(chart(), &["t"]);
        let t = series("t", ternary(Some(scatter()), None));
        assert_eq!(
            root.validate_ternary_series(std::slice::from_ref(&t)),
            Ok(())
        );
        assert_eq!(root.validate_series(&[t]), Ok(()));
        // The rectangular root still refuses a ternary series of its own,
        // and the ternary subplot a plain one.
        assert_eq!(
            root.validate_ternary_series(&[series("u", ternary(Some(scatter()), None))]),
            Err(crate::RuleKind::TernarySeriesNotTernary)
        );
        let plain = series(
            "t",
            DataRenderType::Xy(crate::data_config::XySeries {
                scatter: Some(scatter()),
                line: None,
                errors: None,
                stem: None,
            }),
        );
        assert_eq!(
            root.validate_ternary_series(&[plain]),
            Err(crate::RuleKind::TernaryChartSeriesKind)
        );
    }

    #[test]
    fn geometry_is_an_equilateral_triangle_centred_in_the_data_area() {
        let config = chart();
        let g = config.ternary_geometry().unwrap();
        let area = config.data_area().unwrap().0;
        let [l, t, r] = g.corners;
        for (a, b) in [(l, t), (t, r), (r, l)] {
            let side = (b[0] - a[0]).hypot(b[1] - a[1]);
            assert!((side - g.side).abs() < 1e-3, "{side} vs {}", g.side);
        }
        assert_eq!(l[1], r[1], "the bottom edge is horizontal");
        let cx = area.x as f32 + area.width as f32 * 0.5;
        assert!((t[0] - cx).abs() < 1e-3);
        for p in g.corners {
            assert!(p[0] >= area.x as f32 && p[0] <= (area.x + area.width) as f32);
            assert!(p[1] >= area.y as f32 && p[1] <= (area.y + area.height) as f32);
        }
        // Each component's 100 % corner and its outward normals.
        assert_eq!(g.point([1.0, 0.0, 0.0]), l);
        assert_eq!(g.point([0.0, 1.0, 0.0]), t);
        assert_eq!(g.point([0.0, 0.0, 1.0]), r);
        assert_eq!(
            g.outward_normal(0),
            [0.0, 1.0],
            "the bottom edge points down"
        );
        assert!(g.outward_normal(1)[0] < 0.0 && g.outward_normal(2)[0] > 0.0);
        // No triangle without the switch.
        let mut plain = config.clone();
        plain.set_ternary(None);
        assert!(plain.ternary_geometry().is_none());
    }

    #[test]
    fn the_triangle_scales_with_the_chart_at_2x() {
        let config = chart();
        let one = config.ternary_geometry().unwrap();
        let two = config.scaled(2.0).ternary_geometry().unwrap();
        for (a, b) in one.corners.iter().zip(two.corners.iter()) {
            assert!((a[0] * 2.0 - b[0]).abs() < 0.01 && (a[1] * 2.0 - b[1]).abs() < 0.01);
        }
    }

    #[test]
    fn validation_names_each_rejection() {
        assert_eq!(chart().validate_ternary_rule(), Ok(()));
        let reject = |edit: &dyn Fn(&mut Config)| {
            let mut config = chart();
            edit(&mut config);
            config.validate_ternary_rule().unwrap_err()
        };
        assert!(
            reject(&|c| c.left_y.scale = AxisScale::Logarithmic)
                .to_string()
                .contains("linear")
        );
        assert!(
            reject(&|c| c.right_y.inverted = true)
                .to_string()
                .contains("inverted")
        );
        assert!(matches!(
            reject(&|c| c.bottom_x.min = 10.0),
            crate::RuleKind::TernaryAxisSpan
        ));
        assert!(
            reject(&|c| c.right_y.max = 1.0)
                .to_string()
                .contains("same")
        );
        assert!(
            reject(&|c| c.overlays.push(crate::defaults::overlay_layer()))
                .to_string()
                .contains("overlay")
        );
        assert!(
            reject(&|c| c.draw_style =
                crate::config::DrawStyle::Sketch(crate::defaults::sketch_options()))
            .to_string()
            .contains("Precise")
        );
        let mut linked = crate::defaults::subplot();
        linked.link_x = Some(crate::layer::CellRef::Parent);
        assert!(
            reject(&|c| c.subplots.push(linked.clone()))
                .to_string()
                .contains("links")
        );
        // The axes may span 0..1 as well as 0..100.
        let mut unit = chart();
        for axis in [&mut unit.bottom_x, &mut unit.left_y, &mut unit.right_y] {
            axis.max = 1.0;
        }
        assert_eq!(unit.validate_ternary_rule(), Ok(()));
    }

    #[test]
    fn series_rules_are_checked_both_ways() {
        let config = chart();
        let ok = series("t", ternary(Some(scatter()), Some(line())));
        assert_eq!(config.validate_ternary_series(&[ok.clone()]), Ok(()));
        let err = |s: SeriesConfig| config.validate_ternary_series(&[s]).unwrap_err();
        assert!(matches!(
            err(series("t", ternary(None, None))),
            crate::RuleKind::TernaryNothingDrawn
        ));
        let mut filled_region = ternary(None, None);
        if let DataRenderType::Ternary(TernarySeries { region, .. }) = &mut filled_region {
            *region = Some(crate::defaults::ternary_region_style());
        }
        assert_eq!(
            config.validate_ternary_series(&[series("t", filled_region.clone())]),
            Ok(()),
            "a region alone draws"
        );
        if let DataRenderType::Ternary(TernarySeries { region, .. }) = &mut filled_region {
            *region = Some(TernaryRegionStyle {
                opacity: 2.0,
                ..crate::defaults::ternary_region_style()
            });
        }
        assert!(
            err(series("t", filled_region))
                .to_string()
                .contains("0..=1")
        );
        let mut filled = line();
        filled.fill = Some(LineFill::ToBaseline(0.0));
        assert!(
            err(series("t", ternary(None, Some(filled))))
                .to_string()
                .contains("no fill")
        );
        let mut stepped = line();
        stepped.interpolation = LineInterpolation::StepPost;
        assert!(
            err(series("t", ternary(None, Some(stepped))))
                .to_string()
                .contains("linear")
        );
        let mut same = ok.clone();
        same.y_column = "c".into();
        assert!(matches!(err(same), crate::RuleKind::TernarySeriesColumns));
        let plain = series(
            "p",
            DataRenderType::Xy(crate::data_config::XySeries {
                scatter: Some(scatter()),
                line: None,
                errors: None,
                stem: None,
            }),
        );
        assert!(matches!(
            err(plain),
            crate::RuleKind::TernaryChartSeriesKind
        ));
        let mut rectangular = config.clone();
        rectangular.set_ternary(None);
        assert!(
            rectangular
                .validate_ternary_series(&[ok])
                .unwrap_err()
                .to_string()
                .contains("on a ternary chart")
        );
    }

    #[test]
    fn step_selection_walks_points_to_the_shortest_column() {
        let mut config = chart();
        let s = [series("t", ternary(Some(scatter()), None))];
        config.picked_data = Some(DataSelectionsConfig {
            refs: vec![PickedDataRef::Point {
                source_id: None,
                series_id: "t".into(),
                point_index: 1,
            }],
            ..crate::defaults::data_selections_config()
        });
        let len = |id: &str| match id {
            "a" => Some(10),
            "b" => Some(8),
            "c" => Some(3),
            _ => None,
        };
        assert_eq!(config.step_selection(&s, 1, 0, len), Ok(true));
        assert_eq!(
            config.step_selection(&s, 5, 0, len),
            Ok(false),
            "c has 3 values"
        );
        let Some(PickedDataRef::Point { point_index, .. }) =
            config.picked_data.as_ref().and_then(|p| p.refs.first())
        else {
            panic!("a point selection");
        };
        assert_eq!(*point_index, 2);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn serialization_round_trips_and_omits_the_switch_when_off() {
        let config = chart();
        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("\"ternary\":{}"), "{json}");
        let back: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(back.ternary().cloned(), Some(TernaryOptions {}));
        let mut plain = config.clone();
        plain.set_ternary(None);
        let json = serde_json::to_string(&plain).unwrap();
        assert!(
            !json.contains("ternary"),
            "an older document stays as it was"
        );
        let s = series("t", ternary(Some(scatter()), None));
        let json = serde_json::to_string(&s).unwrap();
        assert!(
            json.contains("\"c_column\":\"c\"") && !json.contains("\"line\""),
            "{json}"
        );
        let back: SeriesConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back, s);
        assert!(!json.contains("\"region\""), "unset, omitted: {json}");
        // A region fill round-trips and reads with every field defaulted.
        let mut filled = ternary(None, None);
        if let DataRenderType::Ternary(TernarySeries { region, .. }) = &mut filled {
            *region = Some(TernaryRegionStyle {
                color: Color::new(0.1, 0.2, 0.3, 1.0),
                opacity: 0.5,
            });
        }
        let s = series("r", filled);
        let json = serde_json::to_string(&s).unwrap();
        assert!(
            json.contains("\"region\":{") && json.contains("\"opacity\":0.5"),
            "{json}"
        );
        let back: SeriesConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back, s);
        let partial: TernaryRegionStyle = serde_json::from_str("{\"opacity\":0.2}").unwrap();
        assert_eq!(partial.opacity, 0.2);
        assert_eq!(partial.color, crate::defaults::ternary_region_style().color);
    }

    /// Each edge's title keeps auto_layout's title gap (#270) past the
    /// farthest reach of its own tick labels along the edge's normal, so
    /// the 50 at the middle of a slanted edge no longer touches it (#272).
    #[test]
    fn titles_keep_the_title_gap_past_their_labels() {
        struct HalfEm;
        impl crate::text::MeasureText for HalfEm {
            fn measure_plain(&self, text: &str, _family: &str, size: f32) -> TextExtents {
                TextExtents {
                    width: text.chars().count() as f32 * size * 0.5,
                    ascent: size * 0.8,
                    descent: size * 0.2,
                }
            }
            fn measure_rich(&self, text: &crate::text::RichText) -> TextExtents {
                let size = text.font_size;
                TextExtents {
                    width: text.segments.len() as f32 * size * 0.5,
                    ascent: size * 0.8,
                    descent: size * 0.2,
                }
            }
        }
        let mut config = chart();
        config.chart_area.0.width = 900;
        config.chart_area.0.height = 800;
        for (k, text) in ["Sand (%)", "Silt (%)", "Clay (%)"].into_iter().enumerate() {
            let axis = match k {
                0 => &mut config.bottom_x,
                1 => &mut config.left_y,
                _ => &mut config.right_y,
            };
            axis.major_spacing = 10.0;
            axis.label_style.font_size = 16.0;
            axis.label_style.visible = true;
            axis.label_style.label_visible = true;
            let title = &mut axis.title_option;
            title.visible = true;
            title.text = crate::text::RichText::plain(text, title.text.color, 18.0, "");
        }
        let g = config.ternary_geometry().unwrap();
        for (k, side) in [Side::Bottom, Side::Left, Side::Right]
            .into_iter()
            .enumerate()
        {
            let n = g.outward_normal(k);
            let [a, _] = g.edge(k);
            // Along the normal from the edge.
            let out = |p: (f32, f32)| (p.0 - a[0]) * n[0] + (p.1 - a[1]) * n[1];
            let mut reach = f32::NEG_INFINITY;
            crate::select::emit_element(
                &config,
                &crate::layout::Element::AxisLabel(side.clone()),
                &HalfEm,
                &mut crate::sink::Parts(&mut |part| {
                    let r = part.extent();
                    for corner in [
                        (r.x, r.y),
                        (r.x + r.width, r.y),
                        (r.x, r.y + r.height),
                        (r.x + r.width, r.y + r.height),
                    ] {
                        reach = reach.max(out(corner));
                    }
                }),
            );
            assert!(reach.is_finite(), "{k}: labels drawn");
            let m = crate::text::MeasureText::measure_rich(
                &HalfEm,
                &ternary_axis(&config, k).title_option.text,
            );
            let reach_measured = crate::chrome::ternary_label_reach(&config, k, &HalfEm);
            let title = config
                .ternary_title_placement(k, (0.0, 0.0), m, reach_measured)
                .unwrap();
            let inner = out(title.rotation_center) - m.height() * 0.5;
            let gap = crate::chrome::label_title_gap(16.0);
            assert!(inner - reach >= gap - 1e-3, "{k}: {inner} past {reach}");
        }
    }

    #[test]
    fn titles_sit_past_each_edge_along_it() {
        let config = chart();
        let g = config.ternary_geometry().unwrap();
        let m = TextExtents {
            width: 40.0,
            ascent: 10.0,
            descent: 3.0,
        };
        for k in 0..3 {
            let p = config
                .ternary_title_placement(k, (0.0, 0.0), m, None)
                .unwrap();
            let [a, b] = g.edge(k);
            let n = g.outward_normal(k);
            let mid = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
            let c = p.rotation_center;
            let out = (c.0 - mid[0]) * n[0] + (c.1 - mid[1]) * n[1];
            let along = (c.0 - mid[0]) * n[1] - (c.1 - mid[1]) * n[0];
            assert!(out > m.height() * 0.5, "{k}: {out}");
            assert!(along.abs() < 1e-3, "{k}: centred on the edge");
            assert!(p.rotation_degrees.abs() <= 90.0, "{k}: reads left to right");
        }
        assert_eq!(
            config
                .ternary_title_placement(0, (0.0, 0.0), m, None)
                .unwrap()
                .rotation_degrees,
            0.0
        );
        // The offset moves the title in screen space.
        let at = config
            .ternary_title_placement(1, (0.0, 0.0), m, None)
            .unwrap();
        let moved = config
            .ternary_title_placement(1, (5.0, -7.0), m, None)
            .unwrap();
        assert_eq!(
            moved.rotation_center,
            (at.rotation_center.0 + 5.0, at.rotation_center.1 - 7.0)
        );
    }
}

/// Without the `ternary` feature a ternary chart and a ternary series are
/// refused by name (#620).
#[cfg(all(test, feature = "helpers", not(feature = "ternary")))]
#[test]
fn a_ternary_chart_and_series_are_refused_without_the_feature() {
    let mut config = crate::defaults::config();
    config.set_ternary(Some(TernaryOptions::new()));
    let error = config.validate_chart().unwrap_err();
    assert_eq!(error.field, "ternary");
    assert_eq!(
        error.kind,
        crate::RuleKind::FeatureDisabled {
            feature: "ternary".into()
        }
    );
    let series = crate::SeriesConfig::ternary("abc", "a", "b", "c");
    let error = crate::defaults::config()
        .validate_series(&[series])
        .unwrap_err();
    assert_eq!(error.series_id.as_deref(), Some("abc"));
    assert_eq!(
        error.kind,
        crate::RuleKind::FeatureDisabled {
            feature: "ternary".into()
        }
    );
}

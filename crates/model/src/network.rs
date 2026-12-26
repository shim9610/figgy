//! Network edges: [`DataRenderType::Edges`] (#669).
//!
//! An edge series draws the links of a node-link diagram, such as a
//! protein interaction network or a signalling pathway, between the
//! markers of another series of the same layer, its node series. It reads
//!
//! - `x_column`: each edge's source, a row of the node series;
//! - `y_column`: each edge's target, a row of the node series;
//!
//! both `u32` index columns (`Renderer::add_column` with `&[u32]`), one
//! row per edge, and optionally one value per edge for its colour
//! ([`EdgeSeries::color_map`]) or its width ([`EdgeSeries::width_map`]).
//! The positions are the node series' own x and y columns, read from the
//! column pool on every draw, so an edge follows its nodes and no position
//! is stored twice. An edge whose source or target is past the node
//! series' rows, or whose node is not drawn, draws nothing.
//!
//! The host computes every value the reader reads as data: the layout (the
//! node positions), the edges and their values. The renderer computes
//! appearance only: where each stroke ends (at the drawn edge of each
//! node's marker, past a gap), the bend that separates the two directions
//! of a reciprocal pair, the head and the colour and width mapping, on
//! every draw and never stored.
//!
//! [`DataRenderType::Edges`]: crate::data_config::DataRenderType::Edges

use crate::color::Color;
use crate::config::Config;
use crate::data_config::{DataRenderType, PointColorMap, PointSizeMap, SeriesConfig};

/// The widest edge stroke and the largest head, in logical pixels.
pub const MAX_EDGE_WIDTH: f32 = 64.0;
/// The largest gap between an edge's end and its node's marker, in logical
/// pixels.
pub const MAX_EDGE_GAP: f32 = 64.0;

/// The edges of a node-link diagram. See the [module documentation](self).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct EdgeSeries {
    /// The `series_id` of the node series: an x-y series with markers in
    /// the same layer, whose rows the edge columns name.
    pub nodes: String,
    /// The stroke and head colour when [`Self::color_map`] is `None`, and
    /// the legend's mark.
    pub color: Color,
    /// The stroke width in logical pixels, `0..=`[`MAX_EDGE_WIDTH`], when
    /// [`Self::width_map`] is `None`.
    pub width_px: f32,
    /// The mark at each edge's target: none (the default, omitted from
    /// JSON), an arrowhead or a bar.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "EdgeHead::is_none")
    )]
    pub head: EdgeHead,
    /// The head's length along the edge, in logical pixels,
    /// `0..=`[`MAX_EDGE_WIDTH`]; a bar's thickness.
    #[cfg_attr(feature = "serde", serde(default = "default_head_length"))]
    pub head_length_px: f32,
    /// The head's full width across the edge, in logical pixels,
    /// `0..=`[`MAX_EDGE_WIDTH`].
    #[cfg_attr(feature = "serde", serde(default = "default_head_width"))]
    pub head_width_px: f32,
    /// How far each edge bows to the right of its direction, as a fraction
    /// of its length, `0..=1`: 0 (the default, omitted from JSON) draws it
    /// straight. Both edges of a reciprocal pair bow away from each other.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_zero"))]
    pub bend: f32,
    /// The space between an edge's end and its node's marker, in logical
    /// pixels, `0..=`[`MAX_EDGE_GAP`].
    #[cfg_attr(feature = "serde", serde(default = "default_gap"))]
    pub gap_px: f32,
    /// Colour each edge by one value per edge through `Config.colorbar`,
    /// which owns the range, scale, ramp and `nan_color`, as for a
    /// colour-mapped scatter (omitted from JSON when `None`).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub color_map: Option<PointColorMap>,
    /// Size each edge's stroke by one value per edge: the map's pixels are
    /// stroke widths rather than radii (omitted from JSON when `None`).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub width_map: Option<PointSizeMap>,
}

#[cfg(feature = "serde")]
fn default_head_length() -> f32 {
    EdgeSeries::DEFAULT_HEAD_LENGTH
}

#[cfg(feature = "serde")]
fn default_head_width() -> f32 {
    EdgeSeries::DEFAULT_HEAD_WIDTH
}

#[cfg(feature = "serde")]
fn default_gap() -> f32 {
    EdgeSeries::DEFAULT_GAP
}

#[cfg(feature = "serde")]
fn is_zero(value: &f32) -> bool {
    *value == 0.0
}

impl EdgeSeries {
    /// The default head length, in logical pixels.
    pub const DEFAULT_HEAD_LENGTH: f32 = 9.0;
    /// The default head width, in logical pixels.
    pub const DEFAULT_HEAD_WIDTH: f32 = 8.0;
    /// The default gap to a node's marker, in logical pixels.
    pub const DEFAULT_GAP: f32 = 1.5;

    /// Straight edges between the rows of the node series `nodes`, in
    /// `color`, `width_px` wide, without heads.
    pub fn new(nodes: impl Into<String>, color: Color, width_px: f32) -> Self {
        Self {
            nodes: nodes.into(),
            color,
            width_px,
            head: EdgeHead::None,
            head_length_px: Self::DEFAULT_HEAD_LENGTH,
            head_width_px: Self::DEFAULT_HEAD_WIDTH,
            bend: 0.0,
            gap_px: Self::DEFAULT_GAP,
            color_map: None,
            width_map: None,
        }
    }

    /// Sets [`Self::nodes`], for chained construction.
    pub fn with_nodes(mut self, nodes: impl Into<String>) -> Self {
        self.nodes = nodes.into();
        self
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

    /// Sets [`Self::head`], for chained construction.
    pub fn with_head(mut self, head: EdgeHead) -> Self {
        self.head = head;
        self
    }

    /// Sets [`Self::head_length_px`] and [`Self::head_width_px`], for
    /// chained construction.
    pub fn with_head_size(mut self, length_px: f32, width_px: f32) -> Self {
        self.head_length_px = length_px;
        self.head_width_px = width_px;
        self
    }

    /// Sets [`Self::bend`], for chained construction.
    pub fn with_bend(mut self, bend: f32) -> Self {
        self.bend = bend;
        self
    }

    /// Sets [`Self::gap_px`], for chained construction.
    pub fn with_gap_px(mut self, gap_px: f32) -> Self {
        self.gap_px = gap_px;
        self
    }

    /// Sets [`Self::color_map`], for chained construction.
    pub fn with_color_map(mut self, color_map: Option<PointColorMap>) -> Self {
        self.color_map = color_map;
        self
    }

    /// Sets [`Self::width_map`], for chained construction.
    pub fn with_width_map(mut self, width_map: Option<PointSizeMap>) -> Self {
        self.width_map = width_map;
        self
    }

    /// The per-edge columns this series reads besides its source and
    /// target: the colour column, then the width column.
    pub fn edge_columns(&self) -> impl Iterator<Item = &str> + '_ {
        self.color_map
            .iter()
            .map(|map| map.column.as_str())
            .chain(self.width_map.iter().map(|map| map.column.as_str()))
    }

    /// An edge series' own rules: it names its node series, its sizes are
    /// finite and in range, its bend is in `0..=1`, a colour map or width
    /// map names its column, and a width map's pixels and domain are
    /// finite.
    pub fn validate(&self) -> Result<(), crate::ConfigError> {
        self.validate_rule()
            .map_err(|kind| crate::ConfigError::chart("render_type", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        let within = |v: f32, max: f32| v.is_finite() && (0.0..=max).contains(&v);
        if self.nodes.is_empty() {
            return Err(crate::RuleKind::EdgeNodes);
        }
        if !within(self.width_px, MAX_EDGE_WIDTH)
            || !within(self.head_length_px, MAX_EDGE_WIDTH)
            || !within(self.head_width_px, MAX_EDGE_WIDTH)
            || !within(self.gap_px, MAX_EDGE_GAP)
        {
            return Err(crate::RuleKind::EdgeSize);
        }
        if !within(self.bend, 1.0) {
            return Err(crate::RuleKind::EdgeBend);
        }
        if self.color_map.as_ref().is_some_and(|m| m.column.is_empty()) {
            return Err(crate::RuleKind::EdgeColorColumn);
        }
        if let Some(map) = &self.width_map {
            if map.column.is_empty()
                || !(map.domain_min.is_finite() && map.domain_max.is_finite())
                || map.domain_min == map.domain_max
                || !within(map.min_px, MAX_EDGE_WIDTH)
                || !within(map.max_px, MAX_EDGE_WIDTH)
            {
                return Err(crate::RuleKind::EdgeWidthMap);
            }
        }
        Ok(())
    }
}

/// The mark at an edge's target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum EdgeHead {
    /// No mark: an undirected edge, such as a binding.
    #[default]
    None,
    /// A filled arrowhead: the source acts on the target, such as an
    /// activation.
    Arrow,
    /// A bar across the edge (⊣): the source inhibits the target.
    Bar,
}

impl EdgeHead {
    /// Whether this is [`Self::None`].
    pub fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }

    /// Every variant, in declaration order: the list the renderer's tests
    /// drive through each `match` that takes a wildcard arm outside this
    /// crate. Not a host API (#551).
    #[doc(hidden)]
    pub fn all() -> [Self; 3] {
        [Self::None, Self::Arrow, Self::Bar]
    }
}

impl Config {
    /// The rules every edge series is held to among the chart's `series`
    /// (#669): its own ([`EdgeSeries::validate`]); its node series is an
    /// x-y series with markers in the same layer; its source and target
    /// columns are named; it reads no `z_column`; a colour map has a
    /// colourbar; and it is drawn on a flat rectangular chart without axis
    /// breaks, since a layout is a Cartesian embedding.
    pub(crate) fn validate_edge_series(
        &self,
        series: &[SeriesConfig],
    ) -> Result<(), crate::RuleKind> {
        for item in series {
            let DataRenderType::Edges(edges) = &item.render_type else {
                continue;
            };
            edges.validate_rule()?;
            let nodes = series.iter().find(|s| {
                s.series_id == edges.nodes
                    && matches!(&s.render_type, DataRenderType::Xy(xy) if xy.scatter.is_some())
            });
            match nodes {
                Some(nodes)
                    if self.layer_of_series(&nodes.series_id)
                        == self.layer_of_series(&item.series_id) => {}
                _ => return Err(crate::RuleKind::EdgeNodes),
            }
            if item.x_column.is_empty() || item.y_column.is_empty() || item.z_column.is_some() {
                return Err(crate::RuleKind::EdgeColumns);
            }
            let chart = self.series_chart(&item.series_id);
            if edges.color_map.is_some() && chart.colorbar.is_none() {
                return Err(crate::RuleKind::EdgeColorbar);
            }
            if chart.polar().is_some()
                || chart.view_3d().is_some()
                || chart.ternary().is_some()
                || chart.parallel().is_some()
            {
                return Err(crate::RuleKind::EdgeCoordinates);
            }
            for axis in [&chart.bottom_x, &chart.left_y] {
                if axis.breaks.is_some() || axis.genomic.is_some() {
                    return Err(crate::RuleKind::EdgeAxis);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_config::{DataScatterStyleConfig, XySeries};

    fn edges(e: EdgeSeries) -> SeriesConfig {
        SeriesConfig::new("edges", "source", "target", DataRenderType::Edges(e))
    }

    fn nodes() -> SeriesConfig {
        SeriesConfig::new(
            "nodes",
            "x",
            "y",
            DataRenderType::Xy(XySeries::scatter(DataScatterStyleConfig::new())),
        )
    }

    #[test]
    fn edges_need_a_marker_series_of_their_layer() {
        let config = Config::default();
        let ok = [nodes(), edges(EdgeSeries::new("nodes", Color::BLACK, 1.0))];
        assert_eq!(config.validate_edge_series(&ok), Ok(()));
        let missing = [edges(EdgeSeries::new("other", Color::BLACK, 1.0))];
        assert_eq!(
            config.validate_edge_series(&missing),
            Err(crate::RuleKind::EdgeNodes)
        );
    }

    #[test]
    fn sizes_and_bend_are_in_range() {
        let base = EdgeSeries::new("nodes", Color::BLACK, 1.0);
        assert_eq!(base.validate_rule(), Ok(()));
        assert_eq!(
            base.clone().with_width_px(f32::NAN).validate_rule(),
            Err(crate::RuleKind::EdgeSize)
        );
        assert_eq!(
            base.clone().with_bend(1.5).validate_rule(),
            Err(crate::RuleKind::EdgeBend)
        );
        assert_eq!(
            base.clone()
                .with_width_map(Some(PointSizeMap::new("w", 1.0, 1.0, 1.0, 4.0)))
                .validate_rule(),
            Err(crate::RuleKind::EdgeWidthMap)
        );
    }

    #[test]
    fn edge_columns_list_colour_then_width() {
        let series = EdgeSeries::new("nodes", Color::BLACK, 1.0)
            .with_width_map(Some(PointSizeMap::new("w", 0.0, 1.0, 1.0, 4.0)))
            .with_color_map(Some(PointColorMap::new("c")));
        assert_eq!(series.edge_columns().collect::<Vec<_>>(), ["c", "w"]);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn defaults_are_omitted_from_json() {
        let series = EdgeSeries::new("nodes", Color::BLACK, 1.0);
        let json = serde_json::to_value(&series).unwrap();
        let keys: Vec<_> = json.as_object().unwrap().keys().cloned().collect();
        assert!(!keys.contains(&"head".to_string()));
        assert!(!keys.contains(&"bend".to_string()));
        let back: EdgeSeries = serde_json::from_value(json).unwrap();
        assert_eq!(back, series);
        let arrow = series.with_head(EdgeHead::Bar).with_bend(0.2);
        let back: EdgeSeries =
            serde_json::from_value(serde_json::to_value(&arrow).unwrap()).unwrap();
        assert_eq!(back, arrow);
    }
}

//! Trees and dendrograms: [`DataRenderType::Tree`] (#646).
//!
//! A tree series draws the edges of a rooted tree (or a forest) whose
//! topology the host uploads as a tree column (`Renderer::upsert_tree`):
//! one row per node, in pre-order, each naming its parent's row. It reads
//!
//! - the tree column, named in the series' leaf-axis column slot
//!   (`y_column` when [`TreeSeries::depth_axis`] is [`TreeAxis::X`],
//!   `x_column` when it is [`TreeAxis::Y`]), as a box plot names its record;
//! - the distance column, in the depth-axis slot: one value per node, its
//!   distance from the root (a phylogram, `ape::node.depth.edgelength`) or
//!   its height (a dendrogram's merge height, leaves 0). With
//!   [`TreeDepth::Topology`] the slot may be empty and the depth is the
//!   node's edge count from its root (a cladogram).
//!
//! The host computes every value the reader reads as data: the topology,
//! the distances or heights, the leaf order (the input order) and the
//! clustering itself. The renderer lays the tree out as a projection
//! (decided on #646): leaf `r` of the input, in pre-order, sits in slot
//! `r` of the leaf axis; an internal node sits at the midpoint of its
//! first and last child; the elbow or slanted edges, the aligned tips, the
//! collapsed wedges and the circular form on a polar chart are drawn from
//! those positions on every draw. Nothing is reordered (no ladderizing),
//! so a heatmap beside the tree with its rows in the same order stays
//! aligned with the leaves.
//!
//! [`DataRenderType::Tree`]: crate::data_config::DataRenderType::Tree

use crate::Color;
use crate::config::Config;
use crate::data::ColumnId;
use crate::data_config::{DataLineStyleConfig, DataRenderType, LineInterpolation, SeriesConfig};
use crate::line::LineStylePreset;

/// The edges of a tree. See the [module documentation](self).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct TreeSeries {
    /// The edges' stroke: colour and width. Solid and linear, without a
    /// fill.
    pub line: DataLineStyleConfig,
    /// How an edge joins a node to its parent. `Elbow` (omitted from JSON)
    /// by default.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "TreeShape::is_elbow")
    )]
    pub shape: TreeShape,
    /// What places a node along the depth axis. `Distance` (omitted from
    /// JSON) by default.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "TreeDepth::is_distance")
    )]
    pub depth: TreeDepth,
    /// Which axis the depth runs along; the leaves sit along the other.
    /// `X` (omitted from JSON) by default. Inverting that axis puts the
    /// root on the other side.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "TreeAxis::is_x")
    )]
    pub depth_axis: TreeAxis,
    /// Draw every leaf at the depth of the farthest one, its own edge
    /// continued in the same stroke (to the distance column's maximum, or
    /// the deepest edge count). `false` (omitted from JSON) by default.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "crate::annotation::is_false")
    )]
    pub align_tips: bool,
    /// Dots on the nodes, or none (omitted from JSON).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub nodes: Option<TreeNodes>,
    /// Rows of collapsed nodes: each draws a wedge over its own leaf span
    /// out to its clade's farthest node, and its descendants are not
    /// drawn. Positions do not move. `None` (omitted from JSON) collapses
    /// nothing; a row past the tree is refused. Any number of rows.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub collapsed: Option<std::sync::Arc<[u32]>>,
    /// The collapsed wedges' fill. `None` (omitted from JSON) fills them
    /// with the line colour at [`DataLineStyleConfig::DEFAULT_FILL_ALPHA`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub wedge_color: Option<Color>,
    /// Colours by node (#664): each node's edge (from its parent), its dot
    /// and its collapsed wedge take the colour its row of an index column
    /// picks from a table, as the host codes its clades. `None` (omitted
    /// from JSON) draws every node in the line colour.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub node_colors: Option<TreeColors>,
    /// Leaders to the tip names (#664): each leaf's extension to the
    /// deepest tip, the piece [`Self::align_tips`] draws, drawn in this
    /// line's colour, width and dash instead of the edges' (with or
    /// without `align_tips`). The names themselves are the leaf
    /// categories on the axis opposite the root, moved to the deepest tip
    /// with that axis' `cross_at` and `label_place`. `None` (omitted from
    /// JSON) draws no leaders.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub tip_leaders: Option<DataLineStyleConfig>,
}

/// Colours by node for a tree series ([`TreeSeries::node_colors`], #664).
///
/// Row `v` of `column` is node `v`'s index into `table`. The host computes
/// the codes (a clade's nodes share one, by its own walk of the tree); the
/// renderer only looks each one up. A row that is not a whole number in
/// `0..table.len()`, and a node past the column's rows, keeps the series'
/// own colours.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct TreeColors {
    /// The colours, at least one. Shared storage; any number (rule 10).
    pub table: std::sync::Arc<[Color]>,
    /// The index column, one row per node in the tree column's order.
    pub column: ColumnId,
}

impl TreeColors {
    /// Node `v` coloured by `table[column[v]]`.
    pub fn new(table: impl Into<std::sync::Arc<[Color]>>, column: impl Into<ColumnId>) -> Self {
        Self {
            table: table.into(),
            column: column.into(),
        }
    }

    /// Sets [`Self::table`], for chained construction.
    pub fn with_table(mut self, table: impl Into<std::sync::Arc<[Color]>>) -> Self {
        self.table = table.into();
        self
    }

    /// Sets [`Self::column`], for chained construction.
    pub fn with_column(mut self, column: impl Into<ColumnId>) -> Self {
        self.column = column.into();
        self
    }
}

impl TreeSeries {
    /// Edges drawn with `line`: elbows by distance along x, no dots, nothing
    /// collapsed.
    pub fn new(line: DataLineStyleConfig) -> Self {
        Self {
            line,
            shape: TreeShape::Elbow,
            depth: TreeDepth::Distance,
            depth_axis: TreeAxis::X,
            align_tips: false,
            nodes: None,
            collapsed: None,
            wedge_color: None,
            node_colors: None,
            tip_leaders: None,
        }
    }

    /// Sets [`Self::line`], for chained construction.
    pub fn with_line(mut self, line: DataLineStyleConfig) -> Self {
        self.line = line;
        self
    }

    /// Sets [`Self::shape`], for chained construction.
    pub fn with_shape(mut self, shape: TreeShape) -> Self {
        self.shape = shape;
        self
    }

    /// Sets [`Self::depth`], for chained construction.
    pub fn with_depth(mut self, depth: TreeDepth) -> Self {
        self.depth = depth;
        self
    }

    /// Sets [`Self::depth_axis`], for chained construction.
    pub fn with_depth_axis(mut self, depth_axis: TreeAxis) -> Self {
        self.depth_axis = depth_axis;
        self
    }

    /// Sets [`Self::align_tips`], for chained construction.
    pub fn with_align_tips(mut self, align_tips: bool) -> Self {
        self.align_tips = align_tips;
        self
    }

    /// Sets [`Self::nodes`], for chained construction.
    pub fn with_nodes(mut self, nodes: Option<TreeNodes>) -> Self {
        self.nodes = nodes;
        self
    }

    /// Sets [`Self::collapsed`], for chained construction.
    pub fn with_collapsed(mut self, collapsed: Option<std::sync::Arc<[u32]>>) -> Self {
        self.collapsed = collapsed;
        self
    }

    /// Sets [`Self::wedge_color`], for chained construction.
    pub fn with_wedge_color(mut self, wedge_color: Option<Color>) -> Self {
        self.wedge_color = wedge_color;
        self
    }

    /// Sets [`Self::node_colors`], for chained construction.
    pub fn with_node_colors(mut self, node_colors: Option<TreeColors>) -> Self {
        self.node_colors = node_colors;
        self
    }

    /// Sets [`Self::tip_leaders`], for chained construction.
    pub fn with_tip_leaders(mut self, tip_leaders: Option<DataLineStyleConfig>) -> Self {
        self.tip_leaders = tip_leaders;
        self
    }

    /// The wedge fill: [`Self::wedge_color`], or the line colour with its
    /// alpha multiplied by [`DataLineStyleConfig::DEFAULT_FILL_ALPHA`].
    pub fn effective_wedge_color(&self) -> Color {
        self.wedge_color.unwrap_or_else(|| {
            let c = self.line.line_color;
            Color::new(c.r, c.g, c.b, c.a * DataLineStyleConfig::DEFAULT_FILL_ALPHA)
        })
    }

    /// The tree column of `series`: its leaf-axis column slot.
    pub fn tree_column<'a>(&self, series: &'a SeriesConfig) -> &'a ColumnId {
        match self.depth_axis {
            TreeAxis::X => &series.y_column,
            TreeAxis::Y => &series.x_column,
        }
    }

    /// The distance column of `series`: its depth-axis column slot, `None`
    /// when it is empty (a cladogram).
    pub fn distance_column<'a>(&self, series: &'a SeriesConfig) -> Option<&'a ColumnId> {
        let column = match self.depth_axis {
            TreeAxis::X => &series.x_column,
            TreeAxis::Y => &series.y_column,
        };
        (!column.is_empty()).then_some(column)
    }
}

/// How an edge joins a node to its parent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum TreeShape {
    /// Along the leaf axis at the parent's depth, then along the depth
    /// axis to the node: the rectangular tree and the dendrogram. On a
    /// polar chart the first leg is an arc around the centre.
    #[default]
    Elbow,
    /// Straight from the parent to the node.
    Slanted,
}

impl TreeShape {
    #[cfg(feature = "serde")]
    fn is_elbow(&self) -> bool {
        *self == Self::Elbow
    }
}

/// What places a node along the depth axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum TreeDepth {
    /// The distance column's value: a distance from the root or a height.
    #[default]
    Distance,
    /// The node's edge count from its root (a cladogram); the distance
    /// column, if named, is still read by the hover.
    Topology,
}

impl TreeDepth {
    #[cfg(feature = "serde")]
    fn is_distance(&self) -> bool {
        *self == Self::Distance
    }
}

/// The axis the depth runs along.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum TreeAxis {
    /// Depth along `bottom_x`, leaves along `left_y`. On a polar chart the
    /// depth must run along the radius, [`Self::Y`].
    #[default]
    X,
    /// Depth along `left_y`, leaves along `bottom_x`: a dendrogram standing
    /// on its leaves, or a circular tree on a polar chart.
    Y,
}

impl TreeAxis {
    #[cfg(feature = "serde")]
    fn is_x(&self) -> bool {
        *self == Self::X
    }
}

/// Dots on a tree's nodes.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct TreeNodes {
    /// Which nodes carry a dot.
    pub on: TreeNodeSet,
    /// The dot's radius in logical pixels.
    pub radius_px: f32,
    /// The dot's colour. `None` (omitted from JSON) is the line colour.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub color: Option<Color>,
}

impl TreeNodes {
    /// Dots of `radius_px` on the nodes of `on`, in the line colour.
    pub fn new(on: TreeNodeSet, radius_px: f32) -> Self {
        Self {
            on,
            radius_px,
            color: None,
        }
    }

    /// Sets [`Self::on`], for chained construction.
    pub fn with_on(mut self, on: TreeNodeSet) -> Self {
        self.on = on;
        self
    }

    /// Sets [`Self::radius_px`], for chained construction.
    pub fn with_radius_px(mut self, radius_px: f32) -> Self {
        self.radius_px = radius_px;
        self
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Option<Color>) -> Self {
        self.color = color;
        self
    }
}

/// The nodes that carry a dot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum TreeNodeSet {
    /// Every node.
    All,
    /// The leaves only.
    Leaves,
    /// The internal nodes only.
    Internal,
}

impl TreeSeries {
    /// A tree series' own rules:
    ///
    /// - it names its tree column, and its distance column unless its
    ///   depth is [`TreeDepth::Topology`];
    /// - its line is solid and linear, without a fill, with a finite,
    ///   non-negative width;
    /// - a dot radius is finite and non-negative;
    /// - its collapsed rows are strictly ascending (the renderer checks
    ///   that each names a node);
    /// - its node colours name their column and have at least one colour;
    /// - its tip leaders are linear, without a fill, with a finite,
    ///   non-negative width (they may be dashed).
    pub fn validate(&self, series: &SeriesConfig) -> Result<(), crate::ConfigError> {
        self.validate_rule(series)
            .map_err(|kind| crate::ConfigError::chart("render_type", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self, series: &SeriesConfig) -> Result<(), crate::RuleKind> {
        if self.tree_column(series).is_empty() {
            return Err(crate::RuleKind::TreeColumn);
        }
        if self.depth == TreeDepth::Distance && self.distance_column(series).is_none() {
            return Err(crate::RuleKind::TreeDistanceColumn);
        }
        if self.line.interpolation != LineInterpolation::Linear {
            return Err(crate::RuleKind::TreeStepLine);
        }
        if self.line.fill.is_some() {
            return Err(crate::RuleKind::TreeLineFill);
        }
        if self.line.line_style != LineStylePreset::Solid {
            return Err(crate::RuleKind::TreeDashed);
        }
        if !(self.line.line_width.is_finite() && self.line.line_width >= 0.0) {
            return Err(crate::RuleKind::TreeLineWidth);
        }
        if let Some(nodes) = &self.nodes
            && !(nodes.radius_px.is_finite() && nodes.radius_px >= 0.0)
        {
            return Err(crate::RuleKind::TreeNodeRadius);
        }
        if let Some(rows) = &self.collapsed
            && rows.windows(2).any(|pair| pair[0] >= pair[1])
        {
            return Err(crate::RuleKind::TreeCollapsedOrder);
        }
        if let Some(colors) = &self.node_colors {
            if colors.column.is_empty() {
                return Err(crate::RuleKind::TreeColorColumn);
            }
            if colors.table.is_empty() {
                return Err(crate::RuleKind::TreeColorTable);
            }
        }
        if let Some(leaders) = &self.tip_leaders
            && (leaders.interpolation != LineInterpolation::Linear
                || leaders.fill.is_some()
                || !(leaders.line_width.is_finite() && leaders.line_width >= 0.0))
        {
            return Err(crate::RuleKind::TreeLeaderLine);
        }
        Ok(())
    }
}

impl Config {
    /// The chart rules of tree series (#646): each series' own rules
    /// ([`TreeSeries::validate`]), a flat or polar chart (no 3D, ternary or
    /// parallel coordinates), linear depth and leaf axes without breaks or
    /// genomic tables, and on a polar chart the depth along the radius.
    pub(crate) fn validate_tree_series(
        &self,
        series: &[SeriesConfig],
    ) -> Result<(), crate::RuleKind> {
        for item in series {
            let DataRenderType::Tree(tree) = &item.render_type else {
                continue;
            };
            tree.validate_rule(item)?;
            let chart = self.series_chart(&item.series_id);
            if chart.view_3d().is_some() || chart.ternary().is_some() || chart.parallel().is_some()
            {
                return Err(crate::RuleKind::TreeCoordinates);
            }
            if chart.polar().is_some() && tree.depth_axis != TreeAxis::Y {
                return Err(crate::RuleKind::TreePolarDepthAxis);
            }
            for axis in [&chart.bottom_x, &chart.left_y] {
                if axis.scale != crate::config::AxisScale::Linear {
                    return Err(crate::RuleKind::TreeAxisScale);
                }
                if axis.breaks.is_some() {
                    return Err(crate::RuleKind::TreeAxisBreaks);
                }
                if axis.genomic.is_some() {
                    return Err(crate::RuleKind::TreeGenomicAxis);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AxisScale;

    fn line() -> DataLineStyleConfig {
        DataLineStyleConfig {
            line_style: LineStylePreset::Solid,
            line_color: Color::BLACK,
            line_width: 1.5,
            fill: None,
            fill_color: None,
            fill_pattern: None,
            interpolation: LineInterpolation::Linear,
        }
    }

    fn series(tree: TreeSeries) -> SeriesConfig {
        let (x, y) = match tree.depth_axis {
            TreeAxis::X => ("distance", "tree"),
            TreeAxis::Y => ("tree", "distance"),
        };
        SeriesConfig {
            series_id: "tree".into(),
            source_id: None,
            label: None,
            x_column: x.into(),
            y_column: y.into(),
            z_column: None,
            x_segment_column: None,
            y_segment_column: None,
            highlight_rows: None,
            draw_order: None,
            pixel_offset: [0.0, 0.0],
            render_type: DataRenderType::Tree(tree),
        }
    }

    #[test]
    fn columns_follow_the_depth_axis() {
        for axis in [TreeAxis::X, TreeAxis::Y] {
            let item = series(TreeSeries::new(line()).with_depth_axis(axis));
            let tree = item.render_type.tree().unwrap();
            assert_eq!(tree.tree_column(&item), "tree");
            assert_eq!(
                tree.distance_column(&item).map(String::as_str),
                Some("distance")
            );
            let mut plain = Vec::new();
            item.visit_columns(&mut |c| plain.push(c));
            assert_eq!(plain, ["distance"]);
            let mut composite = Vec::new();
            item.visit_composite_columns(&mut |c| composite.push(c));
            assert_eq!(composite, ["tree"]);
        }
    }

    #[test]
    fn a_cladogram_may_name_no_distance_column() {
        let mut item = series(TreeSeries::new(line()).with_depth(TreeDepth::Topology));
        item.x_column.clear();
        let config = crate::defaults::config();
        assert_eq!(config.validate_series(std::slice::from_ref(&item)), Ok(()));
        let mut plain = Vec::new();
        item.visit_columns(&mut |c| plain.push(c));
        assert!(plain.is_empty());
        let DataRenderType::Tree(tree) = &mut item.render_type else {
            unreachable!()
        };
        tree.depth = TreeDepth::Distance;
        assert_eq!(
            config.validate_series(&[item]).unwrap_err().kind,
            crate::RuleKind::TreeDistanceColumn
        );
    }

    #[test]
    fn series_rules() {
        let config = crate::defaults::config();
        let check = |tree: TreeSeries| {
            config
                .validate_series(&[series(tree)])
                .map_err(|error| error.kind)
        };
        assert_eq!(check(TreeSeries::new(line())), Ok(()));
        let mut stepped = line();
        stepped.interpolation = LineInterpolation::StepPre;
        assert_eq!(
            check(TreeSeries::new(stepped)),
            Err(crate::RuleKind::TreeStepLine)
        );
        let mut dashed = line();
        dashed.line_style = LineStylePreset::Dash;
        assert_eq!(
            check(TreeSeries::new(dashed)),
            Err(crate::RuleKind::TreeDashed)
        );
        let mut wide = line();
        wide.line_width = f32::NAN;
        assert_eq!(
            check(TreeSeries::new(wide)),
            Err(crate::RuleKind::TreeLineWidth)
        );
        assert_eq!(
            check(TreeSeries::new(line()).with_nodes(Some(TreeNodes::new(TreeNodeSet::All, -1.0)))),
            Err(crate::RuleKind::TreeNodeRadius)
        );
        assert_eq!(
            check(
                TreeSeries::new(line())
                    .with_node_colors(Some(TreeColors::new(vec![Color::WHITE], "")))
            ),
            Err(crate::RuleKind::TreeColorColumn)
        );
        assert_eq!(
            check(
                TreeSeries::new(line())
                    .with_node_colors(Some(TreeColors::new(Vec::<Color>::new(), "clade")))
            ),
            Err(crate::RuleKind::TreeColorTable)
        );
        let mut dashed_leaders = line();
        dashed_leaders.line_style = LineStylePreset::Dot;
        assert_eq!(
            check(TreeSeries::new(line()).with_tip_leaders(Some(dashed_leaders))),
            Ok(())
        );
        let mut stepped_leaders = line();
        stepped_leaders.interpolation = LineInterpolation::StepPost;
        assert_eq!(
            check(TreeSeries::new(line()).with_tip_leaders(Some(stepped_leaders))),
            Err(crate::RuleKind::TreeLeaderLine)
        );
        let mut wide_leaders = line();
        wide_leaders.line_width = -1.0;
        assert_eq!(
            check(TreeSeries::new(line()).with_tip_leaders(Some(wide_leaders))),
            Err(crate::RuleKind::TreeLeaderLine)
        );
        let colored = series(
            TreeSeries::new(line())
                .with_node_colors(Some(TreeColors::new(vec![Color::WHITE], "clade"))),
        );
        let mut visited = Vec::new();
        colored.visit_columns(&mut |id| visited.push(id.to_owned()));
        assert!(visited.iter().any(|id| id == "clade"), "{visited:?}");
        let mut unnamed = series(TreeSeries::new(line()));
        unnamed.y_column.clear();
        assert_eq!(
            config.validate_series(&[unnamed]).unwrap_err().kind,
            crate::RuleKind::TreeColumn
        );
    }

    #[test]
    fn chart_rules() {
        let mut log = crate::defaults::config();
        log.bottom_x.scale = AxisScale::Logarithmic;
        log.bottom_x.min = 1.0;
        assert_eq!(
            log.validate_series(&[series(TreeSeries::new(line()))])
                .unwrap_err()
                .kind,
            crate::RuleKind::TreeAxisScale
        );
        let mut polar = crate::defaults::config();
        polar.set_polar(Some(crate::polar::PolarOptions::new()));
        assert_eq!(
            polar
                .validate_series(&[series(TreeSeries::new(line()))])
                .unwrap_err()
                .kind,
            crate::RuleKind::TreePolarDepthAxis
        );
        assert_eq!(
            polar.validate_series(&[series(TreeSeries::new(line()).with_depth_axis(TreeAxis::Y))]),
            Ok(())
        );
    }

    #[test]
    fn the_wedge_defaults_to_the_line_colour_faded() {
        let tree = TreeSeries::new(line());
        let c = tree.effective_wedge_color();
        assert_eq!(c.a, DataLineStyleConfig::DEFAULT_FILL_ALPHA);
        assert_eq!(
            tree.with_wedge_color(Some(Color::WHITE))
                .effective_wedge_color(),
            Color::WHITE
        );
    }

    #[cfg(feature = "serde")]
    #[test]
    fn defaults_stay_out_of_json_and_round_trip() {
        let plain = series(TreeSeries::new(line()));
        let json = serde_json::to_string(&plain.render_type).unwrap();
        assert!(!json.contains("shape"), "{json}");
        assert!(!json.contains("depth"), "{json}");
        assert!(!json.contains("align_tips"), "{json}");
        assert!(!json.contains("collapsed"), "{json}");
        assert!(!json.contains("node_colors"), "{json}");
        assert!(!json.contains("tip_leaders"), "{json}");
        let full = TreeSeries::new(line())
            .with_shape(TreeShape::Slanted)
            .with_depth(TreeDepth::Topology)
            .with_depth_axis(TreeAxis::Y)
            .with_align_tips(true)
            .with_nodes(Some(
                TreeNodes::new(TreeNodeSet::Leaves, 3.0).with_color(Some(Color::WHITE)),
            ))
            .with_collapsed(Some(vec![1, 4].into()))
            .with_wedge_color(Some(Color::BLACK))
            .with_node_colors(Some(TreeColors::new(
                vec![Color::WHITE, Color::BLACK],
                "clade",
            )))
            .with_tip_leaders(Some(line().with_line_style(LineStylePreset::Dot)));
        let item = series(full);
        let json = serde_json::to_string(&item).unwrap();
        let back: SeriesConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back, item);
        assert_eq!(serde_json::to_string(&back).unwrap(), json);
    }
}

//! Ribbons and arcs between intervals: [`DataRenderType::Ribbon`] (#649).
//!
//! A ribbon series joins two ends per row: a *source* and a *target*, each
//! an interval (or a point) along one axis of the chart, at a *lane* on the
//! other. It draws each link as a filled band between the two intervals
//! ([`RibbonMode::Band`]: Circos links, synteny blocks, chord and Sankey
//! flows) or as a stroke between their midpoints ([`RibbonMode::Stroke`]:
//! splice junction arcs in a sashimi plot, arc diagrams).
//!
//! The host gives every value the reader reads as data, one link per row of
//! ordinary columns ([`RibbonEnd`]): the interval bounds, on a genomic axis
//! the segment each end lies in, the lanes when they are not fixed, and an
//! optional weight and colour or size value. An interval given with its
//! start past its end (a minus-strand block, an inversion) draws twisted:
//! the renderer pairs the ends exactly as given and never decides an
//! orientation.
//!
//! The renderer computes appearance only: where each end sits through its
//! axis, the curve between the ends in pixels, its tessellation,
//! antialiasing, dashes, and the colour and stroke width mapped from the
//! given values, on every draw and never stored. It computes no totals, no
//! ordering and no layout.
//!
//! [`DataRenderType::Ribbon`]: crate::data_config::DataRenderType::Ribbon

use crate::color::Color;
use crate::config::Config;
use crate::data::ColumnId;
use crate::data_config::{DataRenderType, PointColorMap, PointSizeMap, SeriesConfig};
use crate::line::LineStylePreset;

/// The widest ribbon stroke or outline, in logical pixels.
pub const MAX_RIBBON_STROKE_WIDTH: f32 = 64.0;

/// Links between pairs of intervals, drawn as bands or strokes. See the
/// [module documentation](self).
///
/// The series reads only the columns named here: its `SeriesConfig`
/// `x_column` and `y_column` stay empty.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct RibbonSeries {
    /// Where each link starts.
    pub source: RibbonEnd,
    /// Where each link ends.
    pub target: RibbonEnd,
    /// The axis the intervals run along: `X` (the default, omitted from
    /// JSON) places them on the x axis at a y lane, `Y` on the y axis at an
    /// x lane. On a polar chart the intervals run along the angle axis
    /// (`X`) at a radius lane.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "RibbonAxis::is_default")
    )]
    pub along: RibbonAxis,
    /// A filled band between the intervals, or a stroke between their
    /// midpoints.
    pub mode: RibbonMode,
    /// The band's fill or the stroke's colour, alpha included; channels in
    /// `0..=1`.
    pub color: Color,
    /// The stroke width in logical pixels, `0..=`[`MAX_RIBBON_STROKE_WIDTH`],
    /// in [`RibbonMode::Stroke`]; unused by a band.
    #[cfg_attr(feature = "serde", serde(default = "default_width"))]
    pub width: f32,
    /// The stroke's dash pattern in [`RibbonMode::Stroke`], `Solid` by
    /// default (omitted from JSON). The phase restarts at each link.
    #[cfg_attr(
        feature = "serde",
        serde(default = "solid", skip_serializing_if = "is_solid")
    )]
    pub line_style: LineStylePreset,
    /// An outline around each band, or none (omitted from JSON).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub outline: Option<RibbonOutline>,
    /// How far the curve bends, `0..=1`; `None` (omitted from JSON) takes
    /// the chart's default, [`Self::DEFAULT_CURVATURE`] on rectangular axes
    /// and [`Self::DEFAULT_POLAR_CURVATURE`] on polar ones.
    ///
    /// - Ends on different lanes of a rectangular chart: each control point
    ///   sits this fraction of the lane gap away from its end.
    /// - Ends on the same lane: an arc whose control points stand this
    ///   fraction of the span's pixel length off the lane, toward
    ///   [`Self::arc_side`].
    /// - A polar chart: each control point sits this fraction of the way
    ///   from its end to the centre (1 passes through the centre).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub curvature: Option<f32>,
    /// Which way an arc between ends on one lane bulges: `Positive` (the
    /// default, omitted from JSON) toward larger lane values.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "ArcSide::is_default")
    )]
    pub arc_side: ArcSide,
    /// The link's value, reported on hover; none (omitted from JSON) by
    /// default. The colour and size maps may name the same column: the
    /// pool holds it once.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub weight: Option<ColumnId>,
    /// Colours each link from a value column through `Config.colorbar`,
    /// in place of [`Self::color`]; none (omitted from JSON) by default.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub color_map: Option<PointColorMap>,
    /// Sets each stroke's width from a value column in
    /// [`RibbonMode::Stroke`]: `min_px..max_px` are the stroke widths in
    /// logical pixels. None (omitted from JSON) by default.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub size_map: Option<PointSizeMap>,
    /// A flow layout (#678 Sankey, #677 chord): the renderer places the
    /// ends from a flow column ([`RibbonFlow`]) in place of
    /// [`Self::source`] and [`Self::target`], whose columns stay empty.
    /// None (omitted from JSON) by default.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub flow: Option<RibbonFlow>,
}

#[cfg(feature = "serde")]
fn default_width() -> f32 {
    RibbonSeries::DEFAULT_WIDTH
}

#[cfg(feature = "serde")]
fn solid() -> LineStylePreset {
    LineStylePreset::Solid
}

#[cfg(feature = "serde")]
fn is_solid(style: &LineStylePreset) -> bool {
    *style == LineStylePreset::Solid
}

impl RibbonSeries {
    /// The stroke width a new series takes, in logical pixels.
    pub const DEFAULT_WIDTH: f32 = 1.5;
    /// [`Self::curvature`] on rectangular axes when it is `None`.
    pub const DEFAULT_CURVATURE: f32 = 0.5;
    /// [`Self::curvature`] on polar axes when it is `None`: through the
    /// centre.
    pub const DEFAULT_POLAR_CURVATURE: f32 = 1.0;

    /// Links from `source` to `target` drawn in `mode` and `color`, along
    /// the x axis, with no outline, weight or value maps.
    pub fn new(source: RibbonEnd, target: RibbonEnd, mode: RibbonMode, color: Color) -> Self {
        Self {
            source,
            target,
            along: RibbonAxis::X,
            mode,
            color,
            width: Self::DEFAULT_WIDTH,
            line_style: LineStylePreset::Solid,
            outline: None,
            curvature: None,
            arc_side: ArcSide::Positive,
            weight: None,
            color_map: None,
            size_map: None,
            flow: None,
        }
    }

    /// The links of the flow column `column`, placed by the node series
    /// `nodes` (a series whose [`Self::flow`] is [`FlowPart::Nodes`] over
    /// the same column), as bands in `color`.
    pub fn flow_links(column: impl Into<ColumnId>, nodes: impl Into<String>, color: Color) -> Self {
        let mut series = Self::new(
            RibbonEnd::flow(),
            RibbonEnd::flow(),
            RibbonMode::Band,
            color,
        );
        series.flow = Some(RibbonFlow {
            column: column.into(),
            part: FlowPart::Links {
                nodes: nodes.into(),
                color: FlowColor::Series,
            },
        });
        series
    }

    /// The nodes of the flow column `column` laid out by `layout`: one bar
    /// (Sankey) or ring sector (chord) per node, in each node's colour.
    pub fn flow_nodes(
        column: impl Into<ColumnId>,
        nodes: impl Into<std::sync::Arc<[FlowNode]>>,
        layout: FlowLayout,
    ) -> Self {
        let mut series = Self::new(
            RibbonEnd::flow(),
            RibbonEnd::flow(),
            RibbonMode::Band,
            Color::BLACK,
        );
        series.curvature = Some(0.0);
        series.flow = Some(RibbonFlow {
            column: column.into(),
            part: FlowPart::Nodes {
                nodes: nodes.into(),
                layout,
                labels: crate::defaults::flow_node_labels(),
            },
        });
        series
    }

    /// Names a flow node series' nodes (#678): `names[k]` is drawn beside
    /// node `k`, where the labels' placement puts it (`Outside` unless
    /// changed). Nothing for a
    /// series that is not a flow node series.
    pub fn with_flow_names(mut self, names: Vec<String>) -> Self {
        if let Some(labels) = self.flow_labels_mut() {
            labels.text = names;
        }
        self
    }

    /// A flow node series' labels (its node names), or `None` for every
    /// other series.
    pub fn flow_labels(&self) -> Option<&crate::data_config::CategoryBarSeriesLabels> {
        match &self.flow.as_ref()?.part {
            FlowPart::Nodes { labels, .. } => Some(labels),
            FlowPart::Links { .. } => None,
        }
    }

    /// [`Self::flow_labels`], to edit.
    pub fn flow_labels_mut(&mut self) -> Option<&mut crate::data_config::CategoryBarSeriesLabels> {
        match &mut self.flow.as_mut()?.part {
            FlowPart::Nodes { labels, .. } => Some(labels),
            FlowPart::Links { .. } => None,
        }
    }

    /// Sets [`Self::flow`], for chained construction.
    pub fn with_flow(mut self, flow: Option<RibbonFlow>) -> Self {
        self.flow = flow;
        self
    }

    /// Sets [`Self::source`], for chained construction.
    pub fn with_source(mut self, source: RibbonEnd) -> Self {
        self.source = source;
        self
    }

    /// Sets [`Self::target`], for chained construction.
    pub fn with_target(mut self, target: RibbonEnd) -> Self {
        self.target = target;
        self
    }

    /// Sets [`Self::along`], for chained construction.
    pub fn with_along(mut self, along: RibbonAxis) -> Self {
        self.along = along;
        self
    }

    /// Sets [`Self::mode`], for chained construction.
    pub fn with_mode(mut self, mode: RibbonMode) -> Self {
        self.mode = mode;
        self
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::width`], for chained construction.
    pub fn with_width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Sets [`Self::line_style`], for chained construction.
    pub fn with_line_style(mut self, line_style: LineStylePreset) -> Self {
        self.line_style = line_style;
        self
    }

    /// Sets [`Self::outline`], for chained construction.
    pub fn with_outline(mut self, outline: Option<RibbonOutline>) -> Self {
        self.outline = outline;
        self
    }

    /// Sets [`Self::curvature`], for chained construction.
    pub fn with_curvature(mut self, curvature: Option<f32>) -> Self {
        self.curvature = curvature;
        self
    }

    /// Sets [`Self::arc_side`], for chained construction.
    pub fn with_arc_side(mut self, arc_side: ArcSide) -> Self {
        self.arc_side = arc_side;
        self
    }

    /// Sets [`Self::weight`], for chained construction.
    pub fn with_weight(mut self, weight: Option<ColumnId>) -> Self {
        self.weight = weight;
        self
    }

    /// Sets [`Self::color_map`], for chained construction.
    pub fn with_color_map(mut self, color_map: Option<PointColorMap>) -> Self {
        self.color_map = color_map;
        self
    }

    /// Sets [`Self::size_map`], for chained construction.
    pub fn with_size_map(mut self, size_map: Option<PointSizeMap>) -> Self {
        self.size_map = size_map;
        self
    }

    /// The curvature drawn: [`Self::curvature`] or the default of a polar
    /// (`polar`) or rectangular chart.
    pub fn effective_curvature(&self, polar: bool) -> f32 {
        self.curvature.unwrap_or(if polar {
            Self::DEFAULT_POLAR_CURVATURE
        } else {
            Self::DEFAULT_CURVATURE
        })
    }

    /// The two ends, source first.
    pub fn ends(&self) -> [&RibbonEnd; 2] {
        [&self.source, &self.target]
    }

    /// Every column the series reads, once per occurrence: each end's
    /// bounds, segment and lane columns, then the weight and the colour and
    /// size map columns.
    pub fn columns(&self) -> impl Iterator<Item = &ColumnId> {
        // A flow series reads its flow column, not its (empty) ends.
        let ends = match &self.flow {
            None => Some(self.ends()),
            Some(_) => None,
        };
        ends.into_iter()
            .flatten()
            .flat_map(RibbonEnd::columns)
            .chain(self.flow.as_ref().map(|flow| &flow.column))
            .chain(self.weight.as_ref())
            .chain(self.color_map.as_ref().map(|map| &map.column))
            .chain(self.size_map.as_ref().map(|map| &map.column))
    }

    /// A ribbon series' own rules:
    ///
    /// - each end names its start column, and a band both end columns;
    /// - the stroke width, the outline width and the curvature are finite
    ///   and in range, the outline colour's channels in `0..=1`, and a fixed
    ///   lane finite;
    /// - an outline is drawn by a band only, a size map by a stroke only,
    ///   and a size map's domain and pixels follow [`PointSizeMap`]'s rules;
    /// - the series' own segment columns are both given or both absent.
    pub fn validate(&self) -> Result<(), crate::ConfigError> {
        self.validate_rule()
            .map_err(|kind| crate::ConfigError::chart("render_type", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        if let Some(flow) = &self.flow {
            return self.validate_flow(flow);
        }
        if self.ends().iter().any(|end| end.start.is_empty()) {
            return Err(crate::RuleKind::RibbonStartColumns);
        }
        let named = |column: &Option<ColumnId>| column.as_deref().is_some_and(|c| !c.is_empty());
        if self.mode == RibbonMode::Band && !self.ends().iter().all(|end| named(&end.end)) {
            return Err(crate::RuleKind::RibbonBandEnds);
        }
        let in_range = |v: f32, max: f32| v.is_finite() && (0.0..=max).contains(&v);
        let lanes_finite = self.ends().iter().all(|end| match &end.lane {
            RibbonLane::Fixed(value) => value.is_finite(),
            RibbonLane::Column(column) => !column.is_empty(),
        });
        let outline_ok = self.outline.as_ref().is_none_or(|outline| {
            in_range(outline.width, MAX_RIBBON_STROKE_WIDTH) && color_ok(outline.color)
        });
        if !in_range(self.width, MAX_RIBBON_STROKE_WIDTH)
            || !self.curvature.is_none_or(|c| in_range(c, 1.0))
            || !lanes_finite
            || !outline_ok
            || !color_ok(self.color)
        {
            return Err(crate::RuleKind::RibbonStyle);
        }
        if self.outline.is_some() && self.mode != RibbonMode::Band {
            return Err(crate::RuleKind::RibbonOutlineStroke);
        }
        if let Some(map) = &self.size_map {
            if self.mode != RibbonMode::Stroke {
                return Err(crate::RuleKind::RibbonSizeMapBand);
            }
            map.validate_rule()?;
        }
        if self.source.segment.is_some() != self.target.segment.is_some() {
            return Err(crate::RuleKind::RibbonSegments);
        }
        Ok(())
    }
}

/// Whether every channel of `c` is finite and in `0..=1`.
fn color_ok(c: Color) -> bool {
    [c.r, c.g, c.b, c.a]
        .into_iter()
        .all(|v| v.is_finite() && (0.0..=1.0).contains(&v))
}

/// One end of every link: an interval along the series' axis
/// ([`RibbonSeries::along`]) at a lane across it.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct RibbonEnd {
    /// The interval's start, one value per link.
    pub start: ColumnId,
    /// The interval's end, one value per link. Required by a band; a stroke
    /// joins the interval's midpoint, or `start` when this is `None`
    /// (omitted from JSON).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub end: Option<ColumnId>,
    /// On a genomic axis (#645), the `[u32]` column naming the segment both
    /// bounds of this end lie in; `start` and `end` are positions in it.
    /// Required on a genomic axis and refused on any other; `None` (omitted
    /// from JSON) otherwise.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub segment: Option<ColumnId>,
    /// Where the end sits across the axis.
    pub lane: RibbonLane,
}

impl RibbonEnd {
    /// An end from `start` to `end` at `lane`, on no genomic axis.
    pub fn new(start: impl Into<ColumnId>, end: Option<ColumnId>, lane: RibbonLane) -> Self {
        Self {
            start: start.into(),
            end,
            segment: None,
            lane,
        }
    }

    /// Sets [`Self::start`], for chained construction.
    pub fn with_start(mut self, start: ColumnId) -> Self {
        self.start = start;
        self
    }

    /// Sets [`Self::end`], for chained construction.
    pub fn with_end(mut self, end: Option<ColumnId>) -> Self {
        self.end = end;
        self
    }

    /// The empty end of a flow series ([`RibbonSeries::flow`]): no
    /// columns, the flow places it.
    pub fn flow() -> Self {
        Self::new(String::new(), None, RibbonLane::Fixed(0.0))
    }

    /// Sets [`Self::segment`], for chained construction.
    pub fn with_segment(mut self, segment: Option<ColumnId>) -> Self {
        self.segment = segment;
        self
    }

    /// Sets [`Self::lane`], for chained construction.
    pub fn with_lane(mut self, lane: RibbonLane) -> Self {
        self.lane = lane;
        self
    }

    /// The columns this end reads: its start, end, segment and lane.
    pub fn columns(&self) -> impl Iterator<Item = &ColumnId> {
        std::iter::once(&self.start)
            .chain(self.end.as_ref())
            .chain(self.segment.as_ref())
            .chain(match &self.lane {
                RibbonLane::Column(column) => Some(column),
                RibbonLane::Fixed(_) => None,
            })
    }
}

/// Where an end sits across the axis its interval runs along: a y value
/// for intervals along x, an x value for intervals along y, a radius on a
/// polar chart.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum RibbonLane {
    /// One value for every link: a genome's row, a sashimi baseline, a
    /// ring's radius.
    Fixed(f64),
    /// One value per link, from a column.
    Column(ColumnId),
}

/// The axis a ribbon series' intervals run along.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum RibbonAxis {
    /// The x axis (the angle on a polar chart); lanes are y values.
    #[default]
    X,
    /// The y axis; lanes are x values. Not on a polar chart.
    Y,
}

impl RibbonAxis {
    #[cfg(feature = "serde")]
    fn is_default(&self) -> bool {
        *self == Self::X
    }
}

/// What a ribbon series draws for each link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum RibbonMode {
    /// A filled band from the source interval to the target interval.
    Band,
    /// A stroke from the source interval's midpoint to the target's.
    Stroke,
}

/// Which way an arc between two ends on one lane bulges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum ArcSide {
    /// Toward larger lane values (up for intervals along x on a y axis
    /// that is not inverted).
    #[default]
    Positive,
    /// Toward smaller lane values.
    Negative,
}

impl ArcSide {
    #[cfg(feature = "serde")]
    fn is_default(&self) -> bool {
        *self == Self::Positive
    }
}

/// An outline drawn around each band.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct RibbonOutline {
    /// The outline's colour; channels in `0..=1`.
    pub color: Color,
    /// Its width in logical pixels, `0..=`[`MAX_RIBBON_STROKE_WIDTH`].
    pub width: f32,
}

impl RibbonOutline {
    /// An outline `width` logical pixels wide in `color`.
    pub fn new(color: Color, width: f32) -> Self {
        Self { color, width }
    }
}

/// A ribbon series placed by a flow layout (#678 Sankey, #677 chord): its
/// flow column, registered with the renderer's `upsert_flow`, holds one
/// link per row (a source node, a target node and a weight). The renderer
/// sums the weights into each node's size and stacks each link inside its
/// nodes in row order (the layout the maintainer assigned to the renderer
/// on #678); the host gives every node and weight.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct RibbonFlow {
    /// The flow column's id.
    pub column: ColumnId,
    /// What this series draws of the flow.
    pub part: FlowPart,
}

impl RibbonFlow {
    /// The `part` of the flow column `column`.
    pub fn new(column: impl Into<ColumnId>, part: FlowPart) -> Self {
        Self {
            column: column.into(),
            part,
        }
    }
}

/// The part of a flow a ribbon series draws.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[non_exhaustive]
pub enum FlowPart {
    /// One band per link, between its nodes as the node series `nodes`
    /// places them.
    Links {
        /// The id of the chart's node series over the same flow column.
        nodes: String,
        /// Where each band takes its colour.
        color: FlowColor,
    },
    /// One bar (Sankey) or ring sector (chord) per node. The node list and
    /// the labels are the flow's only node SSOT: colours and Sankey stages,
    /// and the names.
    Nodes {
        /// Node `k` of the flow column, by index: at least as many as the
        /// column names.
        nodes: std::sync::Arc<[FlowNode]>,
        layout: FlowLayout,
        /// The node names, drawn as the series' value labels: `text` holds
        /// node `k`'s name at `k` (an empty string draws nothing),
        /// `placement` puts them beside the node (`Outside`, a Sankey bar's
        /// right side or past a chord sector's rim) or in it (`Inside`),
        /// and `offsets` holds where each was dragged to. Its value format
        /// fields are unread: the names are the host's.
        #[cfg_attr(
            feature = "serde",
            serde(default = "crate::defaults::flow_node_labels")
        )]
        labels: crate::data_config::CategoryBarSeriesLabels,
    },
}

/// Where a flow band takes its colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[non_exhaustive]
pub enum FlowColor {
    /// The series' [`RibbonSeries::color`].
    #[default]
    Series,
    /// Its source node's colour, at the series colour's alpha.
    Source,
    /// Its target node's colour, at the series colour's alpha.
    Target,
}

/// One node of a flow.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct FlowNode {
    /// Its fill; channels in `0..=1`.
    pub color: Color,
    /// Its column in a Sankey layout, from 0 at the left; unread by a
    /// chord layout. 0 (omitted from JSON) by default.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_zero"))]
    pub stage: u32,
}

#[cfg(feature = "serde")]
fn is_zero(v: &u32) -> bool {
    *v == 0
}

impl FlowNode {
    /// A node in `color`, in stage 0.
    pub fn new(color: Color) -> Self {
        Self { color, stage: 0 }
    }

    /// Sets [`Self::stage`], for chained construction.
    pub fn with_stage(mut self, stage: u32) -> Self {
        self.stage = stage;
        self
    }
}

/// How a flow's nodes are laid out.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[non_exhaustive]
pub enum FlowLayout {
    /// Stages left to right on a rectangular chart: stage `s` spans
    /// `x = s .. s + node_width`, its nodes stacked down `y` in node order,
    /// each as tall as the larger of its inflow and outflow. Links run from
    /// a node's right side to its target's left side.
    Sankey(SankeyLayout),
    /// Nodes as ring sectors around a polar chart, in node order from the
    /// angle axis' start, each as long as its inflow plus outflow; links
    /// run through the centre from the outflow part of the source's sector
    /// to the inflow part of the target's.
    Chord(ChordLayout),
}

/// A Sankey layout's look.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct SankeyLayout {
    /// A node bar's width in stages, in `(0, 1]`.
    pub node_width: f64,
    /// The space between two nodes of a stage, as a fraction of the
    /// largest stage's total, in `0..1`.
    pub gap_fraction: f64,
}

impl SankeyLayout {
    /// Bars a fifth of a stage wide, gaps of 5 % of the largest stage.
    pub fn new() -> Self {
        Self {
            node_width: 0.2,
            gap_fraction: 0.05,
        }
    }
}

impl Default for SankeyLayout {
    fn default() -> Self {
        Self::new()
    }
}

/// A chord layout's look.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct ChordLayout {
    /// The space between two node sectors, as a fraction of the turn
    /// shared equally among them, in `0..1`.
    pub gap_fraction: f64,
    /// The sectors' inner and outer radius, on the radius axis. Links end
    /// at the inner radius.
    pub inner: f64,
    pub outer: f64,
}

impl ChordLayout {
    /// Sectors from radius 90 to 100 with 10 % of the turn in gaps.
    pub fn new() -> Self {
        Self {
            gap_fraction: 0.1,
            inner: 90.0,
            outer: 100.0,
        }
    }
}

impl Default for ChordLayout {
    fn default() -> Self {
        Self::new()
    }
}

impl RibbonSeries {
    /// The rules of a flow series: a band with no column of its own (its
    /// ends empty, no weight, colour, size, segment or lane column), a
    /// named flow column and node series, and a layout in range.
    fn validate_flow(&self, flow: &RibbonFlow) -> Result<(), crate::RuleKind> {
        let fixed = |end: &RibbonEnd| {
            end.start.is_empty()
                && end.end.is_none()
                && end.segment.is_none()
                && matches!(end.lane, RibbonLane::Fixed(_))
        };
        if self.mode != RibbonMode::Band
            || !self.ends().into_iter().all(fixed)
            || self.weight.is_some()
            || self.color_map.is_some()
            || self.size_map.is_some()
        {
            return Err(crate::RuleKind::FlowParts);
        }
        if flow.column.is_empty() {
            return Err(crate::RuleKind::FlowColumn);
        }
        let in_range = |v: f32, max: f32| v.is_finite() && (0.0..=max).contains(&v);
        let outline_ok = self.outline.as_ref().is_none_or(|outline| {
            in_range(outline.width, MAX_RIBBON_STROKE_WIDTH) && color_ok(outline.color)
        });
        if !outline_ok || !color_ok(self.color) || !self.curvature.is_none_or(|c| in_range(c, 1.0))
        {
            return Err(crate::RuleKind::RibbonStyle);
        }
        match &flow.part {
            FlowPart::Links { nodes, .. } => {
                if nodes.is_empty() {
                    return Err(crate::RuleKind::FlowColumn);
                }
            }
            FlowPart::Nodes {
                nodes,
                layout,
                labels,
            } => {
                use crate::data_config::CategoryBarLabels;
                // Names: one line each, offsets one per name, beside or
                // inside a node, in the axis' label colour.
                if labels.text.iter().any(|text| {
                    !crate::data_config::single_line_within(
                        text,
                        crate::data_config::MAX_CATEGORY_BAR_LABEL_CHARS,
                    )
                }) || !matches!(
                    labels.placement,
                    CategoryBarLabels::None
                        | CategoryBarLabels::Inside
                        | CategoryBarLabels::Outside
                ) || labels.contrast_ink.is_some()
                {
                    return Err(crate::RuleKind::FlowLabels);
                }
                crate::data_config::validate_value_label_offsets(
                    &labels.offsets,
                    labels.text.len(),
                )?;
                let fraction = |v: f64| v.is_finite() && (0.0..1.0).contains(&v);
                let layout_ok = match layout {
                    FlowLayout::Sankey(sankey) => {
                        sankey.node_width.is_finite()
                            && sankey.node_width > 0.0
                            && sankey.node_width <= 1.0
                            && fraction(sankey.gap_fraction)
                    }
                    FlowLayout::Chord(chord) => {
                        fraction(chord.gap_fraction)
                            && chord.inner.is_finite()
                            && chord.outer.is_finite()
                            && chord.inner < chord.outer
                    }
                };
                if !layout_ok || !nodes.iter().all(|node| color_ok(node.color)) {
                    return Err(crate::RuleKind::FlowLayoutRange);
                }
            }
        }
        Ok(())
    }

    /// The flow node series' part: its nodes and layout, or `None` for a
    /// series that draws no flow nodes.
    pub fn flow_node_part(&self) -> Option<(&std::sync::Arc<[FlowNode]>, &FlowLayout)> {
        match &self.flow.as_ref()?.part {
            FlowPart::Nodes { nodes, layout, .. } => Some((nodes, layout)),
            FlowPart::Links { .. } => None,
        }
    }
}

impl DataRenderType {
    /// The fields of a ribbon series, or `None` for every other kind.
    pub fn ribbon(&self) -> Option<&RibbonSeries> {
        match self {
            DataRenderType::Ribbon(ribbon) => Some(ribbon),
            _ => None,
        }
    }

    /// The fields of a ribbon series to edit, or `None` for every other
    /// kind.
    pub fn ribbon_mut(&mut self) -> Option<&mut RibbonSeries> {
        match self {
            DataRenderType::Ribbon(ribbon) => Some(ribbon),
            _ => None,
        }
    }
}

impl Config {
    /// The chart rules of ribbon series (#649): each is valid on its own
    /// ([`RibbonSeries::validate`]), reads no `x_column` or `y_column`, and
    /// is drawn on a rectangular or polar chart, not on 3D, ternary or
    /// parallel axes, nor on an axis with breaks. On a polar chart its
    /// intervals run along the angle axis. A colour map needs
    /// `Config.colorbar`. Genomic axes are checked with the other genomic
    /// rules (`validate_series_on_genomic`).
    pub(crate) fn validate_ribbon_series(
        &self,
        series: &[SeriesConfig],
    ) -> Result<(), crate::RuleKind> {
        for item in series {
            let Some(ribbon) = item.render_type.ribbon() else {
                continue;
            };
            ribbon.validate_rule()?;
            if !item.x_column.is_empty() || !item.y_column.is_empty() {
                return Err(crate::RuleKind::RibbonColumns);
            }
            if let Some(flow) = &ribbon.flow {
                self.validate_flow_series(item, flow, series)?;
            }
            if self.view_3d().is_some() || self.ternary().is_some() || self.parallel().is_some() {
                return Err(crate::RuleKind::RibbonChartKind);
            }
            if self.polar().is_some() && ribbon.along == RibbonAxis::Y {
                return Err(crate::RuleKind::PolarRibbonAlongY);
            }
            if self
                .axes_of_series(item)
                .iter()
                .any(|axis| axis.breaks.is_some())
            {
                return Err(crate::RuleKind::RibbonAxisBreaks);
            }
            // The colour bar of the chart that draws it: a subplot's own
            // for a subplot's ribbon.
            if ribbon.color_map.is_some() && self.series_chart(&item.series_id).colorbar.is_none() {
                return Err(crate::RuleKind::RibbonColorbar);
            }
        }
        Ok(())
    }

    /// The chart rules of a flow series (#678, #677): a links series names
    /// a node series of the same chart over the same flow column; a chord
    /// layout is drawn on a polar chart, a Sankey layout on a rectangular
    /// one, and neither on a genomic axis.
    fn validate_flow_series(
        &self,
        item: &SeriesConfig,
        flow: &RibbonFlow,
        series: &[SeriesConfig],
    ) -> Result<(), crate::RuleKind> {
        let layout = match &flow.part {
            FlowPart::Nodes { layout, .. } => layout,
            FlowPart::Links { nodes, .. } => {
                let node_series = series
                    .iter()
                    .find(|other| other.series_id == *nodes)
                    .and_then(|other| other.render_type.ribbon())
                    .and_then(|ribbon| ribbon.flow.as_ref())
                    .filter(|other| other.column == flow.column);
                match node_series.map(|other| &other.part) {
                    Some(FlowPart::Nodes { layout, .. }) => layout,
                    _ => return Err(crate::RuleKind::FlowNodesSeries),
                }
            }
        };
        let polar = self.polar().is_some();
        let wanted_polar = matches!(layout, FlowLayout::Chord(_));
        let genomic = self.genomic_axes_of(item).iter().any(Option::is_some);
        if polar != wanted_polar || genomic {
            return Err(crate::RuleKind::FlowChartKind);
        }
        Ok(())
    }

    /// The x and y axis options that place `item`: the parent's `bottom_x`
    /// and `left_y`, or an overlay's own where it does not link them.
    pub(crate) fn axes_of_series(&self, item: &SeriesConfig) -> [&crate::config::AxisOptions; 2] {
        let overlay = self
            .overlays
            .iter()
            .find(|overlay| overlay.series.iter().any(|id| *id == item.series_id));
        match overlay {
            None => [&self.bottom_x, &self.left_y],
            Some(o) => [
                if o.link_x { &self.bottom_x } else { &o.x_axis },
                if o.link_y { &self.left_y } else { &o.y_axis },
            ],
        }
    }

    /// The genomic rules of a ribbon series (#645, #649): it carries its
    /// segment columns on its ends, not in `x_segment_column` or
    /// `y_segment_column`; the axis its intervals run along is genomic
    /// exactly when its ends name segment columns; and its lanes are not on
    /// a genomic axis.
    pub(crate) fn validate_ribbon_on_genomic(
        &self,
        item: &SeriesConfig,
        ribbon: &RibbonSeries,
    ) -> Result<(), (&'static str, crate::RuleKind)> {
        for (field, column) in [
            ("x_segment_column", &item.x_segment_column),
            ("y_segment_column", &item.y_segment_column),
        ] {
            if column.is_some() {
                return Err((field, crate::RuleKind::GenomicSegmentColumnUnused));
            }
        }
        let [x, y] = self.genomic_axes_of(item);
        let (along, across) = match ribbon.along {
            RibbonAxis::X => (x, y),
            RibbonAxis::Y => (y, x),
        };
        if across.is_some() {
            return Err(("render_type", crate::RuleKind::RibbonGenomicLane));
        }
        match (along.is_some(), ribbon.source.segment.is_some()) {
            (true, false) => Err(("render_type", crate::RuleKind::GenomicSegmentColumnMissing)),
            (false, true) => Err(("render_type", crate::RuleKind::GenomicSegmentColumnUnused)),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn end(prefix: &str) -> RibbonEnd {
        RibbonEnd::new(
            format!("{prefix}_start"),
            Some(format!("{prefix}_end")),
            RibbonLane::Fixed(if prefix == "s" { 0.0 } else { 1.0 }),
        )
    }

    fn band() -> RibbonSeries {
        RibbonSeries::new(end("s"), end("t"), RibbonMode::Band, Color::BLACK)
    }

    fn series(ribbon: RibbonSeries) -> SeriesConfig {
        SeriesConfig {
            series_id: "links".into(),
            source_id: None,
            label: None,
            x_column: String::new(),
            y_column: String::new(),
            z_column: None,
            x_segment_column: None,
            y_segment_column: None,
            highlight_rows: None,
            draw_order: None,
            pixel_offset: [0.0, 0.0],
            render_type: DataRenderType::Ribbon(ribbon),
        }
    }

    #[test]
    fn a_band_names_both_intervals_and_a_stroke_its_starts() {
        assert_eq!(band().validate_rule(), Ok(()));
        let mut unnamed = band();
        unnamed.target.start.clear();
        assert_eq!(
            unnamed.validate_rule(),
            Err(crate::RuleKind::RibbonStartColumns)
        );
        let mut open = band();
        open.source.end = None;
        assert_eq!(open.validate_rule(), Err(crate::RuleKind::RibbonBandEnds));
        // A stroke joins points: no end column needed.
        open.mode = RibbonMode::Stroke;
        assert_eq!(open.validate_rule(), Ok(()));
    }

    #[test]
    fn the_style_stays_in_range() {
        let checks: [fn(&mut RibbonSeries); 6] = [
            |r| r.width = -1.0,
            |r| r.width = MAX_RIBBON_STROKE_WIDTH + 1.0,
            |r| r.curvature = Some(1.5),
            |r| r.curvature = Some(f32::NAN),
            |r| r.source.lane = RibbonLane::Fixed(f64::INFINITY),
            |r| r.target.lane = RibbonLane::Column(String::new()),
        ];
        for check in checks {
            let mut ribbon = band();
            check(&mut ribbon);
            assert_eq!(ribbon.validate_rule(), Err(crate::RuleKind::RibbonStyle));
        }
        let mut outlined = band().with_outline(Some(RibbonOutline::new(Color::BLACK, 1.0)));
        assert_eq!(outlined.validate_rule(), Ok(()));
        outlined.mode = RibbonMode::Stroke;
        assert_eq!(
            outlined.validate_rule(),
            Err(crate::RuleKind::RibbonOutlineStroke)
        );
        let size = PointSizeMap::new("w", 0.0, 10.0, 1.0, 8.0);
        let sized = band().with_size_map(Some(size.clone()));
        assert_eq!(
            sized.validate_rule(),
            Err(crate::RuleKind::RibbonSizeMapBand)
        );
        let stroke = sized.with_mode(RibbonMode::Stroke);
        assert_eq!(stroke.validate_rule(), Ok(()));
        let empty = stroke.with_size_map(Some(size.with_domain_max(0.0)));
        assert_eq!(
            empty.validate_rule(),
            Err(crate::RuleKind::PointSizeMapDomain)
        );
        let mut one_sided = band();
        one_sided.source.segment = Some("seg".into());
        assert_eq!(
            one_sided.validate_rule(),
            Err(crate::RuleKind::RibbonSegments)
        );
    }

    #[test]
    fn the_chart_rules_place_ribbons_on_rectangular_and_polar_charts() {
        let config = crate::defaults::config();
        let item = series(band());
        let one = std::slice::from_ref(&item);
        assert_eq!(config.validate_ribbon_series(one), Ok(()));
        assert_eq!(config.validate_series(one), Ok(()));

        let mut named = item.clone();
        named.x_column = "x".into();
        assert_eq!(
            config.validate_ribbon_series(&[named]),
            Err(crate::RuleKind::RibbonColumns)
        );
        let mut polar = config.clone();
        polar.set_polar(Some(crate::defaults::polar_options()));
        assert_eq!(polar.validate_ribbon_series(one), Ok(()));
        assert_eq!(polar.validate_series(one), Ok(()));
        let along_y = series(band().with_along(RibbonAxis::Y));
        assert_eq!(
            polar.validate_ribbon_series(&[along_y.clone()]),
            Err(crate::RuleKind::PolarRibbonAlongY)
        );
        assert_eq!(config.validate_ribbon_series(&[along_y]), Ok(()));
        let mut ternary = config.clone();
        ternary.set_ternary(Some(crate::defaults::ternary_options()));
        assert_eq!(
            ternary.validate_ribbon_series(one),
            Err(crate::RuleKind::RibbonChartKind)
        );
        let mut parallel = config.clone();
        parallel.set_parallel(Some(crate::defaults::parallel_options()));
        assert_eq!(
            parallel.validate_ribbon_series(one),
            Err(crate::RuleKind::RibbonChartKind)
        );
        let mut broken = config.clone();
        broken.bottom_x.breaks = Some(crate::defaults::axis_breaks());
        assert_eq!(
            broken.validate_ribbon_series(one),
            Err(crate::RuleKind::RibbonAxisBreaks)
        );
        let mapped = series(band().with_color_map(Some(PointColorMap::new("w"))));
        let mut no_bar = config.clone();
        no_bar.colorbar = None;
        assert_eq!(
            no_bar.validate_ribbon_series(std::slice::from_ref(&mapped)),
            Err(crate::RuleKind::RibbonColorbar)
        );
        // A subplot's ribbon reads its subplot's colour bar, not the
        // parent's (#666).
        let mut ring = config.clone();
        ring.colorbar = Some(crate::defaults::host_color_bar_options());
        let mut parent = no_bar.clone();
        parent
            .subplots
            .push(crate::layer::Subplot::new(ring, &["links"]));
        assert_eq!(
            parent.validate_ribbon_series(std::slice::from_ref(&mapped)),
            Ok(())
        );
        parent.subplots[0].config.colorbar = None;
        assert_eq!(
            parent.validate_ribbon_series(&[mapped]),
            Err(crate::RuleKind::RibbonColorbar)
        );
    }

    #[test]
    fn a_genomic_axis_takes_the_segment_columns_of_the_ends() {
        use crate::genomic::{GenomicAxis, GenomicSegment};
        let mut config = crate::defaults::config();
        config.bottom_x.genomic = Some(GenomicAxis::new(vec![
            GenomicSegment::new("chr1", 1000.0),
            GenomicSegment::new("chr2", 500.0),
        ]));
        let plain = series(band());
        assert_eq!(
            config.validate_series_on_genomic(&plain),
            Err(("render_type", crate::RuleKind::GenomicSegmentColumnMissing))
        );
        let mut genomic = band();
        genomic.source.segment = Some("s_seg".into());
        genomic.target.segment = Some("t_seg".into());
        let item = series(genomic.clone());
        assert_eq!(config.validate_series_on_genomic(&item), Ok(()));
        let mut series_level = item.clone();
        series_level.x_segment_column = Some("s_seg".into());
        assert_eq!(
            config.validate_series_on_genomic(&series_level),
            Err((
                "x_segment_column",
                crate::RuleKind::GenomicSegmentColumnUnused
            ))
        );
        let across = series(genomic.clone().with_along(RibbonAxis::Y));
        assert_eq!(
            config.validate_series_on_genomic(&across),
            Err(("render_type", crate::RuleKind::RibbonGenomicLane))
        );
        let linear = crate::defaults::config();
        assert_eq!(
            linear.validate_series_on_genomic(&item),
            Err(("render_type", crate::RuleKind::GenomicSegmentColumnUnused))
        );
        let mut visited = Vec::new();
        item.visit_columns(&mut |c| visited.push(c.to_string()));
        assert_eq!(
            visited,
            ["s_start", "s_end", "s_seg", "t_start", "t_end", "t_seg"]
        );
    }

    #[test]
    fn a_link_steps_by_row_over_the_shortest_column() {
        use crate::config::{DataSelectionsConfig, PickedDataRef};
        let mut config = crate::defaults::config();
        let item = series(band());
        let pick = |index| PickedDataRef::HistogramBin {
            series_id: "links".into(),
            source_id: None,
            bin_index: index,
            half: None,
        };
        config.picked_data = Some(DataSelectionsConfig {
            refs: vec![pick(0)],
            ..crate::defaults::data_selections_config()
        });
        let len = |c: &str| Some(if c == "t_end" { 3 } else { 5 });
        let one = std::slice::from_ref(&item);
        assert_eq!(config.step_selection(one, 1, 0, len), Ok(true));
        assert_eq!(config.step_selection(one, 0, 1, len), Ok(true));
        assert_eq!(
            config.step_selection(one, 5, 0, len),
            Ok(false),
            "clamped to the 3 rows every column holds"
        );
        assert_eq!(config.picked_data.as_ref().unwrap().refs[0], pick(2));
        assert_eq!(config.step_selection(one, -5, 0, len), Ok(true));
        assert_eq!(config.picked_data.as_ref().unwrap().refs[0], pick(0));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn a_ribbon_round_trips_with_defaults_omitted() {
        let item = series(band());
        let text = serde_json::to_string(&item.render_type).unwrap();
        assert_eq!(
            text,
            "{\"Ribbon\":{\"source\":{\"start\":\"s_start\",\"end\":\"s_end\",\"lane\":\
             {\"Fixed\":0.0}},\"target\":{\"start\":\"t_start\",\"end\":\"t_end\",\"lane\":\
             {\"Fixed\":1.0}},\"mode\":\"Band\",\"color\":{\"r\":0.0,\"g\":0.0,\"b\":0.0,\
             \"a\":1.0},\"width\":1.5}}"
        );
        let back: DataRenderType = serde_json::from_str(&text).unwrap();
        assert_eq!(back, item.render_type);
        let full = series(
            band()
                .with_mode(RibbonMode::Stroke)
                .with_along(RibbonAxis::Y)
                .with_line_style(LineStylePreset::Dash)
                .with_curvature(Some(0.25))
                .with_arc_side(ArcSide::Negative)
                .with_weight(Some("w".into()))
                .with_color_map(Some(PointColorMap::new("w")))
                .with_size_map(Some(PointSizeMap::new("w", 0.0, 1.0, 1.0, 4.0))),
        );
        let text = serde_json::to_string(&full).unwrap();
        let back: SeriesConfig = serde_json::from_str(&text).unwrap();
        assert_eq!(back, full);
        assert_eq!(serde_json::to_string(&back).unwrap(), text);
    }
}

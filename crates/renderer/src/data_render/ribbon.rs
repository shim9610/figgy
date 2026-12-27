//! Ribbon series (#649): the ribbon module, its lane table layout and its
//! vertex counts.
//!
//! A ribbon draws through the category bar data layout (group 3: the pool,
//! the params uniform and the series' lane table), so it adds no binding.
//! Its module is its own and compiled lazily (`ShaderModules::ribbon`), so
//! a renderer that draws no ribbon never compiles it. Nothing per link is
//! stored: the lane table holds the series' column lane bases and look,
//! and every vertex rebuilds its link from the columns
//! (`common/ribbon.wgsl`, whose header comment is the geometry).

/// The ribbon module: its fragment (`common/ribbon.wgsl`), the plain value
/// placement (`common/ribbon_place.wgsl`), its entries
/// (`common/ribbon_entry.wgsl`) and the pick plumbing it shares with the
/// bar module (`bar_columnar.wgsl`, whose reduction folds its workgroup
/// partials).
pub(crate) const RIBBON_SHADER_BY_SET: crate::shader_assembly::AssembledBySet = crate::shader_assembly::assembled_by_set!(
    "data_render/common/transform.wgsl",
    "data_render/common/style.wgsl",
    set,
    "data_render/common/projection.wgsl",
    "data_render/common/data_pick.wgsl",
    "data_render/common/material.wgsl",
    "data_render/common/bounded_shading.wgsl",
    "data_render/common/radial_sector.wgsl",
    "data_render/common/column_lanes.wgsl",
    "data_render/common/category_bars.wgsl",
    "data_render/common/selection_rows.wgsl",
    "data_render/common/ramp.wgsl",
    "data_render/common/sketch_noise.wgsl",
    "data_render/common/category_jitter.wgsl",
    "data_render/common/errorbar_segment.wgsl",
    "data_render/common/arc_pair.wgsl",
    "data_render/common/dash_pattern.wgsl",
    "data_render/common/line_stroke.wgsl",
    "data_render/common/ribbon.wgsl",
    "data_render/common/ribbon_place.wgsl",
    "data_render/common/ribbon_entry.wgsl",
    "data_render/bar_columnar.wgsl",
);

/// The genomic ribbon module (#645): the ribbon module with the genomic
/// value placement (`common/ribbon_place_genomic.wgsl`) and the start
/// table beside the transform at group 0 binding 1
/// (`genomic_draw_binding.wgsl`).
#[cfg(feature = "genomic")]
pub(crate) const RIBBON_GENOMIC_SHADER_BY_SET: crate::shader_assembly::AssembledBySet = crate::shader_assembly::assembled_by_set!(
    "data_render/common/transform.wgsl",
    "data_render/common/style.wgsl",
    set,
    "data_render/common/projection.wgsl",
    "data_render/common/data_pick.wgsl",
    "data_render/common/material.wgsl",
    "data_render/common/bounded_shading.wgsl",
    "data_render/common/radial_sector.wgsl",
    "data_render/common/column_lanes.wgsl",
    "data_render/common/category_bars.wgsl",
    "data_render/common/selection_rows.wgsl",
    "data_render/common/ramp.wgsl",
    "data_render/common/sketch_noise.wgsl",
    "data_render/common/category_jitter.wgsl",
    "data_render/common/errorbar_segment.wgsl",
    "data_render/common/arc_pair.wgsl",
    "data_render/common/dash_pattern.wgsl",
    "data_render/common/line_stroke.wgsl",
    "data_render/common/ribbon.wgsl",
    "data_render/common/genomic.wgsl",
    "data_render/common/genomic_draw_binding.wgsl",
    "data_render/common/ribbon_place_genomic.wgsl",
    "data_render/common/ribbon_entry.wgsl",
    "data_render/bar_columnar.wgsl",
);

/// The flow ribbon module (#678): the ribbon module with the flow
/// placement (`common/ribbon_place_flow.wgsl`), whose ends come from a
/// flow column's layout record and the series' node table.
pub(crate) const RIBBON_FLOW_SHADER_BY_SET: crate::shader_assembly::AssembledBySet = crate::shader_assembly::assembled_by_set!(
    "data_render/common/transform.wgsl",
    "data_render/common/style.wgsl",
    set,
    "data_render/common/projection.wgsl",
    "data_render/common/data_pick.wgsl",
    "data_render/common/material.wgsl",
    "data_render/common/bounded_shading.wgsl",
    "data_render/common/radial_sector.wgsl",
    "data_render/common/column_lanes.wgsl",
    "data_render/common/category_bars.wgsl",
    "data_render/common/selection_rows.wgsl",
    "data_render/common/ramp.wgsl",
    "data_render/common/sketch_noise.wgsl",
    "data_render/common/category_jitter.wgsl",
    "data_render/common/errorbar_segment.wgsl",
    "data_render/common/arc_pair.wgsl",
    "data_render/common/dash_pattern.wgsl",
    "data_render/common/line_stroke.wgsl",
    "data_render/common/ribbon.wgsl",
    "data_render/common/ribbon_place_flow.wgsl",
    "data_render/common/ribbon_entry.wgsl",
    "data_render/bar_columnar.wgsl",
);

/// Lane table entries of a flow series (`common/ribbon_place_flow.wgsl`):
/// the record's lane base, the node table's first entry, the node count
/// and the colour source, in place of the ends' entries.
pub(crate) const RIBBON_LANE_FLOW_RECORD: usize = 0;
pub(crate) const RIBBON_LANE_FLOW_NODES: usize = 1;
pub(crate) const RIBBON_LANE_FLOW_NODE_COUNT: usize = 2;
pub(crate) const RIBBON_LANE_FLOW_COLOR: usize = 3;
/// The weight-to-length factor ([`FlowPlaces::scale`]), an `f32`.
pub(crate) const RIBBON_LANE_FLOW_SCALE: usize = 4;
/// Entries per node in a flow series' node table.
pub(crate) const RIBBON_FLOW_NODE_WORDS: usize = 18;
pub(crate) const RIBBON_FLOW_COLOR_SOURCE: u32 = 1;
pub(crate) const RIBBON_FLOW_COLOR_TARGET: u32 = 2;
pub(crate) const RIBBON_FLAG_FLOW_NODES: u32 = 512;

// A flow node name reads the node table through the value label's own
// copies of these entries (`value_label.wgsl`).
const _: () = assert!(
    RIBBON_LANE_FLOW_NODES as u32 == crate::data_render::value_label::VALUE_LABEL_FLOW_LANE_NODES
);
const _: () = assert!(
    RIBBON_LANE_FLOW_NODE_COUNT as u32
        == crate::data_render::value_label::VALUE_LABEL_FLOW_LANE_NODE_COUNT
);
const _: () = assert!(
    RIBBON_LANE_FLAGS as u32 == crate::data_render::value_label::VALUE_LABEL_FLOW_LANE_FLAGS
);
const _: () = assert!(
    RIBBON_FLOW_NODE_WORDS as u32 == crate::data_render::value_label::VALUE_LABEL_FLOW_NODE_WORDS
);
const _: () =
    assert!(RIBBON_FLAG_ALONG_Y == crate::data_render::value_label::VALUE_LABEL_FLOW_ALONG_Y);
const _: () = assert!(RIBBON_FLAG_POLAR == crate::data_render::value_label::VALUE_LABEL_FLOW_POLAR);

/// Lane table entries (`common/ribbon.wgsl`'s `RIBBON_LANE_*`).
pub(crate) const RIBBON_LANE_SOURCE: usize = 0;
pub(crate) const RIBBON_LANE_TARGET: usize = 4;
pub(crate) const RIBBON_END_START: usize = 0;
pub(crate) const RIBBON_END_END: usize = 1;
pub(crate) const RIBBON_END_SEGMENT: usize = 2;
pub(crate) const RIBBON_END_LANE: usize = 3;
pub(crate) const RIBBON_LANE_COLOR: usize = 8;
pub(crate) const RIBBON_LANE_SIZE: usize = 9;
pub(crate) const RIBBON_LANE_FLAGS: usize = 10;
pub(crate) const RIBBON_LANE_PIECES: usize = 11;
pub(crate) const RIBBON_LANE_CURVATURE: usize = 12;
pub(crate) const RIBBON_LANE_FIXED: usize = 13;
pub(crate) const RIBBON_LANE_WIDTH: usize = 17;
pub(crate) const RIBBON_LANE_OUTLINE_WIDTH: usize = 18;
pub(crate) const RIBBON_LANE_OUTLINE_COLOR: usize = 19;
pub(crate) const RIBBON_LANE_Z_MIN: usize = 23;
pub(crate) const RIBBON_LANE_Z_MAX: usize = 25;
pub(crate) const RIBBON_LANE_NAN_COLOR: usize = 27;
pub(crate) const RIBBON_LANE_SIZE_MIN: usize = 31;
pub(crate) const RIBBON_LANE_SIZE_MAX: usize = 33;
pub(crate) const RIBBON_LANE_SIZE_PX: usize = 35;
pub(crate) const RIBBON_LANE_STOP_COUNT: usize = 37;
/// Entries before the colour map's stops: the fixed part of the table.
pub(crate) const RIBBON_LANES: usize = 38;
/// A lane base for an absent column.
pub(crate) const RIBBON_LANE_ABSENT: u32 = u32::MAX;

pub(crate) const RIBBON_FLAG_STROKE: u32 = 1;
pub(crate) const RIBBON_FLAG_ALONG_Y: u32 = 2;
pub(crate) const RIBBON_FLAG_ARC_NEGATIVE: u32 = 4;
pub(crate) const RIBBON_FLAG_COLOR_MAP: u32 = 8;
pub(crate) const RIBBON_FLAG_SIZE_MAP: u32 = 16;
pub(crate) const RIBBON_FLAG_OUTLINE: u32 = 32;
pub(crate) const RIBBON_FLAG_SIZE_AREA: u32 = 64;
pub(crate) const RIBBON_FLAG_LOG_Z: u32 = 128;
pub(crate) const RIBBON_FLAG_POLAR: u32 = 256;

/// The fewest and the most pieces a curve is tessellated into.
pub(crate) const RIBBON_MIN_PIECES: u32 = 32;
pub(crate) const RIBBON_MAX_PIECES: u32 = 256;
/// Render pixels of the plot's diagonal per piece.
const RIBBON_PIECE_PX: f32 = 16.0;
/// A polar cap's pieces per curve piece (`RIBBON_CAP_DIVISOR`).
pub(crate) const RIBBON_CAP_DIVISOR: u32 = 4;

/// Pieces per curve for a plot `width` by `height` render pixels: one per
/// 16 pixels of its diagonal, 32 to 256, a multiple of four. A display
/// parameter (rule 1): how finely the drawn curve is cut, never a count of
/// data.
pub(crate) fn ribbon_pieces(width: f32, height: f32) -> u32 {
    let diagonal = (width * width + height * height).sqrt();
    let pieces = if diagonal.is_finite() {
        (diagonal / RIBBON_PIECE_PX).ceil()
    } else {
        0.0
    };
    // `as` saturates: a NaN or a negative diagonal gives the minimum.
    let pieces = (pieces as u32).clamp(RIBBON_MIN_PIECES, RIBBON_MAX_PIECES);
    pieces.next_multiple_of(RIBBON_CAP_DIVISOR)
}

/// Vertices per link: six per quad, `pieces` quads, and on a polar band
/// two caps of `pieces / 4` quads (`ribbon_vertices` in the shader).
pub(crate) fn ribbon_vertices(pieces: u32, polar_band: bool) -> u32 {
    // A flow node's box has no caps: pass `polar_band` false for it.
    let caps = if polar_band {
        2 * (pieces / RIBBON_CAP_DIVISOR)
    } else {
        0
    };
    6 * (pieces + caps)
}

/// One node's place in a flow layout (#678 Sankey, #677 chord), in data
/// units: its interval on the along axis (`start`, `size`), the lanes its
/// outgoing and incoming links end at, its box's two lanes and where its
/// inflow starts past `start`. The node table of a flow series holds one
/// per node (`common/ribbon_place_flow.wgsl`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FlowNodePlace {
    pub start: f64,
    pub size: f64,
    pub out_lane: f64,
    pub in_lane: f64,
    pub box_lanes: [f64; 2],
    pub in_base: f64,
}

/// The places of a flow's nodes (#678, #677), from the node totals of its
/// column (`FlowStats`) and the node series' layout: the layout the
/// maintainer gave the renderer (sizes are sums of weights, read only as
/// lengths). Sankey: stage `s` spans `x = s .. s + node_width`, its nodes
/// stacked down from the top in node order, each as tall as the larger of
/// its inflow and outflow, a stage centred on the tallest. Chord: nodes in
/// order along the angle axis from half a gap, each as long as its inflow
/// plus outflow, outflow first, the gaps sharing `gap_fraction` of the
/// turn.
///
/// The one transient map is sized by the Sankey stages in use, never
/// stored.
pub(crate) struct FlowPlaces<'a> {
    stats: &'a crate::data_render::column_pool::FlowStats,
    nodes: &'a [model::ribbon::FlowNode],
    layout: &'a model::ribbon::FlowLayout,
    /// Sankey: the space between two nodes of a stage, and the height of
    /// the tallest stage; chord: the space between two sectors, and the
    /// turn.
    gap: f64,
    extent: f64,
    /// See [`Self::scale`].
    scale: f64,
    /// Sankey: each stage's `(sum of sizes, nodes)`.
    stages: std::collections::HashMap<u32, (f64, u32)>,
}

impl<'a> FlowPlaces<'a> {
    /// `turn` is one turn of a polar chart's angle axis in its unit, which
    /// a chord fills; a Sankey layout does not read it.
    pub(crate) fn new(
        stats: &'a crate::data_render::column_pool::FlowStats,
        nodes: &'a [model::ribbon::FlowNode],
        layout: &'a model::ribbon::FlowLayout,
        turn: f64,
    ) -> Self {
        use model::ribbon::FlowLayout;
        let mut stages = std::collections::HashMap::new();
        let mut scale = 1.0;
        let (gap, extent) = match layout {
            FlowLayout::Sankey(sankey) => {
                for (k, node) in nodes.iter().enumerate() {
                    let (inflow, outflow) = stats.node_totals(k);
                    let entry = stages.entry(node.stage).or_insert((0.0, 0u32));
                    entry.0 += inflow.max(outflow);
                    entry.1 += 1;
                }
                let largest = stages.values().fold(0.0f64, |m, &(sum, _)| m.max(sum));
                let gap = sankey.gap_fraction * largest;
                let tallest = stages.values().fold(0.0f64, |m, &(sum, n)| {
                    m.max(sum + gap * f64::from(n.saturating_sub(1)))
                });
                (gap, tallest)
            }
            FlowLayout::Chord(chord) => {
                let total: f64 = (0..nodes.len())
                    .map(|k| {
                        let (inflow, outflow) = stats.node_totals(k);
                        inflow + outflow
                    })
                    .sum();
                // Weights to angle units: the nodes and gaps fill a turn.
                let spanned = total / (1.0 - chord.gap_fraction);
                scale = if spanned > 0.0 && spanned.is_finite() {
                    turn / spanned
                } else {
                    0.0
                };
                let gap = if nodes.is_empty() {
                    0.0
                } else {
                    chord.gap_fraction * turn / nodes.len() as f64
                };
                (gap, turn)
            }
            // #551: a layout this renderer does not know places nothing.
            #[allow(unreachable_patterns)]
            _ => (0.0, 0.0),
        };
        Self {
            stats,
            nodes,
            layout,
            gap,
            extent,
            scale,
            stages,
        }
    }

    /// The factor from a weight to a length on the along axis: 1 for a
    /// Sankey layout, a turn over the weights and gaps for a chord.
    pub(crate) fn scale(&self) -> f64 {
        self.scale
    }

    /// The x and y extents the layout covers: `(min, max)` each.
    pub(crate) fn extents(&self) -> ((f64, f64), (f64, f64)) {
        use model::ribbon::FlowLayout;
        match self.layout {
            FlowLayout::Sankey(sankey) => {
                let mut x = (f64::INFINITY, f64::NEG_INFINITY);
                for &stage in self.stages.keys() {
                    x.0 = x.0.min(f64::from(stage));
                    x.1 = x.1.max(f64::from(stage) + sankey.node_width);
                }
                if x.0 > x.1 {
                    x = (0.0, sankey.node_width);
                }
                (x, (0.0, self.extent))
            }
            FlowLayout::Chord(chord) => ((0.0, self.extent), (0.0, chord.outer)),
            #[allow(unreachable_patterns)]
            _ => ((0.0, 0.0), (0.0, 0.0)),
        }
    }

    /// Every node's place, in node order.
    pub(crate) fn places(&self) -> impl Iterator<Item = FlowNodePlace> + '_ {
        use model::ribbon::FlowLayout;
        // Sankey: each stage's next top, from its centred top.
        let mut tops: std::collections::HashMap<u32, f64> = std::collections::HashMap::new();
        let mut cursor = self.gap / 2.0;
        self.nodes.iter().enumerate().map(move |(k, node)| {
            let (inflow, outflow) = self.stats.node_totals(k);
            match self.layout {
                FlowLayout::Sankey(sankey) => {
                    let size = inflow.max(outflow);
                    let top = tops.entry(node.stage).or_insert_with(|| {
                        let (sum, n) = self.stages.get(&node.stage).copied().unwrap_or((0.0, 0));
                        let height = sum + self.gap * f64::from(n.saturating_sub(1));
                        self.extent - (self.extent - height) / 2.0
                    });
                    let start = *top - size;
                    *top = start - self.gap;
                    let left = f64::from(node.stage);
                    let right = left + sankey.node_width;
                    FlowNodePlace {
                        start,
                        size,
                        out_lane: right,
                        in_lane: left,
                        box_lanes: [left, right],
                        in_base: 0.0,
                    }
                }
                FlowLayout::Chord(chord) => {
                    let size = (inflow + outflow) * self.scale;
                    let start = cursor;
                    cursor += size + self.gap;
                    FlowNodePlace {
                        start,
                        size,
                        out_lane: chord.inner,
                        in_lane: chord.inner,
                        box_lanes: [chord.inner, chord.outer],
                        in_base: outflow * self.scale,
                    }
                }
                #[allow(unreachable_patterns)]
                _ => FlowNodePlace {
                    start: f64::NAN,
                    size: f64::NAN,
                    out_lane: f64::NAN,
                    in_lane: f64::NAN,
                    box_lanes: [f64::NAN; 2],
                    in_base: 0.0,
                },
            }
        })
    }
}

/// One turn of `config`'s polar angle axis in its unit (a full turn in
/// degrees when it is not polar): the span a chord layout fills.
pub(crate) fn polar_turn(config: &crate::config::Config) -> f64 {
    let unit = config
        .polar()
        .map_or(model::polar::AngleUnit::Degrees, |polar| polar.angle_unit);
    std::f64::consts::TAU / unit.radians_per_unit()
}

/// Push node `place`'s node table entry of `RIBBON_FLOW_NODE_WORDS` words
/// in fill `color` (premultiplied).
pub(crate) fn push_flow_node(place: &FlowNodePlace, color: [f32; 4], push: &mut impl FnMut(u32)) {
    for value in [
        place.start,
        place.size,
        place.out_lane,
        place.in_lane,
        place.box_lanes[0],
        place.box_lanes[1],
        place.in_base,
    ] {
        let (hi, lo) = crate::data::split_f64_to_f32_pair(value);
        push(hi.to_bits());
        push(lo.to_bits());
    }
    color.into_iter().for_each(|v| push(v.to_bits()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_follow_the_plot_diagonal_within_their_bounds() {
        assert_eq!(ribbon_pieces(0.0, 0.0), RIBBON_MIN_PIECES);
        assert_eq!(ribbon_pieces(f32::NAN, 10.0), RIBBON_MIN_PIECES);
        assert_eq!(ribbon_pieces(800.0, 600.0), 64);
        assert_eq!(ribbon_pieces(1.0e6, 1.0e6), RIBBON_MAX_PIECES);
        assert_eq!(ribbon_pieces(530.0, 530.0) % RIBBON_CAP_DIVISOR, 0);
        assert_eq!(ribbon_vertices(64, false), 384);
        assert_eq!(ribbon_vertices(64, true), 6 * (64 + 32));
    }
}

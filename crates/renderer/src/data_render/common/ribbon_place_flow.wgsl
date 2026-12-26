// The flow placement of the ribbon fragment (`ribbon.wgsl`, #678 Sankey,
// #677 chord, SHADER_COMMON.md §5.36): a flow series' ends come from the
// flow column's layout record and the series' node table, not from end
// columns. The flow ribbon module splices it in place of
// `ribbon_place.wgsl`; the plain and genomic placements answer the same
// hooks with constants, so their modules fold the flow branches away.
//
// Lane table entries of a flow series (the ends' entries, which a flow
// series does not use): the record's lane base, the node table's first
// entry, the node count, the colour source and the weight-to-length
// factor. The node table follows the
// colour stops, `RIBBON_FLOW_NODE_WORDS` entries per node (CPU writer:
// `renderer/series.rs::flow_node_table`):
//
// | word | value |
// |---|---|
// | 0, 1 | the node's start on the along axis, `(hi, lo)` |
// | 2, 3 | its size on the along axis |
// | 4, 5 | the lane its outgoing links leave from |
// | 6, 7 | the lane its incoming links arrive at |
// | 8, 9 | its box's first lane |
// | 10, 11 | its box's second lane |
// | 12, 13 | where its inflow starts, past its start |
// | 14..17 | its colour, premultiplied |
//
// The record holds four pairs per link (`column_pool/flow_layout.rs`):
// the source and target nodes as `u32` bits, the weight, the offset in the
// source's outflow and the offset in the target's inflow.

const RIBBON_LANE_FLOW_RECORD: u32 = 0u;
const RIBBON_LANE_FLOW_NODES: u32 = 1u;
const RIBBON_LANE_FLOW_NODE_COUNT: u32 = 2u;
const RIBBON_LANE_FLOW_COLOR: u32 = 3u;
/// The factor from a weight to a length on the along axis: 1 on a Sankey
/// layout, angle units per weight on a chord.
const RIBBON_LANE_FLOW_SCALE: u32 = 4u;
const RIBBON_FLOW_NODE_WORDS: u32 = 18u;
const RIBBON_FLOW_RECORD_PAIRS: u32 = 4u;
/// `RIBBON_LANE_FLOW_COLOR`: the series' colour, the source node's, the
/// target node's.
const RIBBON_FLOW_COLOR_SOURCE: u32 = 1u;
const RIBBON_FLOW_COLOR_TARGET: u32 = 2u;
const RIBBON_FLAG_FLOW_NODES: u32 = 512u;

/// A flow placement never moves a bound: unused here.
fn ribbon_place(v: vec2<f32>, end: u32, row: u32) -> vec2<f32> {
    return v;
}

/// Whether this module's ends come from a flow.
fn ribbon_ends_from_flow() -> bool {
    return true;
}

/// Whether the series draws the flow's nodes: one box per node, between
/// its two box lanes along its interval.
fn ribbon_flow_nodes() -> bool {
    return ribbon_has(RIBBON_FLAG_FLOW_NODES);
}

/// Word `k` of node `node`'s entry.
fn ribbon_flow_node_word(node: u32, k: u32) -> u32 {
    return ribbon_lane(RIBBON_LANE_FLOW_NODES) + node * RIBBON_FLOW_NODE_WORDS + k;
}

fn ribbon_flow_node_pair(node: u32, k: u32) -> vec2<f32> {
    return ribbon_lane_pair(ribbon_flow_node_word(node, k));
}

/// A weight or an offset `(hi, lo)` as a length on the along axis.
fn ribbon_flow_scaled(p: vec2<f32>) -> vec2<f32> {
    let s = ribbon_lane_f32(RIBBON_LANE_FLOW_SCALE);
    if (s == 1.0) {
        return p;
    }
    return p * s;
}

/// The sum of two `(hi, lo)` pairs, lanes added apart.
fn ribbon_flow_add(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(a.x + b.x, a.y + b.y);
}

fn ribbon_flow_sub(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(a.x - b.x, a.y - b.y);
}

/// Pair `k` of link `row`'s record.
fn ribbon_flow_record(row: u32, k: u32) -> vec2<f32> {
    return ribbon_pair(ribbon_lane(RIBBON_LANE_FLOW_RECORD), row * RIBBON_FLOW_RECORD_PAIRS + k);
}

/// End `which` (0 the source, 1 the target) of row `row`: on a node
/// series node `row`'s box (its first lane for the source end, its second
/// for the target end); on a links series the link's place inside its
/// node, the outflow part at the source, the inflow part at the target.
/// Along y (a Sankey layout) links stack down from the node's top, along x
/// (a chord) from its start.
fn ribbon_flow_end_values(which: u32, row: u32) -> RibbonEndValues {
    var out: RibbonEndValues;
    out.valid = false;
    let count = ribbon_lane(RIBBON_LANE_FLOW_NODE_COUNT);
    if (ribbon_flow_nodes()) {
        if (row >= count) {
            return out;
        }
        let start = ribbon_flow_node_pair(row, 0u);
        out.first = start;
        out.second = ribbon_flow_add(start, ribbon_flow_node_pair(row, 2u));
        out.lane = ribbon_flow_node_pair(row, select(8u, 10u, which == 1u));
        out.valid = ribbon_finite(out.first) && ribbon_finite(out.second) && ribbon_finite(out.lane);
        return out;
    }
    let nodes = ribbon_flow_record(row, 0u);
    let node = select(bitcast<u32>(nodes.x), bitcast<u32>(nodes.y), which == 1u);
    if (node >= count) {
        return out;
    }
    let weight = ribbon_flow_scaled(ribbon_flow_record(row, 1u));
    let offset = ribbon_flow_scaled(ribbon_flow_record(row, 2u + which));
    var start = ribbon_flow_node_pair(node, 0u);
    if (which == 1u) {
        start = ribbon_flow_add(start, ribbon_flow_node_pair(node, 12u));
    }
    if (ribbon_has(RIBBON_FLAG_ALONG_Y)) {
        // Down from the node's top: its first link on top.
        let top = ribbon_flow_add(ribbon_flow_node_pair(node, 0u), ribbon_flow_node_pair(node, 2u));
        out.second = ribbon_flow_sub(top, offset);
        out.first = ribbon_flow_sub(out.second, weight);
    } else {
        out.first = ribbon_flow_add(start, offset);
        out.second = ribbon_flow_add(out.first, weight);
    }
    out.lane = ribbon_flow_node_pair(node, select(4u, 6u, which == 1u));
    out.valid = ribbon_finite(out.first) && ribbon_finite(out.second) && ribbon_finite(out.lane);
    return out;
}

/// Link or node `row`'s colour, premultiplied: a node's own, a link's
/// source's or target's at the series' alpha, or `base`.
fn ribbon_flow_color(row: u32, base: vec4<f32>) -> vec4<f32> {
    if (ribbon_flow_nodes()) {
        if (row >= ribbon_lane(RIBBON_LANE_FLOW_NODE_COUNT)) {
            return base;
        }
        return ribbon_flow_node_color(row);
    }
    let mode = ribbon_lane(RIBBON_LANE_FLOW_COLOR);
    if (mode != RIBBON_FLOW_COLOR_SOURCE && mode != RIBBON_FLOW_COLOR_TARGET) {
        return base;
    }
    let nodes = ribbon_flow_record(row, 0u);
    let node = select(bitcast<u32>(nodes.x), bitcast<u32>(nodes.y), mode == RIBBON_FLOW_COLOR_TARGET);
    if (node >= ribbon_lane(RIBBON_LANE_FLOW_NODE_COUNT)) {
        return base;
    }
    let c = ribbon_flow_node_color(node);
    // The node's colour at the series' alpha (premultiplied).
    let straight = select(vec3<f32>(0.0), c.rgb / c.a, c.a > 0.0);
    return vec4<f32>(straight * base.a, base.a);
}

fn ribbon_flow_node_color(node: u32) -> vec4<f32> {
    let k = ribbon_flow_node_word(node, 14u);
    return vec4<f32>(ribbon_lane_f32(k), ribbon_lane_f32(k + 1u), ribbon_lane_f32(k + 2u), ribbon_lane_f32(k + 3u));
}

/// Point `u` of a band's `a` (`edge` 0) or `b` edge: its curve, or on a
/// flow node's box the edge along its lane.
fn ribbon_edge_at(link: RibbonLink, c: RibbonCurve, edge: u32, u: f32) -> vec2<f32> {
    if (ribbon_flow_nodes()) {
        if (edge == 1u) {
            return ribbon_cap_point(link.dst_end, u);
        }
        return ribbon_cap_point(link.src_end, u);
    }
    return ribbon_curve_at(c, u);
}

/// A flow node's box at piece `quad`, corner `corner` of `k` pieces: both
/// edges follow its lanes along its interval, on the circle on a polar
/// chart.
fn ribbon_flow_node_cross(link: RibbonLink, quad: u32, corner: vec2<u32>, k: u32) -> RibbonCross {
    var cross: RibbonCross;
    let u = f32(quad + corner.x) / f32(k);
    let du = 1.0 / f32(k);
    cross.a = ribbon_cap_point(link.src_end, u);
    cross.b = ribbon_cap_point(link.dst_end, u);
    cross.ta = ribbon_cap_point(link.src_end, u + du) - ribbon_cap_point(link.src_end, u - du);
    cross.tb = ribbon_cap_point(link.dst_end, u + du) - ribbon_cap_point(link.dst_end, u - du);
    cross.a_outer = true;
    cross.b_outer = true;
    return cross;
}

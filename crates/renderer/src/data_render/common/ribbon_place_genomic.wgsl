// The genomic value placement of the ribbon fragment (`ribbon.wgsl`, #645,
// SHADER_COMMON.md §5.36): an end's bound is a position in the end's
// segment, drawn at that segment's start plus the position
// (`genomic_axis_value`). Both bounds of an end share its segment; each end
// names its own segment column.

/// Bound `v` of the end whose lane table entries start at `end` in link
/// `row`: the drawn genome coordinate of `v` in the end's segment, NaN for
/// a segment past the table, `v` itself for an end without a segment
/// column.
fn ribbon_place(v: vec2<f32>, end: u32, row: u32) -> vec2<f32> {
    let base = ribbon_lane(end + RIBBON_END_SEGMENT);
    if (base == RIBBON_LANE_ABSENT) {
        return v;
    }
    let axis = select(0u, 1u, ribbon_has(RIBBON_FLAG_ALONG_Y));
    return genomic_axis_value(axis, ribbon_pair(base, row), v);
}

// No flow (#678): the flow placement (`ribbon_place_flow.wgsl`) answers
// these hooks for the flow module; here they are constants.

fn ribbon_ends_from_flow() -> bool {
    return false;
}

fn ribbon_flow_nodes() -> bool {
    return false;
}

fn ribbon_flow_end_values(which: u32, row: u32) -> RibbonEndValues {
    var out: RibbonEndValues;
    out.valid = false;
    return out;
}

fn ribbon_flow_color(row: u32, base: vec4<f32>) -> vec4<f32> {
    return base;
}

// Point `u` of a band's `a` (`edge` 0) or `b` edge: its curve.
fn ribbon_edge_at(link: RibbonLink, c: RibbonCurve, edge: u32, u: f32) -> vec2<f32> {
    return ribbon_curve_at(c, u);
}

fn ribbon_flow_node_cross(link: RibbonLink, quad: u32, corner: vec2<u32>, k: u32) -> RibbonCross {
    var cross: RibbonCross;
    return cross;
}

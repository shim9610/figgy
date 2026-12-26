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

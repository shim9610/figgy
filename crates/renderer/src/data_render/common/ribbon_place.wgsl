// The plain value placement of the ribbon fragment (`ribbon.wgsl`,
// SHADER_COMMON.md §5.32): an end's bound is drawn where it is. The
// genomic ribbon module splices `ribbon_place_genomic.wgsl` in its place
// (#645).

/// Bound `v` of the end whose lane table entries start at `end` in link
/// `row`, on the drawn along axis: `v` itself.
fn ribbon_place(v: vec2<f32>, end: u32, row: u32) -> vec2<f32> {
    return v;
}

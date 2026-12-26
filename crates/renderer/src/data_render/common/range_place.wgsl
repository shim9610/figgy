// The plain value placement of the range bar fragment (`range_bars.wgsl`,
// SHADER_COMMON.md §5.18): a start, end, low or high value is drawn where
// it is. The genomic range bar module splices `range_place_genomic.wgsl`
// in its place (#645).

/// Value `v` of row `row` on the drawn value axis: `v` itself.
fn range_place(v: vec2<f32>, row: u32) -> vec2<f32> {
    return v;
}

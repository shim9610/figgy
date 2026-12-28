// The genomic value placement of the range bar fragment (`range_bars.wgsl`,
// #645, SHADER_COMMON.md §5.31): a start, end, low or high value is a
// position in its row's segment, drawn at that segment's start plus the
// position (`genomic_axis_value`). The segment column's lane base is
// `category_params.genomic_segment`; the value axis is x when the
// categories run along y. Both ends of a bar share its row's segment.

/// Value `v` of row `row` on the drawn value axis: the drawn genome
/// coordinate of `v` in the row's segment, NaN for a row naming no
/// segment of the table.
fn range_place(v: vec2<f32>, row: u32) -> vec2<f32> {
    let axis = select(1u, 0u, category_params.horizontal != 0u);
    let seg = category_pair(category_params.genomic_segment, row);
    return genomic_axis_value(axis, seg, v);
}

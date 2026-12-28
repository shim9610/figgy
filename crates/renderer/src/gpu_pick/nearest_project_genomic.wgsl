// The nearest-datum pick's genomic placement (#645): datum `i` of a
// series on a genomic axis, placed at its segment's start plus its
// position (`genomic_axis_value`, the draw's own function) and then by the
// draw's 2D projection (`pick_data_px`), as its offset from the cursor in
// canvas pixels, `z` 1 when the draw places it and 0 when it does not.
//
// Group 2 holds the panel's start table (binding 5, the layout of
// `common/genomic.wgsl`) and the series' segment columns (binding 6): the
// x and y columns' lane bases, then their lengths, a length of 0 for an
// axis that is not genomic. It takes the place of the arc group, which
// this kernel does not read: the exact layout already holds the eight
// storage buffers a stage may bind.

@group(2) @binding(5) var<storage, read> genomic_starts: array<vec2<f32>>;
@group(2) @binding(6) var<uniform> pick_genomic_segments: vec4<u32>;

/// Datum `i`'s segment pair on axis `axis` (0 = x, 1 = y), or zero on an
/// axis that is not genomic (its value passes through unread).
fn pick_genomic_segment(axis: u32, i: u32) -> vec2<f32> {
    let len = pick_genomic_segments[axis + 2u];
    if len == 0u {
        return vec2<f32>(0.0);
    }
    return pick_read_pair(pick_genomic_segments[axis], i);
}

fn pick_nearest_offset(i: u32) -> vec4<f32> {
    let segments = pick_genomic_segments;
    if (segments.z != 0u && i >= segments.z) || (segments.w != 0u && i >= segments.w) {
        return vec4<f32>(0.0);
    }
    let x = genomic_axis_value(
        0u,
        pick_genomic_segment(0u, i),
        pick_read_pair(pick_query_params.data.y, i),
    );
    let y = genomic_axis_value(
        1u,
        pick_genomic_segment(1u, i),
        pick_read_pair(pick_query_params.data.z, i),
    );
    if !pick_coordinate_is_valid(x, 0u) || !pick_coordinate_is_valid(y, 1u)
        || !polar_sample_valid(pick_query_params.transform, x, y) {
        return vec4<f32>(0.0);
    }
    let at = pick_data_px(x, y);
    if !pick_is_finite(at.x) || !pick_is_finite(at.y) {
        return vec4<f32>(0.0);
    }
    return vec4<f32>(pick_cursor_px() - at, 1.0, 0.0);
}

// Clipping a solid stroke's segment to the viewport (SHADER_COMMON.md §5.6):
// the precise stroke (`line_columnar.wgsl`) and the monotonic column stroke
// (`monotonic_stroke_entry.wgsl`, #999) clip each segment before they
// measure distances to it, so both see the same segment.

// Bound solid-line geometry before extrusion and SDF interpolation. Hardware
// clipping an enormous quad loses its pixel-wide sides (and the distance to
// the near endpoint) at deep zoom. Keep offscreen endpoints connected by
// clipping the segment, never by rejecting its individual points.
fn clip_solid_segment(first: vec2<f32>, second: vec2<f32>, pad: vec2<f32>) -> mat2x2<f32> {
    var a = first;
    var b = second;
    for (var plane = 0u; plane < 4u; plane++) {
        let axis = plane / 2u;
        let upper = (plane & 1u) != 0u;
        let bound = select(-1.0 - pad[axis], 1.0 + pad[axis], upper);
        let a_out = select(a[axis] < bound, a[axis] > bound, upper);
        let b_out = select(b[axis] < bound, b[axis] > bound, upper);
        if (a_out && b_out) {
            // Degenerate, outside the viewport.
            return mat2x2<f32>(vec2<f32>(2.0), vec2<f32>(2.0));
        }
        if (a_out != b_out) {
            // Anchor interpolation at the INSIDE endpoint. a + t*(b-a)
            // with t nearly one cancels the visible position when a is far away.
            let inside = select(a, b, a_out);
            let outside = select(b, a, a_out);
            let t = (bound - inside[axis]) / (outside[axis] - inside[axis]);
            var intersection = inside + (outside - inside) * t;
            intersection = select(intersection, vec2<f32>(bound), vec2<bool>(axis == 0u, axis == 1u));
            if (a_out) { a = intersection; } else { b = intersection; }
        }
    }
    return mat2x2<f32>(a, b);
}

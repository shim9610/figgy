// ── Exact area coverage of a pixel by a closed path (SHADER_COMMON.md §5.34)
//
// The signed area each straight edge of a closed path covers of a pixel
// square, summed over the path's edges, is the path's winding number
// integrated over the pixel: an exact antialiased coverage, the same at
// every export scale. The annotation layer (#603) sums a coverage tile's
// clipped edges; a polygon series (#650) sums every edge of its polygon.
// The pixel square is `[px, px + 1]` on both axes; the frame's y may point
// either way, which flips every edge's sign together.

/// The integral of `clamp(u, 0, 1)` from 0 to `u`.
fn ramp_integral(u: f32) -> f32 {
    if (u <= 0.0) {
        return 0.0;
    }
    if (u < 1.0) {
        return 0.5 * u * u;
    }
    return u - 0.5;
}

/// The signed area that edge `e` covers of the pixel square at `px`: its
/// part inside the pixel's row times the fraction of the row to its right,
/// exact for a straight edge. A part wholly right or wholly left of the
/// pixel covers all or none of it without a division, and the division
/// takes the part's ends in order, so no backend's arithmetic can turn the
/// common cases into a remainder (#603: Metal smeared one row to the tile's
/// end).
fn edge_cover(e: vec4<f32>, px: vec2<f32>) -> f32 {
    let lo = max(min(e.y, e.w), px.y);
    let hi = min(max(e.y, e.w), px.y + 1.0);
    if (!(hi > lo)) {
        return 0.0;
    }
    let span = e.w - e.y;
    let xa = mix(e.x, e.z, (lo - e.y) / span);
    let xb = mix(e.x, e.z, (hi - e.y) / span);
    let a = px.x + 1.0 - xa;
    let b = px.x + 1.0 - xb;
    let near = min(a, b);
    let far = max(a, b);
    var right: f32;
    if (near >= 1.0) {
        right = 1.0;
    } else if (far <= 0.0) {
        right = 0.0;
    } else if (far - near < 1e-4) {
        right = clamp(0.5 * (a + b), 0.0, 1.0);
    } else {
        right = (ramp_integral(far) - ramp_integral(near)) / (far - near);
    }
    return select(-1.0, 1.0, span > 0.0) * (hi - lo) * right;
}

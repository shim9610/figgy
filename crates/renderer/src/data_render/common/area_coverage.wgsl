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
/// exact for a straight edge.
fn edge_cover(e: vec4<f32>, px: vec2<f32>) -> f32 {
    let y0 = e.y;
    let y1 = e.w;
    if (y0 == y1) {
        return 0.0;
    }
    let lo = max(min(y0, y1), px.y);
    let hi = min(max(y0, y1), px.y + 1.0);
    if (hi <= lo) {
        return 0.0;
    }
    let slope = (e.z - e.x) / (y1 - y0);
    let xa = e.x + (lo - y0) * slope;
    let xb = e.x + (hi - y0) * slope;
    let dy = (hi - lo) * sign(y1 - y0);
    let a = px.x + 1.0 - xa;
    let b = px.x + 1.0 - xb;
    var right: f32;
    if (abs(b - a) < 1e-4) {
        right = clamp(0.5 * (a + b), 0.0, 1.0);
    } else {
        right = (ramp_integral(b) - ramp_integral(a)) / (b - a);
    }
    return dy * right;
}

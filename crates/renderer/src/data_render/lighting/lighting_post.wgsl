// ── Lighting post pass: outlines and ambient occlusion (#564) ───────────────
//
// One fullscreen triangle over a 3D panel's composite, after its series
// drew, reading the composite's depth (`lighting_depth_*.wgsl`). Appearance
// only: it darkens the composite's colour and inks its outlines, never its
// alpha, and the pick never runs it, so no value, position, extent or pick
// result moves. Every width is in output pixels, set by the host from
// logical pixels and the display scale, so an export at 2x matches 1x.
//
// Depth is read as linear view depth in output pixels: `view_depth.wgsl`
// times `lighting.depth.x` (the output pixels per unit of linear depth).
// The background (depth 1) counts as infinitely far.
//
// - Outline: at four axes through the pixel, the step from the pixel to
//   each of the two neighbours at the outline radius, less the slope the
//   other side shows (`(d_a − d_c) − |d_b − d_c|`). A pixel is inked where
//   one neighbour lies farther than that by more than a threshold: the near
//   side of every silhouette and depth discontinuity. A plane at any angle
//   steps as much each way, so slopes are never outlined, and the middle of
//   a part thinner than two outline widths (background on both sides) is
//   left to its colour.
// - Ambient occlusion: "unsharp masking the depth buffer". At eight axes
//   and four radii up to the occlusion radius, each ring turned from the
//   last, how far the pixel lies behind its two neighbours' mean, relative
//   to the ring, faded out for occluders between two and six radii in
//   front. Creases, pockets and packed parts darken; convex faces and silhouettes against the background do not.
//   Depth only: no normal texture.
//
// Fixed work per pixel, set by `const` bounds: the pixel's depth samples,
// 8 outline taps and 64 occlusion taps. No arrays, no compute, no
// workgroup memory, and no loop bound a host value sets.

struct Lighting {
    /// x: outline radius (px, 0 off); y: occlusion radius (px, 0 off);
    /// z: occlusion strength; w: the outline's depth step threshold (px).
    radii: vec4<f32>,
    /// The outline colour, premultiplied.
    outline_color: vec4<f32>,
    /// x: output pixels per unit of linear view depth; y: the perspective
    /// linearization constant (`view_depth.wgsl`, 0 orthographic); z: the
    /// outline's ink for a width under one pixel (1 otherwise).
    depth: vec4<f32>,
};

@group(0) @binding(1) var<uniform> lighting: Lighting;

/// The axes the taps walk, as unit directions at 0°, 45°, 90° and 135°.
const LIGHTING_AXES: u32 = 4u;
/// The occlusion radii, as fractions `k / LIGHTING_RINGS` of its radius.
const LIGHTING_RINGS: u32 = 4u;
/// The axes each occlusion ring walks, evenly over a half turn.
const LIGHTING_RING_AXES: u32 = 8u;
/// The linear depth (px) of the background.
const LIGHTING_FAR: f32 = 1e7;

@vertex
fn vs_lighting(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4<f32> {
    // One triangle covering the target.
    let x = f32((vertex << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(vertex & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

fn lighting_axis(k: u32) -> vec2<f32> {
    let a = f32(k) * 0.78539816;
    return vec2<f32>(cos(a), sin(a));
}

/// Linear depth in output pixels of window depth `z`.
fn lighting_px(z: f32) -> f32 {
    if (z >= 1.0) {
        return LIGHTING_FAR;
    }
    return view_depth(z, lighting.depth.y) * lighting.depth.x;
}

/// The depth (px) at pixel `p`, clamped to the target, from its first
/// sample.
fn lighting_tap(p: vec2<i32>) -> f32 {
    let q = clamp(p, vec2<i32>(0), lighting_size() - vec2<i32>(1));
    return lighting_px(lighting_load(q, 0u));
}

@fragment
fn fs_lighting(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(floor(frag.xy));
    // The pixel's covered samples and its nearest depth: a pixel no
    // series drew is left as it is.
    let n = lighting_samples();
    var covered = 0u;
    var nearest = 1.0;
    for (var s = 0u; s < n; s = s + 1u) {
        let z = lighting_load(p, s);
        if (z < 1.0) {
            covered = covered + 1u;
            nearest = min(nearest, z);
        }
    }
    if (covered == 0u) {
        discard;
    }
    let coverage = f32(covered) / f32(n);
    let dc = lighting_px(nearest);

    var ink = 0.0;
    let r = lighting.radii.x;
    if (r > 0.0) {
        let threshold = lighting.radii.w;
        for (var k = 0u; k < LIGHTING_AXES; k = k + 1u) {
            let o = vec2<i32>(round(lighting_axis(k) * r));
            let ahead = lighting_tap(p + o) - dc;
            let back = lighting_tap(p - o) - dc;
            // The step to one side beyond the slope the other side shows.
            let step = max(ahead - abs(back), back - abs(ahead));
            ink = max(ink, smoothstep(threshold, 2.0 * threshold, step));
        }
        ink = ink * lighting.depth.z * coverage;
    }

    var ao = 1.0;
    let radius = lighting.radii.y;
    if (radius > 0.0) {
        var occlusion = 0.0;
        for (var j = 0u; j < LIGHTING_RINGS; j = j + 1u) {
            let rr = radius * (f32(j) + 1.0) / f32(LIGHTING_RINGS);
            for (var k = 0u; k < LIGHTING_RING_AXES; k = k + 1u) {
                // Each ring turned by a fraction of an axis step from the one
                // before, so the rings sample distinct directions.
                let a = (f32(k) + f32(j) / f32(LIGHTING_RINGS)) * 3.14159265 / f32(LIGHTING_RING_AXES);
                let o = vec2<i32>(round(vec2<f32>(cos(a), sin(a)) * rr));
                let behind = dc - 0.5 * (lighting_tap(p + o) + lighting_tap(p - o));
                let near = smoothstep(0.05 * rr, rr, behind);
                let reach = 1.0 - smoothstep(2.0 * radius, 6.0 * radius, behind);
                occlusion = occlusion + near * reach;
            }
        }
        occlusion = occlusion / f32(LIGHTING_RINGS * LIGHTING_RING_AXES);
        ao = 1.0 - lighting.radii.z * clamp(occlusion * 2.0, 0.0, 1.0);
    }

    // Blended `One, OneMinusSrcAlpha` on colour and `Zero, One` on alpha:
    // colour = outline·ink + composite·(1 − ink·a)·ao, alpha kept.
    let c = lighting.outline_color;
    let keep = (1.0 - ink * c.a) * ao;
    return vec4<f32>(c.rgb * ink, 1.0 - keep);
}

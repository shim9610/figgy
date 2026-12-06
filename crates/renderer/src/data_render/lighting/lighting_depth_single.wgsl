// ── Lighting post pass: depth input, single-sample target (#564) ────────────
//
// The panel composite's depth-stencil, read through its depth aspect. A
// single-sample target has one depth per pixel. The twin for a
// multisampled target is `lighting_depth_multi.wgsl`; a renderer compiles
// the one its target's sample count needs.
@group(0) @binding(0) var lighting_depth: texture_depth_2d;

/// The depth samples of one pixel.
fn lighting_samples() -> u32 {
    return 1u;
}

/// Depth sample `s` of pixel `p` (inside the texture).
fn lighting_load(p: vec2<i32>, s: u32) -> f32 {
    return textureLoad(lighting_depth, p, 0);
}

/// The depth texture's size in pixels.
fn lighting_size() -> vec2<i32> {
    return vec2<i32>(textureDimensions(lighting_depth));
}

// ── Lighting post pass: depth input, multisampled target (#564) ─────────────
//
// The panel composite's multisampled depth-stencil, read through its depth
// aspect sample by sample (`textureLoad` with a sample index). The sample
// count is the device target's (`textureNumSamples`), never a host value.
// The twin for a single-sample target is `lighting_depth_single.wgsl`.
@group(0) @binding(0) var lighting_depth: texture_depth_multisampled_2d;

/// The depth samples of one pixel.
fn lighting_samples() -> u32 {
    return textureNumSamples(lighting_depth);
}

/// Depth sample `s` of pixel `p` (inside the texture).
fn lighting_load(p: vec2<i32>, s: u32) -> f32 {
    return textureLoad(lighting_depth, p, i32(s));
}

/// The depth texture's size in pixels.
fn lighting_size() -> vec2<i32> {
    return vec2<i32>(textureDimensions(lighting_depth));
}

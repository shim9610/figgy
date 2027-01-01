// The average of a panel's four 1-sample passes (#978, four_pass.rs): what
// the resolve of a 4x MSAA target computes, one layer per sample.

@group(0) @binding(0) var passes: texture_2d_array<f32>;

@vertex
fn four_pass_vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    // One triangle over the whole target.
    let x = f32((index << 1u) & 2u);
    let y = f32(index & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

@fragment
fn four_pass_fs(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    // The layers hold the panel two pixels in (centre::PASS_MARGIN).
    let texel = vec2<i32>(position.xy) + vec2<i32>(2, 2);
    let sum = (textureLoad(passes, texel, 0, 0) + textureLoad(passes, texel, 1, 0))
        + (textureLoad(passes, texel, 2, 0) + textureLoad(passes, texel, 3, 0));
    return sum * 0.25;
}

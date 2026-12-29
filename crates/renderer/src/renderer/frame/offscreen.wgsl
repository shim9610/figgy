// The blit of a chart drawn offscreen (#987): on a browser that refuses a
// viewport reaching past the attachment, a chart is drawn whole into a
// texture of its own size, and the paint copies only the part on the
// target. The viewport is that visible part, so it never leaves the
// attachment; each fragment reads the texel under it, `position - origin`,
// where `origin` is the texture's corner in target pixels, which may lie
// left of or above the target. The origin rides in the draw's first
// instance, each coordinate biased by 32768 into 16 bits, so the blit
// needs no buffer. The texture holds premultiplied colour, blended over
// the target as the chart's own draws are.

struct OffscreenOut {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) origin: vec2<i32>,
};

@group(0) @binding(0) var offscreen_chart: texture_2d<f32>;

@vertex
fn offscreen_vs(
    @builtin(vertex_index) index: u32,
    @builtin(instance_index) packed: u32,
) -> OffscreenOut {
    // One triangle over the viewport: (-1,-1), (3,-1), (-1,3).
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: OffscreenOut;
    out.position = vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
    out.origin = vec2<i32>(i32(packed & 0xffffu), i32(packed >> 16u)) - vec2<i32>(32768, 32768);
    return out;
}

@fragment
fn offscreen_fs(in: OffscreenOut) -> @location(0) vec4<f32> {
    return textureLoad(offscreen_chart, vec2<i32>(in.position.xy) - in.origin, 0);
}

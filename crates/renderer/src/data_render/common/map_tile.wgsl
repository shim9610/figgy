// Map tiles (#699): the tile arena, the per-draw records and the reads of
// an FGM payload in place. The arena holds each resident tile's payload as
// the importer wrote it (`crates/model/MAP.md`); nothing is unpacked on the
// CPU. Every offset below is the format's own.

struct MapGlobals {
    // The frame's size in physical pixels.
    size: vec2<f32>,
    // 1 when the target stores sRGB (the colours are converted to linear).
    srgb: u32,
    _pad: u32,
    // The background, straight alpha, sRGB-encoded.
    background: vec4<f32>,
}

// One draw: one section of one tile, placed by the host-side camera.
struct MapDraw {
    // The tile's unbuffered top-left corner, frame-local physical pixels,
    // relative to the eye (computed in f64 on the CPU).
    origin: vec2<f32>,
    // The tile's edge in physical pixels.
    size: f32,
    // The tile's buffer as a fraction of its edge (FGM header `buffer`).
    buffer: f32,
    // The first word of the tile's payload in the arena.
    base: u32,
    // The section's index in the payload's section table.
    section: u32,
    // The style's index; `MAP_BACKGROUND` draws the background.
    style: u32,
    _pad: u32,
    // The pixels the draw may cover, frame-local: x0, y0, x1, y1 (whole
    // pixels; the tile's rounded edges, shared with its neighbours).
    clip: vec4<f32>,
}

struct MapStyle {
    fill: vec4<f32>,
    line: vec4<f32>,
    point: vec4<f32>,
    // Line half-width and point radius in physical pixels.
    sizes: vec4<f32>,
}

const MAP_BACKGROUND: u32 = 0xffffffffu;

@group(0) @binding(0) var<uniform> map_globals: MapGlobals;
@group(0) @binding(1) var<storage, read> map_arena: array<u32>;
@group(0) @binding(2) var<storage, read> map_draws: array<MapDraw>;
@group(0) @binding(3) var<storage, read> map_styles: array<MapStyle>;

// A section's streams as word offsets into the arena, and their widths.
struct MapSection {
    // 1 fill, 2 line, 3 point (FGM section kind).
    kind: u32,
    vertex_count: u32,
    vertices: u32,
    indices: u32,
    index_width: u32,
    items: u32,
    item_width: u32,
    starts: u32,
}

// The section table entry of draw `d`: the header is 8 words, an entry 16.
fn map_section(d: MapDraw) -> MapSection {
    let e = d.base + 8u + 16u * d.section;
    let widths = map_arena[e + 1u];
    var s: MapSection;
    s.kind = widths & 0xffu;
    s.vertex_count = map_arena[e + 2u];
    s.index_width = (widths >> 8u) & 0xffu;
    s.item_width = (widths >> 16u) & 0xffu;
    s.vertices = d.base + map_arena[e + 6u] / 4u;
    s.indices = d.base + map_arena[e + 7u] / 4u;
    s.items = d.base + map_arena[e + 8u] / 4u;
    s.starts = d.base + map_arena[e + 9u] / 4u;
    return s;
}

// Element `i` of a stream of 2- or 4-byte values starting at word `start`.
fn map_narrow(start: u32, width: u32, i: u32) -> u32 {
    if width == 4u {
        return map_arena[start + i];
    }
    let word = map_arena[start + i / 2u];
    return (word >> (16u * (i & 1u))) & 0xffffu;
}

// Vertex `i` of section `s`, frame-local physical pixels: the u16 pair is
// quantized over the tile widened by its buffer (FGM `dequantize`).
fn map_vertex(d: MapDraw, s: MapSection, i: u32) -> vec2<f32> {
    let q = unpack2x16unorm(map_arena[s.vertices + i]);
    let t = q * (1.0 + 2.0 * d.buffer) - vec2<f32>(d.buffer, d.buffer);
    return d.origin + t * d.size;
}

// Clip space of a frame-local physical pixel position.
fn map_clip(p: vec2<f32>) -> vec4<f32> {
    let ndc = p / map_globals.size * 2.0 - vec2<f32>(1.0, 1.0);
    return vec4<f32>(ndc.x, -ndc.y, 0.0, 1.0);
}

// Whether the pixel whose centre is at frame-local `p` lies in `clip`.
// Decided once per pixel, so a pixel at a tile seam belongs to exactly one
// tile at every sample count (a scissor alone is applied per sample by some
// implementations).
fn map_inside(p: vec2<f32>, clip: vec4<f32>) -> bool {
    return all(p >= clip.xy) && all(p < clip.zw);
}

// A clip position every vertex of a skipped primitive shares: the
// primitive has no area and draws nothing.
const MAP_SKIPPED: vec4<f32> = vec4<f32>(2.0, 2.0, 0.0, 1.0);

// The premultiplied output of straight-alpha sRGB-encoded `color` at
// `coverage`, in the target's encoding.
fn map_output(color: vec4<f32>, coverage: f32) -> vec4<f32> {
    var rgb = color.rgb;
    if map_globals.srgb == 1u {
        rgb = select(pow((rgb + 0.055) / 1.055, vec3<f32>(2.4)), rgb / 12.92, rgb <= vec3<f32>(0.04045));
    }
    let a = color.a * clamp(coverage, 0.0, 1.0);
    return vec4<f32>(rgb * a, a);
}

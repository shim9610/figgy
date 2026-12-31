// Map tiles (#699): the tile arena, the per-draw records and the reads of
// an FGM payload in place. The arena holds each resident tile's payload as
// the importer wrote it (`crates/model/MAP.md`); nothing is unpacked on the
// CPU. Every offset below is the format's own.

struct MapGlobals {
    // The frame's size in physical pixels.
    size: vec2<f32>,
    // The selected feature: its layer plus one (0: none) and its id.
    selected: vec2<u32>,
    // The background, premultiplied, in the target's encoding.
    background: vec4<f32>,
    // The selected feature's highlight, premultiplied, in the target's
    // encoding.
    highlight: vec4<f32>,
    // x: how much wider (each side, physical pixels) the highlight draws a
    // line or point than its style; y: how much wider a pick takes them;
    // z: how much taller than wide the world is drawn (1 unless a linked
    // chart stretches the map, #699 phase 4).
    widen: vec4<f32>,
    // The colour bar (#1041): its z range as hi/lo pairs, x and y the
    // lower bound, z and w the upper, already log10 on a log bar.
    ramp_range: vec4<f32>,
    // x: the ramp's stop count; y: flags (`MAP_RAMP_LOG`,
    // `MAP_TARGET_SRGB`); z: the word of `map_values` where its stops start.
    ramp_info: vec4<u32>,
    // The colour bar's `nan_color`, premultiplied, in the target's
    // encoding: a feature coloured by value that has none.
    nan_color: vec4<f32>,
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
    // The section's streams as words of the arena (the tile's payload base
    // plus the FGM offsets), read from its table entry on the CPU. A fill's
    // outline draws no triangles: there `indices` holds its edge flags
    // when the section has them (`widths` byte 3).
    vertices: u32,
    indices: u32,
    items: u32,
    starts: u32,
    // The FGM section kind, index width and item width in bytes 0, 1, 2;
    // byte 3 is 1 when `indices` holds the outline's edge flags.
    widths: u32,
    vertex_count: u32,
    // The style's index; `MAP_BACKGROUND` draws the background.
    style: u32,
    // The section's item features as a word of the arena.
    features: u32,
    // The pixels the draw may cover, frame-local: x0, y0, x1, y1 (whole
    // pixels; the tile's rounded edges, shared with its neighbours).
    clip: vec4<f32>,
}

// Colours premultiplied, in the target's encoding (converted on the CPU).
struct MapStyle {
    fill: vec4<f32>,
    line: vec4<f32>,
    point: vec4<f32>,
    // Line half-width and point radius in physical pixels; z holds the
    // archive layer's index (`bitcast<u32>`).
    sizes: vec4<f32>,
}

const MAP_BACKGROUND: u32 = 0xffffffffu;

// The part word of a map pick (`map::pick`): a feature's geometry or
// marker, or its label's text.
const MAP_PICK_GEOMETRY: u32 = 0u;
const MAP_PICK_LABEL: u32 = 1u;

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
    // A fill outline's edge flags as a word of the arena; 0: none, every
    // edge is stroked.
    edges: u32,
}

// The section of draw `d`.
fn map_section(d: MapDraw) -> MapSection {
    var s: MapSection;
    s.kind = d.widths & 0xffu;
    s.index_width = (d.widths >> 8u) & 0xffu;
    s.item_width = (d.widths >> 16u) & 0xffu;
    s.vertex_count = d.vertex_count;
    s.vertices = d.vertices;
    s.indices = d.indices;
    s.items = d.items;
    s.starts = d.starts;
    s.edges = select(0u, d.indices, (d.widths >> 24u) != 0u);
    return s;
}

// Whether ring edge `j` of a fill section with edge flags (from vertex `j`
// to the next of its ring) is stroked: its flag is clear
// (`crates/model/MAP.md`). `w` is the flag word of edge `k`, read already.
fn map_edge_stroked_near(s: MapSection, w: u32, k: u32, j: u32) -> bool {
    var word = w;
    if j / 32u != k / 32u {
        word = map_arena[s.edges + j / 32u];
    }
    return ((word >> (j % 32u)) & 1u) == 0u;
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
// quantized over the tile widened by its buffer (FGM `dequantize`). The
// stretch scales positions only: strokes and point circles are widened
// after it, so they stay round.
fn map_vertex(d: MapDraw, s: MapSection, i: u32) -> vec2<f32> {
    let q = unpack2x16unorm(map_arena[s.vertices + i]);
    let t = q * (1.0 + 2.0 * d.buffer) - vec2<f32>(d.buffer, d.buffer);
    return d.origin + t * (d.size * vec2<f32>(1.0, map_globals.widen.z));
}

// The layer-wide feature id of vertex `i` of draw `d`'s section: its item
// (a point section has item width 0: vertex `i` is item `i`), then the
// item's feature (`crates/model/MAP.md`).
fn map_feature(d: MapDraw, s: MapSection, i: u32) -> u32 {
    var item = i;
    if s.item_width != 0u {
        item = map_narrow(s.items, s.item_width, i);
    }
    return map_arena[d.features + item];
}

// The archive layer draw `d`'s style draws.
fn map_layer(d: MapDraw) -> u32 {
    return bitcast<u32>(map_styles[d.style].sizes.z);
}

// Whether vertex `i` of draw `d`'s section belongs to the selected feature.
fn map_is_selected(d: MapDraw, s: MapSection, i: u32) -> bool {
    return map_globals.selected.x == map_layer(d) + 1u
        && map_globals.selected.y == map_feature(d, s, i);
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

// A fragment's output: the premultiplied colour (`MapStyle`) at `coverage`.
fn map_output(premultiplied: vec4<f32>, coverage: f32) -> vec4<f32> {
    return premultiplied * clamp(coverage, 0.0, 1.0);
}

// The corner `c` (0..6) of a quad as two triangles: x along, y across.
fn map_quad_corner(c: u32) -> vec2<f32> {
    let xs = array<f32, 6>(0.0, 1.0, 1.0, 0.0, 1.0, 0.0);
    let ys = array<f32, 6>(0.0, 0.0, 1.0, 0.0, 1.0, 1.0);
    return vec2<f32>(xs[c], ys[c]);
}

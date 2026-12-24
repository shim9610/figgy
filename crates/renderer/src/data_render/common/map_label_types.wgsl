// Map labels (#699 phase 5): the records the label passes share. A label
// candidate is one label of one label section in view (`MapDraw` records
// after the tile draws); the gather pass measures it, the sort orders the
// candidates, the place pass keeps the ones that fit, and the draw reads
// the kept ones (`map_label.wgsl`, `map_label_place.wgsl`).

struct MapLabelGlobals {
    // The data area, frame-local physical pixels: x0, y0, x1, y1. A label
    // is placed only when its box lies inside it.
    area: vec4<f32>,
    // x: the collision grid's cell edge in physical pixels; y: the font
    // size the atlas was baked at; z: a tile's edge in logical pixels at
    // its own level; w: the distance field's reach in atlas texels.
    constants: vec4<f32>,
    // x: the first label record in `map_draws`; y: how many there are;
    // z: the candidate count; w: the sorted length (a power of two).
    counts: vec4<u32>,
    // x: grid columns; y: grid rows; z: words per grid row.
    grid: vec4<u32>,
}

// A label style (`MapLabelStyle`), four `vec4<f32>` of `map_label_styles`.
struct MapLabelStyle {
    // Premultiplied, in the target's encoding.
    fill: vec4<f32>,
    halo: vec4<f32>,
    // x: the font size, y: the halo width, z: the marker radius (0: no
    // marker), w: the gap between a marker and its text; physical pixels.
    sizes: vec4<f32>,
    // x: bit 0 when the label pass draws point markers; y: the style's
    // first offset in `map_label_styles`, z: its offset count; w: the
    // style's placement rank (lower places first).
    info: vec4<u32>,
}

// One baked label in the atlas (`CellGpu`).
struct MapLabelCell {
    // x0, y0, x1, y1 in atlas texels.
    rect: vec4<f32>,
    // The text's advance width and ink height, in texels.
    text: vec2<f32>,
    // The baseline and the ascent above it, from the cell's top.
    baseline: f32,
    ascent: f32,
}

// A measured candidate, and a kept label.
struct MapLabelCandidate {
    // The space it takes: x0, y0, x1, y1, frame-local physical pixels.
    box: vec4<f32>,
    // The anchor (a point label's marker centre).
    anchor: vec2<f32>,
    // The text's centre.
    center: vec2<f32>,
    // The text's direction (unit; east for points and areas).
    dir: vec2<f32>,
    cell: u32,
    // Its label record in `map_draws`, and its label in that section.
    record: u32,
    k: u32,
    // Bit 0: the label pass draws its point marker.
    flags: u32,
    _pad: vec2<u32>,
}

// The kept labels, after the indirect draw's arguments.
struct MapLabelPlaced {
    // Vertex count, instance count (the kept labels), first vertex, first
    // instance.
    args: vec4<u32>,
    items: array<MapLabelCandidate>,
}

const MAP_LABEL_NO_CELL: u32 = 0xffffffffu;
const MAP_LABEL_MARKER: u32 = 1u;

// Label style `i`: four entries of `map_label_styles`, which each module
// binds (read-only storage, `vec4<f32>` entries).
fn map_label_style(i: u32) -> MapLabelStyle {
    let b = 4u * i;
    return MapLabelStyle(
        map_label_styles[b],
        map_label_styles[b + 1u],
        map_label_styles[b + 2u],
        bitcast<vec4<u32>>(map_label_styles[b + 3u]),
    );
}

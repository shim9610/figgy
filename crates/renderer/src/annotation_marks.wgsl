// The annotation layer's marks (#603): every placed part of the layer, drawn
// in placement order by one instanced draw. CPU twin of the pieces:
// `annotation_marks::Piece` (48 B).
//
// The CPU turns each part into outlines in layer pixels (a stroke through
// tiny-skia's own dasher and stroker, the code the CPU raster ran) and bins
// each outline's edges into 16 x 16 px tiles. A piece is one of:
//
// - kind 0, a solid run: whole tiles inside an outline, its colour as is;
// - kind 1, a coverage tile: the outline's edges that cross it, clipped to
//   it, and the winding each of its pixel rows has from the edges to its
//   left (`rows`); the pixel's coverage is the non-zero area coverage of
//   the outline over the pixel's square;
// - kind 2, a text block: one cell of the CPU-baked text atlas, one texel
//   per pixel, premultiplied as the raster baked it;
// - kind 3, a picture (#830): its chain of box-filtered levels in the atlas,
//   sampled bilinearly in the level whose texels are closest to the
//   screen's pixels without being fewer (`color` holds the picture's whole
//   rectangle, `data.w` its first level's width and height, 16 bits each).
//
// The layer is drawn with premultiplied alpha blending, so the parts compose
// as they did on the CPU canvas, and the canvas over the frame.

struct Piece {
    /// The piece's rectangle in layer pixels: (x0, y0, x1, y1).
    rect: vec4<f32>,
    /// The premultiplied colour of kinds 0 and 1; a picture's whole
    /// rectangle (x0, y0, x1, y1) for kind 3.
    color: vec4<f32>,
    /// (kind, then by kind: edge start, edge count, first row's winding
    /// for kind 1; the cell's atlas texel x and y for kind 2; the chain's
    /// atlas texel x and y and its first level's size for kind 3).
    data: vec4<u32>,
};

struct MarkLayer {
    /// The layer's size in pixels, the viewport it is drawn into.
    size: vec2<f32>,
    pad: vec2<f32>,
};

@group(0) @binding(0) var<uniform> layer: MarkLayer;
@group(0) @binding(1) var<storage, read> pieces: array<Piece>;
/// Each coverage tile's edges in layer pixels: (x0, y0, x1, y1).
@group(0) @binding(2) var<storage, read> edges: array<vec4<f32>>;
/// Each coverage tile's winding per pixel row, from the edges to its left.
@group(0) @binding(3) var<storage, read> rows: array<f32>;
@group(0) @binding(4) var atlas: texture_2d<f32>;

struct MarkOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) piece: u32,
};

@vertex
fn vs_mark(@builtin(vertex_index) vid: u32, @builtin(instance_index) iid: u32) -> MarkOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 1.0),
    );
    let rect = pieces[iid].rect;
    let local = mix(rect.xy, rect.zw, corners[vid % 6u]);
    var out: MarkOut;
    out.pos = vec4<f32>(
        local.x / layer.size.x * 2.0 - 1.0,
        1.0 - local.y / layer.size.y * 2.0,
        0.0,
        1.0,
    );
    out.local = local;
    out.piece = iid;
    return out;
}

@fragment
fn fs_mark(in: MarkOut) -> @location(0) vec4<f32> {
    let piece = pieces[in.piece];
    let px = floor(in.local);
    let kind = piece.data.x;
    if (kind == 0u) {
        return piece.color;
    }
    if (kind == 2u) {
        let texel = vec2<i32>(piece.data.yz) + vec2<i32>(px - piece.rect.xy);
        return textureLoad(atlas, texel, 0);
    }
    if (kind == 3u) {
        return image_sample(piece, in.local);
    }
    let row = u32(max(px.y - piece.rect.y, 0.0));
    var winding = rows[piece.data.w + row];
    let end = piece.data.y + piece.data.z;
    for (var k = piece.data.y; k < end; k = k + 1u) {
        winding = winding + edge_cover(edges[k], px);
    }
    return piece.color * min(abs(winding), 1.0);
}

/// The levels of a chain whose first level is `size`: down to one texel on
/// the longer side. CPU twin: `annotation_image::level_count`.
fn image_level_count(size: vec2<u32>) -> u32 {
    return 32u - countLeadingZeros(max(max(size.x, size.y), 1u));
}

/// Level `level`'s size. CPU twin: `annotation_image::level_size`.
fn image_level_size(size: vec2<u32>, level: u32) -> vec2<u32> {
    return max(size >> vec2<u32>(level), vec2<u32>(1u));
}

/// Where level `level` lies in its block: level 0 at the corner, the later
/// ones in a column to its right. CPU twin: `image_level_origin`.
fn image_level_origin(size: vec2<u32>, level: u32) -> vec2<u32> {
    if (level == 0u) {
        return vec2<u32>(0u);
    }
    var y = 0u;
    for (var k = 1u; k < level; k = k + 1u) {
        y = y + image_level_size(size, k).y;
    }
    return vec2<u32>(size.x, y);
}

/// A picture's premultiplied colour at layer point `local` (a pixel's
/// centre): the level of `annotation_image::level_for` for the size the
/// picture is shown at, sampled bilinearly, its edge texels repeated.
fn image_sample(piece: Piece, local: vec2<f32>) -> vec4<f32> {
    let size = vec2<u32>(piece.data.w >> 16u, piece.data.w & 0xffffu);
    let full = piece.color;
    let shown = max(full.zw - full.xy, vec2<f32>(1e-6));
    let ratio = max(f32(size.x) / shown.x, f32(size.y) / shown.y);
    var level = 0u;
    if (ratio >= 2.0) {
        level = min(u32(floor(log2(ratio))), image_level_count(size) - 1u);
    }
    let dims = image_level_size(size, level);
    let corner = vec2<i32>(piece.data.yz + image_level_origin(size, level));
    let t = (local - full.xy) / shown * vec2<f32>(dims) - 0.5;
    let base = floor(t);
    let f = t - base;
    let last = vec2<i32>(dims) - 1;
    let a = clamp(vec2<i32>(base), vec2<i32>(0), last);
    let b = clamp(vec2<i32>(base) + 1, vec2<i32>(0), last);
    let c00 = textureLoad(atlas, corner + a, 0);
    let c10 = textureLoad(atlas, corner + vec2<i32>(b.x, a.y), 0);
    let c01 = textureLoad(atlas, corner + vec2<i32>(a.x, b.y), 0);
    let c11 = textureLoad(atlas, corner + b, 0);
    return mix(mix(c00, c10, f.x), mix(c01, c11, f.x), f.y);
}

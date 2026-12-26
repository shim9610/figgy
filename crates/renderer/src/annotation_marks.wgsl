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
//   per pixel, premultiplied as the raster baked it.
//
// The layer is drawn with premultiplied alpha blending, so the parts compose
// as they did on the CPU canvas, and the canvas over the frame.

struct Piece {
    /// The piece's rectangle in layer pixels: (x0, y0, x1, y1).
    rect: vec4<f32>,
    /// The premultiplied colour of kinds 0 and 1.
    color: vec4<f32>,
    /// (kind, then by kind: edge start, edge count, first row's winding
    /// for kind 1; the cell's atlas texel x and y for kind 2).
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
/// exact for a straight edge. A part wholly right or wholly left of the
/// pixel covers all or none of it without a division, and the division
/// takes the part's ends in order, so no backend's arithmetic can turn the
/// common cases into a remainder (#603: Metal smeared one row to the tile's
/// end).
fn edge_cover(e: vec4<f32>, px: vec2<f32>) -> f32 {
    let lo = max(min(e.y, e.w), px.y);
    let hi = min(max(e.y, e.w), px.y + 1.0);
    if (!(hi > lo)) {
        return 0.0;
    }
    let span = e.w - e.y;
    let xa = mix(e.x, e.z, (lo - e.y) / span);
    let xb = mix(e.x, e.z, (hi - e.y) / span);
    let a = px.x + 1.0 - xa;
    let b = px.x + 1.0 - xb;
    let near = min(a, b);
    let far = max(a, b);
    var right: f32;
    if (near >= 1.0) {
        right = 1.0;
    } else if (far <= 0.0) {
        right = 0.0;
    } else if (far - near < 1e-4) {
        right = clamp(0.5 * (a + b), 0.0, 1.0);
    } else {
        right = (ramp_integral(far) - ramp_integral(near)) / (far - near);
    }
    return select(-1.0, 1.0, span > 0.0) * (hi - lo) * right;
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
    let row = u32(max(px.y - piece.rect.y, 0.0));
    var winding = rows[piece.data.w + row];
    let end = piece.data.y + piece.data.z;
    for (var k = piece.data.y; k < end; k = k + 1u) {
        winding = winding + edge_cover(edges[k], px);
    }
    return piece.color * min(abs(winding), 1.0);
}

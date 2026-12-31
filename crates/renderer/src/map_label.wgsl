// Map label draws (#699 phase 5): the labels the place pass kept
// (`map_label_place.wgsl`), one instance each, drawn with one indirect
// call after the tile draws. Twelve vertices per label: its point marker
// (when the label pass draws it, `MapLabelStyle::info`), then its text, a
// quad over its atlas cell. The cell is a signed distance field, so one
// bake serves every font size, halo and scale.

@group(1) @binding(0) var label_atlas: texture_2d<f32>;
@group(1) @binding(1) var label_sampler: sampler;
@group(1) @binding(2) var<storage, read> label_cells: array<MapLabelCell>;
@group(1) @binding(3) var<storage, read> map_label_styles: array<vec4<f32>>;
@group(1) @binding(4) var<storage, read> label_placed: MapLabelPlaced;
@group(1) @binding(5) var<uniform> label_globals: MapLabelGlobals;

struct MapLabelOut {
    @builtin(position) position: vec4<f32>,
    // Frame-local physical pixels.
    @location(0) local: vec2<f32>,
    // The atlas position (text only).
    @location(1) uv: vec2<f32>,
    // Premultiplied: the marker's or the text's colour, and the halo's.
    @location(2) @interpolate(flat) fill: vec4<f32>,
    @location(3) @interpolate(flat) halo: vec4<f32>,
    // Marker: its centre and radius. Text: physical pixels per texel and
    // the halo width.
    @location(4) @interpolate(flat) shape: vec4<f32>,
    // 0 marker, 1 text.
    @location(5) @interpolate(flat) kind: u32,
    @location(6) @interpolate(flat) id: vec2<u32>,
}

// The quad's margin past a marker's radius, for its antialiasing.
const MAP_LABEL_MARKER_MARGIN_PX: f32 = 2.0;

// Vertex `vi` of kept label `ii`, `widen` pixels wider for a pick.
fn map_label_vertex(vi: u32, ii: u32, widen: f32) -> MapLabelOut {
    var out: MapLabelOut;
    let p = label_placed.items[ii];
    let d = map_draws[p.record];
    let s = map_section(d);
    let style = map_label_style(d.style);
    let feature = map_arena[d.features + p.k];
    out.id = vec2<u32>(map_layer(d) + 1u, feature);
    let selected = map_globals.selected.x == out.id.x && map_globals.selected.y == feature;
    let corner = map_quad_corner(vi % 6u);
    if vi < 6u {
        if (p.flags & MAP_LABEL_MARKER) == 0u {
            out.position = MAP_SKIPPED;
            return out;
        }
        // The point's own radius and colour, mapped by its feature's
        // value where the style maps them (#1041).
        let base = map_point_radius(d.style, feature, style.sizes.z);
        if base < 0.0 {
            out.position = MAP_SKIPPED;
            return out;
        }
        let radius = base + widen;
        let q = p.anchor + (corner * 2.0 - vec2<f32>(1.0, 1.0)) * (radius + MAP_LABEL_MARKER_MARGIN_PX);
        out.position = map_clip(q);
        out.local = q;
        out.fill = map_mapped_color(MAP_KIND_POINT, d.style, feature, map_styles[d.style].point);
        out.shape = vec4<f32>(p.anchor, radius, 0.0);
        out.kind = 0u;
        return out;
    }
    let cell = label_cells[p.cell];
    let texel = style.sizes.x / label_globals.constants.y;
    let extent = cell.rect.zw - cell.rect.xy;
    // The cell's padding: the ink starts this many texels from its left
    // and top edges.
    let pad = cell.baseline - cell.ascent;
    let local = (corner * extent - vec2<f32>(pad, pad) - cell.text * 0.5) * texel;
    let normal = vec2<f32>(-p.dir.y, p.dir.x);
    let q = p.center + p.dir * local.x + normal * local.y;
    out.position = map_clip(q);
    out.local = q;
    out.uv = (cell.rect.xy + corner * extent) / vec2<f32>(textureDimensions(label_atlas));
    out.fill = style.fill;
    out.halo = select(style.halo, map_globals.highlight, selected);
    // The selected label's halo shows even when its style has none.
    let halo = select(style.sizes.y, max(style.sizes.y, map_globals.widen.x * 2.0), selected);
    // A halo reaches at most as far as the field does.
    let reach = label_globals.constants.w * texel - 0.5;
    out.shape = vec4<f32>(texel, min(halo, reach), 0.0, 0.0);
    out.kind = 1u;
    return out;
}

@vertex
fn vs_label(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> MapLabelOut {
    return map_label_vertex(vi, ii, 0.0);
}

@fragment
fn fs_label(in: MapLabelOut) -> @location(0) vec4<f32> {
    if in.kind == 0u {
        let dist = length(in.local - in.shape.xy) - in.shape.z;
        return map_output(in.fill, 0.5 - dist);
    }
    let v = textureSampleLevel(label_atlas, label_sampler, in.uv, 0.0).r;
    let dist = (v - 0.5) * 2.0 * label_globals.constants.w * in.shape.x;
    let ink = clamp(dist + 0.5, 0.0, 1.0);
    let halo = clamp(dist + in.shape.y + 0.5, 0.0, 1.0);
    return in.fill * ink + in.halo * (halo * (1.0 - ink));
}

// Picking: a kept label takes its feature over its whole text cell and
// its marker, widened by `MapGlobals::widen.y`.
@vertex
fn vs_label_pick(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> MapLabelOut {
    return map_label_vertex(vi, ii, map_globals.widen.y);
}

@fragment
fn fs_label_pick(in: MapLabelOut) -> @location(0) vec4<u32> {
    if in.kind == 0u && length(in.local - in.shape.xy) > in.shape.z + 0.5 {
        discard;
    }
    // The text is the label's handle; the marker is its point.
    return vec4<u32>(in.id, select(MAP_PICK_GEOMETRY, MAP_PICK_LABEL, in.kind == 1u), 0u);
}

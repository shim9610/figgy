// The map chart's draws (#699): fills, lines and points pulled from the
// tile arena (`map_tile.wgsl`). Every draw is one section of one tile; the
// draw is clipped to its tile's own pixels (by its scissor, and per pixel
// in the fragment stage), so the geometry a tile carries in its buffer
// never draws twice.

struct MapOut {
    @builtin(position) position: vec4<f32>,
    // Frame-local physical pixels.
    @location(0) local: vec2<f32>,
    // The premultiplied colour in the target's encoding (`MapStyle`).
    @location(1) @interpolate(flat) color: vec4<f32>,
    // Lines: the segment's length (x). Points: the centre (xy).
    @location(2) @interpolate(flat) shape: vec4<f32>,
    // Lines: the half-width. Points: the radius.
    @location(3) @interpolate(flat) extent: f32,
    // The draw's pixels (`MapDraw::clip`).
    @location(4) @interpolate(flat) clip: vec4<f32>,
    // Lines: the far end of the segment before and of the one after, in
    // the same item (`map_segment`), in the segment's own frame.
    @location(5) @interpolate(flat) neighbours: vec4<f32>,
    // Lines: bit 0 when the segment before exists, bit 1 the one after.
    @location(6) @interpolate(flat) joins: u32,
}

// A fill's vertex: no shape.
struct MapFillOut {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) color: vec4<f32>,
    @location(4) @interpolate(flat) clip: vec4<f32>,
}

// An opaque line's or a point's vertex: `MapOut` without the joins.
struct MapLineOut {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) color: vec4<f32>,
    @location(2) @interpolate(flat) shape: vec4<f32>,
    @location(3) @interpolate(flat) extent: f32,
    @location(4) @interpolate(flat) clip: vec4<f32>,
}

// Fill triangles, and the background (a triangle over the whole frame).
@vertex
fn vs_fill(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> MapFillOut {
    var out: MapFillOut;
    let d = map_draws[ii];
    out.clip = d.clip;
    if d.style == MAP_BACKGROUND {
        let corner = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
        let p = corner * map_globals.size;
        out.position = map_clip(p);
        out.local = p;
        out.color = map_globals.background;
        return out;
    }
    let s = map_section(d);
    let i = map_narrow(s.indices, s.index_width, vi);
    let p = map_vertex(d, s, i);
    out.position = map_clip(p);
    out.local = p;
    out.color = map_mapped_color(MAP_KIND_FILL, d.style, map_feature(d, s, i), map_styles[d.style].fill);
    return out;
}

// Every fragment entry has a `_clipped` twin for multisampled targets,
// which also discards a pixel outside the draw's clip (`map_inside`): some
// implementations apply the scissor per sample, so a tile's buffered
// geometry would reach a neighbour's pixel at a seam. A single-sampled
// target relies on the per-draw scissor and skips the test.
@fragment
fn fs_fill(in: MapFillOut) -> @location(0) vec4<f32> {
    return in.color;
}

@fragment
fn fs_fill_clipped(in: MapFillOut) -> @location(0) vec4<f32> {
    if !map_inside(in.local, in.clip) {
        discard;
    }
    return in.color;
}

// The vertices of segment `k` of a line draw and of its neighbours in the
// same item: `a`-`b` is the segment, `prev`-`a` the one before it and
// `b`-`next` the one after, where they exist (`has`: x for the one before,
// y for the one after). A line section's item is an open run: vertex `k`
// starts a segment when vertex `k + 1` is in its item. A fill section's item is
// one ring (`crates/model/MAP.md`), drawn as its outline: every vertex
// starts a segment and the last closes the ring, except the edges a clip
// made (`map_edge_stroked_near`), which draw nothing and, with `joins`, are
// no neighbour.
struct MapSegment {
    valid: bool,
    a: u32,
    b: u32,
    prev: u32,
    next: u32,
    has: vec2<bool>,
}

fn map_segment(s: MapSection, k: u32, joins: bool) -> MapSegment {
    var g: MapSegment;
    let item = map_narrow(s.items, s.item_width, k);
    g.a = k;
    if s.kind == 1u {
        // A ring: indices wrap from its last vertex to its first.
        let first = map_arena[s.starts + item];
        let end = map_arena[s.starts + item + 1u];
        g.b = select(k + 1u, first, k + 1u == end);
        g.prev = select(k - 1u, end - 1u, k == first);
        g.next = select(g.b + 1u, first, g.b + 1u == end);
        g.valid = true;
        g.has = vec2<bool>(true, true);
        if s.edges != 0u {
            // One word holds this edge's flag and, but at a word's or a
            // ring's end, its neighbours'. Only the join test reads the
            // neighbours.
            let w = map_arena[s.edges + k / 32u];
            g.valid = ((w >> (k % 32u)) & 1u) == 0u;
            if joins {
                g.has = vec2<bool>(
                    map_edge_stroked_near(s, w, k, g.prev),
                    map_edge_stroked_near(s, w, k, g.b),
                );
            }
        }
        return g;
    }
    // A run: the draw covers vertices 0 to n - 2, so k + 1 exists.
    g.valid = map_narrow(s.items, s.item_width, k + 1u) == item;
    g.b = k + 1u;
    g.prev = k - 1u;
    g.next = k + 2u;
    g.has = vec2<bool>(
        k > 0u && map_narrow(s.items, s.item_width, k - 1u) == item,
        k + 2u < s.vertex_count && map_narrow(s.items, s.item_width, k + 2u) == item,
    );
    return g;
}

// Six vertices per segment (`map_segment`). The quad covers the segment's
// capsule (round caps, so consecutive segments join round) and its
// antialiasing fringe. With `joins` (a translucent line) the vertex also
// carries the neighbouring segments' far ends, and the fragment stage gives
// the pixels two consecutive capsules share to one of them, so the line is
// not darker at its joins; an opaque line looks the same blended once or
// twice and skips that work (`vs_line`, `vs_line_joined`).
// `widen` adds to the style's half-width (a highlight's or a pick's).
fn map_line_vertex(vi: u32, ii: u32, joins: bool, widen: f32) -> MapOut {
    var out: MapOut;
    let d = map_draws[ii];
    out.clip = d.clip;
    let s = map_section(d);
    let g = map_segment(s, vi / 6u, joins);
    if !g.valid {
        // A ring skips an edge wherever a clip cut it: its quad goes to the
        // edge's own start, with no area. Off the frame (`MAP_SKIPPED`), on
        // a CPU rasterizer the clipper would take those vertices' whole
        // batches, which costs a ring with many cut edges more than its
        // drawn edges; a run skips only its gaps between items.
        out.position = MAP_SKIPPED;
        if s.kind == 1u {
            out.position = map_clip(map_vertex(d, s, g.a));
        }
        return out;
    }
    let style = map_styles[d.style];
    let a = map_vertex(d, s, g.a);
    let b = map_vertex(d, s, g.b);
    let half = style.sizes.x + widen;
    let reach = half + 1.0;
    let delta = b - a;
    let len = length(delta);
    let u = select(vec2<f32>(1.0, 0.0), delta / len, len > 1e-6);
    let n = vec2<f32>(-u.y, u.x);
    let c = map_quad_corner(vi % 6u);
    let along = mix(-reach, len + reach, c.x);
    let across = mix(-reach, reach, c.y);
    let p = a + u * along + n * across;
    out.position = map_clip(p);
    out.local = p;
    out.color = map_mapped_color(MAP_KIND_LINE, d.style, map_feature(d, s, g.a), style.line);
    out.shape = vec4<f32>(a, b);
    out.extent = half;
    if joins {
        if g.has.x {
            out.neighbours = vec4<f32>(map_vertex(d, s, g.prev), out.neighbours.zw);
            out.joins = 1u;
        }
        if g.has.y {
            out.neighbours = vec4<f32>(out.neighbours.xy, map_vertex(d, s, g.next));
            out.joins = out.joins | 2u;
        }
    }
    return out;
}

@vertex
fn vs_line(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> MapLineOut {
    let v = map_line_vertex(vi, ii, false, 0.0);
    return MapLineOut(v.position, v.local, v.color, v.shape, v.extent, v.clip);
}

@vertex
fn vs_line_joined(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> MapOut {
    return map_line_vertex(vi, ii, true, 0.0);
}

// The distance from `p` to the segment `a`-`b`.
fn map_segment_distance(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-12), 0.0, 1.0);
    return length(pa - ba * h);
}

// How much nearer a later segment must be to take a pixel of a join.
const MAP_JOIN_MARGIN_PX: f32 = 0.01;

fn map_line_fragment(in: MapLineOut) -> vec4<f32> {
    let dist = map_segment_distance(in.local, in.shape.xy, in.shape.zw);
    return map_output(in.color, in.extent + 0.5 - dist);
}

@fragment
fn fs_line(in: MapLineOut) -> @location(0) vec4<f32> {
    return map_line_fragment(in);
}

@fragment
fn fs_line_clipped(in: MapLineOut) -> @location(0) vec4<f32> {
    if !map_inside(in.local, in.clip) {
        discard;
    }
    return map_line_fragment(in);
}

// A translucent line: a pixel nearer the segment before (or as near) or
// nearer the segment after belongs to that segment, so each pixel of a join
// is drawn once. Near a tie the earlier segment keeps the pixel, by a
// margin wider than the difference between two draws' interpolated
// positions.
fn map_line_joined_fragment(in: MapOut) -> vec4<f32> {
    var keep = 1.0;
    let a = in.shape.xy;
    let b = in.shape.zw;
    let dist = map_segment_distance(in.local, a, b);
    if (in.joins & 1u) != 0u
        && map_segment_distance(in.local, in.neighbours.xy, a) <= dist + MAP_JOIN_MARGIN_PX {
        keep = 0.0;
    }
    if (in.joins & 2u) != 0u
        && map_segment_distance(in.local, b, in.neighbours.zw) < dist - MAP_JOIN_MARGIN_PX {
        keep = 0.0;
    }
    return map_output(in.color, in.extent + 0.5 - dist) * keep;
}

@fragment
fn fs_line_joined(in: MapOut) -> @location(0) vec4<f32> {
    return map_line_joined_fragment(in);
}

@fragment
fn fs_line_joined_clipped(in: MapOut) -> @location(0) vec4<f32> {
    if !map_inside(in.local, in.clip) {
        discard;
    }
    return map_line_joined_fragment(in);
}

// The quad's margin past a point's radius, for its antialiasing.
const MAP_POINT_MARGIN_PX: f32 = 2.0;

// Six vertices per point: a round marker, `widen` pixels past its radius
// (a highlight's or a pick's): its style's, or its feature's value through
// the size map (#1041). A point without a value draws nothing.
fn map_point_vertex(vi: u32, ii: u32, widen: f32) -> MapLineOut {
    var out: MapLineOut;
    let d = map_draws[ii];
    out.clip = d.clip;
    let s = map_section(d);
    let style = map_styles[d.style];
    let k = vi / 6u;
    let f = map_feature(d, s, k);
    let base = map_point_radius(d.style, f, style.sizes.y);
    if base < 0.0 {
        out.position = MAP_SKIPPED;
        return out;
    }
    let center = map_vertex(d, s, k);
    let radius = base + widen;
    let reach = radius + MAP_POINT_MARGIN_PX;
    let c = map_quad_corner(vi % 6u) * 2.0 - vec2<f32>(1.0, 1.0);
    let p = center + c * reach;
    out.position = map_clip(p);
    out.local = p;
    out.color = map_mapped_color(MAP_KIND_POINT, d.style, f, style.point);
    out.shape = vec4<f32>(center, 0.0, 0.0);
    out.extent = radius;
    return out;
}

@vertex
fn vs_point(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> MapLineOut {
    return map_point_vertex(vi, ii, 0.0);
}

fn map_point_fragment(in: MapLineOut) -> vec4<f32> {
    let dist = length(in.local - in.shape.xy) - in.extent;
    return map_output(in.color, 0.5 - dist);
}

@fragment
fn fs_point(in: MapLineOut) -> @location(0) vec4<f32> {
    return map_point_fragment(in);
}

@fragment
fn fs_point_clipped(in: MapLineOut) -> @location(0) vec4<f32> {
    if !map_inside(in.local, in.clip) {
        discard;
    }
    return map_point_fragment(in);
}

// The selected feature's highlight (`MapConfig::highlight`), drawn after
// every layer: its lines, its fills' outlines and its points again, wider
// by `MapGlobals::widen.x`, in the highlight colour. Every other feature's
// primitives are skipped in the vertex stage, so the highlight shows in
// every tile and level that holds the feature. The fragment stages are the
// opaque line's and the point's.
@vertex
fn vs_line_highlight(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> MapLineOut {
    let d = map_draws[ii];
    if !map_is_selected(d, map_section(d), vi / 6u) {
        var skipped: MapLineOut;
        skipped.position = MAP_SKIPPED;
        return skipped;
    }
    let v = map_line_vertex(vi, ii, false, map_globals.widen.x);
    return MapLineOut(v.position, v.local, map_globals.highlight, v.shape, v.extent, v.clip);
}

@vertex
fn vs_point_highlight(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> MapLineOut {
    let d = map_draws[ii];
    if !map_is_selected(d, map_section(d), vi / 6u) {
        var skipped: MapLineOut;
        skipped.position = MAP_SKIPPED;
        return skipped;
    }
    var out = map_point_vertex(vi, ii, map_globals.widen.x);
    out.color = map_globals.highlight;
    return out;
}

// Picking: the draws again into a single-sampled `Rg32Uint` target, which
// takes the feature on top at a pixel (the layer plus one, and the
// feature's id; 0 where nothing is drawn). Lines and points are widened by
// `MapGlobals::widen.y`, so a pointer near a thin line takes it.
struct MapPickOut {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) id: vec2<u32>,
    @location(2) @interpolate(flat) shape: vec4<f32>,
    @location(3) @interpolate(flat) extent: f32,
}

// The pick id of vertex `i` of draw `d`'s section.
fn map_pick_id(d: MapDraw, s: MapSection, i: u32) -> vec2<u32> {
    return vec2<u32>(map_layer(d) + 1u, map_feature(d, s, i));
}

@vertex
fn vs_fill_pick(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> MapPickOut {
    var out: MapPickOut;
    let d = map_draws[ii];
    let s = map_section(d);
    let i = map_narrow(s.indices, s.index_width, vi);
    let p = map_vertex(d, s, i);
    out.position = map_clip(p);
    out.local = p;
    out.id = map_pick_id(d, s, i);
    return out;
}

@fragment
fn fs_fill_pick(in: MapPickOut) -> @location(0) vec4<u32> {
    return vec4<u32>(in.id, MAP_PICK_GEOMETRY, 0u);
}

@vertex
fn vs_line_pick(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> MapPickOut {
    var out: MapPickOut;
    let v = map_line_vertex(vi, ii, false, map_globals.widen.y);
    let d = map_draws[ii];
    out.position = v.position;
    out.local = v.local;
    out.id = map_pick_id(d, map_section(d), vi / 6u);
    out.shape = v.shape;
    out.extent = v.extent;
    return out;
}

@fragment
fn fs_line_pick(in: MapPickOut) -> @location(0) vec4<u32> {
    if map_segment_distance(in.local, in.shape.xy, in.shape.zw) > in.extent + 0.5 {
        discard;
    }
    return vec4<u32>(in.id, MAP_PICK_GEOMETRY, 0u);
}

@vertex
fn vs_point_pick(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> MapPickOut {
    var out: MapPickOut;
    let v = map_point_vertex(vi, ii, map_globals.widen.y);
    let d = map_draws[ii];
    out.position = v.position;
    out.local = v.local;
    out.id = map_pick_id(d, map_section(d), vi / 6u);
    out.shape = v.shape;
    out.extent = v.extent;
    return out;
}

@fragment
fn fs_point_pick(in: MapPickOut) -> @location(0) vec4<u32> {
    if length(in.local - in.shape.xy) > in.extent + 0.5 {
        discard;
    }
    return vec4<u32>(in.id, MAP_PICK_GEOMETRY, 0u);
}

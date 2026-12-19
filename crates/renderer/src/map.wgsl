// The map chart's draws (#699): fills, lines and points pulled from the
// tile arena (`map_tile.wgsl`). Every draw is one section of one tile; the
// draw is clipped to its tile's own pixels (by its scissor, and per pixel
// in the fragment stage), so the geometry a tile carries in its buffer
// never draws twice.

struct MapOut {
    @builtin(position) position: vec4<f32>,
    // Frame-local physical pixels.
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) color: vec4<f32>,
    // Lines: the segment's ends. Points: the centre (xy).
    @location(2) @interpolate(flat) shape: vec4<f32>,
    // Lines: the half-width. Points: the radius.
    @location(3) @interpolate(flat) extent: f32,
    // The draw's pixels (`MapDraw::clip`).
    @location(4) @interpolate(flat) clip: vec4<f32>,
    // Lines: the far end of the segment before and of the one after, in
    // the same item (`map_segment`).
    @location(5) @interpolate(flat) neighbours: vec4<f32>,
    // Lines: bit 0 when the segment before exists, bit 1 the one after.
    @location(6) @interpolate(flat) joins: u32,
}

// Fill triangles, and the background (a triangle over the whole frame).
@vertex
fn vs_fill(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> MapOut {
    var out: MapOut;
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
    let p = map_vertex(d, s, map_narrow(s.indices, s.index_width, vi));
    out.position = map_clip(p);
    out.local = p;
    out.color = map_styles[d.style].fill;
    return out;
}

@fragment
fn fs_fill(in: MapOut) -> @location(0) vec4<f32> {
    if !map_inside(in.local, in.clip) {
        discard;
    }
    return map_output(in.color, 1.0);
}

// The corner `c` (0..6) of a quad as two triangles: x along, y across.
fn map_quad_corner(c: u32) -> vec2<f32> {
    let xs = array<f32, 6>(0.0, 1.0, 1.0, 0.0, 1.0, 0.0);
    let ys = array<f32, 6>(0.0, 0.0, 1.0, 0.0, 1.0, 1.0);
    return vec2<f32>(xs[c], ys[c]);
}

// The vertices of segment `k` of a line draw and of its neighbours in the
// same item: `a`-`b` is the segment, `prev`-`a` the one before it and
// `b`-`next` the one after, where they exist (`has`: x for the one before,
// y for the one after). A line section's item is an open run: vertex `k`
// starts a segment when vertex `k + 1` is in its item. A fill section's item is
// one ring (`crates/model/MAP.md`), drawn as its outline: every vertex
// starts a segment and the last closes the ring.
struct MapSegment {
    valid: bool,
    a: u32,
    b: u32,
    prev: u32,
    next: u32,
    has: vec2<bool>,
}

fn map_segment(s: MapSection, k: u32) -> MapSegment {
    var g: MapSegment;
    let item = map_narrow(s.items, s.item_width, k);
    g.a = k;
    if s.kind == 1u {
        // A ring: indices wrap from its last vertex to its first.
        let first = map_arena[s.starts + item];
        let end = map_arena[s.starts + item + 1u];
        g.valid = true;
        g.b = select(k + 1u, first, k + 1u == end);
        g.prev = select(k - 1u, end - 1u, k == first);
        g.next = select(g.b + 1u, first, g.b + 1u == end);
        g.has = vec2<bool>(true, true);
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
// antialiasing fringe; the fragment stage gives the pixels two consecutive
// capsules share to one of them, so a translucent line is not darker at
// its joins.
@vertex
fn vs_line(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> MapOut {
    var out: MapOut;
    let d = map_draws[ii];
    out.clip = d.clip;
    let s = map_section(d);
    let g = map_segment(s, vi / 6u);
    if !g.valid {
        out.position = MAP_SKIPPED;
        return out;
    }
    let style = map_styles[d.style];
    let a = map_vertex(d, s, g.a);
    let b = map_vertex(d, s, g.b);
    let half = style.sizes.x;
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
    out.color = style.line;
    out.shape = vec4<f32>(a, b);
    out.extent = half;
    // An opaque line looks the same blended once or twice: only a
    // translucent one pays for the joins.
    if style.line.a < 1.0 {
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

// The distance from `p` to the segment `a`-`b`.
fn map_segment_distance(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-12), 0.0, 1.0);
    return length(pa - ba * h);
}

// How much nearer a later segment must be to take a pixel of a join.
const MAP_JOIN_MARGIN_PX: f32 = 0.01;

@fragment
fn fs_line(in: MapOut) -> @location(0) vec4<f32> {
    if !map_inside(in.local, in.clip) {
        discard;
    }
    let a = in.shape.xy;
    let b = in.shape.zw;
    let dist = map_segment_distance(in.local, a, b);
    // A pixel nearer the segment before (or as near) or nearer the segment
    // after belongs to that segment: each pixel of a join is drawn once.
    // Near a tie the earlier segment keeps the pixel, by a margin wider
    // than the difference between two draws' interpolated positions.
    if (in.joins & 1u) != 0u
        && map_segment_distance(in.local, in.neighbours.xy, a) <= dist + MAP_JOIN_MARGIN_PX {
        discard;
    }
    if (in.joins & 2u) != 0u
        && map_segment_distance(in.local, b, in.neighbours.zw) < dist - MAP_JOIN_MARGIN_PX {
        discard;
    }
    return map_output(in.color, in.extent + 0.5 - dist);
}

// The quad's margin past a point's radius, for its antialiasing.
const MAP_POINT_MARGIN_PX: f32 = 2.0;

// Six vertices per point: a round marker.
@vertex
fn vs_point(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> MapOut {
    var out: MapOut;
    let d = map_draws[ii];
    out.clip = d.clip;
    let s = map_section(d);
    let style = map_styles[d.style];
    let center = map_vertex(d, s, vi / 6u);
    let radius = style.sizes.y;
    let reach = radius + MAP_POINT_MARGIN_PX;
    let c = map_quad_corner(vi % 6u) * 2.0 - vec2<f32>(1.0, 1.0);
    let p = center + c * reach;
    out.position = map_clip(p);
    out.local = p;
    out.color = style.point;
    out.shape = vec4<f32>(center, 0.0, 0.0);
    out.extent = radius;
    return out;
}

@fragment
fn fs_point(in: MapOut) -> @location(0) vec4<f32> {
    if !map_inside(in.local, in.clip) {
        discard;
    }
    let dist = length(in.local - in.shape.xy) - in.extent;
    return map_output(in.color, 0.5 - dist);
}

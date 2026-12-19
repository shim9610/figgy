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

// Six vertices per segment: vertices k and k + 1 of the section, when both
// belong to one item. The quad covers the segment's capsule (round caps,
// so consecutive segments join round) and its antialiasing fringe.
@vertex
fn vs_line(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> MapOut {
    var out: MapOut;
    let d = map_draws[ii];
    out.clip = d.clip;
    let s = map_section(d);
    let k = vi / 6u;
    if map_narrow(s.items, s.item_width, k) != map_narrow(s.items, s.item_width, k + 1u) {
        out.position = MAP_SKIPPED;
        return out;
    }
    let style = map_styles[d.style];
    let a = map_vertex(d, s, k);
    let b = map_vertex(d, s, k + 1u);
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
    return out;
}

// The distance from `p` to the segment `a`-`b`.
fn map_segment_distance(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-12), 0.0, 1.0);
    return length(pa - ba * h);
}

@fragment
fn fs_line(in: MapOut) -> @location(0) vec4<f32> {
    if !map_inside(in.local, in.clip) {
        discard;
    }
    let dist = map_segment_distance(in.local, in.shape.xy, in.shape.zw);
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

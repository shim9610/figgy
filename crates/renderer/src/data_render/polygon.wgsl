// ── Polygon series (#650, SHADER_COMMON.md §5.35) ───────────────────────────
//
// Many filled polygons from columns. Polygon `p` is group `p` of a ragged
// column whose values are every vertex's x (its offsets are `u32` index
// lanes, §5.14); the y column holds every vertex's y, index-aligned with the
// ragged values. Inside a group a vertex that cannot be placed (NaN, or
// outside a logarithmic or probability axis' domain) ends a ring and the next
// vertex starts another; every ring closes from its last vertex to its first.
//
// One instance per polygon draws one quad over the polygon's box in the
// draw's pixel frame (`data_to_px`), grown by the stroke half width and one
// pixel of antialiasing fringe. The vertex stage walks the polygon to find
// the box; the fragment walks its edges once and gets, from that one loop,
// the exact area coverage of its pixel by every ring (`edge_cover`, §5.34),
// folded by the even-odd rule, and its distance to the nearest edge, which
// draws the outline with round joins. Nothing is written anywhere: the
// pixel positions, the box, the coverage and the colour are computed on
// every draw (CLAUDE.md rules 1 and 2). Instances draw in polygon order, so
// overlapping and nested polygons compose in painter's order.
//
// A polygon of many vertices is walked through its edge index (below): a
// pixel visits only the runs of vertices whose pixel box meets the square
// around it (a run wholly left of it adds its crossing of the pixel's row
// from its two ends, and a run under 1/16 pixel is drawn as its chord), so
// its cost follows the runs that pass the pixel plus one box test per run.
// The draw's cost is still the host's to budget (rule 10).
//
// CPU twin: `data_render/polygon.rs::PolygonParamsGpu` (`#[repr(C)]`, 80 B).
struct PolygonParams {
    /// The series colour, premultiplied: every polygon's under a single
    /// colouring, and the fallback of a category without an entry.
    series_premul: vec4<f32>,
    /// The outline colour, straight; a negative alpha strokes each polygon
    /// in its own colour.
    outline_color: vec4<f32>,
    /// x: f32-lane base of the ragged x values, y: of the y column, z: of
    /// the ragged offsets, w: polygons (the ragged column's groups).
    bases: vec4<u32>,
    /// x: lane base of the value or category column, y: the colouring
    /// (`POLYGON_COLOR_*`), z: vertices the ragged values and the y column
    /// both hold, w: rows the value or category column holds.
    color: vec4<u32>,
    /// x: fill opacity, y: outline half width in render pixels (0 for none),
    /// z: outline opacity, w: unused.
    look: vec4<f32>,
};

const POLYGON_COLOR_SINGLE: u32 = 0u;
const POLYGON_COLOR_VALUE: u32 = 1u;
const POLYGON_COLOR_CATEGORY: u32 = 2u;
/// `DataSelection.indices.x` of a picked polygon (`DATA_SELECTION_KIND_POLYGON`).
const DATA_SELECTION_KIND_POLYGON: u32 = 6u;
/// `DataSelection.indices.x` of a highlighted row set's polygons (#651,
/// SHADER_COMMON.md §5.39): `indices.y` is the set's `u32` lane base in the
/// pool; instance `i` outlines polygon `rows[i]`, read in place.
const DATA_SELECTION_KIND_POLYGON_ROWS: u32 = 9u;
/// `DataPickCandidate.kind` of a picked polygon (`DATA_PICK_KIND_POLYGON`).
const DATA_PICK_KIND_POLYGON: u32 = 6u;

@group(2) @binding(0) var<storage, read> polygon_pool: array<f32>;
@group(2) @binding(1) var<uniform> polygon: PolygonParams;

/// The colouring's parameters and its colours: the colourbar's ramp stops
/// under a value colouring, the category colours (straight RGBA) under a
/// category colouring (`value_map.rs::PointValueMapParamsGpu`).
struct PolygonColorMap {
    z_min: vec2<f32>,
    z_max: vec2<f32>,
    size_domain_min: vec2<f32>,
    size_domain_max: vec2<f32>,
    size_px: vec2<f32>,
    flags: u32,
    stop_count: u32,
    nan_color_premul: vec4<f32>,
};

const POLYGON_VALUE_MAP_LOG_Z: u32 = 4u;

@group(2) @binding(2) var<uniform> polygon_color_map: PolygonColorMap;
@group(2) @binding(3) var<storage, read> polygon_color_stops: array<vec4<f32>>;

// ── Edge index (#650) ───────────────────────────────────────────────────────
//
// Built on every draw and pick, in the draw's pixel frame, by the two
// compute entries at the end of this module, and dropped after: nothing is
// kept on the CPU (rules 1 and 2). The series' vertices are cut into runs:
// chunks of `POLYGON_CHUNK` vertices, blocks of `POLYGON_BLOCK` and spans of
// `POLYGON_SPAN`. One entry per chunk, then one per block, then one per
// span, holds:
//
// - `bounds`: the pixel box of the run's placed vertices and of the vertex
//   after the run, so every edge that starts in the run lies inside it;
// - `links.x`: one past the run's last vertex that cannot be placed (0 for
//   none), the start of the ring that runs on past the run;
// - `links.y`: the run's first ring end, when no vertex before it in the run
//   ends a ring (`POLYGON_NO_END` for none): the one closing edge of the run
//   whose first vertex lies before the run;
// - `links.z`: the run's placed vertices.
//
// A walk of polygon `p` skips a run that lies wholly inside `p` (the vertex
// after it too) when the run's box misses the band of rows the pixel needs:
// every edge of the run lies outside the band and gives the pixel no area
// and no near distance, except the one closing edge `links.y`, which the
// walk adds itself. Skipping adds only exact zeros, so the coverage and the
// distances are those of the full walk.
struct PolygonIndexEntry {
    bounds: vec4<f32>,
    links: vec4<u32>,
};

const POLYGON_CHUNK: u32 = 32u;
const POLYGON_BLOCK: u32 = 1024u;
const POLYGON_SPAN: u32 = 32768u;
/// The largest run box, in pixels on each side, the walk draws as one edge.
const POLYGON_CHORD: f32 = 0.0625;
const POLYGON_NO_END: u32 = 0xffffffffu;

@group(2) @binding(4) var<storage, read> polygon_index: array<PolygonIndexEntry>;

@group(1) @binding(4) var<uniform> data_selection: DataSelection;

fn polygon_pair(base: u32, i: u32) -> vec2<f32> {
    let lanes = bitcast<u32>(polygon_pool[column_header_word(base)]);
    let j = column_value_word(base, lanes, i);
    return column_value(lanes, polygon_pool[j], polygon_pool[j + 1u]);
}

/// Offset `i` of the ragged column: a `u32` index lane.
fn polygon_offset(i: u32) -> u32 {
    let base = polygon.bases.z;
    let lanes = bitcast<u32>(polygon_pool[column_header_word(base)]);
    return bitcast<u32>(polygon_pool[column_value_word(base, lanes, i)]);
}

/// The vertices of polygon `p`: `[start, end)`, cut to the vertices both
/// columns hold.
fn polygon_range(p: u32) -> vec2<u32> {
    let end = min(polygon_offset(p + 1u), polygon.color.z);
    let start = min(polygon_offset(p), end);
    return vec2<u32>(start, end);
}

/// Vertex `i` in the draw's pixel frame, or a NaN-free flag that it cannot
/// be placed: `w` is 1 for a placed vertex.
fn polygon_vertex_px(t: Transform, i: u32) -> vec3<f32> {
    let xv = polygon_pair(polygon.bases.x, i);
    let yv = polygon_pair(polygon.bases.y, i);
    if (!sample_valid(t, xv, yv)) {
        return vec3<f32>(0.0);
    }
    let p = data_to_px(t, xv, yv);
    if (!sample_finite(p.x) || !sample_finite(p.y)) {
        return vec3<f32>(0.0);
    }
    return vec3<f32>(p, 1.0);
}

/// The runs of `size` vertices over the series' vertices.
fn polygon_runs(size: u32) -> u32 {
    let n = polygon.color.z;
    return n / size + select(0u, 1u, n % size != 0u);
}

/// The chunks of the series: the blocks' entries follow theirs.
fn polygon_chunks() -> u32 {
    return polygon_runs(POLYGON_CHUNK);
}

/// The blocks of the series: the spans' entries follow theirs.
fn polygon_blocks() -> u32 {
    return polygon_runs(POLYGON_BLOCK);
}

/// The entry and the size of the largest run that starts at vertex `i`,
/// lies wholly inside `range` with the vertex after it, and is not yet
/// open (`open` holds where the opened span, block and chunk end), or
/// `size` 0 for none. Only a chunk boundary can start a run.
fn polygon_run_at(i: u32, range: vec2<u32>, open: vec3<u32>, chunks: u32, spans_base: u32) -> vec2<u32> {
    if (i % POLYGON_CHUNK != 0u || i + POLYGON_CHUNK >= range.y || i < open.z) {
        return vec2<u32>(0u);
    }
    var run = vec2<u32>(i / POLYGON_CHUNK, POLYGON_CHUNK);
    if (i >= open.y && i % POLYGON_BLOCK == 0u && i + POLYGON_BLOCK < range.y) {
        run = vec2<u32>(chunks + i / POLYGON_BLOCK, POLYGON_BLOCK);
        if (i >= open.x && i % POLYGON_SPAN == 0u && i + POLYGON_SPAN < range.y) {
            run = vec2<u32>(spans_base + i / POLYGON_SPAN, POLYGON_SPAN);
        }
    }
    return run;
}

/// Where `y` falls in the pixel row that starts at `row`, in 2^-24 of a
/// row, clamped to the row.
fn polygon_row_q(y: f32, row: f32) -> i32 {
    return i32(round(clamp(y - row, 0.0, 1.0) * 16777216.0));
}

/// The part of edge `e` inside the row of the pixel square at `corner`, in
/// 2^-24 of a row, signed like `edge_cover`, when the edge lies wholly left
/// of the pixel (it then covers the whole row's width); 0 otherwise. Such
/// parts sum as integers, so the parts of a run of edges wholly left of the
/// pixel telescope to the run's two ends exactly (`polygon_shade`).
fn polygon_left_cross(e: vec4<f32>, corner: vec2<f32>) -> i32 {
    if (max(e.x, e.z) > corner.x) {
        return 0;
    }
    return polygon_row_q(e.w, corner.y) - polygon_row_q(e.y, corner.y);
}

/// The summed signed area that edge `e` adds to the pixel square at
/// `corner` when it does not lie wholly left of it (`polygon_left_cross`
/// counts those).
fn polygon_cover(e: vec4<f32>, corner: vec2<f32>) -> f32 {
    if (max(e.x, e.z) <= corner.x) {
        return 0.0;
    }
    return edge_cover(e, corner);
}

/// [`polygon_shade`] over every edge of the vertices `range`, in order:
/// the walk of a polygon too short to hold a run of the edge index.
fn polygon_shade_all(t: Transform, range: vec2<u32>, centre: vec2<f32>) -> vec3<f32> {
    let corner = centre - vec2<f32>(0.5);
    var winding = 0.0;
    var cross = 0;
    var nearest = 3.0e38;
    var placed = 0u;
    var first = vec2<f32>(0.0);
    var prev = vec2<f32>(0.0);
    var ring = 0u;
    // One edge site per step, so the edge's arithmetic compiles once.
    for (var i = range.x; i <= range.y; i = i + 1u) {
        var v = vec3<f32>(0.0);
        if (i < range.y) {
            v = polygon_vertex_px(t, i);
        }
        var b = v.xy;
        var edge = false;
        if (v.z == 0.0) {
            // The ring ends: close it from its last vertex to its first.
            edge = ring >= 2u;
            b = first;
            ring = 0u;
        } else {
            placed = placed + 1u;
            if (ring == 0u) {
                first = b;
            } else {
                edge = true;
            }
            ring = ring + 1u;
        }
        if (edge) {
            let e = vec4<f32>(prev, b);
            winding = winding + polygon_cover(e, corner);
            cross = cross + polygon_left_cross(e, corner);
            nearest = min(nearest, polygon_segment_distance(centre, prev, b));
        }
        if (v.z != 0.0) {
            prev = v.xy;
        }
    }
    return vec3<f32>(winding + f32(cross) / 16777216.0, nearest, f32(placed));
}

/// The coverage the edges of polygon `p` give the pixel whose centre is
/// `centre`, and the distance from `centre` to the nearest edge when it is
/// at most `reach`: `x` is the summed signed area (the winding integrated
/// over the pixel), `y` the distance in pixels (some distance above `reach`
/// when no edge is that near), `z` the placed vertices.
fn polygon_shade(t: Transform, p: u32, centre: vec2<f32>, reach: f32) -> vec3<f32> {
    let range = polygon_range(p);
    // A polygon too short to hold a run walks every edge in the plain loop.
    let boundary = (range.x + POLYGON_CHUNK - 1u) / POLYGON_CHUNK * POLYGON_CHUNK;
    if (boundary + POLYGON_CHUNK >= range.y) {
        return polygon_shade_all(t, range, centre);
    }
    let corner = centre - vec2<f32>(0.5);
    // The rows an edge must reach to cover the pixel's row or to come
    // within `reach`, with one pixel to spare, and the columns likewise.
    let band = max(reach, 0.5) + 1.0;
    let row_lo = centre.y - band;
    let row_hi = centre.y + band;
    let column_lo = centre.x - band;
    let column_hi = centre.x + band;
    let chunks = polygon_chunks();
    let spans_base = chunks + polygon_blocks();
    var winding = 0.0;
    var cross = 0;
    var nearest = 3.0e38;
    var placed = 0u;
    // The first vertex of the ring the walk is in, and its position once
    // read.
    var first = range.x;
    var first_px = vec2<f32>(0.0);
    var first_at = POLYGON_NO_END;
    // Where the span, block and chunk the walk has opened end: it walks
    // inside them.
    var open = vec3<u32>(0u);
    // The vertex the last step read ahead.
    var ahead = vec3<f32>(0.0);
    var ahead_at = POLYGON_NO_END;
    var i = range.x;
    // Each step reads at most one vertex at each of three places and adds
    // at most one edge, so the walk is compiled once per read and once
    // per edge whatever path a step takes.
    loop {
        if (i >= range.y) {
            break;
        }
        // A run to skip or to open, or the vertex `i`.
        let run_at = polygon_run_at(i, range, open, chunks, spans_base);
        var step = 1u;
        var at = i;
        var closing = false;
        // A run of one ring that goes on past it, wholly left of the
        // pixel's columns, crosses the pixel's row as one edge from its
        // first vertex to the vertex after it, exactly
        // (`polygon_left_cross`). A run whose box is at most
        // `POLYGON_CHORD` pixels on each side is drawn as that one edge
        // too: the area between it and the run lies inside the box, less
        // than 1/256 of a pixel.
        var through = false;
        if (run_at.y != 0u) {
            let size = run_at.y;
            let run = polygon_index[run_at.x];
            let rows = run.bounds.w >= row_lo && run.bounds.y <= row_hi;
            let right = run.bounds.x > column_hi;
            let size_px = run.bounds.zw - run.bounds.xy;
            let tiny = max(size_px.x, size_px.y) <= POLYGON_CHORD;
            through = rows && !right && (run.bounds.z < column_lo || tiny)
                && run.links.x == 0u && run.links.y == POLYGON_NO_END;
            if (rows && !right && !through) {
                if (size == POLYGON_SPAN) {
                    open.x = i + size;
                } else if (size == POLYGON_BLOCK) {
                    open.y = i + size;
                } else {
                    open.z = i + size;
                }
                continue;
            }
            step = size;
            if (!through) {
                // Skipped: its edges give the pixel nothing but the
                // closing edge of a ring that started before it.
                placed = placed + run.links.z;
                at = run.links.y;
                closing = at != POLYGON_NO_END && first < at;
                if (!closing) {
                    first = max(first, run.links.x);
                    i = i + step;
                    continue;
                }
            }
        }
        var v = ahead;
        if (closing || ahead_at != i) {
            v = polygon_vertex_px(t, at);
        }
        var b = vec2<f32>(0.0);
        var edge = closing;
        if (!closing) {
            if (v.z == 0.0) {
                first = i + 1u;
                i = i + 1u;
                continue;
            }
            if (i == first) {
                first_px = v.xy;
                first_at = i;
            }
            placed = placed + step;
            var next = vec3<f32>(0.0);
            if (i + step < range.y) {
                next = polygon_vertex_px(t, i + step);
            }
            ahead = next;
            ahead_at = i + step;
            b = next.xy;
            edge = next.z != 0.0;
            // The ring ends: close it from its last vertex to its first.
            closing = !edge && first < i;
        }
        if (closing) {
            if (first_at != first) {
                first_px = polygon_vertex_px(t, first).xy;
                first_at = first;
            }
            b = first_px;
            edge = true;
        }
        if (edge) {
            let e = vec4<f32>(v.xy, b);
            winding = winding + polygon_cover(e, corner);
            cross = cross + polygon_left_cross(e, corner);
            nearest = min(nearest, polygon_segment_distance(centre, v.xy, b));
        }
        if (step > 1u) {
            // The skipped run's ring start carries past it.
            let run = polygon_index[run_at.x];
            first = max(first, run.links.x);
        }
        i = i + step;
    }
    return vec3<f32>(winding + f32(cross) / 16777216.0, nearest, f32(placed));
}

fn polygon_segment_distance(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let ab = b - a;
    let len2 = dot(ab, ab);
    var h = 0.0;
    if (len2 > 0.0) {
        h = clamp(dot(p - a, ab) / len2, 0.0, 1.0);
    }
    return length(p - (a + ab * h));
}

/// The even-odd coverage of a summed winding: 1 inside an odd number of
/// rings, 0 inside an even number, the fraction in between along an edge.
fn polygon_even_odd(winding: f32) -> f32 {
    let w = abs(winding);
    let f = w - 2.0 * floor(w * 0.5);
    return clamp(1.0 - abs(1.0 - f), 0.0, 1.0);
}

/// Polygon `p`'s colour, premultiplied.
fn polygon_color(p: u32) -> vec4<f32> {
    let mode = polygon.color.y;
    if (mode == POLYGON_COLOR_SINGLE) {
        return polygon.series_premul;
    }
    // A polygon past the colour column's rows (a later, shorter upload)
    // takes what a value that cannot be placed takes.
    if (p >= polygon.color.w) {
        if (mode == POLYGON_COLOR_VALUE) {
            return polygon_color_map.nan_color_premul;
        }
        return polygon.series_premul;
    }
    let value = polygon_pair(polygon.color.x, p);
    if (mode == POLYGON_COLOR_VALUE) {
        let t = ramp_t(
            value,
            polygon_color_map.z_min,
            polygon_color_map.z_max,
            (polygon_color_map.flags & POLYGON_VALUE_MAP_LOG_Z) != 0u,
        );
        let n = polygon_color_map.stop_count;
        if (t < 0.0 || n == 0u) {
            return polygon_color_map.nan_color_premul;
        }
        var c = polygon_color_stops[0];
        if (n >= 2u) {
            let segment = ramp_segment(t, n);
            let index = u32(segment.x);
            c = ramp_blend(polygon_color_stops[index], polygon_color_stops[index + 1u], segment.y);
        }
        return vec4<f32>(c.rgb * c.a, c.a);
    }
    // A category: the index rounded; none, NaN or past the table takes the
    // series colour.
    let k = value.x + value.y;
    if (!sample_finite(k) || k < -0.5 || k >= f32(polygon_color_map.stop_count) - 0.5) {
        return polygon.series_premul;
    }
    let c = polygon_color_stops[u32(round(k))];
    return vec4<f32>(c.rgb * c.a, c.a);
}

const POLYGON_HIDDEN: vec4<f32> = vec4<f32>(2.0, 2.0, 0.0, 1.0);

struct PolygonOut {
    @builtin(position) pos: vec4<f32>,
    /// The fragment's position in the draw's pixel frame.
    @location(0) px: vec2<f32>,
    @location(1) @interpolate(flat) polygon: u32,
};

/// One quad over polygon `p`'s box grown by `pad` pixels, or a hidden
/// vertex when fewer than three of its vertices can be placed.
fn polygon_quad(p: u32, vertex: u32, pad: f32, use_index: bool) -> PolygonOut {
    var out: PolygonOut;
    out.polygon = p;
    out.px = vec2<f32>(0.0);
    out.pos = POLYGON_HIDDEN;
    if (p >= polygon.bases.w) {
        return out;
    }
    let tf = transform;
    let range = polygon_range(p);
    // The box of the placed vertices: a run wholly inside the polygon
    // gives its box from the index (the vertex after it is the polygon's
    // too), the rest are read one by one.
    let chunks = polygon_chunks();
    let spans_base = chunks + polygon_blocks();
    // A polygon too short to hold a run reads every vertex.
    let boundary = (range.x + POLYGON_CHUNK - 1u) / POLYGON_CHUNK * POLYGON_CHUNK;
    let indexed = use_index && boundary + POLYGON_CHUNK < range.y;
    var lo = vec2<f32>(3.0e38);
    var hi = vec2<f32>(-3.0e38);
    var placed = 0u;
    var i = range.x;
    loop {
        if (i >= range.y) {
            break;
        }
        var run_at = vec2<u32>(0u);
        if (indexed) {
            run_at = polygon_run_at(i, range, vec3<u32>(0u), chunks, spans_base);
        }
        if (run_at.y != 0u) {
            let run = polygon_index[run_at.x];
            lo = min(lo, run.bounds.xy);
            hi = max(hi, run.bounds.zw);
            placed = placed + run.links.z;
            i = i + run_at.y;
            continue;
        }
        let v = polygon_vertex_px(tf, i);
        if (v.z != 0.0) {
            lo = min(lo, v.xy);
            hi = max(hi, v.xy);
            placed = placed + 1u;
        }
        i = i + 1u;
    }
    if (placed < 3u) {
        return out;
    }
    lo = lo - vec2<f32>(pad);
    hi = hi + vec2<f32>(pad);
    // Two triangles: (0, 1, 2) and (2, 1, 3) over the box's corners.
    var corner = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
    );
    let px = mix(lo, hi, corner[vertex % 6u]);
    out.px = px;
    out.pos = vec4<f32>(px * tf.pixel_to_ndc, 0.0, 1.0);
    return out;
}

// Each pass has two entries: the plain one walks every edge and never
// reads the edge index, so a series whose polygons hold no run compiles
// none of the indexed walk; the `_indexed` one walks through the index.

@vertex
fn vs_polygon(@builtin(instance_index) p: u32, @builtin(vertex_index) vertex: u32) -> PolygonOut {
    return polygon_quad(p, vertex, polygon.look.y + 1.0, false);
}

@vertex
fn vs_polygon_indexed(@builtin(instance_index) p: u32, @builtin(vertex_index) vertex: u32) -> PolygonOut {
    return polygon_quad(p, vertex, polygon.look.y + 1.0, true);
}

/// The fill and the outline of polygon `p` from its `shade`, premultiplied.
fn polygon_fill(p: u32, shade: vec3<f32>) -> vec4<f32> {
    if (shade.z < 3.0) {
        return vec4<f32>(0.0);
    }
    let own = polygon_color(p);
    let fill = own * (polygon_even_odd(shade.x) * clamp(polygon.look.x, 0.0, 1.0));
    let half = polygon.look.y;
    if (half <= 0.0) {
        return fill;
    }
    var stroke = own;
    if (polygon.outline_color.a >= 0.0) {
        let c = polygon.outline_color;
        stroke = vec4<f32>(c.rgb * c.a, c.a);
    }
    let cover = clamp(half + 0.5 - shade.y, 0.0, 1.0) * clamp(polygon.look.z, 0.0, 1.0);
    let s = stroke * cover;
    return s + fill * (1.0 - s.a);
}

/// The fill and the outline of the fragment's polygon, premultiplied.
@fragment
fn fs_polygon(in: PolygonOut) -> @location(0) vec4<f32> {
    let tf = transform;
    return polygon_fill(in.polygon, polygon_shade_all(tf, polygon_range(in.polygon), in.px));
}

@fragment
fn fs_polygon_indexed(in: PolygonOut) -> @location(0) vec4<f32> {
    let tf = transform;
    return polygon_fill(in.polygon, polygon_shade(tf, in.polygon, in.px, polygon.look.y + 1.0));
}

/// The selection's stroke width over the outline's, in render pixels.
fn polygon_selection_half() -> f32 {
    let width = data_selection.metrics.x;
    if (!sample_finite(width) || width <= 0.0) {
        return 0.0;
    }
    return polygon.look.y + width * 0.5;
}

/// The polygon instance `i` outlines: `i` for a picked polygon, row `i` of
/// the highlighted row set otherwise.
fn polygon_selection_row(i: u32) -> u32 {
    if (data_selection.indices.x != DATA_SELECTION_KIND_POLYGON_ROWS) {
        return i;
    }
    return bitcast<u32>(polygon_pool[data_selection.indices.y + i]);
}

@vertex
fn vs_polygon_selection(@builtin(instance_index) i: u32, @builtin(vertex_index) vertex: u32) -> PolygonOut {
    return polygon_quad(polygon_selection_row(i), vertex, polygon_selection_half() + 1.0, false);
}

@vertex
fn vs_polygon_selection_indexed(@builtin(instance_index) i: u32, @builtin(vertex_index) vertex: u32) -> PolygonOut {
    return polygon_quad(polygon_selection_row(i), vertex, polygon_selection_half() + 1.0, true);
}

/// Whether the selection strokes a polygon at all: the picked one, or each
/// highlighted one.
fn polygon_selection_drawn(half: f32) -> bool {
    let kind = data_selection.indices.x;
    return (kind == DATA_SELECTION_KIND_POLYGON || kind == DATA_SELECTION_KIND_POLYGON_ROWS) && half > 0.0;
}

/// The highlight's colour from the polygon's `shade`.
fn polygon_selection_stroke(shade: vec3<f32>, half: f32) -> vec4<f32> {
    if (shade.z < 3.0) {
        return vec4<f32>(0.0);
    }
    return data_selection.color_premul * clamp(half + 0.5 - shade.y, 0.0, 1.0);
}


/// The picked polygon's highlight, or each highlighted one's: a stroke along every ring in the
/// selection's colour, as wide as the outline plus the selection's outline
/// width.
@fragment
fn fs_polygon_selection(in: PolygonOut) -> @location(0) vec4<f32> {
    let half = polygon_selection_half();
    if (!polygon_selection_drawn(half)) {
        return vec4<f32>(0.0);
    }
    let tf = transform;
    return polygon_selection_stroke(polygon_shade_all(tf, polygon_range(in.polygon), in.px), half);
}

@fragment
fn fs_polygon_selection_indexed(in: PolygonOut) -> @location(0) vec4<f32> {
    let half = polygon_selection_half();
    if (!polygon_selection_drawn(half)) {
        return vec4<f32>(0.0);
    }
    let tf = transform;
    return polygon_selection_stroke(polygon_shade(tf, in.polygon, in.px, half + 1.0), half);
}

// ───── Typed data pick (compute entry) ──────────────────────────────────────
//
// `pick_polygon` answers the polygon under the cursor: one invocation per
// polygon tests the cursor in the draw's pixel frame, shading the
// one-pixel square around it as the fragment shades its pixel. A polygon with a fill answers where its
// even-odd coverage there is above one half (distance 0); its edges answer
// within the pick distance of the drawn outline's edge, or of the fill's
// boundary, with the distance past it. Of the answers the nearest wins, and on a tie the higher
// polygon, as it is drawn later and on top. Each workgroup folds its lanes
// into one partial; `pick_reduce_polygon` folds the partials.

const POLYGON_PICK_WORKGROUP_SIZE: u32 = 64u;

@group(1) @binding(1) var<uniform> data_pick_query: DataPickQuery;
@group(1) @binding(3) var<storage, read_write> data_pick_partials: array<DataPickCandidate>;
@group(1) @binding(8) var<storage, read_write> data_pick_output: DataPickCandidate;

var<workgroup> polygon_pick_shared: array<DataPickCandidate, POLYGON_PICK_WORKGROUP_SIZE>;

// Windows DX12: bounded per-invocation zeroing avoids aggregate DXIL stores.
// Keep this override paired with gpu_compile::workgroup_options.
override FIGGY_EXPLICIT_WORKGROUP_ZERO: bool = false;

fn figgy_zero_workgroup(local_index: u32) {
    if FIGGY_EXPLICIT_WORKGROUP_ZERO {
        polygon_pick_shared[local_index] = DataPickCandidate();
        workgroupBarrier();
    }
}

fn polygon_pick_invalid() -> DataPickCandidate {
    return DataPickCandidate(0u, data_pick_query.data.y, 0u, 0u, 0u, 0u, 0.0, 0u);
}

/// The cursor in the draw's pixel frame.
fn polygon_pick_cursor(t: Transform) -> vec2<f32> {
    return data_pick_query.cursor_ndc_t.xy / t.pixel_to_ndc;
}

/// The stroke half width the pick measures past, and the pick reach: the
/// edges answer within the reach of the drawn outline, or of the fill's
/// boundary, with the distance past the stroke's edge.
fn polygon_pick_reach() -> vec2<f32> {
    var half = 0.0;
    if (polygon.look.y > 0.0 && polygon.look.z > 0.0) {
        half = polygon.look.y;
    }
    return vec2<f32>(half, max(data_pick_query.limits.x, 0.0));
}

/// Polygon `p`'s answer from its `shade` at the cursor.
fn polygon_pick_answer(p: u32, shade: vec3<f32>, reach: vec2<f32>) -> DataPickCandidate {
    let half = reach.x;
    if (shade.z < 3.0) {
        return polygon_pick_invalid();
    }
    var distance = 3.0e38;
    if (polygon.look.x > 0.0 && polygon_even_odd(shade.x) > 0.5) {
        distance = 0.0;
    }
    if ((half > 0.0 || polygon.look.x > 0.0) && shade.y <= half + reach.y) {
        distance = min(distance, max(shade.y - half, 0.0));
    }
    if (distance > 1.0e38) {
        return polygon_pick_invalid();
    }
    return DataPickCandidate(1u, data_pick_query.data.y, DATA_PICK_KIND_POLYGON, p, 0u, 0u, distance, p);
}

/// Polygon `p`'s answer at `cursor` through the edge index (the oracle's).
fn polygon_pick_candidate(p: u32, cursor: vec2<f32>) -> DataPickCandidate {
    let reach = polygon_pick_reach();
    let tf = transform;
    return polygon_pick_answer(p, polygon_shade(tf, p, cursor, reach.x + reach.y), reach);
}

fn polygon_pick_better(candidate: DataPickCandidate, incumbent: DataPickCandidate) -> bool {
    if (candidate.valid == 0u) {
        return false;
    }
    if (incumbent.valid == 0u) {
        return true;
    }
    if (candidate.distance_px != incumbent.distance_px) {
        return candidate.distance_px < incumbent.distance_px;
    }
    return candidate.index0 > incumbent.index0;
}

fn polygon_pick_fold(local_index: u32, best: DataPickCandidate) -> DataPickCandidate {
    polygon_pick_shared[local_index] = best;
    workgroupBarrier();
    for (var stride = POLYGON_PICK_WORKGROUP_SIZE / 2u; stride > 0u; stride = stride / 2u) {
        if (local_index < stride) {
            let candidate = polygon_pick_shared[local_index + stride];
            if (polygon_pick_better(candidate, polygon_pick_shared[local_index])) {
                polygon_pick_shared[local_index] = candidate;
            }
        }
        workgroupBarrier();
    }
    return polygon_pick_shared[0];
}

/// The polygon this invocation tests, or one past the polygons.
fn polygon_pick_index(local_index: u32, group: u32) -> u32 {
    return group * POLYGON_PICK_WORKGROUP_SIZE + local_index;
}

fn polygon_pick_store(local_index: u32, group: u32, best: DataPickCandidate) {
    let folded = polygon_pick_fold(local_index, best);
    if (local_index == 0u) {
        data_pick_partials[group] = folded;
    }
}

@compute @workgroup_size(64)
fn pick_polygon(
    @builtin(local_invocation_index) local_index: u32,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    figgy_zero_workgroup(local_index);
    let group = workgroup_id.x + workgroup_id.y * groups.x;
    let p = polygon_pick_index(local_index, group);
    var best = polygon_pick_invalid();
    if (p < polygon.bases.w) {
        let tf = transform;
        let shade = polygon_shade_all(tf, polygon_range(p), polygon_pick_cursor(tf));
        best = polygon_pick_answer(p, shade, polygon_pick_reach());
    }
    polygon_pick_store(local_index, group, best);
}

@compute @workgroup_size(64)
fn pick_polygon_indexed(
    @builtin(local_invocation_index) local_index: u32,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    figgy_zero_workgroup(local_index);
    let group = workgroup_id.x + workgroup_id.y * groups.x;
    let p = polygon_pick_index(local_index, group);
    var best = polygon_pick_invalid();
    if (p < polygon.bases.w) {
        let tf = transform;
        best = polygon_pick_candidate(p, polygon_pick_cursor(tf));
    }
    polygon_pick_store(local_index, group, best);
}

@compute @workgroup_size(64)
fn pick_reduce_polygon(@builtin(local_invocation_index) local_index: u32) {
    figgy_zero_workgroup(local_index);
    let count = arrayLength(&data_pick_partials);
    var best = polygon_pick_invalid();
    var index = local_index;
    while (index < count) {
        let candidate = data_pick_partials[index];
        if (polygon_pick_better(candidate, best)) {
            best = candidate;
        }
        index = index + POLYGON_PICK_WORKGROUP_SIZE;
    }
    let folded = polygon_pick_fold(local_index, best);
    if (local_index == 0u) {
        data_pick_output = folded;
    }
}

// ───── Edge index build (compute entry) ─────────────────────────────────────
//
// `polygon_index_build` writes one level of the index per dispatch: the
// chunks from their vertices, then each block from its chunks, then each
// span from its blocks. One entry serves the three levels so a first draw
// and a first pick compile one pipeline: the dispatch's depth names the
// level (`num_workgroups.z` is the level plus one) and only its last
// layer works, so the levels above the chunks dispatch two or three
// layers of their few workgroups. The draw and the pick record the three
// dispatches before they read the index, over the same transform they
// draw or pick with.

@group(2) @binding(5) var<storage, read_write> polygon_index_out: array<PolygonIndexEntry>;

const POLYGON_INDEX_WORKGROUP_SIZE: u32 = 64u;

/// Chunk `c`'s entry from its vertices and the vertex after it.
fn polygon_index_chunk(c: u32) {
    let n = polygon.color.z;
    let tf = transform;
    let start = c * POLYGON_CHUNK;
    let end = min(start + POLYGON_CHUNK, n);
    var lo = vec2<f32>(3.0e38);
    var hi = vec2<f32>(-3.0e38);
    var last_invalid = 0u;
    var first_end = POLYGON_NO_END;
    var placed = 0u;
    var seen_invalid = false;
    var prev_placed = false;
    // Past the last vertex counts as a vertex that cannot be placed.
    for (var i = start; i <= end; i = i + 1u) {
        var v = vec3<f32>(0.0);
        if (i < n) {
            v = polygon_vertex_px(tf, i);
        }
        if (v.z != 0.0) {
            lo = min(lo, v.xy);
            hi = max(hi, v.xy);
            if (i < end) {
                placed = placed + 1u;
            }
        } else {
            if (i < end) {
                last_invalid = i + 1u;
            }
            if (!seen_invalid && prev_placed) {
                first_end = i - 1u;
            }
            seen_invalid = true;
        }
        prev_placed = v.z != 0.0;
    }
    polygon_index_out[c] = PolygonIndexEntry(
        vec4<f32>(lo, hi),
        vec4<u32>(last_invalid, first_end, placed, 0u),
    );
}

/// Fold the runs `[start, end)` of the level below into entry `dst`.
fn polygon_index_fold(dst: u32, start: u32, end: u32) {
    var lo = vec2<f32>(3.0e38);
    var hi = vec2<f32>(-3.0e38);
    var last_invalid = 0u;
    var first_end = POLYGON_NO_END;
    var placed = 0u;
    var seen_invalid = false;
    for (var k = start; k < end; k = k + 1u) {
        let run = polygon_index_out[k];
        lo = min(lo, run.bounds.xy);
        hi = max(hi, run.bounds.zw);
        placed = placed + run.links.z;
        if (!seen_invalid && first_end == POLYGON_NO_END) {
            first_end = run.links.y;
        }
        if (run.links.x != 0u) {
            last_invalid = run.links.x;
            seen_invalid = true;
        }
    }
    polygon_index_out[dst] = PolygonIndexEntry(
        vec4<f32>(lo, hi),
        vec4<u32>(last_invalid, first_end, placed, 0u),
    );
}

@compute @workgroup_size(64)
fn polygon_index_build(
    @builtin(local_invocation_index) lid: u32,
    @builtin(workgroup_id) wid: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    let level = groups.z - 1u;
    if (wid.z != level) {
        return;
    }
    let k = (wid.x + wid.y * groups.x) * POLYGON_INDEX_WORKGROUP_SIZE + lid;
    let chunks = polygon_chunks();
    let blocks = polygon_blocks();
    if (level == 0u) {
        if (k < chunks) {
            polygon_index_chunk(k);
        }
    } else if (level == 1u) {
        let per = POLYGON_BLOCK / POLYGON_CHUNK;
        if (k < blocks) {
            polygon_index_fold(chunks + k, k * per, min(k * per + per, chunks));
        }
    } else {
        let per = POLYGON_SPAN / POLYGON_BLOCK;
        if (k < polygon_runs(POLYGON_SPAN)) {
            polygon_index_fold(chunks + blocks + k, chunks + k * per, chunks + min(k * per + per, blocks));
        }
    }
}

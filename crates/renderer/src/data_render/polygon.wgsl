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
// A fragment's cost is the polygon's edge count; the draw's cost is the
// sum over the visible polygons of their box pixels times their edges, the
// host's to budget (rule 10).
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

/// The coverage the edges of polygon `p` give the pixel whose centre is
/// `centre`, and the distance from `centre` to the nearest edge: `x` is
/// the summed signed area (the winding integrated over the pixel), `y`
/// the distance in pixels, `z` the placed vertices.
fn polygon_shade(t: Transform, p: u32, centre: vec2<f32>) -> vec3<f32> {
    let range = polygon_range(p);
    let corner = centre - vec2<f32>(0.5);
    var winding = 0.0;
    var nearest = 3.0e38;
    var placed = 0u;
    var first = vec2<f32>(0.0);
    var prev = vec2<f32>(0.0);
    var ring = 0u;
    for (var i = range.x; i <= range.y; i = i + 1u) {
        var v = vec3<f32>(0.0);
        if (i < range.y) {
            v = polygon_vertex_px(t, i);
        }
        if (v.z == 0.0) {
            // The ring ends: close it from its last vertex to its first.
            if (ring >= 2u) {
                winding = winding + edge_cover(vec4<f32>(prev, first), corner);
                nearest = min(nearest, polygon_segment_distance(centre, prev, first));
            }
            ring = 0u;
            continue;
        }
        let q = v.xy;
        placed = placed + 1u;
        if (ring == 0u) {
            first = q;
        } else {
            winding = winding + edge_cover(vec4<f32>(prev, q), corner);
            nearest = min(nearest, polygon_segment_distance(centre, prev, q));
        }
        prev = q;
        ring = ring + 1u;
    }
    return vec3<f32>(winding, nearest, f32(placed));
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
fn polygon_quad(p: u32, vertex: u32, pad: f32) -> PolygonOut {
    var out: PolygonOut;
    out.polygon = p;
    out.px = vec2<f32>(0.0);
    out.pos = POLYGON_HIDDEN;
    if (p >= polygon.bases.w) {
        return out;
    }
    let tf = transform;
    let range = polygon_range(p);
    var lo = vec2<f32>(3.0e38);
    var hi = vec2<f32>(-3.0e38);
    var placed = 0u;
    for (var i = range.x; i < range.y; i = i + 1u) {
        let v = polygon_vertex_px(tf, i);
        if (v.z != 0.0) {
            lo = min(lo, v.xy);
            hi = max(hi, v.xy);
            placed = placed + 1u;
        }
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

@vertex
fn vs_polygon(@builtin(instance_index) p: u32, @builtin(vertex_index) vertex: u32) -> PolygonOut {
    return polygon_quad(p, vertex, polygon.look.y + 1.0);
}

/// The fill and the outline of the fragment's polygon, premultiplied.
@fragment
fn fs_polygon(in: PolygonOut) -> @location(0) vec4<f32> {
    let tf = transform;
    let shade = polygon_shade(tf, in.polygon, in.px);
    if (shade.z < 3.0) {
        return vec4<f32>(0.0);
    }
    let own = polygon_color(in.polygon);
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
    return polygon_quad(polygon_selection_row(i), vertex, polygon_selection_half() + 1.0);
}

/// The picked polygon's highlight, or each highlighted one's: a stroke along every ring in the
/// selection's colour, as wide as the outline plus the selection's outline
/// width.
@fragment
fn fs_polygon_selection(in: PolygonOut) -> @location(0) vec4<f32> {
    let half = polygon_selection_half();
    let kind = data_selection.indices.x;
    if ((kind != DATA_SELECTION_KIND_POLYGON && kind != DATA_SELECTION_KIND_POLYGON_ROWS) || half <= 0.0) {
        return vec4<f32>(0.0);
    }
    let tf = transform;
    let shade = polygon_shade(tf, in.polygon, in.px);
    if (shade.z < 3.0) {
        return vec4<f32>(0.0);
    }
    let cover = clamp(half + 0.5 - shade.y, 0.0, 1.0);
    return data_selection.color_premul * cover;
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

fn polygon_pick_candidate(p: u32, cursor: vec2<f32>) -> DataPickCandidate {
    let tf = transform;
    let shade = polygon_shade(tf, p, cursor);
    if (shade.z < 3.0) {
        return polygon_pick_invalid();
    }
    var distance = 3.0e38;
    if (polygon.look.x > 0.0 && polygon_even_odd(shade.x) > 0.5) {
        distance = 0.0;
    }
    // The edges answer within the pick reach of the drawn outline, or of
    // the fill's boundary: the distance past the stroke's edge.
    var half = 0.0;
    if (polygon.look.y > 0.0 && polygon.look.z > 0.0) {
        half = polygon.look.y;
    }
    let reach = max(data_pick_query.limits.x, 0.0);
    if ((half > 0.0 || polygon.look.x > 0.0) && shade.y <= half + reach) {
        distance = min(distance, max(shade.y - half, 0.0));
    }
    if (distance > 1.0e38) {
        return polygon_pick_invalid();
    }
    return DataPickCandidate(1u, data_pick_query.data.y, DATA_PICK_KIND_POLYGON, p, 0u, 0u, distance, p);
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

@compute @workgroup_size(64)
fn pick_polygon(
    @builtin(local_invocation_index) local_index: u32,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    figgy_zero_workgroup(local_index);
    let group = workgroup_id.x + workgroup_id.y * groups.x;
    let p = group * POLYGON_PICK_WORKGROUP_SIZE + local_index;
    var best = polygon_pick_invalid();
    if (p < polygon.bases.w) {
        let tf = transform;
        best = polygon_pick_candidate(p, polygon_pick_cursor(tf));
    }
    let folded = polygon_pick_fold(local_index, best);
    if (local_index == 0u) {
        data_pick_partials[group] = folded;
    }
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

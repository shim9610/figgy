// Input layer, edge form (#669): the edges of a node-link diagram.
//
// Edge `e` joins two rows of the node series: its source is row
// `u[e]` and its target row `v[e]` of the index columns at `u_base` and
// `v_base` (a `u32` column, stored as an exact pair, or an `f32` column of
// whole numbers). Both ends are the node series' x and y columns at
// `x_base` and `y_base`, read from the pool on every draw, so an edge
// follows its nodes and nothing per edge is stored. `c_base` is the colour
// column and `w_base` the width column, one row per edge.
//
// The edge form keeps its table in the grid table (binding 1), which no
// other part of the edge form reads: `EDGE_TABLE_WORDS` words, two per
// `GridColumn` entry (`vector.rs::EdgeTableGpu`).

const EDGE_TABLE_WORDS: u32 = 20u;
// Word 3 of the table.
const EDGE_FLAG_SIZE_MAP: u32 = 1u;
const EDGE_FLAG_SIZE_AREA: u32 = 2u;
const EDGE_FLAG_WIDTH_MAP: u32 = 4u;
const EDGE_FLAG_WIDTH_AREA: u32 = 8u;
const EDGE_FLAG_HEAD_ARROW: u32 = 16u;
const EDGE_FLAG_HEAD_BAR: u32 = 32u;
// A bent edge's shaft pieces; its head is one more instance.
const EDGE_BEND_PIECES: u32 = 16u;
const EDGE_ABSENT: u32 = 0xffffffffu;

/// Word `k` of the edge table.
fn edge_word(k: u32) -> u32 {
    let entry = vector_grid[k / 2u];
    return select(entry.base, entry.len, (k & 1u) == 1u);
}

fn edge_float(k: u32) -> f32 {
    return bitcast<f32>(edge_word(k));
}

fn edge_flag(bit: u32) -> bool {
    return (edge_word(3u) & bit) != 0u;
}

/// Nodes the node series draws.
fn edge_node_count() -> u32 {
    return edge_word(0u);
}

/// Instances per edge: one for a straight edge, `EDGE_BEND_PIECES` shaft
/// pieces and a head for a bent one.
fn edge_pieces() -> u32 {
    return edge_word(7u);
}

/// Edges drawn.
fn edge_count() -> u32 {
    return vector_params.count / max(edge_pieces(), 1u);
}

/// Row `i` of the index column at `base` as a node row, or `EDGE_ABSENT`
/// when it is not a whole number in `0..2^32`. A `u32` column is an exact
/// pair whose `hi` may round up to `2^32`; the wrapping sum with `lo`
/// brings it back.
fn edge_row(base: u32, i: u32) -> u32 {
    let v = vector_pool_pair(base, i);
    if (!vector_pair_finite(v) || v.x < 0.0 || v.x != floor(v.x) || v.y != floor(v.y)
        || v.x > 4294967296.0 || v.x + v.y < 0.0 || v.x + v.y > 4294967295.0) {
        return EDGE_ABSENT;
    }
    let hi = select(u32(v.x), 0u, v.x >= 4294967296.0);
    return hi + bitcast<u32>(i32(v.y));
}

/// One end of an edge: its node's centre in chart-area pixels and its
/// marker's radius.
struct EdgeEnd {
    px: vec2<f32>,
    radius: f32,
    valid: bool,
};

/// The node at `row`: its point projected as the node series draws it, and
/// its drawn radius (the series' size, or its size map's at the row). A
/// node that is not drawn (past the node columns, not placeable, or with a
/// size value that hides it) gives no end.
fn edge_end(row: u32) -> EdgeEnd {
    let tf = transform;
    var end: EdgeEnd;
    end.px = vec2<f32>(0.0, 0.0);
    end.radius = 0.0;
    end.valid = false;
    if (row == EDGE_ABSENT || row >= edge_node_count()) {
        return end;
    }
    let x = vector_pool_pair(vector_params.x_base, row);
    let y = vector_pool_pair(vector_params.y_base, row);
    if (!sample_valid(tf, x, y)) {
        return end;
    }
    var radius = edge_float(4u);
    if (edge_flag(EDGE_FLAG_SIZE_MAP)) {
        let size = vector_pool_pair(edge_word(1u), row);
        radius = size_map_radius(
            size,
            vec2<f32>(edge_float(8u), edge_float(9u)),
            vec2<f32>(edge_float(10u), edge_float(11u)),
            edge_float(12u),
            edge_float(13u),
            edge_flag(EDGE_FLAG_SIZE_AREA),
        );
        if (radius < 0.0) {
            return end;
        }
    }
    end.px = ndc_to_px(data_to_ndc(tf, x, y));
    if (!arrow_finite(end.px.x) || !arrow_finite(end.px.y)) {
        return end;
    }
    end.radius = radius;
    end.valid = true;
    return end;
}

/// Edge `e`'s stroke width in render pixels: the series' width, or its
/// width map's at the row (0 for a value that cannot be placed).
fn edge_width_px(e: u32) -> f32 {
    if (!edge_flag(EDGE_FLAG_WIDTH_MAP)) {
        return vector_params.width_px;
    }
    let w = size_map_radius(
        vector_pool_pair(vector_params.w_base, e),
        vec2<f32>(edge_float(14u), edge_float(15u)),
        vec2<f32>(edge_float(16u), edge_float(17u)),
        edge_float(18u),
        edge_float(19u),
        edge_flag(EDGE_FLAG_WIDTH_AREA),
    );
    return max(w, 0.0);
}

/// Edge `e`'s colour: the series colour, or its colour value through the
/// colourbar (`vector_color` of the shared input layer).
fn edge_color(e: u32) -> vec4<f32> {
    var sample: VectorSample;
    sample.value = vec2<f32>(0.0, 0.0);
    sample.value_valid = false;
    if (vector_flag(VECTOR_FLAG_COLOR_MAP)) {
        sample.value = vector_pool_pair(vector_params.c_base, e);
        sample.value_valid = true;
    }
    return vector_color(sample);
}

/// An edge laid out in chart-area pixels: its ends after the gap to each
/// node's marker, the control point of its bend (the midpoint when
/// straight), and its curve's length estimate.
struct EdgePath {
    a: vec2<f32>,
    c: vec2<f32>,
    b: vec2<f32>,
    length: f32,
    valid: bool,
};

/// The point at `t` of the quadratic curve `a`, `c`, `b`.
fn edge_curve(path: EdgePath, t: f32) -> vec2<f32> {
    let s = 1.0 - t;
    return path.a * (s * s) + path.c * (2.0 * s * t) + path.b * (t * t);
}

/// The unit tangent at `t`.
fn edge_tangent(path: EdgePath, t: f32) -> vec2<f32> {
    let d = (path.c - path.a) * (2.0 * (1.0 - t)) + (path.b - path.c) * (2.0 * t);
    return d / max(length(d), 1e-12);
}

/// Edge `e` laid out: the centres of its two nodes, the curve bowed to the
/// right of its direction by `bend` of its length, then cut back at each
/// end by the node's radius, the gap and the stroke's cap. An edge whose ends overlap, or
/// whose node is not drawn, is not laid out.
fn edge_path(e: u32) -> EdgePath {
    var path: EdgePath;
    path.valid = false;
    if (e >= edge_count() || e >= vector_params.u_len || e >= vector_params.v_len) {
        return path;
    }
    let from_end = edge_end(edge_row(vector_params.u_base, e));
    let to_end = edge_end(edge_row(vector_params.v_base, e));
    if (!from_end.valid || !to_end.valid) {
        return path;
    }
    let delta = to_end.px - from_end.px;
    let chord = length(delta);
    if (!(chord > 0.0)) {
        return path;
    }
    let dir = delta / chord;
    // Right of the direction in the y-up chart-area frame.
    let right = vec2<f32>(dir.y, -dir.x);
    let bend = edge_float(6u);
    let mid = (from_end.px + to_end.px) * 0.5;
    var full: EdgePath;
    full.a = from_end.px;
    full.b = to_end.px;
    full.c = mid + right * (chord * bend);
    // The quadratic's length, close enough to place the cuts.
    full.length = chord * (1.0 + (8.0 / 3.0) * bend * bend);
    // The stroke's round cap reaches half its width past an end: the
    // cut leaves room for it, except under a head, which ends in a point
    // or a flat bar.
    let gap = edge_float(5u);
    let cap = 0.5 * edge_width_px(e);
    let headed = edge_flag(EDGE_FLAG_HEAD_ARROW) || edge_flag(EDGE_FLAG_HEAD_BAR);
    let t0 = (from_end.radius + gap + cap) / full.length;
    let t1 = 1.0 - (to_end.radius + gap + select(cap, 0.0, headed)) / full.length;
    if (!(t1 > t0)) {
        return path;
    }
    // The cut curve: the same curve over `t0..t1`, as its own quadratic.
    path.a = edge_curve(full, t0);
    path.b = edge_curve(full, t1);
    let mid_t = 0.5 * (t0 + t1);
    path.c = 2.0 * edge_curve(full, mid_t) - 0.5 * (path.a + path.b);
    path.length = full.length * (t1 - t0);
    path.valid = true;
    return path;
}

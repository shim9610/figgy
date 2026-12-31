// Entry layer, edge form (#669): the edge draw and the edge pick.
//
// Instance `p·e + k` draws piece `k` of edge `e`, `p = edge_pieces()`. A
// straight edge without a head is one piece: the glyph's shaft from its
// cut source end to its cut target end. Any other edge is `p - 1` shaft
// pieces along its curve up to the head's base (one for a straight edge,
// `EDGE_BEND_PIECES` for a bent one), and one more piece, the head alone,
// along the curve's tangent at the target, so no shaft quad is as wide as
// the head. Each piece is
// one oriented quad (`arrow_quad_corner`) whose fragments take the glyph's
// signed distance, so edges are analytic at any zoom. The head is the
// arrow's triangle, or a bar (`EDGE_FLAG_HEAD_BAR`) across the end,
// `head_width_px` wide and a third of `head_length_px` thick.
//
// `pick_vector_edge` measures the cursor against every piece of an edge,
// one edge per lane, and `pick_reduce_vector_edge` folds the workgroups'
// nearest; an edge's candidate is its row (`index0`).

struct EdgeVsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) px: vec2<f32>,
    @location(1) @interpolate(flat) tail: vec2<f32>,
    @location(2) @interpolate(flat) tip: vec2<f32>,
    /// (head length, head width, stroke width, head kind).
    @location(3) @interpolate(flat) shape: vec4<f32>,
    @location(4) @interpolate(flat) color: vec4<f32>,
};

/// One piece of an edge in pixels: a segment from `tail` to `tip` and the
/// head it ends in (length 0 for none), with the head's kind: 0 none, 1 an
/// arrow, 2 a bar.
struct EdgePiece {
    tail: vec2<f32>,
    tip: vec2<f32>,
    head_length: f32,
    head_width: f32,
    width: f32,
    kind: f32,
    valid: bool,
};

fn edge_head_kind() -> f32 {
    if (edge_flag(EDGE_FLAG_HEAD_ARROW)) {
        return 1.0;
    }
    if (edge_flag(EDGE_FLAG_HEAD_BAR)) {
        return 2.0;
    }
    return 0.0;
}

/// Piece `k` of edge `e`, or an invalid piece.
fn edge_piece(e: u32, k: u32) -> EdgePiece {
    return edge_piece_on(edge_path(e), edge_width_px(e), k);
}

/// Piece `k` of an edge laid out as `path` with stroke `width`: the pick
/// lays an edge out once for all its pieces.
fn edge_piece_on(path: EdgePath, width: f32, k: u32) -> EdgePiece {
    var piece: EdgePiece;
    piece.valid = false;
    if (!path.valid) {
        return piece;
    }
    piece.width = width;
    let kind = edge_head_kind();
    var head = 0.0;
    if (kind > 0.0) {
        head = min(vector_params.head_length_px, path.length);
    }
    let pieces = edge_pieces();
    if (pieces <= 1u) {
        // Straight without a head: the whole edge in one glyph.
        piece.tail = path.a;
        piece.tip = path.b;
        piece.head_length = head;
        piece.head_width = select(0.0, vector_params.head_width_px, kind > 0.0);
        piece.kind = kind;
        piece.valid = true;
        return piece;
    }
    // The shaft runs along the curve to the head's base: an arrow's
    // length, or a bar's thickness, back from the tip.
    let back = select(head, head / 3.0, kind == 2.0);
    let shaft_end = 1.0 - back / max(path.length, 1e-6);
    if (k + 1u < pieces) {
        let n = f32(pieces - 1u);
        piece.tail = edge_curve(path, shaft_end * f32(k) / n);
        piece.tip = edge_curve(path, shaft_end * f32(k + 1u) / n);
        piece.head_length = 0.0;
        piece.head_width = 0.0;
        piece.kind = 0.0;
        piece.valid = true;
        return piece;
    }
    if (kind == 0.0) {
        return piece;
    }
    // The head along the tangent at the target, without a shaft.
    piece.tip = path.b;
    piece.tail = path.b - edge_tangent(path, 1.0) * head;
    piece.head_length = head;
    piece.head_width = vector_params.head_width_px;
    piece.width = 0.0;
    piece.kind = kind;
    piece.valid = true;
    return piece;
}

/// The arrow placement of a piece, its head as the glyph draws it.
fn edge_placed(piece: EdgePiece) -> ArrowPlacement {
    var placed: ArrowPlacement;
    placed.tail = piece.tail;
    placed.tip = piece.tip;
    placed.head_length_px = piece.head_length;
    placed.head_width_px = piece.head_width;
    placed.valid = true;
    return placed;
}

/// Signed distance from `p` to a piece: the glyph's shaft and arrowhead, or
/// the shaft and a bar across the tip.
fn edge_distance(p: vec2<f32>, piece: EdgePiece) -> f32 {
    if (piece.kind != 2.0) {
        return arrow_distance(p, edge_placed(piece), piece.width);
    }
    let delta = piece.tip - piece.tail;
    let len = length(delta);
    let dir = delta / max(len, 1e-12);
    let nrm = vec2<f32>(-dir.y, dir.x);
    let thick = piece.head_length / 3.0;
    var distance = 1e20;
    if (piece.width > 0.0 && len > ARROW_SHAFT_MIN_PX) {
        distance = arrow_sd_segment(p, piece.tail, piece.tip) - piece.width * 0.5;
    }
    // The bar: a box centred half its thickness behind the tip.
    let centre = piece.tip - dir * (thick * 0.5);
    let q = p - centre;
    let local = abs(vec2<f32>(dot(q, dir), dot(q, nrm)));
    let half = vec2<f32>(thick * 0.5, piece.head_width * 0.5);
    let d = local - half;
    let bar = length(max(d, vec2<f32>(0.0, 0.0))) + min(max(d.x, d.y), 0.0);
    return min(distance, bar);
}

/// One corner of instance `instance_index`'s quad; `extra_px` widens the
/// shaft (the selection redraw).
fn edge_vertex(vertex_index: u32, instance_index: u32, extra_px: f32) -> EdgeVsOut {
    var out: EdgeVsOut;
    out.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
    out.px = vec2<f32>(0.0, 0.0);
    out.tail = vec2<f32>(0.0, 0.0);
    out.tip = vec2<f32>(0.0, 0.0);
    out.shape = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    out.color = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    let pieces = max(edge_pieces(), 1u);
    let e = instance_index / pieces;
    var piece = edge_piece(e, instance_index % pieces);
    if (!piece.valid) {
        return out;
    }
    if (piece.width > 0.0) {
        piece.width = piece.width + extra_px;
    }
    // The quad covers the bar's width too.
    let placed = edge_placed(piece);
    let margin = vector_params.aa_px + 1.0 + piece.head_length / 3.0;
    let corner = arrow_quad_corner(vertex_index, placed, piece.width, margin);
    out.pos = px_to_clip(corner);
    out.px = corner;
    out.tail = piece.tail;
    out.tip = piece.tip;
    out.shape = vec4<f32>(piece.head_length, piece.head_width, piece.width, piece.kind);
    out.color = edge_color(e);
    return out;
}

@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32, @builtin(instance_index) instance_index: u32) -> EdgeVsOut {
    return edge_vertex(vertex_index, instance_index, 0.0);
}

/// The instance of edge piece `instance_index` a selection redraw draws:
/// itself for the picked edge, or, under a highlight's style
/// (`style.shape_id == SELECTION_ROWS_SHAPE`, #651, SHADER_COMMON.md
/// §5.39), piece `i % pieces` of edge `rows[i / pieces]` of the row set it
/// highlights: `style.cap_half_px` holds (as bits) the set's `u32` lane
/// base in the pool, read in place. The edge form reads neither lane
/// otherwise. An edge past the drawn ones maps past every instance.
fn edge_selection_instance(instance_index: u32) -> u32 {
    if (style.shape_id != SELECTION_ROWS_SHAPE) {
        return instance_index;
    }
    let pieces = max(edge_pieces(), 1u);
    let e = bitcast<u32>(vector_pool[bitcast<u32>(style.cap_half_px) + instance_index / pieces]);
    if (e >= edge_count()) {
        return 0xffffffffu;
    }
    return e * pieces + instance_index % pieces;
}

/// The picked edge's redraw, or a highlighted row set's: group 1 is the
/// selection's style, its colour over the whole edge and its line width
/// added to the shaft.
@vertex
fn vs_edge_selected(@builtin(vertex_index) vertex_index: u32, @builtin(instance_index) instance_index: u32) -> EdgeVsOut {
    let instance = edge_selection_instance(instance_index);
    if (instance == 0xffffffffu) {
        var hidden: EdgeVsOut;
        hidden.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        return hidden;
    }
    var out = edge_vertex(vertex_index, instance, style.line_width_px);
    out.color = style.color_premul;
    return out;
}

fn edge_fragment_color(in: EdgeVsOut) -> vec4<f32> {
    var piece: EdgePiece;
    piece.tail = in.tail;
    piece.tip = in.tip;
    piece.head_length = in.shape.x;
    piece.head_width = in.shape.y;
    piece.width = in.shape.z;
    piece.kind = in.shape.w;
    piece.valid = true;
    let distance = edge_distance(in.px, piece);
    let coverage = clamp(0.5 - distance / max(vector_params.aa_px, 1e-3), 0.0, 1.0);
    if (coverage <= 0.0) {
        discard;
    }
    return (in.color * coverage);
}

@fragment
fn fs_main(in: EdgeVsOut) -> @location(0) vec4<f32> {
    return faded(edge_fragment_color(in));
}

/// `fs_main` at full opacity, for the picked and highlighted edges, which
/// a dimmed series (#1040) draws over its faded edges.
@fragment
fn fs_edge_lit(in: EdgeVsOut) -> @location(0) vec4<f32> {
    return edge_fragment_color(in);
}

// ───── Edge pick (compute entries, typed data pick) ─────

const EDGE_PICK_WORKGROUP_SIZE: u32 = 64u;
const DATA_PICK_KIND_EDGE: u32 = 7u;

@group(1) @binding(1) var<uniform> data_pick_query: DataPickQuery;
@group(1) @binding(3) var<storage, read_write> data_pick_partials: array<DataPickCandidate>;
@group(1) @binding(8) var<storage, read_write> data_pick_output: DataPickCandidate;

var<workgroup> edge_pick_shared: array<DataPickCandidate, EDGE_PICK_WORKGROUP_SIZE>;

// Windows DX12: bounded per-invocation zeroing avoids aggregate DXIL stores.
// Keep this override paired with gpu_compile::workgroup_options.
override FIGGY_EXPLICIT_WORKGROUP_ZERO: bool = false;

fn figgy_zero_workgroup(local_index: u32) {
    if FIGGY_EXPLICIT_WORKGROUP_ZERO {
        edge_pick_shared[local_index] = DataPickCandidate();
        workgroupBarrier();
    }
}

fn edge_pick_invalid() -> DataPickCandidate {
    return DataPickCandidate(0u, data_pick_query.data.y, 0u, 0u, 0u, 0u, 0.0, 0u);
}

// Nearer wins; edges paint in row order, so the later row on a tie.
fn edge_pick_better(candidate: DataPickCandidate, incumbent: DataPickCandidate) -> bool {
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

/// The cursor's distance to edge `e`: the nearest of its drawn pieces.
fn edge_pick_candidate(e: u32) -> DataPickCandidate {
    let cursor = ndc_to_px(data_pick_query.cursor_ndc_t.xy);
    let max_distance = data_pick_query.limits.x;
    let pieces = max(edge_pieces(), 1u);
    let path = edge_path(e);
    if (!path.valid) {
        return edge_pick_invalid();
    }
    let width = edge_width_px(e);
    var best = -1.0;
    for (var k = 0u; k < pieces; k = k + 1u) {
        let piece = edge_piece_on(path, width, k);
        if (piece.valid) {
            let d = max(edge_distance(cursor, piece), 0.0);
            if (arrow_finite(d) && (best < 0.0 || d < best)) {
                best = d;
            }
        }
    }
    if (best < 0.0 || !(best <= max_distance)) {
        return edge_pick_invalid();
    }
    return DataPickCandidate(1u, data_pick_query.data.y, DATA_PICK_KIND_EDGE, e, 0u, 0u, best, e);
}

fn edge_pick_fold(local_index: u32, best: DataPickCandidate) -> DataPickCandidate {
    edge_pick_shared[local_index] = best;
    workgroupBarrier();
    for (var stride = EDGE_PICK_WORKGROUP_SIZE / 2u; stride > 0u; stride = stride / 2u) {
        if (local_index < stride) {
            let candidate = edge_pick_shared[local_index + stride];
            if (edge_pick_better(candidate, edge_pick_shared[local_index])) {
                edge_pick_shared[local_index] = candidate;
            }
        }
        workgroupBarrier();
    }
    return edge_pick_shared[0];
}

// One edge per lane over `ceil(edges / 64)` workgroups, split into two
// dimensions past the per-dimension limit (#445).
@compute @workgroup_size(EDGE_PICK_WORKGROUP_SIZE)
fn pick_vector_edge(
    @builtin(local_invocation_index) local_index: u32,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    figgy_zero_workgroup(local_index);
    let group = workgroup_id.x + workgroup_id.y * groups.x;
    let index = group * EDGE_PICK_WORKGROUP_SIZE + local_index;
    var best = edge_pick_invalid();
    if (index < edge_count()) {
        best = edge_pick_candidate(index);
    }
    let folded = edge_pick_fold(local_index, best);
    if (local_index == 0u) {
        data_pick_partials[group] = folded;
    }
}

// The second pass (#445): one workgroup folds the workgroup partials.
@compute @workgroup_size(EDGE_PICK_WORKGROUP_SIZE)
fn pick_reduce_vector_edge(@builtin(local_invocation_index) local_index: u32) {
    figgy_zero_workgroup(local_index);
    var best = edge_pick_invalid();
    let count = arrayLength(&data_pick_partials);
    var index = local_index;
    while (index < count) {
        let candidate = data_pick_partials[index];
        if (edge_pick_better(candidate, best)) {
            best = candidate;
        }
        index = index + EDGE_PICK_WORKGROUP_SIZE;
    }
    let folded = edge_pick_fold(local_index, best);
    if (local_index == 0u) {
        data_pick_output = folded;
    }
}

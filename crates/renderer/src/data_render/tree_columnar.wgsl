// ───────────── tree and dendrogram series (#646) ─────────────
// The tree module (`TREE_SHADER_BY_SET`): the line module's functions
// without its entries, and these. Compiled the first time a tree is drawn,
// and only with the `hierarchy` feature.
//
// A tree series reads its tree column's layout record (SHADER_COMMON.md
// §5.33: four `(hi, lo)` pairs per node, written once at upload) and,
// when it names one, its distance column (distance from the root or merge
// height) from the column pool, group 3, the lane-table pattern of §5.13:
// no vertex buffers. Every placement is computed here on every draw:
//
// - A node's leaf coordinate is its record's `y` (leaf slots; an internal
//   node at the midpoint of its first and last child). Its depth is its
//   distance (`TreeDepth::Distance`) or its edge count from the root
//   (`TreeDepth::Topology`).
// - The point is `(depth, y)` with the depth on x, `(y, depth)` with it on
//   y; on a polar chart the leaf coordinate is the angle and the depth the
//   radius, and the line's polar-arc pieces bend the leaf-axis legs.
//
// Instance `3·v + k` draws node `v`'s piece `k`: 0 the leaf-axis leg at the
// parent's depth (elbow only, and only on the parent's first and last child,
// so a multifurcation draws its riser once), 1 the depth leg into the node
// (the whole edge on a slanted tree), 2 a leaf's extension to the deepest
// tip (`align_tips`). A root, a masked piece, a node under a collapsed node
// and a node with a non-finite depth draw nothing. `vs_tree_dot` draws one
// marker per node of the chosen set, `vs_tree_wedge` one wedge per collapsed
// node over its leaf span out to its clade's deepest tip.
// `vs_tree_selected` redraws the picked node's subtree (rows `s..=end[s]`,
// pre-order) in the selection's style, or each highlighted node's own
// pieces (#651). `pick_tree` answers the node whose
// edge or marker is nearest, as a point candidate (kind 0, `index0` the row).
//
// Cost (CLAUDE.md rule 10, measured, never capped): every draw walks
// `3·nodes` instances; a node tests the collapsed table backwards from the
// last entry before it (at most the entries before it); a wedge on a
// distance tree reads its clade's distances (its subtree's row count).

struct TreeParams {
    // Rows drawn: the tree column's nodes (and no more than the distance
    // column's rows).
    nodes: u32,
    // The f32 lane base of the layout record member.
    record_base: u32,
    // The f32 lane base of the distance column when `TREE_DISTANCE` is set.
    distance_base: u32,
    flags: u32,
    // Entries in the collapsed table.
    collapsed: u32,
    // The picked node's row for `vs_tree_selected`.
    selected: u32,
    // The deepest edge count of any node.
    max_depth: u32,
    // A marker's radius in pixels (0 without markers).
    node_radius_px: f32,
    // The deepest tip `align_tips` extends to: the largest distance as a
    // `(hi, lo)` pair, or the deepest edge count on a topology tree.
    tip_depth: vec2<f32>,
    // The f32 lane base of the node colour column with `TREE_NODE_COLORS`,
    // and the colours after the collapsed rows in `tree_collapsed`.
    color_base: u32,
    colors: u32,
    // Premultiplied marker and wedge colours; with `TREE_WEDGE_BY_NODE` the
    // wedge colour is the factor on the collapsed node's colour.
    node_color: vec4<f32>,
    wedge_color: vec4<f32>,
    // Rows of the node colour column.
    color_rows: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
};

// `TreeParams::flags`.
const TREE_DISTANCE: u32 = 1u;
const TREE_SLANTED: u32 = 2u;
const TREE_DEPTH_ON_Y: u32 = 4u;
const TREE_ALIGN_TIPS: u32 = 8u;
const TREE_NODES_LEAVES: u32 = 16u;
const TREE_NODES_INTERNAL: u32 = 32u;
const TREE_NODE_COLORS: u32 = 64u;
const TREE_DOTS_BY_NODE: u32 = 128u;
const TREE_WEDGE_BY_NODE: u32 = 256u;
// Tip leaders (#664): the leaves' extensions are drawn by `vs_tree_leader`
// in the leader's style, and the edge entries skip them.
const TREE_LEADERS: u32 = 512u;

@group(3) @binding(2) var<storage, read> tree_pool: array<f32>;
@group(3) @binding(3) var<uniform> tree_params: TreeParams;
// The collapsed nodes' rows, ascending.
@group(3) @binding(4) var<storage, read> tree_collapsed: array<u32>;

const TREE_NO_PARENT: u32 = 0xffffffffu;

// One node's record, read once per vertex.
struct TreeNode {
    parent: u32,
    depth_edges: u32,
    end: u32,
    leaves_before: u32,
    y: vec2<f32>,
    clade_max_edges: u32,
};

// Pair `k` of node `v`'s record.
fn tree_record_pair(v: u32, k: u32) -> vec2<f32> {
    let base = tree_params.record_base;
    let lanes = bitcast<u32>(tree_pool[column_header_word(base)]);
    let lane = column_value_word(base, lanes, v * 4u + k);
    return column_value(lanes, tree_pool[lane], tree_pool[lane + 1u]);
}

fn tree_node(v: u32) -> TreeNode {
    let p0 = tree_record_pair(v, 0u);
    let p1 = tree_record_pair(v, 1u);
    var node: TreeNode;
    node.parent = bitcast<u32>(p0.x);
    node.depth_edges = bitcast<u32>(p0.y);
    node.end = bitcast<u32>(p1.x);
    node.leaves_before = bitcast<u32>(p1.y);
    node.y = tree_record_pair(v, 2u);
    node.clade_max_edges = bitcast<u32>(tree_record_pair(v, 3u).x);
    return node;
}

// Node `v`'s distance as a `(hi, lo)` pair.
fn tree_distance(v: u32) -> vec2<f32> {
    let base = tree_params.distance_base;
    let lanes = bitcast<u32>(tree_pool[column_header_word(base)]);
    let lane = column_value_word(base, lanes, v);
    return column_value(lanes, tree_pool[lane], tree_pool[lane + 1u]);
}

// Node `v`'s colour (#664): the table colour its row of the node colour
// column picks, or `fallback` for a node past the column, a row that is not
// a whole number in the table, or a series without node colours. The table
// follows the collapsed rows in `tree_collapsed`, four premultiplied words
// per colour.
fn tree_node_color(v: u32, fallback: vec4<f32>) -> vec4<f32> {
    if ((tree_params.flags & TREE_NODE_COLORS) == 0u || v >= tree_params.color_rows) {
        return fallback;
    }
    let base = tree_params.color_base;
    let lanes = bitcast<u32>(tree_pool[column_header_word(base)]);
    let lane = column_value_word(base, lanes, v);
    let code = column_value(lanes, tree_pool[lane], tree_pool[lane + 1u]);
    let index = code.x + code.y;
    if (!(index >= 0.0 && index < f32(tree_params.colors)) || index != floor(index)) {
        return fallback;
    }
    let at = tree_params.collapsed + u32(index) * 4u;
    return vec4<f32>(
        bitcast<f32>(tree_collapsed[at]),
        bitcast<f32>(tree_collapsed[at + 1u]),
        bitcast<f32>(tree_collapsed[at + 2u]),
        bitcast<f32>(tree_collapsed[at + 3u]),
    );
}

// The depth of node `v` whose record is `node`.
fn tree_depth(v: u32, node: TreeNode) -> vec2<f32> {
    if ((tree_params.flags & TREE_DISTANCE) != 0u) {
        return tree_distance(v);
    }
    return vec2<f32>(f32(node.depth_edges), 0.0);
}

fn tree_pair_finite(v: vec2<f32>) -> bool {
    return sample_finite(v.x) && sample_finite(v.y);
}

// The data-space point of leaf coordinate `y` at depth `depth`.
struct TreePoint {
    x: vec2<f32>,
    y: vec2<f32>,
};

fn tree_point(depth: vec2<f32>, y: vec2<f32>) -> TreePoint {
    if ((tree_params.flags & TREE_DEPTH_ON_Y) != 0u) {
        return TreePoint(y, depth);
    }
    return TreePoint(depth, y);
}

// Whether a collapsed node strictly above `v` hides it: some entry `c` of
// the table with `c < v <= end[c]`. A binary search finds the last entry
// before `v`; the loop walks back from it, since an earlier entry can hold
// `v` when a later one does not.
fn tree_hidden(v: u32) -> bool {
    var lo = 0u;
    var hi = tree_params.collapsed;
    while (lo < hi) {
        let mid = (lo + hi) / 2u;
        if (tree_collapsed[mid] < v) {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    var i = lo;
    while (i > 0u) {
        i = i - 1u;
        let c = tree_collapsed[i];
        let end = bitcast<u32>(tree_record_pair(c, 1u).x);
        if (end >= v) {
            return true;
        }
    }
    return false;
}

// Whether `v` is in the collapsed table.
fn tree_is_collapsed(v: u32) -> bool {
    var lo = 0u;
    var hi = tree_params.collapsed;
    while (lo < hi) {
        let mid = (lo + hi) / 2u;
        let c = tree_collapsed[mid];
        if (c == v) {
            return true;
        }
        if (c < v) {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    return false;
}

// One piece of an edge: its two data-space ends, or nothing.
struct TreePiece {
    a: TreePoint,
    b: TreePoint,
    valid: bool,
};

fn tree_no_piece() -> TreePiece {
    var piece: TreePiece;
    piece.valid = false;
    return piece;
}

// Piece `k` of node `v`'s edge. A leaf's extension (piece 2) is drawn with
// `align_tips` or as its tip leader, unless `skip` names a flag the series
// has: the edge entries skip it when the leaders draw it (#664).
fn tree_edge_piece(v: u32, k: u32, skip: u32) -> TreePiece {
    if (v >= tree_params.nodes || tree_hidden(v)) {
        return tree_no_piece();
    }
    let node = tree_node(v);
    let depth = tree_depth(v, node);
    if (!tree_pair_finite(depth)) {
        return tree_no_piece();
    }
    if (k == 2u) {
        // A leaf's extension to the deepest tip; a collapsed leaf has none
        // to hide, so it extends too.
        let leaf = node.end == v;
        let flags = tree_params.flags;
        if ((flags & (TREE_ALIGN_TIPS | TREE_LEADERS)) == 0u || (flags & skip) != 0u || !leaf) {
            return tree_no_piece();
        }
        return TreePiece(tree_point(depth, node.y), tree_point(tree_params.tip_depth, node.y), true);
    }
    if (node.parent == TREE_NO_PARENT || node.parent >= tree_params.nodes) {
        return tree_no_piece();
    }
    let parent = tree_node(node.parent);
    let parent_depth = tree_depth(node.parent, parent);
    if (!tree_pair_finite(parent_depth)) {
        return tree_no_piece();
    }
    let slanted = (tree_params.flags & TREE_SLANTED) != 0u;
    if (k == 0u) {
        // The riser at the parent's depth, from the parent's leaf
        // coordinate to this node's: only the first and the last child, which
        // together span every child's.
        let first = v == node.parent + 1u;
        let last = node.end == parent.end;
        if (slanted || !(first || last)) {
            return tree_no_piece();
        }
        return TreePiece(tree_point(parent_depth, parent.y), tree_point(parent_depth, node.y), true);
    }
    if (slanted) {
        return TreePiece(tree_point(parent_depth, parent.y), tree_point(depth, node.y), true);
    }
    return TreePiece(tree_point(parent_depth, node.y), tree_point(depth, node.y), true);
}

// The line mode word of a tree's pieces: the polar arc pieces only (a tree
// draws its own elbows, and the pick, which binds no style, reads the same
// word).
fn tree_mode() -> u32 {
    return u32(max(transform.polar_extent.z, 0.0)) << LINE_ARC_SHIFT;
}

// The stroke quad of piece `k` of node `v`, `vid` its strip vertex,
// `skip` [`tree_edge_piece`]'s.
fn tree_stroke(v: u32, k: u32, skip: u32, vid: u32) -> VsOut {
    let piece = tree_edge_piece(v, k, skip);
    if (!piece.valid) {
        var masked: VsOut;
        masked.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        return masked;
    }
    let tf = transform;
    var in: VsIn;
    in.x_a = piece.a.x;
    in.y_a = piece.a.y;
    in.x_b = piece.b.x;
    in.y_b = piece.b.y;
    // No arc prefix: the dash phase is zero at the piece's start. Only
    // the leaders may be dashed (validation refuses a dashed tree line),
    // and each leader is one piece from its tip.
    var arc: VsArc;
    arc.arc_a = vec2<u32>(0u, 0u);
    arc.arc_b = vec2<u32>(0u, 0u);
    let mode = tree_mode();
    let slot = strip_slot(vid, 4u);
    if (slot.piece >= step_piece_count(mode)) {
        var masked: VsOut;
        masked.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        return masked;
    }
    let sp = step_piece(in.x_a, in.y_a, in.x_b, in.y_b, mode, slot.piece);
    let a_ndc = data_to_ndc(tf, sp.x0, sp.y0);
    let b_ndc = data_to_ndc(tf, sp.x1, sp.y1);
    return line_stroke_vertex(tf, in, arc, mode, slot, sp, a_ndc, b_ndc);
}

// Whether instance `inst` is in the picked node's subtree.
fn tree_in_selected(inst: u32) -> bool {
    let v = inst / 3u;
    let s = tree_params.selected;
    if (s >= tree_params.nodes || v < s) {
        return false;
    }
    return v <= bitcast<u32>(tree_record_pair(s, 1u).x);
}

struct TreeVsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) dist_px: f32,
    @location(1) along_px: f32,
    @location(2) side_px: f32,
    @location(3) segment_len_px: f32,
    @location(4) polar_px: vec2<f32>,
    @location(5) @interpolate(flat) polar_limits: vec4<f32>,
    @location(6) @interpolate(flat) polar_sector: vec4<f32>,
    // The stroke's premultiplied colour.
    @location(7) @interpolate(flat) color: vec4<f32>,
};

fn tree_out(stroke: VsOut, color: vec4<f32>) -> TreeVsOut {
    var out: TreeVsOut;
    out.color = color;
    out.pos = stroke.pos;
    out.dist_px = stroke.dist_px;
    out.along_px = stroke.along_px;
    out.side_px = stroke.side_px;
    out.segment_len_px = stroke.segment_len_px;
    out.polar_px = stroke.polar_px;
    out.polar_limits = stroke.polar_limits;
    out.polar_sector = stroke.polar_sector;
    return out;
}

@vertex
fn vs_tree(@builtin(vertex_index) vid: u32, @builtin(instance_index) inst: u32) -> TreeVsOut {
    return tree_out(tree_stroke(inst / 3u, inst % 3u, TREE_LEADERS, vid), style.color_premul);
}

// The edges coloured by node (#664): its own entry, so a tree without node
// colours runs none of the lookup (measured: the lookup inlined into
// `vs_tree` slowed every uncoloured frame on lavapipe).
@vertex
fn vs_tree_colored(@builtin(vertex_index) vid: u32, @builtin(instance_index) inst: u32) -> TreeVsOut {
    return tree_out(tree_stroke(inst / 3u, inst % 3u, TREE_LEADERS, vid), tree_node_color(inst / 3u, style.color_premul));
}

// The tip leaders (#664): one instance per node, its leaf's extension in
// the leader's style (group 1); drawn only for a series with leaders. Its
// own entry, so the edge entries run nothing for it.
@vertex
fn vs_tree_leader(@builtin(vertex_index) vid: u32, @builtin(instance_index) v: u32) -> TreeVsOut {
    return tree_out(tree_stroke(v, 2u, 0u, vid), style.color_premul);
}

// The picked node's subtree in the selection's colour and width (group 1 is
// the selection's style); every other instance is masked. A highlight's
// style (`style.shape_id == SELECTION_ROWS_SHAPE`, #651, SHADER_COMMON.md
// §5.39) draws instead the three pieces of node `rows[i / 3]` of the row
// set it highlights: `style.cap_half_px` holds (as bits) the set's `u32`
// lane base in the pool, which the tree reads in place. A tree reads
// neither lane otherwise.
@vertex
fn vs_tree_selected(@builtin(vertex_index) vid: u32, @builtin(instance_index) inst: u32) -> TreeVsOut {
    if (style.shape_id == SELECTION_ROWS_SHAPE) {
        let v = bitcast<u32>(tree_pool[bitcast<u32>(style.cap_half_px) + inst / 3u]);
        if (v >= tree_params.nodes) {
            var hidden: TreeVsOut;
            hidden.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
            return hidden;
        }
        return tree_out(tree_stroke(v, inst % 3u, TREE_LEADERS, vid), style.color_premul);
    }
    if (!tree_in_selected(inst)) {
        var masked: TreeVsOut;
        masked.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        return masked;
    }
    return tree_out(tree_stroke(inst / 3u, inst % 3u, TREE_LEADERS, vid), style.color_premul);
}

fn tree_stroke_color(in: TreeVsOut) -> vec4<f32> {
    if (!polar_fragment_visible(in.polar_px, in.polar_limits, in.polar_sector)) {
        discard;
    }
    var stroke: VsOut;
    stroke.pos = in.pos;
    stroke.dist_px = in.dist_px;
    stroke.along_px = in.along_px;
    stroke.side_px = in.side_px;
    stroke.segment_len_px = in.segment_len_px;
    stroke.polar_px = in.polar_px;
    stroke.polar_limits = in.polar_limits;
    stroke.polar_sector = in.polar_sector;
    return (line_fragment_color(stroke, in.color));
}

@fragment
fn fs_tree(in: TreeVsOut) -> @location(0) vec4<f32> {
    return faded(tree_stroke_color(in));
}

/// `fs_tree` at full opacity, for the picked clade and the highlighted
/// nodes, which a dimmed series (#1040) draws over its faded tree.
@fragment
fn fs_tree_lit(in: TreeVsOut) -> @location(0) vec4<f32> {
    return tree_stroke_color(in);
}

// ───── node markers ─────

struct TreeDotOut {
    @builtin(position) pos: vec4<f32>,
    // The corner's offset from the centre in pixels.
    @location(0) offset_px: vec2<f32>,
    @location(1) polar_px: vec2<f32>,
    @location(2) @interpolate(flat) polar_limits: vec4<f32>,
    @location(3) @interpolate(flat) polar_sector: vec4<f32>,
    @location(4) @interpolate(flat) color: vec4<f32>,
};

// Whether node `v` draws a marker.
fn tree_dot_drawn(v: u32, node: TreeNode) -> bool {
    let leaf = node.end == v;
    let leaves = (tree_params.flags & TREE_NODES_LEAVES) != 0u;
    let internal = (tree_params.flags & TREE_NODES_INTERNAL) != 0u;
    return (leaf && leaves) || (!leaf && internal);
}

@vertex
fn vs_tree_dot(@builtin(vertex_index) vid: u32, @builtin(instance_index) v: u32) -> TreeDotOut {
    var out: TreeDotOut;
    out.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
    if (v >= tree_params.nodes || tree_hidden(v)) {
        return out;
    }
    let node = tree_node(v);
    let depth = tree_depth(v, node);
    if (!tree_dot_drawn(v, node) || !tree_pair_finite(depth)) {
        return out;
    }
    let tf = transform;
    let p = tree_point(depth, node.y);
    let centre = data_to_ndc(tf, p.x, p.y);
    // A quad one antialiasing pixel past the radius.
    let r = tree_params.node_radius_px + 1.0;
    let corner = vec2<f32>(select(-1.0, 1.0, (vid & 1u) == 1u), select(-1.0, 1.0, (vid & 2u) == 2u));
    out.offset_px = corner * r;
    out.color = tree_params.node_color;
    if ((tree_params.flags & TREE_DOTS_BY_NODE) != 0u) {
        out.color = tree_node_color(v, tree_params.node_color);
    }
    out.pos = vec4<f32>(centre + out.offset_px * tf.pixel_to_ndc, 0.0, 1.0);
    out.polar_px = polar_clip_offset(tf, out.pos.xy);
    out.polar_limits = polar_clip_limits(tf);
    out.polar_sector = polar_clip_sector(tf);
    return out;
}

@fragment
fn fs_tree_dot(in: TreeDotOut) -> @location(0) vec4<f32> {
    if (!polar_fragment_visible(in.polar_px, in.polar_limits, in.polar_sector)) {
        discard;
    }
    let d = length(in.offset_px) - tree_params.node_radius_px;
    let aa = max(fwidth(d), 0.5);
    let alpha = 1.0 - smoothstep(-aa, aa, d);
    if (alpha <= 0.0) {
        discard;
    }
    return faded(in.color * alpha);
}

// ───── collapsed wedges ─────
// Entry `i` of the collapsed table draws a fan of `pieces` triangles (the
// polar arc pieces, one on a rectangular chart) from the node's point to
// its leaf span at its clade's deepest tip: instance `i`, vertex
// `3·piece + corner`.

struct TreeWedgeOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) polar_px: vec2<f32>,
    @location(1) @interpolate(flat) polar_limits: vec4<f32>,
    @location(2) @interpolate(flat) polar_sector: vec4<f32>,
    @location(3) @interpolate(flat) color: vec4<f32>,
};

// The deepest depth in node `c`'s clade: its stored edge count on a
// topology tree, the largest finite distance over its rows otherwise.
fn tree_clade_depth(c: u32, node: TreeNode) -> vec2<f32> {
    if ((tree_params.flags & TREE_DISTANCE) == 0u) {
        return vec2<f32>(f32(node.clade_max_edges), 0.0);
    }
    var best = tree_distance(c);
    let last = min(node.end, tree_params.nodes - 1u);
    for (var v = c + 1u; v <= last; v = v + 1u) {
        let d = tree_distance(v);
        if (tree_pair_finite(d) && (!tree_pair_finite(best) || (d.x - best.x) + (d.y - best.y) > 0.0)) {
            best = d;
        }
    }
    return best;
}

@vertex
fn vs_tree_wedge(@builtin(vertex_index) vid: u32, @builtin(instance_index) i: u32) -> TreeWedgeOut {
    var out: TreeWedgeOut;
    out.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
    if (i >= tree_params.collapsed) {
        return out;
    }
    let c = tree_collapsed[i];
    if (c >= tree_params.nodes || tree_hidden(c)) {
        return out;
    }
    let node = tree_node(c);
    let depth = tree_depth(c, node);
    if (node.end == c || !tree_pair_finite(depth)) {
        return out;
    }
    let tip = tree_clade_depth(c, node);
    if (!tree_pair_finite(tip)) {
        return out;
    }
    let pieces = max(u32(max(transform.polar_extent.z, 0.0)), 1u);
    let piece = vid / 3u;
    if (piece >= pieces) {
        return out;
    }
    // The clade's leaf span: its first leaf is the first after the leaves
    // before it, its last is its subtree's last row, always a leaf.
    let first = f32(node.leaves_before);
    let last = f32(bitcast<u32>(tree_record_pair(node.end, 1u).y));
    let corner = vid % 3u;
    var p: TreePoint;
    if (corner == 0u) {
        p = tree_point(depth, node.y);
    } else {
        let t = f32(piece + corner - 1u) / f32(pieces);
        p = tree_point(tip, vec2<f32>(mix(first, last, t), 0.0));
    }
    let tf = transform;
    out.pos = vec4<f32>(data_to_ndc(tf, p.x, p.y), 0.0, 1.0);
    out.polar_px = polar_clip_offset(tf, out.pos.xy);
    out.polar_limits = polar_clip_limits(tf);
    out.polar_sector = polar_clip_sector(tf);
    out.color = tree_params.wedge_color;
    if ((tree_params.flags & TREE_WEDGE_BY_NODE) != 0u) {
        out.color = tree_node_color(c, style.color_premul) * tree_params.wedge_color;
    }
    return out;
}

@fragment
fn fs_tree_wedge(in: TreeWedgeOut) -> @location(0) vec4<f32> {
    if (!polar_fragment_visible(in.polar_px, in.polar_limits, in.polar_sector)) {
        discard;
    }
    return faded(in.color);
}

// ───── Typed data pick (compute entry) ─────
// The query of `gpu_data_pick.rs` (group 1, bindings 1..3) and one
// candidate per workgroup, reduced as the parallel picks are. A node's
// candidate is the pixel distance from the cursor to the nearest of its
// drawn pieces' centre lines and, with markers, to its marker's edge; a
// node that draws nothing is no candidate.

const TREE_PICK_WORKGROUP_SIZE: u32 = 64u;

@group(1) @binding(1) var<uniform> data_pick_query: DataPickQuery;
@group(1) @binding(2) var<storage, read> data_pick_pool: array<f32>;
@group(1) @binding(3) var<storage, read_write> data_pick_partials: array<DataPickCandidate>;
@group(1) @binding(8) var<storage, read_write> data_pick_output: DataPickCandidate;

var<workgroup> tree_pick_shared: array<DataPickCandidate, TREE_PICK_WORKGROUP_SIZE>;

// Windows DX12: bounded per-invocation zeroing avoids aggregate DXIL stores.
// Keep this override paired with gpu_compile::workgroup_options.
override FIGGY_EXPLICIT_WORKGROUP_ZERO: bool = false;

fn figgy_zero_workgroup(local_index: u32) {
    if FIGGY_EXPLICIT_WORKGROUP_ZERO {
        tree_pick_shared[local_index] = DataPickCandidate();
        workgroupBarrier();
    }
}

fn tree_pick_invalid() -> DataPickCandidate {
    return DataPickCandidate(0u, data_pick_query.data.y, 0u, 0u, 0u, 0u, 0.0, 0u);
}

// Nearer wins; the earlier row on a tie.
fn tree_pick_better(candidate: DataPickCandidate, incumbent: DataPickCandidate) -> bool {
    if (candidate.valid == 0u) {
        return false;
    }
    if (incumbent.valid == 0u) {
        return true;
    }
    if (candidate.distance_px != incumbent.distance_px) {
        return candidate.distance_px < incumbent.distance_px;
    }
    return candidate.index0 < incumbent.index0;
}

fn tree_segment_distance(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let d = b - a;
    let d2 = dot(d, d);
    let t = select(0.0, clamp(dot(p - a, d) / d2, 0.0, 1.0), d2 > 1e-12);
    return length(p - (a + d * t));
}

// The cursor's distance to piece `k` of node `v`, its polar arc pieces
// measured as their chords, or a negative value when it draws nothing.
fn tree_piece_distance(cursor: vec2<f32>, v: u32, k: u32) -> f32 {
    let piece = tree_edge_piece(v, k, 0u);
    if (!piece.valid) {
        return -1.0;
    }
    let tf = transform;
    let mode = tree_mode();
    var best = -1.0;
    let pieces = step_piece_count(mode);
    for (var j = 0u; j < pieces; j = j + 1u) {
        let sp = step_piece(piece.a.x, piece.a.y, piece.b.x, piece.b.y, mode, j);
        let d = tree_segment_distance(cursor, data_to_px(tf, sp.x0, sp.y0), data_to_px(tf, sp.x1, sp.y1));
        if (best < 0.0 || d < best) {
            best = d;
        }
    }
    return best;
}

fn tree_pick_candidate(v: u32) -> DataPickCandidate {
    let cursor = data_pick_query.cursor_ndc_t.xy / transform.pixel_to_ndc;
    var best = -1.0;
    // Its riser, its leg, and its aligned extension or tip leader.
    for (var k = 0u; k < 3u; k = k + 1u) {
        let d = tree_piece_distance(cursor, v, k);
        if (d >= 0.0 && (best < 0.0 || d < best)) {
            best = d;
        }
    }
    if (tree_params.node_radius_px > 0.0 && !tree_hidden(v)) {
        let node = tree_node(v);
        let depth = tree_depth(v, node);
        if (tree_dot_drawn(v, node) && tree_pair_finite(depth)) {
            let p = tree_point(depth, node.y);
            let d = max(length(cursor - data_to_px(transform, p.x, p.y)) - tree_params.node_radius_px, 0.0);
            if (best < 0.0 || d < best) {
                best = d;
            }
        }
    }
    if (best < 0.0 || !(best <= data_pick_query.limits.x)) {
        return tree_pick_invalid();
    }
    return DataPickCandidate(1u, data_pick_query.data.y, 0u, v, 0u, 0u, best, 0u);
}

fn tree_pick_fold(local_index: u32, best: DataPickCandidate) -> DataPickCandidate {
    tree_pick_shared[local_index] = best;
    workgroupBarrier();
    for (var stride = TREE_PICK_WORKGROUP_SIZE / 2u; stride > 0u; stride = stride / 2u) {
        if (local_index < stride) {
            let candidate = tree_pick_shared[local_index + stride];
            if (tree_pick_better(candidate, tree_pick_shared[local_index])) {
                tree_pick_shared[local_index] = candidate;
            }
        }
        workgroupBarrier();
    }
    return tree_pick_shared[0];
}

// One node per lane over `ceil(nodes / 64)` workgroups, split into two
// dimensions past the per-dimension limit (#445).
@compute @workgroup_size(TREE_PICK_WORKGROUP_SIZE)
fn pick_tree(
    @builtin(local_invocation_index) local_index: u32,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    figgy_zero_workgroup(local_index);
    let group = workgroup_id.x + workgroup_id.y * groups.x;
    let index = group * TREE_PICK_WORKGROUP_SIZE + local_index;
    var best = tree_pick_invalid();
    if (index < tree_params.nodes) {
        let candidate = tree_pick_candidate(index);
        if (tree_pick_better(candidate, best)) {
            best = candidate;
        }
    }
    let folded = tree_pick_fold(local_index, best);
    if (local_index == 0u) {
        data_pick_partials[group] = folded;
    }
}

// The second pass (#445): one workgroup folds the workgroup partials.
@compute @workgroup_size(TREE_PICK_WORKGROUP_SIZE)
fn pick_reduce_tree(@builtin(local_invocation_index) local_index: u32) {
    figgy_zero_workgroup(local_index);
    var best = tree_pick_invalid();
    let count = arrayLength(&data_pick_partials);
    var index = local_index;
    while (index < count) {
        let candidate = data_pick_partials[index];
        if (tree_pick_better(candidate, best)) {
            best = candidate;
        }
        index = index + TREE_PICK_WORKGROUP_SIZE;
    }
    let folded = tree_pick_fold(local_index, best);
    if (local_index == 0u) {
        data_pick_output = folded;
    }
}

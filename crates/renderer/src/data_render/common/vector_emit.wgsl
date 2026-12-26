// ── Vector export emit (#752, SHADER_COMMON.md §5.30) ───────────────────────
//
// The bindings and record writers every emit entry of the vector export
// shares (`scatter_emit.wgsl`, `line_emit.wgsl`, `errorbar_emit.wgsl`). An
// emit entry runs in the module of the draw it writes, after that module's
// functions, so it places and styles every mark with them; this fragment
// holds only where the marks go.
//
// Group 3: bindings 0 and 1 are the draw module's own value map where it has
// one, 2 the pool, 3 the output chunk, 4 the dispatch's parameters and 5 a
// line's arc pairs (the pool, unread, for every other dispatch).
//
// The output chunk (`vector_export/marks.rs`) is `VECTOR_EMIT_HEADER_VEC4S`
// vec4s of header, then `VECTOR_EMIT_RECORD_VEC4S` vec4s per record. It is
// written as words: a float is stored by its bits (`bitcast<u32>`), so the
// words beside it never pass through a float, and no constant is a NaN
// pattern (which Tint refuses).

struct VectorEmitParams {
    // Up to eight lane bases (`column_lanes.wgsl`), by the entry's own order.
    bases: array<vec4<u32>, 2>,
    // The entry's flags.
    flags: u32,
    // The first instance of this dispatch and how many it writes.
    first: u32,
    count: u32,
    // Records per instance: every record of the dispatch is one thread.
    per: u32,
};

@group(3) @binding(2) var<storage, read> emit_pool: array<u32>;
@group(3) @binding(3) var<storage, read_write> emit_out: array<vec4<u32>>;
@group(3) @binding(4) var<uniform> emit_params: VectorEmitParams;
@group(3) @binding(5) var<storage, read> emit_arc: array<vec2<u32>>;

const VECTOR_EMIT_HEADER_VEC4S: u32 = 256u;
// Five vec4s: a marker record uses all five (its outline and ground,
// #821); every other record the first three.
const VECTOR_EMIT_RECORD_VEC4S: u32 = 5u;

/// Lane base `k` of the dispatch.
fn emit_base(k: u32) -> u32 {
    return emit_params.bases[k / 4u][k % 4u];
}

// A highlighted row set's dispatch (`EMIT_ROWS` in `flags`, #651): instance
// `i` writes row `rows[i]` of the set, the `u32` column at lane base
// `EMIT_ROWS_BASE`, and a row at or past `EMIT_ROWS_DRAWN` (the rows the
// draw has) writes nothing, as the highlight's draw (`highlight_rows.wgsl`).
// The entries that take it read no lane at either slot.
const EMIT_ROWS: u32 = 16u;
const EMIT_ROWS_DRAWN: u32 = 6u;
const EMIT_ROWS_BASE: u32 = 7u;

/// Whether this dispatch writes a highlighted row set.
fn emit_rows_on() -> bool {
    return (emit_params.flags & EMIT_ROWS) != 0u;
}

/// The row instance `i` writes: `i`, or row `i` of the highlighted set.
fn emit_row(i: u32) -> u32 {
    if (!emit_rows_on()) {
        return i;
    }
    return emit_pool[column_value_word(emit_base(EMIT_ROWS_BASE), 1u, i)];
}

/// Whether `row` is one the draw has (always, outside a row set).
fn emit_row_drawn(row: u32) -> bool {
    return !emit_rows_on() || row < emit_base(EMIT_ROWS_DRAWN);
}

/// Value `i` of the column at lane base `base`, as the `(hi, lo)` pair
/// every reader takes.
fn emit_read_pair(base: u32, i: u32) -> vec2<f32> {
    let lanes = emit_pool[column_header_word(base)];
    let word = column_value_word(base, lanes, i);
    return column_value(lanes, bitcast<f32>(emit_pool[word]), bitcast<f32>(emit_pool[word + 1u]));
}

/// The first vec4 of record `r` of the dispatch.
fn emit_record_vec4(r: u32) -> u32 {
    return VECTOR_EMIT_HEADER_VEC4S + r * VECTOR_EMIT_RECORD_VEC4S;
}

/// A stroke dispatch's header: its premultiplied colour, its half width and
/// dash pattern (`dash_pattern_on`'s spans and count, and the `period`
/// `dash_period` gives them).
fn emit_stroke_header(color_premul: vec4<f32>, half_w: f32, period: f32) {
    let n = min(style.dash_len, 8u);
    emit_out[0] = bitcast<vec4<u32>>(color_premul);
    emit_out[1] = vec4<u32>(bitcast<u32>(half_w), n, bitcast<u32>(period), 0u);
    emit_out[2] = bitcast<vec4<u32>>(style.dash[0]);
    emit_out[3] = bitcast<vec4<u32>>(style.dash[1]);
}

/// A stroke record: the stroked rectangle's ends `a` and `b` (NDC, its
/// width the header's), and the dash position at `a`.
fn emit_segment(r: u32, a: vec2<f32>, b: vec2<f32>, dist_start: f32) {
    let at = emit_record_vec4(r);
    emit_out[at] = bitcast<vec4<u32>>(vec4<f32>(a, b));
    emit_out[at + 1u] = vec4<u32>(bitcast<u32>(dist_start), 1u, 0u, 0u);
    emit_out[at + 2u] = vec4<u32>(0u);
}

/// A stroke record that draws nothing.
fn emit_no_segment(r: u32) {
    let at = emit_record_vec4(r);
    emit_out[at] = vec4<u32>(0u);
    emit_out[at + 1u] = vec4<u32>(0u);
    emit_out[at + 2u] = vec4<u32>(0u);
}

/// A quad record: corners `c0` to `c3` in order around the quad (NDC) and
/// its premultiplied colour; a zero alpha draws nothing.
fn emit_quad(r: u32, c0: vec2<f32>, c1: vec2<f32>, c2: vec2<f32>, c3: vec2<f32>, color_premul: vec4<f32>) {
    let at = emit_record_vec4(r);
    emit_out[at] = bitcast<vec4<u32>>(vec4<f32>(c0, c1));
    emit_out[at + 1u] = bitcast<vec4<u32>>(vec4<f32>(c2, c3));
    emit_out[at + 2u] = bitcast<vec4<u32>>(color_premul);
}

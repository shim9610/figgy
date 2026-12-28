// ── Vector export marker records (#752, SHADER_COMMON.md §5.30) ────────────
//
// The marker outline table and the marker record writers of every emit
// that writes markers: the scatter emit (`scatter_emit.wgsl`) and the bar
// emit's box plot means, outliers and raw points (`bar_emit.wgsl`). Spliced
// after `marker.wgsl`, whose shapes the outlines trace, and
// `common/vector_emit.wgsl`, whose output they write.
//
// The header is `VECTOR_EMIT_OUTLINE_SLOTS` outline slots of
// `VECTOR_EMIT_SLOT_VEC4S` vec4s each. A slot's first vec4 is `(vertex
// count, flags, STROKE_HALF_PX, 0)` as u32 bits for the first two; each
// vertex after it is `(u.x, u.y, v.x, v.y)`, the point `radius * u + arm *
// v` in the marker's y-up frame. A marker record is `(ndc.x, ndc.y,
// radius, slot word)`, the premultiplied colour, `(arm, ring stroke,
// stroke half-width, MARKER_* flags)`, the premultiplied outline colour and
// the premultiplied ground (#821, #822).

const VECTOR_EMIT_SLOT_VEC4S: u32 = 16u;
const VECTOR_EMIT_OUTLINE_SLOTS: u32 = 16u;

// Outline flags: a closed polygon, pairs of points as separate segments, a
// circle (no vertices).
const OUTLINE_POLYGON: u32 = 1u;
const OUTLINE_SEGMENTS: u32 = 2u;
const OUTLINE_CIRCLE: u32 = 4u;
// The slots of the filled plus and the filled cross, after the 14 bases.
const OUTLINE_PLUS_FILLED: u32 = 14u;
const OUTLINE_CROSS_FILLED: u32 = 15u;
// A record's slot word: the slot, the filled bit, or no marker.
const EMIT_FILLED_BIT: u32 = 256u;
const EMIT_NO_MARKER: u32 = 0xffffffffu;
const EMIT_RING_SLOT: u32 = 0xfffffffeu;

fn emit_vertex(slot: u32, k: u32, u: vec2<f32>, v: vec2<f32>) {
    emit_out[slot * VECTOR_EMIT_SLOT_VEC4S + 1u + k] = bitcast<vec4<u32>>(vec4<f32>(u, v));
}

fn emit_slot(slot: u32, count: u32, flags: u32) {
    emit_out[slot * VECTOR_EMIT_SLOT_VEC4S] =
        vec4<u32>(count, flags, bitcast<u32>(STROKE_HALF_PX), 0u);
}

// The triangle `sd_triangle` measures, rotated by `a`: apex on the unit
// circle, base at -1/2.
fn emit_triangle(slot: u32, a: f32) {
    let h = 0.5 * sqrt(3.0);
    emit_vertex(slot, 0u, rotate2(vec2<f32>(0.0, 1.0), a), vec2<f32>(0.0));
    emit_vertex(slot, 1u, rotate2(vec2<f32>(-h, -0.5), a), vec2<f32>(0.0));
    emit_vertex(slot, 2u, rotate2(vec2<f32>(h, -0.5), a), vec2<f32>(0.0));
    emit_slot(slot, 3u, OUTLINE_POLYGON);
}

// The union of the two boxes `sd_plus_filled` measures, rotated by `a`:
// each corner `radius * u + arm * v`.
fn emit_plus_filled(slot: u32, a: f32) {
    let r = array<vec2<f32>, 12>(
        vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 0.0), vec2<f32>(0.0, 1.0), vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 0.0), vec2<f32>(-1.0, 0.0), vec2<f32>(-1.0, 0.0), vec2<f32>(0.0, 0.0),
        vec2<f32>(0.0, -1.0), vec2<f32>(0.0, -1.0), vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0),
    );
    let m = array<vec2<f32>, 12>(
        vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(-1.0, 0.0),
        vec2<f32>(-1.0, 1.0), vec2<f32>(0.0, 1.0), vec2<f32>(0.0, -1.0), vec2<f32>(-1.0, -1.0),
        vec2<f32>(-1.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, -1.0), vec2<f32>(0.0, -1.0),
    );
    for (var k = 0u; k < 12u; k = k + 1u) {
        emit_vertex(slot, k, rotate2(r[k], a), rotate2(m[k], a));
    }
    emit_slot(slot, 12u, OUTLINE_POLYGON);
}

fn emit_regular(slot: u32, n: u32) {
    for (var k = 0u; k < n; k = k + 1u) {
        emit_vertex(slot, k, regular_vertex(k, n, 1.0, MARKER_HALF_PI), vec2<f32>(0.0));
    }
    emit_slot(slot, n, OUTLINE_POLYGON);
}

// The outline of every marker shape, at unit radius in the y-up frame
// `shape_distance` is evaluated in (`p` with `+y` up).
fn emit_outlines() {
    let z = vec2<f32>(0.0);
    emit_slot(0u, 0u, OUTLINE_CIRCLE);
    emit_vertex(1u, 0u, vec2<f32>(1.0, 1.0), z);
    emit_vertex(1u, 1u, vec2<f32>(-1.0, 1.0), z);
    emit_vertex(1u, 2u, vec2<f32>(-1.0, -1.0), z);
    emit_vertex(1u, 3u, vec2<f32>(1.0, -1.0), z);
    emit_slot(1u, 4u, OUTLINE_POLYGON);
    emit_triangle(2u, 0.0);
    emit_vertex(3u, 0u, vec2<f32>(0.0, 1.0), z);
    emit_vertex(3u, 1u, vec2<f32>(-1.0, 0.0), z);
    emit_vertex(3u, 2u, vec2<f32>(0.0, -1.0), z);
    emit_vertex(3u, 3u, vec2<f32>(1.0, 0.0), z);
    emit_slot(3u, 4u, OUTLINE_POLYGON);
    // The open cross: its two diagonal segments.
    emit_vertex(4u, 0u, vec2<f32>(-1.0, -1.0), z);
    emit_vertex(4u, 1u, vec2<f32>(1.0, 1.0), z);
    emit_vertex(4u, 2u, vec2<f32>(-1.0, 1.0), z);
    emit_vertex(4u, 3u, vec2<f32>(1.0, -1.0), z);
    emit_slot(4u, 4u, OUTLINE_SEGMENTS);
    // `sd_triangle(-p)`, `(rotate2(p, -π/2))`, `(rotate2(p, π/2))`: the
    // shape is the triangle turned the other way.
    emit_triangle(5u, MARKER_PI);
    emit_triangle(6u, MARKER_HALF_PI);
    emit_triangle(7u, -MARKER_HALF_PI);
    // The open plus: its two segments.
    emit_vertex(8u, 0u, vec2<f32>(-1.0, 0.0), z);
    emit_vertex(8u, 1u, vec2<f32>(1.0, 0.0), z);
    emit_vertex(8u, 2u, vec2<f32>(0.0, -1.0), z);
    emit_vertex(8u, 3u, vec2<f32>(0.0, 1.0), z);
    emit_slot(8u, 4u, OUTLINE_SEGMENTS);
    emit_regular(9u, 5u);
    emit_regular(10u, 6u);
    emit_regular(11u, 8u);
    for (var k = 0u; k < 10u; k = k + 1u) {
        emit_vertex(12u, k, star_vertex(k, 1.0), z);
    }
    emit_slot(12u, 10u, OUTLINE_POLYGON);
    // The tick (#821): one upright segment.
    emit_vertex(13u, 0u, vec2<f32>(0.0, -1.0), z);
    emit_vertex(13u, 1u, vec2<f32>(0.0, 1.0), z);
    emit_slot(13u, 2u, OUTLINE_SEGMENTS);
    emit_plus_filled(OUTLINE_PLUS_FILLED, 0.0);
    // `sd_plus_filled(rotate2(p, π/4))`: the plus turned by -π/4.
    emit_plus_filled(OUTLINE_CROSS_FILLED, -0.25 * MARKER_PI);
}

// The outline slot of a marker of base shape `base`, with its filled bit.
fn emit_base_slot_word(base: u32, filled: bool) -> u32 {
    var slot = base;
    if (filled && base == 8u) {
        slot = OUTLINE_PLUS_FILLED;
    } else if (filled && base == 4u) {
        slot = OUTLINE_CROSS_FILLED;
    }
    return slot | select(0u, EMIT_FILLED_BIT, filled);
}

// The outline slot of a marker of `shape_id`, with its filled bit.
fn emit_slot_word(shape_id: u32) -> u32 {
    return emit_base_slot_word(base_shape_id(shape_id), shape_is_filled(shape_id));
}

// A record: the centre (NDC) and radius, the slot word, the colour and
// the extra floats, with the default stroke and no outline or ground of
// their own.
fn emit_record(i: u32, a: vec3<f32>, word: u32, color: vec4<f32>, extra: vec4<f32>) {
    emit_marker_record(i, a, word, color, extra, MarkerPaint(color, color, vec4<f32>(0.0), extra.z, 0u));
}

// A marker record with its paint (#821, #822): `extra.z` and `extra.w`
// carry the stroke's half-width and the `MARKER_*` flags, then the outline
// colour and the ground.
fn emit_marker_record(i: u32, a: vec3<f32>, word: u32, color: vec4<f32>, extra: vec4<f32>, paint: MarkerPaint) {
    let at = emit_record_vec4(i);
    emit_out[at] = vec4<u32>(bitcast<vec3<u32>>(a), word);
    emit_out[at + 1u] = bitcast<vec4<u32>>(color);
    emit_out[at + 2u] = vec4<u32>(bitcast<vec2<u32>>(extra.xy), bitcast<u32>(paint.half), paint.flags);
    emit_out[at + 3u] = bitcast<vec4<u32>>(paint.outline);
    emit_out[at + 4u] = bitcast<vec4<u32>>(paint.ground);
}

fn emit_none(i: u32) {
    emit_record(i, vec3<f32>(0.0), EMIT_NO_MARKER, vec4<f32>(0.0), vec4<f32>(0.0));
}

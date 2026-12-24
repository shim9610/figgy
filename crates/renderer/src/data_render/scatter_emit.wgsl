// Vector export entry (#752): the markers of one scatter layer, placed and
// styled by the draw's own functions (`data_to_ndc`, `sample_valid`,
// `resolve_mapped_style`, `visual_shape_radius`, `ring_marker_extent_px`),
// written as records the vector export turns into SVG. Spliced after
// `scatter_columnar.wgsl`, so nothing here restates how a marker is placed
// or coloured; the only new geometry is the outline table below, the
// polygons whose zero contours `shape_distance` measures.
//
// Group 0 is the transform, group 1 the style and group 2 the per-point
// style map, the draw's own bind groups (a series without a style map binds
// an empty one). Group 3 is the draw's value map (bindings 0 and 1) with the
// pool, the output chunk and the dispatch's parameters.
//
// Output layout (`vector_export/marks.rs`, `VECTOR_EMIT_HEADER_VEC4S`):
// - `VECTOR_EMIT_HEADER_VEC4S` vec4s of header: `VECTOR_EMIT_OUTLINE_SLOTS`
//   outline slots of `VECTOR_EMIT_SLOT_VEC4S` vec4s each. A slot's first
//   vec4 is `(vertex count, flags, STROKE_HALF_PX, 0)` as u32 bits for the
//   first two; each vertex after it is `(u.x, u.y, v.x, v.y)`, the point
//   `radius * u + arm * v` in the marker's y-up frame.
// - then one record of `VECTOR_EMIT_RECORD_VEC4S` vec4s per point of the
//   dispatch: `(ndc.x, ndc.y, radius, slot word)`, the premultiplied colour,
//   `(arm, ring stroke, 0, 0)`.

struct VectorEmitParams {
    // Lane bases of x, y, the style index, the colour and size values.
    x_base: u32,
    y_base: u32,
    style_index_base: u32,
    color_base: u32,
    size_base: u32,
    // Bit 0: a style index column, bit 1: a colour value column, bit 2: a
    // size value column, bit 3: the picked ring.
    flags: u32,
    // The first instance of this dispatch and how many it writes.
    first: u32,
    count: u32,
};

@group(3) @binding(2) var<storage, read> emit_pool: array<u32>;
// Written as words: a float is stored by its bits (`bitcast<u32>`), so the
// slot words and counts beside it never pass through a float, and no
// constant is a NaN pattern.
@group(3) @binding(3) var<storage, read_write> emit_out: array<vec4<u32>>;
@group(3) @binding(4) var<uniform> emit_params: VectorEmitParams;

const VECTOR_EMIT_HEADER_VEC4S: u32 = 256u;
const VECTOR_EMIT_SLOT_VEC4S: u32 = 16u;
const VECTOR_EMIT_OUTLINE_SLOTS: u32 = 15u;
const VECTOR_EMIT_RECORD_VEC4S: u32 = 3u;

const EMIT_HAS_STYLE_INDEX: u32 = 1u;
const EMIT_HAS_COLOR: u32 = 2u;
const EMIT_HAS_SIZE: u32 = 4u;
const EMIT_RING: u32 = 8u;

// Outline flags: a closed polygon, pairs of points as separate segments, a
// circle (no vertices).
const OUTLINE_POLYGON: u32 = 1u;
const OUTLINE_SEGMENTS: u32 = 2u;
const OUTLINE_CIRCLE: u32 = 4u;
// The slots of the filled plus and the filled cross, after the 13 bases.
const OUTLINE_PLUS_FILLED: u32 = 13u;
const OUTLINE_CROSS_FILLED: u32 = 14u;
// A record's slot word: the slot, the filled bit, or no marker.
const EMIT_FILLED_BIT: u32 = 256u;
const EMIT_NO_MARKER: u32 = 0xffffffffu;
const EMIT_RING_SLOT: u32 = 0xfffffffeu;

fn emit_read_pair(base: u32, i: u32) -> vec2<f32> {
    let lanes = emit_pool[column_header_word(base)];
    let word = column_value_word(base, lanes, i);
    return column_value(lanes, bitcast<f32>(emit_pool[word]), bitcast<f32>(emit_pool[word + 1u]));
}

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
    emit_plus_filled(OUTLINE_PLUS_FILLED, 0.0);
    // `sd_plus_filled(rotate2(p, π/4))`: the plus turned by -π/4.
    emit_plus_filled(OUTLINE_CROSS_FILLED, -0.25 * MARKER_PI);
}

// The outline slot of a marker of `shape_id`, with its filled bit.
fn emit_slot_word(shape_id: u32) -> u32 {
    let filled = shape_is_filled(shape_id);
    let base = base_shape_id(shape_id);
    var slot = base;
    if (filled && base == 8u) {
        slot = OUTLINE_PLUS_FILLED;
    } else if (filled && base == 4u) {
        slot = OUTLINE_CROSS_FILLED;
    }
    return slot | select(0u, EMIT_FILLED_BIT, filled);
}

// A record: the centre (NDC) and radius, the slot word, the colour and
// the extra floats.
fn emit_record(i: u32, a: vec3<f32>, word: u32, color: vec4<f32>, extra: vec4<f32>) {
    let at = VECTOR_EMIT_HEADER_VEC4S + i * VECTOR_EMIT_RECORD_VEC4S;
    emit_out[at] = vec4<u32>(bitcast<vec3<u32>>(a), word);
    emit_out[at + 1u] = bitcast<vec4<u32>>(color);
    emit_out[at + 2u] = bitcast<vec4<u32>>(extra);
}

fn emit_none(i: u32) {
    emit_record(i, vec3<f32>(0.0), EMIT_NO_MARKER, vec4<f32>(0.0), vec4<f32>(0.0));
}

@compute @workgroup_size(64)
fn vector_emit_markers(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if (i == 0u) {
        emit_outlines();
    }
    if (i >= emit_params.count) {
        return;
    }
    let inst = emit_params.first + i;
    let tf = transform;
    let xv = emit_read_pair(emit_params.x_base, inst);
    let yv = emit_read_pair(emit_params.y_base, inst);
    if (!sample_valid(tf, xv, yv)) {
        emit_none(i);
        return;
    }
    let flags = emit_params.flags;
    // The inert filler the draw binds for an absent column is never read:
    // the style map's and the value map's flags say which are real.
    var style_index = 0.0;
    if ((flags & EMIT_HAS_STYLE_INDEX) != 0u) {
        style_index = emit_read_pair(emit_params.style_index_base, inst).x;
    }
    var color_value = vec2<f32>(0.0);
    if ((flags & EMIT_HAS_COLOR) != 0u) {
        color_value = emit_read_pair(emit_params.color_base, inst);
    }
    var size_value = vec2<f32>(0.0);
    if ((flags & EMIT_HAS_SIZE) != 0u) {
        size_value = emit_read_pair(emit_params.size_base, inst);
    }
    let resolved = resolve_mapped_style(style_index, inst, color_value, size_value);
    if (resolved.radius_px < 0.0) {
        emit_none(i);
        return;
    }
    let ndc = data_to_ndc(tf, xv, yv);
    if ((flags & EMIT_RING) != 0u) {
        // `fs_pick_ring`: a circle `cap_half_px` outside the drawn marker,
        // stroked `max(line_width_px, 0.5)` wide in the ring's colour.
        let radius = max(ring_marker_extent_px(resolved.shape_id, resolved.radius_px, inst) + style.cap_half_px, 0.0);
        emit_record(
            i,
            vec3<f32>(ndc, radius),
            EMIT_RING_SLOT,
            style.color_premul,
            vec4<f32>(0.0, max(style.line_width_px, 0.5), 0.0, 0.0),
        );
        return;
    }
    let base = base_shape_id(resolved.shape_id);
    let visual_r = visual_shape_radius(base, resolved.radius_px);
    // The half-width of a filled plus's (and filled cross's) arms, as
    // `sd_plus_filled` (`common/marker.wgsl`) sizes them; the parity test
    // (`tests/vector_marks.rs`) draws both.
    let arm = max(visual_r * 0.32, STROKE_HALF_PX);
    emit_record(
        i,
        vec3<f32>(ndc, visual_r),
        emit_slot_word(resolved.shape_id),
        resolved.color_premul,
        vec4<f32>(arm, 0.0, 0.0, 0.0),
    );
}

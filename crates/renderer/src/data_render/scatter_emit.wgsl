// Vector export entry (#752): the markers of one scatter layer, placed and
// styled by the draw's own functions (`data_to_ndc`, `sample_valid`,
// `resolve_mapped_style`, `visual_shape_radius`, `ring_marker_extent_px`),
// written as records the vector export turns into SVG. Spliced after
// `scatter_columnar.wgsl`, so nothing here restates how a marker is placed
// or coloured; the only new geometry is the outline table
// (`common/marker_emit.wgsl`), the polygons whose zero contours
// `shape_distance` measures.
//
// Group 0 is the transform, group 1 the style and group 2 the per-point
// style map, the draw's own bind groups (a series without a style map binds
// an empty one). Group 3 is the draw's value map (bindings 0 and 1) with
// `common/vector_emit.wgsl`'s bindings.
//
// Output layout (`vector_export/marks.rs`, `VECTOR_EMIT_HEADER_VEC4S`):
// - `VECTOR_EMIT_HEADER_VEC4S` vec4s of header: `VECTOR_EMIT_OUTLINE_SLOTS`
//   outline slots of `VECTOR_EMIT_SLOT_VEC4S` vec4s each. A slot's first
//   vec4 is `(vertex count, flags, STROKE_HALF_PX, 0)` as u32 bits for the
//   first two; each vertex after it is `(u.x, u.y, v.x, v.y)`, the point
//   `radius * u + arm * v` in the marker's y-up frame.
// - then one record of `VECTOR_EMIT_RECORD_VEC4S` vec4s per point of the
//   dispatch: `(ndc.x, ndc.y, radius, slot word)`, the premultiplied colour,
//   `(arm, ring stroke, stroke half-width, MARKER_* flags)`, the outline
//   colour and the ground (#821, #822).

// The lane bases (`common/vector_emit.wgsl`): x, y, the style index, the
// colour and size values.
const EMIT_X: u32 = 0u;
const EMIT_Y: u32 = 1u;
const EMIT_STYLE_INDEX: u32 = 2u;
const EMIT_COLOR: u32 = 3u;
const EMIT_SIZE: u32 = 4u;

const EMIT_HAS_STYLE_INDEX: u32 = 1u;
const EMIT_HAS_COLOR: u32 = 2u;
const EMIT_HAS_SIZE: u32 = 4u;
const EMIT_RING: u32 = 8u;

@compute @workgroup_size(64)
fn vector_emit_markers(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if (i == 0u) {
        emit_outlines();
    }
    if (i >= emit_params.count) {
        return;
    }
    // A highlight's ring is its row set's row (`emit_row`, #651).
    let inst = emit_row(emit_params.first + i);
    if (!emit_row_drawn(inst)) {
        emit_none(i);
        return;
    }
    let tf = transform;
    let xv = emit_read_pair(emit_base(EMIT_X), inst);
    let yv = emit_read_pair(emit_base(EMIT_Y), inst);
    // A marker centred outside the marker window is not drawn (#895).
    if (!sample_valid(tf, xv, yv) || !marker_kept(tf, data_to_ndc(tf, xv, yv))) {
        emit_none(i);
        return;
    }
    let flags = emit_params.flags;
    // The inert filler the draw binds for an absent column is never read:
    // the style map's and the value map's flags say which are real.
    var style_index = 0.0;
    if ((flags & EMIT_HAS_STYLE_INDEX) != 0u) {
        style_index = emit_read_pair(emit_base(EMIT_STYLE_INDEX), inst).x;
    }
    var color_value = vec2<f32>(0.0);
    if ((flags & EMIT_HAS_COLOR) != 0u) {
        color_value = emit_read_pair(emit_base(EMIT_COLOR), inst);
    }
    var size_value = vec2<f32>(0.0);
    if ((flags & EMIT_HAS_SIZE) != 0u) {
        size_value = emit_read_pair(emit_base(EMIT_SIZE), inst);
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
        let outlined = (resolved.flags & MARKER_OUTLINED) != 0u || (style.primitive_flags & RING_OUTLINED) != 0u;
        let radius = max(ring_marker_extent_px(resolved.shape_id, resolved.radius_px, resolved.half, outlined, inst) + style.cap_half_px, 0.0);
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
    emit_marker_record(
        i,
        vec3<f32>(ndc, visual_r),
        emit_slot_word(resolved.shape_id),
        resolved.color_premul,
        vec4<f32>(arm, 0.0, resolved.half, 0.0),
        MarkerPaint(resolved.color_premul, resolved.outline_premul, resolved.ground_premul, resolved.half, resolved.flags),
    );
}

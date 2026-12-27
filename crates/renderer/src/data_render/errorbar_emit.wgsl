// Vector export entries (#752): the error bars and stems of one layer,
// placed and styled by the draw's own functions (`errorbar_segment`,
// `errorbar_corner_ndc`, `resolve_errorbar_mapped_style`, `stem_segment`,
// `stem_end_ndc`), written as records the vector export turns into SVG.
// Spliced after `errorbar_columnar.wgsl`, so nothing here restates how a
// bar is placed or coloured.
//
// Group 0 is the transform, group 1 the style and group 2 the per-point
// style map, the draw's own bind groups (a series without a style map binds
// an empty one, which resolves to the style); group 3 is
// `common/vector_emit.wgsl`'s. Lane bases: x (0), y (1), err_y_lo (2),
// err_y_hi (3), err_x_lo (4), err_x_hi (5) and the style index (6).

// `emit_params.flags`: a style index column is bound.
const ERRORBAR_EMIT_HAS_STYLE_INDEX: u32 = 1u;

// One quad of one error bar (`emit_params.per` is 6: quad `k` of instance
// `i` is the draw's vertices `6k..6k + 6`), its corners in the draw's strip
// order (A-, A+, B-, B+) and its resolved colour. A disabled direction
// draws nothing.
@compute @workgroup_size(64)
fn vector_emit_errorbars(@builtin(global_invocation_id) id: vec3<u32>) {
    let per = max(emit_params.per, 1u);
    if (id.x >= emit_params.count * per) {
        return;
    }
    let i = emit_params.first + id.x / per;
    let seg = id.x % per;
    let z = vec2<f32>(0.0);
    if (!errorbar_segment_enabled(style.primitive_flags, seg)) {
        emit_quad(id.x, z, z, z, z, vec4<f32>(0.0));
        return;
    }
    let tf = transform;
    var style_index = 0.0;
    if ((emit_params.flags & ERRORBAR_EMIT_HAS_STYLE_INDEX) != 0u) {
        style_index = emit_read_pair(emit_base(6u), i).x;
    }
    let resolved = resolve_errorbar_mapped_style(style_index, i);
    let sample = ErrorBarSample(
        emit_read_pair(emit_base(0u), i),
        emit_read_pair(emit_base(1u), i),
        emit_read_pair(emit_base(2u), i),
        emit_read_pair(emit_base(3u), i),
        emit_read_pair(emit_base(4u), i),
        emit_read_pair(emit_base(5u), i),
    );
    // A cap at a bound that equals the value is not drawn (#902).
    if (!errorbar_cap_open(seg, sample)) {
        emit_quad(id.x, z, z, z, z, vec4<f32>(0.0));
        return;
    }
    let g = errorbar_segment(
        seg,
        sample,
        errorbar_stroke(resolved.line_width_px, resolved.cap_half_px, resolved.cap_width_px),
    );
    emit_quad(
        id.x,
        errorbar_corner_ndc(tf, g, true, -g.half_stroke),
        errorbar_corner_ndc(tf, g, true, g.half_stroke),
        errorbar_corner_ndc(tf, g, false, -g.half_stroke),
        errorbar_corner_ndc(tf, g, false, g.half_stroke),
        resolved.color_premul,
    );
}

// One stem (`vs_stem`): the quad from the baseline end to the point, as its
// two ends, the dash starting at the baseline. A stem of an invalid sample
// draws nothing.
@compute @workgroup_size(64)
fn vector_emit_stems(@builtin(global_invocation_id) id: vec3<u32>) {
    let half_stroke = style.line_width_px * 0.5;
    if (id.x == 0u) {
        emit_stroke_header(style.color_premul, half_stroke, dash_period(style.dash, style.dash_len));
    }
    if (id.x >= emit_params.count) {
        return;
    }
    let i = emit_params.first + id.x;
    let tf = transform;
    let x = emit_read_pair(emit_base(0u), i);
    let y = emit_read_pair(emit_base(1u), i);
    if (!sample_valid(tf, x, y)) {
        emit_no_segment(id.x);
        return;
    }
    let flags = style.primitive_flags;
    let g = stem_segment(x, y, stem_baseline(), flags, half_stroke);
    emit_segment(id.x, stem_end_ndc(tf, g, true, flags), stem_end_ndc(tf, g, false, flags), 0.0);
}

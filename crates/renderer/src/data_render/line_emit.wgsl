// Vector export entries (#752): the strokes and area fills of one line
// layer, placed by the draw's own functions (`sample_valid`, `step_piece`,
// `data_to_ndc`, `clip_solid_segment`, `step_prefix_px`, `arc_dash_phase`,
// `area_piece`, `area_corner_ndc`), written as records the vector export
// turns into SVG. Spliced after `line_columnar.wgsl`, so nothing here
// restates how a piece is placed; each thread is one piece of one segment,
// as one strip block of `vs_main` or `vs_area` is.
//
// Group 0 is the transform and group 1 the style, the draw's own bind
// groups; group 3 is `common/vector_emit.wgsl`'s. Lane bases: x (0), y (1)
// and, for a fill, its base column (2). `emit_params.per` is the pieces per
// segment the draw's strip holds (`step_piece_count`).

// `emit_params.flags`: the arc pairs of a dashed line are bound.
const LINE_EMIT_HAS_ARC: u32 = 1u;

// One stroke piece: the square-capped rectangle `line_stroke_vertex` draws,
// as its two ends past the piece's own ends by the half width, and the
// dash position at its start. A piece the draw collapses (an invalid end, a
// point piece, a riser of no length) or clips away draws nothing.
@compute @workgroup_size(64)
fn vector_emit_line_pieces(@builtin(global_invocation_id) id: vec3<u32>) {
    let half_w = max(style.line_width_px, 1.0) * 0.5;
    if (id.x == 0u) {
        emit_stroke_header(style.color_premul, half_w, dash_period(style.dash, style.dash_len));
    }
    let per = max(emit_params.per, 1u);
    if (id.x >= emit_params.count * per) {
        return;
    }
    let i = emit_params.first + id.x / per;
    let k = id.x % per;
    let tf = transform;
    let x_base = emit_base(0u);
    let y_base = emit_base(1u);
    let in = VsIn(
        emit_read_pair(x_base, i),
        emit_read_pair(y_base, i),
        emit_read_pair(x_base, i + 1u),
        emit_read_pair(y_base, i + 1u),
    );
    let mode = line_step_mode();
    if (!sample_valid(tf, in.x_a, in.y_a) || !sample_valid(tf, in.x_b, in.y_b) || k >= step_piece_count(mode)) {
        emit_no_segment(id.x);
        return;
    }
    let piece = step_piece(in.x_a, in.y_a, in.x_b, in.y_b, mode, k);
    var a_ndc = data_to_ndc(tf, piece.x0, piece.y0);
    var b_ndc = step_piece_end(tf, piece, a_ndc, data_to_ndc(tf, piece.x1, piece.y1));
    if (style.dash_len == 0u) {
        let pad = abs(tf.pixel_to_ndc) * (max(style.line_width_px, 1.0) + 2.0);
        let clipped = clip_solid_segment(a_ndc, b_ndc, pad);
        a_ndc = clipped[0];
        b_ndc = clipped[1];
    }
    let a_px = a_ndc / tf.pixel_to_ndc;
    let b_px = step_piece_end(tf, piece, a_px, b_ndc / tf.pixel_to_ndc);
    let delta = b_px - a_px;
    let len = length(delta);
    let dir = step_piece_dir(tf, piece, select(vec2<f32>(0.0, 0.0), delta / max(len, 1e-6), len > 1e-6));
    if (all(dir == vec2<f32>(0.0, 0.0))) {
        emit_no_segment(id.x);
        return;
    }
    var phase = 0.0;
    if ((emit_params.flags & LINE_EMIT_HAS_ARC) != 0u) {
        phase = arc_dash_phase(emit_arc[i], dash_period(style.dash, style.dash_len));
    }
    let arc_start = phase + step_prefix_px(tf, in, mode, k);
    emit_segment(
        id.x,
        (a_px - dir * half_w) * tf.pixel_to_ndc,
        (b_px + dir * half_w) * tf.pixel_to_ndc,
        arc_start - half_w,
    );
}

// One fill piece: the trapezoid `vs_area` draws, its corners in the draw's
// strip order (A top, A base, B top, B base) in the fill's colour. A piece
// whose segment has no fill draws nothing. The first thread writes the
// fill's pattern in the chunk's header.
@compute @workgroup_size(64)
fn vector_emit_area_pieces(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x == 0u) {
        // The fill pattern (#901) in the header, as `area_fill_color` reads
        // it: `(kind, spacing, line width, has colour)` in render pixels,
        // the pattern's premultiplied colour, and the render pixel's size
        // in NDC, so the export scales the pattern to its own pixels.
        let ink = unpack4x8unorm(style.shape_id);
        emit_out[0] = bitcast<vec4<u32>>(style.dash[0]);
        emit_out[1] = bitcast<vec4<u32>>(vec4<f32>(ink.rgb * ink.a, ink.a));
        emit_out[2] = bitcast<vec4<u32>>(vec4<f32>(transform.pixel_to_ndc, 0.0, 0.0));
    }
    let per = max(emit_params.per, 1u);
    if (id.x >= emit_params.count * per) {
        return;
    }
    let i = emit_params.first + id.x / per;
    let k = id.x % per;
    let tf = transform;
    let x_base = emit_base(0u);
    let y_base = emit_base(1u);
    let base_base = emit_base(2u);
    let xa = emit_read_pair(x_base, i);
    let ya = emit_read_pair(y_base, i);
    let xb = emit_read_pair(x_base, i + 1u);
    let yb = emit_read_pair(y_base, i + 1u);
    let base_a = emit_read_pair(base_base, i);
    let base_b = emit_read_pair(base_base, i + 1u);
    let to_series = (style.primitive_flags & AREA_FILL_TO_SERIES) != 0u;
    let baseline = area_baseline();
    let mode = line_step_mode();
    let z = vec2<f32>(0.0);
    if (!area_segment_drawn(tf, xa, ya, xb, yb, base_a, base_b, to_series, baseline) || k >= step_piece_count(mode)) {
        emit_quad(id.x, z, z, z, z, vec4<f32>(0.0));
        return;
    }
    let piece = area_piece(xa, ya, xb, yb, base_a, base_b, to_series, baseline, mode, k);
    emit_quad(
        id.x,
        area_corner_ndc(tf, piece, false, false, to_series),
        area_corner_ndc(tf, piece, false, true, to_series),
        area_corner_ndc(tf, piece, true, false, to_series),
        area_corner_ndc(tf, piece, true, true, to_series),
        style.color_premul,
    );
}

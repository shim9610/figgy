// The error-bar module's entry points (#752): the vertex and fragment
// entries of `errorbar_columnar.wgsl`'s error bars, stems, sketch and
// jet modes, kept apart so the vector export's error-bar emit
// (`errorbar_emit.wgsl`) assembles the same functions without them.

@vertex
fn vs_main(in: VsIn) -> ErrorBarOut {
    let tf = transform;
    // segment: 0 Y-stem, 1 cap@y_lo, 2 cap@y_hi, 3 X-stem, 4 cap@x_lo,
    // 5 cap@x_hi.
    let seg = in.vi / 6u;

    // Disabled directions collapse at the anchor, caps included.
    if (!errorbar_segment_enabled(style.primitive_flags, seg)) {
        return errorbar_collapsed(tf, in.x, in.y);
    }

    let g = errorbar_segment(
        seg,
        errorbar_sample(in),
        errorbar_stroke(style.line_width_px, style.cap_half_px, style.cap_width_px),
    );
    return errorbar_vertex(tf, g, in.vi, 0.0, 0.0);
}

// The bar's colour over the bare stroke's coverage (#765).
@fragment
fn fs_main(in: ErrorBarOut) -> @location(0) vec4<f32> {
    let c = errorbar_fragment_color(in.across_px, in.half_stroke, style.color_premul);
    if (c.a <= 0.0) {
        discard;
    }
    return c;
}

@vertex
fn vs_mapped(in: VsMappedIn, @builtin(instance_index) inst: u32) -> MappedOut {
    let tf = transform;
    let resolved = resolve_errorbar_mapped_style(in.style_index, inst);
    let seg = in.vi / 6u;

    var base = errorbar_collapsed(tf, in.x, in.y);
    if (errorbar_segment_enabled(style.primitive_flags, seg)) {
        let g = errorbar_segment(
            seg,
            ErrorBarSample(in.x, in.y, in.err_y_lo, in.err_y_hi, in.err_x_lo, in.err_x_hi),
            errorbar_stroke(resolved.line_width_px, resolved.cap_half_px, resolved.cap_width_px),
        );
        base = errorbar_vertex(tf, g, in.vi, 0.0, 0.0);
    }
    var out: MappedOut;
    out.pos = base.pos;
    out.color_premul = resolved.color_premul;
    out.across_px = base.across_px;
    out.half_stroke = base.half_stroke;
    return out;
}

@fragment
fn fs_mapped(in: MappedOut) -> @location(0) vec4<f32> {
    let c = errorbar_fragment_color(in.across_px, in.half_stroke, in.color_premul);
    if (c.a <= 0.0) {
        discard;
    }
    return c;
}

// The sketch errorbar uses the same six-quad construction as vs_main, but each
// quad end (A/B along the bar-length parameter) is displaced perpendicular to
// its stroke by `errorbar_sketch_offset`: amplitude · noise(2·seg + end,
// seed + instance_index). The integer lattice input samples the noise at
// lattice points, giving every one of the 12 quad ends an independent
// deterministic offset; both corners of an end share it, so strokes tilt
// without changing width. No subdivision — bars are short, corner
// perturbation suffices. A disabled direction stays collapsed to the
// anchor WITHOUT wobble (a displaced zero-area quad would gain area and
// rasterize).
@vertex
fn vs_sketch(in: VsIn, @builtin(instance_index) inst: u32) -> ErrorBarOut {
    let tf = transform;
    // segment: 0 Y-stem, 1 cap@y_lo, 2 cap@y_hi, 3 X-stem, 4 cap@x_lo,
    // 5 cap@x_hi.
    let seg = in.vi / 6u;

    if (!errorbar_segment_enabled(style.primitive_flags, seg)) {
        return errorbar_collapsed(tf, in.x, in.y);
    }

    let g = errorbar_segment(
        seg,
        errorbar_sample(in),
        errorbar_stroke(style.line_width_px, style.cap_half_px, style.cap_width_px),
    );

    let amp = max(transform.style_params[0].x, 0.0);
    let seed = (u32(transform.style_params[0].z) ^ style.series_salt) + styled_point_index(inst);
    return errorbar_vertex(
        tf,
        g,
        in.vi,
        errorbar_sketch_offset(amp, seed, seg, true),
        errorbar_sketch_offset(amp, seed, seg, false),
    );
}

@vertex
fn vs_stem(in: VsIn) -> StemOut {
    return stem_vertex(in, style.line_width_px * 0.5, 0.0, 0.0, ERRORBAR_AA_EXTENT_PX);
}

// The sketch stem: the error bar's corner wobble at its two ends.
@vertex
fn vs_stem_sketch(in: VsIn, @builtin(instance_index) inst: u32) -> StemOut {
    let amp = max(transform.style_params[0].x, 0.0);
    let seed = (u32(transform.style_params[0].z) ^ style.series_salt) + styled_point_index(inst);
    let seg = stem_quad(style.primitive_flags);
    return stem_vertex(
        in,
        style.line_width_px * 0.5,
        errorbar_sketch_offset(amp, seed, seg, true),
        errorbar_sketch_offset(amp, seed, seg, false),
        ERRORBAR_AA_EXTENT_PX,
    );
}

@fragment
fn fs_stem(in: StemOut) -> @location(0) vec4<f32> {
    if (!dash_pattern_on(in.along_px, style.dash, style.dash_len)) {
        discard;
    }
    let c = errorbar_fragment_color(in.across_px, in.half_stroke, style.color_premul);
    if (c.a <= 0.0) {
        discard;
    }
    return c;
}

@vertex
fn vs_jet(in: VsIn, @builtin(instance_index) inst: u32) -> JetOut {
    let tf = transform;
    let seg = in.vi / 6u;

    var out: JetOut;
    out.seed_inst = (u32(transform.style_params[0].w) ^ style.series_salt) + styled_point_index(inst);
    out.kind = select(1u, 0u, seg == 0u || seg == 3u);
    out.t_src = 0.5;
    out.local = vec2<f32>(0.0, 0.0);
    if ((style.primitive_flags & ERRORBAR_STEM) != 0u) {
        return stem_jet(in, out);
    }

    if (!errorbar_segment_enabled(style.primitive_flags, seg)) {
        let anchor = data_to_ndc(tf, in.x, in.y);
        out.pos = vec4<f32>(anchor, 0.0, 1.0);
        return out;
    }

    let g = errorbar_segment(
        seg,
        errorbar_sample(in),
        errorbar_jet_stroke(style.line_width_px, style.cap_half_px),
    );
    if (seg == 0u) {
        out.t_src = pair_value(in.err_y_lo) / max(pair_value(in.err_y_lo) + pair_value(in.err_y_hi), 1e-6);
    } else if (seg == 3u) {
        out.t_src = pair_value(in.err_x_lo) / max(pair_value(in.err_x_lo) + pair_value(in.err_x_hi), 1e-6);
    }

    let corner = errorbar_corner(in.vi);
    let at_a = corner.at_a;
    let side = corner.side;
    let ndc = errorbar_corner_ndc(tf, g, at_a, side * g.half_stroke);

    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    // Beams: (cross side, longitudinal 0/1). Knots: square corner coords —
    // the along-axis corner sign doubles as the local x.
    let along = select(1.0, -1.0, at_a);
    out.local = select(
        vec2<f32>(along, side),
        vec2<f32>(side, select(1.0, 0.0, at_a)),
        out.kind == 0u,
    );
    return out;
}

@fragment
fn fs_jet(in: JetOut) -> @location(0) vec4<f32> {
    let tint = style.color_premul.rgb;
    var col = vec3<f32>(0.0);
    if (in.kind == 0u) {
        // Beam: gaussian cross-profile (FWHM ≈ the core stroke width inside
        // the 4× halo quad), tapering away from the jet source, with a soft
        // wisp modulation so the plasma reads organic.
        let cross = exp(-11.0 * in.local.x * in.local.x);
        let dn = abs(in.local.y - in.t_src) / max(max(in.t_src, 1.0 - in.t_src), 1e-3);
        let taper = mix(1.0, 0.30, clamp(dn, 0.0, 1.0));
        let wisp = 0.85 + 0.30 * sketch_noise(in.local.y * 6.0, in.seed_inst);
        let i = 0.6 * cross * taper * wisp;
        col = tint * i + vec3<f32>(1.0) * (0.18 * cross * cross * taper);
    } else {
        // Terminal shock knot: hot whitened core + tinted halo, clipped at
        // the quad edge.
        let r = length(in.local);
        let lim = 1.0 - smoothstep(0.85, 1.0, r);
        let core = exp(-5.5 * r * r);
        let halo = exp(-2.2 * r);
        col = (tint * (1.1 * core + 0.35 * halo) + vec3<f32>(0.95) * 0.55 * core * core) * lim;
    }
    let a = max(col.r, max(col.g, col.b));
    if (a <= 0.003) {
        discard;
    }
    return vec4<f32>(col, a);
}

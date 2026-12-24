// The scatter module's entry points (#752): the vertex and fragment
// entries of `scatter_columnar.wgsl`'s markers, pick rings, sketch and
// constellation modes, kept apart so the vector export's marker emit
// (`scatter_emit.wgsl`) assembles the same functions without them.

@vertex
fn vs_main(in: VsIn) -> VsOut {
    let tf = transform;
    return scatter_vertex(in, sample_valid(tf, in.x, in.y), data_to_ndc(tf, in.x, in.y));
}

@vertex
fn vs_ternary(in: VsTernaryIn) -> VsOut {
    let base = VsIn(in.quad_pos, in.x, in.y);
    return scatter_vertex(base, ternary_sample_valid(in.x, in.y, in.c), ternary_ndc(transform, in.x, in.y, in.c));
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    return marker_fragment(in);
}

@vertex
fn vs_3d(in: VsZIn) -> VsOut {
    return point_3d_vertex(in);
}

@vertex
fn vs_3d_pick(in: VsZIn, @builtin(instance_index) inst: u32) -> VsPickOut {
    let v = point_3d_vertex(in);
    var out: VsPickOut;
    out.pos = v.pos;
    out.local_pos = v.local_pos;
    out.index = inst;
    return out;
}

/// The ID pick of a precise 3D marker: the series' pick id, kind 1 (a
/// point) and the point's index, where the marker is at least half covered.
@fragment
fn fs_3d_pick(in: VsPickOut) -> @location(0) vec4<u32> {
    if (precise_marker_alpha(in.local_pos) < 0.5) {
        discard;
    }
    return vec4<u32>(view3d_pick_id(), 1u, in.index, 0u);
}

@vertex
fn vs_mapped(in: VsMappedIn, @builtin(instance_index) inst: u32) -> VsMappedOut {
    let tf = transform;
    return mapped_vertex(in, inst, sample_valid(tf, in.x, in.y), data_to_ndc(tf, in.x, in.y));
}

@vertex
fn vs_ternary_mapped(in: VsTernaryMappedIn, @builtin(instance_index) inst: u32) -> VsMappedOut {
    return mapped_vertex(ternary_mapped_in(in), inst, ternary_sample_valid(in.x, in.y, in.c), ternary_ndc(transform, in.x, in.y, in.c));
}

/// A 3D chart's marker in the panel composite (#564): `fs_main` faded by
/// the depth cue. The live ring and the pick keep their own entries.
@fragment
fn fs_3d(in: VsOut) -> @location(0) vec4<f32> {
    return depth_cue(marker_fragment(in), in.pos.z);
}

/// A 3D chart's mapped marker in the panel composite (#564): `fs_mapped`
/// faded by the depth cue.
@fragment
fn fs_3d_mapped(in: VsMappedOut) -> @location(0) vec4<f32> {
    return depth_cue(mapped_marker_fragment(in), in.pos.z);
}

@fragment
fn fs_mapped(in: VsMappedOut) -> @location(0) vec4<f32> {
    return mapped_marker_fragment(in);
}

@vertex
fn vs_3d_mapped(in: VsZMappedIn, @builtin(instance_index) inst: u32) -> VsMappedOut {
    return mapped_point_3d_vertex(in, inst);
}

@vertex
fn vs_3d_mapped_pick(in: VsZMappedIn, @builtin(instance_index) inst: u32) -> VsMappedPickOut {
    let v = mapped_point_3d_vertex(in, inst);
    var out: VsMappedPickOut;
    out.pos = v.pos;
    out.local_pos = v.local_pos;
    out.radius_px = v.radius_px;
    out.shape_id = v.shape_id;
    out.index = inst;
    return out;
}

/// The ID pick of a mapped 3D marker (see `fs_3d_pick`).
@fragment
fn fs_3d_mapped_pick(in: VsMappedPickOut) -> @location(0) vec4<u32> {
    if (mapped_marker_alpha(in.local_pos, in.radius_px, in.shape_id) < 0.5) {
        discard;
    }
    return vec4<u32>(view3d_pick_id(), 1u, in.index, 0u);
}

@vertex
fn vs_pick_ring(in: VsIn, @builtin(instance_index) inst: u32) -> VsPickRingOut {
    let tf = transform;
    return ring_vertex(in, inst, sample_valid(tf, in.x, in.y), data_to_ndc(tf, in.x, in.y));
}

@vertex
fn vs_pick_ring_ternary(in: VsTernaryIn, @builtin(instance_index) inst: u32) -> VsPickRingOut {
    let base = VsIn(in.quad_pos, in.x, in.y);
    return ring_vertex(base, inst, ternary_sample_valid(in.x, in.y, in.c), ternary_ndc(transform, in.x, in.y, in.c));
}

@vertex
fn vs_pick_ring_3d(in: VsZIn, @builtin(instance_index) inst: u32) -> VsPickRingOut {
    let base = VsIn(in.quad_pos, in.x, in.y);
    let live = project_box_live(view3d_point_t(in.x, in.y, in.z));
    return ring_vertex(base, inst, view3d_point_valid(transform, in.x, in.y, in.z), live.xy / live.w);
}

@vertex
fn vs_pick_ring_mapped(in: VsMappedIn, @builtin(instance_index) inst: u32) -> VsPickRingOut {
    let tf = transform;
    return mapped_ring_vertex(in, inst, sample_valid(tf, in.x, in.y), data_to_ndc(tf, in.x, in.y));
}

@vertex
fn vs_pick_ring_ternary_mapped(in: VsTernaryMappedIn, @builtin(instance_index) inst: u32) -> VsPickRingOut {
    return mapped_ring_vertex(ternary_mapped_in(in), inst, ternary_sample_valid(in.x, in.y, in.c), ternary_ndc(transform, in.x, in.y, in.c));
}

@vertex
fn vs_pick_ring_3d_mapped(in: VsZMappedIn, @builtin(instance_index) inst: u32) -> VsPickRingOut {
    let live = project_box_live(view3d_point_t(in.x, in.y, in.z));
    return mapped_ring_vertex(z_mapped_in(in), inst, view3d_point_valid(transform, in.x, in.y, in.z), live.xy / live.w);
}

@fragment
fn fs_pick_ring(in: VsPickRingOut) -> @location(0) vec4<f32> {
    if (!polar_fragment_visible(in.polar_px, in.polar_limits, in.polar_sector)) {
        discard;
    }
    let radius = max(in.radius_px, 0.0);
    let stroke = max(style.line_width_px, 0.5);
    let half_px = radius + stroke * 0.5 + QUAD_MARGIN_PX;
    let d = abs(length(in.local_pos * half_px) - radius) - stroke * 0.5;
    let aa = max(fwidth(d), 0.5);
    let alpha = 1.0 - smoothstep(-aa, aa, d);
    if (alpha <= 0.0) {
        discard;
    }
    return style.color_premul * alpha;
}

@vertex
fn vs_sketch(in: VsIn, @builtin(instance_index) inst: u32) -> VsSketchOut {
    let tf = transform;
    if (!sample_valid(tf, in.x, in.y)) {
        var masked: VsSketchOut;
        masked.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        return masked;
    }
    let center_ndc = data_to_ndc(tf, in.x, in.y);

    let wobble = sketch_marker_wobble_px(transform.style_params[0].x, style.point_radius_px);
    let half_px = visual_shape_radius(base_shape_id(style.shape_id), style.point_radius_px)
        + QUAD_MARGIN_PX
        + wobble;
    let world = center_ndc + in.quad_pos * (half_px * transform.pixel_to_ndc);

    var out: VsSketchOut;
    out.pos = vec4<f32>(world, 0.0, 1.0);
    out.polar_px = polar_clip_offset(tf, out.pos.xy);
    out.polar_limits = polar_clip_limits(tf);
    out.polar_sector = polar_clip_sector(tf);
    out.local_pos = in.quad_pos;
    out.seed_inst = (u32(transform.style_params[0].z) ^ style.series_salt) + styled_point_index(inst);
    out.wobble_px = wobble;
    return out;
}

@fragment
fn fs_sketch(in: VsSketchOut) -> @location(0) vec4<f32> {
    if (!polar_fragment_visible(in.polar_px, in.polar_limits, in.polar_sector)) {
        discard;
    }
    let r = style.point_radius_px;
    let filled = shape_is_filled(style.shape_id);
    let base = base_shape_id(style.shape_id);
    let visual_r = visual_shape_radius(base, r);
    // Pixel-space position — same expanded scale as the vs_sketch quad.
    let p = in.local_pos * (visual_r + QUAD_MARGIN_PX + in.wobble_px);

    let d = sketch_marker_distance(base, p, visual_r, filled, in.wobble_px, in.seed_inst);

    let aa = max(fwidth(d), MARKER_AA_MIN_PX);
    let edge = marker_edge(d, filled);
    let alpha = 1.0 - smoothstep(-aa, aa, edge);
    if (alpha <= 0.0) {
        discard;
    }
    return style.color_premul * alpha;
}

@vertex
fn vs_constellation_star(in: VsIn, @builtin(instance_index) inst: u32) -> VsConstellationStarOut {
    let tf = transform;
    if (!sample_valid(tf, in.x, in.y)) {
        var masked: VsConstellationStarOut;
        masked.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        return masked;
    }
    let center_ndc = data_to_ndc(tf, in.x, in.y);

    let seed = style.series_salt;

    let global_inst = styled_point_index(inst);
    let u_b = sketch_hash01(global_inst, seed ^ 0x86A9u);
    let brightness = 0.22 + 0.78 * pow(u_b, 2.4);
    let star_radius = constellation_star_radius(style.point_radius_px, global_inst, seed);
    let half_px = star_radius * 4.0 + QUAD_MARGIN_PX;
    let world = center_ndc + in.quad_pos * (half_px * transform.pixel_to_ndc);

    let h_t = sketch_hash01(global_inst, seed ^ 0x7E47u);
    let t_norm = mix(0.08, 0.92, h_t);
    let tint = textureLoad(
        cons_lut_tex,
        vec2<i32>(i32(clamp(t_norm, 0.0, 1.0) * 255.0), 0),
        0,
    ).rgb;

    var out: VsConstellationStarOut;
    out.pos = vec4<f32>(world, 0.0, 1.0);
    out.polar_px = polar_clip_offset(tf, out.pos.xy);
    out.polar_limits = polar_clip_limits(tf);
    out.polar_sector = polar_clip_sector(tf);
    out.uv = in.quad_pos * 0.5 + vec2<f32>(0.5, 0.5);
    out.tint = tint;
    out.brightness = brightness;
    return out;
}

@fragment
fn fs_constellation_star(in: VsConstellationStarOut) -> @location(0) vec4<f32> {
    if (!polar_fragment_visible(in.polar_px, in.polar_limits, in.polar_sector)) {
        discard;
    }
    let s = textureSampleLevel(cons_psf_tex, cons_samp, in.uv, 0.0);
    let col = (vec3<f32>(1.0) * s.r + in.tint * s.g) * in.brightness;
    let a = clamp(max(col.r, max(col.g, col.b)), 0.0, 1.0);
    let marker_opacity = clamp(style.color_premul.a, 0.0, 1.0);
    let star_opacity = clamp(transform.style_params[0].x, 0.0, 1.0) * marker_opacity;
    let out_a = a * star_opacity;
    if (out_a <= 0.002) {
        discard;
    }
    return vec4<f32>(min(col, vec3<f32>(a)) * star_opacity, out_a);
}

@vertex
fn vs_planet(in: VsIn, @builtin(instance_index) inst: u32) -> VsPlanetOut {
    let tf = transform;
    if (!sample_valid(tf, in.x, in.y)) {
        var masked: VsPlanetOut;
        masked.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        return masked;
    }
    let center_ndc = data_to_ndc(tf, in.x, in.y);

    let half_px = style.point_radius_px * PLANET_QUAD_EXTENT + QUAD_MARGIN_PX;
    let world = center_ndc + in.quad_pos * (half_px * transform.pixel_to_ndc);

    var out: VsPlanetOut;
    out.pos = vec4<f32>(world, 0.0, 1.0);
    out.polar_px = polar_clip_offset(tf, out.pos.xy);
    out.polar_limits = polar_clip_limits(tf);
    out.polar_sector = polar_clip_sector(tf);
    out.local_pos = in.quad_pos;
    out.seed_inst = (u32(transform.style_params[0].w) ^ style.series_salt) + styled_point_index(inst);
    out.rim_gain = clamp(transform.style_params[1].w, 0.0, 2.0);
    return out;
}

@fragment
fn fs_planet(in: VsPlanetOut) -> @location(0) vec4<f32> {
    if (!polar_fragment_visible(in.polar_px, in.polar_limits, in.polar_sector)) {
        discard;
    }
    let r_planet = max(style.point_radius_px, 1.0);
    let p = in.local_pos * (r_planet * PLANET_QUAD_EXTENT + QUAD_MARGIN_PX);
    let dist = length(p);
    let aa = max(fwidth(dist), 0.5);

    // Per-point variation channels.
    let h_arch = sketch_hash01(in.seed_inst, 0xA2C4u);
    let h_spin = sketch_hash01(in.seed_inst, 0x591Eu);

    // Ring frame: rotate into the ring plane. Position angle = series shape
    // mapping ± a small per-point jitter (real systems aren't aligned).
    let phi = planet_ring_phi(style.shape_id, in.seed_inst);
    let cphi = cos(phi);
    let sphi = sin(phi);
    let q = planet_ring_frame(p, phi);

    // ── Physically consistent ring/planet frame ──
    // The ring lies in the planet's EQUATORIAL plane. With the projected
    // ellipse ratio RING_INCL = sin(i), the spin pole is
    //   P  = (0, cos i, sin i)   (screen-up in ring frame, tipped toward
    //                             the viewer — the north pole is visible)
    // and the equatorial basis is
    //   e1 = (1, 0, 0),  e2 = P × e1 = (0, sin i, −cos i).
    // e2's far hemisphere projects to +q.y, so the UPPER ring half is the
    // far (occluded) one and the lower half passes in front — and surface
    // latitude derives from the same pole, which is what makes the bands
    // bow with exactly the ring's curvature family (the Saturn look).
    let sin_i = RING_INCL;
    let cos_i = sqrt(1.0 - sin_i * sin_i);

    // Projected ring ellipse: radial coordinate in ring-plane units.
    let rho = planet_ring_rho(q, r_planet);
    let in_band = rho > RING_INNER && rho < RING_OUTER;
    var ring_a = 0.0;
    var ring_rgb = vec3<f32>(0.0);
    if (in_band) {
        let u = (rho - RING_INNER) / (RING_OUTER - RING_INNER);
        // textureSampleLevel, NOT textureSample: this branch is non-uniform
        // (fragment-position dependent), and browser WGSL (Tint) hard-rejects
        // implicit-derivative sampling there — the whole module fails to
        // compile, which blanks every scatter draw on wasm. The bake
        // textures are single-mip, so explicit LOD 0 is pixel-identical.
        let s = textureSampleLevel(cons_ring_tex, cons_samp, vec2<f32>(u, 0.5), 0.0);
        // Edge AA along the band borders.
        let band_aa = smoothstep(RING_INNER, RING_INNER + 0.06, rho)
            * (1.0 - smoothstep(RING_OUTER - 0.06, RING_OUTER, rho));
        ring_a = s.a * band_aa;
        ring_rgb = s.rgb;

        // Planet shadow on the ring — the REAL model: the shadow is the
        // planet's anti-light cylinder cutting the ring plane, not "the
        // whole back half" (a binary front/back gate puts a hard seam where
        // the ring crosses the major axis). Reconstruct the ring point in
        // 3D (ring plane: depth z = −u2·cos i with u2 = q.y / sin i), put
        // the light in the same rotated frame, and shade smoothly inside
        // the cylinder behind the body.
        let ring_p3 = vec3<f32>(q.x, q.y, -q.y * cos_i / max(sin_i, 1e-4)) / r_planet;
        let l0 = normalize(vec3<f32>(-0.55, 0.5, 0.62));
        let lq = vec3<f32>(
            l0.x * cphi + l0.y * sphi,
            -l0.x * sphi + l0.y * cphi,
            l0.z,
        );
        let t_axis = dot(ring_p3, lq);
        let d_perp = length(ring_p3 - lq * t_axis);
        let umbra = (1.0 - smoothstep(0.92, 1.18, d_perp))
            * smoothstep(0.05, 0.45, -t_axis);
        ring_rgb = ring_rgb * (1.0 - 0.8 * umbra);
    }
    // Lower half (q.y < 0) passes in FRONT of the planet, upper half behind.
    let ring_front = q.y < 0.0;

    // Planet disc + sphere shading.
    let disc = 1.0 - smoothstep(r_planet - aa, r_planet + aa, dist);
    var planet_rgb = vec3<f32>(0.0);
    if (disc > 0.0) {
        let pr = min(dist / r_planet, 0.9999);
        let z = sqrt(1.0 - pr * pr);
        let n = vec3<f32>(p.x / r_planet, p.y / r_planet, z);
        // Light from the upper-left, slightly toward the viewer.
        let l = normalize(vec3<f32>(-0.55, 0.5, 0.62));
        let diff = max(dot(n, l), 0.0);
        let limb = pow(max(z, 0.0), 0.45);

        // Sphere point in the ring frame (q.x, q.y, z toward viewer).
        let nq = vec3<f32>(q.x / r_planet, q.y / r_planet, z);
        // Latitude about the ring-plane pole; longitude in the equatorial
        // basis, spun per point.
        let lat = asin(clamp(nq.y * cos_i + nq.z * sin_i, -1.0, 1.0));
        let lon = atan2(nq.y * sin_i - nq.z * cos_i, nq.x);
        let arch = u32(h_arch * 4.0) % 4u;
        let tile = vec2<f32>(f32(arch % 2u), f32(arch / 2u));
        let inner_uv = vec2<f32>(
            fract(lon / 6.2831853 + 0.5 + h_spin),
            lat / 3.1415927 + 0.5,
        ) * 0.94 + vec2<f32>(0.03, 0.03);
        let uv = (tile + inner_uv) * 0.5;
        // Explicit LOD for the same Tint uniformity rule as the ring sample.
        let albedo = textureSampleLevel(cons_planet_atlas, cons_samp, uv, 0.0).rgb;

        planet_rgb = albedo * (0.18 + 0.88 * diff) * limb;
    }

    // Atmospheric rim glow — the series color's only appearance. Soft
    // exponential falloff outside the disc, not a hard shell.
    let rim = select(0.0, planet_rim_glow(dist, r_planet, in.rim_gain), dist > r_planet - aa);
    let rim_rgb = style.color_premul.rgb * rim;

    // Compose, premultiplied: back ring (occluded by the disc) → planet →
    // front ring over the planet → rim glow outside.
    var rgb = vec3<f32>(0.0);
    var a = 0.0;
    if (!ring_front) {
        let behind_a = ring_a * (1.0 - disc);
        rgb = ring_rgb * behind_a;
        a = behind_a;
    }
    rgb = rgb * (1.0 - disc) + planet_rgb * disc;
    a = a * (1.0 - disc) + disc;
    if (ring_front) {
        rgb = rgb * (1.0 - ring_a) + ring_rgb * ring_a;
        a = a * (1.0 - ring_a) + ring_a;
    }
    rgb = rgb + rim_rgb * (1.0 - a);
    a = a + rim * (1.0 - a);

    if (a <= PLANET_ALPHA_FLOOR) {
        discard;
    }
    return vec4<f32>(rgb, a);
}

// The line module's entry points (#752): the vertex and fragment entries
// of `line_columnar.wgsl`'s strokes, area fills, sketch, ternary, 3D and
// constellation modes, kept apart so the vector export's line emit
// (`line_emit.wgsl`) assembles the same functions without them.

@vertex
fn vs_main(in: VsIn, arc: VsArc, @builtin(vertex_index) vid: u32) -> VsOut {
    return line_vertex(in, arc, vid);
}

@vertex
fn vs_ternary(in: VsIn, arc: VsArc, c: VsTernaryC, @builtin(vertex_index) vid: u32) -> VsOut {
    let tf = transform;
    if (!ternary_sample_valid(in.x_a, in.y_a, c.c_a) || !ternary_sample_valid(in.x_b, in.y_b, c.c_b)) {
        var masked: VsOut;
        masked.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        return masked;
    }
    let slot = strip_slot(vid, 4u);
    var piece = step_piece(in.x_a, in.y_a, in.x_b, in.y_b, LINE_STEP_LINEAR, slot.piece);
    // The third component places the ends too: equal x and y are not one
    // point here.
    piece.axis = STEP_AXIS_NONE;
    let a_ndc = ternary_ndc(tf, in.x_a, in.y_a, c.c_a);
    let b_ndc = ternary_ndc(tf, in.x_b, in.y_b, c.c_b);
    return line_stroke_vertex(tf, in, arc, LINE_STEP_LINEAR, slot, piece, a_ndc, b_ndc);
}

@vertex
fn vs_3d(in: VsIn, arc: VsArc, z: VsZ, @builtin(vertex_index) vid: u32) -> VsOut {
    return line_3d_vertex(in, arc, z, vid);
}

@vertex
fn vs_3d_pick(in: VsIn, arc: VsArc, z: VsZ, @builtin(vertex_index) vid: u32, @builtin(instance_index) inst: u32) -> VsLinePickOut {
    let v = line_3d_vertex(in, arc, z, vid);
    var out: VsLinePickOut;
    out.pos = v.pos;
    out.dist_px = v.dist_px;
    out.along_px = v.along_px;
    out.side_px = v.side_px;
    out.segment_len_px = v.segment_len_px;
    out.index = inst;
    // The pick draws through a matrix that maps the cursor's pixel onto a
    // 1x1 target, so the stroke is clipped to that pixel's surroundings
    // and `along_px` / `segment_len_px` measure the clipped piece. The
    // nearer end is decided on the whole chord instead: the corner's
    // fraction along a → b, both ends placed as `line_3d_vertex` places
    // them (an affine map of the screen, so the fraction is the screen's).
    let half_w = max(style.line_width_px, 1.0) * 0.5;
    let t_a = view3d_point_t(in.x_a, in.y_a, z.z_a);
    let t_b = view3d_point_t(in.x_b, in.y_b, z.z_b);
    let a4 = clip_at_depth(project_box(t_a), project_box_front(t_a, half_w));
    let b4 = clip_at_depth(project_box(t_b), project_box_front(t_b, half_w));
    let a = a4.xy / a4.w;
    let ab = b4.xy / b4.w - a;
    out.chord_t = dot(v.pos.xy / v.pos.w - a, ab) / max(dot(ab, ab), 1e-30);
    return out;
}

/// The ID pick of a 3D line: the series' pick id, kind 1 (a point) and the
/// index of the segment's nearer end, where the stroke (its dashes, not
/// its gaps) is at least half covered.
@fragment
fn fs_3d_pick(in: VsLinePickOut) -> @location(0) vec4<u32> {
    let v = VsOut(in.pos, in.dist_px, in.along_px, in.side_px, in.segment_len_px,
        vec2<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    if (stroke_alpha(v) * dash_alpha(v) < 0.5) {
        discard;
    }
    let nearer = select(in.index, in.index + 1u, in.chord_t > 0.5);
    return vec4<u32>(view3d_pick_id(), 1u, nearer, 0u);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    return faded(line_fragment(in));
}

// ───────────── stroke coverage (#1028) ─────────────
// A dense or translucent line is drawn as one shape: its pieces first write
// their coverage into one channel of a coverage target with blend max
// (`fs_coverage_r`, `_g`, `_b`, `_a`: the precise stroke's own coverage, as
// `fs_main` multiplies its colour by, and zero in the other channels, which
// max leaves as they are), so where pieces overlap a sample keeps the
// largest coverage instead of blending each piece's fringe over the
// others. Four lines share one coverage pass, one channel each. One
// composite per line then blends the series' colour by its channel's
// coverage over the panel (`fs_coverage_composite_ms` per sample of a
// multisampled panel, `fs_coverage_composite_one` on a one-sample one).
// Where one piece covers a sample, the result is the stroke's colour times
// its coverage, as `fs_main` draws it.
fn line_coverage_alpha(in: VsOut) -> f32 {
    if (!polar_fragment_visible(in.polar_px, in.polar_limits, in.polar_sector)) {
        discard;
    }
    let alpha = stroke_alpha(in) * dash_alpha(in);
    if alpha <= 0.0 {
        discard;
    }
    return alpha;
}

@fragment
fn fs_coverage_r(in: VsOut) -> @location(0) vec4<f32> {
    return vec4<f32>(line_coverage_alpha(in), 0.0, 0.0, 0.0);
}

@fragment
fn fs_coverage_g(in: VsOut) -> @location(0) vec4<f32> {
    return vec4<f32>(0.0, line_coverage_alpha(in), 0.0, 0.0);
}

@fragment
fn fs_coverage_b(in: VsOut) -> @location(0) vec4<f32> {
    return vec4<f32>(0.0, 0.0, line_coverage_alpha(in), 0.0);
}

@fragment
fn fs_coverage_a(in: VsOut) -> @location(0) vec4<f32> {
    return vec4<f32>(0.0, 0.0, 0.0, line_coverage_alpha(in));
}

@group(2) @binding(8) var line_coverage_ms: texture_multisampled_2d<f32>;
@group(2) @binding(9) var line_coverage_one: texture_2d<f32>;

/// The composite's vertex: one triangle over the whole viewport (the pass's
/// scissor bounds it), with the line's channel, its instance index (the
/// draw's first instance), passed flat.
struct CoverageOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) channel: u32,
}

@vertex
fn vs_coverage_composite(
    @builtin(vertex_index) vid: u32,
    @builtin(instance_index) channel: u32,
) -> CoverageOut {
    let x = f32((vid << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(vid & 2u) * 2.0 - 1.0;
    return CoverageOut(vec4<f32>(x, y, 0.0, 1.0), channel);
}

/// The coverage target's texel under fragment position `pos`. The
/// composite entries take the position and the channel as two parameters,
/// not a varying struct, so the four moved passes' wrapper
/// (`data_render/centre.rs`) leaves them as they are: the position is the
/// pass texture's own pixel, where the coverage pass of the same pass
/// wrote it.
fn line_coverage_texel(pos: vec4<f32>) -> vec2<i32> {
    return vec2<i32>(pos.xy);
}

/// The series' colour by `coverage`, as `fs_main` blends it.
fn line_coverage_colour(coverage: f32) -> vec4<f32> {
    if coverage <= 0.0 {
        discard;
    }
    return faded(style.color_premul * coverage);
}

@fragment
fn fs_coverage_composite_ms(
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) channel: u32,
    @builtin(sample_index) sample_id: u32,
) -> @location(0) vec4<f32> {
    let texel = textureLoad(line_coverage_ms, line_coverage_texel(pos), i32(sample_id));
    return line_coverage_colour(texel[min(channel, 3u)]);
}

@fragment
fn fs_coverage_composite_one(
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) channel: u32,
) -> @location(0) vec4<f32> {
    let texel = textureLoad(line_coverage_one, line_coverage_texel(pos), 0);
    return line_coverage_colour(texel[min(channel, 3u)]);
}

/// A 3D chart's line in the panel composite (#564): `fs_main` faded by the
/// depth cue. The live highlight keeps `fs_main`.
@fragment
fn fs_3d(in: VsOut) -> @location(0) vec4<f32> {
    if (!polar_fragment_visible(in.polar_px, in.polar_limits, in.polar_sector)) {
        discard;
    }
    return faded(depth_cue(line_fragment_color(in, style.color_premul), in.pos.z));
}

@vertex
fn vs_main_mapped(in: VsIn, arc: VsArc, value: VsValue, @builtin(vertex_index) vid: u32) -> MappedVsOut {
    let tf = transform;
    let base = line_vertex(in, arc, vid);
    var out: MappedVsOut;
    out.pos = base.pos;
    out.dist_px = base.dist_px;
    out.along_px = base.along_px;
    out.side_px = base.side_px;
    out.segment_len_px = base.segment_len_px;
    out.polar_px = base.polar_px;
    out.polar_limits = base.polar_limits;
    out.polar_sector = base.polar_sector;
    // The corner's position along the unclipped segment, square cap and
    // viewport clip included, so the interpolated value is A's to B's
    // linearly along the drawn segment, as an arrowhead on it reads it.
    let a_px = data_to_px(tf, in.x_a, in.y_a);
    let b_px = data_to_px(tf, in.x_b, in.y_b);
    let d = b_px - a_px;
    let d2 = dot(d, d);
    let f = select(0.0, dot(base.pos.xy / transform.pixel_to_ndc - a_px, d) / d2, d2 > 1e-12);
    out.value = value.value_a + (value.value_b - value.value_a) * f;
    let ends_finite = ramp_finite(value.value_a.x) && ramp_finite(value.value_a.y)
        && ramp_finite(value.value_b.x) && ramp_finite(value.value_b.y);
    out.value_missing = select(1u, 0u, ends_finite);
    return out;
}

@fragment
fn fs_main_mapped(in: MappedVsOut) -> @location(0) vec4<f32> {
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
    let mapped = (line_value_map.flags & VALUE_MAP_COLOR) != 0u;
    let color = select(line_value_color(in.value), line_value_map.nan_color_premul, mapped && in.value_missing != 0u);
    return faded(line_fragment_color(stroke, color));
}

@fragment
fn fs_constellation_line(in: VsOut) -> @location(0) vec4<f32> {
    if (!polar_fragment_visible(in.polar_px, in.polar_limits, in.polar_sector)) {
        discard;
    }
    let a = clamp(transform.style_params[0].y, 0.0, 1.0);
    return line_fragment_color(in, vec4<f32>(style.color_premul.rgb * a, style.color_premul.a * a));
}

@vertex
fn vs_area(in: VsIn, base: VsAreaBase, @builtin(vertex_index) vid: u32) -> AreaOut {
    return area_vertex(in, base, vid);
}

@fragment
fn fs_area(in: AreaOut) -> @location(0) vec4<f32> {
    return faded(area_fragment(in));
}

// Subdivide each sketch line segment into S spans (k = vid/2 ∈ 0..=S,
// side = vid%2, t = k/S), displace the midline perpendicularly by
// amplitude · noise(arc_px/wavelength, seed),
// then extrude ±half_w. Arc-length parameterization makes the displacement
// continuous across the shared endpoint of adjacent segments. The outer
// points keep vs_main's square-cap extension so joints stay seamless, and
// dash phase still comes from the same cumulative arc interpolation as vs_main, so
// dashed+sketch composes for free. Invalid endpoints are explicitly masked
// before extrusion, as in the precise path.
@vertex
fn vs_sketch(in: VsIn, arc: VsArc, @builtin(vertex_index) vid: u32) -> VsOut {
    let tf = transform;
    if (!sample_valid(tf, in.x_a, in.y_a) || !sample_valid(tf, in.x_b, in.y_b)) {
        var masked: VsOut;
        masked.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        return masked;
    }
    // Each step piece is its own 2·(S+1) strip, joined like vs_main's quads.
    let mode = line_step_mode();
    let slot = strip_slot(vid, 2u * (SKETCH_SUBDIV + 1u));
    let piece = step_piece(in.x_a, in.y_a, in.x_b, in.y_b, mode, slot.piece);
    let last_piece = slot.piece + 1u == step_piece_count(mode);
    let a_ndc = data_to_ndc(tf, piece.x0, piece.y0);
    let b_ndc = step_piece_end(tf, piece, a_ndc, data_to_ndc(tf, piece.x1, piece.y1));

    let a_px = a_ndc / transform.pixel_to_ndc;
    // Copied again after the division: Metal's vertex stage may divide the
    // two equal coordinates differently (#63).
    let b_px = step_piece_end(tf, piece, a_px, b_ndc / transform.pixel_to_ndc);

    let delta = b_px - a_px;
    let len = length(delta);
    let dir = step_piece_dir(tf, piece, select(vec2<f32>(0.0, 0.0), delta / max(len, 1e-6), len > 1e-6));
    let normal_px = vec2<f32>(-dir.y, dir.x);

    let half_w = max(style.line_width_px, 1.0) * 0.5;
    let aa_extent = select(LINE_AA_EXTENT_PX, 0.0, style.dash_len > 0u);
    let geom_half_w = half_w + aa_extent;

    let k = slot.local / 2u;
    let on_pos = (slot.local & 1u) == 1u;
    let t = f32(k) / f32(SKETCH_SUBDIV);
    let center_px = mix(a_px, b_px, t);
    let side = select(-1.0, 1.0, on_pos);

    // Square caps on the outer subdivision points only (same rule and same
    // rationale as vs_main).
    var cap = 0.0;
    if (k == 0u) { cap = -geom_half_w; }
    if (k == SKETCH_SUBDIV) { cap = geom_half_w; }

    // The arc offset from A at this knot: the noise walks it from A's arc
    // pair, the dash from A's phase.
    let arc_start = step_prefix_px(tf, in, mode, slot.piece);
    let arc_end = select(arc_start + len, arc_delta(arc.arc_b, arc.arc_a), last_piece);
    let offset_at = mix(arc_start, arc_end, t);
    let seed = u32(transform.style_params[0].z) ^ style.series_salt;
    let disp = sketch_line_offset_from(arc.arc_a, offset_at, transform.style_params[0].x, transform.style_params[0].y, seed);
    let arc_at = arc_dash_phase(arc.arc_a, dash_period(style.dash, style.dash_len)) + offset_at;

    let corner_px = center_px + dir * cap + normal_px * (geom_half_w * side + disp);
    let corner_ndc = corner_px * transform.pixel_to_ndc;

    var out: VsOut;
    out.pos = vec4<f32>(corner_ndc, 0.0, 1.0);
    out.polar_px = polar_clip_offset(tf, out.pos.xy);
    out.polar_limits = polar_clip_limits(tf);
    out.polar_sector = polar_clip_sector(tf);
    out.dist_px = arc_at + select(0.0, cap, style.dash_len == 0u);
    if (style.dash_len > 0u) {
        out.dist_px = arc_at + select(0.0, -half_w, k == 0u) + select(0.0, half_w, k == SKETCH_SUBDIV);
    }
    out.along_px = t * len + cap;
    out.side_px = geom_half_w * side;
    out.segment_len_px = len;
    return out;
}

@vertex
fn vs_ribbon(in: VsIn, arc: VsArc, @builtin(vertex_index) vid: u32) -> RibbonOut {
    let tf = transform;
    if (!sample_valid(tf, in.x_a, in.y_a) || !sample_valid(tf, in.x_b, in.y_b)) {
        var masked: RibbonOut;
        masked.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        return masked;
    }
    // Step pieces: one ribbon strip per piece, joined like vs_main's quads.
    let mode = line_step_mode();
    let slot = strip_slot(vid, 2u * (CONS_RIBBON_SUBDIV + 1u));
    let piece = step_piece(in.x_a, in.y_a, in.x_b, in.y_b, mode, slot.piece);
    let last_piece = slot.piece + 1u == step_piece_count(mode);
    let a_px = data_to_px(tf, piece.x0, piece.y0);
    let b_px = step_piece_end(tf, piece, a_px, data_to_px(tf, piece.x1, piece.y1));
    let delta = b_px - a_px;
    let len = length(delta);
    let dir = step_piece_dir(tf, piece, select(vec2<f32>(0.0, 0.0), delta / max(len, 1e-6), len > 1e-6));
    let normal_px = vec2<f32>(-dir.y, dir.x);

    // Geometric half-extent = one FULL ribbon width: the gaussian profile in
    // fs_ribbon reaches ~6% of peak at the strip edge, so the geometric cut
    // is invisible under additive blending.
    let half_geom = max(transform.style_params[0].y, 1.0);

    let k = slot.local / 2u;
    let t = f32(k) / f32(CONS_RIBBON_SUBDIV);
    let side = select(-1.0, 1.0, (slot.local & 1u) == 1u);

    // Square-cap extension on both strip ends, like vs_main: adjacent
    // segments then overlap at every joint, sealing the outer-bend wedge
    // gaps a butt-ended strip leaves on curves. The ribbon pipeline blends
    // with MAX (not ADD), so the overlap cannot double-brighten.
    var cap = 0.0;
    if (k == 0u) { cap = -half_geom; }
    if (k == CONS_RIBBON_SUBDIV) { cap = half_geom; }

    let center_px = mix(a_px, b_px, t) + dir * cap;
    let corner_px = center_px + normal_px * half_geom * side;

    let seed = u32(transform.style_params[0].w) ^ style.series_salt;
    let intensity_cfg = max(transform.style_params[0].z, 0.0);
    // The arc offset from A at this knot.
    let arc_start = step_prefix_px(tf, in, mode, slot.piece);
    let arc_end = select(arc_start + len, arc_delta(arc.arc_b, arc.arc_a), last_piece);
    let offset_px = mix(arc_start, arc_end, t);

    var out: RibbonOut;
    out.pos = vec4<f32>(corner_px * transform.pixel_to_ndc, 0.0, 1.0);
    out.polar_px = polar_clip_offset(tf, out.pos.xy);
    out.polar_limits = polar_clip_limits(tf);
    out.polar_sector = polar_clip_sector(tf);
    out.cross_d = side;
    out.center_i = intensity_cfg * cons_clump(arc.arc_a, offset_px, seed);
    out.cap_d = abs(cap) / max(half_geom, 1e-6);
    return out;
}

@fragment
fn fs_ribbon(in: RibbonOut) -> @location(0) vec4<f32> {
    if (!polar_fragment_visible(in.polar_px, in.polar_limits, in.polar_sector)) {
        discard;
    }
    // FWHM = ribbon_width_px: cross_d is in strip units where the edge sits
    // one full width out, so exp(-2.77 d²) halves at d = 0.5 (= width/2).
    // The same falloff runs along the cap extension so free polyline ends
    // fade out instead of cutting square.
    let gauss = exp(-2.77 * (in.cross_d * in.cross_d + in.cap_d * in.cap_d));
    let i = in.center_i * gauss;
    return vec4<f32>(style.color_premul.rgb * i, i);
}

@vertex
fn vs_stars(
    @builtin(vertex_index) vid: u32,
    @builtin(instance_index) slot: u32,
) -> StarOut {
    let tf = transform;
    let corner = vid % 6u;

    let density = max(transform.style_params[0].x, 0.0); // stars / 100 px arc
    let seed = u32(transform.style_params[0].w) ^ style.series_salt;
    let star_scale = max(transform.style_params[1].x, 0.0);
    let spread = max(transform.style_params[1].y, 0.0);
    let star_brightness = clamp(transform.style_params[2].y, 0.0, 8.0);
    let pitch = cons_star_pitch();

    let n = star_vsp.n_points;
    let total = star_arc[n - 1u];

    // ~22% of slots re-anchor beside the PREVIOUS slot's star as a dim close
    // companion — re-deriving the primary's hashes is deterministic and free,
    // and binary pairs are a strong realism cue.
    let is_companion = cons_h(slot, 0x0B17u, seed) < 0.22 && slot > 0u;
    let primary_id = select(slot, slot - 1u, is_companion);

    // Stratified arc position: one candidate per `pitch` px of arc, jittered
    // inside its stratum, as an exact arc pair (§5.6 arc pairs). Attributes
    // hash slot IDS (not positions), so the pattern upstream of a data edit
    // stays put.
    let arc_here = arc_slot_position(
        primary_id,
        0.5 + 0.8 * (cons_h(primary_id, 0x0701u, seed) - 0.5),
        pitch,
    );

    // Existence gate: expected stars per slot = density * pitch / 100.
    // Keep this independent of the clump field so the line is sewn uniformly
    // by arc length rather than looking denser around particular samples.
    let p_exist = clamp(density * pitch / 100.0, 0.0, 1.0);
    // A slot the existence gate drops draws nothing: skip its segment search
    // and arc arithmetic (most slots at the default density).
    if (!(cons_h(slot, 0x0E15u, seed) < p_exist)) {
        var dropped: StarOut;
        dropped.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        return dropped;
    }
    var alive = arc_less(arc_here, total);

    // Binary search: greatest g with prefix[g] <= arc_here; segment (g, g+1).
    let lo = arc_walk_segment(n, arc_here);
    let seg_a = star_arc[lo];
    let seg_len = arc_delta(star_arc[lo + 1u], seg_a);
    // The slot's offset from the segment's start.
    let arc_from_a = arc_delta(arc_here, seg_a);
    // NaN-gap segments contribute zero prefix advance — a slot landing on a
    // flat span (boundary ties) dies instead of drawing inside a gap.
    if (seg_len <= 0.0) { alive = false; }
    let t = clamp(arc_from_a / max(seg_len, 1e-6), 0.0, 1.0);

    if (!sample_valid(tf, star_pool_pair(star_vsp.x_base, lo), star_pool_pair(star_vsp.y_base, lo))
        || !sample_valid(tf, star_pool_pair(star_vsp.x_base, lo + 1u), star_pool_pair(star_vsp.y_base, lo + 1u))) {
        var masked: StarOut;
        masked.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        return masked;
    }

    // Walk the segment's step pieces to the one holding `arc_here`; a linear
    // polyline has the single piece lo → lo + 1 and keeps t as computed.
    let x_lo = star_pool_pair(star_vsp.x_base, lo);
    let y_lo = star_pool_pair(star_vsp.y_base, lo);
    let x_hi = star_pool_pair(star_vsp.x_base, lo + 1u);
    let y_hi = star_pool_pair(star_vsp.y_base, lo + 1u);
    var piece = step_piece(x_lo, y_lo, x_hi, y_hi, star_vsp.mode, 0u);
    var t_piece = t;
    let pieces = step_piece_count(star_vsp.mode);
    if (pieces > 1u) {
        var arc_in = arc_from_a;
        var k = 0u;
        loop {
            piece = step_piece(x_lo, y_lo, x_hi, y_hi, star_vsp.mode, k);
            let piece_len = step_piece_len_px(tf, piece);
            if (k + 1u >= pieces || arc_in <= piece_len) {
                t_piece = clamp(arc_in / max(piece_len, 1e-6), 0.0, 1.0);
                break;
            }
            arc_in = arc_in - piece_len;
            k = k + 1u;
        }
    }
    let a_px = data_to_px(tf, piece.x0, piece.y0);
    let b_px = step_piece_end(tf, piece, a_px, data_to_px(tf, piece.x1, piece.y1));
    let delta = b_px - a_px;
    let len = length(delta);
    let dir = step_piece_dir(tf, piece, select(vec2<f32>(0.0, 0.0), delta / max(len, 1e-6), len > 1e-6));
    let normal_px = vec2<f32>(-dir.y, dir.x);
    // Also kills non-finite endpoints (NaN comparisons are false).
    if (!(len > 1e-6)) { alive = false; }

    // Perpendicular scatter: sum of two uniforms → triangular ≈ gaussian-ish.
    let g1 = cons_h(primary_id, 0x0FF1u, seed);
    let g2 = cons_h(primary_id, 0x0FF2u, seed);
    let off = (g1 + g2 - 1.0) * spread * 1.7;

    // Brightness power law — most stars faint, rare bright anchors. The
    // exponent (faint_bias, style_params[1].z) is the luminosity-function
    // slope: higher = more faint dust per anchor.
    let faint_bias = clamp(transform.style_params[1].z, 0.5, 24.0);
    let u_b = cons_h(primary_id, 0x86A9u, seed);
    var b = 0.12 + 0.88 * pow(u_b, faint_bias);
    if (is_companion) {
        b = b * 0.35;
    }

    // Temperature is a population mix driven by local density, then mapped
    // through the blackbody LUT. Vertex stages use textureLoad because they
    // have no implicit derivatives.
    let pop = clamp(cons_pop(arc_here, 0.0, seed), 0.0, 1.0);
    let h_t = cons_h(primary_id, 0x7E47u, seed);
    let t_norm = mix(mix(0.04, 0.30, h_t), mix(0.45, 0.95, h_t), pop);
    let tint = textureLoad(
        cons_lut_tex,
        vec2<i32>(i32(clamp(t_norm, 0.0, 1.0) * 255.0), 0),
        0,
    ).rgb;

    // Star radius (px): brighter → bigger (PSF wings cross the saturation
    // threshold further out). The quad leaves 4× room for the halo.
    let r_star = star_scale * (0.9 + 3.4 * pow(b, 0.7));
    let quad_half = r_star * 4.0;

    var center = mix(a_px, b_px, t_piece) + normal_px * off;
    if (is_companion) {
        let ang = cons_h(slot, 0x0A46u, seed) * 6.2831853;
        // px-denominated structure constant — scales with the resolution
        // factor so binary pairs keep their separation relative to the stars.
        let sep = (2.0 + 2.0 * cons_h(slot, 0x0D15u, seed)) * cons_structure_scale();
        center = center + vec2<f32>(cos(ang), sin(ang)) * sep;
    }

    var c: vec2<f32>;
    switch corner {
        case 0u, 3u: { c = vec2<f32>(-1.0, -1.0); }
        case 1u: { c = vec2<f32>(1.0, -1.0); }
        case 2u, 4u: { c = vec2<f32>(1.0, 1.0); }
        default: { c = vec2<f32>(-1.0, 1.0); }
    }
    // Dead slots collapse to zero area.
    let q = quad_half * select(0.0, 1.0, alive);
    let corner_px = center + c * q;

    var out: StarOut;
    out.pos = vec4<f32>(corner_px * transform.pixel_to_ndc, 0.0, 1.0);
    out.polar_px = polar_clip_offset(tf, out.pos.xy);
    out.polar_limits = polar_clip_limits(tf);
    out.polar_sector = polar_clip_sector(tf);
    out.uv = c * 0.5 + vec2<f32>(0.5, 0.5);
    out.tint = tint;
    out.brightness = b * star_brightness;
    return out;
}

@fragment
fn fs_stars(in: StarOut) -> @location(0) vec4<f32> {
    if (!polar_fragment_visible(in.polar_px, in.polar_limits, in.polar_sector)) {
        discard;
    }
    // Explicit LOD by repo rule (shader_consistency lint) — single-mip PSF.
    let s = textureSampleLevel(cons_psf_tex, cons_samp, in.uv, 0.0);
    // Keep the saturated core white and carry star color in the
    // blackbody-tinted halo.
    let col = (vec3<f32>(1.0) * s.r + in.tint * s.g) * in.brightness;
    let a = max(col.r, max(col.g, col.b));
    return vec4<f32>(col, a);
}

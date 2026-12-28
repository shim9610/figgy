// Columnar line shader — variable-thickness via quad extrusion plus analytic
// path-stroke coverage.
//
// One line segment = one instance, 4 vertices per instance (TriangleStrip).
// The X and Y columns are bound twice: the second binding starts one logical
// f32-pair value later, so instance `i` sees points [i] and [i+1] at once.
//
// Corner mapping per segment:
//   vid 0 : at A, −normal
//   vid 1 : at A, +normal
//   vid 2 : at B, −normal
//   vid 3 : at B, +normal
//
// The normal is computed in pixel space and converted back to NDC, so width
// stays constant across panels with different X/Y pixel ratios. The geometric
// quad is inflated by one AA pixel; the fragment stage evaluates the local
// square-cap stroke SDF so side edges, caps, and dash cuts get smooth coverage
// even when the render target itself is single-sample.
// Zero-length segments collapse the quad and become invisible; a segment
// between two equal data points is zero-length by construction
// (`STEP_AXIS_POINT`, common/line_step.wgsl), not by its projected length.
//
// Dash patterns (Style.dash / Style.dash_len) are evaluated per fragment
// against the polyline's CUMULATIVE ARC LENGTH: slots 4/5 carry a GPU-computed
// prefix (pixels from the first point to point i), bound twice with a
// one-f32 shift like x/y, so the phase is exact and continuous across every
// joint regardless of curvature or sampling density. (A screen-position
// projection was tried first: its phase jumps by |position|·Δdirection at
// each joint, which shatters the pattern on curves.) Solid lines bind the X
// column as inert filler — the fragment stage never reads the varying when
// dash_len == 0.
//
// Step interpolation (Style.primitive_flags bits 2-3) draws every instance as
// 2 or 3 axis-aligned pieces instead of one straight segment. The strip then
// carries one 4-vertex quad per piece with two duplicated vertices between
// pieces (degenerate triangles), so the pipeline and the instance count stay
// the same and only the per-instance vertex count changes — see
// `strip_slot` and the CPU twin `strip_vertex_count` in line_step.rs. The
// arc-length scan (line_arc.wgsl) and the GPU/CPU pickers walk the same
// pieces, so dash phase and picking stay on the stepped path.
//
// `vs_area` / `fs_area` fill the area under the line (to a baseline carried
// in Style.dash[1].xy) or between this line and a second y column bound in
// slots 4/5 (Style.primitive_flags bit 4). One instance per segment emits one
// trapezoid per step piece. It is a separate pipeline ("figgy line area
// pipeline") because its slots 4/5 are (hi, lo) pairs, not arc lengths.
//
// The entry points are in `line_entry.wgsl` (#752), so the vector export's
// emit assembles these functions without them.

struct VsIn {
    @location(0) x_a: vec2<f32>,
    @location(1) y_a: vec2<f32>,
    @location(2) x_b: vec2<f32>,
    @location(3) y_b: vec2<f32>,
};

// Line-only extra instance inputs: cumulative
// arc length at the segment's two endpoints, from the GPU-computed prefix,
// as arc pairs (SHADER_COMMON.md §5.6 arc pairs).
struct VsArc {
    @location(4) arc_a: vec2<u32>,
    @location(5) arc_b: vec2<u32>,
};

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    // Dash position (px): A's arc modulo the dash period at the two A-side
    // corners, plus the segment's arc length at the two B-side corners —
    // interpolation yields the per-fragment position the dash pattern walks.
    @location(0) dist_px: f32,
    // Local segment-space coordinates in pixels. The fragment stage treats
    // the whole segment stroke as one square-cap rectangle:
    //   along_px ∈ [-half_w, len + half_w], side_px ∈ [-half_w, half_w].
    @location(1) along_px: f32,
    @location(2) side_px: f32,
    @location(3) segment_len_px: f32,
    @location(4) polar_px: vec2<f32>,
    @location(5) @interpolate(flat) polar_limits: vec4<f32>,
    @location(6) @interpolate(flat) polar_sector: vec4<f32>,
};

fn line_step_mode() -> u32 {
    let step = (style.primitive_flags >> LINE_STEP_SHIFT) & LINE_STEP_MASK;
    // Polar arc pieces ride the transform (Config.polar), not the style.
    let arc = u32(max(transform.polar_extent.z, 0.0));
    return step | (arc << LINE_ARC_SHIFT);
}

// Summed pixel length of the pieces before piece `k` — where piece `k`
// starts along the segment's own arc.
fn step_prefix_px(t: Transform, in: VsIn, mode: u32, k: u32) -> f32 {
    var total = 0.0;
    for (var j = 0u; j < k; j = j + 1u) {
        total = total + step_piece_len_px(t, step_piece(in.x_a, in.y_a, in.x_b, in.y_b, mode, j));
    }
    return total;
}

// Strip position → (piece, local vertex) for an instance made of `pieces`
// strips of `per_piece` vertices each, joined by two duplicated vertices per
// joint: the last vertex of the piece and the first of the next, which fold
// the connecting triangles to zero area. Total = pieces · per_piece +
// 2 · (pieces − 1); a one-piece instance is exactly the plain strip. CPU
// twin: `strip_vertex_count` in line_step.rs.
struct StripSlot {
    piece: u32,
    local: u32,
};

fn strip_slot(vid: u32, per_piece: u32) -> StripSlot {
    let block = vid / (per_piece + 2u);
    let r = vid % (per_piece + 2u);
    var slot: StripSlot;
    slot.piece = block;
    slot.local = r;
    if (r == per_piece) {
        slot.local = per_piece - 1u;
    }
    if (r == per_piece + 1u) {
        slot.piece = block + 1u;
        slot.local = 0u;
    }
    return slot;
}

// Bound solid-line geometry before extrusion and SDF interpolation. Hardware
// clipping an enormous quad loses its pixel-wide sides (and the distance to
// the near endpoint) at deep zoom. Keep offscreen endpoints connected by
// clipping the segment, never by rejecting its individual points.
fn clip_solid_segment(first: vec2<f32>, second: vec2<f32>, pad: vec2<f32>) -> mat2x2<f32> {
    var a = first;
    var b = second;
    for (var plane = 0u; plane < 4u; plane++) {
        let axis = plane / 2u;
        let upper = (plane & 1u) != 0u;
        let bound = select(-1.0 - pad[axis], 1.0 + pad[axis], upper);
        let a_out = select(a[axis] < bound, a[axis] > bound, upper);
        let b_out = select(b[axis] < bound, b[axis] > bound, upper);
        if (a_out && b_out) {
            // Degenerate, outside the viewport.
            return mat2x2<f32>(vec2<f32>(2.0), vec2<f32>(2.0));
        }
        if (a_out != b_out) {
            // Anchor interpolation at the INSIDE endpoint. a + t*(b-a)
            // with t nearly one cancels the visible position when a is far away.
            let inside = select(a, b, a_out);
            let outside = select(b, a, a_out);
            let t = (bound - inside[axis]) / (outside[axis] - inside[axis]);
            var intersection = inside + (outside - inside) * t;
            intersection = select(intersection, vec2<f32>(bound), vec2<bool>(axis == 0u, axis == 1u));
            if (a_out) { a = intersection; } else { b = intersection; }
        }
    }
    return mat2x2<f32>(a, b);
}

// The area fill's vertex: `vs_area`, and the genomic fill's once its ends
// are placed (#645).
fn area_vertex(in: VsIn, base: VsAreaBase, vid: u32) -> AreaOut {
    let tf = transform;
    var masked: AreaOut;
    masked.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
    let to_series = (style.primitive_flags & AREA_FILL_TO_SERIES) != 0u;
    let baseline = area_baseline();
    if (!area_segment_drawn(tf, in.x_a, in.y_a, in.x_b, in.y_b, base.base_a, base.base_b, to_series, baseline)) {
        return masked;
    }

    let mode = line_step_mode();
    let slot = strip_slot(vid, 4u);
    let piece = area_piece(in.x_a, in.y_a, in.x_b, in.y_b, base.base_a, base.base_b, to_series, baseline, mode, slot.piece);
    let at_b = slot.local >= 2u;
    let on_base = (slot.local & 1u) == 1u;
    var out: AreaOut;
    out.pos = vec4<f32>(area_corner_ndc(tf, piece, at_b, on_base, to_series), 0.0, 1.0);
    // Chart-area render pixels, y down: where the fill pattern lies, as a
    // box body's `local` (#901).
    out.local = vec2<f32>((out.pos.x + 1.0) / tf.pixel_to_ndc.x, (1.0 - out.pos.y) / tf.pixel_to_ndc.y);
    out.polar_px = polar_clip_offset(tf, out.pos.xy);
    out.polar_limits = polar_clip_limits(tf);
    out.polar_sector = polar_clip_sector(tf);
    return out;
}

// The area fill's colour: `fs_area`, and the genomic fill's.
fn area_fragment(in: AreaOut) -> vec4<f32> {
    if (!polar_fragment_visible(in.polar_px, in.polar_limits, in.polar_sector)) {
        discard;
    }
    return area_fill_color(style.color_premul, in.local);
}

/// The fill's premultiplied colour at `local` (chart-area render pixels)
/// with its fill pattern over it (#901, SHADER_COMMON.md §2.2): the pattern
/// in `style.dash[0]` as `fill_pattern_apply` reads it, spacing and width
/// already at the render scale, and its straight colour packed in
/// `style.shape_id`. A fill without a pattern (kind 0) is the colour as is.
fn area_fill_color(color: vec4<f32>, local: vec2<f32>) -> vec4<f32> {
    let pattern = style.dash[0];
    let a = color.a;
    if (pattern.x < 0.5 || a <= 0.0) {
        return color;
    }
    let ink = unpack4x8unorm(style.shape_id);
    let s = fill_pattern_apply(color.rgb / a, a, local, 1.0, pattern, vec4<f32>(ink.rgb * ink.a, ink.a));
    return vec4<f32>(s.rgb * s.a, s.a);
}

// The precise stroke's colour: `fs_main`, and the genomic stroke's (#645).
fn line_fragment(in: VsOut) -> vec4<f32> {
    if (!polar_fragment_visible(in.polar_px, in.polar_limits, in.polar_sector)) {
        discard;
    }
    return line_fragment_color(in, style.color_premul);
}

// The precise stroke's vertex: `vs_main`, and `vs_main_mapped` under its
// colour value.
fn line_vertex(in: VsIn, arc: VsArc, vid: u32) -> VsOut {
    let tf = transform;
    if (!sample_valid(tf, in.x_a, in.y_a) || !sample_valid(tf, in.x_b, in.y_b)) {
        var masked: VsOut;
        masked.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        return masked;
    }
    // One quad per step piece; a linear line is the single piece a → b.
    let mode = line_step_mode();
    let slot = strip_slot(vid, 4u);
    let piece = step_piece(in.x_a, in.y_a, in.x_b, in.y_b, mode, slot.piece);
    let a_ndc = data_to_ndc(tf, piece.x0, piece.y0);
    let b_ndc = step_piece_end(tf, piece, a_ndc, data_to_ndc(tf, piece.x1, piece.y1));
    return line_stroke_vertex(tf, in, arc, mode, slot, piece, a_ndc, b_ndc);
}

// A ternary chart's line (`Config.ternary`): the third component of each
// end at slots 6 and 7, the ends placed at `ternary_ndc`. A ternary line is
// linear (step modes are rejected), so a segment is the single chord a → b.
struct VsTernaryC {
    @location(6) c_a: vec2<f32>,
    @location(7) c_b: vec2<f32>,
};

// A 3D chart's line (`Config.view_3d`, #132): the height of each end at
// slots 6 and 7, the ends projected through `project_box` and the stroke
// built between them in the target's pixel frame, so its width is constant
// on screen; each corner takes its end's depth at the front of a tube of
// the half width (`project_box_front`), so the stroke is depth tested
// against the surfaces and the markers. A 3D line is linear (step
// modes are rejected), so a segment is the single chord a → b; an end
// outside the box drops the segment (`view3d_point_valid`).
struct VsZ {
    @location(6) z_a: vec2<f32>,
    @location(7) z_b: vec2<f32>,
};

fn line_3d_vertex(in: VsIn, arc: VsArc, z: VsZ, vid: u32) -> VsOut {
    let tf = transform;
    if (!view3d_point_valid(tf, in.x_a, in.y_a, z.z_a)
        || !view3d_point_valid(tf, in.x_b, in.y_b, z.z_b)) {
        var masked: VsOut;
        masked.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        return masked;
    }
    let slot = strip_slot(vid, 4u);
    var piece = step_piece(in.x_a, in.y_a, in.x_b, in.y_b, LINE_STEP_LINEAR, slot.piece);
    // The height places the ends too: equal x and y are not one point here.
    piece.axis = STEP_AXIS_NONE;
    let half_w = max(style.line_width_px, 1.0) * 0.5;
    let t_a = view3d_point_t(in.x_a, in.y_a, z.z_a);
    let t_b = view3d_point_t(in.x_b, in.y_b, z.z_b);
    let a = clip_at_depth(project_box(t_a), project_box_front(t_a, half_w));
    let b = clip_at_depth(project_box(t_b), project_box_front(t_b, half_w));
    var out = line_stroke_vertex(tf, in, arc, LINE_STEP_LINEAR, slot, piece, a.xy / a.w, b.xy / b.w);
    out.pos.z = select(a.z / a.w, b.z / b.w, slot.local >= 2u);
    return out;
}

struct VsLinePickOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) dist_px: f32,
    @location(1) along_px: f32,
    @location(2) side_px: f32,
    @location(3) segment_len_px: f32,
    @location(4) @interpolate(flat) index: u32,
    /// Where the corner lies along the whole chord a → b, as a fraction.
    @location(5) chord_t: f32,
};

// The stroke quad of piece `piece` of the segment, its ends projected by
// the entry to `a_ndc_in` and `b_ndc_in`.
fn line_stroke_vertex(t: Transform, in: VsIn, arc: VsArc, mode: u32, slot: StripSlot, piece: StepPiece, a_ndc_in: vec2<f32>, b_ndc_in: vec2<f32>) -> VsOut {
    let last_piece = slot.piece + 1u == step_piece_count(mode);
    var a_ndc = a_ndc_in;
    var b_ndc = b_ndc_in;
    if (style.dash_len == 0u) {
        let pad = abs(transform.pixel_to_ndc) * (max(style.line_width_px, 1.0) + 2.0);
        let clipped = clip_solid_segment(a_ndc, b_ndc, pad);
        a_ndc = clipped[0];
        b_ndc = clipped[1];
    }

    // Convert to pixel space so the direction vector can be normalized.
    let a_px = a_ndc / transform.pixel_to_ndc;
    // Copied again after the division: Metal's vertex stage may divide the
    // two equal coordinates differently (#63).
    let b_px = step_piece_end(t, piece, a_px, b_ndc / transform.pixel_to_ndc);

    let delta = b_px - a_px;
    let len = length(delta);
    // Zero-length guard — normal=0 makes corner=center, collapsing the quad.
    let dir = step_piece_dir(t, piece, select(vec2<f32>(0.0, 0.0), delta / max(len, 1e-6), len > 1e-6));
    let normal_px = vec2<f32>(-dir.y, dir.x);

    let half_w = max(style.line_width_px, 1.0) * 0.5;
    // Dashed lines keep their historical geometry so the dash pattern's
    // measured on/off lengths do not shift. Solid strokes get an inflated
    // fringe that the fragment SDF turns into analytic AA.
    let aa_extent = select(LINE_AA_EXTENT_PX, 0.0, style.dash_len > 0u);
    let geom_half_w = half_w + aa_extent;

    let at_b = slot.local >= 2u;
    let on_pos = (slot.local & 1u) == 1u;
    let center_px = select(a_px, b_px, at_b);
    let side = select(-1.0, 1.0, on_pos);

    // Square caps: extend the quad by half_w along the segment direction on
    // both ends. Adjacent quads then overlap at the joint, which keeps the
    // stroke CONTINUOUS when segments are sub-pixel (dense / noisy data
    // flips the direction at every point; butt-ended quads degenerate into
    // disconnected slivers there — the "stippled line" artifact). Step
    // pieces get the same treatment at their corners.
    let cap = select(-geom_half_w, geom_half_w, at_b);
    let corner_px = center_px + dir * cap + normal_px * geom_half_w * side;
    let corner_ndc = corner_px * transform.pixel_to_ndc;

    // Dash phase: this piece starts at A's arc (reduced modulo the dash
    // period) plus the pieces before it and ends at the scanned prefix for B
    // on the last piece, so the phase is continuous through every corner and
    // across the joint.
    let phase = arc_dash_phase(arc.arc_a, dash_period(style.dash, style.dash_len));
    let arc_start = phase + step_prefix_px(t, in, mode, slot.piece);
    let arc_end = select(arc_start + len, phase + arc_delta(arc.arc_b, arc.arc_a), last_piece);

    var out: VsOut;
    out.pos = vec4<f32>(corner_ndc, 0.0, 1.0);
    out.polar_px = polar_clip_offset(t, out.pos.xy);
    out.polar_limits = polar_clip_limits(t);
    out.polar_sector = polar_clip_sector(t);
    out.dist_px = select(arc_start - half_w, arc_end + half_w, at_b);
    out.along_px = select(-geom_half_w, len + geom_half_w, at_b);
    out.side_px = geom_half_w * side;
    out.segment_len_px = len;
    return out;
}

fn stroke_alpha(in: VsOut) -> f32 {
    let half_w = max(style.line_width_px, 1.0) * 0.5;
    let signed_dist = line_stroke_distance(in.along_px, in.side_px, in.segment_len_px, half_w);
    let aa = max(fwidth(signed_dist), 0.5);
    return 1.0 - smoothstep(-aa, aa, signed_dist);
}

fn dash_alpha(in: VsOut) -> f32 {
    return select(0.0, 1.0, dash_pattern_on(in.dist_px, style.dash, style.dash_len));
}

fn line_fragment_color(in: VsOut, color: vec4<f32>) -> vec4<f32> {
    let alpha = stroke_alpha(in) * dash_alpha(in);
    if alpha <= 0.0 {
        discard;
    }
    return color * alpha;
}

// ───────────── colour-mapped stroke ─────────────
// `vs_main_mapped` / `fs_main_mapped` draw the precise stroke of a
// streamline series with a colour column (SHADER_COMMON.md §5.6): the same
// geometry as `vs_main`, and the colour of the value interpolated along the
// segment through the colourbar ramp, which a colour-mapped marker or a
// heatmap cell of that value takes too. The value column is bound as slots
// 6/7 (hi/lo pairs, one value shifted like x/y) and the colourbar as
// group 3, the point value map (`PointValueMapParams`, §5.2); group 2 is
// left unread. Nothing per point is stored: the colour is computed on every
// draw.
struct VsValue {
    @location(6) value_a: vec2<f32>,
    @location(7) value_b: vec2<f32>,
};

struct MappedVsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) dist_px: f32,
    @location(1) along_px: f32,
    @location(2) side_px: f32,
    @location(3) segment_len_px: f32,
    @location(4) polar_px: vec2<f32>,
    @location(5) @interpolate(flat) polar_limits: vec4<f32>,
    @location(6) @interpolate(flat) polar_sector: vec4<f32>,
    // The colour value as a hi/lo pair, interpolated along the stroke.
    @location(7) value: vec2<f32>,
    // Nonzero when either end has no colour value: the whole segment takes
    // `nan_color`, as an IEEE interpolation of a NaN end would. Decided by
    // bits, not by NaN arithmetic, which Metal's fast math does not keep
    // (#63).
    @location(8) @interpolate(flat) value_missing: u32,
};

// The colourbar of a colour-mapped stroke. CPU twin:
// `data_render/value_map.rs::PointValueMapParamsGpu`, 64 B (the scatter
// shader's struct; this line module binds the same group).
struct PointValueMapParams {
    z_min: vec2<f32>,
    z_max: vec2<f32>,
    size_domain_min: vec2<f32>,
    size_domain_max: vec2<f32>,
    size_px: vec2<f32>,
    flags: u32,
    stop_count: u32,
    nan_color_premul: vec4<f32>,
};

const VALUE_MAP_COLOR: u32 = 1u;
const VALUE_MAP_LOG_Z: u32 = 4u;

@group(3) @binding(0) var<uniform> line_value_map: PointValueMapParams;
@group(3) @binding(1) var<storage, read> line_value_stops: array<vec4<f32>>;

// The colourbar's ramp at `t`, through the shared `ramp_segment` /
// `ramp_blend`; only the stop lookup is this shader's.
fn line_value_ramp(t: f32) -> vec4<f32> {
    let n = line_value_map.stop_count;
    if (n == 0u) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    if (n == 1u) {
        return line_value_stops[0];
    }
    let segment = ramp_segment(t, n);
    let index = u32(segment.x);
    return ramp_blend(line_value_stops[index], line_value_stops[index + 1u], segment.y);
}

// Premultiplied stroke colour for a colour value: the series colour without
// a colour map, `nan_color` where the ramp cannot place the value.
fn line_value_color(zv: vec2<f32>) -> vec4<f32> {
    if ((line_value_map.flags & VALUE_MAP_COLOR) == 0u) {
        return style.color_premul;
    }
    let t = ramp_t(zv, line_value_map.z_min, line_value_map.z_max, (line_value_map.flags & VALUE_MAP_LOG_Z) != 0u);
    if (t < 0.0) {
        return line_value_map.nan_color_premul;
    }
    let c = line_value_ramp(t);
    return vec4<f32>(c.rgb * c.a, c.a);
}

// ───────────────── area fill ─────────────────
// `vs_area` fills under the line or between two lines. Slots 0-3 are the
// line's own (x_a, y_a, x_b, y_b); slots 4/5 carry the second y column as
// (hi, lo) pairs with the same one-value shift (fill to a series), or the y
// column itself as inert filler (fill to a baseline, read from
// Style.dash[1].xy — the bar shader's baseline convention). Each step piece
// is one trapezoid, the shared fragment `common/area_piece.wgsl`, which the
// picker tests too. Hardware clipping is enough here — there is no stroke
// SDF to protect.
struct VsAreaBase {
    @location(4) base_a: vec2<f32>,
    @location(5) base_b: vec2<f32>,
};

struct AreaOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) polar_px: vec2<f32>,
    @location(1) @interpolate(flat) polar_limits: vec4<f32>,
    @location(2) @interpolate(flat) polar_sector: vec4<f32>,
    /// Chart-area render pixels, y down: the fill pattern's place (#901).
    @location(3) local: vec2<f32>,
};

fn area_baseline() -> vec2<f32> {
    return vec2<f32>(style.dash[1].x, style.dash[1].y);
}

// ──────────────── sketch mode ────────────────
// Hand-drawn entry point selected as a separate pipeline variant. The precise
// entries above never read the sketch Transform fields.

// ────────────── constellation mode ───────────
// Star-chain line style. Two entries reuse the line pipeline's six instance
// slots:
//   vs_ribbon/fs_ribbon — the unresolved-starlight haze (series-colored
//                         nebula band; this is what separates two series),
//   vs_stars/fs_stars   — individual stars scattered along the arc.
// Both render ADDITIVELY onto a dark backdrop; alpha is written as the max
// channel so straight-alpha consumers (the PNG export) unpremultiply sanely.
// Every star attribute derives from (arc length, seed) hashes in-shader —
// the column pool keeps no CPU copies and nothing here changes that.

// Style-texture bindings (group 2). Only the constellation entries reference
// them; pipelines built for the other entries omit this bind group layout.
@group(2) @binding(0) var cons_psf_tex: texture_2d<f32>; // R=core, G=halo
@group(2) @binding(1) var cons_lut_tex: texture_2d<f32>; // 256×1 blackbody
@group(2) @binding(2) var cons_samp: sampler;

// Arc wavelength (px) of the slow "clump" modulation shared by ribbon
// brightness and population temperature. Star counts stay uniform per arc
// length so data-sampling density does not look like extra stars.
const CONS_CLUMP_WAVELENGTH_PX: f32 = 90.0;
// CPU draw-count twin lives in data_render/stylized.rs: MILKYWAY_RIBBON_VERTICES =
// 2·(SUBDIV+1). The star pass has no fixed vertex count — it draws via
// DrawIndirect args the arc-scan kernel fills (line_arc.wgsl star_indirect).
const CONS_RIBBON_SUBDIV: u32 = 8u;

// Resolution-invariance factor for px-denominated structure constants
// (style_params[2].x = structure_scale, 1.0 live / export scale on export).
// Without it a 2× export halves the clump wavelength relative to the data
// and the chains read as a different, busier texture.
fn cons_structure_scale() -> f32 {
    return max(transform.style_params[2].x, 1e-3);
}

// Local ribbon/temperature modulation, 0.35 .. 1.65, at arc `origin +
// offset_px` (an arc pair and a small offset, §5.6 arc pairs).
fn cons_clump(origin: vec2<u32>, offset_px: f32, seed: u32) -> f32 {
    let wavelength = CONS_CLUMP_WAVELENGTH_PX * cons_structure_scale();
    return 1.0 + 0.65 * arc_noise(origin, offset_px, wavelength, seed ^ 0xC10Du);
}

// Stellar population mix 0..1: 0 = old/warm (dense knots), 1 = young/hot.
fn cons_pop(origin: vec2<u32>, offset_px: f32, seed: u32) -> f32 {
    let wavelength = CONS_CLUMP_WAVELENGTH_PX * cons_structure_scale();
    return 0.5 + 0.5 * arc_noise(origin, offset_px, wavelength, seed ^ 0x090Bu);
}

struct RibbonOut {
    @builtin(position) pos: vec4<f32>,
    // Cross-strip coordinate in [-1, 1] (edge = one full ribbon width from
    // the centerline — see the geometric-width note in vs_ribbon).
    @location(0) cross_d: f32,
    // Centerline intensity (config intensity × clump noise), computed in the
    // vertex stage: the shared transform bind group is vertex-visible only,
    // and the clump wavelength (90 px) is far above the subdivision spacing,
    // so linear interpolation across the strip is lossless in practice.
    @location(1) center_i: f32,
    // Longitudinal cap coordinate: 0 over the segment body, →1 at the tip of
    // the square-cap extension. Fades the cap so true polyline ends finish
    // softly; at interior joints the neighbor's full-intensity body wins
    // under the ribbon's MAX blending.
    @location(2) cap_d: f32,
    @location(3) polar_px: vec2<f32>,
    @location(4) @interpolate(flat) polar_limits: vec4<f32>,
    @location(5) @interpolate(flat) polar_sector: vec4<f32>,
};

struct StarOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    // Blackbody tint and power-law brightness — constant across the star's
    // quad (flat-ish via plain interpolation of equal corner values).
    @location(1) tint: vec3<f32>,
    @location(2) brightness: f32,
    @location(3) polar_px: vec2<f32>,
    @location(4) @interpolate(flat) polar_limits: vec4<f32>,
    @location(5) @interpolate(flat) polar_sector: vec4<f32>,
};

// Per-star hash channel: one lattice index per candidate slot, salted per
// attribute so channels are independent.
fn cons_h(id: u32, salt: u32, seed: u32) -> f32 {
    return sketch_hash01(id, seed ^ salt);
}

// The star pass reads its arc slots through `common/arc_walk.wgsl` (group
// 3: the arc prefix, the pool and `StarVsParams`).

// Candidate slot pitch in arc px. CPU twin: line_arc.rs
// STAR_SLOT_PITCH_FACTOR sizes the indirect dispatch with the same formula —
// the two must agree or slot positions and the dispatch count diverge.
// Pitch scales with structure_scale, so the slot grid (and with it the
// whole star pattern) is resolution-invariant, and density changes only
// flip the existence of FIXED candidates instead of reshuffling them.
fn cons_star_pitch() -> f32 {
    return max(0.5 * cons_structure_scale(), 1e-3);
}

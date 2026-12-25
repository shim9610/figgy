// Columnar errorbar shader.
//
// Six columns (x, y, err_y_lo, err_y_hi, err_x_lo, err_x_hi) bound as
// per-instance slots. Each instance produces 36 vertices on a TriangleList:
// six axis-aligned quads (6 vertices each) — Y stem, cap @ y_lo, cap @ y_hi,
// X stem, cap @ x_lo, cap @ x_hi. Stem endpoints live in data space; caps
// span ±style.cap_half_px (pixels) perpendicular to their stem. Each quad is
// expanded perpendicular to its own axis by half its stroke width in pixels
// (stems: style.line_width_px, caps: style.cap_width_px); pixel offsets are
// converted to NDC via transform.pixel_to_ndc. The quads are the shared
// fragment `common/errorbar_segment.wgsl` (SHADER_COMMON.md §5.11), which
// the picker measures too.
//
// `style.primitive_flags` is the direction authority: bit 0 enables Y and
// bit 1 enables X. Inactive vertex slots may bind any sufficiently long
// column because the shader collapses that direction before reading errors.
//
// `scale_log.{x,y}` = 1.0 applies log10 to both the input coords and the
// computed err endpoints.
//
// The entry points are in `errorbar_entry.wgsl` (#752), so the vector export's
// emit assembles these functions without them.

struct VsIn {
    @builtin(vertex_index) vi: u32,
    @location(0) x: vec2<f32>,
    @location(1) y: vec2<f32>,
    @location(2) err_y_lo: vec2<f32>,
    @location(3) err_y_hi: vec2<f32>,
    @location(4) err_x_lo: vec2<f32>,
    @location(5) err_x_hi: vec2<f32>,
};

fn errorbar_sample(in: VsIn) -> ErrorBarSample {
    return ErrorBarSample(in.x, in.y, in.err_y_lo, in.err_y_hi, in.err_x_lo, in.err_x_hi);
}

// Per-point errorbar style mapping. The mapped
// precise path adds a seventh per-instance f32 slot for
// error_bar_style_index_column and group 2 bindings 5..7 for style rows.
struct VsMappedIn {
    @builtin(vertex_index) vi: u32,
    @location(0) x: vec2<f32>,
    @location(1) y: vec2<f32>,
    @location(2) err_y_lo: vec2<f32>,
    @location(3) err_y_hi: vec2<f32>,
    @location(4) err_x_lo: vec2<f32>,
    @location(5) err_x_hi: vec2<f32>,
    @location(6) style_index: f32,
};

struct ErrorBarStyleOverride {
    point_index: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
    color_premul: vec4<f32>,
    params: vec4<f32>,
};

struct ErrorBarStyleMapMeta {
    style_count: u32,
    override_count: u32,
    has_index: u32,
    _pad: u32,
};

@group(2) @binding(5) var<storage, read> errorbar_style_slots: array<ErrorBarStyleSlot>;
@group(2) @binding(6) var<storage, read> errorbar_style_overrides: array<ErrorBarStyleOverride>;
@group(2) @binding(7) var<uniform> errorbar_style_meta: ErrorBarStyleMapMeta;

// ───── coverage fringe (#765) ─────
// A quad is grown by `ERRORBAR_AA_EXTENT_PX` either side of its centre line
// for the draw, so a stroke thinner than a pixel, or one that falls between
// pixel centres, still reaches the pixels it overlaps on a single-sample
// target. Its fragment takes the box-filter coverage of the bare stroke
// across the pixel: a stroke `w` pixels wide leaves `w` pixels of ink
// across, wherever it falls, and a stroke of zero width draws nothing. The
// quad's ends are not grown, so no corner projects more data than before
// and a quad of zero length still has no area. The pick and the vector
// export measure the bare quad. Only this module's draw entries read it, so
// it stays out of the shared quad fragment the picks splice.
const ERRORBAR_AA_EXTENT_PX: f32 = 0.5;

// The share of a one-pixel span centred `across_px` from a stroke's centre
// line that the stroke of half width `half_stroke` covers.
fn errorbar_coverage(across_px: f32, half_stroke: f32) -> f32 {
    let half = abs(half_stroke);
    return clamp(min(across_px + 0.5, half) - max(across_px - 0.5, -half), 0.0, 1.0);
}

// A precise or sketch bar's quad corner: its position, its distance across
// the centre line on the grown quad and the bare half stroke (#765).
struct ErrorBarOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) across_px: f32,
    @location(1) @interpolate(flat) half_stroke: f32,
};

struct MappedOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color_premul: vec4<f32>,
    @location(1) across_px: f32,
    @location(2) @interpolate(flat) half_stroke: f32,
};

// Corner `vi` of quad `g`, grown across by the coverage fringe, its ends
// displaced along the expansion axis by `disp_a` / `disp_b` pixels (the
// sketch wobble; 0 for Precise).
fn errorbar_vertex(t: Transform, g: ErrorBarSegment, vi: u32, disp_a: f32, disp_b: f32) -> ErrorBarOut {
    let corner = errorbar_corner(vi);
    // A negative width draws its magnitude, as the bare quad did and as the
    // pick measures it (`|half_stroke|`).
    let half = abs(g.half_stroke);
    let across_bare = corner.side * (half + ERRORBAR_AA_EXTENT_PX);
    let across = across_bare + select(disp_b, disp_a, corner.at_a);
    var out: ErrorBarOut;
    out.pos = vec4<f32>(errorbar_corner_ndc(t, g, corner.at_a, across), 0.0, 1.0);
    out.across_px = across_bare;
    out.half_stroke = half;
    return out;
}

// A collapsed quad (a disabled direction): every corner at the anchor, no
// area, nothing drawn.
fn errorbar_collapsed(t: Transform, x: vec2<f32>, y: vec2<f32>) -> ErrorBarOut {
    var out: ErrorBarOut;
    out.pos = vec4<f32>(data_to_ndc(t, x, y), 0.0, 1.0);
    out.across_px = 0.0;
    out.half_stroke = 0.0;
    return out;
}

// `color` weighed by the bare stroke's coverage at the fragment.
fn errorbar_fragment_color(across_px: f32, half_stroke: f32, color: vec4<f32>) -> vec4<f32> {
    return color * errorbar_coverage(across_px, half_stroke);
}

fn resolve_errorbar_mapped_style(style_index: f32, inst: u32) -> ResolvedErrorBarStyle {
    var out = ResolvedErrorBarStyle(
        style.color_premul,
        style.line_width_px,
        style.cap_half_px,
        style.cap_width_px,
    );
    let point_index = inst + errorbar_style_meta._pad;

    if (errorbar_style_meta.has_index != 0u && valid_errorbar_style_index(style_index)) {
        let idx = u32(round(style_index));
        if (idx < errorbar_style_meta.style_count) {
            out = apply_errorbar_style_slot(out, errorbar_style_slots[idx]);
        }
    }

    for (var i = 0u; i < errorbar_style_meta.override_count; i = i + 1u) {
        let ov = errorbar_style_overrides[i];
        if (ov.point_index == point_index) {
            out = apply_errorbar_style_slot(out, ErrorBarStyleSlot(ov.color_premul, ov.params));
        }
    }
    return out;
}

// ──────────────── sketch mode ────────────────
// Hand-drawn entry point selected as a separate pipeline variant. The precise
// entries above never read the sketch Transform fields.

// ──────────────── stems (#206) ────────────────
// A stem series' second error-bar draw: one quad per point (`0..6`
// vertices) from the baseline to the point, built by `stem_segment`. Its
// style is the stem's (`ERRORBAR_STEM`; the baseline pair in
// `cap_half_px` / `cap_width_px`). The error slots are bound to the anchor
// columns as filler and never read. A stem is drawn exactly where its
// marker's sample is valid. `along_px` is the distance from the baseline
// end, so every stem's dash starts at its baseline and no arc scan is
// needed.

struct StemOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) along_px: f32,
    // The coverage fringe (#765), as `ErrorBarOut`'s.
    @location(1) across_px: f32,
    @location(2) @interpolate(flat) half_stroke: f32,
};

fn stem_baseline() -> vec2<f32> {
    return vec2<f32>(style.cap_half_px, style.cap_width_px);
}

// One corner of the stem quad, its ends displaced along the expansion axis
// by `disp_a` / `disp_b` pixels (the sketch wobble; 0 for Precise), grown
// across by `fringe_px` (`ERRORBAR_AA_EXTENT_PX`; 0 for the jet, whose glow
// has its own profile).
fn stem_vertex(in: VsIn, half_stroke: f32, disp_a: f32, disp_b: f32, fringe_px: f32) -> StemOut {
    let tf = transform;
    var out: StemOut;
    out.along_px = 0.0;
    out.across_px = 0.0;
    out.half_stroke = 0.0;
    if (!sample_valid(tf, in.x, in.y)) {
        // Every corner at one point: no area, nothing drawn.
        out.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        return out;
    }
    let flags = style.primitive_flags;
    let g = stem_segment(in.x, in.y, stem_baseline(), flags, half_stroke);
    let a = stem_end_ndc(tf, g, true, flags);
    let b = stem_end_ndc(tf, g, false, flags);
    let corner = errorbar_corner(in.vi);
    out.along_px = select(length((b - a) / transform.pixel_to_ndc), 0.0, corner.at_a);
    let end = select(b, a, corner.at_a);
    let half = abs(g.half_stroke);
    let across_bare = corner.side * (half + fringe_px);
    out.across_px = across_bare;
    out.half_stroke = half;
    let across = across_bare + select(disp_b, disp_a, corner.at_a);
    out.pos = vec4<f32>(end + g.perp * across * transform.pixel_to_ndc, 0.0, 1.0);
    return out;
}

// ────────────── Milkyway jets ───────────
// Bipolar-jet errorbars render the error range as a glowing astrophysical jet:
// stem quads become tapered beams brightest at the data point, and the cap
// quads become terminal shock KNOTS — diffuse radial glows that mark the
// exact interval bounds. Series color tints the plasma; the hot cores
// whiten. Rendered ADDITIVELY; the indicated range is the precise
// errorbar's, and the quads are `errorbar_jet_stroke`'s halo sizes
// (`JET_BEAM_HALO`, `JET_KNOT_HALO`).

struct JetOut {
    @builtin(position) pos: vec4<f32>,
    // Beams: x = cross-strip [-1,1], y = longitudinal t in [0,1] (A→B).
    // Knots: full square local coords [-1,1]².
    @location(0) local: vec2<f32>,
    // 0 = beam, 1 = knot.
    @location(1) @interpolate(flat) kind: u32,
    // Beam only: the data point's position along the bar (0..1) — the jet
    // source the brightness tapers away from.
    @location(2) @interpolate(flat) t_src: f32,
    @location(3) @interpolate(flat) seed_inst: u32,
};

// A stem's jet (#206): one beam from the baseline to the point, the jet
// source at the point (t = 1). Its dash is replaced by the jet's look, as
// an error bar's stroke is.
fn stem_jet(in: VsIn, out_in: JetOut) -> JetOut {
    var out = out_in;
    out.kind = 0u;
    out.t_src = 1.0;
    let v = stem_vertex(in, errorbar_jet_stroke(style.line_width_px, 0.0).stem_half, 0.0, 0.0, 0.0);
    out.pos = v.pos;
    let corner = errorbar_corner(in.vi);
    out.local = vec2<f32>(corner.side, select(1.0, 0.0, corner.at_a));
    return out;
}

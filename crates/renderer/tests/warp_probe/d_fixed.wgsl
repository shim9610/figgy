struct Transform {
    data_min: vec2<f32>,
    data_max: vec2<f32>,
    data_min_lo: vec2<f32>,
    data_max_lo: vec2<f32>,
    scale_log: vec2<f32>,
    pixel_to_ndc: vec2<f32>,
    data_to_panel_scale: vec2<f32>,
    data_to_panel_offset: vec2<f32>,
    // Generic per-panel style parameter slots. Interpretation belongs to the
    // ACTIVE style's shader entries; the precise entries never read them.
    // sketch:        [0] = (amplitude_px, wavelength_px, seed(f32), 0)
    // milkyway:      [0] = (star_density, ribbon_width_px, ribbon_intensity,
    //                seed(f32)), [1] = (star_scale, spread_px, faint_bias, planet_rim),
    //                [2] = (structure_scale, star_brightness, 0, 0) — multiplier on the
    //                style's px-denominated structure constants (clump
    //                wavelength, binary separation); keeps the star texture
    //                resolution-invariant under DPI/export scaling.
    // constellation: [0] = (star_opacity, line_opacity, 0, 0)
    // All styles reserve [2].z for the global point-base u32 BIT PATTERN.
    // Resident draws write zero; streamed point/errorbar draws bitcast it.
    style_params: array<vec4<f32>, 3>,
    // Polar coordinates (Config.polar); all zero in a rectangular chart.
    // polar_angle:  (flag, zero angle in radians, radians per angle unit
    //               signed by the direction, inner radius fraction)
    // polar_extent: (sector start, sector end in angle units, end <= start
    //               for the full circle; arc pieces per segment, 0 for
    //               chords; outer radius in pixels)
    polar_angle: vec4<f32>,
    polar_extent: vec4<f32>,
    // Ternary coordinates (Config.ternary); all zero otherwise.
    // ternary_lt: (L.x, L.y, T.x, T.y), the corners of x's and y's 100 %
    //             in NDC
    // ternary_r:  (R.x, R.y, flag, 0), the corner of c's 100 % in NDC and
    //             1 for a ternary chart
    ternary_lt: vec4<f32>,
    ternary_r: vec4<f32>,
    // Broken axes (#200): up to three cuts per axis, x in [0, 3) and y in
    // [3, 6), each (from, to, start, end) in this t (the inverted swap of
    // data_min / data_max applied): the raw interval of the cut values and
    // the gap it is drawn as. CPU twin: `layout::BreakMap`.
    breaks: array<vec4<f32>, 6>,
    // (cuts on x, cuts on y, piece scale x, piece scale y); zero cuts is the
    // identity.
    break_info: vec4<f32>,
    // Probability axes (#209): (code x, code y, 0, 0), 0 linear or log,
    // 1 normal, 2 Weibull, 3 logistic. A code, never a mix weight.
    scale_prob: vec4<f32>,
    // Where a marker's centre must lie (#895, `marker_kept`).
    marker_window: vec4<f32>,
};  // 320 B (vec4 array at offset 64, stride 16; polar vec4s at 112 and 128; ternary vec4s at 144 and 160; breaks at 176, stride 16; break_info at 272; scale_prob at 288; marker_window at 304)

// A function that hands the whole `transform` to more than one call reads it
// once into a local, `let tf = transform;`, and passes that: a compiler
// builds each read of the whole uniform as its own copy of the struct, and
// those copies were a fifth of a line or bar pipeline's compile time (#299).
@group(0) @binding(0) var<uniform> transform: Transform;

fn styled_point_index(local_index: u32) -> u32 {
    return bitcast<u32>(transform.style_params[2].z) + local_index;
}

struct Style {
    color_premul: vec4<f32>,
    line_width_px: f32,
    point_radius_px: f32,
    cap_half_px: f32,
    cap_width_px: f32,
    shape_id: u32,
    dash_len: u32,
    // Per-series decorrelation salt (FNV-1a of series_id). Styled entries
    // (sketch/milkyway/constellation) XOR it into their hash seeds so two series never
    // share a star/wobble pattern; precise entries never read it.
    series_salt: u32,
    // Primitive-specific feature bits. Errorbar uses bit 0 for Y and bit 1
    // for X. Line entries read bits 2-3 as the step interpolation mode
    // (0 linear, 1 step-pre, 2 step-post, 3 step-mid) and the area entry
    // also reads bit 4 (fill to a series instead of a baseline); every
    // other primitive ignores this field.
    primitive_flags: u32,
    dash: array<vec4<f32>, 2>,
};

/// The `shape_id` of a highlight's style (#651, SHADER_COMMON.md §5.39):
/// a selection entry draws its instances at the rows of a row set,
/// `cap_half_px` holding (as bits) the set's `u32` lane base in the pool.
/// No marker shape takes it (`style.rs::SELECTION_ROWS_SHAPE`).
const SELECTION_ROWS_SHAPE: u32 = 0xfffffffeu;

@group(1) @binding(0) var<uniform> style: Style;

// The basic twin of `axis_cuts.wgsl` (#299): the same type and function
// signatures with no cut, for a renderer that has drawn no broken chart, so
// its pipelines do not compile the remap. A chart with a break is never
// drawn or picked through this fragment (`shader_assembly::ShaderSet`).

// One axis' cuts: none. `count_scale` is `(0, 1)`, as on an unbroken axis
// of `axis_cuts.wgsl`.
struct AxisCuts {
    count_scale: vec2<f32>,
};

fn no_cuts() -> AxisCuts {
    return AxisCuts(vec2<f32>(0.0, 1.0));
}

// Axis `axis` of a transform's break table: unread.
fn cuts_of(breaks: array<vec4<f32>, 6>, info: vec4<f32>, axis: u32) -> AxisCuts {
    return no_cuts();
}

// Where data t is drawn: at t.
fn cut_remap(c: AxisCuts, t: f32) -> f32 {
    return t;
}

// The inverse of `cut_remap`.
fn cut_unmap(c: AxisCuts, drawn: f32) -> f32 {
    return drawn;
}

// The scale of the piece data t lies in: 1.
fn cut_scale_at(c: AxisCuts, t: f32) -> f32 {
    return 1.0;
}

// The basic twin of `probability.wgsl` (#299): the signatures its callers
// use with no probability arithmetic, for a renderer that has drawn no chart
// with a probability axis, so its pipelines do not compile `F⁻¹`. A chart
// with a probability axis is never drawn or picked through this fragment
// (`shader_assembly::ShaderSet`); every call below sits behind a test
// of the axis' probability code, which is 0 on the charts drawn here.

// No sample has a position: a probability axis draws nothing here.
fn prob_in_domain(pair: vec2<f32>, kind: f32) -> bool {
    return false;
}

// Unreached with code 0.
fn prob_forward(pair: vec2<f32>, kind: f32) -> f32 {
    return 0.0;
}

// Unreached with code 0.
fn prob_slope(pair: vec2<f32>, kind: f32) -> f32 {
    return 1.0;
}

// Unreached with code 0.
fn prob_inverse(y: f32, kind: f32) -> vec2<f32> {
    return vec2<f32>(y, 0.0);
}

// Unreached with code 0 (a Web Mercator axis needs the full set, #699).
fn merc_data_t(v: vec2<f32>, min_hi: f32, max_hi: f32, min_lo: f32, max_lo: f32) -> f32 {
    return 0.0;
}

// Unreached with code 0.
fn merc_inverse(t: f32, min_hi: f32, max_hi: f32, min_lo: f32, max_lo: f32) -> vec2<f32> {
    return vec2<f32>(min_hi, min_lo);
}

// The basic twin of `axis_scale.wgsl` (#299): the same signatures and the
// same linear and logarithmic arithmetic, with no probability placement and
// no cut remap, for a renderer that has drawn no chart with either, so its
// pipelines do not compile them. A chart with a break or a probability axis
// is never drawn or picked through this fragment
// (`shader_assembly::ShaderSet`).

// The raw data t of `v` on a linear or logarithmic axis: its fraction of
// the range, in decades on a logarithmic one. `prob` is unread.
fn axis_data_t(v: vec2<f32>, min_hi: f32, max_hi: f32, min_lo: f32, max_lo: f32, is_log: f32, prob: f32) -> f32 {
    let range = fma(1.0, max_hi - min_hi, max_lo - min_lo);
    let raw = v.x + v.y;
    let linear_num = fma(1.0, v.x - min_hi, v.y - min_lo);
    let log_num = (maybe_log(raw, is_log) - min_hi) - min_lo;
    if is_log > 0.5 {
        return log_num / range;
    }
    return mix(linear_num / range, log_num / range, is_log);
}

// `cuts` is unread: data t is drawn at t.
fn axis_pair_to_t(v: vec2<f32>, min_hi: f32, max_hi: f32, min_lo: f32, max_lo: f32, is_log: f32, prob: f32, panel_scale: f32, panel_offset: f32, cuts: AxisCuts) -> f32 {
    let data_t = axis_data_t(v, min_hi, max_hi, min_lo, max_lo, is_log, prob);
    return fma(data_t, panel_scale, panel_offset);
}

// The basic twin of `polar.wgsl` (#299): the same type and function
// signatures with no polar arithmetic, for a renderer that has drawn no
// polar chart, so its pipelines do not compile it. A polar chart is never
// drawn or picked through this fragment (`shader_assembly::ShaderSet`);
// each function answers for a rectangular chart and, where it can, gives a
// polar transform nothing to draw.

// Unreached on a rectangular chart (`data_to_ndc` tests the polar flag): a
// point outside the clip volume. It is computed from `ty`, not a constant:
// a compiler that sees a constant on the polar side of that test may fold
// the arithmetic that follows the rectangular side differently, which moved
// a box plot's points by an ulp on one driver.
fn polar_ndc(t: Transform, ty: f32, xv: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(abs(ty) + 2.0);
}

struct PolarUnproject {
    angle: f32,
    ty: f32,
    d_angle: vec2<f32>,
    d_ty: vec2<f32>,
};

// Unreached on a rectangular chart: zeros.
fn polar_unproject(t: Transform, px: vec2<f32>) -> PolarUnproject {
    return PolarUnproject(0.0, 0.0, vec2<f32>(0.0, 0.0), vec2<f32>(0.0, 0.0));
}

// Every sample of a rectangular chart, none of a polar one.
fn polar_sample_valid(t: Transform, xv: vec2<f32>, yv: vec2<f32>) -> bool {
    return t.polar_angle.x < 0.5;
}

// Every fragment of a rectangular chart, none of a polar one.
fn polar_fragment_visible(px: vec2<f32>, limits: vec4<f32>, sector: vec4<f32>) -> bool {
    return limits.x < 0.5;
}

fn maybe_log(v: f32, is_log: f32) -> f32 {
    let lv = log(max(v, 1e-30)) / log(10.0);
    if is_log > 0.5 {
        return lv;
    }
    return mix(v, lv, is_log);
}

fn data_to_ndc(t: Transform, xv: vec2<f32>, yv: vec2<f32>) -> vec2<f32> {
    let tx = axis_pair_to_t(xv, t.data_min.x, t.data_max.x, t.data_min_lo.x, t.data_max_lo.x, t.scale_log.x, t.scale_prob.x, t.data_to_panel_scale.x, t.data_to_panel_offset.x, cuts_of(t.breaks, t.break_info, 0u));
    let ty = axis_pair_to_t(yv, t.data_min.y, t.data_max.y, t.data_min_lo.y, t.data_max_lo.y, t.scale_log.y, t.scale_prob.y, t.data_to_panel_scale.y, t.data_to_panel_offset.y, cuts_of(t.breaks, t.break_info, 1u));
    if (t.polar_angle.x > 0.5) {
        return polar_ndc(t, ty, xv);
    }
    return vec2<f32>(tx, ty) * 2.0 - 1.0;
}

// Ternary (Config.ternary): a sample of three components placed at the
// triangle's corners weighted by them, `(x·L + y·T + c·R) / (x + y + c)`,
// the corners in NDC (`Transform.ternary_lt`, `ternary_r`). Normalizing only
// to place the sample is appearance (CLAUDE.md rule 1); nothing is stored.
// A projective map keeps lines straight, so a segment is its chord. Valid
// samples only (`ternary_sample_valid`). CPU twin: none; the pick splices
// this function.
fn ternary_ndc(t: Transform, xv: vec2<f32>, yv: vec2<f32>, cv: vec2<f32>) -> vec2<f32> {
    let x = xv.x + xv.y;
    let y = yv.x + yv.y;
    let c = cv.x + cv.y;
    return (t.ternary_lt.xy * x + t.ternary_lt.zw * y + t.ternary_r.xy * c) / (x + y + c);
}

// A baseline on axis `axis` (0 = x, 1 = y) in NDC: an area fill's base or a
// stem's start (#206). At or below zero on a logarithmic axis it has no
// position; masking it would delete the whole fill or stem, so it is
// clamped to the axis minimum (data_t = 0). This is the documented
// exception to the `sample_valid` rule. The other coordinate is a dummy 1.
fn axis_baseline_ndc(t: Transform, base: vec2<f32>, axis: u32) -> f32 {
    let value = base.x + base.y;
    let one = vec2<f32>(1.0, 0.0);
    // A probability axis (#209): a baseline at or past 0 or 1 has no
    // position either and is clamped to the axis end on its side (p ≤ 0 the
    // low end, p ≥ 1 the high end, which an inverted axis swaps).
    if (t.scale_prob[axis] > 0.5 && !prob_in_domain(base, t.scale_prob[axis])) {
        let range = (t.data_max[axis] - t.data_min[axis]) + (t.data_max_lo[axis] - t.data_min_lo[axis]);
        // The low side: below p = 0.5, or south of the equator on a Web
        // Mercator axis (#699), whose out-of-domain values are the poles.
        let low = value < select(0.5, 0.0, t.scale_prob[axis] > 3.5);
        let data_t = select(1.0, 0.0, low == (range > 0.0));
        return fma(data_t, t.data_to_panel_scale[axis], t.data_to_panel_offset[axis]) * 2.0 - 1.0;
    }
    if (t.scale_log[axis] != 0.0 && !(value > 0.0)) {
        return t.data_to_panel_offset[axis] * 2.0 - 1.0;
    }
    // One `data_to_ndc` call for either axis: a software GPU compiler pays
    // for every inlined copy (#363).
    let on_y = axis != 0u;
    return data_to_ndc(t, select(base, one, on_y), select(one, base, on_y))[axis];
}

/// A data point in the draw's pixel frame: render pixels from the target's
/// centre, y up, as every vertex stage computes it. The exact picker
/// measures every primitive in this frame (SHADER_COMMON.md, the draw's
/// pixel frame).
fn data_to_px(t: Transform, xv: vec2<f32>, yv: vec2<f32>) -> vec2<f32> {
    return data_to_ndc(t, xv, yv) / t.pixel_to_ndc;
}

// The contour label box: the frame of one label quad and the test whether a
// point lies under it (SHADER_COMMON.md §5.10). The label draw
// (`contour_label.wgsl`) places its quad in this frame and the field module's
// stroke gap (`field_columnar.wgsl::contour_label_gap_contains`) tests it, so
// the gap and the label cannot disagree about where the label is. Spliced
// after `projection.wgsl`, whose `data_to_ndc` it calls.

/// How far the label quad extends past its measured content, in pixels. The
/// content-to-texel map has slope `(w - 1) / w`, so reaching the gutter's texel
/// centre takes a little over one pixel for short labels; two leaves margin.
/// Everything past that centre is clamped to it and is transparent.
const LABEL_EDGE_PX: f32 = 2.0;
/// How far the contour stroke gap under a label extends past its measured
/// content, in pixels. Half a pixel covers the antialiased edge of both the
/// stroke and the atlas quad; it stays inside `LABEL_EDGE_PX`, so the gap lies
/// inside the quad.
const LABEL_GAP_EDGE_PX: f32 = 0.5;

/// One label's frame: its centre in NDC and its unit reading direction and
/// up direction in pixels, y up.
struct ContourLabelFrame {
    centre: vec2<f32>,
    right: vec2<f32>,
    up: vec2<f32>,
};

/// The frame of the label anchored at the data pair `(x, y)` with data-space
/// tangent `dir`, under the transform `t`.
///
/// The tangent is data-space, so it is projected the same way the point is:
/// one finite difference through the live transform — exact on a linear axis,
/// the local direction on a logarithmic one. `dir` is added to the pair's high
/// lane only: it is a delta, and the split exists to keep the *base* precise.
fn contour_label_frame(
    t: Transform,
    x: vec2<f32>,
    y: vec2<f32>,
    dir: vec2<f32>,
) -> ContourLabelFrame {
    let centre = data_to_ndc(t, x, y);
    let along = data_to_ndc(t, x + vec2<f32>(dir.x, 0.0), y + vec2<f32>(dir.y, 0.0));
    // Work in pixels with y up, so the rotation is not skewed by the panel's
    // aspect: `pixel_to_ndc` converts px to NDC, so its reciprocal goes back.
    let d_px = (along - centre) / t.pixel_to_ndc;
    var right = vec2<f32>(1.0, 0.0);
    if (dot(d_px, d_px) > 0.0) {
        right = normalize(d_px);
    }
    // Keep the text upright. A tangent pointing left would draw the number
    // mirrored end-to-end; 180° is the same line and reads correctly.
    //
    // The `y` clause is the vertical-tangent tie-break. An exactly vertical
    // tangent has `right.x == 0`, so the sign test alone would leave the label
    // facing either way after projection. Bottom-to-top is the deterministic
    // choice for that tie. It is also the answer matplotlib gives a vertical
    // `clabel`.
    if (right.x < 0.0 || (right.x == 0.0 && right.y < 0.0)) {
        right = -right;
    }
    return ContourLabelFrame(centre, right, vec2<f32>(-right.y, right.x));
}

/// Whether the point `ndc` lies in the box of `content_px` (the measured label
/// size, background padding included) grown by `edge_px` on every side, in
/// `frame`. `pixel_to_ndc` is the transform's pixel-to-NDC ratio.
fn contour_label_covers(
    frame: ContourLabelFrame,
    pixel_to_ndc: vec2<f32>,
    ndc: vec2<f32>,
    content_px: vec2<f32>,
    edge_px: f32,
) -> bool {
    let delta_px = (ndc - frame.centre) / pixel_to_ndc;
    let local = vec2<f32>(dot(delta_px, frame.right), dot(delta_px, frame.up));
    return abs(local.x) <= content_px.x * 0.5 + edge_px
        && abs(local.y) <= content_px.y * 0.5 + edge_px;
}

fn grid_rounded_add(a: f32, b: f32) -> f32 {
    return fma(1.0, a, b);
}

fn grid_rounded_subtract(a: f32, b: f32) -> f32 {
    return fma(1.0, a, -b);
}

/// Normalize a finite pair with error-free addition. Explicit fma additions
/// preserve rounding boundaries on Metal; round-trip bitcasts are eliminated
/// by optimizers and do not prevent reassociation.
fn normalize_grid_pair(v: vec2<f32>) -> vec2<f32> {
    let sum = grid_rounded_add(v.x, v.y);
    let b_virtual = grid_rounded_subtract(sum, v.x);
    let a_virtual = grid_rounded_subtract(sum, b_virtual);
    let b_roundoff = grid_rounded_subtract(v.y, b_virtual);
    let a_roundoff = grid_rounded_subtract(v.x, a_virtual);
    return vec2<f32>(sum, grid_rounded_add(a_roundoff, b_roundoff));
}

/// `pair + s` as a `(hi, lo)` pair: the error-free sum of the high lane and
/// `s` keeps its residual, so a large-offset coordinate still resolves a
/// small data-space step. The old low lane is added to the residual without
/// renormalizing, as the arrow glyphs have always done.
fn pair_add(pair: vec2<f32>, s: f32) -> vec2<f32> {
    let sum = normalize_grid_pair(vec2<f32>(pair.x, s));
    return vec2<f32>(sum.x, sum.y + pair.y);
}

fn add_grid_pairs(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    let high = normalize_grid_pair(vec2<f32>(a.x, b.x));
    let low = grid_rounded_add(grid_rounded_add(a.y, b.y), high.y);
    return normalize_grid_pair(vec2<f32>(high.x, low));
}

fn subtract_grid_pairs(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    return add_grid_pairs(a, -b);
}

fn scale_grid_pair(v: vec2<f32>, factor: f32) -> vec2<f32> {
    return normalize_grid_pair(vec2<f32>(v.x * factor, v.y * factor));
}

fn midpoint_grid_pair(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    // Scale first so two same-sign maximum f32 coordinates can still have a
    // finite midpoint.
    return add_grid_pairs(scale_grid_pair(a, 0.5), scale_grid_pair(b, 0.5));
}

fn pair_value(v: vec2<f32>) -> f32 {
    return v.x + v.y;
}

// ── Column lanes (#630, SHADER_COMMON.md §5.29) ─────────────────────────────
//
// Every pool column starts with a four-word header in front of its values:
// `[lane words, 0, value count, 0]`. A column's lane base names its first
// value, so the header's first word is at `base - 4u`. Lane words are 2 for a
// `(hi, lo)` pair and 1 for a single word (an f32 whose `lo` is 0, or a `u32`
// index lane). A pool binding reads a value as
//
//     let lanes = <pool>_lanes(base);   // bitcast<u32>(<pool>[column_header_word(base)])
//     let j = column_value_word(base, lanes, i);
//     column_value(lanes, <pool>[j], <pool>[j + 1u])
//
// WGSL cannot pass a storage array to a function, so each binding keeps its
// own two-line accessor and these helpers hold the arithmetic. The second
// lane is kept by a bit mask, never a branch or a `select`: a single-lane
// value's neighbour word is read and masked to 0.

/// The pool word holding the lane words of the column whose values start at
/// lane base `base`.
fn column_header_word(base: u32) -> u32 {
    return base - 4u;
}

/// The pool word of value `i` of a column at lane base `base` stored with
/// `lanes` words per value.
fn column_value_word(base: u32, lanes: u32, i: u32) -> u32 {
    return base + i * lanes;
}

/// Value `i` as the `(hi, lo)` pair every reader takes, from the words at
/// `column_value_word` and the one after it: `lo` is 0 for a single lane.
/// `0u - (lanes >> 1u)` is all ones for 2 lanes and 0 for 1.
fn column_value(lanes: u32, first: f32, second: f32) -> vec2<f32> {
    return vec2<f32>(first, bitcast<f32>(bitcast<u32>(second) & (0u - (lanes >> 1u))));
}

// ── Field grid sampling (group 2) ───────────────────────────────────────────
//
// No textures and no vertex buffers: everything is read from storage. The pool
// is bound whole, with the coordinate columns located by `FieldParams` lane
// bases, exactly as the constellation star pass does it.

/// One constituent grid column: where it starts in the pool (as an f32 lane
/// index) and how many logical values it holds.
struct GridColumn {
    base: u32,
    len: u32,
};

/// Bit flags in `FieldParams.flags`.
const FIELD_COLUMNS_ARE_Y: u32 = 1u;
const FIELD_CENTERS: u32 = 2u;
const FIELD_INTERPOLATED: u32 = 4u;
const FIELD_BANDS: u32 = 8u;
const FIELD_LOG_Z: u32 = 16u;
const FIELD_HEXAGONAL: u32 = 32u;
const FIELD_RGB: u32 = 64u;
/// A triangle mesh (#210, SHADER_COMMON.md §5.25): `x_base` / `y_base` are
/// the vertex coordinate columns, `rows` the triangle count, and the grid
/// table holds the value column (entry 0) and the triangle index column
/// (entry 1, `u32` lanes).
const FIELD_MESH: u32 = 128u;
/// With `FIELD_MESH`: the values are one per triangle, painted flat.
const FIELD_FACE_VALUES: u32 = 256u;
/// The cells are turned 45° (#663): `field_lookup` maps a chart point
/// `(x, d)` to `(x − d/2, x + d/2)` and both lookup coordinates are read on
/// the x axis (`field_y_axis`).
const FIELD_DIAGONAL: u32 = 512u;
/// The heat map draws cell borders, gaps or outlined cells (#827):
/// `FieldParams.cell` and `cell_px` describe them (`field_cell_style`).
const FIELD_CELL_STYLE: u32 = 1024u;

/// Everything the field needs that is not already in `Transform` / `Style`.
///
/// `z_min` / `z_max` arrive **already log-transformed** when `FIELD_LOG_Z` is
/// set: the colourbar's bounds are f64 on the host, so taking their logarithm
/// there keeps the precision that doing it here would lose. Both are `(hi, lo)`
/// f32 pairs, the pool's own representation.
///
/// CPU twin: `data_render/field.rs::FieldParamsGpu` (`#[repr(C)]`, 80 B).
struct FieldParams {
    x_base: u32,
    y_base: u32,
    x_len: u32,
    y_len: u32,
    cols: u32,
    rows: u32,
    level_count: u32,
    stop_count: u32,
    flags: u32,
    opacity: f32,
    /// Contour stroke width in pixels, already multiplied by the render scale.
    /// Read by `fs_contour`; the fill ignores it.
    line_width_px: f32,
    /// Entries in `level_colors`. A level past the end takes the last one.
    level_color_count: u32,
    z_min: vec2<f32>,
    z_max: vec2<f32>,
    /// An image's (`FIELD_RGB`, #139, #662) channel layout: channel `k`'s
    /// table is `k · image.x` entries into `grid`, `image.z` channels are
    /// drawn, and `image.w` is 1 where every channel must have a value (an
    /// RGB image) and 0 where a missing value adds nothing (a channel
    /// image). Their windows are in `levels`, their colours and gammas in
    /// `level_colors` (`field_image_color`).
    /// `image.y` of a hexagonal grid (#692): the lattice check's verdict,
    /// written on the GPU before the grid is drawn (`hex_lattice_check.wgsl`):
    /// 0 for uniform coordinate columns, non-zero for a lattice that draws
    /// and picks nothing.
    image: vec4<u32>,
    /// With `FIELD_CELL_STYLE` (#827): `(first, gaps along x, gaps along y,
    /// outlined cells)`. The grid table holds, from entry `first`, the gap
    /// indices along x, then along y (each in `base`, its own width in
    /// render pixels as f32 bits in `len`, #922), then the outlined cells
    /// (`base` = x index, `len` = y index); each list strictly increasing,
    /// so a fragment binary-searches it.
    cell: vec4<u32>,
    /// `(border width, widest gap, outline width, 0)` in render pixels.
    cell_px: vec4<f32>,
    /// The border's and the outline's colours, premultiplied.
    border_color: vec4<f32>,
    outline_color: vec4<f32>,
};

@group(2) @binding(0) var<storage, read> field_pool: array<f32>;
@group(2) @binding(1) var<storage, read> grid: array<GridColumn>;
@group(2) @binding(2) var<storage, read> levels: array<f32>;
/// The first `max(field.stop_count, 1)` entries are colourmap stops or the
/// required empty-table padding. The remaining entries preserve one record per
/// declared contour level. Each 32-record block starts with its finite keys,
/// sorted by x; y is the original declaration index as a normal numeric f32.
/// Non-finite slots are zero padding and binding 6 carries the searchable prefix
/// length. Binding 2 remains the positional SSoT.
@group(2) @binding(3) var<storage, read> stops: array<vec4<f32>>;
@group(2) @binding(4) var<uniform> field: FieldParams;
/// Per-level contour stroke colour, **premultiplied**. One entry per level; the
/// fill never reads it.
@group(2) @binding(5) var<storage, read> level_colors: array<vec4<f32>>;

fn field_flag(bit: u32) -> bool {
    return (field.flags & bit) != 0u;
}

/// The axis the y coordinate column is read on: y (1), or x (0) for a
/// diagonal field, whose two coordinate columns are positions on x (#663).
fn field_y_axis() -> u32 {
    return select(1u, 0u, field_flag(FIELD_DIAGONAL));
}

/// Value `i` of the column at lane base `base`, in the layout its header
/// names (`column_lanes.wgsl`, #630).
fn pool_pair(base: u32, i: u32) -> vec2<f32> {
    return pool_pair_in(base, field_pool_lanes(base), i);
}

/// `pool_pair` with the column's lane words already read, so a caller that
/// reads many values of one column reads its header once.
fn pool_pair_in(base: u32, lanes: u32, i: u32) -> vec2<f32> {
    let j = column_value_word(base, lanes, i);
    return column_value(lanes, field_pool[j], field_pool[j + 1u]);
}

/// The lane words of the column at lane base `base`, from its header.
fn field_pool_lanes(base: u32) -> u32 {
    return bitcast<u32>(field_pool[column_header_word(base)]);
}

/// `axis_pair_to_t` for whichever axis: 0 = x, 1 = y.
///
/// One call site of `axis_pair_to_t`, its arguments chosen per axis, so a
/// compiler that inlines it (Chromium's SwiftShader, lavapipe) does so once
/// per `axis_t` rather than once per axis (#465): the full set's scale and
/// cut code is the largest part of every field entry.
fn axis_t(pair: vec2<f32>, axis: u32) -> f32 {
    let on_x = axis == 0u;
    // The axis picks its log flag by a branch: a log flag never passes
    // through `select` (SHADER_COMMON §3.1).
    var is_log = transform.scale_log.y;
    if (on_x) {
        is_log = transform.scale_log.x;
    }
    return axis_pair_to_t(
        pair,
        select(transform.data_min.y, transform.data_min.x, on_x),
        select(transform.data_max.y, transform.data_max.x, on_x),
        select(transform.data_min_lo.y, transform.data_min_lo.x, on_x),
        select(transform.data_max_lo.y, transform.data_max_lo.x, on_x),
        is_log,
        select(transform.scale_prob.y, transform.scale_prob.x, on_x),
        select(transform.data_to_panel_scale.y, transform.data_to_panel_scale.x, on_x),
        select(transform.data_to_panel_offset.y, transform.data_to_panel_offset.x, on_x),
        cuts_of(transform.breaks, transform.break_info, axis),
    );
}

/// Cell boundary `k` along one axis, in pool `(hi, lo)` pair form.
///
/// `Edges`: boundary k *is* coordinate k. `Centers`: boundary k is the midpoint
/// of coordinates k-1 and k, with the two outer boundaries mirrored out by the
/// adjacent half-cell. With one coordinate every boundary collapses onto it.
fn cell_edge_pair(base: u32, lanes: u32, n: u32, k: u32) -> vec2<f32> {
    if (!field_flag(FIELD_CENTERS)) {
        return pool_pair_in(base, lanes, k);
    }
    if (k == 0u) {
        let c0 = pool_pair_in(base, lanes, 0u);
        let c1 = pool_pair_in(base, lanes, min(1u, n - 1u));
        return add_grid_pairs(c0, scale_grid_pair(subtract_grid_pairs(c0, c1), 0.5));
    }
    if (k >= n) {
        let last = pool_pair_in(base, lanes, n - 1u);
        let prev = pool_pair_in(base, lanes, max(n, 2u) - 2u);
        return add_grid_pairs(last, scale_grid_pair(subtract_grid_pairs(last, prev), 0.5));
    }
    return midpoint_grid_pair(pool_pair_in(base, lanes, k - 1u), pool_pair_in(base, lanes, k));
}

/// Sample point `i` along one axis — where a z value sits, as opposed to where
/// its cell ends. `Centers` samples are the coordinates themselves; `Edges`
/// samples sit at the middle of each cell.
fn sample_point_pair(base: u32, lanes: u32, n: u32, i: u32) -> vec2<f32> {
    if (field_flag(FIELD_CENTERS)) {
        return pool_pair_in(base, lanes, i);
    }
    return midpoint_grid_pair(pool_pair_in(base, lanes, i), pool_pair_in(base, lanes, min(i + 1u, n - 1u)));
}

/// Which lattice a lookup walks.
///
/// Two different questions share one binary search. The **fill** asks about the
/// quads it draws, which follow `Shading`: cell-to-cell when flat, point-to-point
/// when interpolated. A **contour** always asks about the sample points, because
/// that is where z lives — an isoline does not move because the fill decided to
/// draw flat cells.
const LATTICE_QUADS: u32 = 0u;
const LATTICE_SAMPLES: u32 = 1u;

fn lattice_is_samples(lattice: u32) -> bool {
    return lattice == LATTICE_SAMPLES || field_flag(FIELD_INTERPOLATED);
}

/// Boundary `k` of one lattice along one axis. The lattice picks the pair
/// and one `axis_t` places it, for the reason `axis_t` gives (#465).
fn boundary_t(base: u32, lanes: u32, n: u32, k: u32, axis: u32, lattice: u32) -> f32 {
    var pair: vec2<f32>;
    if (lattice_is_samples(lattice)) {
        pair = sample_point_pair(base, lanes, n, k);
    } else {
        pair = cell_edge_pair(base, lanes, n, k);
    }
    return axis_t(pair, axis);
}

/// Quads along one axis: one per cell on the quad lattice, one per gap between
/// sample points on the sample lattice.
fn quad_count(cells: u32, lattice: u32) -> u32 {
    if (lattice_is_samples(lattice)) {
        return max(cells, 1u) - 1u;
    }
    return cells;
}

/// Where a fragment landed along one axis.
struct CellHit {
    /// Quad index along this axis. Meaningless unless `hit`.
    index: u32,
    /// Position inside that quad, 0 at its low boundary, 1 at its high one.
    frac: f32,
    hit: bool,
    /// The quad's boundaries in axis `t`, `boundary_t` of `index` and of
    /// `index + 1`, so a caller that needs the quad's span reads them here
    /// instead of transforming both boundaries again.
    lo_t: f32,
    hi_t: f32,
};

/// Which quad along one axis contains `t`, and where inside it.
///
/// Boundaries are monotone in `t` but may descend (inverted axis), so the
/// direction is read off the two ends rather than assumed. The loop is
/// `O(log count)` — it stops as soon as the bracket is one wide. The
/// bracket's two boundaries are kept as it shrinks, so each boundary is
/// transformed once: a software GPU compiler pays for every inlined
/// `boundary_t`.
///
/// The search is `locate_begin`, `locate_step` and `locate_end`. A caller
/// that already loops (the polar foot-point walk, `contour_foot_advance`)
/// takes one `locate_step` per iteration of its own loop instead of calling
/// this: a loop nested in a loop made Chromium's SwiftShader compile the
/// contour entries for seconds to minutes.
fn locate(base: u32, n: u32, count: u32, axis: u32, t: f32, lattice: u32) -> CellHit {
    var search = locate_begin(base, n, count, axis, t, lattice);
    // Each step strictly shrinks the unsigned bracket, so a u32 count takes
    // at most 32 halvings. Keep the loop dynamic: nested fixed-trip searches
    // can make software GPU compilers expand contour projection excessively.
    while (locate_searching(search)) {
        search = locate_step(base, n, axis, lattice, search);
    }
    return locate_end(search);
}

/// A binary search for `t` along one axis, between `locate_begin` and
/// `locate_end`.
struct CellSearch {
    lo: u32,
    hi: u32,
    /// `boundary_t` at `lo` and at `hi`.
    a: f32,
    b: f32,
    t: f32,
    /// The searched column's lane words, read from its header once in
    /// `locate_begin` (#630).
    lanes: u32,
    ascending: bool,
    /// False once the search has missed: `t` outside the axis, or a
    /// boundary that is not finite. `locate_end` then reports no hit.
    valid: bool,
};

/// The whole axis as the bracket, or a miss.
fn locate_begin(base: u32, n: u32, count: u32, axis: u32, t: f32, lattice: u32) -> CellSearch {
    var out: CellSearch;
    out.lo = 0u;
    out.hi = 0u;
    out.a = 0.0;
    out.b = 0.0;
    out.t = t;
    out.lanes = 0u;
    out.ascending = true;
    out.valid = false;
    if (count == 0u || n == 0u || !f32_is_finite(t)) {
        return out;
    }
    let lanes = field_pool_lanes(base);
    out.lanes = lanes;
    let first = boundary_t(base, lanes, n, 0u, axis, lattice);
    let last = boundary_t(base, lanes, n, count, axis, lattice);
    if (!f32_is_finite(first) || !f32_is_finite(last)) {
        return out;
    }
    if (t < min(first, last) || t > max(first, last)) {
        return out;
    }
    out.ascending = last >= first;
    out.hi = count;
    out.a = first;
    out.b = last;
    out.valid = true;
    return out;
}

/// Whether `locate_step` has a halving left to take.
fn locate_searching(search: CellSearch) -> bool {
    return search.valid && search.hi - search.lo > 1u;
}

/// One halving of the bracket.
fn locate_step(base: u32, n: u32, axis: u32, lattice: u32, search: CellSearch) -> CellSearch {
    var out = search;
    let mid = search.lo + (search.hi - search.lo) / 2u;
    let tm = boundary_t(base, search.lanes, n, mid, axis, lattice);
    if (!f32_is_finite(tm)) {
        out.valid = false;
        return out;
    }
    let before = select(tm > search.t, tm <= search.t, search.ascending);
    if (before) {
        out.lo = mid;
        out.a = tm;
    } else {
        out.hi = mid;
        out.b = tm;
    }
    return out;
}

/// The quad a finished search found, and where inside it `t` is.
fn locate_end(search: CellSearch) -> CellHit {
    var out: CellHit;
    out.index = 0u;
    out.frac = 0.0;
    out.hit = false;
    out.lo_t = 0.0;
    out.hi_t = 0.0;
    if (!search.valid) {
        return out;
    }
    // The bracket is one wide: `hi` is `lo + 1`.
    let a = search.a;
    let b = search.b;
    let span = grid_rounded_subtract(b, a);
    if (!f32_is_finite(a) || !f32_is_finite(b) || !f32_is_finite(span)) {
        return out;
    }
    out.index = search.lo;
    out.lo_t = a;
    out.hi_t = b;
    // A zero-width quad (a lone centre) has no inside; treat it as its start.
    var frac = 0.0;
    if (span != 0.0) {
        frac = grid_rounded_subtract(search.t, a) / span;
        if (!f32_is_finite(frac)) {
            return out;
        }
    }
    out.frac = clamp(frac, 0.0, 1.0);
    out.hit = true;
    return out;
}

// ── Hexagonal lattice (FIELD_HEXAGONAL, #134) ───────────────────────────────
//
// `GridLayout::Hexagonal`: `n` columns by `m` rows of flat-topped hexagons,
// the cell of column `c`, row `r` centred at `(x[c], y[r] + (c & 1) · py / 2)`
// with the uniform pitches `px = x[1] − x[0]`, `py = y[1] − y[0]` (checked
// on the GPU when the grid is prepared, `field.image.y` holding the verdict:
// a non-uniform lattice paints and picks nothing). A hexagon is the Voronoi
// cell of its centre in the lattice's own metric: the regular hexagon scaled to the two pitches, the
// metric hexbin binning uses (#259). On a lattice regular in data units
// (`px = √3 / 2 · py`) it is the data metric up to a uniform scale, so the
// cell is the host's bin whatever the axes' pixel scales; on any other
// lattice the cells are stretched hexagons, never slabs: a fragment
// belongs to the nearest centre among the column nearest its x, the row
// nearest its y in that column, and that cell's six neighbours. The
// candidates past the lattice's edge are kept as rivals and never answer,
// so a border cell is a whole hexagon and outside it nothing is painted.
// Nothing per cell is stored: the fill, the cell pick and the selection
// outline all call `hex_cell`.

/// Where a fragment landed on the hexagonal lattice: the column and row
/// (as signed indices so a rival past the edge can be named) and whether
/// they are inside the grid.
struct HexHit {
    column: i32,
    row: i32,
    hit: bool,
};

/// The lattice's origin and pitches in axis fractions: `(x[0], y[0], px, py)`.
fn hex_lattice() -> vec4<f32> {
    let x_lanes = field_pool_lanes(field.x_base);
    let y_lanes = field_pool_lanes(field.y_base);
    let x0 = axis_t(pool_pair_in(field.x_base, x_lanes, 0u), 0u);
    let x1 = axis_t(pool_pair_in(field.x_base, x_lanes, min(1u, max(field.x_len, 1u) - 1u)), 0u);
    let y0 = axis_t(pool_pair_in(field.y_base, y_lanes, 0u), 1u);
    let y1 = axis_t(pool_pair_in(field.y_base, y_lanes, min(1u, max(field.y_len, 1u) - 1u)), 1u);
    return vec4<f32>(x0, y0, x1 - x0, y1 - y0);
}

/// The centre of column `c`, row `r` in axis fractions: the odd columns are
/// raised by half the row pitch.
fn hex_center_t(l: vec4<f32>, c: i32, r: i32) -> vec2<f32> {
    return vec2<f32>(l.x + f32(c) * l.z, l.y + f32(r) * l.w + f32(c & 1) * l.w * 0.5);
}

/// Lattice units per axis fraction: the column pitch is 1.5 and the row
/// pitch √3, the pitches of the regular hexagon of unit side, so distances
/// in these units choose the nearest centre of a regular lattice.
fn hex_metric(l: vec4<f32>) -> vec2<f32> {
    return vec2<f32>(1.5 / l.z, 1.7320508 / l.w);
}

/// The lattice-metric offset from `a` to `b`, both axis fractions.
fn hex_lattice_offset(l: vec4<f32>, a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    return (b - a) * hex_metric(l);
}

/// The six neighbours of column `c`, row `r` on the flat-topped lattice
/// (`k` in 0..6): above and below in the column, and the two cells of each
/// adjacent column that meet it, which sit one row lower when this column
/// is even and level or one higher when it is raised.
fn hex_neighbor(c: i32, r: i32, k: u32) -> vec2<i32> {
    let raised = c & 1;
    switch k {
        case 0u: { return vec2<i32>(c, r - 1); }
        case 1u: { return vec2<i32>(c, r + 1); }
        case 2u: { return vec2<i32>(c - 1, r - 1 + raised); }
        case 3u: { return vec2<i32>(c - 1, r + raised); }
        case 4u: { return vec2<i32>(c + 1, r - 1 + raised); }
        default: { return vec2<i32>(c + 1, r + raised); }
    }
}

/// The hexagonal cell under axis fraction `t`: the nearest centre.
fn hex_cell(t: vec2<f32>) -> HexHit {
    var out: HexHit;
    out.column = 0;
    out.row = 0;
    out.hit = false;
    let l = hex_lattice();
    if (field.image.y != 0u || !vec2_f32_is_finite(l.xy) || !vec2_f32_is_finite(l.zw)
        || l.z == 0.0 || l.w == 0.0 || !vec2_f32_is_finite(t)) {
        return out;
    }
    let c0 = i32(round((t.x - l.x) / l.z));
    let r0 = i32(round((t.y - l.y - f32(c0 & 1) * l.w * 0.5) / l.w));
    var best = vec2<i32>(c0, r0);
    var best_d = hex_lattice_offset(l, t, hex_center_t(l, c0, r0));
    var best_d2 = dot(best_d, best_d);
    for (var k = 0u; k < 6u; k = k + 1u) {
        let n = hex_neighbor(c0, r0, k);
        let d = hex_lattice_offset(l, t, hex_center_t(l, n.x, n.y));
        let d2 = dot(d, d);
        if (d2 < best_d2) {
            best = n;
            best_d2 = d2;
        }
    }
    let columns_are_y = field_flag(FIELD_COLUMNS_ARE_Y);
    let along_x = i32(select(field.cols, field.rows, columns_are_y));
    let along_y = i32(select(field.rows, field.cols, columns_are_y));
    out.column = best.x;
    out.row = best.y;
    out.hit = best.x >= 0 && best.x < along_x && best.y >= 0 && best.y < along_y;
    return out;
}

/// The chart-pixel distance from `t` inside hexagon (`c`, `r`) to its
/// nearest edge: the nearest of the six bisectors with its neighbours. A
/// bisector in the lattice metric runs through the two centres' midpoint
/// normal to their offset there; in axis fractions its normal is that
/// offset scaled by the squared metric, and in pixels by the fractions per
/// pixel again, so an axis drawn wide or narrow keeps the stroke
/// `width_px` across.
fn hex_edge_distance_px(t: vec2<f32>, c: i32, r: i32) -> f32 {
    let l = hex_lattice();
    let a = hex_center_t(l, c, r);
    let pixel_t = transform.pixel_to_ndc * 0.5;
    let k = hex_metric(l);
    var edge = 3.4e38;
    for (var i = 0u; i < 6u; i = i + 1u) {
        let n = hex_neighbor(c, r, i);
        let b = hex_center_t(l, n.x, n.y);
        let normal_px = (b - a) * k * k * pixel_t;
        let len = length(normal_px);
        if (len > 0.0) {
            let m = (a + b) * 0.5;
            edge = min(edge, dot((m - t) / pixel_t, normal_px) / len);
        }
    }
    return edge;
}

struct GridValue {
    pair: vec2<f32>,
    valid: bool,
};

/// The grid's z at constituent column `c`, value `r`, as a pool pair plus
/// explicit bounds validity. The pair remains zero when the address is invalid.
fn grid_value(c: u32, r: u32) -> GridValue {
    return grid_value_in(c, r, 0u);
}

/// `grid_value` read from the table `offset` entries on: an image's green
/// or blue channel (#139). The cell bounds are the lattice's, the table
/// entry the channel's.
///
/// Read directly, each value with its column's header, rather than through
/// `grid_column_in` and `grid_column_value`: the contour pick inlines its
/// cell sample in every step of its walks, and Chromium's SwiftShader took
/// about ten times as long (86 s against 9 s) to compile the full set's
/// contour pick when that sample built the two `GridColumnRef` structs.
fn grid_value_in(c: u32, r: u32, offset: u32) -> GridValue {
    var out: GridValue;
    out.pair = vec2<f32>(0.0, 0.0);
    out.valid = false;
    if (c >= field.cols) {
        return out;
    }
    let column = grid[c + offset];
    if (r >= column.len) {
        return out;
    }
    out.pair = pool_pair(column.base, r);
    out.valid = true;
    return out;
}

/// One constituent column of the grid, its header read once (#630): a
/// caller reading several values of the column, such as the two corners of
/// a bilinear cell, reads them through `grid_column_value`.
struct GridColumnRef {
    base: u32,
    len: u32,
    lanes: u32,
    valid: bool,
};

/// Constituent column `c` of the table `offset` entries on, as
/// `grid_value_in` addresses it.
fn grid_column_in(c: u32, offset: u32) -> GridColumnRef {
    var out: GridColumnRef;
    out.base = 0u;
    out.len = 0u;
    out.lanes = 0u;
    out.valid = false;
    if (c >= field.cols) {
        return out;
    }
    let column = grid[c + offset];
    out.base = column.base;
    out.len = column.len;
    out.lanes = field_pool_lanes(column.base);
    out.valid = true;
    return out;
}

/// Value `r` of `column`, as `grid_value_in` reads it.
fn grid_column_value(column: GridColumnRef, r: u32) -> GridValue {
    var out: GridValue;
    out.pair = vec2<f32>(0.0, 0.0);
    out.valid = false;
    if (!column.valid || r >= column.len) {
        return out;
    }
    out.pair = pool_pair_in(column.base, column.lanes, r);
    out.valid = true;
    return out;
}

/// Whether `v` is finite, decided from its bits.
///
/// WGSL does not guarantee IEEE NaN semantics, so `v != v` is not a NaN test —
/// a backend may lower it to an *ordered* comparison, which answers `false` for
/// NaN and lets a missing value be painted as the ramp's low end. The exponent
/// field is unambiguous: all ones means NaN or an infinity, and both are
/// unplaceable.
fn f32_is_finite(v: f32) -> bool {
    return (bitcast<u32>(v) & 0x7f800000u) != 0x7f800000u;
}

fn vec2_f32_is_finite(v: vec2<f32>) -> bool {
    return f32_is_finite(v.x) && f32_is_finite(v.y);
}

/// z and its gradient at an axis-`t` point, on the **sample** lattice.
///
/// The one place a contour's geometry comes from. There is no segment list and
/// no marching-squares case table: z is a bilinear function inside each cell, so
/// its gradient is available in closed form and the isoline is `z == level`
/// exactly. A saddle is a hyperbola and needs no tie-break rule.
///
/// `dpdx`/`dpdy` are deliberately not used. Those are 2x2 quad finite
/// differences, so a quad straddling a cell boundary reports a gradient that
/// belongs to neither cell — one quad of wrong stroke width along every
/// boundary. The analytic derivative is exact within the cell.
struct ContourSample {
    hit: bool,
    z: f32,
    /// dz/dt in axis-`t` units, i.e. per unit of chart area.
    dz: vec2<f32>,
    /// The only non-zero second derivative a bilinear cell has: the cross term
    /// `d2z/dtx dty`. Both pure second derivatives are identically zero, so this
    /// one number *is* the Hessian, exactly — no finite difference involved.
    d2: f32,
    /// The cell's z range. A bilinear surface attains its extremes at the
    /// corners, so this bounds z over the whole cell and lets a level be
    /// rejected without evaluating anything.
    z_lo: f32,
    z_hi: f32,
};

fn contour_sample(t: vec2<f32>) -> ContourSample {
    let cells = locate_sample_cells(t);
    return contour_sample_cells(cells.x, cells.y);
}

/// The sample-lattice cells of chart-area `t` on both axes.
struct SampleCells {
    x: CellHit,
    y: CellHit,
};

/// `locate` on the sample lattice along x and then along y, in one flat
/// loop: an iteration begins an axis's search, halves it or ends it. One
/// call site of each search function, as the polar foot-point walk takes
/// them (`contour_foot_advance`), so a compiler that inlines them
/// (Chromium's SwiftShader, lavapipe) compiles one search, not one per axis
/// (#465). The same searches in the same order as two `locate` calls, so
/// the same cells.
fn locate_sample_cells(t: vec2<f32>) -> SampleCells {
    var out: SampleCells;
    let columns_are_y = field_flag(FIELD_COLUMNS_ARE_Y);
    var axis = 0u;
    var begun = false;
    var search: CellSearch;
    loop {
        if (axis >= 2u) {
            break;
        }
        let on_x = axis == 0u;
        let base = select(field.y_base, field.x_base, on_x);
        let len = select(field.y_len, field.x_len, on_x);
        if (!begun) {
            let cells = select(select(field.rows, field.cols, columns_are_y),
                select(field.cols, field.rows, columns_are_y), on_x);
            search = locate_begin(base, len, quad_count(cells, LATTICE_SAMPLES), axis,
                select(t.y, t.x, on_x), LATTICE_SAMPLES);
            begun = true;
            continue;
        }
        if (locate_searching(search)) {
            search = locate_step(base, len, axis, LATTICE_SAMPLES, search);
            continue;
        }
        let hit = locate_end(search);
        if (on_x) {
            out.x = hit;
        } else {
            out.y = hit;
        }
        axis = axis + 1u;
        begun = false;
    }
    return out;
}

/// `contour_sample` at the sample-lattice cells `x` and `y` already
/// located: the polar foot-point walk locates them one halving at a time.
fn contour_sample_cells(x: CellHit, y: CellHit) -> ContourSample {
    var out: ContourSample;
    out.hit = false;
    out.z = 0.0;
    out.dz = vec2<f32>(0.0, 0.0);
    out.d2 = 0.0;
    out.z_lo = 0.0;
    out.z_hi = 0.0;
    let columns_are_y = field_flag(FIELD_COLUMNS_ARE_Y);
    if (!x.hit || !y.hit) {
        return out;
    }
    let c = select(x.index, y.index, columns_are_y);
    let r = select(y.index, x.index, columns_are_y);
    // Four direct reads, not two `GridColumnRef`s (see `grid_value_in`).
    let p00 = grid_value(c, r);
    let p10 = grid_value(c + 1u, r);
    let p01 = grid_value(c, r + 1u);
    let p11 = grid_value(c + 1u, r + 1u);
    // One missing corner makes the whole cell unplaceable — a contour through
    // invented data is worse than a gap.
    if (!p00.valid || !p10.valid || !p01.valid || !p11.valid) {
        return out;
    }
    // Bounds validity and stored-value finiteness are separate facts. Inspect
    // both pair lanes by bits before arithmetic so actual NaN/Infinity remains
    // a contour gap on backends that do not preserve IEEE NaN comparisons.
    if (!vec2_f32_is_finite(p00.pair) || !vec2_f32_is_finite(p10.pair)
        || !vec2_f32_is_finite(p01.pair) || !vec2_f32_is_finite(p11.pair)) {
        return out;
    }
    let z00 = p00.pair.x + p00.pair.y;
    let z10 = p10.pair.x + p10.pair.y;
    let z01 = p01.pair.x + p01.pair.y;
    let z11 = p11.pair.x + p11.pair.y;
    if (!f32_is_finite(z00) || !f32_is_finite(z10)
        || !f32_is_finite(z01) || !f32_is_finite(z11)) {
        return out;
    }
    let z_lo = min(min(z00, z10), min(z01, z11));
    let z_hi = max(max(z00, z10), max(z01, z11));
    // `u` runs along the constituent axis (the one the columns are laid out on),
    // `v` within a column — the same convention `grid_value(c, r)` uses.
    let u = select(x.frac, y.frac, columns_are_y);
    let v = select(y.frac, x.frac, columns_are_y);
    if (!f32_is_finite(u) || !f32_is_finite(v)) {
        return out;
    }
    let du0 = z10 - z00;
    let du1 = z11 - z01;
    let dv0 = z01 - z00;
    let dv1 = z11 - z10;
    if (!f32_is_finite(du0) || !f32_is_finite(du1)
        || !f32_is_finite(dv0) || !f32_is_finite(dv1)) {
        return out;
    }
    let low = z00 + du0 * u;
    let high = z01 + du1 * u;
    if (!f32_is_finite(low) || !f32_is_finite(high)) {
        return out;
    }
    let z_delta = high - low;
    let z = low + z_delta * v;
    let dz_du = du0 * (1.0 - v) + du1 * v;
    let dz_dv = dv0 * (1.0 - u) + dv1 * u;
    let d2_num = du1 - du0;
    if (!f32_is_finite(z_delta) || !f32_is_finite(z)
        || !f32_is_finite(dz_du) || !f32_is_finite(dz_dv)
        || !f32_is_finite(d2_num)) {
        return out;
    }
    // (u, v) are cell fractions; the chain rule needs the cell's span in axis
    // `t`. The span may be negative on an inverted axis, which flips the
    // gradient's sign exactly as it should.
    let x_span = x.hi_t - x.lo_t;
    let y_span = y.hi_t - y.lo_t;
    let u_span = select(x_span, y_span, columns_are_y);
    let v_span = select(y_span, x_span, columns_are_y);
    if (!f32_is_finite(u_span) || !f32_is_finite(v_span)
        || u_span == 0.0 || v_span == 0.0) {
        // A zero-width cell (a lone coordinate) has no interior to place a
        // contour in, the same answer the fill gives it.
        return out;
    }
    let dz_dtu = dz_du / u_span;
    let dz_dtv = dz_dv / v_span;
    // The cross term is symmetric in the two axes, so it needs no orientation
    // select: swapping u and v leaves it unchanged.
    let span_product = u_span * v_span;
    if (!f32_is_finite(span_product) || span_product == 0.0) {
        return out;
    }
    let d2 = d2_num / span_product;
    let dz = select(
        vec2<f32>(dz_dtu, dz_dtv),
        vec2<f32>(dz_dtv, dz_dtu),
        columns_are_y,
    );
    if (!vec2_f32_is_finite(dz) || !f32_is_finite(d2)) {
        return out;
    }
    out.z = z;
    out.dz = dz;
    out.d2 = d2;
    out.z_lo = z_lo;
    out.z_hi = z_hi;
    out.hit = true;
    return out;
}

/// An axis-`t` gradient in **pixels**: z units per pixel on each screen axis.
///
/// `t` spans the chart area, NDC spans 2 across it, and `pixel_to_ndc` is one
/// pixel in NDC — so one pixel is `pixel_to_ndc / 2` of `t`.
fn grad_px(dz: vec2<f32>) -> vec2<f32> {
    return dz * transform.pixel_to_ndc * 0.5;
}

// ── Polar lookup (#208) ────────────────────────────────────────────────────
//
// The polar half is `field_polar_lookup`, in `field_polar.wgsl` (and its basic
// twin, #299), which splices with `polar.wgsl` (`polar_unproject`) and
// `sample_validity.wgsl` (the polar clip). The field draw, its pick and the
// contour label anchor pass all locate cells through it.

/// Where a fragment's (or a cursor's) chart-area `t` lands in the field's
/// lookup space, with the lookup `t`'s derivatives per pixel (`jac_x` is
/// `d t.x / d px`, `jac_y` is `d t.y / d px`, in the draw's pixel frame).
struct FieldLookup {
    hit: bool,
    t: vec2<f32>,
    jac_x: vec2<f32>,
    jac_y: vec2<f32>,
};

/// The cell lookup's `t` at chart-area `t` (#208). On a rectangular chart it
/// is `t` itself, one pixel being `pixel_to_ndc / 2` of it. On a polar chart
/// the point is unprojected (`polar_unproject`): outside the outer ring, in
/// the hole or outside the sector it is a miss (`polar_fragment_visible`, the
/// lines' and markers' cut); otherwise its angle value is wrapped into the
/// turn that starts at the grid's low angle boundary on `lattice` and turned
/// into axis `t`, and its radius is the radius axis `t`. So a grid no wider
/// than one turn draws each cell once, where a marker at the same angle
/// draws. The fill, the cell pick, the highlight and the contours all call
/// it, so they agree.
fn field_lookup(t: vec2<f32>, lattice: u32) -> FieldLookup {
    var out: FieldLookup;
    out.hit = true;
    out.t = t;
    out.jac_x = vec2<f32>(transform.pixel_to_ndc.x * 0.5, 0.0);
    out.jac_y = vec2<f32>(0.0, transform.pixel_to_ndc.y * 0.5);
    if (field_flag(FIELD_DIAGONAL)) {
        return field_diagonal_lookup(t, out);
    }
    if (transform.polar_angle.x < 0.5) {
        return out;
    }
    return field_polar_lookup(t, lattice, out);
}

/// The diagonal lookup (#663). The chart point's x is a position `p` and
/// its y a distance `d`, both linear (`Config::validate_diagonal_series`);
/// the cell under it is the one at x `p − d/2` and y `p + d/2`, each as x
/// axis `t`. On a linear axis that is the point's own x `t` moved by
/// `d/2` of the x range in panel units, so only `d` is unprojected. A
/// negative distance (the mirror half) is a miss. Inverted axes need no
/// case: their swapped bounds make the ranges negative.
fn field_diagonal_lookup(t: vec2<f32>, base: FieldLookup) -> FieldLookup {
    var out = base;
    let range_x = (transform.data_max.x - transform.data_min.x)
        + (transform.data_max_lo.x - transform.data_min_lo.x);
    let range_y = (transform.data_max.y - transform.data_min.y)
        + (transform.data_max_lo.y - transform.data_min_lo.y);
    let data_t = (t.y - transform.data_to_panel_offset.y) / transform.data_to_panel_scale.y;
    let d = (transform.data_min.y + transform.data_min_lo.y) + data_t * range_y;
    // `t` per unit of distance, half on each side.
    let k = 0.5 * transform.data_to_panel_scale.x / range_x;
    let half = d * k;
    out.t = vec2<f32>(t.x - half, t.x + half);
    out.hit = d >= 0.0 && f32_is_finite(out.t.x) && f32_is_finite(out.t.y);
    // One pixel along x moves both coordinates alike; along y it moves them
    // apart by the distance it adds.
    let dy = base.jac_y.y / transform.data_to_panel_scale.y * range_y * k;
    out.jac_x = vec2<f32>(base.jac_x.x, base.jac_x.x);
    out.jac_y = vec2<f32>(-dy, dy);
    return out;
}

// The basic twin of `field_polar.wgsl` (#299): the same signature with no
// polar lookup, for a renderer that has drawn no polar chart, so its field
// pipelines do not compile it. A polar chart is never drawn or picked
// through this fragment (`shader_assembly::ShaderSet`).

/// Unreached on a rectangular chart (`field_lookup` tests the polar flag):
/// a miss, so a polar field draws nothing here.
fn field_polar_lookup(t: vec2<f32>, lattice: u32, cartesian: FieldLookup) -> FieldLookup {
    var out = cartesian;
    out.hit = false;
    return out;
}

/// The basic twin of the polar foot-point walk (#453): the same walk
/// state, and a walk that ends at once. Unreached: `contour_foot_begin`
/// starts a walk only on a polar chart, which the basic set never draws.
struct ContourFootWalk {
    q: vec2<f32>,
    /// Foot-point steps taken.
    steps: u32,
    /// Whether the current step has looked `q` up and is searching its cell.
    searching: bool,
    /// `field_lookup`'s point and its per-pixel derivatives.
    lookup_t: vec2<f32>,
    jac_x: vec2<f32>,
    jac_y: vec2<f32>,
    /// The axis being searched, 0 or 1; 2 once both cells are found.
    axis: u32,
    /// Whether `axis`'s search has begun.
    begun: bool,
    x: CellSearch,
    y: CellSearch,
    done: bool,
};

fn contour_foot_walk(q: vec2<f32>) -> ContourFootWalk {
    var out: ContourFootWalk;
    out.q = q;
    out.done = false;
    return out;
}

fn contour_foot_advance(
    chart_t: vec2<f32>,
    walk: ContourFootWalk,
    level: f32,
    reach: f32,
) -> ContourFootWalk {
    var out = walk;
    out.done = true;
    return out;
}

/// A finite f32 by its exponent bits. Every ramp input is checked
/// explicitly: NaN and infinity propagation through arithmetic is not
/// portable in WGSL.
fn ramp_finite(v: f32) -> bool {
    return (bitcast<u32>(v) & 0x7f800000u) != 0x7f800000u;
}

/// `zv` (a hi/lo pair) as a ramp position in `[0, 1]`, or a negative number
/// when it cannot be placed: a non-finite half or sum, a non-positive value
/// on a logarithmic bar, or a degenerate range. `z_min` / `z_max` are the
/// colourbar bounds as hi/lo pairs, already log10 when `log_z`.
///
/// CPU twin: `ColorBarOptions::normalized_z`. "Unplaceable" and "smallest"
/// are different facts, so the miss is reported instead of clamping to an
/// end.
fn ramp_t(zv: vec2<f32>, z_min: vec2<f32>, z_max: vec2<f32>, log_z: bool) -> f32 {
    // Both halves are checked before they are added.
    if (!ramp_finite(zv.x) || !ramp_finite(zv.y)) {
        return -1.0;
    }
    let raw = zv.x + zv.y;
    if (!ramp_finite(raw)) {
        return -1.0;
    }
    if (log_z && raw <= 0.0) {
        return -1.0;
    }
    let is_log = select(0.0, 1.0, log_z);
    // Same shape as `axis_pair_to_t`: the linear form keeps the hi/lo split so
    // a large absolute z still resolves small deltas.
    let linear_num = (zv.x - z_min.x) + (zv.y - z_min.y);
    let log_num = (maybe_log(raw, 1.0) - z_min.x) - z_min.y;
    let span = (z_max.x - z_min.x) + (z_max.y - z_min.y);
    if (!ramp_finite(linear_num) || !ramp_finite(log_num)
        || !ramp_finite(span) || span <= 0.0) {
        return -1.0;
    }
    var numerator = mix(linear_num, log_num, is_log);
    if is_log > 0.5 {
        numerator = log_num;
    }
    let normalized = numerator / span;
    if (!ramp_finite(numerator) || !ramp_finite(normalized)) {
        return -1.0;
    }
    return clamp(normalized, 0.0, 1.0);
}

/// Where `t` falls among `n >= 2` control points: `x` is the lower stop's
/// index as a float, `y` the blend towards the next. Twin of the index and
/// fraction `model::colormap::sample` computes, including the `n - 2` index
/// clamp that lets the last segment own `t = 1`.
fn ramp_segment(t: f32, n: u32) -> vec2<f32> {
    let tc = select(clamp(t, 0.0, 1.0), 0.0, !ramp_finite(t));
    let scaled = tc * f32(n - 1u);
    let index = min(u32(floor(scaled)), n - 2u);
    return vec2<f32>(f32(index), scaled - f32(index));
}

/// The control points `a` (the segment's lower stop) and `b` blended by
/// `frac`, with the exact-endpoint short circuits `colormap::sample` has.
/// `mix` is not used: `a + (b - a) * t` is what the CPU computes, and the two
/// paths have to agree at the ends.
fn ramp_blend(a: vec4<f32>, b: vec4<f32>, frac: f32) -> vec4<f32> {
    if (frac <= 0.0) {
        return a;
    }
    if (frac >= 1.0) {
        return b;
    }
    return a + (b - a) * frac;
}

// The colour a field paints: a cell's value placed on the colourbar ramp,
// continuous or quantized into the bands between the contour levels. The
// heatmap fill and the 3D surface (`surface_mesh/`) colour through these one
// functions, so a surface is coloured exactly as the heatmap of the same grid.
// Needs the field group 2 (`field_grid.wgsl`) and `ramp.wgsl`.

/// One block's portable lookup bounds. CPU twin:
/// `data_render/contour.rs::ContourLookupMetadataGpu` (`#[repr(C)]`, 8 B).
struct ContourLookupMetadata {
    finite_count: u32,
    negative_infinity_count: u32,
};

/// Field-fragment-only lookup metadata. The anchor pipeline shares group 2 but
/// never searches contour levels, so binding 6 is not compute-visible.
@group(2) @binding(6) var<storage, read> contour_lookup_metadata: array<ContourLookupMetadata>;

/// `z` mapped to ramp position, or a negative number when it cannot be placed.
fn z_ramp_t(zv: vec2<f32>) -> f32 {
    return ramp_t(zv, field.z_min, field.z_max, field_flag(FIELD_LOG_Z));
}

const CONTOUR_LEVEL_BLOCK_SIZE: u32 = 32u;

fn contour_level_block_count() -> u32 {
    return (field.level_count + CONTOUR_LEVEL_BLOCK_SIZE - 1u) / CONTOUR_LEVEL_BLOCK_SIZE;
}

fn contour_search_record(sorted_index: u32) -> vec4<f32> {
    return stops[max(field.stop_count, 1u) + sorted_index];
}

/// First sorted position in one block whose value is >= `needle`.
fn contour_lower_bound(block_start: u32, block_len: u32, needle: f32) -> u32 {
    var lo = 0u;
    var hi = block_len;
    while (lo < hi) {
        let mid = lo + (hi - lo) / 2u;
        let value = contour_search_record(block_start + mid).x;
        if (value < needle) {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    return lo;
}

/// First sorted position in one block whose value is > `needle`.
fn contour_upper_bound(block_start: u32, block_len: u32, needle: f32) -> u32 {
    var lo = 0u;
    var hi = block_len;
    while (lo < hi) {
        let mid = lo + (hi - lo) / 2u;
        let value = contour_search_record(block_start + mid).x;
        if (value <= needle) {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    return lo;
}

/// Ramp position quantized into the bands between the contour levels.
///
/// The band index is how many levels `z` reaches. Each 32-entry source-order
/// block has a sorted lookup copy, so this is at most 32 binary searches for the
/// 1024-level ceiling. The original list remains untouched. The band's colour
/// is the ramp at its own midpoint, so `n` levels give `n + 1` flat bands and
/// none is an endpoint colour. Levels are compared in data units.
fn band_t(raw: f32) -> f32 {
    var reached = 0u;
    for (var block = 0u; block < contour_level_block_count(); block = block + 1u) {
        let start = block * CONTOUR_LEVEL_BLOCK_SIZE;
        let metadata = contour_lookup_metadata[block];
        reached = reached + metadata.negative_infinity_count
            + contour_upper_bound(start, metadata.finite_count, raw);
    }
    return (f32(reached) + 0.5) / f32(field.level_count + 1u);
}

/// The declaration-order mask of block `block`'s levels that can reach a
/// fragment whose value spans `search_lo..=search_hi`: one binary search
/// per bound over the block's sorted lookup copy. A single mask restores
/// the block's declaration order, which preserves duplicate-level colour
/// and source-over behaviour without walking all 32 levels when only a few
/// can reach the fragment. The heatmap and the triangle mesh contours
/// (#210) search through this one function.
fn contour_block_candidates(block: u32, search_lo: f32, search_hi: f32) -> u32 {
    let start = block * CONTOUR_LEVEL_BLOCK_SIZE;
    let count = contour_lookup_metadata[block].finite_count;
    let first = contour_lower_bound(start, count, search_lo);
    let last = contour_upper_bound(start, count, search_hi);
    var candidates = 0u;
    for (var sorted = first; sorted < last; sorted = sorted + 1u) {
        let record = contour_search_record(start + sorted);
        let original = u32(record.y) - start;
        candidates = candidates | (1u << original);
    }
    return candidates;
}

fn vec4_f32_is_finite(v: vec4<f32>) -> bool {
    return vec2_f32_is_finite(v.xy) && vec2_f32_is_finite(v.zw);
}

/// The stroke colour of contour level `i`, premultiplied.
///
/// A level past the end of the table takes the last entry rather than nothing:
/// the host writes one entry per level, and a short table is a mismatch to draw
/// through with the last declared colour, not a reason to drop the contour.
fn level_color(i: u32) -> vec4<f32> {
    if (field.level_color_count == 0u) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    return level_colors[min(i, field.level_color_count - 1u)];
}

/// What the contour strokes paint at a fragment: the composited colour and
/// the declaration index of the topmost level painted there, or
/// `0xffffffff` where none is. The draw takes the colour; a 3D chart's
/// floor ID pick (`fs_floor_contour_pick`) the level, so the two agree.
struct ContourPaint {
    color: vec4<f32>,
    level: u32,
};

fn contour_paint_none() -> ContourPaint {
    var out: ContourPaint;
    out.color = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    out.level = 0xffffffffu;
    return out;
}

/// `paint` with level `i`'s stroke composited over it at the unclamped
/// coverage `coverage` (half the width minus the distance plus half a
/// pixel); a level painted at half coverage or more becomes the topmost.
fn contour_level_over(paint: ContourPaint, i: u32, coverage: f32) -> ContourPaint {
    var out = paint;
    let cov = clamp(coverage, 0.0, 1.0);
    if (!f32_is_finite(coverage) || !f32_is_finite(cov) || cov <= 0.0) {
        return out;
    }
    let c = level_color(i) * cov;
    let composited = c + paint.color * (1.0 - c.a);
    if (!vec4_f32_is_finite(c) || !vec4_f32_is_finite(composited)) {
        return out;
    }
    out.color = composited;
    if (cov >= 0.5) {
        out.level = i;
    }
    return out;
}

/// The colourmap at `t`. Twin of `model::colormap::sample` through the shared
/// `ramp_segment` / `ramp_blend`; only the stop lookup is this shader's.
fn ramp(t: f32) -> vec4<f32> {
    let n = field.stop_count;
    if (n == 0u) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    if (n == 1u) {
        return stops[0];
    }
    let segment = ramp_segment(t, n);
    let index = u32(segment.x);
    return ramp_blend(stops[index], stops[index + 1u], segment.y);
}

/// The value the fill shades from its samples: the cell's value, or the
/// bilinear blend of the four, with `placeable` false where it paints
/// `nan_color` instead (a bounds miss, a non-finite value or blend).
struct FieldFillValue {
    placeable: bool,
    z: vec2<f32>,
    /// `z_ramp_t(z)`; negative is unplaceable.
    t: f32,
};

fn field_fill_value(z00: GridValue, z10: GridValue, z01: GridValue,
    z11: GridValue, fc: f32, fr: f32) -> FieldFillValue {
    var out = field_fill_sample(z00, z10, z01, z11, fc, fr);
    if (!out.placeable) {
        return out;
    }
    out.t = z_ramp_t(out.z);
    // Unplaceable on the colourbar: `nan_color` as well.
    out.placeable = out.t >= 0.0;
    return out;
}

/// The shaded value before the colourbar: the located cell's pair, or the
/// bilinear blend of the four surrounding sample points when interpolated;
/// `placeable` is false for a bounds miss or a non-finite value, `t` is
/// left at -1.
fn field_fill_sample(z00: GridValue, z10: GridValue, z01: GridValue,
    z11: GridValue, fc: f32, fr: f32) -> FieldFillValue {
    var out: FieldFillValue;
    out.placeable = false;
    out.z = vec2<f32>(0.0, 0.0);
    out.t = -1.0;
    var z: vec2<f32>;
    if (field_flag(FIELD_INTERPOLATED)) {
        // Bilinear over the four surrounding sample points. Done on the axis
        // `t` fractions, so on a logarithmic axis the interpolation is in
        // screen space, matching the weak nonlinearity of common plotting tools.
        // Bounds misses and actual non-finite data are both unplaceable, but
        // they remain distinct until this consumer applies the paint policy.
        if (!z00.valid || !z10.valid || !z01.valid || !z11.valid) {
            return out;
        }
        if (!vec2_f32_is_finite(z00.pair) || !vec2_f32_is_finite(z10.pair)
            || !vec2_f32_is_finite(z01.pair) || !vec2_f32_is_finite(z11.pair)) {
            return out;
        }
        let low = z00.pair + (z10.pair - z00.pair) * fc;
        let high = z01.pair + (z11.pair - z01.pair) * fc;
        if (!vec2_f32_is_finite(low) || !vec2_f32_is_finite(high)) {
            return out;
        }
        z = low + (high - low) * fr;
        if (!vec2_f32_is_finite(z)) {
            return out;
        }
    } else {
        let sample = z00;
        if (!sample.valid) {
            return out;
        }
        z = sample.pair;
    }
    out.z = z;
    out.placeable = true;
    return out;
}

/// One channel of an image at the located cell (`FIELD_RGB`, #139, #662):
/// channel `k`'s table, `k · image.x` entries on, shaded as the fill's
/// value is (flat or bilinear), mapped linearly from its window (`levels`
/// `4k..4k + 4`, the f32 pairs of its two ends) to 0..1 and clamped.
/// `placeable` is false where any read is unplaceable.
fn field_image_channel(c: u32, r: u32, fc: f32, fr: f32, k: u32) -> FieldFillValue {
    let offset = k * field.image.x;
    let column0 = grid_column_in(c, offset);
    let column1 = grid_column_in(c + 1u, offset);
    var v = field_fill_sample(
        grid_column_value(column0, r),
        grid_column_value(column1, r),
        grid_column_value(column0, r + 1u),
        grid_column_value(column1, r + 1u),
        fc,
        fr,
    );
    // A flat sample is placeable before the ramp reads it; a missing
    // value (a non-finite one) adds nothing and picks nothing.
    if (!v.placeable || !vec2_f32_is_finite(v.z)) {
        v.placeable = false;
        return v;
    }
    let w = 4u * k;
    let lo = levels[w] + levels[w + 1u];
    let span = (levels[w + 2u] - levels[w]) + (levels[w + 3u] - levels[w + 1u]);
    v.t = clamp((v.z.x + v.z.y - lo) / span, 0.0, 1.0);
    return v;
}

/// The premultiplied colour of an image at the located cell: each drawn
/// channel (`image.z` of them) adds its colour (`level_colors[k].rgb`)
/// times its windowed value raised to its gamma (`level_colors[k].a`), the
/// sum clamped to 1, at `field.opacity`. Where a channel has no value, an
/// RGB image (`image.w` = 1) paints nothing and a channel image adds
/// nothing; a cell where no channel has a value paints nothing.
fn field_image_color(c: u32, r: u32, fc: f32, fr: f32) -> vec4<f32> {
    var rgb = vec3<f32>(0.0);
    var any = false;
    for (var k = 0u; k < field.image.z; k = k + 1u) {
        let v = field_image_channel(c, r, fc, fr, k);
        if (!v.placeable) {
            if (field.image.w != 0u) {
                return vec4<f32>(0.0);
            }
            continue;
        }
        any = true;
        let tint = level_colors[k];
        var t = v.t;
        // `pow` is undefined at 0 on some backends; 0 stays 0.
        if (tint.a != 1.0 && t > 0.0) {
            t = pow(t, tint.a);
        }
        rgb = rgb + tint.rgb * t;
    }
    if (!any) {
        return vec4<f32>(0.0);
    }
    return vec4<f32>(min(rgb, vec3<f32>(1.0)) * field.opacity, field.opacity);
}

/// Whether an image paints at the located cell: the opacity positive and
/// every channel (an RGB image) or any channel (a channel image)
/// placeable.
fn field_image_paints(c: u32, r: u32, fc: f32, fr: f32) -> bool {
    if (!(field.opacity > 0.0)) {
        return false;
    }
    let every = field.image.w != 0u;
    var any = false;
    for (var k = 0u; k < field.image.z; k = k + 1u) {
        let placeable = field_image_channel(c, r, fc, fr, k).placeable;
        if (every && !placeable) {
            return false;
        }
        any = any || placeable;
    }
    return any;
}

// Resident storage and bounded replay share all final field colour arithmetic.
// `nan_color` is the premultiplied colour of an unplaceable sample.
fn field_fill_color(z00: GridValue, z10: GridValue, z01: GridValue,
    z11: GridValue, fc: f32, fr: f32, nan_color: vec4<f32>) -> vec4<f32> {
    return field_value_color(field_fill_value(z00, z10, z01, z11, fc, fr), nan_color);
}

/// A shaded value `z` placed on the colourbar: unplaceable where `z` is
/// not finite or the ramp cannot place it. The triangle mesh (#210) shades
/// its barycentric blend through this, the heatmap its cell's value or
/// bilinear blend through `field_fill_value`.
fn field_placed_value(z: vec2<f32>) -> FieldFillValue {
    var out: FieldFillValue;
    out.placeable = false;
    out.z = z;
    out.t = -1.0;
    if (!vec2_f32_is_finite(z)) {
        return out;
    }
    out.t = z_ramp_t(z);
    out.placeable = out.t >= 0.0;
    return out;
}

/// The premultiplied colour of a shaded value: the ramp (continuous or
/// banded) at the fill's opacity, or `nan_color` where it is unplaceable.
/// The heatmap and the triangle mesh colour through this one function.
fn field_value_color(v: FieldFillValue, nan_color: vec4<f32>) -> vec4<f32> {
    if (v.placeable && field_flag(FIELD_BANDS)) {
        return field_ramp_color(band_t(v.z.x + v.z.y));
    }
    return field_continuous_color(v, nan_color);
}

/// [`field_value_color`] without bands: the value's own ramp position. A
/// compute entry calls this one, as it cannot bind the band lookup table
/// (see `field_fill_paints`); the vector export's cell emit (#792) refuses
/// a banded fill.
fn field_continuous_color(v: FieldFillValue, nan_color: vec4<f32>) -> vec4<f32> {
    if (!v.placeable) {
        // `nan_color`, already premultiplied by the caller. Not multiplied by
        // `opacity` — that multiplies the *ramp*'s alpha.
        return nan_color;
    }
    return field_ramp_color(v.t);
}

/// The ramp's colour at `position`, times the fill's opacity, premultiplied.
fn field_ramp_color(position: f32) -> vec4<f32> {
    let color = ramp(position);
    let alpha = color.a * field.opacity;
    return vec4<f32>(color.rgb * alpha, alpha);
}

/// Whether the fill paints anything where it shades `v`: `nan_color`'s alpha
/// for an unplaceable value, else the ramp's alpha times the opacity. The
/// band position needs the contour lookup table, which the pick cannot bind
/// (it would put the anchor pass over the storage-binding limit), so a band
/// fill answers with the opacity alone: a transparent ramp stop under
/// `FillMode::Bands` still picks.
fn field_fill_paints(v: FieldFillValue, nan_color: vec4<f32>) -> bool {
    if (!v.placeable) {
        return nan_color.a > 0.0;
    }
    if (field_flag(FIELD_BANDS)) {
        return field.opacity > 0.0;
    }
    return ramp(v.t).a * field.opacity > 0.0;
}

// The typed data pick's query (`gpu_data_pick.rs::DataPickQueryGpu`, 80 B);
// each primitive reads the lanes it needs.
struct DataPickQuery {
    // xy = cursor NDC, zw = cursor axis-t.
    cursor_ndc_t: vec4<f32>,
    // x = max distance px; bar: y = scaled bar gap px, z = bar width ratio;
    // field: z = contour width px.
    limits: vec4<f32>,
    // x = flags, y = source paint order; bar: z = item count,
    // w = orientation.
    data: vec4<u32>,
    // bar: x = edge-column f32 lane base, y = value-column lane base,
    // z = global bin offset.
    bases: vec4<u32>,
    // bar: xy = histogram baseline (hi, lo).
    baseline: vec4<f32>,
};

// Thirty-two bytes, byte-for-byte with Rust's `DataPickCandidateGpu`.
struct DataPickCandidate {
    valid: u32,
    paint_order: u32,
    kind: u32,
    index0: u32,
    index1: u32,
    index2: u32,
    distance_px: f32,
    primitive_order: u32,
};

// The highlight of a selected datum (`selection.rs::DataSelectionGpu`).
struct DataSelection {
    color_premul: vec4<f32>,
    // x = cell outline width, y = selected contour extra width.
    metrics: vec4<f32>,
    // x = kind, y/z/w = kind-specific indices.
    indices: vec4<u32>,
};

// Mask source samples explicitly: NaN/Inf clipping is not portable in WGSL.
// Logarithmic coordinate domains exclude nonpositive samples, while bars and
// errorbar extents retain their separate baseline/clipping rules.
fn sample_finite(v: f32) -> bool {
    return (bitcast<u32>(v) & 0x7f800000u) != 0x7f800000u;
}

// Ternary: every component finite and non-negative, their sum positive.
// Any other sample has no place in the triangle: it is not drawn and a line
// breaks there, so nothing needs a fragment clip.
fn ternary_sample_valid(xv: vec2<f32>, yv: vec2<f32>, cv: vec2<f32>) -> bool {
    let x = xv.x + xv.y;
    let y = yv.x + yv.y;
    let c = cv.x + cv.y;
    return sample_finite(xv.x) && sample_finite(xv.y)
        && sample_finite(yv.x) && sample_finite(yv.y)
        && sample_finite(cv.x) && sample_finite(cv.y)
        && sample_finite(x) && sample_finite(y) && sample_finite(c)
        && x >= 0.0 && y >= 0.0 && c >= 0.0 && x + y + c > 0.0;
}

fn sample_valid(t: Transform, xv: vec2<f32>, yv: vec2<f32>) -> bool {
    let x = xv.x + xv.y;
    let y = yv.x + yv.y;
    // Non-short-circuit `&` / `|`: every test is pure, so the result is
    // the `&&` chain's, but straight-line code. Software compilers
    // (SwiftShader) slow down sharply on the nested branches a long `&&`
    // chain becomes, once inlined into a picker loop (#363).
    var ok = sample_finite(xv.x) & sample_finite(xv.y);
    ok = ok & sample_finite(yv.x) & sample_finite(yv.y);
    ok = ok & sample_finite(x) & sample_finite(y);
    ok = ok & ((t.scale_log.x == 0.0) | (x > 0.0));
    ok = ok & ((t.scale_log.y == 0.0) | (y > 0.0));
    ok = ok & ((t.scale_prob.x < 0.5) | prob_in_domain(xv, t.scale_prob.x));
    ok = ok & ((t.scale_prob.y < 0.5) | prob_in_domain(yv, t.scale_prob.y));
    return ok & polar_sample_valid(t, xv, yv);
}

// Polar clip. The transform is vertex-visible only, so the vertex stage hands
// the fragment stage the fragment's offset from the centre in pixels
// (interpolated from the corner's NDC) and the bounds as flat varyings; the
// fragment discards outside the outer ring, inside the hole and outside the
// sector, cutting a primitive at the edge the way the data-area scissor cuts
// a rectangular chart. A rectangular chart passes a zero flag.
fn polar_clip_offset(t: Transform, ndc: vec2<f32>) -> vec2<f32> {
    let center = (t.data_to_panel_offset + t.data_to_panel_scale * 0.5) * 2.0 - 1.0;
    return (ndc - center) / t.pixel_to_ndc;
}

// (flag, outer radius px, inner radius px, sector flag)
fn polar_clip_limits(t: Transform) -> vec4<f32> {
    let p = t.polar_angle;
    let e = t.polar_extent;
    return vec4<f32>(p.x, e.w, e.w * p.w, select(0.0, 1.0, e.y > e.x));
}

// (zero angle rad, radians per angle unit signed by the direction, sector
// start, sector end in angle units)
fn polar_clip_sector(t: Transform) -> vec4<f32> {
    let p = t.polar_angle;
    let e = t.polar_extent;
    return vec4<f32>(p.y, p.z, e.x, e.y);
}


// ── 3D projection (group 3, binding 4) ──────────────────────────────────────
//
// A 3D chart (`Config.view_3d`) places a point by its three axis fractions
// `t` (x on `bottom_x`, y on `left_y`, z on `right_y`), each `0..=1` inside
// the box, and projects them through the panel's camera. The matrix is
// `Config::view_matrix` composed on the host with the map from chart pixels
// to the clip space of the target being drawn, so every draw, the ID pick
// and the CPU decorations project through one camera. This is the
// projection layer a later 3D vector glyph reuses (rule 9): it replaces
// `vector/project_cartesian2d.wgsl` alone.
//
// CPU twin: `data_render/surface_mesh.rs::View3dGpu` (`#[repr(C)]`, 240 B).
struct View3d {
    /// Box `t` to the clip space of the panel composite target.
    view_proj: mat4x4<f32>,
    /// Box `t` to the clip space of the frame target (the live highlight).
    view_proj_live: mat4x4<f32>,
    /// `right_y`'s range as `(hi, lo)` pairs, log10 already taken on a
    /// logarithmic axis.
    z_min: vec2<f32>,
    z_max: vec2<f32>,
    /// x: 1 for a logarithmic z axis; y: 1 for a perspective camera;
    /// z: output pixels per box half-diagonal (the material's scale).
    flags: vec4<f32>,
    /// The box's half extents (its half-diagonal is 1).
    half_extents: vec4<f32>,
    /// The unit direction from the box towards the eye, in box space.
    eye: vec4<f32>,
    /// The unit direction towards the light, in box space.
    light: vec4<f32>,
    /// The depth cue (#564, `depth_cue.wgsl`): the box's near and far ends
    /// as linear view depth, the fade's start fraction and its strength at
    /// the far end (0: off).
    cue: vec4<f32>,
    /// The cue's premultiplied colour (rgb) and the perspective depth's
    /// linearization constant (w, `view_depth.wgsl`; 0 orthographic).
    cue_color: vec4<f32>,
};

@group(3) @binding(4) var<uniform> view3d: View3d;

/// The axis fraction of an x (0) or y (1) value: the chart's axis range,
/// not the panel placement the flat draws add.
fn view3d_axis_t(pair: vec2<f32>, axis: u32) -> f32 {
    if (axis == 0u) {
        return axis_pair_to_t(pair, transform.data_min.x, transform.data_max.x, transform.data_min_lo.x, transform.data_max_lo.x, transform.scale_log.x, 0.0, 1.0, 0.0, no_cuts());
    }
    return axis_pair_to_t(pair, transform.data_min.y, transform.data_max.y, transform.data_min_lo.y, transform.data_max_lo.y, transform.scale_log.y, 0.0, 1.0, 0.0, no_cuts());
}

/// The axis fraction of a height on `right_y`.
fn view3d_z_t(pair: vec2<f32>) -> f32 {
    return axis_pair_to_t(pair, view3d.z_min.x, view3d.z_max.x, view3d.z_min.y, view3d.z_max.y, view3d.flags.x, 0.0, 1.0, 0.0, no_cuts());
}

/// Clip position of box point `t` in the composite target, with depth.
fn project_box(t: vec3<f32>) -> vec4<f32> {
    return view3d.view_proj * vec4<f32>(t, 1.0);
}

/// Clip position of box point `t` moved `radius_px` output pixels towards
/// the eye: the depth of the front of a ball of that radius at `t`. A 3D
/// marker is drawn at the front of a ball of its radius and a stroke at
/// the front of a tube of its half width (#132), so each is in front of a
/// surface it sits on by its radius and a marker in front of its own stroke
/// by the difference; the mark's screen place is the centre's.
fn project_box_front(t: vec3<f32>, radius_px: f32) -> vec4<f32> {
    let shift = view3d.eye.xyz * (radius_px / view3d.flags.z) / (2.0 * view3d.half_extents.xyz);
    return project_box(t + shift);
}

/// The clip position `clip` of a point at the depth of `front`.
fn clip_at_depth(clip: vec4<f32>, front: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(clip.xy, front.z / front.w * clip.w, clip.w);
}

/// Clip position of box point `t` in the frame target.
fn project_box_live(t: vec3<f32>) -> vec4<f32> {
    return view3d.view_proj_live * vec4<f32>(t, 1.0);
}

/// Box space: `t` centred and scaled to the box's half extents.
fn box_space_point(t: vec3<f32>) -> vec3<f32> {
    return (t * 2.0 - vec3<f32>(1.0)) * view3d.half_extents.xyz;
}

/// Whether box point `t` is inside the box: fragments outside it (a height
/// past the z axis range) are discarded, the 3D form of the data-area clip.
fn box_visible(t: vec3<f32>) -> bool {
    let e = 1e-4;
    return all(t >= vec3<f32>(-e)) && all(t <= vec3<f32>(1.0 + e));
}

/// The box point of a sample of three columns (x, y and the height z of a
/// scatter or line series' `z_column`, #132).
fn view3d_point_t(xv: vec2<f32>, yv: vec2<f32>, zv: vec2<f32>) -> vec3<f32> {
    return vec3<f32>(view3d_axis_t(xv, 0u), view3d_axis_t(yv, 1u), view3d_z_t(zv));
}

/// Whether a sample of three columns is drawn on a 3D chart: a valid flat
/// sample, a finite height (positive on a logarithmic z axis) and a box
/// point inside the box. A sample outside the box is not drawn and a line
/// breaks there, the 3D form of the data-area clip for a point primitive.
fn view3d_point_valid(t: Transform, xv: vec2<f32>, yv: vec2<f32>, zv: vec2<f32>) -> bool {
    let z = zv.x + zv.y;
    return sample_valid(t, xv, yv)
        && sample_finite(zv.x) && sample_finite(zv.y) && sample_finite(z)
        && (view3d.flags.x == 0.0 || z > 0.0)
        && box_visible(view3d_point_t(xv, yv, zv));
}

/// The ID the 1×1 pick writes for this series: its pick slot plus one,
/// carried in `flags.w` by every 3D pick bind group.
fn view3d_pick_id() -> u32 {
    return u32(view3d.flags.w);
}

// The shared surface material of bars, boxes and sectors (SHADER_COMMON.md
// §5.9). Rust twin of the struct and constants: `data_render::MaterialGpu`
// and the `MATERIAL_*` constants in `data_render/style.rs`.
const MATERIAL_FLAT: u32 = 0u;
const MATERIAL_MATTE: u32 = 1u;
const MATERIAL_CERAMIC: u32 = 2u;
const MATERIAL_BRUSHED_METAL: u32 = 3u;
const MATERIAL_PAPER: u32 = 4u;
const MATERIAL_WOOD: u32 = 5u;
const MATERIAL_SATIN_METAL: u32 = 6u;
const MATERIAL_TOON: u32 = 7u;
const MATERIAL_ENAMEL: u32 = 8u;
const MATERIAL_HATCH: u32 = 9u;
const MATERIAL_PEARL: u32 = 10u;
// The luminance below which Hatch's stripes lighten the fill (#790).
const MATERIAL_HATCH_DARK: f32 = 0.2;
struct Material {
    params: vec4<f32>, // kind, roughness, texture strength, texture scale
    finish: vec4<f32>, // gloss, seed, texture angle (radians), emphasis brightness
};
fn hash(p:vec2<f32>)->f32 { return fract(sin(dot(p,vec2(127.1,311.7)))*43758.5453); }
fn noise(p:vec2<f32>)->f32 { let i=floor(p);let f=fract(p);let u=f*f*(3.0-2.0*f);return mix(mix(hash(i),hash(i+vec2(1.0,0.0)),u.x),mix(hash(i+vec2(0.0,1.0)),hash(i+1.0),u.x),u.y); }
// Continuous solid noise: rough surfaces must vary in z on an extruded wall, not
// repeat a top-plane sample down its entire height. No face UV seams.
fn material_noise(p: vec3<f32>) -> f32 {
    let z=floor(p.z);let f=fract(p.z);let blend=f*f*(3.0-2.0*f);
    return mix(noise(p.xy+z*vec2(37.0,91.0)),noise(p.xy+(z+1.0)*vec2(37.0,91.0)),blend);
}
fn material_band(p: vec3<f32>,frequency: vec3<f32>,pixels: f32) -> f32 {
    // Keep coordinates fixed in object space. Fade frequencies that cannot be
    // resolved at this output size/angle instead of changing the pattern scale.
    let cycles=max(max(frequency.x,frequency.y),frequency.z)/max(pixels,1.0);
    let resolved=1.0-smoothstep(0.3,0.85,cycles);
    return (material_noise(p*frequency)-0.5)*resolved;
}
// The lit color of a surface point. `p` is the object-space point (one unit
// is `pixels` output pixels: the sector radius, or `BAR_UNIT_PX` for a bar;
// `scale` output pixels are one logical pixel),
// `n` the unit normal, `view` the unit direction to the viewer and `light`
// the unit direction to the light. The function turns `p` by the texture
// angle and scales it by the texture scale. `tangent` is the unit brush
// direction of BrushedMetal and SatinMetal on the surface, and `brush` their
// (across, along) brush coordinates: the noise runs at a pixel-limited
// frequency across the brush and at `brush.y` along it. It is the material's
// texture (`material_texture`) lit by `material_light`.
fn material_surface(m: Material,color: vec3<f32>,p: vec3<f32>,n: vec3<f32>,view: vec3<f32>,light: vec3<f32>,tangent: vec3<f32>,brush: vec2<f32>,pixels: f32,scale: f32) -> vec3<f32> {
    return material_light(m,material_texture(m,color,p,n,view,brush,pixels,scale),n,view,light,tangent);
}
// The material's texture over `color`: the grain, streaks, fibres and
// hatching each kind varies the base colour by, at the object-space point
// `p` (as `material_surface` takes it, with `pixels` and `scale`). Flat and
// the untextured kinds return `color`.
fn material_texture(m: Material,color: vec3<f32>,p: vec3<f32>,n: vec3<f32>,view: vec3<f32>,brush: vec2<f32>,pixels: f32,scale: f32) -> vec3<f32> {
    let kind=u32(m.params.x);
    if kind==MATERIAL_FLAT { return color; }
    let ca=cos(m.finish.z);let sa=sin(m.finish.z);
    let uv=vec2(p.x*ca-p.y*sa,p.x*sa+p.y*ca)*m.params.w;
    let grain=noise(uv*90.0+vec2(m.finish.y));
    var base=color;
    if kind==MATERIAL_CERAMIC {
        base*=1.0+(noise(uv*7.0)-0.5)*m.params.z*0.1;
    }
    if kind==MATERIAL_BRUSHED_METAL || kind==MATERIAL_SATIN_METAL {
        // Size-dependent frequency is filtered before pixel-scale aliasing.
        let frequency=min(450.0*m.params.w,pixels*0.4);
        let streak=noise(vec2(brush.x*frequency,brush.y));
        base*=0.95+(streak-0.5)*m.params.z*select(0.16,0.035,kind==MATERIAL_SATIN_METAL);
    }
    if kind==MATERIAL_PAPER {
        let q=vec3(uv,p.z*m.params.w)+vec3(m.finish.y);
        let resolution=pixels*max(abs(dot(n,view)),0.08)/m.params.w;
        let paper_grain=material_band(q,vec3(90.0),resolution);
        let fibres=material_band(q,vec3(32.0,90.0,80.0),resolution);
        let pulp=material_band(q,vec3(22.0),resolution);
        base*=1.0+m.params.z*(paper_grain*0.14+fibres*0.045+pulp*0.012);
    }
    if kind==MATERIAL_WOOD {
        // Unpatterned, rough plywood: irregular fine fibres, not decorative
        // annual rings. Object-space z varies the grain along the wall
        // height and shares the same surface treatment with the top face.
        let q=vec3(uv,p.z*m.params.w)+vec3(m.finish.y);
        let resolution=pixels*max(abs(dot(n,view)),0.08)/m.params.w;
        let fibres=material_band(q,vec3(72.0,85.0,90.0),resolution);
        let fine=material_band(q,vec3(150.0,125.0,135.0),resolution);
        let pores=material_band(q,vec3(22.0,28.0,24.0),resolution);
        base*=1.0+m.params.z*(fibres*0.22+fine*0.10+pores*0.04);
    }
    if kind==MATERIAL_HATCH {
        // The limit that keeps the stripes apart reads the unit in logical
        // pixels, so an export at any scale has the screen's stripes (#790).
        let frequency=min(45.0*m.params.w,pixels/max(scale,0.0001)*0.15);
        let hatch=smoothstep(0.15,0.4,abs(sin((uv.x+uv.y)*frequency)));
        let amount=(1.0-hatch)*m.params.z*0.35;
        // A stripe darkens a light fill and lightens a dark one, where
        // darkening cannot show (#790).
        let dark=dot(color,vec3(0.2126,0.7152,0.0722))<MATERIAL_HATCH_DARK;
        base=select(base*(1.0-amount),base+(vec3(1.0)-base)*amount,dark);
    }
    if kind==MATERIAL_MATTE { base*=1.0+(grain-0.5)*m.params.z*0.08; }
    return base;
}
// The mean of the factor `material_texture` multiplies the base colour by:
// what a draw that leaves the texture out multiplies its base by to keep the
// material's average colour. Only the metals' brushed streaks do not
// average to 1 (they darken by 5%).
fn material_texture_mean(m: Material) -> f32 {
    let kind=u32(m.params.x);
    return select(1.0,0.95,kind==MATERIAL_BRUSHED_METAL || kind==MATERIAL_SATIN_METAL);
}
// The material's lighting of `base` (its colour, textured or not): the
// diffuse level, the specular highlight and the pearl's sheen of each kind,
// as `material_surface` lights its texture. Flat is unlit.
fn material_light(m: Material,base_color: vec3<f32>,n: vec3<f32>,view: vec3<f32>,light: vec3<f32>,tangent: vec3<f32>) -> vec3<f32> {
    let kind=u32(m.params.x);
    if kind==MATERIAL_FLAT { return min(base_color+vec3(m.finish.w),vec3(1.0)); }
    let l=light;let half_dir=normalize(l+view);
    let diffuse=max(dot(n,l),0.0);
    var base=base_color;
    var spec=0.0;
    var lighting=0.32+0.68*diffuse;
    if kind==MATERIAL_CERAMIC {
        spec=pow(max(dot(n,half_dir),0.0),mix(120.0,12.0,m.params.y))*m.finish.x;
    }
    if kind==MATERIAL_BRUSHED_METAL || kind==MATERIAL_SATIN_METAL {
        let nh=max(dot(n,half_dir),0.0);
        let th=dot(tangent,half_dir);
        let bitangent=normalize(cross(n,tangent)+vec3(0.00001,0.0,0.0));
        let bh=dot(bitangent,half_dir);
        let stretch=mix(0.15,0.35,m.params.y);
        spec=exp(-(th*th/(stretch*stretch)+bh*bh/0.65)/max(nh*nh,0.01))*m.finish.x*0.8;
        lighting=0.45+0.55*diffuse;
    }
    if kind==MATERIAL_PAPER {
        lighting=0.8+0.2*diffuse;
    }
    if kind==MATERIAL_WOOD {
        lighting=0.7+0.3*diffuse;
        spec=pow(max(dot(n,half_dir),0.0),mix(48.0,8.0,m.params.y))*m.finish.x*0.025*(1.0-m.params.y);
    }
    if kind==MATERIAL_TOON { lighting=select(select(0.5,0.76,diffuse>0.3),1.0,diffuse>0.7); }
    if kind==MATERIAL_ENAMEL {
        spec=pow(max(dot(n,half_dir),0.0),mix(180.0,22.0,m.params.y))*m.finish.x;
        lighting=0.65+0.35*diffuse;
    }
    if kind==MATERIAL_PEARL {
        let fresnel=pow(1.0-max(dot(n,view),0.0),3.0);
        let pearl=0.5+0.5*cos(vec3(0.0,2.1,4.2)+dot(n,view)*9.0);
        base=mix(base,pearl,fresnel*m.params.z*0.25);
        spec=pow(max(dot(n,half_dir),0.0),32.0)*m.finish.x;
    }
    let metal=kind==MATERIAL_BRUSHED_METAL || kind==MATERIAL_SATIN_METAL;
    return clamp(base*lighting+vec3(m.finish.w)+mix(vec3(spec),base*spec,select(0.0,0.7,metal)),vec3(0.0),vec3(1.0));
}

// The radial sector: its storage layout and the ray-marched solid that the
// radial draw shades and the radial pick picks (SHADER_COMMON.md §5.12).
// Spliced after `material.wgsl` into the draw module (`radial.wgsl`) and the
// pick module (`radial_pick.wgsl`), so both march the same sector.
struct Sector {
    geometry: vec4<f32>, // center.xy, radius, inner radius
    arc: vec4<f32>, // start, span, tilt, depth
    color: vec4<f32>,
    material: Material, // SHADER_COMMON.md §5.9
    detail: vec4<f32>, // explode, angular gap, bevel, reserved (0)
    rounding: vec4<f32>, // inner corner, outer corner, vertical lift, reserved (0)
    outline: vec4<f32>, // rim, separators, emphasis amount, physical width
    outline_color: vec4<f32>,
    // display scale (output pixels per logical pixel, #790), reserved (0),
    // inside-label flag, inside-label lift: how far
    // the lifted top face moves up the screen in physical pixels, computed once
    // on the CPU where the sector is built (radial_layout.rs); the moving
    // inside glyphs are sampled that far below the pixel
    effects: vec4<f32>,
    light: vec4<f32>, // direction.xyz, shadow enabled
    // The top face's fill pattern and its colour (#790, §5.37).
    pattern: vec4<f32>,
    pattern_color: vec4<f32>,
};
const TAU: f32 = 6.28318530718;
struct Hit { t: f32, p: vec3<f32>, n: vec3<f32> };
// Rounded intersections round the actual sector footprint, including its walls.
// The pick module picks with these same functions; the CPU twin in
// tests/support/cpu_twin.rs follows them for the pick agreement test.
fn round_intersection(a: f32,b: f32,r: f32) -> f32 {
    if r < 0.000001 { return max(a,b); }
    return min(-r,max(a,b))+length(max(vec2(r+a,r+b),vec2(0.0)));
}
fn edges(p: vec2<f32>,s: Sector) -> vec3<f32> {
    let r=length(p);
    if s.arc.y>=TAU-0.00001 { return vec3(r-1.0,select(-10.0,s.geometry.w-r,s.geometry.w>0.0),-10.0); }
    let a=s.arc.x+s.detail.y*0.5;
    let b=s.arc.x+s.arc.y-s.detail.y*0.5;
    let da=dot(p,vec2(sin(a),-cos(a)));
    let db=dot(p,vec2(-sin(b),cos(b)));
    return vec3(r-1.0,select(-10.0,s.geometry.w-r,s.geometry.w>0.0),select(min(da,db),max(da,db),b-a<=TAU*0.5));
}
fn footprint(p: vec2<f32>,s: Sector) -> f32 {
    var d=edges(p,s);
    if s.arc.y>=TAU-0.00001 { return max(d.x,d.y); }
    let cap=min((1.0-s.geometry.w)*0.45,(s.arc.y-s.detail.y)*max(s.geometry.w,0.2)*0.35);
    if s.geometry.w==0.0 && s.arc.y-s.detail.y<=TAU*0.5 {
        let a=s.arc.x+s.detail.y*0.5;let b=s.arc.x+s.arc.y-s.detail.y*0.5;
        d.z=round_intersection(dot(p,vec2(sin(a),-cos(a))),dot(p,vec2(-sin(b),cos(b))),min(s.rounding.x,cap));
    }
    return max(round_intersection(d.x,d.z,min(s.rounding.y,cap)),round_intersection(d.y,d.z,min(s.rounding.x,cap)));
}
fn solid(p: vec3<f32>,s: Sector) -> f32 {
    let bevel=min(min(s.detail.z,s.arc.w*0.48),(1.0-s.geometry.w)*0.2);
    let q=vec2(footprint(p.xy,s)+bevel,abs(p.z-s.arc.w*0.5)-(s.arc.w*0.5-bevel));
    return length(max(q,vec2(0.0)))+min(max(q.x,q.y),0.0)-bevel;
}
fn hit_sector(ro: vec3<f32>,rd: vec3<f32>,s: Sector) -> Hit {
    var t=max((s.arc.w-ro.z)/rd.z,0.0);
    let end=-ro.z/rd.z+0.0002;
    if s.arc.w<=0.0 {
        let p=ro+rd*t;
        if footprint(p.xy,s)<=0.0 { return Hit(t,p,vec3(0.0,0.0,1.0)); }
        return Hit(10000.0,vec3(0.0),vec3(0.0));
    }
    // The march only finds the surface; the six-sample normal is taken
    // once, at the point it stopped, outside the loop (#349).
    var hit=false;var p=vec3(0.0);
    for(var step=0u;step<128u;step++) {
        if t>end { break; }
        p=ro+rd*t;let d=solid(p,s);
        if d<0.00012 { hit=true;break; }
        t+=max(d,0.00005);
    }
    if !hit { return Hit(10000.0,vec3(0.0),vec3(0.0)); }
    let e=0.0002;
    let n=vec3(solid(p+vec3(e,0.0,0.0),s)-solid(p-vec3(e,0.0,0.0),s),
        solid(p+vec3(0.0,e,0.0),s)-solid(p-vec3(0.0,e,0.0),s),
        solid(p+vec3(0.0,0.0,e),s)-solid(p-vec3(0.0,0.0,e),s));
    return Hit(t,p,normalize(n+vec3(0.0,0.0,0.00000001)));
}
fn hit_pixel(pixel: vec2<f32>,s: Sector) -> Hit {
    let cs=cos(s.arc.z);let sn=sin(s.arc.z);let mid=s.arc.x+s.arc.y*0.5;
    let center=s.geometry.xy+s.detail.x*s.geometry.z*vec2(cos(mid),sin(mid)*cs);
    let xy=(pixel-center)/s.geometry.z;
    if abs(xy.x)>1.001 || abs(xy.y)>1.0+s.arc.w+s.rounding.z {
        return Hit(10000.0,vec3(0.0),vec3(0.0));
    }
    return hit_sector(vec3(xy.x,xy.y*cs+sn*3.0,-xy.y*sn+cs*3.0-s.rounding.z),vec3(0.0,-sn,-cs),s);
}

// Columnar field shader — heatmaps and band (filled-contour) fields.
//
// The grid is a bundle of pool columns declared by `MatrixRef`: one column per
// x (or y) position, each holding that position's values along the other axis.
// Coordinates come from the ordinary `x_column` / `y_column`; nothing here is
// stored twice.
//
// **One quad for the whole field, not one per cell.** The cell a fragment
// belongs to is found per fragment by binary search over the coordinate
// columns. Two reasons, both decisive:
//
//   1. A 5000 x 5000 grid is 25M cells. As instances that is 150M vertices a
//      frame; as one quad it is 6, and the cost becomes the data area's pixel
//      count — which is what a heatmap's cost should be.
//   2. Adjacent per-cell quads seam under MSAA. Two quads meeting on an edge
//      resolve as `bg*(1-cA)*(1-cB) + ...`, so up to 25% of the background
//      shows through along every shared edge. One quad cannot seam against
//      itself.
//
// The search runs in axis `t` space (`axis_pair_to_t`), so logarithmic and
// inverted axes need no special case: the same monotone comparison works for
// all four combinations.
//
// Cell geometry follows `GridLayout`. `Edges` reads the coordinate columns as
// cell boundaries (n + 1 for n cells); `Centers` reads them as cell midpoints
// and derives boundaries as the midpoints between them, mirroring the outermost
// half-cells. A single centre has no neighbour to measure against, so its cell
// has zero width and draws nothing — the data does not say how wide it is, and
// inventing a width would be a number nobody wrote.
//
// `Shading::Flat` gives each cell its own colour from its own z.
// `Shading::Interpolated` interpolates z bilinearly between the four
// surrounding sample points, so the quads span point-to-point rather than
// cell-to-cell (matplotlib's `flat` vs `gouraud`).
//
// `FillMode::Bands` quantizes z into the intervals between the contour levels,
// which makes exactly the filled-contour bands the contour lines will be drawn
// over. `Continuous` uses the ramp directly.
//
// The colour ramp is the colourmap's own control points, and the mapping is a
// byte-for-byte reimplementation of `model::colormap::sample` — see `ramp()`.
// That is what makes the CPU-drawn colourbar strip and this shader agree: same
// stops, same formula, same `t`.

// Label-gap inputs exist only in `fs_contour_labelled`'s call graph. The plain
// `fs_contour` entry therefore keeps the original three-group layout, while a
// labelled contour binds the exact selected-anchor buffers as group 3.
struct LabelGapAnchor {
    x: vec2<f32>,
    y: vec2<f32>,
    dir: vec2<f32>,
    level: u32,
    width_px: f32,
};

struct LabelGapParams {
    atlas_w: f32,
    atlas_h: f32,
    cell_stride_w: f32,
    cell_stride_h: f32,
    columns: u32,
    rows: u32,
    gutter: f32,
    level_count: u32,
};

@group(3) @binding(0) var<storage, read> label_gap_anchors: array<LabelGapAnchor>;
@group(3) @binding(1) var<storage, read> label_gap_draw_args: array<u32>;
@group(3) @binding(3) var<uniform> label_gap_params: LabelGapParams;

struct FieldOut {
    @builtin(position) pos: vec4<f32>,
    /// Axis `t` of this fragment, i.e. its position in the chart area — the
    /// same quantity `axis_pair_to_t` returns for a data value, which is what
    /// lets the cell search compare the two directly.
    @location(0) axis_t: vec2<f32>,
};

// Field fills use one shade at the pixel center for all covered MSAA samples.
// Canonicalize the fullscreen varying so the two quad triangles and the
// bounded compute replay select the same cell at exactly aligned boundaries.
fn field_fragment_center_t(t: vec2<f32>) -> vec2<f32> {
    return field_pixel_center_t(t, round(vec2<f32>(2.0) / transform.pixel_to_ndc));
}

fn field_pixel_center_t(t: vec2<f32>, size: vec2<f32>) -> vec2<f32> {
    return (round(t * size - vec2<f32>(0.5)) + vec2<f32>(0.5)) / size;
}

/// The grid samples the fill shades at axis `t`: the located cell's value
/// and, for interpolated shading, its three neighbours with the in-cell
/// fractions. `hit` is false outside the grid.
struct FieldCellSample {
    hit: bool,
    z00: GridValue,
    z10: GridValue,
    z01: GridValue,
    z11: GridValue,
    fc: f32,
    fr: f32,
    /// The located constituent and in-column indices (an image reads its
    /// other channels at them).
    c: u32,
    r: u32,
};

/// The fill fragment's cell lookup at pixel-centre axis `t`
/// (`field_fragment_center_t`); the cell pick calls it at the cursor's pixel
/// centre, so a cell picks exactly where it paints.
fn field_cell_sample(t: vec2<f32>) -> FieldCellSample {
    var out: FieldCellSample;
    out.hit = false;
    out.fc = 0.0;
    out.fr = 0.0;
    out.c = 0u;
    out.r = 0u;
    let columns_are_y = field_flag(FIELD_COLUMNS_ARE_Y);
    // A hexagonal lattice (#134): the nearest centre, shaded flat.
    if (field_flag(FIELD_HEXAGONAL)) {
        let cell = hex_cell(t);
        if (!cell.hit) {
            return out;
        }
        let xi = u32(cell.column);
        let yi = u32(cell.row);
        out.c = select(xi, yi, columns_are_y);
        out.r = select(yi, xi, columns_are_y);
        out.z00 = grid_value(out.c, out.r);
        out.hit = true;
        return out;
    }
    // The constituent index runs along x unless the declaration says otherwise;
    // the within-column index runs along the other axis. Never inferred from
    // the lengths.
    let along_cells = select(field.cols, field.rows, columns_are_y);
    let across_cells = select(field.rows, field.cols, columns_are_y);
    let x = locate(field.x_base, field.x_len, quad_count(along_cells, LATTICE_QUADS), 0u, t.x, LATTICE_QUADS);
    let y = locate(field.y_base, field.y_len, quad_count(across_cells, LATTICE_QUADS), field_y_axis(), t.y, LATTICE_QUADS);
    if (!x.hit || !y.hit) {
        return out;
    }
    let c = select(x.index, y.index, columns_are_y);
    let r = select(y.index, x.index, columns_are_y);
    out.c = c;
    out.r = r;
    out.fc = select(x.frac, y.frac, columns_are_y);
    out.fr = select(y.frac, x.frac, columns_are_y);
    let column0 = grid_column_in(c, 0u);
    out.z00 = grid_column_value(column0, r);
    if (field_flag(FIELD_INTERPOLATED)) {
        let column1 = grid_column_in(c + 1u, 0u);
        out.z10 = grid_column_value(column1, r);
        out.z01 = grid_column_value(column0, r + 1u);
        out.z11 = grid_column_value(column1, r + 1u);
    }
    out.hit = true;
    return out;
}

/// Screen-space differential terms shared by contour painting and contour
/// picking. Keeping the quadratic distance root behind this one helper is what
/// prevents the visible stroke and its hit target from drifting apart.
struct ContourMetric {
    valid: bool,
    g_len: f32,
    kappa: f32,
    gradient_square: f32,
    /// The gradient's unit direction in the draw's pixel frame. Read by the
    /// polar distance (`contour_level_distance_at`) and the floor's
    /// screen-pixel width (`contour_floor_width_scale`).
    n: vec2<f32>,
};

fn contour_metric(s: ContourSample) -> ContourMetric {
    var out: ContourMetric;
    out.valid = false;
    out.g_len = 0.0;
    out.kappa = 0.0;
    out.gradient_square = 0.0;
    out.n = vec2<f32>(0.0, 0.0);
    if (!s.hit) {
        return out;
    }
    let g = grad_px(s.dz);
    let g_len = length(g);
    // The Hessian in pixels. `grad_px` scales each axis by `pixel_to_ndc / 2`, so
    // the mixed second derivative takes that factor once per axis.
    let hxy = s.d2 * transform.pixel_to_ndc.x * transform.pixel_to_ndc.y * 0.25;
    if (!vec2_f32_is_finite(g) || !f32_is_finite(g_len) || !f32_is_finite(hxy)) {
        return out;
    }
    // Normal curvature of the level set. With `H = [[0, hxy], [hxy, 0]]` the
    // quadratic form collapses to this.
    var kappa = 0.0;
    if (g_len > 0.0) {
        let n = g / g_len;
        kappa = 2.0 * hxy * n.x * n.y;
    }
    let gradient_square = g_len * g_len;
    if (!f32_is_finite(kappa) || !f32_is_finite(gradient_square)) {
        return out;
    }
    if (g_len <= 0.0 && kappa == 0.0) {
        // A plateau: no gradient and no curvature. Its level set is the whole
        // flat region, and painting/picking that solid would invent a line.
        return out;
    }
    out.valid = true;
    out.g_len = g_len;
    out.kappa = kappa;
    out.gradient_square = gradient_square;
    out.n = select(vec2<f32>(0.0, 0.0), g / g_len, g_len > 0.0);
    return out;
}

/// `contour_metric` at a lookup (#208). A rectangular chart takes it as it
/// is. On a polar chart the axis-`t` gradient and the mixed second
/// derivative are carried to pixels through the lookup's Jacobian
/// (`FieldLookup`): `g = dz.x · jac_x + dz.y · jac_y` and the bilinear
/// Hessian `J^T H J`. Along a pixel line the polar field is not a
/// quadratic, so this metric only starts the distance:
/// `contour_level_distance_at` solves it exactly.
fn contour_metric_at(s: ContourSample, lookup: FieldLookup) -> ContourMetric {
    if (transform.polar_angle.x < 0.5) {
        return contour_metric(s);
    }
    var out: ContourMetric;
    out.valid = false;
    out.g_len = 0.0;
    out.kappa = 0.0;
    out.gradient_square = 0.0;
    if (!s.hit || !lookup.hit) {
        return out;
    }
    let g = s.dz.x * lookup.jac_x + s.dz.y * lookup.jac_y;
    let g_len = length(g);
    if (!vec2_f32_is_finite(g) || !f32_is_finite(g_len) || !f32_is_finite(s.d2)) {
        return out;
    }
    var kappa = 0.0;
    if (g_len > 0.0) {
        let n = g / g_len;
        kappa = 2.0 * s.d2 * dot(n, lookup.jac_x) * dot(n, lookup.jac_y);
    }
    let gradient_square = g_len * g_len;
    if (!f32_is_finite(kappa) || !f32_is_finite(gradient_square)) {
        return out;
    }
    if (g_len <= 0.0 && kappa == 0.0) {
        return out;
    }
    out.valid = true;
    out.g_len = g_len;
    out.kappa = kappa;
    out.gradient_square = gradient_square;
    out.n = select(vec2<f32>(0.0, 0.0), g / g_len, g_len > 0.0);
    return out;
}

/// Distance in pixels to one level along the bilinear field's gradient normal.
/// Returns -1 for an unplaceable level/root.
fn contour_level_distance_px(s: ContourSample, metric: ContourMetric, level: f32) -> f32 {
    if (!metric.valid || !f32_is_finite(level)) {
        return -1.0;
    }
    // z is bilinear, so along a straight line it is exactly quadratic. Written
    // rationalized so it degrades to `f / |grad|` as curvature tends to zero.
    let f = s.z - level;
    let curvature_term = 2.0 * metric.kappa * f;
    let disc = metric.gradient_square - curvature_term;
    if (!f32_is_finite(f) || !f32_is_finite(curvature_term)
        || !f32_is_finite(disc) || disc < 0.0) {
        return -1.0;
    }
    let root = sqrt(disc);
    let denom = metric.g_len + root;
    if (!f32_is_finite(root) || !f32_is_finite(denom) || denom <= 0.0) {
        return -1.0;
    }
    let distance_to_level = abs((2.0 * f) / denom);
    if (!f32_is_finite(distance_to_level)) {
        return -1.0;
    }
    return distance_to_level;
}


/// The first estimate of `contour_level_distance_at` and, on a polar chart
/// within `reach`, the foot-point iteration's start (#208). `refine` is
/// false where `start` is the answer: a rectangular chart, an unplaceable
/// level, a fragment beyond `reach`, or no gradient to step along.
struct ContourFoot {
    start: f32,
    /// The current point relative to the fragment, in the draw's pixel
    /// frame. The first step uses the fragment's own sample.
    q: vec2<f32>,
    refine: bool,
};

fn contour_foot_begin(s: ContourSample, metric: ContourMetric, level: f32, reach: f32) -> ContourFoot {
    var out: ContourFoot;
    out.start = contour_level_distance_px(s, metric, level);
    out.q = vec2<f32>(0.0, 0.0);
    out.refine = false;
    if (transform.polar_angle.x < 0.5 || out.start < 0.0 || !f32_is_finite(reach)
        || out.start > reach || metric.g_len <= 0.0 || !vec2_f32_is_finite(metric.n)) {
        return out;
    }
    let q = -(s.z - level) / metric.g_len * metric.n;
    if (!vec2_f32_is_finite(q)) {
        return out;
    }
    out.q = q;
    out.refine = true;
    return out;
}

/// The walk from `contour_foot_begin`'s `q` (`ContourFootWalk`,
/// `contour_foot_walk`, `contour_foot_advance`) is polar only, so it lives
/// with the polar lookup in `common/field_polar.wgsl`; the basic set's
/// `field_polar_basic.wgsl` has the same signatures without it (#453).

/// The distance in pixels from the fragment at chart-area `chart_t` to
/// `level` (#208). A rectangular chart returns `contour_level_distance_px`
/// unchanged. On a polar chart the field along a pixel line is the bilinear
/// field composed with the polar inverse, so a closed form along one line
/// is not the distance to the curve. Instead the closest point `q` on the
/// level set is found by foot-point iteration (`contour_foot_begin`, then
/// the walk, `contour_foot_advance`). The fixed point is the foot of the
/// perpendicular onto the curve itself, so the result is the Euclidean
/// distance to the level set. Only a fragment whose first estimate is
/// within `reach` pixels is refined; beyond it the stroke paints and picks
/// nothing. The selected-level highlight calls this; the paint
/// (`contour_paint`) and the pick (`field_pick_contour`) advance the same
/// walk in their one flat loop over the levels.
fn contour_level_distance_at(
    chart_t: vec2<f32>,
    s: ContourSample,
    metric: ContourMetric,
    level: f32,
    reach: f32,
) -> f32 {
    let begin = contour_foot_begin(s, metric, level, reach);
    if (!begin.refine) {
        return begin.start;
    }
    var walk = contour_foot_walk(begin.q);
    loop {
        if (walk.done) {
            break;
        }
        walk = contour_foot_advance(chart_t, walk, level, reach);
    }
    return length(walk.q);
}

/// Contour lines, drawn as the level set of the bilinear field.
///
/// Same quad and same fragment machinery as the fill, so the two agree by
/// construction — the band boundary a `FillMode::Bands` fill paints and the line
/// drawn here come out of one interpolation, including on a logarithmic axis
/// without materializing or tracing a marching-squares segment list.
///
/// Coverage uses the quadratic root obtained by restricting the current cell's
/// bilinear polynomial to the fragment's gradient-normal line. That root is
/// algebraically exact for that polynomial and line; it is not asserted to stay
/// inside the cell or to be the globally shortest Euclidean distance to the
/// piecewise-bilinear isoline. The analytic gradient is the bilinear form's own
/// derivative, not a `dpdx` finite difference.
///
/// A point with no gradient can still have mixed curvature, which the quadratic
/// handles. Only a plateau (`|grad z| == 0` and zero mixed curvature) is left
/// blank: its level set is the whole flat region, so painting it solid would
/// state a line position the data does not contain.
///
/// Cost is the data area's pixel count, not the cell count: a 5000 x 5000 grid
/// costs what a 100 x 100 one does. Per fragment, each 32-level block is searched
/// by z range and only reachable candidates run the coverage math.
fn contour_color(in: FieldOut) -> vec4<f32> {
    return contour_paint(in).color;
}

// The floor contour's screen frame (#259): `fs_floor_contour` and its pick
// set these to the screen-pixel derivatives of `axis_t` before painting; the
// flat entries leave them unset, so their widths stay in the draw's pixels.
var<private> floor_contour_on_screen: bool = false;
var<private> floor_dt_dx: vec2<f32> = vec2<f32>(0.0, 0.0);
var<private> floor_dt_dy: vec2<f32> = vec2<f32>(0.0, 0.0);

/// How many floor-plane pixels across the isoline make one screen pixel at
/// this fragment, along the level's gradient `n` (unit, floor-plane pixel
/// frame), so a floor stroke is `line_width_px` wide on screen in every
/// direction. With the floor gradient `∇f = n · |∇f|` in floor pixels, the
/// screen gradient is `Jᵀ (n / pixel_t) · |∇f|` with `J`'s columns the
/// screen derivatives of `axis_t`, and the distances scale by their ratio.
/// One on the flat entries and where the derivatives are degenerate.
fn contour_floor_width_scale(n: vec2<f32>) -> f32 {
    if (!floor_contour_on_screen) {
        return 1.0;
    }
    let pixel_t = transform.pixel_to_ndc * 0.5;
    let v = n / pixel_t;
    let scale = length(vec2<f32>(dot(floor_dt_dx, v), dot(floor_dt_dy, v)));
    return select(1.0, scale, f32_is_finite(scale) && scale > 0.0);
}

fn contour_paint(in: FieldOut) -> ContourPaint {
    var out = contour_paint_none();
    let lookup = field_lookup(in.axis_t, LATTICE_SAMPLES);
    if (!lookup.hit) {
        return out;
    }
    let s = contour_sample(lookup.t);
    if (!s.hit) {
        return out;
    }
    let metric = contour_metric_at(s, lookup);
    if (!metric.valid) {
        return out;
    }
    if (!f32_is_finite(field.line_width_px)) {
        return out;
    }
    let half_w = max(field.line_width_px, 0.0) * 0.5 * contour_floor_width_scale(metric.n);
    // The reject below must keep a neighbouring cell's line, which legitimately
    // reaches into this fragment: `margin` is how much z changes over half a
    // stroke plus a pixel of antialiasing.
    let margin = (half_w + 1.0) * metric.g_len;
    let search_lo = s.z_lo - margin;
    let search_hi = s.z_hi + margin;
    if (!f32_is_finite(half_w) || !f32_is_finite(margin)
        || !f32_is_finite(search_lo) || !f32_is_finite(search_hi)) {
        return out;
    }
    // One flat loop takes every level the fragment can reach, in the order
    // the blocks and their masks give: an iteration either loads the next
    // block's candidates, begins the next candidate or advances the current
    // one's foot-point walk. Each candidate's distance is
    // `contour_level_distance_at`'s, taken as the pick takes it
    // (`field_pick_contour`). With the foot-point loop nested in the loops
    // over the blocks and candidates, Chromium's SwiftShader passed 12 GB
    // compiling this fragment at its first draw and lost the device.
    var block = 0u;
    var start = 0u;
    var candidates = 0u;
    var i = 0u;
    var lv = 0.0;
    var walking = false;
    var walk = contour_foot_walk(vec2<f32>(0.0, 0.0));
    loop {
        var distance_to_level = -1.0;
        if (!walking) {
            if (candidates == 0u) {
                if (block >= contour_level_block_count()) {
                    break;
                }
                start = block * CONTOUR_LEVEL_BLOCK_SIZE;
                candidates = contour_block_candidates(block, search_lo, search_hi);
                block = block + 1u;
                continue;
            }
            let original = firstTrailingBit(candidates);
            candidates = candidates & ~(1u << original);
            i = start + original;
            lv = levels[i];
            if (!f32_is_finite(lv)) {
                continue;
            }
            let begin = contour_foot_begin(s, metric, lv, half_w + 1.0);
            distance_to_level = begin.start;
            if (begin.refine) {
                walk = contour_foot_walk(begin.q);
                walking = true;
                continue;
            }
        } else {
            walk = contour_foot_advance(in.axis_t, walk, lv, half_w + 1.0);
            if (!walk.done) {
                continue;
            }
            distance_to_level = length(walk.q);
            walking = false;
        }
        let coverage_unclamped = half_w - distance_to_level + 0.5;
        if (distance_to_level < 0.0 || !f32_is_finite(coverage_unclamped)) {
            continue;
        }
        out = contour_level_over(out, i, coverage_unclamped);
    }
    return out;
}

// ── 3D floor (Config.view_3d) ──────────────────────────────────────────────
//
// On a 3D chart a contour draws on the box floor: the same quad, projected
// through the camera (`project_3d.wgsl`), with `axis_t` the floor point in
// the space the flat entries locate cells in. `fs_floor_contour` finds the
// isolines in floor coordinates as `fs_contour` does, with each stroke's
// half-width carried to the floor through the screen derivatives of
// `axis_t`, so a floor isoline is `line_width_px` wide on screen whichever
// way it runs (#259; #49 D7 measured it in floor-plane pixels, which thinned
// the strokes running across the view).

/// Whether this contour fragment sits under one of the exact label quads that
/// the next draw will composite. The count comes from the same indirect args
/// buffer as that draw, so automatic placement never needs a CPU readback and
/// the gap cannot disagree with the labels that actually appear.
fn contour_label_gap_contains(axis_t_value: vec2<f32>) -> bool {
    let count = min(label_gap_draw_args[1], 1024u);
    let fragment_ndc = axis_t_value * 2.0 - 1.0;
    for (var i = 0u; i < count; i = i + 1u) {
        let anchor = label_gap_anchors[i];
        if (anchor.level >= label_gap_params.level_count) {
            continue;
        }
        let w = anchor.width_px;
        let h = label_gap_params.cell_stride_h - 2.0 * label_gap_params.gutter;
        if (!f32_is_finite(w) || !f32_is_finite(h) || w <= 0.0 || h <= 0.0) {
            continue;
        }
        // The label quad's own frame. The gap reaches `LABEL_GAP_EDGE_PX`
        // past the content where the quad reaches `LABEL_EDGE_PX`, so it lies
        // inside the quad. `bg_padding_px` is already included in w/h, even
        // when the label background itself is transparent.
        let frame = contour_label_frame(transform, anchor.x, anchor.y, anchor.dir);
        let content = vec2<f32>(w, h);
        if (contour_label_covers(
            frame, transform.pixel_to_ndc, fragment_ndc, content, LABEL_GAP_EDGE_PX,
        )) {
            return true;
        }
    }
    return false;
}

// ───── Exact data picking (compute entry) ───────────────────────────────────

const DATA_PICK_FLAG_FILL: u32 = 1u;
const DATA_PICK_FLAG_CONTOUR: u32 = 2u;
// Resident fills: pick the pixel-centre cell, and only where it paints.
const DATA_PICK_FLAG_PAINTED: u32 = 4u;
const DATA_PICK_KIND_MATRIX_CELL: u32 = 2u;
const DATA_PICK_KIND_CONTOUR_LEVEL: u32 = 3u;

@group(1) @binding(1) var<uniform> data_pick_query: DataPickQuery;
@group(1) @binding(3) var<storage, read_write> data_pick_output: DataPickCandidate;

fn field_pick_invalid() -> DataPickCandidate {
    return DataPickCandidate(0u, data_pick_query.data.y, 0u, 0u, 0u, 0u, 0.0, 0u);
}

/// The cell painted at the cursor's pixel: the fill fragment evaluates the
/// pixel centre (`field_fragment_center_t`, `field_cell_sample`), so the pick
/// does too, and a pixel the fill leaves clear (a transparent ramp stop, a
/// zero opacity, a transparent `nan_color`; see `field_fill_paints`) picks
/// nothing.
/// `data_pick_query.baseline` carries the fill's premultiplied `nan_color`.
/// Streamed fields keep their own pick (rule 8) and do not set
/// `DATA_PICK_FLAG_PAINTED`: their cursor stays raw and ungated.
fn field_pick_cell(cursor_t: vec2<f32>) -> DataPickCandidate {
    var t = cursor_t;
    let painted = (data_pick_query.data.x & DATA_PICK_FLAG_PAINTED) != 0u;
    if (painted) {
        t = field_fragment_center_t(cursor_t);
    }
    // The polar lookup (#208): the cell under the cursor in (angle, radius).
    let lookup = field_lookup(t, LATTICE_QUADS);
    if (!lookup.hit) {
        return field_pick_invalid();
    }
    t = lookup.t;
    if (painted) {
        let s = field_cell_sample(t);
        if (!s.hit) {
            return field_pick_invalid();
        }
        if (field_flag(FIELD_RGB)) {
            if (!field_image_paints(s.c, s.r, s.fc, s.fr)) {
                return field_pick_invalid();
            }
        } else if (!field_fill_paints(
            field_fill_value(s.z00, s.z10, s.z01, s.z11, s.fc, s.fr),
            data_pick_query.baseline,
        )) {
            return field_pick_invalid();
        }
    }
    // A hexagonal lattice (#134): the cell the fill painted at this pixel.
    if (field_flag(FIELD_HEXAGONAL)) {
        let cell = hex_cell(t);
        if (!cell.hit) {
            return field_pick_invalid();
        }
        return DataPickCandidate(
            1u,
            data_pick_query.data.y,
            DATA_PICK_KIND_MATRIX_CELL,
            u32(cell.column),
            u32(cell.row),
            0u,
            0.0,
            0u,
        );
    }
    let columns_are_y = field_flag(FIELD_COLUMNS_ARE_Y);
    let along_cells = select(field.cols, field.rows, columns_are_y);
    let across_cells = select(field.rows, field.cols, columns_are_y);
    let x = locate(
        field.x_base,
        field.x_len,
        quad_count(along_cells, LATTICE_QUADS),
        0u,
        t.x,
        LATTICE_QUADS,
    );
    let y = locate(
        field.y_base,
        field.y_len,
        quad_count(across_cells, LATTICE_QUADS),
        field_y_axis(),
        t.y,
        LATTICE_QUADS,
    );
    if (!x.hit || !y.hit) {
        return field_pick_invalid();
    }
    return DataPickCandidate(
        1u,
        data_pick_query.data.y,
        DATA_PICK_KIND_MATRIX_CELL,
        x.index,
        y.index,
        0u,
        0.0,
        0u,
    );
}

fn field_pick_contour(cursor_t: vec2<f32>) -> DataPickCandidate {
    var best = field_pick_invalid();
    let lookup = field_lookup(cursor_t, LATTICE_SAMPLES);
    if (!lookup.hit) {
        return best;
    }
    let t = lookup.t;
    // The cells are located once: `contour_sample` is this search and
    // `contour_sample_cells`, and the candidate names the same cells. A
    // second search compiled every inlined boundary again (#465).
    let cells = locate_sample_cells(t);
    let x = cells.x;
    let y = cells.y;
    let s = contour_sample_cells(x, y);
    let metric = contour_metric_at(s, lookup);
    if (!metric.valid || !f32_is_finite(data_pick_query.limits.x)
        || !f32_is_finite(data_pick_query.limits.z)) {
        return best;
    }
    let half_width = max(data_pick_query.limits.z, 0.0) * 0.5;
    let max_distance = max(data_pick_query.limits.x, 0.0);
    let reach = half_width + max_distance + 1.0;
    // Each level's distance is `contour_level_distance_at`'s, taken in one
    // flat loop: an iteration either begins a level or advances its
    // foot-point walk. Nesting the polar foot-point loop, and the binary
    // searches inside it, in a loop over the levels made a software GPU
    // compiler's compute path grow without bound (Chromium's SwiftShader
    // passed 12 GB building this pipeline; Windows WARP overflowed its
    // stack, #226). `contour_paint` takes its candidates the same way.
    var level_index = 0u;
    var walking = false;
    var walk = contour_foot_walk(vec2<f32>(0.0, 0.0));
    var center_distance = -1.0;
    loop {
        if (level_index >= field.level_count) {
            break;
        }
        let level = levels[level_index];
        if (!walking) {
            let begin = contour_foot_begin(s, metric, level, reach);
            center_distance = begin.start;
            if (begin.refine) {
                walk = contour_foot_walk(begin.q);
                walking = true;
                continue;
            }
        } else {
            walk = contour_foot_advance(cursor_t, walk, level, reach);
            if (!walk.done) {
                continue;
            }
            center_distance = length(walk.q);
            walking = false;
        }
        if (center_distance >= 0.0) {
            let hit_distance = max(center_distance - half_width, 0.0);
            if (f32_is_finite(hit_distance) && hit_distance <= max_distance
                && (best.valid == 0u || hit_distance < best.distance_px
                    || (hit_distance == best.distance_px && level_index > best.index0))) {
                best = DataPickCandidate(
                    1u,
                    data_pick_query.data.y,
                    DATA_PICK_KIND_CONTOUR_LEVEL,
                    level_index,
                    x.index,
                    y.index,
                    hit_distance,
                    level_index,
                );
            }
        }
        level_index = level_index + 1u;
    }
    return best;
}

// ───── Typed selection overlay (render entry) ───────────────────────────────

@group(1) @binding(4) var<uniform> data_selection: DataSelection;

/// A highlighted row set's cells (#651, SHADER_COMMON.md §5.39):
/// `indices.y` is the set's lane base in the pool, `indices.z` the cells per
/// matrix row; instance `i` outlines cell `rows[i]`, as `y · x_cells + x`.
const DATA_SELECTION_KIND_CELL_ROWS: u32 = 7u;

struct FieldSelectionOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) axis_t: vec2<f32>,
    /// The outlined cell's `(x, y)` indices.
    @location(1) @interpolate(flat) cell: vec2<u32>,
};

fn selection_color(coverage: f32) -> vec4<f32> {
    if (!f32_is_finite(coverage) || coverage <= 0.0
        || !vec4_f32_is_finite(data_selection.color_premul)) {
        return vec4<f32>(0.0);
    }
    return data_selection.color_premul * clamp(coverage, 0.0, 1.0);
}

fn selected_cell_coverage(chart_t: vec2<f32>, x_index: u32, y_index: u32) -> f32 {
    // The polar lookup (#208): the fragment lies in the picked annular cell
    // in (angle, radius) `t`.
    let lookup = field_lookup(chart_t, LATTICE_QUADS);
    if (!lookup.hit) {
        return 0.0;
    }
    let t = lookup.t;
    let columns_are_y = field_flag(FIELD_COLUMNS_ARE_Y);
    let along_cells = select(field.cols, field.rows, columns_are_y);
    let across_cells = select(field.rows, field.cols, columns_are_y);
    let x_count = quad_count(along_cells, LATTICE_QUADS);
    let y_count = quad_count(across_cells, LATTICE_QUADS);
    let width_px = data_selection.metrics.x;
    if (x_index >= x_count || y_index >= y_count
        || !f32_is_finite(width_px) || width_px <= 0.0) {
        return 0.0;
    }
    // A hexagonal lattice (#134): inside the picked hexagon, the stroke
    // runs along its six edges, the bisectors with its neighbours.
    if (field_flag(FIELD_HEXAGONAL)) {
        let cell = hex_cell(t);
        if (!cell.hit || u32(cell.column) != x_index || u32(cell.row) != y_index) {
            return 0.0;
        }
        return width_px - hex_edge_distance_px(t, cell.column, cell.row) + 0.5;
    }
    let x_lanes = field_pool_lanes(field.x_base);
    let y_lanes = field_pool_lanes(field.y_base);
    let x0 = boundary_t(field.x_base, x_lanes, field.x_len, x_index, 0u, LATTICE_QUADS);
    let x1 = boundary_t(field.x_base, x_lanes, field.x_len, x_index + 1u, 0u, LATTICE_QUADS);
    let y_axis = field_y_axis();
    let y0 = boundary_t(field.y_base, y_lanes, field.y_len, y_index, y_axis, LATTICE_QUADS);
    let y1 = boundary_t(field.y_base, y_lanes, field.y_len, y_index + 1u, y_axis, LATTICE_QUADS);
    if (!f32_is_finite(x0) || !f32_is_finite(x1)
        || !f32_is_finite(y0) || !f32_is_finite(y1)
        || t.x < min(x0, x1) || t.x > max(x0, x1)
        || t.y < min(y0, y1) || t.y > max(y0, y1)) {
        return 0.0;
    }
    if (transform.polar_angle.x > 0.5) {
        return polar_cell_coverage(chart_t, vec4<f32>(x0, x1, y0, y1), width_px);
    }
    // A diagonal cell (#663) is a diamond: each lookup coordinate's edge is
    // a line on screen, as far in pixels as its gradient is steep.
    if (field_flag(FIELD_DIAGONAL)) {
        let grad_x = length(vec2<f32>(lookup.jac_x.x, lookup.jac_y.x));
        let grad_y = length(vec2<f32>(lookup.jac_x.y, lookup.jac_y.y));
        if (!(grad_x > 0.0) || !(grad_y > 0.0)) {
            return 0.0;
        }
        let diamond_px = min(
            min(abs(t.x - x0), abs(t.x - x1)) / grad_x,
            min(abs(t.y - y0), abs(t.y - y1)) / grad_y,
        );
        return width_px - diamond_px + 0.5;
    }
    let pixel_t = transform.pixel_to_ndc * 0.5;
    if (!vec2_f32_is_finite(pixel_t) || pixel_t.x <= 0.0 || pixel_t.y <= 0.0) {
        return 0.0;
    }
    let edge_distance_px = min(
        min(abs(t.x - x0), abs(t.x - x1)) / pixel_t.x,
        min(abs(t.y - y0), abs(t.y - y1)) / pixel_t.y,
    );
    return width_px - edge_distance_px + 0.5;
}

/// The picked polar cell's outline (#208): the annular sector between the
/// cell's angle and radius boundaries (`bounds`, lookup `t`: x0, x1, y0, y1)
/// as a `radial_sector.wgsl` `Sector`, built as the rose builds a wedge
/// (`category_wedge`), and its `footprint` distance in pixels. The outline
/// lies inside the cell, `width_px` wide, as the rectangular one does.
fn polar_cell_coverage(chart_t: vec2<f32>, bounds: vec4<f32>, width_px: f32) -> f32 {
    let p = transform.polar_angle;
    let ring = transform.polar_extent.w;
    // The angle axis is linear on a polar chart: `t` back to an angle value.
    let range_x = (transform.data_max.x - transform.data_min.x)
        + (transform.data_max_lo.x - transform.data_min_lo.x);
    let min_x = transform.data_min.x + transform.data_min_lo.x;
    let v = (bounds.xy - vec2<f32>(transform.data_to_panel_offset.x))
        / transform.data_to_panel_scale.x * range_x + vec2<f32>(min_x);
    let a = vec2<f32>(p.y) + p.z * v;
    // Radius `t` to pixels, as `category_radius_px` reads a radius.
    let rt = (bounds.zw - vec2<f32>(transform.data_to_panel_offset.y))
        / transform.data_to_panel_scale.y;
    let r = mix(vec2<f32>(p.w), vec2<f32>(1.0), max(rt, vec2<f32>(0.0))) * ring;
    let r_outer = max(r.x, r.y);
    let r_inner = min(r.x, r.y);
    let span = min(abs(a.y - a.x), TAU);
    if (!vec2_f32_is_finite(a) || !vec2_f32_is_finite(r) || !(ring > 0.0)
        || !(r_outer > r_inner) || !(r_outer > 0.0) || !(span > 0.0)) {
        return 0.0;
    }
    // The pixel frame has y down: the polar arc [θ0, θ1] is the sector arc
    // from −θ1, brought into [0, 2π).
    let raw_start = -max(a.x, a.y);
    let arc_start = raw_start - floor(raw_start / TAU) * TAU;
    let sector = Sector(
        vec4<f32>(0.0, 0.0, r_outer, r_inner / r_outer),
        vec4<f32>(arc_start, span, 0.0, 0.0),
        vec4<f32>(0.0),
        Material(vec4<f32>(0.0), vec4<f32>(0.0)),
        vec4<f32>(0.0),
        vec4<f32>(0.0),
        vec4<f32>(0.0),
        vec4<f32>(0.0),
        vec4<f32>(0.0),
        vec4<f32>(0.0),
        vec4<f32>(0.0),
        vec4<f32>(0.0),
    );
    let offset = polar_clip_offset(transform, chart_t * 2.0 - vec2<f32>(1.0, 1.0));
    let q = vec2<f32>(offset.x, -offset.y) / r_outer;
    let distance_px = footprint(q, sector) * r_outer;
    if (!f32_is_finite(distance_px)) {
        return 0.0;
    }
    return width_px + distance_px + 0.5;
}

fn selected_contour_coverage(t: vec2<f32>) -> f32 {
    let level_index = data_selection.indices.y;
    let width_px = max(field.line_width_px, 0.0) + max(data_selection.metrics.y, 0.0);
    if (level_index >= field.level_count
        || !f32_is_finite(width_px) || width_px <= 0.0) {
        return 0.0;
    }
    let lookup = field_lookup(t, LATTICE_SAMPLES);
    if (!lookup.hit) {
        return 0.0;
    }
    let s = contour_sample(lookup.t);
    let metric = contour_metric_at(s, lookup);
    let distance_px = contour_level_distance_at(t, s, metric, levels[level_index], width_px + 1.0);
    if (distance_px < 0.0) {
        return 0.0;
    }
    return max(width_px, 0.0) * 0.5 - distance_px + 0.5;
}

fn data_selection_color(in: FieldSelectionOut) -> vec4<f32> {
    let kind = data_selection.indices.x;
    if (kind == DATA_PICK_KIND_MATRIX_CELL || kind == DATA_SELECTION_KIND_CELL_ROWS) {
        // At the pixel centre, as the fill reads its cell: the full quad
        // and a row's cell quad interpolate `axis_t` with different
        // rounding, and the outline must not depend on which one drew it.
        let t = field_fragment_center_t(in.axis_t);
        return selection_color(selected_cell_coverage(t, in.cell.x, in.cell.y));
    }
    if (kind == DATA_PICK_KIND_CONTOUR_LEVEL) {
        return selection_color(selected_contour_coverage(in.axis_t));
    }
    return vec4<f32>(0.0);
}

// Bounded streamed field replay. No resident pool/grid binding is reachable.

struct StreamFieldAxis {
    t: f32, first: f32, a: f32, lo: u32,
    hi: u32, phase: u32, steps: u32, ascending: u32,
    index: u32, frac: f32, hit: u32, pad: u32,
};
struct StreamFieldPixel {
    x: StreamFieldAxis, y: StreamFieldAxis,
    z: array<vec2<f32>, 4>, valid_mask: u32, sample_marker: u32,
};
struct StreamFieldTicket {
    start: u32, len: u32, n: u32, count: u32,
    axis: u32, column: u32, pair_base: u32, pad1: u32,
};
struct StreamFieldTile {
    origin: vec2<u32>, extent: vec2<u32>,
    samples: u32, chart_width: f32, chart_height: f32, pad0: u32,
    viewport: vec4<f32>,
};
@group(3) @binding(0) var<storage, read_write> stream_field_pixels: array<StreamFieldPixel>;
@group(3) @binding(1) var<storage, read> stream_field_chunk: array<vec2<f32>>;
@group(3) @binding(2) var<uniform> stream_field_ticket: StreamFieldTicket;
@group(3) @binding(3) var<uniform> stream_field_tile: StreamFieldTile;

fn stream_field_key(local: vec2<u32>, sample_index: u32) -> u32 {
    return (sample_index * stream_field_tile.extent.y + local.y) * stream_field_tile.extent.x + local.x;
}
fn stream_field_fragment_key(pos: vec4<f32>, sample_index: u32) -> u32 {
    return stream_field_key(vec2<u32>(pos.xy) - stream_field_tile.origin, sample_index);
}
fn stream_field_fresh_axis(t: f32, count: u32) -> StreamFieldAxis {
    return StreamFieldAxis(t, 0.0, 0.0, 0u, count, 0u, 0u, 0u, 0u, 0.0, 0u, 0u);
}
fn stream_field_has(k: u32) -> bool {
    return k >= stream_field_ticket.start && k - stream_field_ticket.start < stream_field_ticket.len;
}
fn stream_field_pair(k: u32) -> vec2<f32> {
    return stream_field_chunk[stream_field_ticket.pair_base + k - stream_field_ticket.start];
}
struct StreamFieldBoundary { available: bool, value: f32 };
fn stream_field_boundary(k: u32) -> StreamFieldBoundary {
    var out = StreamFieldBoundary(false, 0.0);
    var pair = vec2<f32>(0.0);
    let n = stream_field_ticket.n;
    if (lattice_is_samples(LATTICE_QUADS)) {
        if (field_flag(FIELD_CENTERS)) {
            if (!stream_field_has(k)) { return out; }
            pair = stream_field_pair(k);
        } else {
            let next = min(k + 1u, n - 1u);
            if (!stream_field_has(k) || !stream_field_has(next)) { return out; }
            pair = midpoint_grid_pair(stream_field_pair(k), stream_field_pair(next));
        }
    } else if (!field_flag(FIELD_CENTERS)) {
        if (!stream_field_has(k)) { return out; }
        pair = stream_field_pair(k);
    } else if (k == 0u) {
        let next = min(1u, n - 1u);
        if (!stream_field_has(0u) || !stream_field_has(next)) { return out; }
        let c0 = stream_field_pair(0u);
        let c1 = stream_field_pair(next);
        pair = add_grid_pairs(c0, scale_grid_pair(subtract_grid_pairs(c0, c1), 0.5));
    } else if (k >= n) {
        let last = n - 1u;
        let prev = max(n, 2u) - 2u;
        if (!stream_field_has(last) || !stream_field_has(prev)) { return out; }
        pair = add_grid_pairs(stream_field_pair(last),
            scale_grid_pair(subtract_grid_pairs(stream_field_pair(last), stream_field_pair(prev)), 0.5));
    } else {
        if (!stream_field_has(k - 1u) || !stream_field_has(k)) { return out; }
        pair = midpoint_grid_pair(stream_field_pair(k - 1u), stream_field_pair(k));
    }
    return StreamFieldBoundary(true, axis_t(pair, stream_field_ticket.axis));
}
fn stream_field_advance_axis(input: StreamFieldAxis) -> StreamFieldAxis {
    var s = input;
    if (s.phase >= 5u) { return s; }
    if (s.phase == 0u && (stream_field_ticket.count == 0u || stream_field_ticket.n == 0u
        || !f32_is_finite(s.t))) { s.phase = 6u; return s; }
    if (s.phase == 2u && (s.hi - s.lo <= 1u || s.steps == 32u)) { s.phase = 3u; }
    var k = 0u;
    switch s.phase {
        case 0u: { k = 0u; }
        case 1u: { k = stream_field_ticket.count; }
        case 2u: { k = s.lo + (s.hi - s.lo) / 2u; }
        case 3u: { k = s.lo; }
        case 4u: { k = s.lo + 1u; }
        default: { return s; }
    }
    let boundary = stream_field_boundary(k);
    if (!boundary.available) { return s; }
    let v = boundary.value;
    if (!f32_is_finite(v)) { s.phase = 6u; return s; }
    if (s.phase == 0u) {
        s.first = v;
        s.phase = 1u;
    } else if (s.phase == 1u) {
        if (s.t < min(s.first, v) || s.t > max(s.first, v)) { s.phase = 6u; }
        else { s.ascending = select(0u, 1u, v >= s.first); s.phase = 2u; }
    } else if (s.phase == 2u) {
        let before = select(v > s.t, v <= s.t, s.ascending != 0u);
        if (before) { s.lo = k; } else { s.hi = k; }
        s.steps = s.steps + 1u;
    } else if (s.phase == 3u) {
        s.a = v;
        s.phase = 4u;
    } else if (s.phase == 4u) {
        let span = grid_rounded_subtract(v, s.a);
        if (!f32_is_finite(span)) { s.phase = 6u; return s; }
        var frac = 0.0;
        if (span != 0.0) {
            frac = grid_rounded_subtract(s.t, s.a) / span;
            if (!f32_is_finite(frac)) { s.phase = 6u; return s; }
        }
        s.index = s.lo;
        s.frac = clamp(frac, 0.0, 1.0);
        s.hit = 1u;
        s.phase = 5u;
    }
    return s;
}

// The field draw's, pick's and streaming's entry points (#792), spliced
// after `field_columnar.wgsl` into the field module only, so the vector
// export's field emit module (`field_emit.wgsl`) carries none of them.

/// One full-clip-space quad. `Transform` already maps the data range onto
/// NDC +/-1 across the chart area, and the caller's scissor trims it to the
/// data area, so the quad needs no data-dependent extent — the fragment stage
/// reports a miss wherever the field is not.
@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> FieldOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(-1.0, 1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let ndc = corners[vid];
    var out: FieldOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.axis_t = (ndc + vec2<f32>(1.0, 1.0)) * 0.5;
    return out;
}

@fragment
fn fs_main(in: FieldOut) -> @location(0) vec4<f32> {
    let lookup = field_lookup(field_fragment_center_t(in.axis_t), LATTICE_QUADS);
    if (!lookup.hit) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    let s = field_cell_sample(lookup.t);
    if (!s.hit) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    // An image (#139): its three channels are its colour.
    if (field_flag(FIELD_RGB)) {
        return field_image_color(s.c, s.r, s.fc, s.fr);
    }
    return field_fill_color(s.z00, s.z10, s.z01, s.z11, s.fc, s.fr, style.color_premul);
}

/// `fs_main` for a heat map with a cell style (#827): its own pipeline
/// (`PrecisePipeline::FieldCellStyle`), so a plain heat map compiles none
/// of it. Only a flat, rectangular grid reaches it.
@fragment
fn fs_field_cell_style(in: FieldOut) -> @location(0) vec4<f32> {
    let lookup = field_lookup(field_fragment_center_t(in.axis_t), LATTICE_QUADS);
    if (!lookup.hit) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    let s = field_cell_sample(lookup.t);
    if (!s.hit) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    let fill = field_fill_color(s.z00, s.z10, s.z01, s.z11, s.fc, s.fr, style.color_premul);
    return field_cell_style(lookup.t, field_cell_box(lookup.t), fill);
}

/// The rectangular cell at axis `t` for the cell style (#827): its index
/// along x and along y and its edges in axis `t` (x low, x high, y low, y
/// high). Its own lookup, so `field_cell_sample`, which a plain heat map's
/// draw and pick share, stays as it was. A cell style is refused on a
/// hexagonal lattice.
struct FieldCellBox {
    xi: u32,
    yi: u32,
    edges: vec4<f32>,
};

fn field_cell_box(t: vec2<f32>) -> FieldCellBox {
    let columns_are_y = field_flag(FIELD_COLUMNS_ARE_Y);
    let along_cells = select(field.cols, field.rows, columns_are_y);
    let across_cells = select(field.rows, field.cols, columns_are_y);
    let x = locate(field.x_base, field.x_len, quad_count(along_cells, LATTICE_QUADS), 0u, t.x, LATTICE_QUADS);
    let y = locate(field.y_base, field.y_len, quad_count(across_cells, LATTICE_QUADS), 1u, t.y, LATTICE_QUADS);
    var out: FieldCellBox;
    out.xi = x.index;
    out.yi = y.index;
    out.edges = vec4<f32>(x.lo_t, x.hi_t, y.lo_t, y.hi_t);
    return out;
}

/// Whether grid table entries `first .. first + count` hold `key` in their
/// `base` words, a strictly increasing list (#827): the entry's index, or
/// `FIELD_CELL_NONE`. The search returns the index, not the gap's width,
/// so its loop stays as #827 had it; reading the f32 width inside the loop
/// lost WARP's device when the cell style pipeline was created (#922).
fn field_cell_list_find(first: u32, count: u32, key: u32) -> u32 {
    var lo = first;
    var hi = first + count;
    while (lo < hi) {
        let mid = lo + (hi - lo) / 2u;
        let v = grid[mid].base;
        if (v == key) {
            return mid;
        }
        if (v < key) {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    return FIELD_CELL_NONE;
}

const FIELD_CELL_NONE: u32 = 0xffffffffu;

/// Half the width in render pixels of the gap whose entry
/// `field_cell_list_find` returned, or 0 without one (#922): each gap
/// entry keeps its own width as f32 bits in `len`.
fn field_cell_gap_half(entry: u32) -> f32 {
    if (entry == FIELD_CELL_NONE) {
        return 0.0;
    }
    return f32(grid[entry].len) * (0.5 / 1024.0);
}

/// Whether the outlined cell list holds cell `(xi, yi)`: `(base, len)`
/// pairs in strictly increasing order of x, then y (#827).
fn field_cell_outlined(xi: u32, yi: u32) -> bool {
    var lo = field.cell.x + field.cell.y + field.cell.z;
    var hi = lo + field.cell.w;
    while (lo < hi) {
        let mid = lo + (hi - lo) / 2u;
        let v = grid[mid];
        if (v.base == xi && v.len == yi) {
            return true;
        }
        if (v.base < xi || (v.base == xi && v.len < yi)) {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    return false;
}

/// Pixels from the located cell's visible edges at `t`, low x, high x, low
/// y and high y (#827): a gap after a cell takes half its width (its own,
/// #922) from each of the two cells beside it, so the visible edge moves
/// in by that half.
/// A negative distance is inside a gap.
fn field_cell_edge_px(t: vec2<f32>, s: FieldCellBox) -> vec4<f32> {
    let pixel_t = abs(transform.pixel_to_ndc * 0.5);
    let d = vec4<f32>(
        abs(t.x - s.edges.x) / pixel_t.x,
        abs(s.edges.y - t.x) / pixel_t.x,
        abs(t.y - s.edges.z) / pixel_t.y,
        abs(s.edges.w - t.y) / pixel_t.y,
    );
    // `cell_px.y` is the widest gap: without one, no search.
    if (field.cell_px.y <= 0.0) {
        return d;
    }
    let first = field.cell.x;
    let gx = field.cell.y;
    let gy = field.cell.z;
    let none = FIELD_CELL_NONE;
    let inset = vec4<f32>(
        field_cell_gap_half(select(none, field_cell_list_find(first, gx, s.xi - 1u), s.xi > 0u)),
        field_cell_gap_half(field_cell_list_find(first, gx, s.xi)),
        field_cell_gap_half(select(none, field_cell_list_find(first + gx, gy, s.yi - 1u), s.yi > 0u)),
        field_cell_gap_half(field_cell_list_find(first + gx, gy, s.yi)),
    );
    return d - inset;
}

/// Whether `t` lies in a gap of the located cell (#827): the fill and the
/// pick leave it, so a pointer in a gap picks nothing.
fn field_cell_in_gap(t: vec2<f32>, s: FieldCellBox) -> bool {
    if (!field_flag(FIELD_CELL_STYLE)) {
        return false;
    }
    let d = field_cell_edge_px(t, s);
    return min(min(d.x, d.y), min(d.z, d.w)) < 0.0;
}

/// The fill colour `fill` at `t` in the located cell with the cell style
/// (#827): clear in a gap; the border, `cell_px.x` wide and centred on the
/// visible edges, and then an outlined cell's stroke, `cell_px.z` wide
/// inside them, laid over the fill. A heat map without a cell style keeps
/// `fill` as it is.
fn field_cell_style(t: vec2<f32>, s: FieldCellBox, fill: vec4<f32>) -> vec4<f32> {
    if (!field_flag(FIELD_CELL_STYLE)) {
        return fill;
    }
    let d = field_cell_edge_px(t, s);
    let edge = min(min(d.x, d.y), min(d.z, d.w));
    if (edge < 0.0) {
        return vec4<f32>(0.0);
    }
    var color = fill;
    let border = clamp(field.cell_px.x * 0.5 - edge + 0.5, 0.0, 1.0) * select(0.0, 1.0, field.cell_px.x > 0.0);
    color = field.border_color * border + color * (1.0 - field.border_color.a * border);
    if (field.cell.w > 0u && field.cell_px.z > 0.0 && field_cell_outlined(s.xi, s.yi)) {
        let outline = clamp(field.cell_px.z - edge + 0.5, 0.0, 1.0);
        color = field.outline_color * outline + color * (1.0 - field.outline_color.a * outline);
    }
    return color;
}

@vertex
fn vs_floor(@builtin(vertex_index) vid: u32) -> FieldOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 1.0),
    );
    let t = corners[vid];
    var out: FieldOut;
    out.pos = project_box(vec3<f32>(t, 0.0));
    out.axis_t = t * transform.data_to_panel_scale + transform.data_to_panel_offset;
    return out;
}

/// The floor contours: the flat contour fragment with the strokes measured
/// on screen (`contour_floor_width_scale`).
@fragment
fn fs_floor_contour(in: FieldOut) -> @location(0) vec4<f32> {
    floor_contour_on_screen = true;
    floor_dt_dx = dpdx(in.axis_t);
    floor_dt_dy = dpdy(in.axis_t);
    return contour_color(in);
}

/// The floor contours' ID pick: the series (`view3d.flags.w`, its pick
/// slot plus one, with the top bit marking a floor contour), the topmost
/// level painted at the pixel and the sample-lattice cell it lies in, as
/// the flat contour pick names it.
@fragment
fn fs_floor_contour_pick(in: FieldOut) -> @location(0) vec4<u32> {
    floor_contour_on_screen = true;
    floor_dt_dx = dpdx(in.axis_t);
    floor_dt_dy = dpdy(in.axis_t);
    let paint = contour_paint(in);
    if (paint.level == 0xffffffffu) {
        discard;
    }
    let cells = locate_sample_cells(in.axis_t);
    return vec4<u32>(u32(view3d.flags.w) | 0x80000000u, paint.level, cells.x.index,
        cells.y.index);
}

@fragment
fn fs_contour(in: FieldOut) -> @location(0) vec4<f32> {
    return contour_color(in);
}

@fragment
fn fs_contour_labelled(in: FieldOut) -> @location(0) vec4<f32> {
    let color = contour_color(in);
    // The anchor scan is paid only on pixels where a contour actually has
    // coverage, not across the field's whole rectangle.
    if (color.a > 0.0 && contour_label_gap_contains(in.axis_t)) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    return color;
}

// A field series picks in two dispatches of one pass, this entry and then
// `pick_field_cell`, with the same bind groups (`gpu_data_pick.rs`). On
// Windows WARP, one entry holding both overflowed the 1 MiB default stack of
// a thread WARP creates; each half fits (#222).
//
// Contours paint over their fill. A contour within the configured pick
// tolerance therefore wins before the containing heatmap cell. A label gap
// (`fs_contour_labelled`'s test; group 3 holds the series' label placement,
// or none) paints no contour, so it picks none.
@compute @workgroup_size(1)
fn pick_field_contour() {
    let t = data_pick_query.cursor_ndc_t.zw;
    if ((data_pick_query.data.x & DATA_PICK_FLAG_CONTOUR) != 0u) {
        let contour = field_pick_contour(t);
        if (contour.valid != 0u && !contour_label_gap_contains(t)) {
            data_pick_output = contour;
            return;
        }
    }
    data_pick_output = field_pick_invalid();
}

// The second dispatch: the cell under the cursor, unless the contour entry
// already wrote a candidate.
@compute @workgroup_size(1)
fn pick_field_cell() {
    if (data_pick_output.valid != 0u) {
        return;
    }
    if ((data_pick_query.data.x & DATA_PICK_FLAG_FILL) != 0u) {
        data_pick_output = field_pick_cell(data_pick_query.cursor_ndc_t.zw);
    }
}

/// The selection overlay's vertices. A picked cell or level covers the
/// chart area with `vs_main`'s quad, instance 0. A highlighted row set
/// draws one quad per row over that row's cell, two pixels wider on every
/// side so each sample the full quad covered there is still covered; a
/// polar or diagonal cell keeps the full quad, so its cost grows with the
/// plot area times the rows.
@vertex
fn vs_field_selection(
    @builtin(vertex_index) vid: u32,
    @builtin(instance_index) instance: u32,
) -> FieldSelectionOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(-1.0, 1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let corner = corners[vid];
    var out: FieldSelectionOut;
    out.pos = vec4<f32>(corner, 0.0, 1.0);
    out.axis_t = (corner + vec2<f32>(1.0, 1.0)) * 0.5;
    out.cell = data_selection.indices.zw;
    if (data_selection.indices.x != DATA_SELECTION_KIND_CELL_ROWS) {
        return out;
    }
    let x_cells = data_selection.indices.z;
    let row = bitcast<u32>(field_pool[data_selection.indices.y + instance]);
    // Outside the clip volume: a row past the matrix draws nothing.
    let hidden = vec4<f32>(2.0, 2.0, 2.0, 1.0);
    if (x_cells == 0u) {
        out.pos = hidden;
        return out;
    }
    out.cell = vec2<u32>(row % x_cells, row / x_cells);
    // A polar cell and a diagonal one (#663) keep the full quad: neither is
    // its grid bounds on screen.
    if (transform.polar_angle.x > 0.5 || field_flag(FIELD_DIAGONAL)) {
        return out;
    }
    var bounds = vec4<f32>(0.0);
    if (field_flag(FIELD_HEXAGONAL)) {
        let l = hex_lattice();
        let c = hex_center_t(l, i32(out.cell.x), i32(out.cell.y));
        // A unit-side hexagon is 2 lattice units wide and √3 tall.
        let half = vec2<f32>(abs(l.z) / 1.5, abs(l.w) * 0.5);
        bounds = vec4<f32>(c.x - half.x, c.x + half.x, c.y - half.y, c.y + half.y);
    } else {
        // The cell's four boundaries in one loop body, so the compiler
        // inlines the boundary read once rather than four times.
        var edge = array<f32, 4>(0.0, 0.0, 0.0, 0.0);
        for (var k = 0u; k < 4u; k = k + 1u) {
            let axis = k / 2u;
            let base = select(field.x_base, field.y_base, axis == 1u);
            let len = select(field.x_len, field.y_len, axis == 1u);
            edge[k] = boundary_t(base, field_pool_lanes(base), len, out.cell[axis] + k % 2u, axis, LATTICE_QUADS);
        }
        bounds = vec4<f32>(min(edge[0], edge[1]), max(edge[0], edge[1]), min(edge[2], edge[3]), max(edge[2], edge[3]));
    }
    let margin = abs(transform.pixel_to_ndc) * 0.5 * 2.0;
    if (!vec4_f32_is_finite(bounds) || !vec2_f32_is_finite(margin)) {
        out.pos = hidden;
        return out;
    }
    let lo = vec2<f32>(bounds.x, bounds.z) - margin;
    let hi = vec2<f32>(bounds.y, bounds.w) + margin;
    let t = mix(lo, hi, (corner + vec2<f32>(1.0, 1.0)) * 0.5);
    out.pos = vec4<f32>(t * 2.0 - vec2<f32>(1.0, 1.0), 0.0, 1.0);
    out.axis_t = t;
    return out;
}

// `pick_field_cell` for a heat map with a cell style (#827), its own kernel
// (`DataPickKernel::FieldCellStyle`) so a plain heat map's compiles none of
// it: the cell under the cursor, unless the pixel centre lies in a gap.
@compute @workgroup_size(1)
fn pick_field_cell_style() {
    if (data_pick_output.valid != 0u) {
        return;
    }
    if ((data_pick_query.data.x & DATA_PICK_FLAG_FILL) == 0u) {
        return;
    }
    let candidate = field_pick_cell(data_pick_query.cursor_ndc_t.zw);
    if (candidate.valid == 0u) {
        data_pick_output = candidate;
        return;
    }
    let lookup = field_lookup(field_fragment_center_t(data_pick_query.cursor_ndc_t.zw), LATTICE_QUADS);
    let s = field_cell_sample(lookup.t);
    if (!lookup.hit || !s.hit || field_cell_in_gap(lookup.t, field_cell_box(lookup.t))) {
        data_pick_output = field_pick_invalid();
        return;
    }
    data_pick_output = candidate;
}

/// Cell outlines and whole-level contour highlights from the same grid,
/// lattice and implicit-contour functions as the normal field draw.
@fragment
fn fs_data_selection(in: FieldSelectionOut) -> @location(0) vec4<f32> {
    return data_selection_color(in);
}

/// `fs_data_selection` for a labelled contour: the selected level's highlight
/// leaves the label gaps `fs_contour_labelled` leaves, with the same test.
@fragment
fn fs_data_selection_labelled(in: FieldSelectionOut) -> @location(0) vec4<f32> {
    let color = data_selection_color(in);
    if (color.a > 0.0 && data_selection.indices.x == DATA_PICK_KIND_CONTOUR_LEVEL
        && contour_label_gap_contains(in.axis_t)) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    return color;
}

@compute @workgroup_size(1)
fn cs_stream_field_pick_init() {
    var s: StreamFieldPixel;
    let cy = field_flag(FIELD_COLUMNS_ARE_Y);
    let t = data_pick_query.cursor_ndc_t.zw;
    s.x = stream_field_fresh_axis(t.x, quad_count(select(field.cols, field.rows, cy), LATTICE_QUADS));
    s.y = stream_field_fresh_axis(t.y, quad_count(select(field.rows, field.cols, cy), LATTICE_QUADS));
    stream_field_pixels[0] = s;
}

@compute @workgroup_size(1)
fn cs_stream_field_pick_final() {
    let s = stream_field_pixels[0];
    var hit = field_pick_invalid();
    if (s.x.hit != 0u && s.y.hit != 0u) {
        hit = DataPickCandidate(1u, data_pick_query.data.y, DATA_PICK_KIND_MATRIX_CELL,
            s.x.index, s.y.index, 0u, 0.0, 0u);
    }
    data_pick_output = hit;
}

@compute @workgroup_size(8, 8, 1)
fn cs_stream_field_init(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= stream_field_tile.extent) || id.z >= stream_field_tile.samples) { return; }
    let viewport = stream_field_tile.viewport;
    let pixel = vec2<f32>(id.xy + stream_field_tile.origin) + vec2<f32>(0.5);
    let screen = (pixel - viewport.xy) / viewport.zw;
    let t = field_pixel_center_t(vec2<f32>(screen.x, 1.0 - screen.y),
        vec2<f32>(stream_field_tile.chart_width, stream_field_tile.chart_height));
    var s: StreamFieldPixel;
    let cy = field_flag(FIELD_COLUMNS_ARE_Y);
    s.x = stream_field_fresh_axis(t.x, quad_count(select(field.cols, field.rows, cy), LATTICE_QUADS));
    s.y = stream_field_fresh_axis(t.y, quad_count(select(field.rows, field.cols, cy), LATTICE_QUADS));
    s.sample_marker = id.z + 1u;
    stream_field_pixels[stream_field_key(id.xy, id.z)] = s;
}

@compute @workgroup_size(8, 8, 1)
fn cs_stream_field_axis(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= stream_field_tile.extent) || id.z >= stream_field_tile.samples) { return; }
    let p = stream_field_key(id.xy, id.z);
    var s = stream_field_pixels[p];
    if (stream_field_ticket.axis == 0u) { s.x = stream_field_advance_axis(s.x); }
    else { s.y = stream_field_advance_axis(s.y); }
    stream_field_pixels[p] = s;
}

@compute @workgroup_size(8, 8, 1)
fn cs_stream_field_z(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= stream_field_tile.extent) || id.z >= stream_field_tile.samples) { return; }
    let p = stream_field_key(id.xy, id.z);
    var s = stream_field_pixels[p];
    if (s.x.hit == 0u || s.y.hit == 0u) { return; }
    let cy = field_flag(FIELD_COLUMNS_ARE_Y);
    let c = select(s.x.index, s.y.index, cy);
    let r = select(s.y.index, s.x.index, cy);
    let need = select(1u, 4u, field_flag(FIELD_INTERPOLATED));
    for (var slot = 0u; slot < need; slot = slot + 1u) {
        let dc = slot & 1u;
        let dr = slot >> 1u;
        let row = r + dr;
        if (c + dc != stream_field_ticket.column || !stream_field_has(row)) { continue; }
        s.z[slot] = stream_field_pair(row);
        s.valid_mask = s.valid_mask | (1u << slot);
    }
    stream_field_pixels[p] = s;
}

@fragment fn fs_stream_field_final(in: FieldOut) -> @location(0) vec4<f32> {
    // MSAA scissor fringes can invoke this shader outside the tile. Check
    // before unsigned subtraction: wrapping x = origin.x - 1 into u32::MAX
    // can otherwise alias the last pixel of the preceding row in storage.
    let pixel = vec2<u32>(in.pos.xy);
    if (any(pixel < stream_field_tile.origin)
        || any(pixel - stream_field_tile.origin >= stream_field_tile.extent)) { discard; }
    let s = stream_field_pixels[stream_field_fragment_key(in.pos, 0u)];
    if (s.x.phase != 5u || s.y.phase != 5u || s.x.hit == 0u || s.y.hit == 0u
        || s.sample_marker != 1u) { return vec4<f32>(0.0); }
    let cy = field_flag(FIELD_COLUMNS_ARE_Y);
    let fc = select(s.x.frac, s.y.frac, cy);
    let fr = select(s.y.frac, s.x.frac, cy);
    return field_fill_color(
        GridValue(s.z[0], (s.valid_mask & 1u) != 0u),
        GridValue(s.z[1], (s.valid_mask & 2u) != 0u),
        GridValue(s.z[2], (s.valid_mask & 4u) != 0u),
        GridValue(s.z[3], (s.valid_mask & 8u) != 0u), fc, fr, style.color_premul);
}

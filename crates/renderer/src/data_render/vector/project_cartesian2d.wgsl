// Projection layer: Cartesian 2D.
//
// One fragment of the assembled vector shader (`vector.rs`). On top of the
// `Transform` / `Style` uniforms, the hi/lo axis projection and the sample
// validity rule that every Cartesian data shader splices (`common/`), it
// adds the arrow projection the entry calls: a `VectorSample` (hi/lo origin, vector,
// colour value) becomes an `ArrowPx` (tail and tip in chart-area pixels).
//
// Pixel space here is the chart area's, centred, y up, one unit per logical
// pixel: `px = ndc / transform.pixel_to_ndc`. The glyph layer works in this
// space and the entry converts a corner back with `arrow_clip`.
//
// The 3D projection fragment (`vector/project_box3d.wgsl`, #211) replaces
// this file alone: it provides the same `project_arrow` and `arrow_clip`
// with the same `VectorSample` / `ArrowPx` types.

// ── Projection ──────────────────────────────────────────────────────────────

/// One arrow sample as the input layer produces it: the anchor as the pool's
/// `(hi, lo)` pairs, the vector, and the colour-map value. 2D inputs set z = 0.
/// `value_valid` is false where the colour column has no value for the
/// sample, which then takes `nan_color`.
struct VectorSample {
    origin_hi: vec3<f32>,
    origin_lo: vec3<f32>,
    vector: vec3<f32>,
    value: vec2<f32>,
    value_valid: bool,
    valid: bool,
};

/// An arrow in chart-area pixels, before the pivot and head are applied.
/// `depth` is the NDC depth at the tail and the tip; a flat arrow has none.
struct ArrowPx {
    tail: vec2<f32>,
    tip: vec2<f32>,
    depth: vec2<f32>,
    valid: bool,
};

/// `VectorScale::Data { factor }`: the tip is `origin + factor * vector` in
/// data units.
const VECTOR_SCALE_DATA: u32 = 0u;
/// `VectorScale::Pixels { px_per_unit }`: the screen length is
/// `px_per_unit * |vector|` along the projected data-space direction.
const VECTOR_SCALE_PIXELS: u32 = 1u;

fn ndc_to_px(ndc: vec2<f32>) -> vec2<f32> {
    return ndc / transform.pixel_to_ndc;
}

fn px_to_clip(px: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(px * transform.pixel_to_ndc, 0.0, 1.0);
}

/// The clip position of a quad corner of `arrow`: a flat arrow has no
/// depth, so this is `px_to_clip`.
fn arrow_clip(corner: vec2<f32>, arrow: ArrowPx) -> vec4<f32> {
    return px_to_clip(corner);
}

/// An arrow fragment's colour at window depth `z`: a flat chart has no
/// depth cue (#564), so the colour as it is.
fn arrow_fade(color: vec4<f32>, z: f32) -> vec4<f32> {
    return color;
}

/// `axis_px_per_unit_at` for one axis of the transform: 0 = x, 1 = y.
fn axis_px_per_unit(axis: u32, pair: vec2<f32>) -> f32 {
    if (axis == 0u) {
        let range = fma(1.0, transform.data_max.x - transform.data_min.x, transform.data_max_lo.x - transform.data_min_lo.x);
        let tx = axis_data_t(pair, transform.data_min.x, transform.data_max.x, transform.data_min_lo.x, transform.data_max_lo.x, transform.scale_log.x, transform.scale_prob.x);
        return axis_px_per_unit_at(range, transform.data_to_panel_scale.x * cut_scale_at(cuts_of(transform.breaks, transform.break_info, 0u), tx), transform.scale_log.x, transform.scale_prob.x, transform.pixel_to_ndc.x, pair);
    }
    let range = fma(1.0, transform.data_max.y - transform.data_min.y, transform.data_max_lo.y - transform.data_min_lo.y);
    let ty = axis_data_t(pair, transform.data_min.y, transform.data_max.y, transform.data_min_lo.y, transform.data_max_lo.y, transform.scale_log.y, transform.scale_prob.y);
    return axis_px_per_unit_at(range, transform.data_to_panel_scale.y * cut_scale_at(cuts_of(transform.breaks, transform.break_info, 1u), ty), transform.scale_log.y, transform.scale_prob.y, transform.pixel_to_ndc.y, pair);
}

/// Project one sample. `mode` is a `VECTOR_SCALE_*` constant and `scale` the
/// mode's factor. An anchor that is not placeable (non-finite, or non-positive
/// on a logarithmic axis) hides the arrow; in `Data` mode so does such a tip.
fn project_arrow(sample: VectorSample, mode: u32, scale: f32) -> ArrowPx {
    let tf = transform;
    var out: ArrowPx;
    out.tail = vec2<f32>(0.0, 0.0);
    out.tip = vec2<f32>(0.0, 0.0);
    out.depth = vec2<f32>(0.0, 0.0);
    out.valid = false;
    let ox = vec2<f32>(sample.origin_hi.x, sample.origin_lo.x);
    let oy = vec2<f32>(sample.origin_hi.y, sample.origin_lo.y);
    if (!sample.valid || !sample_valid(tf, ox, oy)) {
        return out;
    }
    let u = sample.vector.x;
    let v = sample.vector.y;
    if (!sample_finite(u) || !sample_finite(v)) {
        return out;
    }
    let tail = ndc_to_px(data_to_ndc(tf, ox, oy));
    var tip: vec2<f32>;
    if (mode == VECTOR_SCALE_PIXELS) {
        let direction = vec2<f32>(axis_px_per_unit(0u, ox) * u, axis_px_per_unit(1u, oy) * v);
        let direction_len = length(direction);
        let len_px = scale * length(vec2<f32>(u, v));
        if (!sample_finite(direction_len) || !sample_finite(len_px)) {
            return out;
        }
        if (direction_len > 0.0 && len_px != 0.0) {
            tip = tail + direction * (len_px / direction_len);
        } else {
            tip = tail;
        }
    } else {
        let tx = pair_add(ox, scale * u);
        let ty = pair_add(oy, scale * v);
        if (!sample_valid(tf, tx, ty)) {
            return out;
        }
        tip = ndc_to_px(data_to_ndc(tf, tx, ty));
    }
    if (!sample_finite(tail.x) || !sample_finite(tail.y) || !sample_finite(tip.x) || !sample_finite(tip.y)) {
        return out;
    }
    out.tail = tail;
    out.tip = tip;
    out.valid = true;
    return out;
}

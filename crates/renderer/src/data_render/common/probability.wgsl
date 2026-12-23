// Probability axes (#209): a probability `p` in (0, 1) drawn at `F⁻¹(p)`
// for the scale code `kind` (`Transform.scale_prob`): 1 normal, 2 Weibull,
// 3 logistic. Placing given data, so projection (CLAUDE.md rule 1).
// SHADER_COMMON.md §5.24 has the accuracy contract. CPU twin, in f64:
// `figgy_model::probability` (product), `cpu_twin` (f32, test support).
//
// Every function reads the column's `(hi, lo)` pair, not its sum: `q`, the
// distance to 1, is `(1 − hi) − lo`, whose first subtraction is exact for
// `hi ≥ 0.5` (Sterbenz), so the upper tail that `hi` alone rounds away
// survives (`hi = 1`, `lo = −1e-10` gives `q = 1e-10`).

// The floor of `p` and `q`, the one `maybe_log` uses: an extent end outside
// (0, 1) lands far past the axis end and is cut by the scissor.
const PROB_FLOOR: f32 = 1e-30;

// `p` and `q = 1 − p` of a pair.
fn prob_pq(pair: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(pair.x + pair.y, (1.0 - pair.x) - pair.y);
}

// A sample with a position for scale code `kind`: on a probability axis
// `p > 0` and `q > 0`, which also rules out a non-finite value (NaN fails
// both, ±∞ fails one); on a Web Mercator axis (code 4, #699) a latitude
// strictly between the poles.
fn prob_in_domain(pair: vec2<f32>, kind: f32) -> bool {
    if (kind > 3.5) {
        return abs(pair.x + pair.y) < 90.0;
    }
    let pq = prob_pq(pair);
    return pq.x > 0.0 && pq.y > 0.0;
}

// Wichura's AS241 PPND7 (single precision, about 1e-7 relative): `Φ⁻¹` at
// `p`, its tail measured by `r = min(p, q)` so the upper side keeps `q`.
fn prob_normal(pq: vec2<f32>) -> f32 {
    let half = pq.x - 0.5;
    if (abs(half) <= 0.425) {
        let r = 0.180625 - half * half;
        return half * (((59.10937472 * r + 159.29113202) * r + 50.434271938) * r + 3.3871327179)
            / (((67.1875636 * r + 78.757757664) * r + 17.895169469) * r + 1.0);
    }
    var r = sqrt(-log(max(min(pq.x, pq.y), PROB_FLOOR)));
    var z: f32;
    if (r <= 5.0) {
        r = r - 1.6;
        z = (((0.17023821103 * r + 1.3067284816) * r + 2.75681539) * r + 1.4234372777)
            / ((0.12021132975 * r + 0.7370016425) * r + 1.0);
    } else {
        r = r - 5.0;
        z = (((0.017337203997 * r + 0.42868294337) * r + 3.081226386) * r + 6.657905115)
            / ((0.012258202635 * r + 0.24197894225) * r + 1.0);
    }
    return select(z, -z, half < 0.0);
}

// `w = −ln(1 − p)`, the Weibull paper's inner value. Below 0.01 it is the
// series (relative error under 2e-9), because `1 − p` in f32 loses the
// small tail; above, `−ln(q)` from the exact `q`.
fn prob_weibull_w(pq: vec2<f32>) -> f32 {
    let p = max(pq.x, PROB_FLOOR);
    if (p < 0.01) {
        return p * (1.0 + p * (0.5 + p * (1.0 / 3.0 + p * (0.25 + p * 0.2))));
    }
    return -log(max(pq.y, PROB_FLOOR));
}

// `F⁻¹(p)` for scale code `kind` (> 0.5). `p` and `q` are floored, so an
// out-of-domain value gives a far, finite position (an extent's end).
fn prob_forward(pair: vec2<f32>, kind: f32) -> f32 {
    let pq = prob_pq(pair);
    if (kind < 1.5) {
        return prob_normal(pq);
    }
    if (kind < 2.5) {
        return log(prob_weibull_w(pq));
    }
    return log(max(pq.x, PROB_FLOOR)) - log(max(pq.y, PROB_FLOOR));
}

// `dF⁻¹/dp` at the pair, for a derivative in pixels per data unit
// (`axis_px_per_unit_at`): `√(2π)·exp(z²/2)`, `1/(q·w)`, `1/(p·q)`; on a
// Web Mercator axis `1/cos φ`, the slope of `merc_t` in its degree units.
fn prob_slope(pair: vec2<f32>, kind: f32) -> f32 {
    if (kind > 3.5) {
        return 1.0 / max(cos(radians(pair.x + pair.y)), 1e-6);
    }
    let pq = max(prob_pq(pair), vec2<f32>(PROB_FLOOR));
    if (kind < 1.5) {
        let z = prob_normal(pq);
        return 2.5066282746310002 * exp(0.5 * z * z);
    }
    if (kind < 2.5) {
        return 1.0 / (pq.y * prob_weibull_w(pq));
    }
    return 1.0 / (pq.x * pq.y);
}

// Numerical Recipes' `erfcc` (fractional error under 1.2e-7 everywhere).
fn prob_erfcc(x: f32) -> f32 {
    let z = abs(x);
    let t = 1.0 / (1.0 + 0.5 * z);
    let e = t * exp(-z * z - 1.26551223 + t * (1.00002368 + t * (0.37409196 + t * (0.09678418
        + t * (-0.18628806 + t * (0.27886807 + t * (-1.13520398 + t * (1.48851587
        + t * (-0.82215223 + t * 0.17087277)))))))));
    return select(2.0 - e, e, x >= 0.0);
}

// The pair `p` at `y = F⁻¹(p)`: `(p, 0)` on the lower side and `(1, −q)` on
// the upper side, so the tail survives the pair form.
fn prob_inverse(y: f32, kind: f32) -> vec2<f32> {
    // The upper tail's `q` is the lower tail's `p` at `−y` for the
    // symmetric normal and logistic maps.
    if (kind < 1.5) {
        let tail = 0.5 * prob_erfcc(abs(y) * 0.7071067811865476);
        return select(vec2<f32>(tail, 0.0), vec2<f32>(1.0, -tail), y > 0.0);
    }
    if (kind < 2.5) {
        // p = 1 − exp(−eʸ): small p is −expm1(−eʸ) ≈ eʸ − e²ʸ/2.
        let w = exp(y);
        if (w < 0.01) {
            return vec2<f32>(w * (1.0 - w * (0.5 - w * (1.0 / 6.0))), 0.0);
        }
        let q = exp(-w);
        return select(vec2<f32>(1.0 - q, 0.0), vec2<f32>(1.0, -q), q < 0.5);
    }
    let tail = 1.0 / (1.0 + exp(abs(y)));
    return select(vec2<f32>(tail, 0.0), vec2<f32>(1.0, -tail), y > 0.0);
}

// Web Mercator latitude (#699), scale code 4. The axis is drawn at
// `atanh(sin φ)`, the map chart's y, so series line up with its tiles.
// Placing given data, so projection (CLAUDE.md rule 1). An absolute
// `atanh(sin φ)` in f32 is off by pixels at street zoom, so every value is
// placed relative to the axis' lower bound φ₀ with no cancellation and no
// built-in trigonometry, whose WGSL accuracy is absolute (2⁻¹¹), not
// relative:
//
// - `d = φ − φ₀` from the column's pair less the bound's pair (exact);
// - `s = sin φ − sin φ₀ = c₀ sin d − s₀ (1 − cos d)`, with `s₀ = sin φ₀`,
//   `c₀ = cos φ₀`, `sin d` and `1 − cos d` all from their series
//   (`merc_sin_versin`; |φ₀| ≤ 85.06° and |d/2| < 90°);
// - `atanh(sin φ) − atanh(sin φ₀) = atanh(s / (c₀² − s₀ s))`, whose
//   denominator is `1 − sin φ sin φ₀` without the cancellation.
//
// In the transform `data_min` holds φ₀ and `data_max` holds φ₀ plus the
// Mercator span of the axis in degrees (computed in f64), so `range`, the
// hi/lo difference every caller already forms, is that span: the position
// is `merc_delta / range`, and `axis_px_per_unit_at` reads `prob_slope`'s
// `1/cos φ` in the same units. SHADER_COMMON.md §5.24 has the contract;
// the CPU twin (`tests/support/cpu_twin.rs`, test support) is the f64
// reference it is held to.

const MERC_DEGREES: f32 = 57.29577951308232;

// `(sin x, 1 − cos x)` for |x| ≤ π/2 by their Taylor series (error below
// 1e-8 there): relative accuracy at every size, which the built-ins lack.
fn merc_sin_versin(x: f32) -> vec2<f32> {
    let x2 = x * x;
    let s = x * (1.0 - x2 / 6.0 * (1.0 - x2 / 20.0 * (1.0 - x2 / 42.0 * (1.0 - x2 / 72.0 * (1.0 - x2 / 110.0 * (1.0 - x2 / 156.0))))));
    let v = x2 / 2.0 * (1.0 - x2 / 12.0 * (1.0 - x2 / 30.0 * (1.0 - x2 / 56.0 * (1.0 - x2 / 90.0 * (1.0 - x2 / 132.0 * (1.0 - x2 / 182.0))))));
    return vec2<f32>(s, v);
}

// `atanh(x)` for |x| < 1: the series below 1/16 (relative error under
// 1e-13), `½ ln((1 + x)/(1 − x))` above, where it is accurate relative to
// the result.
fn merc_atanh(x: f32) -> f32 {
    if (abs(x) < 0.0625) {
        let x2 = x * x;
        return x * (1.0 + x2 * (1.0 / 3.0 + x2 * (0.2 + x2 * (1.0 / 7.0 + x2 / 9.0))));
    }
    return 0.5 * log((1.0 + x) / (1.0 - x));
}

// `(sin φ₀, cos φ₀)` of the lower bound, from the series.
fn merc_bound(min_hi: f32, min_lo: f32) -> vec2<f32> {
    let b = merc_sin_versin((min_hi + min_lo) / MERC_DEGREES);
    return vec2<f32>(b.x, 1.0 - b.y);
}

// The Mercator distance from the lower bound `(min_hi, min_lo)` to `v`, in
// degrees of the axis' span units: `(atanh(sin φ) − atanh(sin φ₀))·180/π`.
// A latitude at or past a pole is outside the domain (`prob_in_domain`); it
// is clamped short of it here so the result stays finite.
fn merc_delta(v: vec2<f32>, min_hi: f32, min_lo: f32) -> f32 {
    let sc = merc_bound(min_hi, min_lo);
    // The high lanes' difference is exact (Sterbenz, or tiny next to the
    // span); the low lanes' joins at the end through the slope, never by a
    // sum with the high one. A shader compiler may reassociate float sums
    // (HLSL refactoring on DX12): `(v.x − min_hi) + (v.y − min_lo)` taken
    // as `(v.x + v.y) − …` rounds the low lane away, as WARP's placement
    // 0.4 px off at zoom 14 and 63.7° matched. Nothing here adds the two
    // lanes before the nonlinear steps, so no reordering can cancel them.
    let d_hi = clamp(v.x - min_hi, -179.0, 179.0);
    let d_lo = v.y - min_lo;
    let d = d_hi / MERC_DEGREES;
    let half = merc_sin_versin(0.5 * d);
    // sin d = 2 sin(d/2) cos(d/2), 1 − cos d = 2 sin²(d/2), from the
    // half angle so the series stay inside |x| ≤ π/2.
    let sin_d = 2.0 * half.x * (1.0 - half.y);
    let versin_d = 2.0 * half.x * half.x;
    let s = sc.y * sin_d - sc.x * versin_d;
    let denom = max(sc.y * sc.y - sc.x * s, 1e-12);
    let x = clamp(s / denom, -0.99999994, 0.99999994);
    // cos(φ₀ + d), the latitude's cosine: the Mercator slope is its
    // inverse, and the low lanes (under an ulp of the latitude) take it to
    // first order.
    let cos_phi = max(sc.y * (1.0 - versin_d) - sc.x * sin_d, 1e-6);
    return merc_atanh(x) * MERC_DEGREES + d_lo / cos_phi;
}

// The axis' Mercator span in degrees, `(max_hi − min_hi) + (max_lo −
// min_lo)`, written so no compiler can regroup the four lanes. Near a pole
// at deep zoom the span is a few hundred ulps of the latitude, so a sum a
// compiler reassociates as `(max_hi + (max_lo − min_hi)) − min_lo` or
// `(max_hi + max_lo) − (min_hi + min_lo)` rounds the low lanes away: WARP
// (DX12) drew points 1.3 px off at zoom 17 and 78.2°, and the second form
// written into the shader reproduces it on lavapipe. The high lanes'
// difference is exact (Sterbenz); the low lanes join as a ratio, and a
// division is never reordered into a sum.
fn merc_range(min_hi: f32, max_hi: f32, min_lo: f32, max_lo: f32) -> f32 {
    let high = max_hi - min_hi;
    let low = max_lo - min_lo;
    return select(high * (1.0 + low / high), low, high == 0.0);
}

// The raw data t of `v` on a Web Mercator axis whose transform holds φ₀ in
// `min` and φ₀ plus the span in `max`.
fn merc_data_t(v: vec2<f32>, min_hi: f32, max_hi: f32, min_lo: f32, max_lo: f32) -> f32 {
    return merc_delta(v, min_hi, min_lo) / merc_range(min_hi, max_hi, min_lo, max_lo);
}

// The latitude pair at raw data t, the inverse of `merc_data_t`: `s` from
// `tanh` of the Mercator distance, then `d` by Newton on
// `c₀ sin d − s₀ (1 − cos d) = s` from `d = s / c₀`, returned as
// `(min_hi, min_lo + d)` so the bound's precision stays in the pair.
fn merc_inverse(t: f32, min_hi: f32, max_hi: f32, min_lo: f32, max_lo: f32) -> vec2<f32> {
    let sc = merc_bound(min_hi, min_lo);
    let range = merc_range(min_hi, max_hi, min_lo, max_lo);
    let m = clamp(t * range / MERC_DEGREES, -20.0, 20.0);
    let e = exp(-2.0 * abs(m));
    let tanh_m = sign(m) * (1.0 - e) / (1.0 + e);
    let s = tanh_m * sc.y * sc.y / (1.0 + tanh_m * sc.x);
    var d = clamp(s / max(sc.y, 1e-6), -1.5, 1.5);
    for (var i = 0; i < 4; i = i + 1) {
        let half = merc_sin_versin(0.5 * d);
        let sin_d = 2.0 * half.x * (1.0 - half.y);
        let cos_d = 1.0 - 2.0 * half.x * half.x;
        let g = sc.y * sin_d - sc.x * (1.0 - cos_d) - s;
        let slope = sc.y * cos_d - sc.x * sin_d;
        d = clamp(d - g / select(slope, 1e-6, abs(slope) < 1e-6), -3.1, 3.1);
    }
    return vec2<f32>(min_hi, min_lo + d * MERC_DEGREES);
}

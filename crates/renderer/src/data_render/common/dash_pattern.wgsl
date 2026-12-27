// ───── Dash patterns (SHADER_COMMON.md §5.6) ─────
//
// The span walk of a dash pattern: up to eight sequential `[on, off, ...]`
// pixel lengths packed as `array<vec4<f32>, 2>` (`Style.dash`), the first
// `count` used. The line stroke, its pick and the box plot's median (#901)
// read it, so it is a fragment of its own rather than a part of
// `line_stroke.wgsl`, which also needs the arc pairs.

/// Whether the dash pattern is "on" at arc position `dist_px`. `dash` packs
/// up to eight sequential `[on, off, ...]` pixel lengths (`dash[0].xyzw`
/// first) and `count` says how many are used; zero is a solid line, and so is
/// a pattern whose spans are all zero or negative.
fn dash_pattern_on(dist_px: f32, dash: array<vec4<f32>, 2>, count: u32) -> bool {
    if count == 0u {
        return true;
    }
    // A local copy, so the spans can be indexed at run time on every
    // backend. Clamp to the 8-scalar capacity so a bad CPU-side count cannot
    // index past the array.
    var spans = dash;
    let n = min(count, 8u);
    let period = dash_period(dash, count);
    if period <= 0.0 {
        return true;
    }
    // The square-cap extension can push dist_px slightly negative at the
    // polyline start — wrap into [0, period) with the sign-safe form.
    let phase = ((dist_px % period) + period) % period;
    var acc = 0.0;
    for (var i = 0u; i < n; i = i + 1u) {
        let end = acc + max(spans[i / 4u][i % 4u], 0.0);
        acc = end;
        if phase <= end || i == n - 1u {
            // Even spans are "on", odd spans are "off". Dash membership is
            // intentionally binary so the requested pattern length stays
            // stable; antialiasing is applied to the stroke outline itself.
            return (i & 1u) == 0u;
        }
    }
    // phase == period can occur from float rounding; that point is the
    // start of the next repetition, which always opens with an "on" span.
    return true;
}

/// The length of one repetition of the dash pattern, the sum of its
/// positive spans; zero for a solid line.
// The arc distances from `dist_px`, which lies in an "off" span of `dash`,
// back to the end of the previous "on" span (x) and forward to the start of
// the next one (y). The span walk is `dash_pattern_on`'s. The picker reads
// it for a dashed line and a dashed stem (#206).
fn dash_gap(dist_px: f32, dash: array<vec4<f32>, 2>, count: u32) -> vec2<f32> {
    var spans = dash;
    let n = min(count, 8u);
    var period = 0.0;
    for (var i = 0u; i < n; i = i + 1u) {
        period = period + max(spans[i / 4u][i % 4u], 0.0);
    }
    let phase = ((dist_px % period) + period) % period;
    var acc = 0.0;
    for (var i = 0u; i < n; i = i + 1u) {
        let start = acc;
        let end = acc + max(spans[i / 4u][i % 4u], 0.0);
        acc = end;
        if phase <= end || i == n - 1u {
            return vec2<f32>(phase - start, end - phase);
        }
    }
    return vec2<f32>(0.0, 0.0);
}

fn dash_period(dash: array<vec4<f32>, 2>, count: u32) -> f32 {
    var spans = dash;
    let n = min(count, 8u);
    var period = 0.0;
    for (var i = 0u; i < n; i = i + 1u) {
        period = period + max(spans[i / 4u][i % 4u], 0.0);
    }
    return period;
}

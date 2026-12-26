// The highlight entry of a monotonic line (#651, #271, SHADER_COMMON.md
// §5.32): the rows a series highlights are logical sample indices, and the
// envelope keeps at most 4 points per pixel column, so a highlighted sample
// is drawn on the pixel column that holds it, over that column's envelope
// span. One instance per row of the set: the column comes from the sample
// index and the scalars the envelope was built with, the span from the
// column's points in the envelope's y column. No source is read (M1) and
// nothing per sample is stored (M3).
//
// `HighlightRows` is read in this entry's own way (the bases the point
// entries read hold the envelope's scalars here):
//
// | Lane | Contents |
// |---|---|
// | `bases[0]` | the row set's lane base |
// | `bases[2]` | the envelope y column's lane base |
// | `bases[3..5]` | `a`, as an f32 `(hi, lo)` pair: sample 0's column position, `(start − x_min) / x_per_pixel + margin − shift` |
// | `bases[5..7]` | `b`, a pair: the columns one sample steps, `interval / x_per_pixel` |
// | `bases[7..9]` | the aligned x range's start, a pair |
// | `bases[9]` | `x_per_pixel` (f32 bits) |
// | `bases[10]` | `margin`, the columns left of the plot |
// | `bases[11]` | the columns of the envelope, `width` |
// | `counts.x` | the rows in the set |
// | `counts.y` | the group's samples: a row at or past it draws nothing |
//
// Sample `i` is in envelope column `floor(a + i × b)`, which is slot
// `column + 1` of the upload (the lead edge is slot 0); the slot's points
// are rows `8 × slot + 2k`, `k < 4` (`renderer/monotonic.rs`).

/// Lane `k` of the parameters, as an f32.
fn mono_f32(k: u32) -> f32 {
    return bitcast<f32>(highlight_base(k));
}

/// `a × b` for an f32 `a` and a pair `b`, as a pair.
fn mono_scale(a: f32, b: vec2<f32>) -> vec2<f32> {
    let p = a * b.x;
    return normalize_grid_pair(vec2<f32>(p, fma(a, b.x, -p) + a * b.y));
}

/// The envelope column of sample `i`: `floor(a + i × b)`, the index split
/// so each part is exact in an f32.
fn mono_column(i: u32) -> i32 {
    let a = vec2<f32>(mono_f32(3u), mono_f32(4u));
    let b = vec2<f32>(mono_f32(5u), mono_f32(6u));
    let high = f32(i >> 12u) * 4096.0;
    let low = f32(i & 4095u);
    let p = add_grid_pairs(add_grid_pairs(a, mono_scale(high, b)), mono_scale(low, b));
    let whole = floor(p.x);
    return i32(whole) + i32(floor((p.x - whole) + p.y));
}

struct MonotonicHighlightOut {
    @builtin(position) pos: vec4<f32>,
};

@vertex
fn vs_monotonic_highlight(
    @location(0) quad_pos: vec2<f32>,
    @builtin(instance_index) instance: u32,
) -> MonotonicHighlightOut {
    var out: MonotonicHighlightOut;
    // Outside the clip volume: a row the envelope does not draw.
    out.pos = vec4<f32>(2.0, 2.0, 2.0, 1.0);
    let sample = highlight_row(instance);
    if (!highlight_row_drawn(sample)) {
        return out;
    }
    let column = mono_column(sample);
    let width = i32(highlight_base(11u));
    if (column < 0 || column > width) {
        return out;
    }
    // The column's span: the least and the greatest of its finite points.
    let slot = u32(column) + 1u;
    var low = vec2<f32>(0.0);
    var high = vec2<f32>(0.0);
    var found = false;
    for (var k = 0u; k < 4u; k = k + 1u) {
        let y = highlight_pair(HIGHLIGHT_BASE_Y, 8u * slot + 2u * k);
        let v = y.x + y.y;
        if (v != v || abs(v) > 3.0e38) {
            continue;
        }
        if (!found || v < low.x + low.y) {
            low = y;
        }
        if (!found || v > high.x + high.y) {
            high = y;
        }
        found = true;
    }
    if (!found) {
        return out;
    }
    // The column's centre, in data units.
    let x0 = vec2<f32>(mono_f32(7u), mono_f32(8u));
    let offset = (f32(column - i32(highlight_base(10u))) + 0.5) * mono_f32(9u);
    let x = pair_add(x0, offset);
    let tf = transform;
    let bottom = data_to_ndc(tf, x, low);
    let top = data_to_ndc(tf, x, high);
    // The stroke's half width plus the outline, on every side.
    let half_px = max(style.line_width_px, 1.0) * 0.5;
    let pad = abs(tf.pixel_to_ndc) * half_px;
    let lo = min(bottom, top) - pad;
    let hi = max(bottom, top) + pad;
    let t = (quad_pos + vec2<f32>(1.0)) * 0.5;
    out.pos = vec4<f32>(mix(lo, hi, t), 0.0, 1.0);
    return out;
}

@fragment
fn fs_monotonic_highlight(in: MonotonicHighlightOut) -> @location(0) vec4<f32> {
    return style.color_premul;
}

// The stroke of a monotonic line, one quad per pixel column (#999,
// SHADER_COMMON.md §5.40). The precise stroke draws one quad per segment,
// and each blends its antialiased edge on its own, so where pieces overlap
// an edge pixel is blended once per piece and grows dark. In an envelope
// the last point of a column, the first of the next and often the column's
// lowest or highest lie within a pixel of each other, so a steep line got a
// knot at every column. Here each instance owns one envelope column, the
// pixels whose centres lie between the column's edges, and gives each of
// them the coverage of the segment that covers it most: the largest of the
// coverages the precise stroke gives it piece by piece. Every pixel is
// drawn once, by one instance, so nothing is blended twice; a pixel the
// precise stroke paints with one piece gets that piece's coverage.
//
// The envelope is read from the pool through the highlight layout's
// parameters (`highlight_rows.wgsl`), as `monotonic_highlight_entry.wgsl`
// reads it:
//
// | Lane | Contents |
// |---|---|
// | `bases[1]`, `bases[2]` | the envelope's x and y columns |
// | `bases[7..9]` | the aligned x range's start, a pair |
// | `bases[9]` | `x_per_pixel` (f32 bits) |
// | `bases[10]` | `margin`, the columns left of the plot |
// | `counts.x` | the upload's slots (the instance count) |
//
// Slot `s` of the upload holds envelope column `s - 1` (slot 0 is the lead
// edge sample, the last slot the trail edge sample), 8 rows a slot: point
// `k` at row `8s + 2k`, and at row `8s + 2k + 1` a copy of it when the line
// goes on to the next point, NaN when it breaks. An empty slot repeats the
// last point before it, or is NaN where the line breaks. Nothing per point
// is stored: every distance is measured again on every draw.

/// The whole sample's `(hi, lo)` pair of row `row` of the column at lane
/// base `base`, its lanes `lanes` read once by the caller.
fn mono_row(base: u32, lanes: u32, row: u32) -> vec2<f32> {
    let word = column_value_word(base, lanes, row);
    return column_value(
        lanes,
        bitcast<f32>(highlight_pool[word]),
        bitcast<f32>(highlight_pool[word + 1u]),
    );
}

fn mono_lanes(k: u32) -> u32 {
    return highlight_pool[column_header_word(highlight_base(k))];
}

/// The left edge of envelope column `column`, in pixels: the aligned x
/// range's start plus `column - margin` columns. Both neighbours of an edge
/// compute it with this one expression, so their quads share it exactly.
fn mono_edge_px(tf: Transform, column: i32) -> f32 {
    let x0 = vec2<f32>(bitcast<f32>(highlight_base(7u)), bitcast<f32>(highlight_base(8u)));
    let xpp = bitcast<f32>(highlight_base(9u));
    let x = pair_add(x0, f32(column - i32(highlight_base(10u))) * xpp);
    return data_to_px(tf, x, vec2<f32>(1.0, 0.0)).x;
}

/// The precise stroke's anti-aliasing fringe (`LINE_AA_EXTENT_PX` of
/// `line_stroke.wgsl`, which this module does not splice).
const MONO_AA_EXTENT_PX: f32 = 0.5;

/// The half width of the precise stroke's quad: the stroke's half width
/// and its anti-aliasing fringe (`line_stroke_vertex`).
fn mono_quad_half_px() -> f32 {
    return max(style.line_width_px, 1.0) * 0.5 + MONO_AA_EXTENT_PX;
}

/// How far from a segment's end its quad reaches: the square cap's corner.
fn mono_reach_px() -> f32 {
    return mono_quad_half_px() * 1.4142136 + 0.0625;
}

/// The slots on each side of a column whose segments can reach it. The
/// points of slot `s + k` lie in their own column, `k - 1` whole columns
/// past this one's far edge, so once `k - 1` columns span the reach no
/// piece between two of them reaches this column; the piece from the last
/// slot read into the next one is read too (`mono_rows`).
fn mono_reach_slots(column_px: f32) -> u32 {
    return u32(ceil(mono_reach_px() / max(column_px, 1.0e-3)));
}

/// Point row `row` in NDC, whether it is a drawn sample, and its stored
/// `(x, y)` pairs, which tell a repeated point from its neighbour exactly.
struct MonoPoint {
    ndc: vec2<f32>,
    ok: bool,
    raw: vec4<f32>,
};

fn mono_point(tf: Transform, lanes_x: u32, lanes_y: u32, row: u32) -> MonoPoint {
    let x = mono_row(highlight_base(HIGHLIGHT_BASE_X), lanes_x, row);
    let y = mono_row(highlight_base(HIGHLIGHT_BASE_Y), lanes_y, row);
    var out: MonoPoint;
    out.raw = vec4<f32>(x, y);
    out.ok = sample_valid(tf, x, y);
    out.ndc = select(vec2<f32>(0.0), data_to_ndc(tf, x, y), out.ok);
    return out;
}

/// Whether the line goes on past point row `row`: its marker row is
/// finite.
fn mono_goes_on(lanes_x: u32, row: u32) -> bool {
    let x = mono_row(highlight_base(HIGHLIGHT_BASE_X), lanes_x, row + 1u);
    return sample_finite(x.x) & sample_finite(x.y);
}

/// The segment `a → b` (NDC) clipped as the precise stroke clips it, in
/// pixels.
fn mono_clip(a: vec2<f32>, b: vec2<f32>) -> mat2x2<f32> {
    let pad = abs(transform.pixel_to_ndc) * (max(style.line_width_px, 1.0) + 2.0);
    let c = clip_solid_segment(a, b, pad);
    let a_px = c[0] / transform.pixel_to_ndc;
    // Two equal ends stay equal after the division, as the precise
    // stroke's do (#63): a GPU may divide the same coordinate twice to
    // values an ulp apart, and the piece would get a length and a
    // direction from rounding, its square cap turned at random.
    let b_px = select(c[1] / transform.pixel_to_ndc, a_px, all(c[0] == c[1]));
    return mat2x2<f32>(a_px, b_px);
}

/// The first point after slot `slot` when the slot is empty and carries the
/// line on (it repeats the last point before it): the first point of the
/// first slot that does not repeat it, found by a lower bound with a fixed
/// step count (a data-ended loop is avoided in new WGSL, #922). `ok` is
/// false when the slot is not such a slot or no point follows.
fn mono_point_after_run(tf: Transform, lanes_x: u32, lanes_y: u32, slot: u32) -> MonoPoint {
    var none: MonoPoint;
    none.ok = false;
    let slots = highlight_rows.counts.x;
    if (slot == 0u || slot >= slots) {
        return none;
    }
    let base_x = highlight_base(HIGHLIGHT_BASE_X);
    let carried = mono_row(base_x, lanes_x, 8u * slot - 2u);
    if (!mono_goes_on(lanes_x, 8u * slot - 2u)) {
        return none;
    }
    let first = mono_row(base_x, lanes_x, 8u * slot);
    if (any(first != carried)) {
        return none;
    }
    // Slots `slot..q` repeat the carried point; `q` is the first that does
    // not (its first point is the next sample, or NaN).
    var lo = slot + 1u;
    var len = slots - lo;
    for (var step = 0u; step < 32u; step = step + 1u) {
        let half = len / 2u;
        let mid = min(lo + half, slots - 1u);
        let same = len > 0u && all(mono_row(base_x, lanes_x, 8u * mid) == carried);
        lo = select(lo, mid + 1u, same);
        len = select(half, len - half - 1u, same && len > 0u);
    }
    if (lo >= slots) {
        return none;
    }
    return mono_point(tf, lanes_x, lanes_y, 8u * lo);
}

struct MonotonicStrokeOut {
    @builtin(position) pos: vec4<f32>,
    // The fragment's position in pixels (NDC over `pixel_to_ndc`).
    @location(0) px: vec2<f32>,
    @location(1) @interpolate(flat) slot: u32,
    // The first point after a carried run past the reach, in NDC (`ok`
    // in `w`).
    @location(2) @interpolate(flat) after: vec4<f32>,
};

/// The rows a column's instance reads: from the last point of the slot
/// before its reach to the first point of the slot after it, point rows
/// only (even rows), clamped to the upload.
fn mono_rows(slot: u32, reach: u32) -> vec2<u32> {
    let slots = highlight_rows.counts.x;
    let first_slot = select(0u, slot - reach, slot > reach);
    let start = select(0u, 8u * first_slot - 2u, first_slot > 0u);
    let end = 8u * min(slot + reach + 1u, slots - 1u);
    return vec2<u32>(start, end);
}

@vertex
fn vs_monotonic_stroke(
    @location(0) quad_pos: vec2<f32>,
    @builtin(instance_index) slot: u32,
) -> MonotonicStrokeOut {
    var out: MonotonicStrokeOut;
    out.pos = vec4<f32>(2.0, 2.0, 2.0, 1.0);
    out.slot = slot;
    let slots = highlight_rows.counts.x;
    // The edge slots lie past the margin: they own no pixel, and are read
    // as neighbours only.
    if (slot == 0u || slot + 1u >= slots) {
        return out;
    }
    let tf = transform;
    let column = i32(slot) - 1;
    let left = mono_edge_px(tf, column);
    let right = mono_edge_px(tf, column + 1);
    let lo_x = min(left, right);
    let hi_x = max(left, right);
    let reach_px = mono_reach_px();
    let reach = mono_reach_slots(hi_x - lo_x);
    let lanes_x = mono_lanes(HIGHLIGHT_BASE_X);
    let lanes_y = mono_lanes(HIGHLIGHT_BASE_Y);
    let rows = mono_rows(slot, reach);
    // The vertical span of every segment within reach of the column,
    // clipped to the column's x range widened by the reach.
    let x_lo = lo_x - reach_px;
    let x_hi = hi_x + reach_px;
    var y_lo = 3.0e38;
    var y_hi = -3.0e38;
    var prev = mono_point(tf, lanes_x, lanes_y, rows.x);
    var prev_on = mono_goes_on(lanes_x, rows.x);
    for (var row = rows.x + 2u; row <= rows.y; row = row + 2u) {
        let p = mono_point(tf, lanes_x, lanes_y, row);
        if (prev.ok && prev_on && p.ok) {
            let s = mono_clip(prev.ndc, p.ndc);
            let y = mono_span_y(s[0], s[1], x_lo, x_hi);
            y_lo = min(y_lo, y.x);
            y_hi = max(y_hi, y.y);
        }
        prev = p;
        prev_on = mono_goes_on(lanes_x, row);
    }
    let after = mono_point_after_run(tf, lanes_x, lanes_y, min(slot + reach + 1u, slots - 1u));
    if (after.ok && prev.ok) {
        let s = mono_clip(prev.ndc, after.ndc);
        let y = mono_span_y(s[0], s[1], x_lo, x_hi);
        y_lo = min(y_lo, y.x);
        y_hi = max(y_hi, y.y);
    }
    if (y_lo > y_hi) {
        return out;
    }
    let t = (quad_pos + vec2<f32>(1.0)) * 0.5;
    let px = vec2<f32>(
        mix(lo_x, hi_x, t.x),
        mix(y_lo - reach_px, y_hi + reach_px, t.y),
    );
    out.px = px;
    out.pos = vec4<f32>(px * transform.pixel_to_ndc, 0.0, 1.0);
    out.after = vec4<f32>(after.ndc, 0.0, select(0.0, 1.0, after.ok));
    return out;
}

/// The y range (`x` least, `y` greatest) of segment `a → b` (pixels) over
/// `x_lo..x_hi`; empty (`x > y`) when it does not reach that range.
fn mono_span_y(a: vec2<f32>, b: vec2<f32>, x_lo: f32, x_hi: f32) -> vec2<f32> {
    let lo = max(min(a.x, b.x), x_lo);
    let hi = min(max(a.x, b.x), x_hi);
    if (lo > hi) {
        return vec2<f32>(3.0e38, -3.0e38);
    }
    let dx = b.x - a.x;
    let t0 = select(0.0, clamp((lo - a.x) / dx, 0.0, 1.0), abs(dx) > 0.0);
    let t1 = select(1.0, clamp((hi - a.x) / dx, 0.0, 1.0), abs(dx) > 0.0);
    let y0 = mix(a.y, b.y, t0);
    let y1 = mix(a.y, b.y, t1);
    return vec2<f32>(min(y0, y1), max(y0, y1));
}

/// The standard 4x sample positions as offsets from the pixel centre, in
/// framebuffer pixels (`centre.rs`'s `SAMPLE_OFFSETS`).
const MONO_SAMPLE_OFFSETS: array<vec2<f32>, 4> = array<vec2<f32>, 4>(
    vec2<f32>(-0.125, -0.375),
    vec2<f32>(0.375, -0.125),
    vec2<f32>(-0.375, 0.125),
    vec2<f32>(0.125, 0.375),
);

/// The viewport depth of each of the four 1-sample passes (`centre.rs`'s
/// `PASS_DEPTH`): this entry writes depth 0, so a fragment at one of them
/// is in that pass.
const MONO_PASS_DEPTH: array<f32, 4> = array<f32, 4>(0.3125, 0.4375, 0.5625, 0.6875);

/// The samples a fragment stands for and where they lie, in pixels from
/// `px`. The precise stroke shades once, at the pixel centre, and the
/// rasteriser keeps the samples inside the piece's quad: in a 4x target
/// the fragment's covered samples (`mask`), in pass `k` of the four
/// 1-sample passes sample `k`, in a 1-sample target the centre.
struct MonoSamples {
    offsets: array<vec2<f32>, 4>,
    held: u32,
};

fn mono_samples(depth: f32, mask: u32) -> MonoSamples {
    var out: MonoSamples;
    // Framebuffer y runs down; `px` follows NDC over `pixel_to_ndc`.
    let flip = vec2<f32>(sign(transform.pixel_to_ndc.x), -sign(transform.pixel_to_ndc.y));
    out.held = 1u;
    out.offsets[0] = vec2<f32>(0.0);
    var pass_index = 4u;
    for (var k = 0u; k < 4u; k = k + 1u) {
        if (depth == MONO_PASS_DEPTH[k]) {
            pass_index = k;
        }
    }
    if (pass_index < 4u) {
        out.offsets[0] = MONO_SAMPLE_OFFSETS[pass_index] * flip;
    } else if (highlight_rows.counts.y == 4u) {
        out.held = mask & 15u;
        for (var k = 0u; k < 4u; k = k + 1u) {
            out.offsets[k] = MONO_SAMPLE_OFFSETS[k] * flip;
        }
    }
    return out;
}

/// What the precise stroke gives pixel `p` with the piece `a → b`
/// (pixels, clipped), or nothing when `drawn` is false: in `x` its
/// coverage, the square-capped rectangle's signed distance through the
/// stroke's smoothstep at the pixel centre, as wide as the distance's
/// `fwidth` (at least half a pixel); in `y` the bits of the samples
/// (`samples`) inside the piece's quad. The derivative is taken where the
/// precise stroke takes it, over the same 2x2 pixels, so it reads the
/// same values: the call stays in uniform control flow (no return or
/// branch before it), and a piece not drawn is masked after it.
fn mono_piece_coverage(
    p: vec2<f32>,
    a: vec2<f32>,
    b: vec2<f32>,
    drawn: bool,
    samples: MonoSamples,
) -> vec2<f32> {
    let delta = b - a;
    let len = length(delta);
    // A zero-length piece collapses its quad (`line_stroke_vertex`).
    let has_length = len > 1e-6;
    let dir = select(vec2<f32>(1.0, 0.0), delta / max(len, 1e-6), has_length);
    let normal = vec2<f32>(-dir.y, dir.x);
    let half_w = max(style.line_width_px, 1.0) * 0.5;
    let geom = half_w + MONO_AA_EXTENT_PX;
    let d = p - a;
    // `line_stroke_distance` (line_stroke.wgsl) of the piece's frame.
    let local = vec2<f32>(dot(d, dir) - len * 0.5, dot(d, normal));
    let q = abs(local) - vec2<f32>(len * 0.5 + half_w, half_w);
    let signed_dist = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0);
    let aa = max(fwidth(signed_dist), 0.5);
    let coverage = 1.0 - smoothstep(-aa, aa, signed_dist);
    let extent = vec2<f32>(len * 0.5 + geom, geom);
    var inside = 0u;
    for (var k = 0u; k < 4u; k = k + 1u) {
        let o = samples.offsets[k];
        let at = local + vec2<f32>(dot(o, dir), dot(o, normal));
        let bit = 1u << k;
        if ((samples.held & bit) != 0u && all(abs(at) <= extent)) {
            inside = inside | bit;
        }
    }
    let keep = drawn && has_length && inside != 0u;
    return select(vec2<f32>(0.0), vec2<f32>(coverage, f32(inside)), keep);
}

/// Each sample's coverage raised to the piece's where the piece's quad
/// holds the sample.
fn mono_take(best: vec4<f32>, piece: vec2<f32>) -> vec4<f32> {
    let bits = u32(piece.y);
    let hit = vec4<bool>(
        (bits & 1u) != 0u,
        (bits & 2u) != 0u,
        (bits & 4u) != 0u,
        (bits & 8u) != 0u,
    );
    return select(best, max(best, vec4<f32>(piece.x)), hit);
}

/// The fragment's inputs: the vertex output and the samples it covers.
struct MonotonicStrokeIn {
    @builtin(position) pos: vec4<f32>,
    @location(0) px: vec2<f32>,
    @location(1) @interpolate(flat) slot: u32,
    @location(2) @interpolate(flat) after: vec4<f32>,
    @builtin(sample_mask) mask: u32,
};

@fragment
fn fs_monotonic_stroke(in: MonotonicStrokeIn) -> @location(0) vec4<f32> {
    let tf = transform;
    let slot = in.slot;
    let column = i32(slot) - 1;
    // The reach and the loop's length come from uniforms only (every
    // column is equally wide), so each piece's derivative is taken in
    // uniform control flow; the rows themselves follow the slot.
    let reach = mono_reach_slots(abs(mono_edge_px(tf, 1) - mono_edge_px(tf, 0)));
    let steps = 8u * reach + 5u;
    let lanes_x = mono_lanes(HIGHLIGHT_BASE_X);
    let lanes_y = mono_lanes(HIGHLIGHT_BASE_Y);
    let rows = mono_rows(slot, reach);
    let p = in.px;
    let samples = mono_samples(in.pos.z, in.mask);
    // Each sample's largest coverage of a piece whose quad holds it: the
    // precise stroke's, blended by its largest piece instead of once per
    // piece.
    var best = vec4<f32>(0.0);
    var prev = mono_point(tf, lanes_x, lanes_y, rows.x);
    var prev_on = mono_goes_on(lanes_x, rows.x);
    for (var k = 0u; k < steps; k = k + 1u) {
        let row = rows.x + 2u * (k + 1u);
        let in_rows = row <= rows.y;
        let read = min(row, rows.y);
        let next = mono_point(tf, lanes_x, lanes_y, read);
        let s = mono_clip(prev.ndc, next.ndc);
        // A repeated point (an empty slot, or a slot with fewer points
        // than rows) is no piece, as a zero-length segment draws nothing
        // in the precise stroke. Its stored pairs are compared, not its
        // NDC: a GPU may evaluate the same transform at two call sites to
        // values an ulp apart (fused or not), and the piece would get a
        // direction from rounding (#999).
        let repeated = all(prev.raw == next.raw);
        let drawn = in_rows && prev.ok && prev_on && next.ok && !repeated;
        best = mono_take(best, mono_piece_coverage(p, s[0], s[1], drawn, samples));
        if (in_rows) {
            prev = next;
            prev_on = mono_goes_on(lanes_x, read);
        }
    }
    let s = mono_clip(prev.ndc, in.after.xy);
    let after = in.after.w > 0.5 && prev.ok;
    best = mono_take(best, mono_piece_coverage(p, s[0], s[1], after, samples));
    let held = samples.held;
    let count = countOneBits(held);
    let picked = vec4<f32>(
        f32(held & 1u),
        f32((held >> 1u) & 1u),
        f32((held >> 2u) & 1u),
        f32((held >> 3u) & 1u),
    );
    // The fragment's value goes to each of its samples: their mean keeps
    // the resolve the samples' own mean.
    let coverage = dot(best, picked) / f32(max(count, 1u));
    if (coverage <= 0.0) {
        discard;
    }
    return faded(style.color_premul * coverage);
}

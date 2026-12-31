// ── Fish and Muller plots (#674, SHADER_COMMON.md §5.36) ────────────────
//
// A fish series' bands, over the polygon module's group 2
// (`common/polygon_params.wgsl`): instance `p` is the band of clone
// `p / (T - 1)` between times `j = p % (T - 1)` and `j + 1`. The vertex
// stage places the band's two edges at both times and at the times on
// either side from the fish column's layout record (`fish_lower`, a walk
// up the clone's root path), gives each edge a monotone slope at both
// times and draws one quad over them; the fragment follows each edge
// between the times on its cubic Hermite curve and covers its pixel by its
// distance to both. The record is the host's fractions and the sums the
// registration wrote; positions, curves, coverage and colour are computed
// on every draw and never stored (CLAUDE.md rules 1 and 2). A vertex costs
// four walks of the clone's depth; the draw, the clones times the time
// segments times the band pixels, the host's to budget (rule 10).
//
// Under this module `bases` is `[record lane base, time column lane base,
// times T, bands]`, `color.z` the clones and `look.w` the layout.

/// `PolygonParams.look.w`: children centred in their parent (the fish plot).
const FISH_LAYOUT_CENTERED: f32 = 0.0;
/// `PolygonParams.look.w`: children stacked from the parent's lower edge
/// (the Muller plot).
const FISH_LAYOUT_STACKED: f32 = 1.0;

// The layout record (`column_pool/fish_layout.rs`) holds a block per clone
// and one for the virtual root after them: two header pairs (parent row and
// depth; index among its siblings and its children), then per time the
// clone's fraction as `(hi, lo)` and `(earlier siblings' sum, children's
// sum)`.

/// The first pair of clone `c`'s block.
fn fish_block(c: u32) -> u32 {
    return c * (2u + 2u * polygon.bases.z);
}

fn fish_words(c: u32, k: u32) -> vec2<u32> {
    let v = polygon_pair(polygon.bases.x, fish_block(c) + k);
    return vec2<u32>(bitcast<u32>(v.x), bitcast<u32>(v.y));
}

fn fish_fraction(c: u32, t: u32) -> f32 {
    let v = polygon_pair(polygon.bases.x, fish_block(c) + 2u + 2u * t);
    return v.x + v.y;
}

/// Clone `c`'s earlier siblings' sum and its children's sum at time `t`.
fn fish_sums(c: u32, t: u32) -> vec2<f32> {
    return polygon_pair(polygon.bases.x, fish_block(c) + 3u + 2u * t);
}

/// Clone `c`'s lower edge at time `t`, in data units: the walk up its root
/// path adds, at every clone on it, the earlier siblings' sum and, centred,
/// the parent's free room shared out in equal gaps. A pre-order record
/// names a smaller row as every parent, so the walk ends at the virtual
/// root; a parent that is not smaller ends it too.
fn fish_lower(c: u32, t: u32) -> f32 {
    let clones = polygon.color.z;
    let centered = polygon.look.w == FISH_LAYOUT_CENTERED;
    var lower = 0.0;
    var node = c;
    loop {
        if (node >= clones) {
            break;
        }
        let parent = fish_words(node, 0u).x;
        if (parent < clones && parent >= node) {
            break;
        }
        lower = lower + fish_sums(node, t).x;
        if (centered) {
            let place = fish_words(node, 1u).x;
            let siblings = fish_words(parent, 1u).y;
            let free = max(fish_fraction(parent, t) - fish_sums(parent, t).y, 0.0);
            lower = lower + free * f32(place + 1u) / f32(siblings + 1u);
        }
        node = parent;
    }
    return lower;
}

/// One fish band between two times, in the draw's pixel frame.
struct FishSegment {
    /// The pixel x at its first and second time.
    x: vec2<f32>,
    /// Lower and upper edge at the first time, then at the second.
    y: vec4<f32>,
    /// Each edge's slope (pixel y per pixel x) at the time, in the order of
    /// `y`.
    m: vec4<f32>,
    clone: u32,
    /// Whether it can be drawn: both times and all four edges placed, and
    /// a fraction above 0 at one of the times.
    ok: bool,
};

/// Clone `c` at time `j` in pixels: `x`, its lower and upper edge, and
/// `w` 1 when all three are placed.
fn fish_knot(t: Transform, c: u32, j: u32) -> vec4<f32> {
    let x = polygon_pair(polygon.bases.y, j);
    let lo = fish_lower(c, j);
    let a = data_to_px(t, x, vec2<f32>(lo, 0.0));
    let b = data_to_px(t, x, vec2<f32>(lo + fish_fraction(c, j), 0.0));
    var placed = 0.0;
    if (sample_valid(t, x, vec2<f32>(lo, 0.0))
        && sample_finite(a.x) && sample_finite(a.y) && sample_finite(b.y)) {
        placed = 1.0;
    }
    return vec4<f32>(a.x, a.y, b.y, placed);
}

/// The slope of a monotone curve at a time between secants `d0` and `d1`
/// (Fritsch and Butland): their harmonic mean when they agree in sign,
/// flat at a turn. The curve then never leaves the range of the two
/// sample levels around each segment.
fn fish_slope(d0: f32, d1: f32) -> f32 {
    if (d0 * d1 <= 0.0) {
        return 0.0;
    }
    return 2.0 * d0 * d1 / (d0 + d1);
}

/// The secants of the lower and upper edge from knot `k0` to knot `k1`,
/// or 0 where either is not placed or they share an x.
fn fish_secants(k0: vec4<f32>, k1: vec4<f32>) -> vec2<f32> {
    let dx = k1.x - k0.x;
    if (k0.w < 0.5 || k1.w < 0.5 || abs(dx) <= 0.0) {
        return vec2<f32>(0.0);
    }
    return (k1.yz - k0.yz) / dx;
}

fn fish_segment(t: Transform, p: u32) -> FishSegment {
    var out: FishSegment;
    out.ok = false;
    let times = polygon.bases.z;
    if (times < 2u || p >= polygon.bases.w) {
        return out;
    }
    let c = p / (times - 1u);
    let j = p % (times - 1u);
    out.clone = c;
    if (!(fish_fraction(c, j) > 0.0 || fish_fraction(c, j + 1u) > 0.0)) {
        return out;
    }
    // The knots at times j - 1 to j + 2, one call site in a loop so the
    // walk is compiled once; a time outside the series stays unplaced.
    var knots = array<vec4<f32>, 4>(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    for (var q = 0u; q < 4u; q = q + 1u) {
        if ((q == 0u && j == 0u) || j + q > times) {
            continue;
        }
        knots[q] = fish_knot(t, c, j + q - 1u);
    }
    let k0 = knots[1];
    let k1 = knots[2];
    if (k0.w < 0.5 || k1.w < 0.5) {
        return out;
    }
    // Each edge's slope comes from the secants on either side of its time;
    // the first and last times, which lack one, are flat.
    let mid = fish_secants(k0, k1);
    let before = fish_secants(knots[0], k0);
    let after = fish_secants(k1, knots[3]);
    out.x = vec2<f32>(k0.x, k1.x);
    out.y = vec4<f32>(k0.y, k0.z, k1.y, k1.z);
    out.m = vec4<f32>(
        fish_slope(before.x, mid.x),
        fish_slope(before.y, mid.y),
        fish_slope(mid.x, after.x),
        fish_slope(mid.y, after.y),
    );
    out.ok = true;
    return out;
}

/// One edge between two times: its pixel y and slope at the time's share
/// `u` of span `h`, from the levels `y0`, `y1` and slopes `m0`, `m1` (the
/// cubic Hermite curve).
fn fish_edge(u: f32, h: f32, y0: f32, y1: f32, m0: f32, m1: f32) -> vec2<f32> {
    let u2 = u * u;
    let u3 = u2 * u;
    let y = (2.0 * u3 - 3.0 * u2 + 1.0) * y0 + (u3 - 2.0 * u2 + u) * h * m0
        + (3.0 * u2 - 2.0 * u3) * y1 + (u3 - u2) * h * m1;
    var dy = 0.0;
    if (abs(h) > 0.0) {
        dy = ((6.0 * u2 - 6.0 * u) * (y0 - y1)) / h + (3.0 * u2 - 4.0 * u + 1.0) * m0
            + (3.0 * u2 - 2.0 * u) * m1;
    }
    return vec2<f32>(y, dy);
}

/// A fish band's look at pixel centre `centre`: `x` its coverage, `y` the
/// distance to its nearer edge, `z` its width there, all in pixels. Between
/// the two times each edge follows the monotone cubic through the sample
/// levels with slopes `m` ([`fish_segment`]), so it passes through every
/// sample and never leaves the range of the two around it; the distance to
/// an edge is its vertical distance over the edge's slope.
fn fish_shade(x: vec2<f32>, y: vec4<f32>, m: vec4<f32>, centre: vec2<f32>) -> vec3<f32> {
    let span = x.y - x.x;
    var u = 0.0;
    if (abs(span) > 0.0) {
        u = clamp((centre.x - x.x) / span, 0.0, 1.0);
    }
    let ea = fish_edge(u, span, y.x, y.z, m.x, m.z);
    let eb = fish_edge(u, span, y.y, y.w, m.y, m.w);
    var top = ea.x;
    var bottom = eb.x;
    var dtop = ea.y;
    var dbottom = eb.y;
    if (eb.x < ea.x) {
        top = eb.x;
        bottom = ea.x;
        dtop = eb.y;
        dbottom = ea.y;
    }
    let inside_top = (centre.y - top) / sqrt(1.0 + dtop * dtop);
    let inside_bottom = (bottom - centre.y) / sqrt(1.0 + dbottom * dbottom);
    let cover = clamp(
        clamp(inside_top + 0.5, 0.0, 1.0) + clamp(inside_bottom + 0.5, 0.0, 1.0) - 1.0,
        0.0,
        1.0,
    );
    return vec3<f32>(cover, min(abs(inside_top), abs(inside_bottom)), bottom - top);
}

struct FishOut {
    @builtin(position) pos: vec4<f32>,
    /// The fragment's position in the draw's pixel frame.
    @location(0) px: vec2<f32>,
    /// The band's clone.
    @location(1) @interpolate(flat) clone: u32,
    /// The band's pixel x at its two times.
    @location(2) @interpolate(flat) x: vec2<f32>,
    /// Its lower and upper edge in pixels at its first time, then at its
    /// second.
    @location(3) @interpolate(flat) y: vec4<f32>,
    /// Each edge's slope at the two times (`FishSegment.m`).
    @location(4) @interpolate(flat) m: vec4<f32>,
};

/// One quad over fish band `p` (a clone between two times), spanning its
/// two times and its edges grown by `pad` pixels, or a hidden vertex when
/// it cannot be drawn.
fn fish_quad(p: u32, vertex: u32, pad: f32) -> FishOut {
    var out: FishOut;
    out.px = vec2<f32>(0.0);
    out.pos = POLYGON_HIDDEN;
    out.clone = 0u;
    out.x = vec2<f32>(0.0);
    out.y = vec4<f32>(0.0);
    out.m = vec4<f32>(0.0);
    let tf = transform;
    let band = fish_segment(tf, p);
    if (!band.ok) {
        return out;
    }
    out.clone = band.clone;
    out.x = band.x;
    out.y = band.y;
    out.m = band.m;
    let lo = vec2<f32>(
        min(band.x.x, band.x.y),
        min(min(band.y.x, band.y.y), min(band.y.z, band.y.w)) - pad,
    );
    let hi = vec2<f32>(
        max(band.x.x, band.x.y),
        max(max(band.y.x, band.y.y), max(band.y.z, band.y.w)) + pad,
    );
    var corner = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
    );
    let px = mix(lo, hi, corner[vertex % 6u]);
    out.px = px;
    out.pos = vec4<f32>(px * tf.pixel_to_ndc, 0.0, 1.0);
    return out;
}

@vertex
fn vs_fish(@builtin(instance_index) p: u32, @builtin(vertex_index) vertex: u32) -> FishOut {
    return fish_quad(p, vertex, polygon.look.y + 1.0);
}

/// The fill and the outline of the fragment's band, premultiplied.
@fragment
fn fs_fish(in: FishOut) -> @location(0) vec4<f32> {
    let own = polygon_color(in.clone);
    let band = fish_shade(in.x, in.y, in.m, in.px);
    let fill = own * (band.x * clamp(polygon.look.x, 0.0, 1.0));
    let half = polygon.look.y;
    if (half <= 0.0) {
        return faded(fill);
    }
    var stroke = own;
    if (polygon.outline_color.a >= 0.0) {
        let c = polygon.outline_color;
        stroke = vec4<f32>(c.rgb * c.a, c.a);
    }
    // A band thinner than a pixel fades its stroke with it, so a clone
    // that emerges from a point does not draw a line before it.
    let cover = clamp(half + 0.5 - band.y, 0.0, 1.0) * clamp(polygon.look.z, 0.0, 1.0)
        * clamp(band.z, 0.0, 1.0);
    let s = stroke * cover;
    return faded(s + fill * (1.0 - s.a));
}

/// The band instance `i` outlines: `i` for the picked clone's bands; for a
/// highlighted row set (#651) band `i % (times - 1)` of clone
/// `rows[i / (times - 1)]`, a row past the clones naming no band.
fn fish_selection_band(i: u32) -> u32 {
    if (data_selection.indices.x != DATA_SELECTION_KIND_POLYGON_ROWS) {
        return i;
    }
    let times = polygon.bases.z;
    if (times < 2u) {
        return polygon.bases.w;
    }
    let per = times - 1u;
    let clone = bitcast<u32>(polygon_pool[data_selection.indices.y + i / per]);
    if (clone >= polygon.color.z) {
        return polygon.bases.w;
    }
    return clone * per + i % per;
}

@vertex
fn vs_fish_selection(@builtin(instance_index) i: u32, @builtin(vertex_index) vertex: u32) -> FishOut {
    return fish_quad(fish_selection_band(i), vertex, polygon_selection_half() + 1.0);
}

/// The picked clone's highlight, or each highlighted one's: a stroke along
/// its bands' edges in the selection's colour, as wide as the outline plus
/// the selection's outline width.
@fragment
fn fs_fish_selection(in: FishOut) -> @location(0) vec4<f32> {
    let half = polygon_selection_half();
    let kind = data_selection.indices.x;
    if ((kind != DATA_SELECTION_KIND_POLYGON && kind != DATA_SELECTION_KIND_POLYGON_ROWS) || half <= 0.0) {
        return vec4<f32>(0.0);
    }
    let band = fish_shade(in.x, in.y, in.m, in.px);
    let cover = clamp(half + 0.5 - band.y, 0.0, 1.0) * clamp(band.z, 0.0, 1.0);
    return data_selection.color_premul * cover;
}

// ───── Typed data pick (compute entry) ──────────────────────────────────────
//
// `pick_fish` answers the clone under the cursor: one invocation per band
// shades the cursor as the fragment shades its pixel. A band answers
// inside its fill at distance 0, or within the pick reach of its edges'
// ink; the answer names its clone as a polygon. `pick_reduce_fish` folds
// the workgroups' partials (`common/polygon_pick.wgsl`).

/// A fish band's answer (#674): inside its fill at distance 0, or within
/// the pick reach of its edges' ink. The answer names the band's clone.
fn fish_pick_candidate(p: u32, cursor: vec2<f32>) -> DataPickCandidate {
    let band = fish_segment(transform, p);
    if (!band.ok || cursor.x < min(band.x.x, band.x.y) || cursor.x > max(band.x.x, band.x.y)) {
        return polygon_pick_invalid();
    }
    let shade = fish_shade(band.x, band.y, band.m, cursor);
    var distance = 3.0e38;
    if (polygon.look.x > 0.0 && shade.x > 0.5) {
        distance = 0.0;
    }
    var half = 0.0;
    if (polygon.look.y > 0.0 && polygon.look.z > 0.0) {
        half = polygon.look.y;
    }
    let reach = max(data_pick_query.limits.x, 0.0);
    if (shade.z > 0.0 && shade.y <= half + reach) {
        distance = min(distance, max(shade.y - half, 0.0));
    }
    if (distance > 1.0e38) {
        return polygon_pick_invalid();
    }
    return DataPickCandidate(
        1u, data_pick_query.data.y, DATA_PICK_KIND_POLYGON, band.clone, 0u, 0u, distance, band.clone,
    );
}

@compute @workgroup_size(64)
fn pick_fish(
    @builtin(local_invocation_index) local_index: u32,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    figgy_zero_workgroup(local_index);
    let group = workgroup_id.x + workgroup_id.y * groups.x;
    let p = group * POLYGON_PICK_WORKGROUP_SIZE + local_index;
    var best = polygon_pick_invalid();
    if (p < polygon.bases.w) {
        let tf = transform;
        best = fish_pick_candidate(p, polygon_pick_cursor(tf));
    }
    let folded = polygon_pick_fold(local_index, best);
    if (local_index == 0u) {
        data_pick_partials[group] = folded;
    }
}

@compute @workgroup_size(64)
fn pick_reduce_fish(@builtin(local_invocation_index) local_index: u32) {
    figgy_zero_workgroup(local_index);
    polygon_pick_reduce(local_index);
}

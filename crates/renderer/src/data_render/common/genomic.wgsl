// ── Genomic coordinate axes (#645, SHADER_COMMON.md §5.31) ──────────────────
//
// A series on a genomic axis gives, per row, a segment index (its segment
// column) and a position in base pairs (its value column). The draw places
// the row at the drawn genome coordinate `start[segment] + position`, as an
// exact `(hi, lo)` pair, and hands that pair to the ordinary axis path:
// projection only (CLAUDE.md rule 1), nothing stored per row (rule 2).
//
// The start table, `genomic_starts`, is declared by the module's binding
// fragment: beside the transform at group 0 binding 1 in a genomic draw
// pipeline (`genomic_draw_binding.wgsl`), in the pick's own group in a
// pick kernel (`gpu_pick/nearest_project_genomic.wgsl`). Its first two
// pairs are a header:
//
//     [0] = (x segment count as u32 bits, 1.0)
//     [1] = (y segment count as u32 bits, NaN)
//     [2] = (x kept record count, y kept record count), as u32 bits
//
// then the x axis' starts from pair 3 and the y axis' from pair 3 plus the
// x count, one
// `(hi, lo)` pair per segment of the table, by table index. A hidden segment
// holds NaN, so its rows are invalid samples and a line breaks there. An
// axis with a count of 0 is not genomic: its values pass through unchanged.
//
// A compressed axis (#670) has kept records after both axes' starts, the
// x axis' then the y axis', four pairs each, sorted by segment and start:
//
//     (segment as u32 bits, scale)  start  end  end_drawn
//
// A record keeps `start..end` of its segment at full scale, its end drawn
// `end_drawn` past the segment's start, and squeezes the span after it, up to
// the next record of its segment or the segment's end, by `scale` (drawn
// width over length, f32: a squeezed span's place is appearance). Each
// compressed segment leads with a zero-length record at 0 for the span
// before its first kept interval. A segment with no record is drawn at
// full scale. CPU writer: `renderer::genomic::write_starts`.

/// The segment index of a segment column's `(hi, lo)` pair, or
/// `0xffffffff` for a value that names no segment (negative, not finite or
/// not an integer). `hi` is an integer-valued f32 and `lo` a small integer
/// for every index a `u32` column writes, so the sum is exact in integers.
fn genomic_segment(seg: vec2<f32>) -> u32 {
    let ok = (seg.x == floor(seg.x)) & (seg.y == floor(seg.y)) & (seg.x >= 0.0)
        & (seg.x < 4294967040.0) & (abs(seg.y) < 16777216.0);
    if (!ok) {
        return 0xffffffffu;
    }
    // A negative `lo` wraps the sum back below `hi`.
    return u32(seg.x) + bitcast<u32>(i32(seg.y));
}

/// `a + b` for two `(hi, lo)` pairs as an exact `(hi, lo)` pair: the error
/// of the `hi` sum (two-sum) joins the `lo` parts, so a position deep in a
/// 3 Gbp genome keeps every base pair. The two-sum holds only if each sum
/// rounds once, in this order. Shader compilers may treat float arithmetic
/// as associative (HLSL without `precise`, so DXC; Mesa's NIR), which folds
/// or reorders the error term away. So every step is an `fma` with `one`,
/// the header's 1.0 read at run time: a compiler does not reassociate
/// across the intrinsic, and cannot fold a product with a value it does not
/// know. `fma(one, x, y)` is `x + y` rounded once.
fn genomic_pair_add(a: vec2<f32>, b: vec2<f32>, one: f32) -> vec2<f32> {
    let s = fma(one, a.x, b.x);
    let bb = fma(one, s, -a.x);
    let e = fma(one, fma(-one, fma(-one, bb, s), a.x), fma(-one, bb, b.x));
    return vec2<f32>(s, fma(one, e, fma(one, a.y, b.y)));
}

/// Whether the `(hi, lo)` pair `a` is at most `b`; both are normalized
/// (`|lo|` at most half an ulp of `hi`), as every writer leaves them.
fn genomic_pair_le(a: vec2<f32>, b: vec2<f32>) -> bool {
    return (a.x < b.x) | ((a.x == b.x) & (a.y <= b.y));
}

/// Where position `v` of segment `index` is drawn from the segment's
/// start on a compressed axis (#670): through the last kept record of the
/// segment at or before `v` (a binary search over the axis' `n` records
/// from pair `first`, log2 of the record count per call, no bound), or
/// `v` itself when the segment has none.
fn genomic_compress(first: u32, n: u32, index: u32, v: vec2<f32>, one: f32) -> vec2<f32> {
    var lo = 0u;
    var hi = n;
    loop {
        if (lo >= hi) {
            break;
        }
        let mid = lo + (hi - lo) / 2u;
        let at = first + mid * 4u;
        let segment = bitcast<u32>(genomic_starts[at].x);
        if ((segment < index) | ((segment == index) & genomic_pair_le(genomic_starts[at + 1u], v))) {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    if (lo == 0u) {
        return v;
    }
    let at = first + (lo - 1u) * 4u;
    let head = genomic_starts[at];
    if (bitcast<u32>(head.x) != index) {
        return v;
    }
    // Both sides measure from the record's end: `v - end` exactly in the
    // kept interval, scaled in the squeezed span after it (one pair add
    // each, so the body stays small where every call site inlines it).
    let past = genomic_pair_add(v, -genomic_starts[at + 2u], one);
    let squeezed = (past.x > 0.0) | ((past.x == 0.0) & (past.y > 0.0));
    let step = select(past, vec2<f32>((past.x + past.y) * head.y, 0.0), squeezed);
    return genomic_pair_add(genomic_starts[at + 3u], step, one);
}

// Whether this pipeline places positions through a compressed axis' kept
// records (#670). Only a chart with a compressed axis creates its genomic
// pipelines with it on (`GENOMIC_COMPRESSED_CONSTANTS`): with it off the
// compiler drops `genomic_compress`, which on lavapipe slowed every genomic
// draw by about a tenth even when no axis had records.
override GENOMIC_COMPRESSED: bool = false;

/// The drawn genome coordinate of value `v` on axis `axis` (0 = x, 1 = y)
/// whose row names segment `seg`: `v` itself on an axis that is not
/// genomic, NaN for a segment past the table.
fn genomic_axis_value(axis: u32, seg: vec2<f32>, v: vec2<f32>) -> vec2<f32> {
    let count = bitcast<u32>(genomic_starts[axis].x);
    if (count == 0u) {
        return v;
    }
    let x_count = bitcast<u32>(genomic_starts[0].x);
    let y_count = bitcast<u32>(genomic_starts[1].x);
    let base = select(3u + x_count, 3u, axis == 0u);
    let index = genomic_segment(seg);
    if (index >= count) {
        // The header's NaN: a browser refuses a NaN constant in WGSL.
        return vec2<f32>(genomic_starts[1].y);
    }
    let one = genomic_starts[0].y;
    let records = bitcast<vec2<u32>>(genomic_starts[2]);
    let n = select(records.y, records.x, axis == 0u);
    var position = v;
    if (GENOMIC_COMPRESSED && n > 0u) {
        let first = 3u + x_count + y_count + select(records.x * 4u, 0u, axis == 0u);
        position = genomic_compress(first, n, index, v, one);
    }
    return genomic_pair_add(genomic_starts[base + index], position, one);
}

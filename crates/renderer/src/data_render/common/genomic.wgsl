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
//
// then the x axis' starts from pair 2 and the y axis' from pair 2 plus the
// x count, one
// `(hi, lo)` pair per segment of the table, by table index. A hidden segment
// holds NaN, so its rows are invalid samples and a line breaks there. An
// axis with a count of 0 is not genomic: its values pass through unchanged.
// CPU writer: `renderer::genomic::write_starts`.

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

/// The drawn genome coordinate of value `v` on axis `axis` (0 = x, 1 = y)
/// whose row names segment `seg`: `v` itself on an axis that is not
/// genomic, NaN for a segment past the table.
fn genomic_axis_value(axis: u32, seg: vec2<f32>, v: vec2<f32>) -> vec2<f32> {
    let count = bitcast<u32>(genomic_starts[axis].x);
    if (count == 0u) {
        return v;
    }
    let x_count = bitcast<u32>(genomic_starts[0].x);
    let base = select(2u + x_count, 2u, axis == 0u);
    let index = genomic_segment(seg);
    if (index >= count) {
        // The header's NaN: a browser refuses a NaN constant in WGSL.
        return vec2<f32>(genomic_starts[1].y);
    }
    return genomic_pair_add(genomic_starts[base + index], v, genomic_starts[0].y);
}

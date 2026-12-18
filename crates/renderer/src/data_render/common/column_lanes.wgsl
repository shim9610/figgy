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

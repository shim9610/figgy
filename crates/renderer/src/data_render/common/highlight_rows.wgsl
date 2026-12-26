// ── Highlighted rows (#651, SHADER_COMMON.md §5.32) ─────────────────────────
//
// A series that names a row set (`SeriesConfig::highlight_rows`) draws its
// highlight as one instanced draw: instance `i` is row `rows[i]` of the
// series. A highlight entry reads the row and every column of that row from
// the pool by lane base (`column_lanes.wgsl`) instead of from vertex slots,
// because a vertex slot steps by instance and cannot jump to a row.
//
// Group 1: binding 0 is the style (`style.wgsl`), 1 the pool, 2 these
// parameters. Nothing per row is stored: the rows are the host's row set,
// read in place.

struct HighlightRows {
    // Lane bases, by `HIGHLIGHT_BASE_*`. A column the series does not read
    // takes the x column's base, as a vertex slot takes x as filler.
    bases: array<vec4<u32>, 3>,
    // x: the rows in the set (the instance count); y: the rows the series
    // draws, so a row at or past it draws nothing.
    counts: vec4<u32>,
};

@group(1) @binding(1) var<storage, read> highlight_pool: array<u32>;
@group(1) @binding(2) var<uniform> highlight_rows: HighlightRows;

const HIGHLIGHT_BASE_ROWS: u32 = 0u;
const HIGHLIGHT_BASE_X: u32 = 1u;
const HIGHLIGHT_BASE_Y: u32 = 2u;
// The third component: a ternary series' `c`, a 3D series' height.
const HIGHLIGHT_BASE_THIRD: u32 = 3u;
const HIGHLIGHT_BASE_STYLE_INDEX: u32 = 4u;
const HIGHLIGHT_BASE_COLOR: u32 = 5u;
const HIGHLIGHT_BASE_SIZE: u32 = 6u;
const HIGHLIGHT_BASE_X_SEGMENT: u32 = 7u;
const HIGHLIGHT_BASE_Y_SEGMENT: u32 = 8u;

/// Lane base `k` (`HIGHLIGHT_BASE_*`).
fn highlight_base(k: u32) -> u32 {
    return highlight_rows.bases[k / 4u][k % 4u];
}

/// The row instance `i` highlights: the row set's `u32` lane `i`.
fn highlight_row(i: u32) -> u32 {
    return highlight_pool[column_value_word(highlight_base(HIGHLIGHT_BASE_ROWS), 1u, i)];
}

/// Whether `row` is a row the series draws.
fn highlight_row_drawn(row: u32) -> bool {
    return row < highlight_rows.counts.y;
}

/// Value `row` of the column at lane base `k`, as the `(hi, lo)` pair every
/// reader takes.
fn highlight_pair(k: u32, row: u32) -> vec2<f32> {
    let base = highlight_base(k);
    let lanes = highlight_pool[column_header_word(base)];
    let word = column_value_word(base, lanes, row);
    return column_value(
        lanes,
        bitcast<f32>(highlight_pool[word]),
        bitcast<f32>(highlight_pool[word + 1u]),
    );
}

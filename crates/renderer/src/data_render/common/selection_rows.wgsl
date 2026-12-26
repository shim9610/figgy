// ── Selection rows (#651, SHADER_COMMON.md §5.33) ───────────────────────────
//
// A selection entry of the category family (category bars, boxes, range
// bars, range links, violins and raw points) draws instance `i` at row `i`.
// A highlight's style (`style.shape_id == SELECTION_ROWS_SHAPE`) draws it at
// row `rows[i]` of the row set a series highlights
// (`SeriesConfig::highlight_rows`) instead, so one draw outlines every row
// of the set: `style.cap_half_px` holds (as bits) the row set's `u32` lane
// base in the pool and `style.dash_len` its length. The family reads
// neither lane otherwise. Nothing per row is stored: the rows are the
// host's row set, read in place.

const SELECTION_ROWS_SHAPE: u32 = 0xfffffffeu;

/// Whether this draw's style is a highlight's.
fn selection_rows_on() -> bool {
    return style.shape_id == SELECTION_ROWS_SHAPE;
}

/// Row `k` of the highlighted row set.
fn selection_rows_at(k: u32) -> u32 {
    return bitcast<u32>(category_pool[bitcast<u32>(style.cap_half_px) + k]);
}

/// The row instance `i` draws: `i`, or a highlight's row `i` of its set.
fn category_selection_row(i: u32) -> u32 {
    if (!selection_rows_on()) {
        return i;
    }
    return selection_rows_at(i);
}

/// Whether a highlight's row set holds `row`: a scan of the set, for the
/// violin outline, whose instances are segments rather than rows. Its cost
/// grows with the segments times the set's length; the renderer documents
/// it (`SHADER_COMMON.md` §5.33) and never caps it (rule 10).
fn selection_rows_hold(row: u32) -> bool {
    for (var k = 0u; k < style.dash_len; k = k + 1u) {
        if (selection_rows_at(k) == row) {
            return true;
        }
    }
    return false;
}

// The highlight input of the scatter modules (#651): what every highlight
// ring entry shares, the row's columns read from the pool
// (`highlight_rows.wgsl`) and the picked ring's fragment. The plain, ternary
// and 3D entries are `scatter_highlight_entry.wgsl`, the genomic ones
// `scatter_genomic_highlight_entry.wgsl`; each module splices this fragment
// and one of them, so neither carries the other's entries.

/// The plain input of the row instance `i` highlights, and whether that row
/// is drawn. A row past the series reads row 0 and is masked.
fn highlight_plain_in(quad_pos: vec2<f32>, i: u32) -> HighlightPlainIn {
    let row = highlight_row(i);
    let drawn = highlight_row_drawn(row);
    let at = select(0u, row, drawn);
    var out: HighlightPlainIn;
    out.p = VsIn(quad_pos, highlight_pair(HIGHLIGHT_BASE_X, at), highlight_pair(HIGHLIGHT_BASE_Y, at));
    out.row = at;
    out.drawn = drawn;
    return out;
}

struct HighlightPlainIn {
    p: VsIn,
    row: u32,
    drawn: bool,
};

/// The mapped input of `plain`'s row: its style index, colour and size
/// values (the x column's when the series maps none, as a vertex slot).
fn highlight_mapped_in(plain: HighlightPlainIn) -> VsMappedIn {
    return VsMappedIn(
        plain.p.quad_pos,
        plain.p.x,
        plain.p.y,
        highlight_pair(HIGHLIGHT_BASE_STYLE_INDEX, plain.row).x,
        highlight_pair(HIGHLIGHT_BASE_COLOR, plain.row),
        highlight_pair(HIGHLIGHT_BASE_SIZE, plain.row),
    );
}

/// The third component of `plain`'s row: a ternary `c` or a 3D height.
fn highlight_third(plain: HighlightPlainIn) -> vec2<f32> {
    return highlight_pair(HIGHLIGHT_BASE_THIRD, plain.row);
}

@fragment
fn fs_highlight_ring(in: VsPickRingOut) -> @location(0) vec4<f32> {
    return pick_ring_fragment(in);
}

// The highlight entries of the scatter module (#651): the rings of the rows
// a series highlights (`highlight_rows.wgsl`), one instance per row of the
// set. Each entry reads its row's columns from the pool and then runs the
// picked ring's own vertex and fragment functions, so a highlighted point
// is ringed exactly as a clicked one. Assembled into its own module
// (`SCATTER_HIGHLIGHT_SHADER_BY_SET`), compiled only once a series that
// highlights rows is drawn.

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

@vertex
fn vs_highlight_ring(@location(0) quad_pos: vec2<f32>, @builtin(instance_index) i: u32) -> VsPickRingOut {
    let tf = transform;
    let h = highlight_plain_in(quad_pos, i);
    let p = h.p;
    return ring_vertex(p, h.row, h.drawn && sample_valid(tf, p.x, p.y), data_to_ndc(tf, p.x, p.y));
}

@vertex
fn vs_highlight_ring_mapped(@location(0) quad_pos: vec2<f32>, @builtin(instance_index) i: u32) -> VsPickRingOut {
    let tf = transform;
    let h = highlight_plain_in(quad_pos, i);
    let p = h.p;
    return mapped_ring_vertex(highlight_mapped_in(h), h.row, h.drawn && sample_valid(tf, p.x, p.y), data_to_ndc(tf, p.x, p.y));
}

@vertex
fn vs_highlight_ring_ternary(@location(0) quad_pos: vec2<f32>, @builtin(instance_index) i: u32) -> VsPickRingOut {
    let h = highlight_plain_in(quad_pos, i);
    let p = h.p;
    let c = highlight_third(h);
    return ring_vertex(p, h.row, h.drawn && ternary_sample_valid(p.x, p.y, c), ternary_ndc(transform, p.x, p.y, c));
}

@vertex
fn vs_highlight_ring_ternary_mapped(@location(0) quad_pos: vec2<f32>, @builtin(instance_index) i: u32) -> VsPickRingOut {
    let h = highlight_plain_in(quad_pos, i);
    let p = h.p;
    let c = highlight_third(h);
    return mapped_ring_vertex(highlight_mapped_in(h), h.row, h.drawn && ternary_sample_valid(p.x, p.y, c), ternary_ndc(transform, p.x, p.y, c));
}

@vertex
fn vs_highlight_ring_3d(@location(0) quad_pos: vec2<f32>, @builtin(instance_index) i: u32) -> VsPickRingOut {
    let h = highlight_plain_in(quad_pos, i);
    let p = h.p;
    let z = highlight_third(h);
    let live = project_box_live(view3d_point_t(p.x, p.y, z));
    return ring_vertex(p, h.row, h.drawn && view3d_point_valid(transform, p.x, p.y, z), live.xy / live.w);
}

@vertex
fn vs_highlight_ring_3d_mapped(@location(0) quad_pos: vec2<f32>, @builtin(instance_index) i: u32) -> VsPickRingOut {
    let h = highlight_plain_in(quad_pos, i);
    let p = h.p;
    let z = highlight_third(h);
    let live = project_box_live(view3d_point_t(p.x, p.y, z));
    return mapped_ring_vertex(highlight_mapped_in(h), h.row, h.drawn && view3d_point_valid(transform, p.x, p.y, z), live.xy / live.w);
}

@fragment
fn fs_highlight_ring(in: VsPickRingOut) -> @location(0) vec4<f32> {
    return pick_ring_fragment(in);
}

// The genomic highlight entries (#651, #645): the highlight rings of a
// series on a genomic axis, its row's segment values read from the pool and
// placed with `genomic_axis_value` as the genomic ring entries place a
// vertex slot's. Assembled with the highlight input
// (`scatter_highlight_input.wgsl`) into the genomic highlight module
// (`SCATTER_GENOMIC_HIGHLIGHT_SHADER_BY_SET`).

/// `h`'s row placed on the genomic axes.
fn highlight_genomic(h: HighlightPlainIn) -> HighlightPlainIn {
    var out = h;
    out.p.x = genomic_axis_value(0u, highlight_pair(HIGHLIGHT_BASE_X_SEGMENT, h.row), h.p.x);
    out.p.y = genomic_axis_value(1u, highlight_pair(HIGHLIGHT_BASE_Y_SEGMENT, h.row), h.p.y);
    return out;
}

@vertex
fn vs_highlight_ring_genomic(@location(0) quad_pos: vec2<f32>, @builtin(instance_index) i: u32) -> VsPickRingOut {
    let tf = transform;
    let h = highlight_genomic(highlight_plain_in(quad_pos, i));
    let p = h.p;
    return ring_vertex(p, h.row, h.drawn && sample_valid(tf, p.x, p.y), data_to_ndc(tf, p.x, p.y));
}

@vertex
fn vs_highlight_ring_genomic_mapped(@location(0) quad_pos: vec2<f32>, @builtin(instance_index) i: u32) -> VsPickRingOut {
    let tf = transform;
    let h = highlight_genomic(highlight_plain_in(quad_pos, i));
    let p = h.p;
    return mapped_ring_vertex(highlight_mapped_in(h), h.row, h.drawn && sample_valid(tf, p.x, p.y), data_to_ndc(tf, p.x, p.y));
}

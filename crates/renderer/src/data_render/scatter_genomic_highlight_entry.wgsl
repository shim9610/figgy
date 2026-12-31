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

// The markers of a row set's rows on a genomic axis (#1040): the plain
// row-set markers (`scatter_highlight_entry.wgsl`) with the row placed by
// `highlight_genomic`.

@vertex
fn vs_rows_marker_genomic(@location(0) quad_pos: vec2<f32>, @builtin(instance_index) i: u32) -> VsOut {
    let tf = transform;
    let h = highlight_genomic(highlight_plain_in(quad_pos, i));
    let p = h.p;
    return scatter_vertex(p, h.drawn && sample_valid(tf, p.x, p.y), data_to_ndc(tf, p.x, p.y));
}

@vertex
fn vs_rows_marker_genomic_mapped(@location(0) quad_pos: vec2<f32>, @builtin(instance_index) i: u32) -> VsMappedOut {
    let tf = transform;
    let h = highlight_genomic(highlight_plain_in(quad_pos, i));
    let p = h.p;
    return mapped_vertex(highlight_mapped_in(h), h.row, h.drawn && sample_valid(tf, p.x, p.y), data_to_ndc(tf, p.x, p.y));
}

@fragment
fn fs_rows_marker_genomic(in: VsOut) -> @location(0) vec4<f32> {
    return marker_fragment(in);
}

@fragment
fn fs_rows_marker_genomic_mapped(in: VsMappedOut) -> @location(0) vec4<f32> {
    return mapped_marker_fragment(in);
}

@fragment
fn fs_rows_marker_genomic_body(in: VsOut) -> @location(0) vec4<f32> {
    return faded(marker_fragment(in));
}

@fragment
fn fs_rows_marker_genomic_mapped_body(in: VsMappedOut) -> @location(0) vec4<f32> {
    return faded(mapped_marker_fragment(in));
}

// The highlight entries of the scatter module (#651): the rings of the rows
// a series highlights (`highlight_rows.wgsl`), one instance per row of the
// set. Each entry reads its row's columns from the pool
// (`scatter_highlight_input.wgsl`) and then runs the picked ring's own
// vertex functions, so a highlighted point is ringed exactly as a clicked
// one. Assembled into its own module (`SCATTER_HIGHLIGHT_SHADER_BY_SET`),
// compiled only once a series that highlights rows is drawn.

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

// The markers of a row set's rows (#1040, SHADER_COMMON.md §5.43): row
// `rows[i]` for instance `i`, its columns read from the pool, drawn by the
// marker's own vertex and fragment functions in the series' own style
// (group 1 binds the series' marker style, not a ring's). The highlighted
// rows of a dimmed series (`RowsLook::Dim`) draw at full opacity
// (`fs_rows_marker*`); a draw order (`SeriesConfig::draw_order`) draws the
// series' markers themselves (`fs_rows_marker*_body`), faded with the rest
// of the series' bodies.

@vertex
fn vs_rows_marker(@location(0) quad_pos: vec2<f32>, @builtin(instance_index) i: u32) -> VsOut {
    let tf = transform;
    let h = highlight_plain_in(quad_pos, i);
    let p = h.p;
    return scatter_vertex(p, h.drawn && sample_valid(tf, p.x, p.y), data_to_ndc(tf, p.x, p.y));
}

@vertex
fn vs_rows_marker_mapped(@location(0) quad_pos: vec2<f32>, @builtin(instance_index) i: u32) -> VsMappedOut {
    let tf = transform;
    let h = highlight_plain_in(quad_pos, i);
    let p = h.p;
    return mapped_vertex(highlight_mapped_in(h), h.row, h.drawn && sample_valid(tf, p.x, p.y), data_to_ndc(tf, p.x, p.y));
}

@vertex
fn vs_rows_marker_ternary(@location(0) quad_pos: vec2<f32>, @builtin(instance_index) i: u32) -> VsOut {
    let h = highlight_plain_in(quad_pos, i);
    let p = h.p;
    let c = highlight_third(h);
    return scatter_vertex(p, h.drawn && ternary_sample_valid(p.x, p.y, c), ternary_ndc(transform, p.x, p.y, c));
}

@vertex
fn vs_rows_marker_ternary_mapped(@location(0) quad_pos: vec2<f32>, @builtin(instance_index) i: u32) -> VsMappedOut {
    let h = highlight_plain_in(quad_pos, i);
    let p = h.p;
    let c = highlight_third(h);
    return mapped_vertex(highlight_mapped_in(h), h.row, h.drawn && ternary_sample_valid(p.x, p.y, c), ternary_ndc(transform, p.x, p.y, c));
}

@vertex
fn vs_rows_marker_3d(@location(0) quad_pos: vec2<f32>, @builtin(instance_index) i: u32) -> VsOut {
    let h = highlight_plain_in(quad_pos, i);
    var out = point_3d_vertex(VsZIn(quad_pos, h.p.x, h.p.y, highlight_third(h)));
    if (!h.drawn) {
        out.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
    }
    return out;
}

@vertex
fn vs_rows_marker_3d_mapped(@location(0) quad_pos: vec2<f32>, @builtin(instance_index) i: u32) -> VsMappedOut {
    let h = highlight_plain_in(quad_pos, i);
    let m = highlight_mapped_in(h);
    var out = mapped_point_3d_vertex(
        VsZMappedIn(quad_pos, m.x, m.y, m.style_index, m.color_value, m.size_value, highlight_third(h)),
        h.row,
    );
    if (!h.drawn) {
        out.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
    }
    return out;
}

@fragment
fn fs_rows_marker(in: VsOut) -> @location(0) vec4<f32> {
    return marker_fragment(in);
}

@fragment
fn fs_rows_marker_mapped(in: VsMappedOut) -> @location(0) vec4<f32> {
    return mapped_marker_fragment(in);
}

@fragment
fn fs_rows_marker_body(in: VsOut) -> @location(0) vec4<f32> {
    return faded(marker_fragment(in));
}

@fragment
fn fs_rows_marker_mapped_body(in: VsMappedOut) -> @location(0) vec4<f32> {
    return faded(mapped_marker_fragment(in));
}

@fragment
fn fs_rows_marker_3d(in: VsOut) -> @location(0) vec4<f32> {
    return depth_cue(marker_fragment(in), in.pos.z);
}

@fragment
fn fs_rows_marker_3d_mapped(in: VsMappedOut) -> @location(0) vec4<f32> {
    return depth_cue(mapped_marker_fragment(in), in.pos.z);
}

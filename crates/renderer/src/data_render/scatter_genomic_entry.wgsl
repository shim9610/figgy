// The genomic scatter entries (#645): the markers and pick rings of a series
// on a genomic axis, its segment columns at the slots after the plain or
// mapped ones (`VsGenomicIn`, `VsGenomicMappedIn`). Each entry places the
// row at its drawn genome coordinate (`genomic.wgsl`) and then runs the
// plain entry's own vertex and fragment functions, so a genomic marker is
// drawn, ringed and picked exactly as a plain one. The module holds the
// scatter functions without the plain entries (`scatter_entry.wgsl`). Assembled into its own module
// (`SCATTER_GENOMIC_SHADER_BY_SET`), compiled only once a genomic chart is
// drawn.

struct VsGenomicIn {
    @location(0) quad_pos: vec2<f32>,
    @location(1) x: vec2<f32>,
    @location(2) y: vec2<f32>,
    @location(3) x_segment: vec2<f32>,
    @location(4) y_segment: vec2<f32>,
};

struct VsGenomicMappedIn {
    @location(0) quad_pos: vec2<f32>,
    @location(1) x: vec2<f32>,
    @location(2) y: vec2<f32>,
    @location(3) style_index: f32,
    @location(4) color_value: vec2<f32>,
    @location(5) size_value: vec2<f32>,
    @location(6) x_segment: vec2<f32>,
    @location(7) y_segment: vec2<f32>,
};

fn genomic_plain_in(in: VsGenomicIn) -> VsIn {
    return VsIn(
        in.quad_pos,
        genomic_axis_value(0u, in.x_segment, in.x),
        genomic_axis_value(1u, in.y_segment, in.y),
    );
}

fn genomic_mapped_in(in: VsGenomicMappedIn) -> VsMappedIn {
    return VsMappedIn(
        in.quad_pos,
        genomic_axis_value(0u, in.x_segment, in.x),
        genomic_axis_value(1u, in.y_segment, in.y),
        in.style_index,
        in.color_value,
        in.size_value,
    );
}

@vertex
fn vs_genomic(in: VsGenomicIn) -> VsOut {
    let tf = transform;
    let p = genomic_plain_in(in);
    return scatter_vertex(p, sample_valid(tf, p.x, p.y), data_to_ndc(tf, p.x, p.y));
}

@vertex
fn vs_genomic_mapped(in: VsGenomicMappedIn, @builtin(instance_index) inst: u32) -> VsMappedOut {
    let tf = transform;
    let p = genomic_mapped_in(in);
    return mapped_vertex(p, inst, sample_valid(tf, p.x, p.y), data_to_ndc(tf, p.x, p.y));
}

@vertex
fn vs_pick_ring_genomic(in: VsGenomicIn, @builtin(instance_index) inst: u32) -> VsPickRingOut {
    let tf = transform;
    let p = genomic_plain_in(in);
    return ring_vertex(p, inst, sample_valid(tf, p.x, p.y), data_to_ndc(tf, p.x, p.y));
}

@vertex
fn vs_pick_ring_genomic_mapped(in: VsGenomicMappedIn, @builtin(instance_index) inst: u32) -> VsPickRingOut {
    let tf = transform;
    let p = genomic_mapped_in(in);
    return mapped_ring_vertex(p, inst, sample_valid(tf, p.x, p.y), data_to_ndc(tf, p.x, p.y));
}

@fragment
fn fs_genomic(in: VsOut) -> @location(0) vec4<f32> {
    return faded(marker_fragment(in));
}

@fragment
fn fs_genomic_mapped(in: VsMappedOut) -> @location(0) vec4<f32> {
    return faded(mapped_marker_fragment(in));
}

@fragment
fn fs_pick_ring_genomic(in: VsPickRingOut) -> @location(0) vec4<f32> {
    return pick_ring_fragment(in);
}

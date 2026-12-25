// A genomic line's segments (#645, SHADER_COMMON.md §5.31): each end placed
// at its drawn genome coordinate on the line's genomic axis
// (`ArcParams.genomic_axis`, its segment column at `c_base`) before the
// path between them is measured, so the dash phase follows the stroke
// `vs_line_genomic_x` / `_y` draws. Its own entry, so the flat `seg_init`
// reads no start table and keeps its layout; this one binds the start table
// beside the transform in group 0 (`genomic_draw_binding.wgsl`).

fn genomic_arc_value(axis: u32, base: u32, i: u32) -> vec2<f32> {
    let v = point_pair(base, i);
    if (params.genomic_axis != axis) {
        return v;
    }
    return genomic_axis_value(axis, point_pair(params.c_base, i), v);
}

@compute @workgroup_size(256)
fn seg_init_genomic(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if (i >= params.len) {
        return;
    }
    let g = params.start + i;
    if (g == 0u) {
        dst[0] = vec2<u32>(0u, 0u);
        return;
    }
    let xa = genomic_arc_value(0u, params.x_base, g - 1u);
    let ya = genomic_arc_value(1u, params.y_base, g - 1u);
    let xb = genomic_arc_value(0u, params.x_base, g);
    let yb = genomic_arc_value(1u, params.y_base, g);
    let tf = transform;
    let valid = sample_valid(tf, xa, ya) && sample_valid(tf, xb, yb);
    seg_store(g, valid, select(0.0, path_px(xa, ya, xb, yb), valid));
}

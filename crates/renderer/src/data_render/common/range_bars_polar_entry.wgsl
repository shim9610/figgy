// ───── Polar charts (#666) ─────
//
// A bar on a polar chart is its sector alone (`range_polar_bar`): the
// draw, the picked ring and the pick of the rectangular entries
// (`range_bars_entry.wgsl`), with the sector in place of the rounded rect,
// in modules and pipelines of their own.

@vertex
fn vs_range_bars_polar(@builtin(vertex_index) vi: u32, @builtin(instance_index) i: u32) -> RangeVsOut {
    // A lit highlight's row (#1040), as `vs_category_bars`.
    let row = category_selection_row(i);
    if (vi / BOX_PLOT_QUAD_VERTICES != RANGE_QUAD_BODY || row >= category_params.count) {
        return range_vs_empty();
    }
    let resolved = resolve_bar_style(category_base_style(), row);
    let bar = range_polar_bar(row, resolved);
    if (!bar.ends.valid) {
        return range_vs_empty();
    }
    return range_polar_vertex(vi, row, bar.shape, resolved, range_fill(row, bar.ends, resolved.fill_color_premul));
}

@fragment
fn fs_range_bars_polar(in: RangeVsOut) -> @location(0) vec4<f32> {
    let c = range_polar_color(in);
    if (c.a <= 0.0) {
        discard;
    }
    return faded(c);
}

@vertex
fn vs_range_bar_selection_polar(@builtin(vertex_index) vi: u32, @builtin(instance_index) i: u32) -> RangeVsOut {
    // A highlight's style draws instance `i` at row `rows[i]` of its row
    // set (#651, SHADER_COMMON.md §5.39).
    let row = category_selection_row(i);
    let resolved = resolve_bar_style(category_base_style(), row);
    let bar = range_polar_bar(row, resolved);
    if (!bar.ends.valid) {
        return range_vs_empty();
    }
    var out = range_polar_vertex(vi, row, bar.shape, resolved, style.color_premul);
    out.metrics.x = max(style.line_width_px, 0.0);
    return out;
}

@fragment
fn fs_range_bar_selection_polar(in: RangeVsOut) -> @location(0) vec4<f32> {
    let cover = range_polar_coverage(in);
    if (cover.x <= 0.0) {
        discard;
    }
    return range_selection_ring(in, cover);
}

@compute @workgroup_size(DATA_PICK_WORKGROUP_SIZE)
fn pick_range_bar_polar(
    @builtin(local_invocation_index) local_index: u32,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    figgy_zero_workgroup(local_index);
    let group = data_pick_group(workgroup_id, groups);
    let row = data_pick_row(group, local_index);
    var best = data_pick_invalid();
    if (row < category_params.count) {
        let candidate = range_polar_pick_row(row);
        if (data_pick_better(candidate, best)) {
            best = candidate;
        }
    }
    data_pick_store(local_index, group, best);
}

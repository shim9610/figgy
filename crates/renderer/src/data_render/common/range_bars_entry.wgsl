// The range bar entry points (#752): the draw, selection and pick entries
// of `range_bars.wgsl`, kept apart so the vector export's bar emit
// (`bar_emit.wgsl`) assembles the same functions without them.

@vertex
fn vs_range_bars(@builtin(vertex_index) vi: u32, @builtin(instance_index) i: u32) -> RangeVsOut {
    // A lit highlight's row (#1040), as `vs_category_bars`.
    let row = category_selection_row(i);
    if (row >= category_params.count) {
        return range_vs_empty();
    }
    let quad = vi / BOX_PLOT_QUAD_VERTICES;
    let resolved = resolve_bar_style(category_base_style(), row);
    let bar = range_bar(row, resolved);
    if (!bar.valid) {
        return range_vs_empty();
    }
    // The bar's fill, read once: the body's, and a whisker's without a
    // colour of its own (a candle's wick takes its direction's, #688).
    let fill = range_fill(row, bar, resolved.fill_color_premul);
    if (quad == RANGE_QUAD_BODY) {
        return range_body_vertex(vi, row, bar, resolved, fill);
    }
    if (quad == RANGE_QUAD_WHISKER) {
        return range_flat_vertex(vi, range_whisker(row, bar), range_slot_fill(RANGE_SLOT_WHISKER, fill), false);
    }
    return range_flat_vertex(vi, range_connector(row, bar, resolved), range_slot_fill(RANGE_SLOT_CONNECTOR, resolved.fill_color_premul), true);
}

@fragment
fn fs_range_bars(in: RangeVsOut) -> @location(0) vec4<f32> {
    if (in.draws == RANGE_DRAW_BODY) {
        let c = range_body_color(in);
        if (c.a <= 0.0) {
            discard;
        }
        return faded(c);
    }
    // A whisker or a connector is a flat quad at the one-pixel floor, as an
    // error bar is.
    return faded(in.fill);
}

@vertex
fn vs_range_bar_selection(@builtin(vertex_index) vi: u32, @builtin(instance_index) i: u32) -> RangeVsOut {
    let row = category_selection_row(i);
    let resolved = resolve_bar_style(category_base_style(), row);
    let bar = range_bar(row, resolved);
    if (!bar.valid) {
        return range_vs_empty();
    }
    var out = range_body_vertex(vi, row, bar, resolved, style.color_premul);
    out.metrics.x = max(style.line_width_px, 0.0);
    return out;
}

@fragment
fn fs_range_bar_selection(in: RangeVsOut) -> @location(0) vec4<f32> {
    let cover = category_coverage(in.local, CategoryBar(true, in.rect, in.radii, 0u, 0.0, true, vec4<f32>(0.0), vec4<f32>(0.0)), in.metrics.x);
    if (cover.x <= 0.0) {
        discard;
    }
    return range_selection_ring(in, cover);
}


@compute @workgroup_size(DATA_PICK_WORKGROUP_SIZE)
fn pick_range_bar(
    @builtin(local_invocation_index) local_index: u32,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    figgy_zero_workgroup(local_index);
    let group = data_pick_group(workgroup_id, groups);
    let row = data_pick_row(group, local_index);
    var best = data_pick_invalid();
    if (row < category_params.count) {
        let candidate = range_pick_row(row);
        if (data_pick_better(candidate, best)) {
            best = candidate;
        }
    }
    data_pick_store(local_index, group, best);
}

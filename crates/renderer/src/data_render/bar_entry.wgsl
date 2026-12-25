// The bar module's histogram entry points (#752): the draw, envelope,
// stacked-fit, pick and selection entries of `bar_columnar.wgsl`, kept
// apart so the vector export's bar emit (`bar_emit.wgsl`) assembles the
// same functions without them.

@vertex
fn vs_envelope_bars(in: VsIn) -> VsOut {
    return bar_vertex(in, base_bar_style());
}

@vertex
fn vs_envelope_mapped_bars(in: VsIn, @builtin(instance_index) inst: u32) -> VsOut {
    return bar_vertex(in, resolve_bar_style(base_bar_style(), inst));
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    return in.color_premul;
}

@compute @workgroup_size(64)
fn reduce_bar_envelope(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x + gid.y * 65535u * 64u;
    if (i >= envelope_params.count) { return; }
    let edge_lanes = envelope_lanes(envelope_params.edges);
    let value_lanes = envelope_lanes(envelope_params.values);
    let a = envelope_value(envelope_params.edges, edge_lanes, i);
    let b = envelope_value(envelope_params.edges, edge_lanes, i + 1u);
    let value = envelope_value(envelope_params.values, value_lanes, i);
    let horizontal = style.shape_id == BAR_ORIENT_HORIZONTAL;
    let columns = bar_envelope_columns(
        a, b, value, horizontal,
        resolve_bar_style(base_bar_style(), i).width_ratio,
        f32(envelope_params.pixels),
    );
    for (var p = columns.x; p < columns.y; p = p + 1u) {
        var old = atomicLoad(&envelope_atomic[p]);
        loop {
            if (!envelope_better(i + 1u, value, old, value_lanes)) { break; }
            let result = atomicCompareExchangeWeak(&envelope_atomic[p], old, i + 1u);
            if (result.exchanged) { break; }
            old = result.old_value;
        }
    }
}

@compute @workgroup_size(64)
fn reduce_category_stacks(@builtin(global_invocation_id) gid: vec3<u32>) {
    let row = gid.x + gid.y * 65535u * 64u;
    if (row >= category_params.count) { return; }
    let stack = category_stack(row, category_params.members);
    let positive = stack.positive.x + stack.positive.y;
    let negative = stack.negative.x + stack.negative.y;
    if (bar_finite(positive)) {
        atomicMax(&category_stack_extent[0], data_pick_ordered_bits(positive));
    }
    if (bar_finite(negative)) {
        atomicMin(&category_stack_extent[1], data_pick_ordered_bits(negative));
    }
}

@vertex
fn vs_bar_envelope(@builtin(vertex_index) vi: u32, @builtin(instance_index) p: u32) -> EnvelopeVertex {
    let q = bar_envelope_quad(p);
    var out: EnvelopeVertex;
    out.pos = bar_quad_corner(q.rect, vi);
    out.fill = q.color;
    return out;
}

@fragment
fn fs_bar_envelope(in: EnvelopeVertex) -> @location(0) vec4<f32> {
    return in.fill;
}

@compute @workgroup_size(DATA_PICK_WORKGROUP_SIZE)
fn pick_histogram_bin(
    @builtin(local_invocation_index) local_index: u32,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    figgy_zero_workgroup(local_index);
    let group = data_pick_group(workgroup_id, groups);
    let index = data_pick_row(group, local_index);
    var best = data_pick_invalid();
    if (index < data_pick_query.data.z) {
        let candidate = data_pick_bar(index);
        if (data_pick_better(candidate, best)) {
            best = candidate;
        }
    }
    data_pick_store(local_index, group, best);
}

// The second pass of every bar module body pick (#445): one workgroup
// folds the series' workgroup partials into its answer.
@compute @workgroup_size(DATA_PICK_WORKGROUP_SIZE)
fn pick_reduce_data(@builtin(local_invocation_index) local_index: u32) {
    figgy_zero_workgroup(local_index);
    var best = data_pick_invalid();
    let count = arrayLength(&data_pick_partials);
    var index = local_index;
    while (index < count) {
        let candidate = data_pick_partials[index];
        if (data_pick_better(candidate, best)) {
            best = candidate;
        }
        index = index + DATA_PICK_WORKGROUP_SIZE;
    }
    let folded = data_pick_fold(local_index, best);
    if (local_index == 0u) {
        data_pick_output = folded;
    }
}

/// The outline of a bin of a series drawn without a style map
/// (`vs_envelope_bars`).
@vertex
fn vs_bar_selection(in: VsIn) -> VsOut {
    return bar_selection_vertex(in, base_bar_style());
}

/// The outline of a bin of a series drawn through its style map: the bin's
/// overrides, keyed by its global index in `style.dash_len`, whatever
/// instance the caller draws.
@vertex
fn vs_bar_selection_mapped(in: VsIn) -> VsOut {
    return bar_selection_vertex(in, resolve_bar_style(base_bar_style(), style.dash_len));
}

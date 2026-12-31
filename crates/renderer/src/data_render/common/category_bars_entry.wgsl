// The category bar entry points (#752): the draw, selection and pick
// entries of `category_bars.wgsl`, kept apart so the vector export's bar
// emit (`bar_emit.wgsl`) assembles the same functions without them.

@vertex
fn vs_category_bars(@builtin(vertex_index) vi: u32, @builtin(instance_index) i: u32) -> CategoryVsOut {
    // A lit highlight (#1040) draws instance `i` at row `rows[i]` of its
    // row set (`selection_rows.wgsl`); a row past the series draws nothing.
    let row = category_selection_row(i);
    if (row >= category_params.count) {
        var none: CategoryVsOut;
        return none;
    }
    return category_vertex(vi, row, resolve_bar_style(category_base_style(), row));
}

@fragment
fn fs_category_bars(in: CategoryVsOut) -> @location(0) vec4<f32> {
    let bar = category_fragment_bar(in);
    let p = in.local;
    if (category_bar_unowned(p, bar)) {
        discard;
    }
    let cover = category_coverage(p, bar, in.metrics.x);
    if (cover.x <= 0.0) {
        discard;
    }
    let fill_alpha = max(in.fill.a, 1e-6);
    // The main draw never brightens: the picked bar's emphasis is the
    // selection pass's.
    let shaded = Bar(
        in.rect,
        in.radii,
        vec4<f32>(in.fill.rgb / fill_alpha, in.fill.a),
        Material(
            vec4<f32>(in.material.x, CATEGORY_BAR_ROUGHNESS, in.material.y, in.material.z),
            vec4<f32>(in.material.w, in.metrics.z, 0.0, 0.0),
        ),
        vec4<f32>(select(0.0, 1.0, in.metrics.x > 0.0), in.metrics.x, f32(category_params.horizontal), 0.0),
        in.outline_color,
        vec4<f32>(0.0, category_params.scale, in.metrics.w, 0.0),
    );
    let surface = fill_pattern_apply(bar_surface(p, shaded), in.fill.a, p, category_params.scale, in.pattern, in.pattern_color);
    return faded(category_body_color(surface.rgb, surface.a, in.outline_color, cover));
}

@vertex
fn vs_category_bar_selection(@builtin(vertex_index) vi: u32, @builtin(instance_index) i: u32) -> CategoryVsOut {
    let row = category_selection_row(i);
    if (row >= category_params.count) {
        // A highlighted row past the series: a degenerate primitive.
        var none: CategoryVsOut;
        return none;
    }
    let resolved = resolve_bar_style(category_base_style(), row);
    var out = category_vertex(vi, row, resolved);
    out.fill = style.color_premul;
    out.metrics.x = max(style.line_width_px, 0.0);
    return out;
}

@fragment
fn fs_category_bar_selection(in: CategoryVsOut) -> @location(0) vec4<f32> {
    let bar = category_fragment_bar(in);
    let p = in.local;
    if (category_bar_unowned(p, bar)) {
        discard;
    }
    let cover = category_coverage(p, bar, in.metrics.x);
    if (cover.x <= 0.0) {
        discard;
    }
    let ring = in.fill * cover.y;
    let brighten = vec3<f32>(max(in.metrics.y, 0.0) * max(cover.x - cover.y, 0.0));
    return vec4<f32>(ring.rgb + brighten, ring.a);
}

@compute @workgroup_size(DATA_PICK_WORKGROUP_SIZE)
fn pick_category_bar(
    @builtin(local_invocation_index) local_index: u32,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    figgy_zero_workgroup(local_index);
    let group = data_pick_group(workgroup_id, groups);
    let row = data_pick_row(group, local_index);
    var best = data_pick_invalid();
    if (row < category_params.count) {
        let candidate = category_pick_bar(row);
        if (data_pick_better(candidate, best)) {
            best = candidate;
        }
    }
    data_pick_store(local_index, group, best);
}

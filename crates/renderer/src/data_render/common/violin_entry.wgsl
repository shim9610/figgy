// The violin and raw point entry points (#752): the draw, selection and
// pick entries of `violin.wgsl`, kept apart so the vector export's bar
// emit (`bar_emit.wgsl`) assembles the same functions without them.

@vertex
fn vs_violin(@builtin(vertex_index) vi: u32, @builtin(instance_index) inst: u32) -> ViolinVsOut {
    let at = violin_instance(inst);
    if (at.x >= category_lanes[VIOLIN_LANE_HALVES]) {
        return violin_vs_empty();
    }
    // The geometry first, for the group whose overrides style it.
    let seg0 = violin_segment(at.x, at.y, category_geometry_style());
    if (!seg0.valid) {
        return violin_vs_empty();
    }
    // A lit highlight (#1040) keeps the segments of the groups its row set
    // holds, as the highlight's outline does.
    if (selection_rows_on() && !selection_rows_hold(seg0.group)) {
        return violin_vs_empty();
    }
    let resolved = violin_style(at.x, seg0.group);
    let seg = violin_segment(at.x, at.y, resolved);
    if (!seg.valid) {
        return violin_vs_empty();
    }
    return violin_vertex(vi, at.x, seg, resolved, max(resolved.border_width_px, 0.0));
}

@fragment
fn fs_violin(in: ViolinVsOut) -> @location(0) vec4<f32> {
    let cover = violin_coverage(in.local, in, in.metrics.x);
    if (cover.x <= 0.0) {
        discard;
    }
    // The fill with its pattern over it (#901), as a box body's.
    var body = in.fill;
    if (in.pattern.x > 0.5 && body.a > 0.0) {
        let s = fill_pattern_apply(body.rgb / body.a, body.a, in.local, category_params.scale, in.pattern, in.pattern_color);
        body = vec4<f32>(s.rgb * s.a, s.a);
    }
    let fill = body * max(cover.x - cover.y, 0.0);
    let ring = in.outline_color + body * (1.0 - in.outline_color.a);
    return faded(fill + ring * cover.y);
}

@vertex
fn vs_violin_selection(@builtin(vertex_index) vi: u32, @builtin(instance_index) inst: u32) -> ViolinVsOut {
    let at = violin_instance(inst);
    if (at.x >= category_lanes[VIOLIN_LANE_HALVES]) {
        return violin_vs_empty();
    }
    let half = style.primitive_flags;
    if (half != 0u && half != violin_lane(at.x, VIOLIN_HALF_SIDE)) {
        return violin_vs_empty();
    }
    // A highlight outlines the segments of every group its row set holds;
    // a picked box's, those of its own group (`style.dash_len`).
    let group = select(style.dash_len, violin_group(at.x, at.y), selection_rows_on());
    let resolved = violin_style(at.x, group);
    let seg = violin_segment(at.x, at.y, resolved);
    let held = select(seg.group == group, selection_rows_hold(seg.group), selection_rows_on());
    if (!seg.valid || !held) {
        return violin_vs_empty();
    }
    var out = violin_vertex(vi, at.x, seg, resolved, max(style.line_width_px, 0.0));
    out.fill = style.color_premul;
    return out;
}

@fragment
fn fs_violin_selection(in: ViolinVsOut) -> @location(0) vec4<f32> {
    let cover = violin_coverage(in.local, in, in.metrics.x);
    if (cover.x <= 0.0) {
        discard;
    }
    let ring = in.fill * cover.y;
    let brighten = vec3<f32>(max(in.metrics.y, 0.0) * max(cover.x - cover.y, 0.0));
    return vec4<f32>(ring.rgb + brighten, ring.a);
}

@compute @workgroup_size(DATA_PICK_WORKGROUP_SIZE)
fn pick_violin(
    @builtin(local_invocation_index) local_index: u32,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    figgy_zero_workgroup(local_index);
    let group = data_pick_group(workgroup_id, groups);
    let g = data_pick_row(group, local_index);
    var best = data_pick_invalid();
    if (g < category_params.count) {
        let candidate = violin_pick_row(g);
        if (data_pick_better(candidate, best)) {
            best = candidate;
        }
    }
    data_pick_store(local_index, group, best);
}

@vertex
fn vs_box_points(@builtin(vertex_index) vi: u32, @builtin(instance_index) i: u32) -> BoxPointVsOut {
    return box_point_vertex(vi, box_raw_point(i), box_points_slot().fill_color_premul, 0.0);
}

@fragment
fn fs_box_points(in: BoxPointVsOut) -> @location(0) vec4<f32> {
    let filled = in.metrics.x > 0.5;
    let d = box_point_distance(in);
    let aa = max(fwidth(d), MARKER_AA_MIN_PX);
    let alpha = 1.0 - smoothstep(-aa, aa, marker_edge(d, filled, in.metrics.z));
    if (alpha <= 0.0) {
        discard;
    }
    return faded(in.fill * alpha);
}

@vertex
fn vs_box_point_selection(@builtin(vertex_index) vi: u32, @builtin(instance_index) i: u32) -> BoxPointVsOut {
    return box_point_vertex(vi, box_raw_point(i), style.color_premul, max(style.line_width_px, 0.0));
}

@fragment
fn fs_box_point_selection(in: BoxPointVsOut) -> @location(0) vec4<f32> {
    let d = box_point_distance(in);
    let aa = max(fwidth(d), MARKER_AA_MIN_PX);
    // Outside the drawn marker, `ring` pixels wide.
    let outer = 1.0 - smoothstep(-aa, aa, d - in.metrics.y);
    let inner = smoothstep(-aa, aa, d);
    let alpha = outer * inner;
    if (alpha <= 0.0) {
        discard;
    }
    return in.fill * alpha;
}

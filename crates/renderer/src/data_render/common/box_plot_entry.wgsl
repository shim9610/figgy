// The box plot entry points (#752): the draw, selection and pick entries
// of `box_plot.wgsl`, kept apart so the vector export's bar emit
// (`bar_emit.wgsl`) assembles the same functions without them.

@vertex
fn vs_box_plot(@builtin(vertex_index) vi: u32, @builtin(instance_index) row: u32) -> BoxVsOut {
    let quad = vi / BOX_PLOT_QUAD_VERTICES;
    let s = box_stats(row);
    if (!s.valid) {
        return box_vs_empty();
    }
    let resolved = box_body_style(category_base_style(), row);
    let place = box_layout(s, resolved);
    if (!place.valid) {
        return box_vs_empty();
    }
    let body = box_body(s, place, resolved);
    if (quad == BOX_QUAD_BODY) {
        return box_body_vertex(vi, row, s, place, body, resolved);
    }
    if (quad == BOX_QUAD_MEAN || quad >= BOX_QUAD_OUTLIERS) {
        let markers = box_markers_style(row);
        if (quad == BOX_QUAD_MEAN) {
            return box_marker_vertex(vi, box_mean(s, place, markers), markers.fill_color_premul);
        }
        return box_marker_vertex(
            vi,
            box_outlier(s, place, markers, row, quad - BOX_QUAD_OUTLIERS),
            markers.border_color_premul,
        );
    }
    let strokes = box_strokes_style(row);
    let stroke = box_stroke(quad, s, place, body, strokes);
    var out = box_vs_empty();
    out.fill = select(strokes.border_color_premul, strokes.fill_color_premul, quad == BOX_QUAD_MEDIAN);
    if (!stroke.enabled) {
        return out;
    }
    let corner = errorbar_corner(vi);
    let g = stroke.segment;
    // A stroke under a pixel is drawn one pixel wide, its colour weighed by
    // its width (#765).
    let fl = stroke_floor(2.0 * g.half_stroke);
    out.fill = out.fill * fl.weight;
    let ndc = errorbar_corner_ndc(transform, g, corner.at_a, corner.side * 0.5 * fl.extent);
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.local = category_px(ndc);
    return out;
}

@fragment
fn fs_box_plot(in: BoxVsOut) -> @location(0) vec4<f32> {
    // The marker's anti-aliasing width, taken before the branches: a
    // derivative needs uniform control flow.
    let filled = in.metrics.w > 0.5;
    let d = shape_distance(u32(in.rect.w), in.local - in.rect.xy, in.rect.z, filled);
    let aa = max(fwidth(d), MARKER_AA_MIN_PX);
    if (in.draws == BOX_DRAW_BODY) {
        let c = box_body_color(in);
        if (c.a <= 0.0) {
            discard;
        }
        return c;
    }
    if (in.draws == BOX_DRAW_MARKER) {
        let alpha = 1.0 - smoothstep(-aa, aa, marker_edge(d, filled, in.metrics.z));
        if (alpha <= 0.0) {
            discard;
        }
        return in.fill * alpha;
    }
    // A stroke is a flat quad at the one-pixel floor, as an error bar is.
    return in.fill;
}

@vertex
fn vs_box_plot_selection(@builtin(vertex_index) vi: u32, @builtin(instance_index) i: u32) -> BoxVsOut {
    let row = category_selection_row(i);
    let s = box_stats(row);
    if (!s.valid) {
        return box_vs_empty();
    }
    let resolved = box_body_style(category_base_style(), row);
    let place = box_layout(s, resolved);
    if (!place.valid) {
        return box_vs_empty();
    }
    var out = box_body_vertex(vi, row, s, place, box_body(s, place, resolved), resolved);
    out.fill = style.color_premul;
    out.metrics.x = max(style.line_width_px, 0.0);
    return out;
}

@fragment
fn fs_box_plot_selection(in: BoxVsOut) -> @location(0) vec4<f32> {
    let cover = box_body_coverage(in.local, box_fragment_body(in), in.metrics.x);
    if (cover.x <= 0.0) {
        discard;
    }
    let ring = in.fill * cover.y;
    let brighten = vec3<f32>(max(in.metrics.y, 0.0) * max(cover.x - cover.y, 0.0));
    return vec4<f32>(ring.rgb + brighten, ring.a);
}

@compute @workgroup_size(DATA_PICK_WORKGROUP_SIZE)
fn pick_box_plot(
    @builtin(local_invocation_index) local_index: u32,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    figgy_zero_workgroup(local_index);
    let group = data_pick_group(workgroup_id, groups);
    let row = data_pick_row(group, local_index);
    var best = data_pick_invalid();
    if (row < category_params.count) {
        let candidate = box_pick_row(row);
        if (data_pick_better(candidate, best)) {
            best = candidate;
        }
    }
    data_pick_store(local_index, group, best);
}

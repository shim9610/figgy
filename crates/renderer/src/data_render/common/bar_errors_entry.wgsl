// The bar error bar entry points (#902): the draw and pick entries of
// `bar_errors.wgsl`, kept apart so the vector export's bar emit
// (`bar_emit.wgsl`) assembles the same functions without them. A series
// with error bars draws them after its bars with the bars' own bind groups,
// and picks its bars through the error entries.

struct BarErrorOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) color: vec4<f32>,
};

/// Vertex `vi` of the error bar at `anchor`: quad `vi / 6`'s corner, a
/// flat quad at the one-pixel floor (#765) as an error bar is.
fn bar_error_vertex(vi: u32, row: u32, anchor: BarErrorAnchor) -> BarErrorOut {
    var out: BarErrorOut;
    out.pos = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    out.color = vec4<f32>(0.0);
    if (!anchor.valid) {
        return out;
    }
    let g = bar_error_segment(vi / 6u, row, anchor, bar_error_stroke());
    let corner = errorbar_corner(vi);
    let fl = stroke_floor(2.0 * g.half_stroke);
    out.pos = vec4<f32>(errorbar_corner_ndc(transform, g, corner.at_a, corner.side * 0.5 * fl.extent), 0.0, 1.0);
    out.color = bar_error_color() * fl.weight;
    return out;
}

@vertex
fn vs_category_bar_errors(@builtin(vertex_index) vi: u32, @builtin(instance_index) i: u32) -> BarErrorOut {
    // A lit highlight's row (#1040), as `vs_category_bars`.
    let row = category_selection_row(i);
    if (row >= category_params.count) {
        var none: BarErrorOut;
        return none;
    }
    let resolved = resolve_bar_style(category_geometry_style(), row);
    return bar_error_vertex(vi, row, category_error_anchor(row, resolved));
}

@vertex
fn vs_range_bar_errors(@builtin(vertex_index) vi: u32, @builtin(instance_index) i: u32) -> BarErrorOut {
    // A lit highlight's row (#1040), as `vs_category_bars`.
    let row = category_selection_row(i);
    if (row >= category_params.count) {
        var none: BarErrorOut;
        return none;
    }
    let resolved = resolve_bar_style(category_geometry_style(), row);
    return bar_error_vertex(vi, row, range_error_anchor(row, resolved));
}

@fragment
fn fs_bar_errors(in: BarErrorOut) -> @location(0) vec4<f32> {
    return faded(in.color);
}

// ───── Pick ─────

/// The distance in render pixels from `cursor` to the nearest drawn quad of
/// row `row`'s error bar, the largest float for none.
fn bar_error_distance(row: u32, anchor: BarErrorAnchor, cursor: vec2<f32>) -> f32 {
    var best = 3.4e38;
    if (!anchor.valid) {
        return best;
    }
    let tf = transform;
    let stroke = bar_error_stroke();
    for (var q = 0u; q < BAR_ERROR_QUADS; q = q + 1u) {
        let g = bar_error_segment(q, row, anchor, stroke);
        if (!(g.half_stroke > 0.0)) {
            continue;
        }
        let p0 = category_px(errorbar_corner_ndc(tf, g, true, -g.half_stroke));
        let p1 = category_px(errorbar_corner_ndc(tf, g, false, g.half_stroke));
        let d = box_rect_distance(cursor, vec4<f32>(min(p0, p1), max(p0, p1)));
        if (data_pick_finite(d)) {
            best = min(best, d);
        }
    }
    return best;
}

/// The nearer of `bar`, the candidate of row `row`'s bar, and its error
/// bar within the pick distance: an error bar answers its bar's row, as a
/// bar's whisker does.
fn bar_error_pick(row: u32, bar: DataPickCandidate, anchor: BarErrorAnchor) -> DataPickCandidate {
    let cursor = category_px(data_pick_query.cursor_ndc_t.xy);
    let d = bar_error_distance(row, anchor, cursor);
    if (!data_pick_finite(data_pick_query.limits.x)
        || d > max(data_pick_query.limits.x, 0.0)
        || (bar.valid != 0u && bar.distance_px <= d)) {
        return bar;
    }
    var out = bar;
    if (bar.valid == 0u) {
        out = DataPickCandidate(
            1u,
            data_pick_query.data.y,
            DATA_PICK_KIND_HISTOGRAM_BIN,
            row,
            0u,
            0u,
            d,
            row,
        );
    }
    out.distance_px = d;
    return out;
}

/// Category bar `row` with its error bar, for the pick.
fn category_bar_errors_pick_row(row: u32) -> DataPickCandidate {
    let resolved = resolve_bar_style(category_geometry_style(), row);
    return bar_error_pick(row, category_pick_bar(row), category_error_anchor(row, resolved));
}

/// Range bar `row` with its error bar, for the pick.
fn range_bar_errors_pick_row(row: u32) -> DataPickCandidate {
    let resolved = resolve_bar_style(category_geometry_style(), row);
    return bar_error_pick(row, range_pick_row(row), range_error_anchor(row, resolved));
}

@compute @workgroup_size(DATA_PICK_WORKGROUP_SIZE)
fn pick_category_bar_errors(
    @builtin(local_invocation_index) local_index: u32,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    figgy_zero_workgroup(local_index);
    let group = data_pick_group(workgroup_id, groups);
    let row = data_pick_row(group, local_index);
    var best = data_pick_invalid();
    if (row < category_params.count) {
        let candidate = category_bar_errors_pick_row(row);
        if (data_pick_better(candidate, best)) {
            best = candidate;
        }
    }
    data_pick_store(local_index, group, best);
}

@compute @workgroup_size(DATA_PICK_WORKGROUP_SIZE)
fn pick_range_bar_errors(
    @builtin(local_invocation_index) local_index: u32,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    figgy_zero_workgroup(local_index);
    let group = data_pick_group(workgroup_id, groups);
    let row = data_pick_row(group, local_index);
    var best = data_pick_invalid();
    if (row < category_params.count) {
        let candidate = range_bar_errors_pick_row(row);
        if (data_pick_better(candidate, best)) {
            best = candidate;
        }
    }
    data_pick_store(local_index, group, best);
}

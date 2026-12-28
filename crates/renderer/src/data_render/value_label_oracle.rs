//! The value label entries as they were before each label kind got its own
//! (#626), for tests: one vertex, selection box and pick entry that branch
//! on the series' label kind at run time. Appended to the bar module, they
//! draw and pick through the same placement functions the per-kind entries
//! call, so a test compares the two byte for byte.

/// The oracle entries, appended to the bar module of either shader set.
const ORACLE: &str = r#"
fn oracle_value_label_place(row: u32) -> ValueLabelBox {
    if (row >= value_label.shape.y) {
        return value_label_hidden();
    }
    let cell = value_label_cell(value_label.shape.z, row);
    let size = vec2<f32>(cell.x, value_label_height());
    if (!(size.x > 0.0) || !(size.y > 0.0)) {
        return value_label_hidden();
    }
    let kind = value_label.shape.x;
    if (kind == VALUE_LABEL_KIND_BARS) {
        return value_label_bar(row, size, u32(cell.y));
    }
    if (kind == VALUE_LABEL_KIND_BOXES) {
        return value_label_box_plot(row, size);
    }
    if (kind == VALUE_LABEL_KIND_RADAR) {
        return value_label_radar(row, size);
    }
    if (kind == VALUE_LABEL_KIND_RANGE) {
        return value_label_range_bar(row, size, u32(cell.y));
    }
    return value_label_hidden();
}


fn oracle_value_label_under(row: u32, out: ptr<function, ValueLabelOut>) {
    if (value_label.shape.x != VALUE_LABEL_KIND_RANGE) {
        return;
    }
    let bar = range_bar(row, category_geometry_style());
    if (!bar.valid) {
        return;
    }
    (*out).bar = bar.rect;
    let fill = range_fill(row, bar, value_label.ink_base);
    (*out).under = vec4<f32>(fill.rgb / max(fill.a, 1e-6), 1.0);
    let split = range_progress(row, bar);
    let remaining = range_slot(RANGE_SLOT_PROGRESS);
    let has_opacity = (u32(remaining.params.w) & BAR_STYLE_MASK_WIDTH_RATIO) != 0u;
    if (split.ok && has_opacity) {
        (*out).split = vec4<f32>(
            split.along,
            select(-1.0, 1.0, bar.end_px > bar.start_px),
            clamp(remaining.params.z, 0.0, 1.0),
            select(0.0, 1.0, category_params.horizontal != 0u),
        );
    }
}


@vertex
fn oracle_vs_value_label(@builtin(vertex_index) vid: u32, @builtin(instance_index) row: u32) -> ValueLabelOut {
    var out: ValueLabelOut;
    let place = oracle_value_label_place(row);
    var quad = label_quad_hidden();
    if (place.valid) {
        let size = place.rect.zw - place.rect.xy;
        let frame = ContourLabelFrame(
            value_label_ndc((place.rect.xy + place.rect.zw) * 0.5),
            vec2<f32>(1.0, 0.0),
            vec2<f32>(0.0, 1.0),
        );
        quad = label_quad(transform, value_label.atlas, vid, frame, row, size.x, true);
    }
    out.pos = quad.pos;
    out.uv = quad.uv;
    // Back from NDC to chart-area render pixels (the inverse of
    // `value_label_ndc`), for the progress split.
    let ndc = quad.pos.xy / max(quad.pos.w, 1e-6);
    out.local = vec2<f32>((ndc.x + 1.0) / transform.pixel_to_ndc.x, (1.0 - ndc.y) / transform.pixel_to_ndc.y);
    out.under = value_label.ink_back;
    out.split = vec4<f32>(0.0);
    out.bar = vec4<f32>(1.0, 1.0, 0.0, 0.0);
    if (place.valid && value_label_contrast()) {
        oracle_value_label_under(row, &out);
    }
    return out;
}


@vertex
fn oracle_vs_value_label_selection(@builtin(vertex_index) vi: u32, @builtin(instance_index) row: u32) -> ValueLabelSelectionOut {
    var out: ValueLabelSelectionOut;
    out.pos = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    out.local = vec2<f32>(0.0);
    out.rect = vec4<f32>(0.0);
    let place = oracle_value_label_place(row);
    if (!place.valid) {
        return out;
    }
    let rect = value_label_selection_rect(place);
    out.rect = rect;
    let reach = value_label.selection.x * 0.5 + 1.0;
    var corner_map = array<u32, 6>(0u, 1u, 2u, 2u, 1u, 3u);
    let corner = corner_map[vi % 6u];
    let lo = rect.xy - vec2<f32>(reach);
    let hi = rect.zw + vec2<f32>(reach);
    let p = vec2<f32>(select(lo.x, hi.x, (corner & 1u) != 0u), select(lo.y, hi.y, corner >= 2u));
    out.local = p;
    out.pos = vec4<f32>(value_label_ndc(p), 0.0, 1.0);
    return out;
}


fn oracle_value_label_pick(row: u32) -> DataPickCandidate {
    let place = oracle_value_label_place(row);
    if (!place.valid) {
        return data_pick_invalid();
    }
    let cursor = category_px(data_pick_query.cursor_ndc_t.xy);
    let distance_px = max(value_label_rect_distance(cursor, value_label_selection_rect(place)), 0.0);
    if (!data_pick_finite(distance_px)
        || !data_pick_finite(data_pick_query.limits.x)
        || distance_px > max(data_pick_query.limits.x, 0.0)) {
        return data_pick_invalid();
    }
    return DataPickCandidate(
        1u,
        data_pick_query.data.y,
        DATA_PICK_KIND_VALUE_LABEL,
        row,
        0u,
        0u,
        distance_px,
        row,
    );
}

@compute @workgroup_size(DATA_PICK_WORKGROUP_SIZE)
fn oracle_pick_value_labels(
    @builtin(local_invocation_index) local_index: u32,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    figgy_zero_workgroup(local_index);
    let group = data_pick_group(workgroup_id, groups);
    let row = data_pick_row(group, local_index);
    var best = data_pick_invalid();
    if (row < value_label.shape.y) {
        let candidate = oracle_value_label_pick(row);
        if (data_pick_better(candidate, best)) {
            best = candidate;
        }
    }
    data_pick_store(local_index, group, best);
}
"#;

/// The bar module of `set` with the oracle entries appended.
pub(crate) fn source(set: crate::shader_assembly::AssemblySet) -> String {
    format!("{}\n{ORACLE}", super::BAR_SHADER_BY_SET.of(set).source())
}

/// The oracle's vertex and fragment entries for a draw (`selection` false)
/// or a selection box.
pub(crate) fn render_entries(selection: bool) -> (&'static str, &'static str) {
    if selection {
        (
            "oracle_vs_value_label_selection",
            "fs_value_label_selection",
        )
    } else {
        ("oracle_vs_value_label", "fs_value_label")
    }
}

/// The oracle's pick entry.
pub(crate) const PICK_ENTRY: &str = "oracle_pick_value_labels";

// The ribbon module's entry points (#649, SHADER_COMMON.md §5.36): the
// draw, the picked link's highlight and the exact pick, all built from
// `ribbon.wgsl`'s `ribbon_link`.

/// Vertex `vi` of link `row` in the series' look: a band in its colour
/// with an antialiasing fringe, or a stroke of its width.
fn ribbon_draw_vertex(vi: u32, row: u32) -> RibbonVsOut {
    if (vi >= ribbon_vertices()) {
        return ribbon_vs_empty();
    }
    let link = ribbon_link(row);
    if (!link.valid) {
        return ribbon_vs_empty();
    }
    let color = ribbon_color(row, style.color_premul);
    if (ribbon_has(RIBBON_FLAG_STROKE)) {
        let width = ribbon_width_px(row);
        if (!(width > 0.0)) {
            return ribbon_vs_empty();
        }
        return ribbon_stroke_vertex(vi, row, link, width * 0.5, color);
    }
    return ribbon_band_vertex(vi, row, link, RIBBON_AA_PX, color);
}

@vertex
fn vs_ribbon(@builtin(vertex_index) vi: u32, @builtin(instance_index) i: u32) -> RibbonVsOut {
    // A lit highlight's row (#1040), as the highlight's outline reads it.
    return ribbon_draw_vertex(vi, category_selection_row(i));
}

/// A band in its fill, its outline (inside its edges) in the outline's
/// colour; a stroke solid or dashed by the series' pattern
/// (`Style.dash`, scaled to render pixels), restarting at each link.
@fragment
fn fs_ribbon(in: RibbonVsOut) -> @location(0) vec4<f32> {
    if (ribbon_has(RIBBON_FLAG_STROKE)) {
        let cover = ribbon_stroke_coverage(in);
        if (cover <= 0.0 || !dash_pattern_on(in.edge.y, style.dash, style.dash_len)) {
            discard;
        }
        return faded(in.color * cover);
    }
    let cover = ribbon_band_coverage(in.edge);
    if (cover <= 0.0) {
        discard;
    }
    let ow = ribbon_outline_width();
    let inner = ribbon_band_coverage(in.edge - vec2<f32>(ow));
    return faded(in.color * inner + ribbon_outline() * (cover - inner));
}

// ───── Selection ─────
//
// The picked link's highlight in the selection's colour
// (`style.color_premul` of the selection style): a ring of the selection's
// width (`style.line_width_px`) around a band's edges, or the stroke
// widened by it on either side. A highlight's style draws instance `i` at
// row `rows[i]` of its row set (#651, SHADER_COMMON.md §5.39).

@vertex
fn vs_ribbon_selection(@builtin(vertex_index) vi: u32, @builtin(instance_index) i: u32) -> RibbonVsOut {
    let row = category_selection_row(i);
    if (vi >= ribbon_vertices()) {
        return ribbon_vs_empty();
    }
    let link = ribbon_link(row);
    if (!link.valid) {
        return ribbon_vs_empty();
    }
    let w = max(style.line_width_px, 0.0);
    if (ribbon_has(RIBBON_FLAG_STROKE)) {
        let width = ribbon_width_px(row);
        if (width < 0.0) {
            return ribbon_vs_empty();
        }
        return ribbon_stroke_vertex(vi, row, link, width * 0.5 + w, style.color_premul);
    }
    var out = ribbon_band_vertex(vi, row, link, w + RIBBON_AA_PX, style.color_premul);
    out.link.x = w;
    return out;
}

@fragment
fn fs_ribbon_selection(in: RibbonVsOut) -> @location(0) vec4<f32> {
    if (ribbon_has(RIBBON_FLAG_STROKE)) {
        let cover = ribbon_stroke_coverage(in);
        if (cover <= 0.0) {
            discard;
        }
        return in.color * cover;
    }
    let ring = ribbon_band_coverage(in.edge + vec2<f32>(in.link.x)) - ribbon_band_coverage(in.edge);
    if (ring <= 0.0) {
        discard;
    }
    return in.color * ring;
}

// ───── Exact data pick (compute entry) ─────

@compute @workgroup_size(DATA_PICK_WORKGROUP_SIZE)
fn pick_ribbon(
    @builtin(local_invocation_index) local_index: u32,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    figgy_zero_workgroup(local_index);
    let group = data_pick_group(workgroup_id, groups);
    let row = data_pick_row(group, local_index);
    var best = data_pick_invalid();
    if (row < ribbon_count()) {
        let candidate = ribbon_pick(row);
        if (data_pick_better(candidate, best)) {
            best = candidate;
        }
    }
    data_pick_store(local_index, group, best);
}

// ───── Polar charts (#666) ─────
//
// On a polar chart a bar is the annular sector of a rose wedge (§5.13,
// `radial_sector.wgsl`'s footprint): horizontal bars run along the angle
// between their ends in a slot across the radius (a Circos track's
// intervals), vertical ones along the radius in an angular slot. Only the
// body is drawn: whiskers, connectors, progress and labels are refused on a
// polar chart. The polar entries (`range_bars_polar_entry.wgsl`:
// `vs_range_bars_polar`, `vs_range_bar_selection_polar`,
// `pick_range_bar_polar`) are the only callers. It reads the range bar
// fragment (`range_bars.wgsl`) and the rose wedge's sector
// (`category_bars.wgsl`, `radial_sector.wgsl`), and is spliced only into
// the polar range bar modules, never the bar module.

/// A polar bar: its ends as `range_bar` reads them (`ends`; its rect and
/// place are not set) and its sector as the rose wedge shape (`shape`: its
/// bounding box in `rect`, the centre and radii in `wedge`, the arc in
/// `arc`, and the bar's drawn length along the value axis in render pixels
/// in `end_px`).
struct RangePolar {
    ends: RangeBar,
    shape: CategoryBar,
};

/// Row `row`'s sector: the slot across the position axis and the span
/// between its ends along the value axis, as a rose wedge is built
/// (`category_wedge`). The slot layout is `box_slot`'s, measured in pixels
/// at the ring along the angle. A NaN position, start or end, equal ends,
/// a sector of no angle or depth, or a slot too narrow for the group draws
/// nothing; a span past one turn is drawn as the turn. Both ends are
/// rounded by the corner radius, as a floating bar is.
fn range_polar_bar(row: u32, resolved: ResolvedBarStyle) -> RangePolar {
    var out: RangePolar;
    out.ends.valid = false;
    out.shape = category_invalid();
    let p = transform.polar_angle;
    let ring = transform.polar_extent.w;
    if (row >= category_params.count || !(ring > 0.0)) {
        return out;
    }
    let end = box_value(RANGE_LANE_END, row);
    let start = box_value(RANGE_LANE_START, row);
    let position = category_pair(category_params.positions, row);
    if (!end.ok || !start.ok || !category_finite(position)) {
        return out;
    }
    if (end.pair.x == start.pair.x && end.pair.y == start.pair.y) {
        return out;
    }
    let v0 = range_place(start.pair, row);
    let v1 = range_place(end.pair, row);
    let horizontal = category_params.horizontal != 0u;
    // The slot's edges across the position axis and the ends along the
    // value axis: two of them are radii, the other two angles, as arc
    // lengths at the ring.
    var radial = vec2<f32>(0.0);
    var angular = vec2<f32>(0.0);
    for (var k = 0u; k < 2u; k = k + 1u) {
        let edge = category_slot_edge(position, select(-1.0, 1.0, k == 1u));
        let v = select(v0, v1, k == 1u);
        let at_k = vec2<bool>(k == 0u, k == 1u);
        radial = select(radial, vec2<f32>(category_radius_px(select(v, edge, horizontal))), at_k);
        let a = select(edge, v, horizontal);
        angular = select(angular, vec2<f32>(ring * (p.y + p.z * (a.x + a.y))), at_k);
    }
    let slot = select(angular, radial, horizontal);
    let along = select(radial, angular, horizontal);
    let m = category_member(slot.x, slot.y, category_params.slots, category_params.slot, resolved.width_ratio, resolved.gap_px);
    if (m.x < 0.5 || !bar_finite(along.x) || !bar_finite(along.y) || along.x == along.y) {
        return out;
    }
    let across = vec2<f32>(m.y, m.y + m.z);
    let arcs = select(across, along, horizontal);
    let radii = select(along, across, horizontal);
    let r_outer = max(radii.x, radii.y);
    let r_inner = max(min(radii.x, radii.y), 0.0);
    let a1 = max(arcs.x, arcs.y) / ring;
    let span = min(abs(arcs.y - arcs.x) / ring, TAU);
    if (!(span > 0.0) || !(r_outer > r_inner)) {
        return out;
    }
    let centre = category_px((transform.data_to_panel_offset + transform.data_to_panel_scale * 0.5) * 2.0 - 1.0);
    // The pixel frame has y down: the polar arc [a1 − span, a1] is the
    // sector arc from −a1, brought into [0, 2π).
    let arc_start = -a1 - floor(-a1 / TAU) * TAU;
    let r = min(min(max(resolved.finish.x, 0.0), (r_outer - r_inner) * 0.5), span * r_outer * 0.5) / r_outer;
    // The ends along the value axis as their own values give them, for the
    // half-open test of `range_polar_coverage`: a bar's end and the next
    // bar's start from the same value are the same bits, so bars that meet
    // tile without a gap or an overlap at any width. Angles (horizontal
    // bars) are the polar angles brought into [0, 2π); radii (vertical
    // bars) are the render-pixel radii.
    let ends = select(
        vec2<f32>(r_inner, r_outer),
        vec2<f32>(category_turn(min(arcs.x, arcs.y) / ring), category_turn(max(arcs.x, arcs.y) / ring)),
        horizontal,
    );
    out.ends.valid = true;
    out.ends.position = position;
    out.ends.start = v0;
    out.ends.end = v1;
    out.shape = CategoryBar(
        true,
        range_sector_bounds(centre, r_inner, r_outer, arc_start, span),
        vec4<f32>(ends, 0.0, 0.0),
        0u,
        abs(along.y - along.x),
        true,
        vec4<f32>(centre, r_outer, r_inner / r_outer),
        vec4<f32>(arc_start, span, r, r),
    );
    return out;
}

/// The bounding box `(x0, y0, x1, y1)` of the annular sector between
/// `r_inner` and `r_outer` from `start` (in `[0, 2π)`) over `span` (pixel
/// frame): its four corners and each axis direction the arc passes.
fn range_sector_bounds(centre: vec2<f32>, r_inner: f32, r_outer: f32, start: f32, span: f32) -> vec4<f32> {
    let a0 = vec2<f32>(cos(start), sin(start));
    let a1 = vec2<f32>(cos(start + span), sin(start + span));
    var lo = min(min(a0 * r_inner, a1 * r_inner), min(a0 * r_outer, a1 * r_outer));
    var hi = max(max(a0 * r_inner, a1 * r_inner), max(a0 * r_outer, a1 * r_outer));
    // The axis directions 0, π/2, π and 3π/2 inside the arc reach the
    // outer radius.
    let k = vec4<f32>(0.0, 1.0, 2.0, 3.0) * (TAU * 0.25);
    let rel = k - start - floor((k - start) / TAU) * TAU;
    let inside = rel <= vec4<f32>(span);
    hi.x = select(hi.x, r_outer, inside.x);
    hi.y = select(hi.y, r_outer, inside.y);
    lo.x = select(lo.x, -r_outer, inside.z);
    lo.y = select(lo.y, -r_outer, inside.w);
    return vec4<f32>(centre + lo, centre + hi);
}

/// A polar body vertex: the sector's bounding quad, one pixel past it,
/// with `fill`, outline and material as a body vertex has. The sector's arc
/// rides in `radii` and its centre and radii in `progress`, which a polar
/// bar has no use for (`range_polar_shape` reads them back); its exact ends
/// along the value axis in `radii.w` and `metrics.w`
/// (`range_polar_coverage`).
fn range_polar_vertex(vi: u32, row: u32, shape: CategoryBar, resolved: ResolvedBarStyle, fill: vec4<f32>) -> RangeVsOut {
    var out = range_vs_empty();
    out.draws = RANGE_DRAW_BODY;
    out.rect = shape.rect;
    out.radii = vec4<f32>(shape.arc.xyz, shape.radii.x);
    out.progress = shape.wedge;
    out.fill = fill;
    out.outline_color = resolved.border_color_premul;
    out.material = resolved.material;
    let seed = (category_params.seed ^ (row * 2654435761u)) % 4096u;
    out.metrics = vec4<f32>(resolved.border_width_px, resolved.finish.y, f32(seed), shape.radii.y);
    if (!shape.valid) {
        return out;
    }
    let p = box_quad_corner(vi, shape.rect, 1.0);
    out.local = p;
    out.pos = box_px_to_clip(p);
    return out;
}

/// The sector a polar fragment covers (`range_polar_vertex`).
fn range_polar_shape(in: RangeVsOut) -> CategoryBar {
    return CategoryBar(true, in.rect, vec4<f32>(0.0), 0u, 0.0, true, in.progress, in.radii.xyzz);
}

/// The `(body, outline)` coverage of a polar body over the pixel at `p`,
/// four samples as `category_coverage` takes them. Along the value axis a
/// sample is inside by a half-open test against the bar's exact ends
/// (`[start, end)` in angle or radius), so bars that meet end to start
/// claim each sample once, however narrow: a million intervals round a
/// ring leave no gap where the sector's edge lines, built from sines and
/// cosines of each bar's own angles, would disagree at their shared end.
/// Across, and for the outline band and rounded corners wider than half a
/// pixel, the sector's distance decides as for a rose wedge.
fn range_polar_coverage(in: RangeVsOut) -> vec2<f32> {
    let bar = range_polar_shape(in);
    // The pixel's exact centre: the interpolated `in.local` differs a
    // little from bar to bar (`category_wedge_coverage`).
    let pixel = floor(in.local) + 0.5;
    let band = in.metrics.x;
    let centre = in.progress.xy;
    let r_outer = in.progress.z;
    let r_inner = in.progress.w * r_outer;
    let horizontal = category_params.horizontal != 0u;
    let ends = vec2<f32>(in.radii.w, in.metrics.w);
    let full = in.radii.y >= TAU;
    let rounded = in.radii.z * r_outer >= 0.5;
    var coverage = 0.0;
    var outline = 0.0;
    for (var y = 0u; y < 2u; y = y + 1u) {
        for (var x = 0u; x < 2u; x = x + 1u) {
            let sample = category_bar_sample(pixel + (vec2<f32>(f32(x), f32(y)) + 0.5) * 0.5 - 0.5, bar);
            let q = sample - centre;
            let r = length(q);
            let d = category_wedge_distance(sample, bar);
            var inside = false;
            if (horizontal) {
                // Along the angle the half-open test (the pixel frame has
                // y down: the polar angle is the negated screen angle);
                // across, the lane's radii.
                let t = category_turn(-atan2(q.y, q.x));
                let after_start = t >= ends.x;
                let before_end = t < ends.y;
                let wraps = ends.y < ends.x;
                let along = full || select(after_start && before_end, after_start || before_end, wraps);
                inside = along && r >= r_inner && r <= r_outer;
            } else {
                // Along the radius the half-open test; across, the slot's
                // angular edges alone.
                let slot = edges(q / r_outer, category_wedge_sector(bar)).z;
                inside = r >= ends.x && r < ends.y && slot <= 0.0;
            }
            inside = inside && (!rounded || d <= 0.0);
            coverage = coverage + select(0.0, 0.25, inside);
            outline = outline + select(0.0, 0.25, inside && d >= -band && band > 0.0);
        }
    }
    return vec2<f32>(coverage, outline);
}

/// A polar body's colour: the sector's coverage, then the body's shading.
fn range_polar_color(in: RangeVsOut) -> vec4<f32> {
    let cover = range_polar_coverage(in);
    if (cover.x <= 0.0) {
        return vec4<f32>(0.0);
    }
    return range_surface(in, vec4<f32>(0.0), vec4<f32>(0.0), cover);
}

/// Row `row`'s pick on a polar chart: the sector's distance, as a range
/// bar's candidate.
fn range_polar_pick_row(row: u32) -> DataPickCandidate {
    let resolved = resolve_bar_style(category_geometry_style(), row);
    let bar = range_polar_bar(row, resolved);
    if (!bar.ends.valid) {
        return data_pick_invalid();
    }
    let cursor = category_px(data_pick_query.cursor_ndc_t.xy);
    let best = max(category_wedge_distance(cursor, bar.shape), 0.0);
    if (!data_pick_finite(best)
        || !data_pick_finite(data_pick_query.limits.x)
        || best > max(data_pick_query.limits.x, 0.0)) {
        return data_pick_invalid();
    }
    return DataPickCandidate(
        1u,
        data_pick_query.data.y,
        DATA_PICK_KIND_HISTOGRAM_BIN,
        row,
        bitcast<u32>(bar.shape.end_px),
        0u,
        best,
        row,
    );
}

// Vector export entries (#752): the histogram bins, the histogram's pixel
// column envelope, the category bars, the range bars, the box plots, the
// violins and the raw points of one layer, and their picked highlights,
// placed and styled by the draw's own functions (`bar_quad`,
// `bar_envelope_quad`, `bar_selection_quad`, `category_bar`, `range_bar`,
// `range_fill`, `range_whisker`, `range_connector`, `range_body_progress`,
// `box_stats`, `box_layout`, `box_body`, `violin_segment`, `box_raw_point`,
// `resolve_bar_style`), written as records the vector export turns into
// SVG. Spliced after `bar_columnar.wgsl`, `violin.wgsl` and
// `marker_emit.wgsl`, so nothing here restates how a mark is placed or
// coloured.
//
// Group 0 is the transform, group 1 the style and group 2 the bar style
// map, the draw's own bind groups (a histogram without a style map binds an
// empty one, which resolves to the style). Group 3 is the bar emit's: 0, 1
// and 2 the envelope's pool, params and winners (`vector_emit_bar_envelope`;
// 2 is `common/vector_emit.wgsl`'s pool for the bins), 3 the output, 4 the
// dispatch's parameters, and 8, 9 and 10 a category or range bar layer's
// pool, params and lane table (`category_bars.wgsl`'s), and 12 a picked
// category or range bar's, box's or violin's highlight style: a highlight
// emit binds the bar's body style as group 1, so it resolves the colours
// the body shows, and reads the ring's colour and width here (a violin
// highlight reads its row and half there too). Lane bases of the bins: the edges
// (0) and the values (1).

@group(3) @binding(12) var<uniform> emit_ring: Style;

/// A quad record of `rect` (NDC) in its strip order, or one that draws
/// nothing when the rect has no area.
fn bar_emit_quad(r: u32, rect: vec4<f32>, color_premul: vec4<f32>) {
    let z = vec2<f32>(0.0);
    if (!(rect.z > rect.x) || !(rect.w > rect.y)) {
        emit_quad(r, z, z, z, z, vec4<f32>(0.0));
        return;
    }
    emit_quad(r, rect.xy, vec2<f32>(rect.z, rect.y), vec2<f32>(rect.x, rect.w), rect.zw, color_premul);
}

/// The NDC rect of `rect` in chart-area render pixels (y down).
fn bar_emit_px_rect(rect: vec4<f32>) -> vec4<f32> {
    let a = box_px_to_clip(rect.xy).xy;
    let b = box_px_to_clip(rect.zw).xy;
    return vec4<f32>(min(a, b), max(a, b));
}

/// A rounded body's two records from record `r`: its rect and corner radii
/// in chart-area render pixels and its premultiplied `paint`, then `extra`,
/// its outline or ring width, whether it draws, the pixel-to-NDC scale and
/// `tail` (a body's progress fade and the direction).
fn bar_emit_body(r: u32, valid: bool, rect: vec4<f32>, radii: vec4<f32>, paint: vec4<f32>, extra: vec4<f32>, width: f32, tail: vec4<f32>) {
    let at = emit_record_vec4(r);
    emit_out[at] = bitcast<vec4<u32>>(rect);
    emit_out[at + 1u] = bitcast<vec4<u32>>(radii);
    emit_out[at + 2u] = bitcast<vec4<u32>>(paint);
    let next = emit_record_vec4(r + 1u);
    emit_out[next] = bitcast<vec4<u32>>(extra);
    emit_out[next + 1u] = vec4<u32>(
        bitcast<u32>(width),
        select(0u, 1u, valid),
        bitcast<u32>(transform.pixel_to_ndc.x),
        bitcast<u32>(transform.pixel_to_ndc.y),
    );
    emit_out[next + 2u] = bitcast<vec4<u32>>(vec4<f32>(tail.xyz, f32(category_params.horizontal)));
}

// Quad `k` of bin `i` (`emit_params.per` is 5: the draw's vertices
// `6k..6k + 6`): the fill, then the four borders.
@compute @workgroup_size(64)
fn vector_emit_bars(@builtin(global_invocation_id) id: vec3<u32>) {
    let per = max(emit_params.per, 1u);
    if (id.x >= emit_params.count * per) {
        return;
    }
    let i = emit_params.first + id.x / per;
    let q = bar_quad(
        emit_read_pair(emit_base(0u), i),
        emit_read_pair(emit_base(0u), i + 1u),
        emit_read_pair(emit_base(1u), i),
        resolve_bar_style(base_bar_style(), i),
        id.x % per,
    );
    bar_emit_quad(id.x, q.rect, q.color);
}

// The envelope's quad of pixel column `first + id.x`.
@compute @workgroup_size(64)
fn vector_emit_bar_envelope(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= emit_params.count) {
        return;
    }
    let q = bar_envelope_quad(emit_params.first + id.x);
    bar_emit_quad(id.x, q.rect, q.color);
}

// Outline quad `id.x` (`emit_params.per` is 4) of the selected bin
// `first`, its overrides keyed by `style.dash_len` as the mapped outline's
// (a series without a style map binds an empty one).
@compute @workgroup_size(64)
fn vector_emit_bar_selection(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= emit_params.count * 4u) {
        return;
    }
    let i = emit_params.first + id.x / 4u;
    let q = bar_selection_quad(
        emit_read_pair(emit_base(0u), i),
        emit_read_pair(emit_base(0u), i + 1u),
        emit_read_pair(emit_base(1u), i),
        resolve_bar_style(base_bar_style(), style.dash_len),
        id.x % 4u,
    );
    bar_emit_quad(id.x, q.rect, q.color);
}

// The body of category bar `first + id.x / 2` (`emit_params.per` is 2):
// its rounded rect, fill and outline, as `fs_category_bars` shades a flat
// body.
@compute @workgroup_size(64)
fn vector_emit_category_bars(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= emit_params.count * 2u || id.x % 2u != 0u) {
        return;
    }
    let row = emit_params.first + id.x / 2u;
    let resolved = resolve_bar_style(category_base_style(), row);
    let bar = category_bar(row, resolved);
    bar_emit_body(
        id.x, bar.valid, bar.rect, bar.radii, resolved.fill_color_premul,
        resolved.border_color_premul, resolved.border_width_px, vec4<f32>(0.0),
    );
}

/// A picked highlight's three records from record `r`: the bar's rounded
/// rect with the selection's ring colour and width, the emphasis
/// brightness and the body's progress fade `tail` (`bar_emit_body`), then
/// the body's premultiplied fill, whose alpha says whether the backdrop
/// shows through it. The writer brightens the layers under the bar by the
/// emphasis inside the ring and draws the ring over them.
fn bar_emit_highlight(r: u32, valid: bool, rect: vec4<f32>, radii: vec4<f32>, emphasis: f32, fill: vec4<f32>, tail: vec4<f32>) {
    bar_emit_body(
        r, valid, rect, radii, emit_ring.color_premul,
        vec4<f32>(emphasis, 0.0, 0.0, 0.0), max(emit_ring.line_width_px, 0.0), tail,
    );
    let at = emit_record_vec4(r + 2u);
    emit_out[at] = bitcast<vec4<u32>>(fill);
    emit_out[at + 1u] = vec4<u32>(0u);
    emit_out[at + 2u] = vec4<u32>(0u);
}

// The picked highlight of category bar `first + id.x / 3` (`emit_params.per`
// is 3): its inside ring in the selection's colour and width over its
// emphasis brightness, as `fs_category_bar_selection` draws it.
@compute @workgroup_size(64)
fn vector_emit_category_bar_selection(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= emit_params.count * 3u || id.x % 3u != 0u) {
        return;
    }
    let row = emit_params.first + id.x / 3u;
    let resolved = resolve_bar_style(category_base_style(), row);
    let bar = category_bar(row, resolved);
    bar_emit_highlight(
        id.x, bar.valid, bar.rect, bar.radii, resolved.finish.y, resolved.fill_color_premul,
        vec4<f32>(0.0),
    );
}

// Range bar `first + id.x / 4` (`emit_params.per` is 4), in the draw's
// quad order: its whisker (record 0), its body (records 1 and 2) and its
// connector (record 3).
@compute @workgroup_size(64)
fn vector_emit_range_bars(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= emit_params.count * 4u) {
        return;
    }
    let k = id.x % 4u;
    if (k == 2u) {
        return;
    }
    let row = emit_params.first + id.x / 4u;
    let resolved = resolve_bar_style(category_base_style(), row);
    let bar = range_bar(row, resolved);
    if (!bar.valid) {
        if (k == 1u) {
            bar_emit_body(id.x, false, vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), 0.0, vec4<f32>(0.0));
        } else {
            bar_emit_quad(id.x, vec4<f32>(0.0), vec4<f32>(0.0));
        }
        return;
    }
    // The bar's fill, read once: the body's, and a whisker's without a
    // colour of its own.
    let fill = range_fill(row, bar, resolved.fill_color_premul);
    if (k == 1u) {
        bar_emit_body(
            id.x, true, bar.rect, bar.radii, fill,
            resolved.border_color_premul, resolved.border_width_px, range_body_progress(row, bar),
        );
        return;
    }
    var part = range_whisker(row, bar);
    var color = range_slot_fill(RANGE_SLOT_WHISKER, fill);
    if (k == 3u) {
        part = range_connector(row, bar, resolved);
        color = range_slot_fill(RANGE_SLOT_CONNECTOR, resolved.fill_color_premul);
    }
    if (!part.ok) {
        bar_emit_quad(id.x, vec4<f32>(0.0), vec4<f32>(0.0));
        return;
    }
    bar_emit_quad(id.x, bar_emit_px_rect(part.rect), color);
}

// The picked highlight of range bar `first + id.x / 3` (`emit_params.per`
// is 3): the inside ring around its body over its emphasis brightness, as
// `fs_range_bar_selection` draws it.
@compute @workgroup_size(64)
fn vector_emit_range_bar_selection(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= emit_params.count * 3u || id.x % 3u != 0u) {
        return;
    }
    let row = emit_params.first + id.x / 3u;
    let resolved = resolve_bar_style(category_base_style(), row);
    let bar = range_bar(row, resolved);
    if (!bar.valid) {
        bar_emit_highlight(id.x, false, vec4<f32>(0.0), vec4<f32>(0.0), 0.0, vec4<f32>(0.0), vec4<f32>(0.0));
        return;
    }
    bar_emit_highlight(
        id.x, true, bar.rect, bar.radii, resolved.finish.y,
        range_fill(row, bar, resolved.fill_color_premul), range_body_progress(row, bar),
    );
}

// ───── Box plots, violins and raw points ─────
//
// A box's records follow its draw's quad order (`vs_box_plot`): the low
// stem, low cap, high stem and high cap quads (records 0 to 3), the body
// (records 4 to 6: `bar_emit_body`'s two and its notch), the median quad
// (7), the mean (8) and its outliers (9 on), the last two marker records
// (`common/marker_emit.wgsl`), so `emit_params.per` is the draw's quads
// per box plus two.

/// A box body's notch record at record `r`: `(low CI, median, high CI,
/// depth)` along the value axis in render pixels (depth 0 for a plain box),
/// then 1 in its second vec4's first lane: the body keeps its fill's alpha
/// (`box_body_color`), where a category bar's flat body is opaque.
fn bar_emit_notch(r: u32, notch: vec4<f32>) {
    let at = emit_record_vec4(r);
    emit_out[at] = bitcast<vec4<u32>>(notch);
    emit_out[at + 1u] = vec4<u32>(1u, 0u, 0u, 0u);
    emit_out[at + 2u] = vec4<u32>(0u);
}

/// Stroke quad `stroke` of a box (`box_stroke`) as a quad record: its
/// corners in the draw's strip order (`errorbar_corner`), or one that
/// draws nothing.
fn bar_emit_box_stroke(r: u32, stroke: BoxStroke, color: vec4<f32>) {
    let z = vec2<f32>(0.0);
    if (!stroke.enabled) {
        emit_quad(r, z, z, z, z, vec4<f32>(0.0));
        return;
    }
    let g = stroke.segment;
    let h = g.half_stroke;
    // The transform read once, as the draw reads it.
    let t = transform;
    emit_quad(
        r,
        errorbar_corner_ndc(t, g, true, -h),
        errorbar_corner_ndc(t, g, true, h),
        errorbar_corner_ndc(t, g, false, -h),
        errorbar_corner_ndc(t, g, false, h),
        color,
    );
}

/// A box marker (`BoxMarker`) as a marker record in `color`, at its raw
/// radius as `fs_box_plot` measures it.
fn bar_emit_box_marker(r: u32, m: BoxMarker, color: vec4<f32>) {
    if (!m.valid) {
        emit_none(r);
        return;
    }
    let ndc = box_px_to_clip(m.centre).xy;
    emit_record(
        r,
        vec3<f32>(ndc, m.radius),
        emit_base_slot_word(m.shape, m.filled),
        color,
        vec4<f32>(max(m.radius * 0.32, STROKE_HALF_PX), 0.0, m.half, 0.0),
    );
}

// Record `id.x % per` of box `first + id.x / per`.
@compute @workgroup_size(64)
fn vector_emit_box_plots(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x == 0u) {
        emit_outlines();
    }
    let per = max(emit_params.per, 1u);
    if (id.x >= emit_params.count * per) {
        return;
    }
    // The flags are the first record's index within its box when a box
    // has more records than a chunk holds and is written in parts (the
    // dispatch is then one box, `per` of its records); 0 otherwise.
    let j = emit_params.flags + id.x % per;
    if (j == 5u || j == 6u) {
        return;
    }
    let row = emit_params.first + id.x / per;
    let z = vec4<f32>(0.0);
    let s = box_stats(row);
    let resolved = box_body_style(category_base_style(), row);
    let place = box_layout(s, resolved);
    if (!s.valid || !place.valid) {
        if (j == 4u) {
            bar_emit_body(id.x, false, z, z, z, z, 0.0, z);
            bar_emit_notch(id.x + 2u, z);
        } else if (j >= 8u) {
            emit_none(id.x);
        } else {
            bar_emit_quad(id.x, z, z);
        }
        return;
    }
    let body = box_body(s, place, resolved);
    if (j == 4u) {
        bar_emit_body(
            id.x, body.valid, body.rect, body.radii, resolved.fill_color_premul,
            resolved.border_color_premul, resolved.border_width_px, z,
        );
        bar_emit_notch(id.x + 2u, body.notch);
        return;
    }
    if (j >= 8u) {
        let markers = box_markers_style(row);
        if (j == 8u) {
            bar_emit_box_marker(id.x, box_mean(s, place, markers), markers.fill_color_premul);
        } else {
            bar_emit_box_marker(id.x, box_outlier(s, place, markers, row, j - 9u), markers.border_color_premul);
        }
        return;
    }
    let quad = select(j, BOX_QUAD_MEDIAN, j == 7u);
    let strokes = box_strokes_style(row);
    let color = select(strokes.border_color_premul, strokes.fill_color_premul, quad == BOX_QUAD_MEDIAN);
    bar_emit_box_stroke(id.x, box_stroke(quad, s, place, body, strokes), color);
}

// The picked highlight of box `first + id.x / 4` (`emit_params.per` is 4):
// the inside ring around its body over its emphasis brightness, as
// `fs_box_plot_selection` draws it (`bar_emit_highlight`'s three records),
// then its notch (`bar_emit_notch`).
@compute @workgroup_size(64)
fn vector_emit_box_plot_selection(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= emit_params.count * 4u || id.x % 4u != 0u) {
        return;
    }
    let row = emit_params.first + id.x / 4u;
    let z = vec4<f32>(0.0);
    let s = box_stats(row);
    let resolved = box_body_style(category_base_style(), row);
    let place = box_layout(s, resolved);
    if (!s.valid || !place.valid) {
        bar_emit_highlight(id.x, false, z, z, 0.0, z, z);
        bar_emit_notch(id.x + 3u, z);
        return;
    }
    let body = box_body(s, place, resolved);
    bar_emit_highlight(
        id.x, body.valid, body.rect, body.radii, resolved.finish.y, resolved.fill_color_premul, z,
    );
    bar_emit_notch(id.x + 3u, body.notch);
}

/// A violin segment's two records from record `r` (`violin_vertex`'s
/// inputs): `(along a, width a, along b, width b)` in render pixels, its
/// premultiplied `paint` and `under`, then `(middle, side sign, width,
/// 0)` with whether it draws in the last lane, `(pixel-to-NDC x, y,
/// horizontal, neighbours)` (1 with a previous point, 2 with a next one)
/// and `extra`.
fn bar_emit_violin(r: u32, valid: bool, h: u32, seg: ViolinSegment, paint: vec4<f32>, under: vec4<f32>, width: f32, extra: vec4<f32>) {
    let at = emit_record_vec4(r);
    let next = emit_record_vec4(r + 1u);
    if (!valid) {
        emit_out[at] = vec4<u32>(0u);
        emit_out[at + 1u] = vec4<u32>(0u);
        emit_out[at + 2u] = vec4<u32>(0u);
        emit_out[next] = vec4<u32>(0u);
        emit_out[next + 1u] = vec4<u32>(0u);
        emit_out[next + 2u] = vec4<u32>(0u);
        return;
    }
    emit_out[at] = bitcast<vec4<u32>>(vec4<f32>(seg.a.along, seg.a.width, seg.b.along, seg.b.width));
    emit_out[at + 1u] = bitcast<vec4<u32>>(paint);
    emit_out[at + 2u] = bitcast<vec4<u32>>(under);
    emit_out[next] = vec4<u32>(
        bitcast<u32>(seg.place.middle),
        bitcast<u32>(violin_side_sign(h)),
        bitcast<u32>(width),
        1u,
    );
    emit_out[next + 1u] = vec4<u32>(
        bitcast<u32>(transform.pixel_to_ndc.x),
        bitcast<u32>(transform.pixel_to_ndc.y),
        category_params.horizontal,
        select(0u, 1u, seg.prev.ok) | select(0u, 2u, seg.next.ok),
    );
    emit_out[next + 2u] = bitcast<vec4<u32>>(extra);
}

// Segment `first + id.x / 2` of a violin layer (`emit_params.per` is 2):
// its trapezoid's fill and its outline, as `vs_violin` styles it.
@compute @workgroup_size(64)
fn vector_emit_violins(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= emit_params.count * 2u || id.x % 2u != 0u) {
        return;
    }
    let at = violin_instance(emit_params.first + id.x / 2u);
    var seg: ViolinSegment;
    seg.valid = false;
    var resolved = category_geometry_style();
    if (at.x < category_lanes[VIOLIN_LANE_HALVES]) {
        let seg0 = violin_segment(at.x, at.y, category_geometry_style());
        if (seg0.valid) {
            resolved = violin_style(at.x, seg0.group);
            seg = violin_segment(at.x, at.y, resolved);
        }
    }
    bar_emit_violin(
        id.x, seg.valid, at.x, seg, resolved.fill_color_premul, resolved.border_color_premul,
        max(resolved.border_width_px, 0.0), vec4<f32>(0.0),
    );
}

// Segment `first + id.x / 2` of a picked violin (`emit_params.per` is 2):
// the outline in the selection's colour and width over the body's
// emphasis, as `vs_violin_selection` keeps the selected category
// (`emit_ring.dash_len`) and half (`emit_ring.primitive_flags`); `under`
// is the body's fill, and `extra.x` the emphasis.
@compute @workgroup_size(64)
fn vector_emit_violin_selection(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= emit_params.count * 2u || id.x % 2u != 0u) {
        return;
    }
    let at = violin_instance(emit_params.first + id.x / 2u);
    let half = emit_ring.primitive_flags;
    var seg: ViolinSegment;
    seg.valid = false;
    var resolved = category_geometry_style();
    if (at.x < category_lanes[VIOLIN_LANE_HALVES] && (half == 0u || half == violin_lane(at.x, VIOLIN_HALF_SIDE))) {
        resolved = violin_style(at.x, emit_ring.dash_len);
        seg = violin_segment(at.x, at.y, resolved);
        seg.valid = seg.valid && seg.group == emit_ring.dash_len;
    }
    bar_emit_violin(
        id.x, seg.valid, at.x, seg, emit_ring.color_premul, resolved.fill_color_premul,
        max(emit_ring.line_width_px, 0.0), vec4<f32>(resolved.finish.y, 0.0, 0.0, 0.0),
    );
}

/// Raw point `m` as a marker record in `color`, at the visual radius
/// `box_point_distance` measures it by, with `extra.y` a highlight's ring
/// width.
fn bar_emit_box_point(r: u32, m: BoxRawPoint, color: vec4<f32>, ring: f32) {
    if (!m.valid) {
        emit_none(r);
        return;
    }
    let visual_r = visual_shape_radius(m.shape, m.radius);
    emit_record(
        r,
        vec3<f32>(box_px_to_clip(m.centre).xy, visual_r),
        emit_base_slot_word(m.shape, m.filled),
        color,
        vec4<f32>(max(visual_r * 0.32, STROKE_HALF_PX), ring, m.half, 0.0),
    );
}

// Raw point `first + id.x` of a box plot, as `vs_box_points` draws it.
@compute @workgroup_size(64)
fn vector_emit_box_points(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x == 0u) {
        emit_outlines();
    }
    if (id.x >= emit_params.count) {
        return;
    }
    bar_emit_box_point(id.x, box_raw_point(emit_params.first + id.x), box_points_slot().fill_color_premul, 0.0);
}

// The picked raw point `first`: its marker's ring outside it in the
// selection's colour and width, as `fs_box_point_selection` draws it.
@compute @workgroup_size(64)
fn vector_emit_box_point_selection(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x == 0u) {
        emit_outlines();
    }
    if (id.x >= emit_params.count) {
        return;
    }
    bar_emit_box_point(
        id.x, box_raw_point(emit_params.first + id.x), style.color_premul,
        max(style.line_width_px, 0.0),
    );
}

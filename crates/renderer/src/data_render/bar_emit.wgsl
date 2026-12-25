// Vector export entries (#752): the histogram bins, the histogram's pixel
// column envelope, the category bars and the range bars of one layer, and
// their picked highlights, placed and styled by the draw's own functions
// (`bar_quad`, `bar_envelope_quad`, `bar_selection_quad`, `category_bar`,
// `range_bar`, `range_fill`, `range_whisker`, `range_connector`,
// `range_body_progress`, `resolve_bar_style`), written as records the
// vector export turns into SVG. Spliced after `bar_columnar.wgsl`, so
// nothing here restates how a bar is placed or coloured.
//
// Group 0 is the transform, group 1 the style and group 2 the bar style
// map, the draw's own bind groups (a histogram without a style map binds an
// empty one, which resolves to the style). Group 3 is the bar emit's: 0, 1
// and 2 the envelope's pool, params and winners (`vector_emit_bar_envelope`;
// 2 is `common/vector_emit.wgsl`'s pool for the bins), 3 the output, 4 the
// dispatch's parameters, and 8, 9 and 10 a category or range bar layer's
// pool, params and lane table (`category_bars.wgsl`'s), and 12 a picked
// category or range bar's highlight style: a highlight emit binds the bar's
// body style as group 1, so it resolves the colours the body shows, and
// reads the ring's colour and width here. Lane bases of the bins: the edges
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
/// the body under it: its premultiplied fill, outline colour and outline
/// width, so the writer brightens the colours the body shows.
fn bar_emit_highlight(r: u32, valid: bool, rect: vec4<f32>, radii: vec4<f32>, emphasis: f32, fill: vec4<f32>, resolved: ResolvedBarStyle, tail: vec4<f32>) {
    bar_emit_body(
        r, valid, rect, radii, emit_ring.color_premul,
        vec4<f32>(emphasis, 0.0, 0.0, 0.0), max(emit_ring.line_width_px, 0.0), tail,
    );
    let at = emit_record_vec4(r + 2u);
    emit_out[at] = bitcast<vec4<u32>>(fill);
    emit_out[at + 1u] = bitcast<vec4<u32>>(resolved.border_color_premul);
    emit_out[at + 2u] = vec4<u32>(bitcast<u32>(resolved.border_width_px), 0u, 0u, 0u);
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
        resolved, vec4<f32>(0.0),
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
        bar_emit_highlight(id.x, false, vec4<f32>(0.0), vec4<f32>(0.0), 0.0, vec4<f32>(0.0), resolved, vec4<f32>(0.0));
        return;
    }
    bar_emit_highlight(
        id.x, true, bar.rect, bar.radii, resolved.finish.y,
        range_fill(row, bar, resolved.fill_color_premul), resolved, range_body_progress(row, bar),
    );
}

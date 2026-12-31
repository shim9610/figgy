// The letter bar entries (#671): a category bar series with a letter draws
// each bar as the letter's outline stretched to the bar's rect, in the
// bar's resolved fill. The bar is `category_bar`'s, so its place, stack
// order, pick, highlight and labels are the bar module's; only the draw's
// fragment differs. The outline follows the group's value lanes in the
// series' lane table: word `members` is its segment count, then four f32
// words `(x0, y0, x1, y1)` per segment in the ink box mapped to `0..1`, y
// up (SHADER_COMMON.md §5.13).

@vertex
fn vs_category_bar_letter(@builtin(vertex_index) vi: u32, @builtin(instance_index) i: u32) -> CategoryVsOut {
    // A lit highlight's row (#1040), as `vs_category_bars`.
    let row = category_selection_row(i);
    if (row >= category_params.count) {
        var none: CategoryVsOut;
        return none;
    }
    return category_vertex(vi, row, resolve_bar_style(category_base_style(), row));
}

/// The share of the pixel square at `px` (its low corner, chart-area
/// render pixels, y down) that the letter stretched to `rect` covers: the
/// exact area coverage of its flattened outline (§5.34), non-zero rule.
fn category_letter_cover(px: vec2<f32>, rect: vec4<f32>) -> f32 {
    let first = category_params.members + 1u;
    let count = category_lanes[category_params.members];
    let origin = vec2<f32>(rect.x, rect.w);
    let span = vec2<f32>(rect.z - rect.x, rect.y - rect.w);
    var winding = 0.0;
    for (var k = 0u; k < count; k = k + 1u) {
        let w = first + k * 4u;
        let e = vec4<f32>(
            bitcast<f32>(category_lanes[w]),
            bitcast<f32>(category_lanes[w + 1u]),
            bitcast<f32>(category_lanes[w + 2u]),
            bitcast<f32>(category_lanes[w + 3u]),
        );
        winding = winding + edge_cover(vec4<f32>(origin + e.xy * span, origin + e.zw * span), px);
    }
    return clamp(abs(winding), 0.0, 1.0);
}

@fragment
fn fs_category_bar_letter(in: CategoryVsOut) -> @location(0) vec4<f32> {
    let cover = category_letter_cover(in.local - vec2<f32>(0.5), in.rect);
    if (cover <= 0.0 || in.fill.a <= 0.0) {
        discard;
    }
    return faded(in.fill * cover);
}

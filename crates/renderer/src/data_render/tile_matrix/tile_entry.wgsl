// Tile matrix entries (#648): the draw (background cells, then the entries
// in entry order), the picked entry's highlight and the typed pick with its
// reduction, over `tile_input.wgsl`.

const TILE_VERTICES: u32 = 6u;

struct TileVsOut {
    @builtin(position) pos: vec4<f32>,
    /// The vertex in chart-area render pixels, y down.
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) rect: vec4<f32>,
    @location(2) @interpolate(flat) fill: vec4<f32>,
    @location(3) @interpolate(flat) outline: vec4<f32>,
    @location(4) @interpolate(flat) metrics: vec4<f32>,
};

/// A corner of `rect` grown by `margin` render pixels, as a quad of two
/// triangles; a draw that is not valid collapses.
fn tile_vertex(vi: u32, draw: TileDraw, margin: f32) -> TileVsOut {
    var out: TileVsOut;
    out.pos = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    out.local = vec2<f32>(0.0);
    out.rect = draw.rect;
    out.fill = draw.fill;
    out.outline = draw.outline;
    out.metrics = draw.metrics;
    if (!draw.valid) {
        return out;
    }
    var corner_map = array<u32, 6>(0u, 1u, 2u, 2u, 1u, 3u);
    let corner = corner_map[vi % TILE_VERTICES];
    let lo = draw.rect.xy - vec2<f32>(margin);
    let hi = draw.rect.zw + vec2<f32>(margin);
    let p = vec2<f32>(select(lo.x, hi.x, (corner & 1u) != 0u), select(lo.y, hi.y, corner >= 2u));
    out.local = p;
    out.pos = vec4<f32>(p.x * transform.pixel_to_ndc.x - 1.0, 1.0 - p.y * transform.pixel_to_ndc.y, 0.0, 1.0);
    return out;
}

/// The quad margin a glyph needs: none for a plain box, whose quad is the
/// box and is covered by the rasterizer edge to edge, so neighbouring cells
/// meet without a seam; half the outline and the anti-aliasing otherwise.
fn tile_margin(draw: TileDraw) -> f32 {
    let outline = max(draw.metrics.x, 0.0);
    if (draw.metrics.z == TILE_KIND_RECT && outline <= 0.0) {
        return 0.0;
    }
    return outline * 0.5 + 1.0;
}

@vertex
fn vs_tile_matrix(@builtin(vertex_index) vi: u32, @builtin(instance_index) instance: u32) -> TileVsOut {
    let background = tile_background_cells();
    var draw: TileDraw;
    // A lit highlight (#1040) draws its row set's entries, no background.
    if (style.shape_id == SELECTION_ROWS_SHAPE) {
        draw = tile_entry_draw(tile_selection_row(instance));
    } else if (instance < background) {
        draw = tile_background_draw(instance);
    } else {
        draw = tile_entry_draw(instance - background);
    }
    return tile_vertex(vi, draw, tile_margin(draw));
}

@fragment
fn fs_tile_matrix(in: TileVsOut) -> @location(0) vec4<f32> {
    // The derivative first, in uniform control flow: a browser refuses
    // `fwidth` after a branch on a fragment input.
    let shape = tile_distance(in.local, in.rect, in.metrics);
    let d = shape.x;
    let aa = max(fwidth(d), MARKER_AA_MIN_PX);
    let width = max(in.metrics.x, 0.0);
    if (in.metrics.z == TILE_KIND_LETTER) {
        let cover = tile_letter_cover(in.local - vec2<f32>(0.5), in.rect, u32(in.metrics.y), u32(in.metrics.w));
        if (cover <= 0.0 || in.fill.a <= 0.0) {
            discard;
        }
        return faded(in.fill * cover);
    }
    if (in.metrics.z == TILE_KIND_RECT && width <= 0.0) {
        // The quad is the box. A background cell is not a row: a dimmed
        // series (#1040) keeps it at full opacity.
        if (in.fill.a <= 0.0) {
            discard;
        }
        return select(faded(in.fill), in.fill, in.metrics.y == TILE_BACKGROUND);
    }
    let filled = shape.y > 0.5;
    // An open marker glyph's stroke is the default at 1x: a tile glyph is
    // sized by its cell, and its outline (`width`) is the scaled stroke.
    var fill_cover = 1.0 - smoothstep(-aa, aa, marker_edge(d, filled, STROKE_HALF_PX));
    if (in.metrics.z == TILE_KIND_RECT) {
        // A box's edge is axis aligned: its coverage is the pixel's.
        fill_cover = clamp(0.5 - d, 0.0, 1.0);
    }
    var outline_cover = 0.0;
    if (width > 0.0) {
        outline_cover = 1.0 - smoothstep(-aa, aa, abs(d) - width * 0.5);
    }
    let color = in.outline * outline_cover + in.fill * fill_cover * (1.0 - outline_cover);
    if (color.a <= 0.0) {
        discard;
    }
    return faded(color);
}

// ───── Selection ─────
//
// The picked entry's highlight: a ring just outside its glyph box in the
// selection's colour (`style.color_premul`) and width
// (`style.line_width_px`). The caller draws only the selected entry's
// instance, offset past the background cells by `instance` itself. A
// highlight's style (`style.shape_id == SELECTION_ROWS_SHAPE`, #651,
// SHADER_COMMON.md §5.39) draws instance `i` at entry `rows[i]` of the row
// set it highlights instead: `style.cap_half_px` holds (as bits) the set's
// `u32` lane base in the pool. The tile matrix reads neither lane
// otherwise. The rows are the host's row set, read in place.

/// The entry instance `i` outlines: `i`, or a highlight's row `i` of its set.
fn tile_selection_row(i: u32) -> u32 {
    if (style.shape_id != SELECTION_ROWS_SHAPE) {
        return i;
    }
    return bitcast<u32>(tile_pool[bitcast<u32>(style.cap_half_px) + i]);
}

@vertex
fn vs_tile_matrix_selection(@builtin(vertex_index) vi: u32, @builtin(instance_index) i: u32) -> TileVsOut {
    let draw = tile_entry_draw(tile_selection_row(i));
    let width = max(style.line_width_px, 0.0);
    var out = tile_vertex(vi, draw, width + 1.0);
    out.fill = style.color_premul;
    out.metrics = vec4<f32>(width, 0.0, TILE_KIND_RECT, 0.0);
    return out;
}

@fragment
fn fs_tile_matrix_selection(in: TileVsOut) -> @location(0) vec4<f32> {
    let half = (in.rect.zw - in.rect.xy) * 0.5;
    let d = sd_box(in.local - (in.rect.xy + in.rect.zw) * 0.5, half);
    let width = in.metrics.x;
    // Covered for 0 <= d <= width, with a pixel of coverage at each edge.
    let cover = clamp(0.5 + d, 0.0, 1.0) * clamp(0.5 + width - d, 0.0, 1.0);
    if (cover <= 0.0 || width <= 0.0) {
        discard;
    }
    return in.fill * cover;
}

// ───── Typed data pick (compute) ─────
//
// The pick reads the same functions as the draw. An entry's candidate is
// its glyph box (a marker's too): `distance_px` the cursor's distance to
// it, 0 inside; on a tie the later entry, which is drawn on top, wins.
// Its kind is 0, a point: `index0` is the entry. Background cells do not
// pick.

const TILE_PICK_WORKGROUP_SIZE: u32 = 64u;

@group(1) @binding(1) var<uniform> data_pick_query: DataPickQuery;
// One candidate per workgroup (#445), folded by `pick_reduce_tile_matrix`.
@group(1) @binding(3) var<storage, read_write> data_pick_partials: array<DataPickCandidate>;
@group(1) @binding(8) var<storage, read_write> data_pick_output: DataPickCandidate;

var<workgroup> tile_pick_shared: array<DataPickCandidate, TILE_PICK_WORKGROUP_SIZE>;

// Windows DX12: bounded per-invocation zeroing avoids aggregate DXIL stores.
// Keep this override paired with gpu_compile::workgroup_options.
override FIGGY_EXPLICIT_WORKGROUP_ZERO: bool = false;

fn figgy_zero_workgroup(local_index: u32) {
    if FIGGY_EXPLICIT_WORKGROUP_ZERO {
        tile_pick_shared[local_index] = DataPickCandidate();
        workgroupBarrier();
    }
}

fn tile_pick_invalid() -> DataPickCandidate {
    return DataPickCandidate(0u, data_pick_query.data.y, 0u, 0u, 0u, 0u, 0.0, 0u);
}

/// Nearer wins; on a tie the later entry.
fn tile_pick_better(candidate: DataPickCandidate, incumbent: DataPickCandidate) -> bool {
    if (candidate.valid == 0u) {
        return false;
    }
    if (incumbent.valid == 0u) {
        return true;
    }
    if (candidate.distance_px != incumbent.distance_px) {
        return candidate.distance_px < incumbent.distance_px;
    }
    return candidate.primitive_order > incumbent.primitive_order;
}

fn tile_pick_row(row: u32) -> DataPickCandidate {
    let draw = tile_entry_draw(row);
    if (!draw.valid) {
        return tile_pick_invalid();
    }
    let cursor = tile_px(data_pick_query.cursor_ndc_t.xy);
    let half = (draw.rect.zw - draw.rect.xy) * 0.5;
    let distance = max(sd_box(cursor - (draw.rect.xy + draw.rect.zw) * 0.5, half), 0.0);
    if (!tile_finite(distance)
        || !tile_finite(data_pick_query.limits.x)
        || distance > max(data_pick_query.limits.x, 0.0)) {
        return tile_pick_invalid();
    }
    return DataPickCandidate(1u, data_pick_query.data.y, 0u, row, 0u, 0u, distance, row);
}

fn tile_pick_fold(local_index: u32, best: DataPickCandidate) -> DataPickCandidate {
    tile_pick_shared[local_index] = best;
    workgroupBarrier();
    for (var stride = TILE_PICK_WORKGROUP_SIZE / 2u; stride > 0u; stride = stride / 2u) {
        if (local_index < stride) {
            let candidate = tile_pick_shared[local_index + stride];
            if (tile_pick_better(candidate, tile_pick_shared[local_index])) {
                tile_pick_shared[local_index] = candidate;
            }
        }
        workgroupBarrier();
    }
    return tile_pick_shared[0];
}

@compute @workgroup_size(TILE_PICK_WORKGROUP_SIZE)
fn pick_tile_matrix(
    @builtin(local_invocation_index) local_index: u32,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    figgy_zero_workgroup(local_index);
    // The linear workgroup: the dispatch is split into two dimensions past
    // the per-dimension limit (#445).
    let group = workgroup_id.x + workgroup_id.y * groups.x;
    let row = group * TILE_PICK_WORKGROUP_SIZE + local_index;
    var best = tile_pick_invalid();
    if (row < tile_entries()) {
        best = tile_pick_row(row);
    }
    let folded = tile_pick_fold(local_index, best);
    if (local_index == 0u) {
        data_pick_partials[group] = folded;
    }
}

@compute @workgroup_size(TILE_PICK_WORKGROUP_SIZE)
fn pick_reduce_tile_matrix(@builtin(local_invocation_index) local_index: u32) {
    figgy_zero_workgroup(local_index);
    var best = tile_pick_invalid();
    let count = arrayLength(&data_pick_partials);
    var index = local_index;
    while (index < count) {
        let candidate = data_pick_partials[index];
        if (tile_pick_better(candidate, best)) {
            best = candidate;
        }
        index = index + TILE_PICK_WORKGROUP_SIZE;
    }
    let folded = tile_pick_fold(local_index, best);
    if (local_index == 0u) {
        data_pick_output = folded;
    }
}

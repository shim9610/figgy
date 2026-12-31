// Tile matrix input (#648, SHADER_COMMON.md §5.32): what an instance of a
// tile matrix series draws, over the category bar pipeline layout (group 2
// the glyph table in the bar style map's slot buffer, group 3 the column
// pool, `CategoryBarParams` and the lane table).
//
// The lane table is `TILE_HEADER` words (`TILE_LANE_*`). An axis that
// carries a `category_order` names the pool lane base of its inverse order
// table (#647): a `u32` index column the pool keeps once per order and every
// series and track drawn on it shares, entry `c` the slot category `c` is
// drawn in. Slots
// `0..glyphs` of group 2 are the glyphs, the next `stops` the colour bar's
// ramp control points (straight RGBA in `fill`). Nothing per entry is
// stored: every cell, box and colour is computed here from the columns on
// each draw.
//
// CPU twin of the layout: `data_render/tile_matrix.rs` (`TILE_LANE_*`).

const TILE_LANE_X: u32 = 0u;
const TILE_LANE_Y: u32 = 1u;
const TILE_LANE_GLYPH: u32 = 2u;
const TILE_LANE_COLOR: u32 = 3u;
const TILE_LANE_SIZE: u32 = 4u;
const TILE_LANE_GLYPHS: u32 = 5u;
const TILE_LANE_STOPS: u32 = 6u;
const TILE_LANE_FLAGS: u32 = 7u;
const TILE_LANE_DENSE: u32 = 8u;
const TILE_LANE_BACKGROUND: u32 = 9u;
const TILE_LANE_X_CATEGORIES: u32 = 10u;
const TILE_LANE_Y_CATEGORIES: u32 = 11u;
const TILE_LANE_X_ORDER: u32 = 12u;
const TILE_LANE_Y_ORDER: u32 = 13u;
const TILE_LANE_GAP: u32 = 14u;
const TILE_LANE_Z_MIN: u32 = 16u;
const TILE_LANE_Z_MAX: u32 = 18u;
const TILE_LANE_SIZE_MIN: u32 = 20u;
const TILE_LANE_SIZE_MAX: u32 = 22u;
const TILE_LANE_SIZE_FRACTIONS: u32 = 24u;
const TILE_LANE_NAN: u32 = 26u;
const TILE_LANE_BACKGROUND_COLOR: u32 = 30u;
const TILE_LANE_X_CELLS: u32 = 34u;
const TILE_LANE_Y_CELLS: u32 = 35u;
const TILE_LANE_LETTER_MIN: u32 = 36u;
const TILE_HEADER: u32 = 37u;

/// A lane, an order table or a count that is not there.
const TILE_ABSENT: u32 = 0xffffffffu;

const TILE_FLAG_COLOR: u32 = 1u;
const TILE_FLAG_LOG_Z: u32 = 2u;
const TILE_FLAG_SIZE: u32 = 4u;
const TILE_FLAG_SIZE_AREA: u32 = 8u;
const TILE_FLAG_DENSE: u32 = 16u;

/// `TileGlyphSlot.params.w`: the glyph's box, filled.
const TILE_KIND_RECT: f32 = 0.0;
/// A background cell's `metrics.y`, which a box glyph never reads: its
/// draw is not a row and a dimmed series (#1040) does not fade it.
const TILE_BACKGROUND: f32 = -1.0;
/// `TileGlyphSlot.params.w`: a marker shape inscribed in the box.
const TILE_KIND_MARKER: f32 = 1.0;
/// `TileGlyphSlot.params.w`: a letter (#672). `params.y` is the lane
/// table word its outline starts at (after the header), `params.z` its
/// segment count and `unused.x` its ink aspect (width / height). Each
/// segment is four f32 words `(x0, y0, x1, y1)` in the ink box mapped to
/// `0..1`, y up.
const TILE_KIND_LETTER: f32 = 2.0;

/// One glyph of the table, or one ramp stop after them: the bar style map's
/// 112 B slot (`BarStyleSlotGpu`) read as a glyph. CPU twin:
/// `renderer/style.rs::tile_matrix_style_map`.
struct TileGlyphSlot {
    /// The premultiplied fill; a ramp stop's straight RGBA.
    fill: vec4<f32>,
    /// The premultiplied outline colour.
    outline: vec4<f32>,
    /// x = outline width in render pixels, y = marker shape id (a letter's
    /// first outline word), z = 0 (a letter's segment count),
    /// w = `TILE_KIND_*`.
    params: vec4<f32>,
    /// The box inside the cell as fractions `(x0, y0, x1, y1)`, y towards
    /// the cell's higher y value.
    bounds: vec4<f32>,
    /// x = a letter's ink aspect; the slot's other finish lanes and its
    /// fill pattern lanes (#790) are unread here.
    unused: vec4<f32>,
    unused_pattern: vec4<f32>,
    unused_pattern_color: vec4<f32>,
};

@group(2) @binding(5) var<storage, read> tile_slots: array<TileGlyphSlot>;

@group(3) @binding(8) var<storage, read> tile_pool: array<f32>;
@group(3) @binding(9) var<uniform> tile_params: CategoryBarParams;
@group(3) @binding(10) var<storage, read> tile_lanes: array<u32>;

/// `category_bars.wgsl`'s params, which this module does not splice: the
/// fields a tile matrix reads are `count` (the entries) and `scale`.
struct CategoryBarParams {
    positions: u32,
    count: u32,
    member: u32,
    members: u32,
    mode: u32,
    horizontal: u32,
    gap_px: f32,
    group_width: f32,
    corner_radius_px: f32,
    emphasis: f32,
    scale: f32,
    seed: u32,
    slot_half: vec2<f32>,
    wedge: u32,
    slot: u32,
    slots: u32,
    _reserved0: u32,
    category_order: u32,
    stack_order: u32,
};

fn tile_lane(word: u32) -> u32 {
    return tile_lanes[word];
}

fn tile_flag(bit: u32) -> bool {
    return (tile_lanes[TILE_LANE_FLAGS] & bit) != 0u;
}

fn tile_f32(word: u32) -> f32 {
    return bitcast<f32>(tile_lanes[word]);
}

fn tile_pair_at(word: u32) -> vec2<f32> {
    return vec2<f32>(tile_f32(word), tile_f32(word + 1u));
}

fn tile_finite(v: f32) -> bool {
    return (bitcast<u32>(v) & 0x7f800000u) != 0x7f800000u;
}

/// The `(hi, lo)` pair of entry `row` in the column at lane `base`.
fn tile_pair(base: u32, row: u32) -> vec2<f32> {
    let lanes = bitcast<u32>(tile_pool[column_header_word(base)]);
    let lane = column_value_word(base, lanes, row);
    return column_value(lanes, tile_pool[lane], tile_pool[lane + 1u]);
}

/// Entry `row` of the `u32` index column at lane `base`, or `TILE_ABSENT`
/// when it is not a whole number in `0..2^32` (a NaN draws nothing). A
/// `u32` column is stored as an exact pair; `hi` may round up to `2^32`,
/// which the wrapping sum with `lo` brings back.
fn tile_index(base: u32, row: u32) -> u32 {
    let v = tile_pair(base, row);
    if (!tile_finite(v.x) || !tile_finite(v.y) || v.x < 0.0
        || v.x != floor(v.x) || v.y != floor(v.y) || v.x > 4294967296.0) {
        return TILE_ABSENT;
    }
    let hi = select(u32(v.x), 0u, v.x >= 4294967296.0);
    let index = hi + bitcast<u32>(i32(v.y));
    // A negative sum, or one past u32, is not an index.
    if (v.x + v.y < 0.0 || v.x + v.y > 4294967295.0) {
        return TILE_ABSENT;
    }
    return index;
}

/// A `u32` as a `(hi, lo)` pair, exact.
fn tile_u32_pair(v: u32) -> vec2<f32> {
    let hi = f32(v);
    let base = select(u32(hi), 0u, hi >= 4294967296.0);
    return vec2<f32>(hi, f32(bitcast<i32>(v - base)));
}

/// The slot along an axis of index `index`: its category's slot on a
/// categorical axis (`TILE_ABSENT` past the categories), the index itself
/// on a numeric one.
fn tile_slot(index: u32, categories_word: u32, order_word: u32) -> u32 {
    let categories = tile_lanes[categories_word];
    if (index == TILE_ABSENT || categories == 0u) {
        return index;
    }
    if (index >= categories) {
        return TILE_ABSENT;
    }
    let order = tile_lanes[order_word];
    if (order == TILE_ABSENT) {
        return index;
    }
    // A `u32` index lane of the pool (one word per value).
    return bitcast<u32>(tile_pool[order + index]);
}

/// The entries the series draws.
fn tile_entries() -> u32 {
    return tile_params.count;
}

/// The background cells drawn before the entries.
fn tile_background_cells() -> u32 {
    return tile_lanes[TILE_LANE_BACKGROUND];
}

/// The slots `(x, y)` of entry `row`'s cell, `TILE_ABSENT` in either when
/// the entry draws nothing.
fn tile_entry_slots(row: u32) -> vec2<u32> {
    var cx: u32;
    var cy: u32;
    if (tile_flag(TILE_FLAG_DENSE)) {
        let n = max(tile_lanes[TILE_LANE_DENSE], 1u);
        cx = row % n;
        cy = row / n;
    } else {
        cx = tile_index(tile_lanes[TILE_LANE_X], row);
        cy = tile_index(tile_lanes[TILE_LANE_Y], row);
    }
    return vec2<u32>(
        tile_slot(cx, TILE_LANE_X_CATEGORIES, TILE_LANE_X_ORDER),
        tile_slot(cy, TILE_LANE_Y_CATEGORIES, TILE_LANE_Y_ORDER),
    );
}

/// The chart-area render pixel (y down) of an NDC point.
fn tile_px(ndc: vec2<f32>) -> vec2<f32> {
    return vec2<f32>((ndc.x + 1.0) / transform.pixel_to_ndc.x, (1.0 - ndc.y) / transform.pixel_to_ndc.y);
}

/// The box of a cell at slots `slots` laid out by fractions `bounds`, in
/// render pixels `(x0, y0, x1, y1)` with `x0 <= x1`, `y0 <= y1`, inside
/// the cell shrunk by half the gap on each side. Zero-sized when the cell
/// is not drawn or the gap covers it.
struct TileBox {
    valid: bool,
    rect: vec4<f32>,
};

fn tile_box(slots: vec2<u32>, bounds: vec4<f32>) -> TileBox {
    var out: TileBox;
    out.valid = false;
    out.rect = vec4<f32>(0.0);
    if (slots.x == TILE_ABSENT || slots.y == TILE_ABSENT) {
        return out;
    }
    let tf = transform;
    let x = tile_u32_pair(slots.x);
    let y = tile_u32_pair(slots.y);
    // The cell's low and high data edges, half a slot each way: `lo` is
    // small, so the half is exact there.
    let low = tile_px(data_to_ndc(tf, x - vec2<f32>(0.0, 0.5), y - vec2<f32>(0.0, 0.5)));
    let high = tile_px(data_to_ndc(tf, x + vec2<f32>(0.0, 0.5), y + vec2<f32>(0.0, 0.5)));
    if (!tile_finite(low.x) || !tile_finite(low.y) || !tile_finite(high.x) || !tile_finite(high.y)) {
        return out;
    }
    let gap = vec2<f32>(tile_f32(TILE_LANE_GAP), tile_f32(TILE_LANE_GAP + 1u)) * 0.5;
    let span = high - low;
    let inset = sign(span) * gap;
    if (any(abs(span) <= gap * 2.0)) {
        return out;
    }
    let e0 = low + inset;
    let e1 = high - inset;
    let a = mix(e0, e1, bounds.xy);
    let b = mix(e0, e1, bounds.zw);
    out.rect = vec4<f32>(min(a, b), max(a, b));
    out.valid = all(out.rect.zw > out.rect.xy);
    return out;
}

/// Entry `row`'s glyph index, `TILE_ABSENT` past the table.
fn tile_glyph(row: u32) -> u32 {
    let base = tile_lanes[TILE_LANE_GLYPH];
    var glyph = 0u;
    if (base != TILE_ABSENT) {
        glyph = tile_index(base, row);
    }
    if (glyph >= tile_lanes[TILE_LANE_GLYPHS]) {
        return TILE_ABSENT;
    }
    return glyph;
}

/// The colour bar's ramp at `t` from the stop slots after the glyphs.
fn tile_ramp(t: f32) -> vec4<f32> {
    let n = tile_lanes[TILE_LANE_STOPS];
    let first = tile_lanes[TILE_LANE_GLYPHS];
    if (n == 0u) {
        return vec4<f32>(0.0);
    }
    if (n == 1u) {
        return tile_slots[first].fill;
    }
    let segment = ramp_segment(t, n);
    let index = first + u32(segment.x);
    return ramp_blend(tile_slots[index].fill, tile_slots[index + 1u].fill, segment.y);
}

/// Entry `row`'s premultiplied fill: its glyph's, or the colour bar's for
/// its colour value (`nan_color` when the value cannot be placed).
fn tile_fill(row: u32, glyph: TileGlyphSlot) -> vec4<f32> {
    if (!tile_flag(TILE_FLAG_COLOR)) {
        return glyph.fill;
    }
    let zv = tile_pair(tile_lanes[TILE_LANE_COLOR], row);
    let t = ramp_t(zv, tile_pair_at(TILE_LANE_Z_MIN), tile_pair_at(TILE_LANE_Z_MAX), tile_flag(TILE_FLAG_LOG_Z));
    if (t < 0.0) {
        return vec4<f32>(tile_f32(TILE_LANE_NAN), tile_f32(TILE_LANE_NAN + 1u), tile_f32(TILE_LANE_NAN + 2u), tile_f32(TILE_LANE_NAN + 3u));
    }
    let c = tile_ramp(t);
    return vec4<f32>(c.rgb * c.a, c.a);
}

/// What one instance draws: a background cell or an entry's glyph.
struct TileDraw {
    valid: bool,
    /// The glyph box in render pixels.
    rect: vec4<f32>,
    fill: vec4<f32>,
    outline: vec4<f32>,
    /// x = outline width px, y = marker shape id (a letter's first outline
    /// word), z = `TILE_KIND_*`, w = a letter's segment count.
    metrics: vec4<f32>,
};

fn tile_draw_invalid() -> TileDraw {
    return TileDraw(false, vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
}

/// Entry `row`'s glyph in its cell, sized by its size value.
fn tile_entry_draw(row: u32) -> TileDraw {
    if (row >= tile_entries()) {
        return tile_draw_invalid();
    }
    let index = tile_glyph(row);
    if (index == TILE_ABSENT) {
        return tile_draw_invalid();
    }
    let glyph = tile_slots[index];
    let cell = tile_box(tile_entry_slots(row), glyph.bounds);
    if (!cell.valid) {
        return tile_draw_invalid();
    }
    var rect = cell.rect;
    if (tile_flag(TILE_FLAG_SIZE)) {
        let fractions = tile_pair_at(TILE_LANE_SIZE_FRACTIONS);
        let scale = size_map_radius(
            tile_pair(tile_lanes[TILE_LANE_SIZE], row),
            tile_pair_at(TILE_LANE_SIZE_MIN),
            tile_pair_at(TILE_LANE_SIZE_MAX),
            fractions.x,
            fractions.y,
            tile_flag(TILE_FLAG_SIZE_AREA),
        );
        if (!(scale > 0.0)) {
            return tile_draw_invalid();
        }
        let centre = (rect.xy + rect.zw) * 0.5;
        let half = (rect.zw - rect.xy) * 0.5 * scale;
        rect = vec4<f32>(centre - half, centre + half);
    }
    if (glyph.params.w == TILE_KIND_LETTER) {
        // Every letter is as tall as the box, so a row's letters show and
        // hide together; it keeps its proportions unless that makes it
        // wider than the box, which narrows it. Centred. Too short a box
        // draws nothing.
        let size = rect.zw - rect.xy;
        let letter = vec2<f32>(min(size.y * max(glyph.unused.x, 0.0), size.x), size.y);
        if (!(letter.y >= tile_f32(TILE_LANE_LETTER_MIN)) || glyph.params.z <= 0.0) {
            return tile_draw_invalid();
        }
        let centre = (rect.xy + rect.zw) * 0.5;
        rect = vec4<f32>(centre - letter * 0.5, centre + letter * 0.5);
    }
    let fill = tile_fill(row, glyph);
    return TileDraw(true, rect, fill, glyph.outline, vec4<f32>(glyph.params.x, glyph.params.y, glyph.params.w, glyph.params.z));
}

/// The share of the pixel square at `px` (its low corner, render pixels, y
/// down) that a letter whose outline starts at lane word `first` with
/// `count` segments covers when its ink box is `rect`: the exact area
/// coverage of its flattened outline (§5.34), nonzero rule.
fn tile_letter_cover(px: vec2<f32>, rect: vec4<f32>, first: u32, count: u32) -> f32 {
    let origin = vec2<f32>(rect.x, rect.w);
    let span = vec2<f32>(rect.z - rect.x, rect.y - rect.w);
    var winding = 0.0;
    for (var k = 0u; k < count; k = k + 1u) {
        let w = first + k * 4u;
        let e = vec4<f32>(tile_f32(w), tile_f32(w + 1u), tile_f32(w + 2u), tile_f32(w + 3u));
        winding = winding + edge_cover(vec4<f32>(origin + e.xy * span, origin + e.zw * span), px);
    }
    return clamp(abs(winding), 0.0, 1.0);
}

/// Background cell `cell`, slots in row-major order over the grid.
fn tile_background_draw(cell: u32) -> TileDraw {
    let nx = max(tile_lanes[TILE_LANE_X_CELLS], 1u);
    let slots = vec2<u32>(cell % nx, cell / nx);
    let box = tile_box(slots, vec4<f32>(0.0, 0.0, 1.0, 1.0));
    if (!box.valid) {
        return tile_draw_invalid();
    }
    let w = TILE_LANE_BACKGROUND_COLOR;
    let fill = vec4<f32>(tile_f32(w), tile_f32(w + 1u), tile_f32(w + 2u), tile_f32(w + 3u));
    return TileDraw(true, box.rect, fill, vec4<f32>(0.0), vec4<f32>(0.0, TILE_BACKGROUND, TILE_KIND_RECT, 0.0));
}

/// The signed distance in render pixels from `p` to the glyph's contour,
/// and whether its inside is filled.
fn tile_distance(p: vec2<f32>, rect: vec4<f32>, metrics: vec4<f32>) -> vec2<f32> {
    let centre = (rect.xy + rect.zw) * 0.5;
    let half = (rect.zw - rect.xy) * 0.5;
    let q = p - centre;
    if (metrics.z == TILE_KIND_MARKER) {
        let shape = u32(metrics.y);
        let base = base_shape_id(shape);
        let filled = shape_is_filled(shape);
        // Marker shapes are defined y up; `p` is y down.
        let d = shape_distance(base, vec2<f32>(q.x, -q.y), min(half.x, half.y), filled);
        return vec2<f32>(d, select(0.0, 1.0, filled));
    }
    return vec2<f32>(sd_box(q, half), 1.0);
}

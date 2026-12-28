// Category bar input layer of the bar module (SHADER_COMMON.md §5.13): the
// bars of a `DataRenderType::CategoryBars` series, spliced into the module
// with `bar_columnar.wgsl`, whose override table (`resolve_bar_style`) and
// data pick helpers it reads.
//
// One instance is the bar of one category (a row of the series' columns).
// No vertex buffers: the column pool is bound whole as storage, the way the
// vector shader binds it, and the bar's rect is built here on every draw from
// the category position, the group layout, the direction, the value and, for
// a stack, the values of the earlier series of the group at the same row,
// read by their pool lanes from the series' lane table (`category_lanes`,
// sized by the group) in a loop over the members. Nothing per bar is stored
// anywhere else. The draw, the pick and the selection all build the rect
// through `category_bar`.
//
// The entry points are in `category_bars_entry.wgsl` (#752), so the vector export's bar emit
// (`bar_emit.wgsl`) assembles these functions without them.

/// The group a series' bars belong to and how they are laid out.
///
/// CPU twin: `data_render/bar.rs::CategoryBarParamsGpu`
/// (`#[repr(C)]`, 128 B).
struct CategoryBarParams {
    /// f32 lane base of this series' category position column.
    positions: u32,
    /// Bars of this series: one per category.
    count: u32,
    /// This series' place in its group.
    member: u32,
    /// Series in the group: the entries of `category_lanes`, any number.
    members: u32,
    /// `CATEGORY_BAR_MODE_*`.
    mode: u32,
    /// 1 when categories run along y.
    horizontal: u32,
    /// Render pixels between grouped bars.
    gap_px: f32,
    /// Fraction of a category slot the bars of the slot cover.
    group_width: f32,
    /// The series' corner radius in render pixels.
    corner_radius_px: f32,
    /// The series' emphasis brightness of a picked bar.
    emphasis: f32,
    /// Render pixels per logical pixel: the material's object unit.
    scale: f32,
    /// The series salt, which seeds the material grain per bar.
    seed: u32,
    /// Half a slot along the position axis in data units, as a `(hi, lo)`
    /// pair: `(0.5, 0)`, half a category, for category bars and boxes; half
    /// a range bar or box series' `slot_width` on a linear numeric axis;
    /// with `CATEGORY_FLAG_LOG_SLOT`, `(log2(10) * slot_decades / 2, 0)`
    /// on a logarithmic one (#900).
    slot_half: vec2<f32>,
    /// 1 on a polar chart: the bars are wedges of the angle axis along the
    /// radius, a rose (#133), built by `category_wedge`.
    wedge: u32,
    /// The series' slot across a category, of `slots` (#770): `member` in
    /// a grouped layer, 0 in a stack, or its place among the chart's layers
    /// with `BarGroups::across_layers`. Only the geometry reads it;
    /// `member` / `members` index the lane table and the stack.
    slot: u32,
    /// Slots across a category: `members` in a grouped layer, 1 in a stack,
    /// or the chart's with `BarGroups::across_layers`.
    slots: u32,
    /// f32 lane base of a genomic range bar series' segment column (#645,
    /// `range_place_genomic.wgsl`); 0 and unread elsewhere.
    genomic_segment: u32,
    /// Pool lane base of the category axis' shared inverse order table
    /// (#647, a `u32` index column): a bar at category position `c` is
    /// drawn in slot `table[c]`. `CATEGORY_NO_ORDER` for none.
    category_order: u32,
    /// `CATEGORY_STACK_*`: the order of a stack's bars in a category
    /// (#671).
    stack_order: u32,
    /// The series' fill pattern and its colour (#790, §5.37).
    pattern: vec4<f32>,
    pattern_color: vec4<f32>,
    /// The gap between grouped bars as a share of a bar's slot (#826),
    /// read when `flags` has `CATEGORY_FLAG_GAP_FRACTION`.
    gap_fraction: f32,
    /// `CATEGORY_FLAG_*` bits.
    flags: u32,
    /// The value the bars start from (#826), a `(hi, lo)` pair: 0 without
    /// `BarGroups::baseline`.
    baseline: vec2<f32>,
};

const CATEGORY_BAR_MODE_GROUPED: u32 = 0u;
const CATEGORY_BAR_MODE_STACKED: u32 = 1u;
const CATEGORY_BAR_MODE_PERCENT: u32 = 2u;
/// `CategoryBarParams::stack_order`: series order.
const CATEGORY_STACK_SERIES: u32 = 0u;
/// `CategoryBarParams::stack_order`: each category's bars by size, the
/// smallest magnitude nearest the zero line (#671).
const CATEGORY_STACK_ASCENDING: u32 = 1u;
const CATEGORY_BAR_MODE_SUPERIMPOSED: u32 = 3u;
/// `CategoryBarParams::flags`: the gap is `gap_fraction` of a bar's slot.
const CATEGORY_FLAG_GAP_FRACTION: u32 = 1u;
/// `CategoryBarParams::flags`: a logarithmic slot (#900), `slot_half.x`
/// half of it in log2 units.
const CATEGORY_FLAG_LOG_SLOT: u32 = 2u;

/// Whether the group's bars stack, sharing the edges between them.
fn category_stacks() -> bool {
    return category_params.mode == CATEGORY_BAR_MODE_STACKED
        || category_params.mode == CATEGORY_BAR_MODE_PERCENT;
}

/// The gap between the bars of a slot `span` wide (pixels, or an angle
/// for a wedge) holding `per_slot` bars: `gap_fraction` of a bar's slot
/// when the group gives one (#826), else `pixel_gap`.
fn category_gap(pixel_gap: f32, span: f32, per_slot: f32) -> f32 {
    if ((category_params.flags & CATEGORY_FLAG_GAP_FRACTION) != 0u) {
        return clamp(category_params.gap_fraction, 0.0, 1.0) * span / per_slot;
    }
    return max(pixel_gap, 0.0);
}
/// Vertices per bar: one quad.
const CATEGORY_BAR_VERTICES: u32 = 6u;
/// A stack's top that is not exposed shares its edge with the next bar.
const CATEGORY_EDGE_LEFT: u32 = 1u;
const CATEGORY_EDGE_RIGHT: u32 = 2u;
const CATEGORY_EDGE_TOP: u32 = 4u;
const CATEGORY_EDGE_BOTTOM: u32 = 8u;

@group(3) @binding(8) var<storage, read> category_pool: array<f32>;
@group(3) @binding(9) var<uniform> category_params: CategoryBarParams;
/// The series' lane table, sized by what it holds (SHADER_COMMON.md §5.13):
/// a category bar series' group value column lane bases in group order
/// (entry `k` member `k`'s), a box plot's record and outlier lanes (§5.15),
/// the value columns of a radar series' label group in member order (§5.17).
@group(3) @binding(10) var<storage, read> category_lanes: array<u32>;

/// The `(hi, lo)` pair of row `row` in the column at lane `base`.
fn category_pair(base: u32, row: u32) -> vec2<f32> {
    let lanes = bitcast<u32>(category_pool[column_header_word(base)]);
    let lane = column_value_word(base, lanes, row);
    return column_value(lanes, category_pool[lane], category_pool[lane + 1u]);
}

fn category_value(member: u32, row: u32) -> vec2<f32> {
    return category_pair(category_lanes[member], row);
}

/// `CategoryBarParams::category_order` of an axis without an order.
const CATEGORY_NO_ORDER: u32 = 0u;
/// A position that is not a category of the ordered axis.
const CATEGORY_NO_SLOT: u32 = 0xffffffffu;

/// The slot of the category at position `p` on an axis with a category
/// order (#647): entry `c` of the axis' inverse order table, a `u32` index
/// column of the pool shared by every series drawn on the order, when `p`
/// is the whole number `c` below its category count; `CATEGORY_NO_SLOT`
/// otherwise. `p` is an exact pair whose `hi` may round up to `2^32`,
/// which the wrapping sum with `lo` brings back.
fn category_order_slot(p: vec2<f32>) -> u32 {
    let order = category_params.category_order;
    if (p.x < 0.0 || p.x != floor(p.x) || p.y != floor(p.y) || p.x > 4294967296.0
        || p.x + p.y < 0.0) {
        return CATEGORY_NO_SLOT;
    }
    let c = select(u32(p.x), 0u, p.x >= 4294967296.0) + bitcast<u32>(i32(p.y));
    // The column header's value count: the axis' categories.
    let categories = bitcast<u32>(category_pool[column_header_word(order) + 2u]);
    if (c >= categories) {
        return CATEGORY_NO_SLOT;
    }
    return bitcast<u32>(category_pool[order + c]);
}

/// A `u32` as an exact `(hi, lo)` pair.
fn category_u32_pair(v: u32) -> vec2<f32> {
    let hi = f32(v);
    let base = select(u32(hi), 0u, hi >= 4294967296.0);
    return vec2<f32>(hi, f32(bitcast<i32>(v - base)));
}

fn category_finite(v: vec2<f32>) -> bool {
    return bar_finite(v.x) && bar_finite(v.y) && bar_finite(v.x + v.y);
}

/// The positive and the negative stack of row `row` over the group's
/// members before `end`, as `(hi, lo)` pairs that keep their low parts.
struct CategoryStack {
    positive: vec2<f32>,
    negative: vec2<f32>,
};

/// The stack arithmetic of a stacked group: positive values stack up from
/// zero and negative ones down, independently, and a missing (non-finite)
/// or zero cell is skipped. A bar starts on the stack of the members before
/// it (`category_bar`); the stacked fit sums every member
/// (`reduce_category_stacks`, #466).
fn category_stack(row: u32, end: u32) -> CategoryStack {
    var stack = CategoryStack(vec2<f32>(0.0), vec2<f32>(0.0));
    for (var k = 0u; k < end; k = k + 1u) {
        let x = category_value(k, row);
        if (!category_finite(x)) {
            continue;
        }
        let xv = x.x + x.y;
        if (xv < 0.0) {
            stack.negative = stack.negative + x;
        } else if (xv > 0.0) {
            stack.positive = stack.positive + x;
        }
    }
    return stack;
}

/// Whether member `k` of value `xk` stands below member `m` of value `xm`
/// (both of one sign) in a stack: earlier in series order, or, in an
/// ascending stack (#671), of a smaller magnitude, equal ones in series
/// order. A strict total order, so every bar of a category agrees on it.
fn category_below(xk: f32, k: u32, xm: f32, m: u32) -> bool {
    if (category_params.stack_order != CATEGORY_STACK_ASCENDING) {
        return k < m;
    }
    let a = abs(xk);
    let b = abs(xm);
    return a < b || (a == b && k < m);
}

/// The stack start of member `member` of value `v` in row `row` (the sum
/// of the same-signed values below it, `category_below`) and whether its
/// end is exposed (no same-signed value above it).
struct CategoryPlace {
    start: vec2<f32>,
    exposed: bool,
};

fn category_place(row: u32, member: u32, v: vec2<f32>) -> CategoryPlace {
    let xm = v.x + v.y;
    var place = CategoryPlace(vec2<f32>(0.0), true);
    for (var k = 0u; k < category_params.members; k = k + 1u) {
        if (k == member) {
            continue;
        }
        let x = category_value(k, row);
        if (!category_finite(x)) {
            continue;
        }
        let xv = x.x + x.y;
        if (xv == 0.0 || (xv < 0.0) != (xm < 0.0)) {
            continue;
        }
        if (category_below(xv, k, xm, member)) {
            place.start = place.start + x;
        } else {
            place.exposed = false;
        }
    }
    return place;
}

/// One bar as the draw, the pick and the selection see it, in chart-area
/// render pixels with y down.
struct CategoryBar {
    valid: bool,
    /// `(x0, y0, x1, y1)`.
    rect: vec4<f32>,
    /// Corner radii: top-left, top-right, bottom-right, bottom-left.
    radii: vec4<f32>,
    /// `CATEGORY_EDGE_*` bits of the edges this bar shares with its stack
    /// neighbours; the bar owns those edges' pixels on its own side only.
    edges: u32,
    /// The value end of the bar along the value axis, in chart-area render
    /// pixels: where its value label is placed from.
    end_px: f32,
    /// Whether the value end is not covered by a later bar of its stack.
    exposed: bool,
    /// A rose wedge (#133), zero for a rectangular bar: the ring's centre
    /// in chart-area render pixels, the wedge's outer radius in render
    /// pixels and its inner radius as a fraction of the outer. `rect` is
    /// then the wedge's bounding box and `end_px` its value end's radius.
    wedge: vec4<f32>,
    /// The wedge's start angle and span in the pixel frame (y down, the
    /// polar angle's sign flipped) and its inner and outer corner rounding
    /// as fractions of the outer radius.
    arc: vec4<f32>,
};

fn category_invalid() -> CategoryBar {
    return CategoryBar(false, vec4<f32>(0.0), vec4<f32>(0.0), 0u, 0.0, false, vec4<f32>(0.0), vec4<f32>(0.0));
}

// ───── Rose wedges (polar charts, #133) ─────
//
// On a polar chart the category axis is the angle (`bottom_x`, categorical)
// and the value axis the radius (`left_y`, linear): a bar is the wedge of
// its category's angular slot between the stack's start and end radii,
// built from the same group layout, stack arithmetic and lanes as the
// rectangular bar by `category_wedge`. Its footprint is the radial chart's
// sector (`radial_sector.wgsl`), built in registers from the wedge, so the
// rounded corners and the pick come from the one footprint the pie draws
// with. The pixel frame has y down, so a polar angle θ (counter-clockwise
// with y up) is the direction `(cos θ, −sin θ)`: the sector's angle −θ.

/// The radius in render pixels of value `v` on the radius axis: the axis
/// fraction between the inner ring and the ring, as `polar_ndc` places it.
fn category_radius_px(v: vec2<f32>) -> f32 {
    let t = transform;
    // A polar radius: polar charts have no breaks.
    let ty = axis_pair_to_t(v, t.data_min.y, t.data_max.y, t.data_min_lo.y, t.data_max_lo.y, t.scale_log.y, 0.0, t.data_to_panel_scale.y, t.data_to_panel_offset.y, no_cuts());
    let rt = (ty - t.data_to_panel_offset.y) / t.data_to_panel_scale.y;
    return mix(t.polar_angle.w, 1.0, max(rt, 0.0)) * t.polar_extent.w;
}

/// The bounding box of the annular sector between `r_inner` and `r_outer`
/// from `start` (in `[0, 2π)`) over `span` (pixel-frame angles),
/// `(x0, y0, x1, y1)`: its four corners and the axis extremes of the outer
/// arc inside the span.
fn category_wedge_bounds(centre: vec2<f32>, r_inner: f32, r_outer: f32, start: f32, span: f32) -> vec4<f32> {
    var lo = vec2<f32>(3.4e38);
    var hi = vec2<f32>(-3.4e38);
    for (var k = 0u; k < 4u; k = k + 1u) {
        let a = select(start, start + span, (k & 1u) != 0u);
        let r = select(r_inner, r_outer, k >= 2u);
        let q = centre + vec2<f32>(cos(a), sin(a)) * r;
        lo = min(lo, q);
        hi = max(hi, q);
    }
    // `start` is in [0, 2π): the axis extremes up to 4π cover the span.
    for (var k = 0; k <= 8; k = k + 1) {
        let a = f32(k) * TAU * 0.25;
        if (a >= start && a <= start + span) {
            let q = centre + vec2<f32>(cos(a), sin(a)) * r_outer;
            lo = min(lo, q);
            hi = max(hi, q);
        }
    }
    return vec4<f32>(lo, hi);
}

/// The wedge of a category's bar: the stack's `start` and `end` values as
/// radii, the category's slot as the angles, the group's wedges side by
/// side `gap_px` (at the ring) apart inside the centred `group_width` share
/// of the slot. A slot too narrow for the group, or a wedge of no depth,
/// draws nothing.
fn category_wedge(resolved: ResolvedBarStyle, position: vec2<f32>, start: vec2<f32>, end: vec2<f32>, exposed: bool) -> CategoryBar {
    let p = transform.polar_angle;
    let ring = transform.polar_extent.w;
    if (!(ring > 0.0)) {
        return category_invalid();
    }
    let low = category_slot_edge(position, -1.0);
    let high = category_slot_edge(position, 1.0);
    // The slot's angles, from the edge the axis arrives from: grouped
    // wedges follow the categories' own order around the circle.
    let a_low = p.y + p.z * (low.x + low.y);
    let a_high = p.y + p.z * (high.x + high.y);
    let dir = sign(a_high - a_low);
    let slot_span = abs(a_high - a_low);
    let r_start = category_radius_px(start);
    let r_end = category_radius_px(end);
    if (!bar_finite(r_start) || !bar_finite(r_end) || !bar_finite(slot_span)) {
        return category_invalid();
    }
    let per_slot = f32(category_params.slots);
    let span = slot_span * clamp(resolved.width_ratio, 0.0, 1.0);
    let gap = category_gap(resolved.gap_px / ring, span, per_slot);
    let thickness = (span - gap * (per_slot - 1.0)) / per_slot;
    let r_outer = max(r_start, r_end);
    let r_inner = min(r_start, r_end);
    if (!(thickness > 0.0) || !(r_outer > r_inner) || !(r_outer > 0.0)) {
        return category_invalid();
    }
    let first = a_low + dir * ((slot_span - span) * 0.5
        + f32(category_params.slot) * (thickness + gap));
    // The wedge's ends along the angle axis in data units, for the
    // half-open test of `category_wedge_coverage`: the slot's edges are the
    // category's position less and plus half a slot, one addition each, so
    // one category's high edge and the next one's low edge are the same
    // bits under any compiler. Angles are not compared: an angle from those
    // edges goes through a multiply and an add that a compiler may
    // reassociate (Metal's fast math), and the two neighbours' angles of
    // one edge then differ (#666). A grouped wedge's ends inside the slot
    // are its share of the slot, one expression for both, the next wedge's
    // start less the gap (exact when there is none).
    let low_d = low.x + low.y;
    let high_d = high.x + high.y;
    var shares = vec2<f32>(0.0);
    for (var j = 0u; j < 2u; j = j + 1u) {
        let along = (slot_span - span) * 0.5 + f32(category_params.slot + j) * (thickness + gap) - f32(j) * gap;
        shares = select(shares, vec2<f32>(low_d + along / slot_span * (high_d - low_d)), vec2<bool>(j == 0u, j == 1u));
    }
    let full_slot = span >= slot_span;
    let from_d = select(shares.x, low_d, full_slot && category_params.slot == 0u);
    let to_d = select(shares.y, high_d, full_slot && category_params.slot + 1u >= category_params.slots);
    let ends = vec2<f32>(min(from_d, to_d), max(from_d, to_d));
    let centre = category_px((transform.data_to_panel_offset + transform.data_to_panel_scale * 0.5) * 2.0 - 1.0);
    // The pixel frame has y down: the polar arc [θ, θ + thickness] is the
    // sector arc from −(θ + thickness), brought into [0, 2π).
    let raw_start = -(min(first, first + dir * thickness) + thickness);
    let arc_start = raw_start - floor(raw_start / TAU) * TAU;
    let rect = category_wedge_bounds(centre, r_inner, r_outer, arc_start, thickness);
    // Only the exposed end is rounded: the outer arc of a wedge growing
    // outward, the inner arc of one growing inward; the sector's rounding
    // is a fraction of its radius.
    let outward = r_end >= r_start;
    let r = min(min(max(resolved.finish.x, 0.0), (r_outer - r_inner) * 0.5), thickness * r_outer * 0.5) / r_outer;
    var rounding = vec2<f32>(0.0);
    if (exposed) {
        rounding = select(vec2<f32>(r, 0.0), vec2<f32>(0.0, r), outward);
    }
    // A stack's shared arcs have one pixel owner, as a stack's shared edges
    // do: the inner arc is the bar's bottom, the outer its top.
    var edges = 0u;
    if (category_stacks()) {
        let start_edge = select(CATEGORY_EDGE_TOP, CATEGORY_EDGE_BOTTOM, outward);
        let end_edge = select(CATEGORY_EDGE_BOTTOM, CATEGORY_EDGE_TOP, outward);
        if (start.x + start.y != 0.0) {
            edges = edges | start_edge;
        }
        if (!exposed) {
            edges = edges | end_edge;
        }
    }
    return CategoryBar(
        true,
        rect,
        vec4<f32>(ends, 0.0, 0.0),
        edges,
        r_end,
        exposed,
        vec4<f32>(centre, r_outer, r_inner / r_outer),
        vec4<f32>(arc_start, thickness, rounding.x, rounding.y),
    );
}

/// The radial chart's sector of a wedge, in registers: the footprint's
/// inputs only (no colour, material, lift or light).
fn category_wedge_sector(bar: CategoryBar) -> Sector {
    return Sector(
        bar.wedge,
        vec4<f32>(bar.arc.x, bar.arc.y, 0.0, 0.0),
        vec4<f32>(0.0),
        Material(vec4<f32>(0.0), vec4<f32>(0.0)),
        vec4<f32>(0.0),
        vec4<f32>(bar.arc.z, bar.arc.w, 0.0, 0.0),
        vec4<f32>(0.0),
        vec4<f32>(0.0),
        vec4<f32>(0.0),
        vec4<f32>(0.0),
        vec4<f32>(0.0),
        vec4<f32>(0.0),
    );
}

/// The signed distance from `p` to the wedge, in pixels: the sector's
/// footprint in its own radius units, scaled back.
fn category_wedge_distance(p: vec2<f32>, bar: CategoryBar) -> f32 {
    return footprint((p - bar.wedge.xy) / bar.wedge.z, category_wedge_sector(bar)) * bar.wedge.z;
}

/// NDC to chart-area render pixels, y down.
fn category_px(ndc: vec2<f32>) -> vec2<f32> {
    return category_frame_px(ndc, transform.pixel_to_ndc);
}

/// The position half a slot below (`side` -1) or above (`side` 1)
/// `position`, both `(hi, lo)` pairs: the slot's edge along the position
/// axis. A logarithmic slot (#900) scales the position by
/// `2^(side * slot_half.x)` instead, so every slot is equally wide on a
/// logarithmic axis.
fn category_slot_edge(position: vec2<f32>, side: f32) -> vec2<f32> {
    if ((category_params.flags & CATEGORY_FLAG_LOG_SLOT) != 0u) {
        return position * exp2(side * category_params.slot_half.x);
    }
    return vec2<f32>(position.x + side * category_params.slot_half.x, position.y + side * category_params.slot_half.y);
}

/// Row `row`'s category position: the position column's value, or on an
/// axis with a category order its category's slot (#647). `ok` is false
/// for a non-finite position and for one that is not a category of the
/// ordered axis, which draw nothing.
struct CategoryPosition {
    ok: bool,
    pair: vec2<f32>,
};

fn category_position(row: u32) -> CategoryPosition {
    let position = category_pair(category_params.positions, row);
    if (!category_finite(position)) {
        return CategoryPosition(false, position);
    }
    if (category_params.category_order != CATEGORY_NO_ORDER) {
        let slot = category_order_slot(position);
        if (slot == CATEGORY_NO_SLOT) {
            return CategoryPosition(false, position);
        }
        return CategoryPosition(true, category_u32_pair(slot));
    }
    return CategoryPosition(true, position);
}

/// Where this series' bar sits across a category slot whose edges are at
/// `slot_a` and `slot_b` (render pixels along the category axis): the
/// group covers the slot's centred `width_ratio`, its bars side by side in
/// slot order, `category_gap` apart. `category_member`'s
/// `(valid, first edge, thickness, slot centre)`. The bar's rect and its
/// error bar's middle (`bar_errors.wgsl`, #902) both stand here.
fn category_bar_member(slot_a: f32, slot_b: f32, resolved: ResolvedBarStyle) -> vec4<f32> {
    let span = abs(slot_b - slot_a) * clamp(resolved.width_ratio, 0.0, 1.0);
    let gap = category_gap(resolved.gap_px, span, f32(category_params.slots));
    return category_member(slot_a, slot_b, category_params.slots, category_params.slot, resolved.width_ratio, gap);
}

/// The base style of the series' bars: the `Style` lanes (fill, outline
/// width and colour, material) and the layout lanes of the params (corner
/// radius and emphasis in `finish`), before the bar's overrides.
fn category_base_style() -> ResolvedBarStyle {
    return ResolvedBarStyle(
        style.color_premul,
        style.dash[0],
        max(style.line_width_px, 0.0),
        category_params.gap_px,
        category_params.group_width,
        style.dash[1],
        vec4<f32>(category_params.corner_radius_px, category_params.emphasis, 0.0, 0.0),
        category_params.pattern,
        category_params.pattern_color,
    );
}

/// The base style without the `Style` lanes, for the pick (which binds no
/// `Style`): only the geometry a bar's outline and fill never change.
fn category_geometry_style() -> ResolvedBarStyle {
    return ResolvedBarStyle(
        vec4<f32>(0.0),
        vec4<f32>(0.0),
        0.0,
        category_params.gap_px,
        category_params.group_width,
        vec4<f32>(0.0),
        vec4<f32>(category_params.corner_radius_px, category_params.emphasis, 0.0, 0.0),
        vec4<f32>(0.0),
        vec4<f32>(0.0),
    );
}

/// The bar of row `row` of this series: its rect from the category position,
/// the group layout and the stack, its exposed corners rounded by the
/// resolved corner radius. A missing or zero value, a percent stack without
/// a positive total, or a slot too narrow for the group draws no bar.
fn category_bar(row: u32, resolved: ResolvedBarStyle) -> CategoryBar {
    let tf = transform;
    if (row >= category_params.count) {
        return category_invalid();
    }
    let member = category_params.member;
    let v = category_value(member, row);
    let placed = category_position(row);
    if (!category_finite(v) || !placed.ok) {
        return category_invalid();
    }
    let position = placed.pair;
    let value = v.x + v.y;
    let mode = category_params.mode;
    // The bars start from the group's baseline (#826), 0 without one.
    let base = category_params.baseline;
    let stacked = category_stacks();
    // A stack skips a zero share; a bar ends where it starts at its
    // baseline value.
    if (select(value - (base.x + base.y), value, stacked) == 0.0) {
        return category_invalid();
    }
    var start = base;
    var end = v;
    var exposed = true;
    if (mode == CATEGORY_BAR_MODE_PERCENT) {
        // Shares of the category total, normalized by the largest value
        // first so the total stays finite.
        var largest = 0.0;
        for (var k = 0u; k < category_params.members; k = k + 1u) {
            let x = category_value(k, row);
            if (category_finite(x)) {
                largest = max(largest, x.x + x.y);
            }
        }
        var total = 0.0;
        for (var k = 0u; k < category_params.members; k = k + 1u) {
            let x = category_value(k, row);
            if (category_finite(x) && largest > 0.0) {
                total = total + (x.x + x.y) / largest;
            }
        }
        if (!(largest > 0.0) || !(total > 0.0) || value < 0.0) {
            return category_invalid();
        }
        var below = 0.0;
        for (var k = 0u; k < category_params.members; k = k + 1u) {
            let x = category_value(k, row);
            if (k == member || !category_finite(x) || !(x.x + x.y > 0.0)) {
                continue;
            }
            if (category_below(x.x + x.y, k, value, member)) {
                below = below + (x.x + x.y) / largest / total * 100.0;
            } else {
                exposed = false;
            }
        }
        start = vec2<f32>(below, 0.0);
        // The top of a stack is exactly the whole: rounding never leaves it
        // short of 100.
        end = vec2<f32>(select(below + value / largest / total * 100.0, 100.0, exposed), 0.0);
    } else if (mode == CATEGORY_BAR_MODE_STACKED) {
        // Positive and negative values stack away from zero independently
        // (`category_place`, the members' order of `category_below`); a
        // bar above it of the same sign covers the end.
        let place = category_place(row, member, v);
        exposed = place.exposed;
        start = base + place.start;
        end = start + v;
    }

    if (category_params.wedge != 0u) {
        return category_wedge(resolved, position, start, end, exposed);
    }
    let horizontal = category_params.horizontal != 0u;
    // The value axis: from the stack start to its end.
    let low = category_slot_edge(position, -1.0);
    let high = category_slot_edge(position, 1.0);
    // The bar's two ends along the value axis (`start` and `end` at the
    // category) and the slot's two edges across it (`low` and `high` at
    // `start`), through one inlined projection for all four and either
    // orientation (#363): a software GPU compiler pays for every copy of
    // `data_to_ndc`, and each pick of bars, value labels or a range reads
    // this.
    var px4 = vec4<f32>(0.0);
    for (var k = 0u; k < 4u; k = k + 1u) {
        let along = k < 2u;
        let value = select(start, end, k == 1u);
        let cross = select(select(high, low, k == 2u), position, along);
        let px = category_px(data_to_ndc(tf, select(cross, value, horizontal), select(value, cross, horizontal)));
        let coordinate = select(select(px.x, px.y, horizontal), select(px.y, px.x, horizontal), along);
        px4 = select(px4, vec4<f32>(coordinate), vec4<bool>(k == 0u, k == 1u, k == 2u, k == 3u));
    }
    let a = px4.x;
    let b = px4.y;
    let slot_a = px4.z;
    let slot_b = px4.w;
    // The category slot along the other axis: the group covers its centred
    // `group_width`, grouped bars side by side `gap_px` apart in series
    // order from the slot's left (or top) edge.
    let m = category_bar_member(slot_a, slot_b, resolved);
    let thickness = m.z;
    if (m.x < 0.5 || !bar_finite(a) || !bar_finite(b)) {
        return category_invalid();
    }
    let across = m.y;
    var rect: vec4<f32>;
    if (horizontal) {
        rect = vec4<f32>(min(a, b), across, max(a, b), across + thickness);
    } else {
        rect = vec4<f32>(across, min(a, b), across + thickness, max(a, b));
    }
    let extent = select(rect.w - rect.y, rect.z - rect.x, horizontal);
    if (!(extent > 0.0)) {
        return category_invalid();
    }

    // Only the exposed end is rounded, on its own side of the baseline.
    let r = min(min(max(resolved.finish.x, 0.0), thickness * 0.5), extent * 0.5);
    var radii = vec4<f32>(0.0);
    let positive_value = (end.x - start.x) + (end.y - start.y) >= 0.0;
    if (exposed) {
        if (horizontal) {
            radii = select(vec4<f32>(r, 0.0, 0.0, r), vec4<f32>(0.0, r, r, 0.0), positive_value);
        } else {
            radii = select(vec4<f32>(0.0, 0.0, r, r), vec4<f32>(r, r, 0.0, 0.0), positive_value);
        }
    }
    // A shared stack edge has one pixel owner: blending two partial
    // coverages there would let the background through the seam.
    var edges = 0u;
    if (stacked) {
        var start_edge = CATEGORY_EDGE_BOTTOM;
        var end_edge = CATEGORY_EDGE_TOP;
        if (horizontal) {
            start_edge = select(CATEGORY_EDGE_RIGHT, CATEGORY_EDGE_LEFT, positive_value);
            end_edge = select(CATEGORY_EDGE_LEFT, CATEGORY_EDGE_RIGHT, positive_value);
        } else {
            start_edge = select(CATEGORY_EDGE_TOP, CATEGORY_EDGE_BOTTOM, positive_value);
            end_edge = select(CATEGORY_EDGE_BOTTOM, CATEGORY_EDGE_TOP, positive_value);
        }
        if (any(start != base)) {
            edges = edges | start_edge;
        }
        if (!exposed) {
            edges = edges | end_edge;
        }
    }
    return CategoryBar(true, rect, radii, edges, b, exposed, vec4<f32>(0.0), vec4<f32>(0.0));
}

/// The signed distance from `p` to the rounded rect of `bar`, in pixels:
/// `bounded_shading.wgsl`'s `sdf` of the bar's shape; a rose wedge's is
/// the sector footprint's.
fn category_bar_distance(p: vec2<f32>, bar: CategoryBar) -> f32 {
    if (bar.wedge.z > 0.0) {
        return category_wedge_distance(p, bar);
    }
    let shape = Bar(
        bar.rect,
        bar.radii,
        vec4<f32>(0.0),
        Material(vec4<f32>(0.0), vec4<f32>(0.0)),
        vec4<f32>(0.0),
        vec4<f32>(0.0),
        vec4<f32>(0.0),
    );
    return sdf(p, shape);
}

/// Whether `p` is outside a shared edge `bar` does not own; a wedge's
/// shared edges are its inner (bottom) and outer (top) arcs.
fn category_bar_unowned(p: vec2<f32>, bar: CategoryBar) -> bool {
    if (bar.wedge.z > 0.0) {
        let r = length(p - bar.wedge.xy);
        return ((bar.edges & CATEGORY_EDGE_BOTTOM) != 0u && r < bar.wedge.z * bar.wedge.w)
            || ((bar.edges & CATEGORY_EDGE_TOP) != 0u && r >= bar.wedge.z);
    }
    return ((bar.edges & CATEGORY_EDGE_LEFT) != 0u && p.x < bar.rect.x)
        || ((bar.edges & CATEGORY_EDGE_RIGHT) != 0u && p.x >= bar.rect.z)
        || ((bar.edges & CATEGORY_EDGE_TOP) != 0u && p.y < bar.rect.y)
        || ((bar.edges & CATEGORY_EDGE_BOTTOM) != 0u && p.y >= bar.rect.w);
}

/// A subpixel sample kept on its own side of the shared edges; on a wedge,
/// between its shared arcs along its ray.
fn category_bar_sample(p: vec2<f32>, bar: CategoryBar) -> vec2<f32> {
    if (bar.wedge.z > 0.0) {
        let d = p - bar.wedge.xy;
        let r = length(d);
        if (!(r > 0.0)) {
            return p;
        }
        var rc = r;
        if ((bar.edges & CATEGORY_EDGE_BOTTOM) != 0u) {
            rc = max(rc, bar.wedge.z * bar.wedge.w);
        }
        if ((bar.edges & CATEGORY_EDGE_TOP) != 0u) {
            rc = min(rc, bar.wedge.z);
        }
        return bar.wedge.xy + d * (rc / r);
    }
    var s = p;
    if ((bar.edges & CATEGORY_EDGE_LEFT) != 0u) { s.x = max(s.x, bar.rect.x); }
    if ((bar.edges & CATEGORY_EDGE_RIGHT) != 0u) { s.x = min(s.x, bar.rect.z); }
    if ((bar.edges & CATEGORY_EDGE_TOP) != 0u) { s.y = max(s.y, bar.rect.y); }
    if ((bar.edges & CATEGORY_EDGE_BOTTOM) != 0u) { s.y = min(s.y, bar.rect.w); }
    return s;
}

// ───── Draw ─────

struct CategoryVsOut {
    @builtin(position) pos: vec4<f32>,
    /// The vertex in chart-area render pixels, y down.
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) rect: vec4<f32>,
    @location(2) @interpolate(flat) radii: vec4<f32>,
    @location(3) @interpolate(flat) fill: vec4<f32>,
    @location(4) @interpolate(flat) outline_color: vec4<f32>,
    @location(5) @interpolate(flat) material: vec4<f32>,
    /// x = outline width, y = emphasis, z = grain seed, w = shared edges.
    @location(6) @interpolate(flat) metrics: vec4<f32>,
    /// A rose wedge's centre, radii and arc (`CategoryBar.wedge`, `.arc`).
    @location(7) @interpolate(flat) wedge: vec4<f32>,
    @location(8) @interpolate(flat) arc: vec4<f32>,
    /// The bar's fill pattern and its colour (#790, §5.37).
    @location(9) @interpolate(flat) pattern: vec4<f32>,
    @location(10) @interpolate(flat) pattern_color: vec4<f32>,
};

/// One corner of the bar's quad, one pixel past the rect so the edge's
/// analytic coverage has room; a bar that draws nothing collapses.
fn category_vertex(vi: u32, row: u32, resolved: ResolvedBarStyle) -> CategoryVsOut {
    var out: CategoryVsOut;
    let bar = category_bar(row, resolved);
    out.pos = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    out.local = vec2<f32>(0.0);
    out.rect = bar.rect;
    out.radii = bar.radii;
    out.wedge = bar.wedge;
    out.arc = bar.arc;
    out.fill = resolved.fill_color_premul;
    out.outline_color = resolved.border_color_premul;
    out.material = resolved.material;
    out.pattern = resolved.pattern;
    out.pattern_color = resolved.pattern_color;
    let seed = (category_params.seed ^ (row * 2654435761u)) % 4096u;
    out.metrics = vec4<f32>(resolved.border_width_px, resolved.finish.y, f32(seed), f32(bar.edges));
    if (!bar.valid) {
        return out;
    }
    var corner_map = array<u32, 6>(0u, 1u, 2u, 2u, 1u, 3u);
    let corner = corner_map[vi % 6u];
    let lo = bar.rect.xy - vec2<f32>(1.0);
    let hi = bar.rect.zw + vec2<f32>(1.0);
    let p = vec2<f32>(select(lo.x, hi.x, (corner & 1u) != 0u), select(lo.y, hi.y, corner >= 2u));
    out.local = p;
    out.pos = vec4<f32>(p.x * transform.pixel_to_ndc.x - 1.0, 1.0 - p.y * transform.pixel_to_ndc.y, 0.0, 1.0);
    return out;
}

/// The flat body `bounded_shading.wgsl`'s `sdf` and `bar_surface` read
/// (SHADER_COMMON.md §5.9 bars): each module that splices that fragment
/// declares it. Here it lives in registers only: `rect` and `radii` the
/// bar's, `color` the straight fill, `material` §5.9, `outline` (flag,
/// width, 1 when horizontal, 0), `effects` (0, render pixels per logical
/// pixel, shared edges, 0); `outline_color` is not read by the shading.
struct Bar {
    rect: vec4<f32>,
    radii: vec4<f32>,
    color: vec4<f32>,
    material: Material,
    outline: vec4<f32>,
    outline_color: vec4<f32>,
    effects: vec4<f32>,
};

/// The bar from the fragment's flat inputs.
fn category_fragment_bar(in: CategoryVsOut) -> CategoryBar {
    return CategoryBar(true, in.rect, in.radii, u32(in.metrics.w), 0.0, true, in.wedge, in.arc);
}

/// `a` brought into [0, 2π).
fn category_turn(a: f32) -> f32 {
    return a - floor(a / TAU) * TAU;
}

/// Four subpixel samples of a rose wedge: `(coverage, outline coverage)`.
/// Along the angle a sample is inside by a half-open test against the
/// wedge's ends in data units (`bar.radii.xy`, `[start, end)`, set by
/// `category_wedge`), so wedges that meet claim each sample once, however
/// narrow: the sector's edge lines, built from sines and cosines of each
/// wedge's own angles, disagree where two wedges meet by the sine's error,
/// which DX12 allows up to 0.0008 and WARP reaches (#666). The sample's
/// angle goes back to the angle axis's data units in one expression every
/// wedge evaluates alike, brought into the turn that starts at the axis
/// minimum. Across, the sector's radii decide as the footprint does;
/// rounded corners wider than half a pixel and the outline band take the
/// sector's distance. The samples are placed from the pixel's exact
/// centre, not from the interpolated `p`, which each wedge's quad
/// interpolates a little differently.
fn category_wedge_coverage(p: vec2<f32>, bar: CategoryBar, band: f32) -> vec2<f32> {
    let pixel = floor(p) + 0.5;
    let centre = bar.wedge.xy;
    let r_outer = bar.wedge.z;
    let rounded = max(bar.arc.z, bar.arc.w) * r_outer >= 0.5;
    let angle = transform.polar_angle;
    let period = TAU / abs(angle.z);
    let first = transform.data_min.x + transform.data_min_lo.x;
    var coverage = 0.0;
    var outline = 0.0;
    for (var y = 0u; y < 2u; y = y + 1u) {
        for (var x = 0u; x < 2u; x = x + 1u) {
            let sample = category_bar_sample(pixel + (vec2<f32>(f32(x), f32(y)) + 0.5) * 0.5 - 0.5, bar);
            let q = sample - centre;
            let r = length(q / r_outer);
            let d = category_wedge_distance(sample, bar);
            // The pixel frame has y down: the polar angle is the negated
            // screen angle.
            let v = (-atan2(q.y, q.x) - angle.y) / angle.z;
            let turned = v - floor((v - first) / period) * period;
            // A wedge across the turn's start (an angle range that does
            // not begin on a slot edge) holds its samples a turn on.
            let next = turned + period;
            let along = (turned >= bar.radii.x && turned < bar.radii.y)
                || (next >= bar.radii.x && next < bar.radii.y);
            let radial = r <= 1.0 && (bar.wedge.w <= 0.0 || r >= bar.wedge.w);
            let inside = along && radial && (!rounded || d <= 0.0);
            coverage = coverage + select(0.0, 0.25, inside);
            outline = outline + select(0.0, 0.25, inside && d >= -band && band > 0.0);
        }
    }
    return vec2<f32>(coverage, outline);
}

/// Four subpixel samples of the rounded rect: `(coverage, outline coverage)`.
fn category_coverage(p: vec2<f32>, bar: CategoryBar, band: f32) -> vec2<f32> {
    if (bar.wedge.z > 0.0) {
        return category_wedge_coverage(p, bar, band);
    }
    var coverage = 0.0;
    var outline = 0.0;
    for (var y = 0u; y < 2u; y = y + 1u) {
        for (var x = 0u; x < 2u; x = x + 1u) {
            let sample = category_bar_sample(p + (vec2<f32>(f32(x), f32(y)) + 0.5) * 0.5 - 0.5, bar);
            let d = category_bar_distance(sample, bar);
            coverage = coverage + select(0.0, 0.25, d <= 0.0);
            outline = outline + select(0.0, 0.25, d <= 0.0 && d >= -band && band > 0.0);
        }
    }
    return vec2<f32>(coverage, outline);
}

/// A bar body's premultiplied colour from its lit `surface`, the fill's
/// alpha, the premultiplied `outline` and the `(body, outline)` coverage of
/// `category_coverage`: each covered sample is the fill at its alpha, and
/// a sample of the outline band has the outline over that fill, so a
/// translucent fill (#823) shows no darker ring where its own outline
/// overlaps it. An opaque fill gives the former mix of surface and outline.
fn category_body_color(surface: vec3<f32>, fill_alpha: f32, outline: vec4<f32>, cover: vec2<f32>) -> vec4<f32> {
    let fill = vec4<f32>(surface * fill_alpha, fill_alpha);
    let ring = outline + fill * (1.0 - outline.a);
    return fill * (cover.x - cover.y) + ring * cover.y;
}

/// `RadialStyle`'s default roughness, which a bar is shaded with
/// (`style.rs::FLAT_BODY_ROUGHNESS`).
const CATEGORY_BAR_ROUGHNESS: f32 = 0.35;

// ───── Selection ─────
//
// The picked highlight of one bar: an inside ring in the selection's colour
// (`style.color_premul`) and width (`style.line_width_px`), over the bar's
// own emphasis brightness added to what is drawn under it. The bar is the
// instance the caller draws; its overrides resolve by its row like the draw.
//
// The entries are in `category_bars_entry.wgsl` (#752).

// ───── Exact data pick (compute entry) ─────
//
// The bar under the cursor: the nearest bar within the pick distance by the
// rounded rect's distance, from the same `category_bar` the draw builds.
// Answers as a histogram bin whose index is the row.

fn category_pick_bar(row: u32) -> DataPickCandidate {
    let resolved = resolve_bar_style(category_geometry_style(), row);
    let bar = category_bar(row, resolved);
    if (!bar.valid) {
        return data_pick_invalid();
    }
    let cursor = category_px(data_pick_query.cursor_ndc_t.xy);
    let distance_px = max(category_bar_distance(cursor, bar), 0.0);
    if (!data_pick_finite(distance_px)
        || !data_pick_finite(data_pick_query.limits.x)
        || distance_px > max(data_pick_query.limits.x, 0.0)) {
        return data_pick_invalid();
    }
    return DataPickCandidate(
        1u,
        data_pick_query.data.y,
        DATA_PICK_KIND_HISTOGRAM_BIN,
        row,
        0u,
        0u,
        distance_px,
        row,
    );
}

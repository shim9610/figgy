// Bar error bars (#902, SHADER_COMMON.md §5.40): the error bar of a
// category bar or a range bar, at the middle of its bar, in the error bar
// style. Spliced into the bar module (with `bar_errors_entry.wgsl`) and the
// bar emit (§5.30) after `range_place.wgsl`.
//
// Nothing here restates a bar's place: the bar's category position and
// value come from the series' columns as the bar reads them
// (`category_position`, `box_value`, `range_place`), its middle across the
// slot from the same slot rule its rect is built with
// (`category_bar_member` for a category bar, `box_slot` for a range bar),
// and the quads are `errorbar_segment`'s, moved across by the offset of the
// bar's middle from the category centre in pixels, as a box plot's whiskers
// are (`box_stroke`). A cap whose error is 0 is not drawn
// (`errorbar_cap_open`).
//
// The series' error record is the last `BAR_ERROR_RECORD` words of its lane
// table (`category_lanes`): the pool lane bases of the lower and the upper
// error column (the same column twice for a symmetric error), the stem
// width, the cap half length and the cap stroke width in render pixels
// (f32 bits), and the premultiplied colour (four f32 bits). The draw, the
// pick and the emit read it there; a series without error bars binds no
// entry that reads it.

/// Words of a series' error record.
const BAR_ERROR_RECORD: u32 = 9u;
/// Quads of one error bar: the stem, the cap at the lower bound and the
/// cap at the upper bound.
const BAR_ERROR_QUADS: u32 = 3u;
/// Vertices per error bar. Must match `bar.rs`'s `BAR_ERROR_VERTICES`.
const BAR_ERROR_VERTICES: u32 = 18u;

/// Lane table index of the series' error record.
fn bar_error_base() -> u32 {
    return arrayLength(&category_lanes) - BAR_ERROR_RECORD;
}

fn bar_error_word(k: u32) -> f32 {
    return bitcast<f32>(category_lanes[bar_error_base() + k]);
}

/// The record's stem width, cap half length and cap stroke width.
fn bar_error_stroke() -> ErrorBarStroke {
    return errorbar_stroke(bar_error_word(2u), bar_error_word(3u), bar_error_word(4u));
}

/// The record's premultiplied colour.
fn bar_error_color() -> vec4<f32> {
    return vec4<f32>(bar_error_word(5u), bar_error_word(6u), bar_error_word(7u), bar_error_word(8u));
}

/// Where a bar's error bar stands: its category position and its value
/// (`(hi, lo)` pairs on the drawn axes), and the offset of its bar's middle
/// from the category centre in render pixels along the category axis.
struct BarErrorAnchor {
    valid: bool,
    position: vec2<f32>,
    value: vec2<f32>,
    offset: f32,
};

fn bar_error_none() -> BarErrorAnchor {
    return BarErrorAnchor(false, vec2<f32>(0.0), vec2<f32>(0.0), 0.0);
}

/// Category bar `row`'s anchor: its value at the middle of its bar's slot.
/// A bar at its baseline, which draws no rect, keeps its error bar; a
/// non-finite position or value, or a slot too narrow for the group, has
/// none.
fn category_error_anchor(row: u32, resolved: ResolvedBarStyle) -> BarErrorAnchor {
    if (row >= category_params.count) {
        return bar_error_none();
    }
    let v = category_value(category_params.member, row);
    let placed = category_position(row);
    if (!category_finite(v) || !placed.ok) {
        return bar_error_none();
    }
    // The slot's edges along the category axis, one projection inlined for
    // both (#363).
    let tf = transform;
    let horizontal = category_params.horizontal != 0u;
    var slot = vec2<f32>(0.0);
    for (var k = 0u; k < 2u; k = k + 1u) {
        let edge = category_slot_edge(placed.pair, select(-1.0, 1.0, k == 1u));
        let px = category_px(data_to_ndc(tf, select(edge, v, horizontal), select(v, edge, horizontal)));
        slot = select(slot, vec2<f32>(select(px.x, px.y, horizontal)), vec2<bool>(k == 0u, k == 1u));
    }
    let m = category_bar_member(slot.x, slot.y, resolved);
    if (m.x < 0.5) {
        return bar_error_none();
    }
    return BarErrorAnchor(true, placed.pair, v, m.y + m.z * 0.5 - m.w);
}

/// Range bar `row`'s anchor: its end at the middle of its bar's slot
/// (`box_slot`, as `range_bar` places the bar).
fn range_error_anchor(row: u32, resolved: ResolvedBarStyle) -> BarErrorAnchor {
    if (row >= category_params.count) {
        return bar_error_none();
    }
    let end = box_value(RANGE_LANE_END, row);
    let position = category_pair(category_params.positions, row);
    if (!end.ok || !category_finite(position)) {
        return bar_error_none();
    }
    let value = range_place(end.pair, row);
    let place = box_slot(position, value, resolved);
    if (!place.valid) {
        return bar_error_none();
    }
    return BarErrorAnchor(true, position, value, place.offset);
}

/// Quad `quad` (`0` the stem, `1` the lower cap, `2` the upper cap) of row
/// `row`'s error bar at `anchor`: the error bar's own segment along the
/// value axis, moved across to the bar's middle.
fn bar_error_segment(quad: u32, row: u32, anchor: BarErrorAnchor, stroke: ErrorBarStroke) -> ErrorBarSegment {
    let base = bar_error_base();
    let lower = category_pair(category_lanes[base], row);
    let upper = category_pair(category_lanes[base + 1u], row);
    let horizontal = category_params.horizontal != 0u;
    let z = vec2<f32>(0.0);
    var s = ErrorBarSample(anchor.position, anchor.value, lower, upper, z, z);
    if (horizontal) {
        s = ErrorBarSample(anchor.value, anchor.position, z, z, lower, upper);
    }
    var g = errorbar_segment(quad + select(0u, 3u, horizontal), s, stroke);
    // Pixel offsets are y up, render pixels y down (`box_stroke`).
    let across = select(vec2<f32>(1.0, 0.0), vec2<f32>(0.0, -1.0), horizontal) * anchor.offset;
    g.a_px = g.a_px + across;
    g.b_px = g.b_px + across;
    return g;
}

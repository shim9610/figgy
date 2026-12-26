// Ribbon input layer of the ribbon module (#649, SHADER_COMMON.md §5.36):
// the links of a `DataRenderType::Ribbon` series, each a filled band
// between two intervals or a stroke between their midpoints.
//
// One instance is one link (a row of the series' columns). No vertex
// buffers: the column pool is bound whole as storage, like the category
// bars' (`category_bars.wgsl`), through the same group 3 layout, and every
// vertex rebuilds its link from the series' columns, read by their pool
// lanes from the lane table (`category_lanes`). The renderer places the given
// ends through their axis (`ribbon_place`, which the module splices after
// this fragment: `ribbon_place.wgsl` passes a value through,
// `ribbon_place_genomic.wgsl` adds its segment's start), joins them with a
// cubic curve in render pixels, tessellates it into `K` pieces
// (`RIBBON_LANE_PIECES`, chosen on the CPU from the plot's size, a display
// parameter) and maps the colour and stroke width from the given values.
// It computes no value the user reads as data, and nothing per link is
// stored anywhere: the draw, the highlight and the pick all build a link
// through `ribbon_link`.
//
// The curve between two ends `P` and `Q` (render pixels, y down):
//
// - ends on different lanes of a rectangular chart: an S curve whose
//   control points stand the curvature's fraction of the lane gap across
//   from their ends (a Sankey or synteny link);
// - ends on one lane: an arc whose control points stand the curvature's
//   fraction of the span's pixel length off the lane, on the series' arc
//   side (an arc diagram, a splice junction);
// - a polar chart: control points the curvature's fraction of the way
//   from their ends to the centre (a Circos link, a chord).
//
// A band's two edges pair its ends' bounds: start to start and end to end
// between lanes, start to end and end to start on one lane or circle, as
// a chord diagram draws them. An interval given with its start past its
// end draws twisted: the ends are paired as given. On a polar chart each
// end's interval follows the circle (`RIBBON_CAP_*` pieces).

// The group 3 bindings are `category_bars.wgsl`'s: the pool
// (`category_pool`, read through `category_pair`), the params uniform
// (`category_params`, of which a ribbon reads `count`, its links, and
// `scale`) and the lane table (`category_lanes`): the entries below, then
// the colour map's stops. CPU writer: `renderer/series.rs::ribbon_data`.

// Lane table entries. Each end holds four f32 lane bases (its start, end,
// segment and lane columns, `RIBBON_LANE_ABSENT` for none), the source's
// from 0 and the target's from 4. Must match `data_render/ribbon.rs`.
const RIBBON_LANE_SOURCE: u32 = 0u;
const RIBBON_LANE_TARGET: u32 = 4u;
const RIBBON_END_START: u32 = 0u;
const RIBBON_END_END: u32 = 1u;
const RIBBON_END_SEGMENT: u32 = 2u;
const RIBBON_END_LANE: u32 = 3u;
/// The colour and size map columns' lane bases, or absent.
const RIBBON_LANE_COLOR: u32 = 8u;
const RIBBON_LANE_SIZE: u32 = 9u;
/// `RIBBON_FLAG_*`.
const RIBBON_LANE_FLAGS: u32 = 10u;
/// Pieces per curve, a multiple of four.
const RIBBON_LANE_PIECES: u32 = 11u;
/// The curvature, f32 bits.
const RIBBON_LANE_CURVATURE: u32 = 12u;
/// The fixed lanes as `(hi, lo)` f32 bits: the source's at 13, 14, the
/// target's at 15, 16 (unread for a lane column).
const RIBBON_LANE_FIXED: u32 = 13u;
/// The stroke width in render pixels, f32 bits.
const RIBBON_LANE_WIDTH: u32 = 17u;
/// The band's outline width in render pixels, f32 bits, then its colour,
/// premultiplied, four f32 bits.
const RIBBON_LANE_OUTLINE_WIDTH: u32 = 18u;
const RIBBON_LANE_OUTLINE_COLOR: u32 = 19u;
/// The colourbar's bounds, `(hi, lo)` f32 bits each (log10 under
/// `RIBBON_FLAG_LOG_Z`), and its NaN colour, premultiplied.
const RIBBON_LANE_Z_MIN: u32 = 23u;
const RIBBON_LANE_Z_MAX: u32 = 25u;
const RIBBON_LANE_NAN_COLOR: u32 = 27u;
/// The size map's domain, `(hi, lo)` f32 bits each, and its stroke widths
/// in render pixels.
const RIBBON_LANE_SIZE_MIN: u32 = 31u;
const RIBBON_LANE_SIZE_MAX: u32 = 33u;
const RIBBON_LANE_SIZE_PX: u32 = 35u;
/// The colour map's stop count, then its stops, straight RGBA f32 bits,
/// four lanes each, any number.
const RIBBON_LANE_STOP_COUNT: u32 = 37u;
const RIBBON_LANE_STOPS: u32 = 38u;

const RIBBON_LANE_ABSENT: u32 = 4294967295u;

const RIBBON_FLAG_STROKE: u32 = 1u;
const RIBBON_FLAG_ALONG_Y: u32 = 2u;
const RIBBON_FLAG_ARC_NEGATIVE: u32 = 4u;
const RIBBON_FLAG_COLOR_MAP: u32 = 8u;
const RIBBON_FLAG_SIZE_MAP: u32 = 16u;
const RIBBON_FLAG_OUTLINE: u32 = 32u;
const RIBBON_FLAG_SIZE_AREA: u32 = 64u;
const RIBBON_FLAG_LOG_Z: u32 = 128u;
const RIBBON_FLAG_POLAR: u32 = 256u;

/// The antialiasing fringe around a band or stroke, in render pixels.
const RIBBON_AA_PX: f32 = 1.0;
/// A cap's pieces per curve piece: a polar band's end follows the circle
/// in `K / RIBBON_CAP_DIVISOR` pieces. Must match `data_render/ribbon.rs`.
const RIBBON_CAP_DIVISOR: u32 = 4u;
/// An edge distance that no fragment reaches: an inner edge of a polar
/// band's piece, which another piece continues.
const RIBBON_INNER_EDGE: f32 = 1.0e6;
/// Simpson intervals of a stroke's arc length (its dash position).
const RIBBON_ARC_INTERVALS: u32 = 8u;

fn ribbon_lane(k: u32) -> u32 {
    return category_lanes[k];
}

fn ribbon_lane_f32(k: u32) -> f32 {
    return bitcast<f32>(category_lanes[k]);
}

fn ribbon_lane_pair(k: u32) -> vec2<f32> {
    return vec2<f32>(ribbon_lane_f32(k), ribbon_lane_f32(k + 1u));
}

fn ribbon_flags() -> u32 {
    return ribbon_lane(RIBBON_LANE_FLAGS);
}

fn ribbon_has(flag: u32) -> bool {
    return (ribbon_flags() & flag) != 0u;
}

/// Pieces per curve, `K`.
fn ribbon_pieces() -> u32 {
    return max(ribbon_lane(RIBBON_LANE_PIECES), RIBBON_CAP_DIVISOR);
}

/// Pieces per polar cap.
fn ribbon_cap_pieces() -> u32 {
    return ribbon_pieces() / RIBBON_CAP_DIVISOR;
}

fn ribbon_count() -> u32 {
    return category_params.count;
}

fn ribbon_finite_f32(v: f32) -> bool {
    return (bitcast<u32>(v) & 0x7f800000u) != 0x7f800000u;
}

fn ribbon_finite(v: vec2<f32>) -> bool {
    return ribbon_finite_f32(v.x) && ribbon_finite_f32(v.y) && ribbon_finite_f32(v.x + v.y);
}

/// The `(hi, lo)` pair of row `row` in the column at lane `base`.
fn ribbon_pair(base: u32, row: u32) -> vec2<f32> {
    return category_pair(base, row);
}

/// The value of row `row` in the column at lane table entry `k`, and
/// whether there is one: a column and a finite value.
struct RibbonValue {
    pair: vec2<f32>,
    ok: bool,
};

fn ribbon_value(k: u32, row: u32) -> RibbonValue {
    let base = ribbon_lane(k);
    if (base == RIBBON_LANE_ABSENT) {
        return RibbonValue(vec2<f32>(0.0), false);
    }
    let v = ribbon_pair(base, row);
    return RibbonValue(v, ribbon_finite(v));
}

/// A data point on the chart in chart-area render pixels, y down: `along`
/// on the axis the intervals run along, `lane` across it. One projection
/// call, which every caller shares (#363).
fn ribbon_px(along: vec2<f32>, lane: vec2<f32>) -> vec2<f32> {
    let on_y = ribbon_has(RIBBON_FLAG_ALONG_Y);
    let ndc = data_to_ndc(transform, select(along, lane, on_y), select(lane, along, on_y));
    return category_frame_px(ndc, transform.pixel_to_ndc);
}

/// Chart-area render pixels (y down) to clip space, as `box_plot.wgsl`'s
/// `box_px_to_clip` maps them.
fn ribbon_px_to_clip(p: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(p.x * transform.pixel_to_ndc.x - 1.0, 1.0 - p.y * transform.pixel_to_ndc.y, 0.0, 1.0);
}

/// One end of a link as given: its bounds placed on the along axis
/// (`ribbon_place`) and its lane, all `(hi, lo)` pairs.
struct RibbonEndValues {
    valid: bool,
    first: vec2<f32>,
    second: vec2<f32>,
    lane: vec2<f32>,
};

/// End `which` (0 the source, 1 the target) of link `row`. Without an end
/// column the interval is the point `start` (a stroke's end). A missing or
/// non-finite value, or a segment past the table, leaves it invalid.
fn ribbon_end_values(which: u32, row: u32) -> RibbonEndValues {
    if (ribbon_ends_from_flow()) {
        return ribbon_flow_end_values(which, row);
    }
    var out: RibbonEndValues;
    out.valid = false;
    let base = select(RIBBON_LANE_SOURCE, RIBBON_LANE_TARGET, which == 1u);
    let start = ribbon_value(base + RIBBON_END_START, row);
    if (!start.ok) {
        return out;
    }
    var end = start;
    if (ribbon_lane(base + RIBBON_END_END) != RIBBON_LANE_ABSENT) {
        end = ribbon_value(base + RIBBON_END_END, row);
        if (!end.ok) {
            return out;
        }
    }
    var lane = ribbon_lane_pair(RIBBON_LANE_FIXED + 2u * which);
    if (ribbon_lane(base + RIBBON_END_LANE) != RIBBON_LANE_ABSENT) {
        let column = ribbon_value(base + RIBBON_END_LANE, row);
        if (!column.ok) {
            return out;
        }
        lane = column.pair;
    }
    out.first = ribbon_place(start.pair, base, row);
    out.second = ribbon_place(end.pair, base, row);
    out.lane = lane;
    out.valid = ribbon_finite(out.first) && ribbon_finite(out.second) && ribbon_finite(lane);
    return out;
}

/// The midpoint of an interval as a `(hi, lo)` pair.
fn ribbon_mid(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(0.5 * (a.x + b.x), 0.5 * (a.y + b.y));
}

/// One link as the draw, the highlight and the pick see it, in chart-area
/// render pixels with y down. A band's edges run `a0` to `a1` and `b0` to
/// `b1`, a stroke's curve `a0` to `a1`; `centre` is the polar chart's
/// centre.
struct RibbonLink {
    valid: bool,
    a0: vec2<f32>,
    a1: vec2<f32>,
    b0: vec2<f32>,
    b1: vec2<f32>,
    /// Both ends on one lane: the arc pairing.
    same_lane: bool,
    centre: vec2<f32>,
    /// The values the polar caps follow: the source's and the target's
    /// bounds from the `a` edge's end to the `b` edge's, and their lanes.
    src_end: RibbonEndValues,
    dst_end: RibbonEndValues,
};

/// Link `row`, or invalid when either end is.
fn ribbon_link(row: u32) -> RibbonLink {
    var out: RibbonLink;
    out.valid = false;
    if (row >= ribbon_count()) {
        return out;
    }
    let s = ribbon_end_values(0u, row);
    let t = ribbon_end_values(1u, row);
    if (!s.valid || !t.valid) {
        return out;
    }
    out.same_lane = s.lane.x == t.lane.x && s.lane.y == t.lane.y;
    let tf = transform;
    out.centre = category_frame_px(
        (tf.data_to_panel_offset + tf.data_to_panel_scale * 0.5) * 2.0 - 1.0,
        tf.pixel_to_ndc,
    );
    // The target's bounds in the order its cap runs, from the `a` edge's
    // end to the `b` edge's.
    out.dst_end = t;
    if (out.same_lane) {
        out.dst_end.first = t.second;
        out.dst_end.second = t.first;
    }
    if (ribbon_has(RIBBON_FLAG_STROKE)) {
        let sm = ribbon_mid(s.first, s.second);
        let tm = ribbon_mid(t.first, t.second);
        out.a0 = ribbon_px(sm, s.lane);
        out.a1 = ribbon_px(tm, t.lane);
        out.b0 = out.a0;
        out.b1 = out.a1;
    } else {
        // Between lanes the edges join start to start and end to end; on
        // one lane (or one circle) start to end and end to start, so the
        // band does not cross itself.
        let tf_first = out.dst_end.first;
        let tf_second = out.dst_end.second;
        // Four projections through one call site (#363).
        var p = array<vec2<f32>, 4>();
        for (var k = 0u; k < 4u; k = k + 1u) {
            let along = select(select(s.first, s.second, k == 1u), select(tf_first, tf_second, k == 3u), k >= 2u);
            let lane = select(s.lane, t.lane, k >= 2u);
            p[k] = ribbon_px(along, lane);
        }
        out.a0 = p[0];
        out.b0 = p[1];
        out.a1 = p[2];
        out.b1 = p[3];
    }
    out.src_end = s;
    out.valid = all(vec4<bool>(
        ribbon_finite_f32(out.a0.x + out.a0.y),
        ribbon_finite_f32(out.a1.x + out.a1.y),
        ribbon_finite_f32(out.b0.x + out.b0.y),
        ribbon_finite_f32(out.b1.x + out.b1.y),
    ));
    return out;
}

/// The unit pixel direction of growing lane values, on the arc side: an
/// arc between ends on one lane bulges this way.
fn ribbon_arc_normal() -> vec2<f32> {
    let tf = transform;
    let on_y = ribbon_has(RIBBON_FLAG_ALONG_Y);
    let k = select(1u, 0u, on_y);
    let span = (tf.data_max[k] - tf.data_min[k]) + (tf.data_max_lo[k] - tf.data_min_lo[k]);
    var up = select(-1.0, 1.0, span < 0.0);
    if (ribbon_has(RIBBON_FLAG_ARC_NEGATIVE)) {
        up = -up;
    }
    // y runs down in these pixels: larger y values are up, larger x values
    // are right.
    return select(vec2<f32>(0.0, up), vec2<f32>(-up, 0.0), on_y);
}

/// The cubic from `p` to `q`: its four control points.
struct RibbonCurve {
    p0: vec2<f32>,
    p1: vec2<f32>,
    p2: vec2<f32>,
    p3: vec2<f32>,
};

/// The curve of an edge from `p` to `q` of `link`.
fn ribbon_curve(link: RibbonLink, p: vec2<f32>, q: vec2<f32>) -> RibbonCurve {
    let k = clamp(ribbon_lane_f32(RIBBON_LANE_CURVATURE), 0.0, 1.0);
    var c1 = p;
    var c2 = q;
    if (ribbon_has(RIBBON_FLAG_POLAR)) {
        c1 = mix(p, link.centre, k);
        c2 = mix(q, link.centre, k);
    } else if (link.same_lane) {
        let lift = ribbon_arc_normal() * (k * length(q - p));
        c1 = p + lift;
        c2 = q + lift;
    } else {
        // Across the lanes only: the curve leaves and enters each lane
        // square to it.
        let across = select(vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), ribbon_has(RIBBON_FLAG_ALONG_Y));
        let gap = dot(q - p, across);
        c1 = p + across * (gap * k);
        c2 = q - across * (gap * k);
    }
    return RibbonCurve(p, c1, c2, q);
}

fn ribbon_curve_at(c: RibbonCurve, u: f32) -> vec2<f32> {
    let v = 1.0 - u;
    return c.p0 * (v * v * v) + c.p1 * (3.0 * v * v * u) + c.p2 * (3.0 * v * u * u) + c.p3 * (u * u * u);
}

fn ribbon_curve_tangent(c: RibbonCurve, u: f32) -> vec2<f32> {
    let v = 1.0 - u;
    return (c.p1 - c.p0) * (3.0 * v * v) + (c.p2 - c.p1) * (6.0 * v * u) + (c.p3 - c.p2) * (3.0 * u * u);
}

/// A unit vector along `d`, or `fallback` for a zero `d`.
fn ribbon_unit(d: vec2<f32>, fallback: vec2<f32>) -> vec2<f32> {
    let l = length(d);
    if (!(l > 1e-6)) {
        return fallback;
    }
    return d / l;
}

/// The arc length of `c` from 0 to `u`, by Simpson's rule: a stroke's dash
/// position.
fn ribbon_arc_length(c: RibbonCurve, u: f32) -> f32 {
    let h = u / f32(RIBBON_ARC_INTERVALS);
    var sum = length(ribbon_curve_tangent(c, 0.0)) + length(ribbon_curve_tangent(c, u));
    for (var i = 1u; i < RIBBON_ARC_INTERVALS; i = i + 1u) {
        let w = select(2.0, 4.0, (i & 1u) == 1u);
        sum = sum + w * length(ribbon_curve_tangent(c, h * f32(i)));
    }
    return sum * h / 3.0;
}

/// Point `v` of a polar cap along end `e`'s interval, from its `first`
/// bound to its `second`, on the circle.
fn ribbon_cap_point(e: RibbonEndValues, v: f32) -> vec2<f32> {
    let along = vec2<f32>(e.first.x + (e.second.x - e.first.x) * v, e.first.y + (e.second.y - e.first.y) * v);
    return ribbon_px(along, e.lane);
}

/// The stroke width of link `row` in render pixels: the size map's, or the
/// series' width. Negative when a mapped value is missing: the link draws
/// nothing. The mapping is `marker.wgsl`'s `size_map_radius` (twin of
/// `PointSizeMap::radius_px`) on stroke widths.
fn ribbon_width_px(row: u32) -> f32 {
    if (!ribbon_has(RIBBON_FLAG_SIZE_MAP)) {
        return max(ribbon_lane_f32(RIBBON_LANE_WIDTH), 0.0);
    }
    let sv = ribbon_value(RIBBON_LANE_SIZE, row);
    if (!sv.ok) {
        return -1.0;
    }
    let lo_v = ribbon_lane_pair(RIBBON_LANE_SIZE_MIN);
    let hi_v = ribbon_lane_pair(RIBBON_LANE_SIZE_MAX);
    let lo = ribbon_lane_f32(RIBBON_LANE_SIZE_PX);
    let hi = ribbon_lane_f32(RIBBON_LANE_SIZE_PX + 1u);
    let num = (sv.pair.x - lo_v.x) + (sv.pair.y - lo_v.y);
    let span = (hi_v.x - lo_v.x) + (hi_v.y - lo_v.y);
    let t = clamp(num / span, 0.0, 1.0);
    if (ribbon_has(RIBBON_FLAG_SIZE_AREA)) {
        return sqrt(lo * lo + (hi * hi - lo * lo) * t);
    }
    return lo + (hi - lo) * t;
}

/// The colour of link `row`, premultiplied: the colour map's at its value
/// (the colourbar's NaN colour for a missing one), or `base`.
fn ribbon_color(row: u32, base: vec4<f32>) -> vec4<f32> {
    if (!ribbon_has(RIBBON_FLAG_COLOR_MAP)) {
        return ribbon_flow_color(row, base);
    }
    // The map's column is always given with the flag; a missing value
    // places nowhere (`ramp_t` < 0).
    let t = ramp_t(
        ribbon_pair(ribbon_lane(RIBBON_LANE_COLOR), row),
        ribbon_lane_pair(RIBBON_LANE_Z_MIN),
        ribbon_lane_pair(RIBBON_LANE_Z_MAX),
        ribbon_has(RIBBON_FLAG_LOG_Z),
    );
    let n = ribbon_lane(RIBBON_LANE_STOP_COUNT);
    if (t < 0.0 || n == 0u) {
        return vec4<f32>(
            ribbon_lane_f32(RIBBON_LANE_NAN_COLOR),
            ribbon_lane_f32(RIBBON_LANE_NAN_COLOR + 1u),
            ribbon_lane_f32(RIBBON_LANE_NAN_COLOR + 2u),
            ribbon_lane_f32(RIBBON_LANE_NAN_COLOR + 3u),
        );
    }
    var straight = ribbon_stop(0u);
    if (n >= 2u) {
        let seg = ramp_segment(t, n);
        let i = u32(seg.x);
        straight = ramp_blend(ribbon_stop(i), ribbon_stop(i + 1u), seg.y);
    }
    return vec4<f32>(straight.rgb * straight.a, straight.a);
}

/// Colour map stop `i`, straight RGBA.
fn ribbon_stop(i: u32) -> vec4<f32> {
    let k = RIBBON_LANE_STOPS + 4u * i;
    return vec4<f32>(ribbon_lane_f32(k), ribbon_lane_f32(k + 1u), ribbon_lane_f32(k + 2u), ribbon_lane_f32(k + 3u));
}

/// The band's outline colour, premultiplied, and its width in render
/// pixels (0 for none).
fn ribbon_outline() -> vec4<f32> {
    return vec4<f32>(
        ribbon_lane_f32(RIBBON_LANE_OUTLINE_COLOR),
        ribbon_lane_f32(RIBBON_LANE_OUTLINE_COLOR + 1u),
        ribbon_lane_f32(RIBBON_LANE_OUTLINE_COLOR + 2u),
        ribbon_lane_f32(RIBBON_LANE_OUTLINE_COLOR + 3u),
    );
}

fn ribbon_outline_width() -> f32 {
    if (!ribbon_has(RIBBON_FLAG_OUTLINE)) {
        return 0.0;
    }
    return max(ribbon_lane_f32(RIBBON_LANE_OUTLINE_WIDTH), 0.0);
}

/// Vertices per link: a band's or a stroke's `K` quads, and on a polar
/// band two caps of `K / 4` quads. Must match `data_render/ribbon.rs`.
fn ribbon_vertices() -> u32 {
    var quads = ribbon_pieces();
    if (ribbon_has(RIBBON_FLAG_POLAR) && !ribbon_has(RIBBON_FLAG_STROKE) && !ribbon_flow_nodes()) {
        quads = quads + 2u * ribbon_cap_pieces();
    }
    return 6u * quads;
}

struct RibbonVsOut {
    @builtin(position) pos: vec4<f32>,
    /// A band: the signed distances in render pixels to its `a` and `b`
    /// edges, positive inside. A stroke: the signed distance across it and
    /// its arc length.
    @location(0) edge: vec2<f32>,
    /// The link's half stroke width (a stroke) and its index.
    @location(1) @interpolate(flat) link: vec2<f32>,
    @location(2) @interpolate(flat) color: vec4<f32>,
};

fn ribbon_vs_empty() -> RibbonVsOut {
    var out: RibbonVsOut;
    out.pos = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    out.edge = vec2<f32>(0.0);
    out.link = vec2<f32>(0.0);
    out.color = vec4<f32>(0.0);
    return out;
}

/// Corner `c` (of six) of a quad: `(piece step, side)`.
fn ribbon_quad_corner(c: u32) -> vec2<u32> {
    let corners = array<vec2<u32>, 6>(
        vec2<u32>(0u, 0u), vec2<u32>(1u, 0u), vec2<u32>(0u, 1u),
        vec2<u32>(0u, 1u), vec2<u32>(1u, 0u), vec2<u32>(1u, 1u),
    );
    return corners[c % 6u];
}

/// The two sides of a band piece at one step: the point on its `a` side
/// and on its `b` side, the unit tangents of each side's boundary, and
/// whether each side is an outer edge (antialiased and outlined) or an
/// inner one another piece continues.
struct RibbonCross {
    a: vec2<f32>,
    b: vec2<f32>,
    ta: vec2<f32>,
    tb: vec2<f32>,
    a_outer: bool,
    b_outer: bool,
};

/// Band vertex `vi` of `link`, widened by `grow` render pixels past each
/// outer edge (the antialiasing fringe, or a highlight's ring).
fn ribbon_band_vertex(vi: u32, row: u32, link: RibbonLink, grow: f32, color: vec4<f32>) -> RibbonVsOut {
    let k = ribbon_pieces();
    let quad = vi / 6u;
    let corner = ribbon_quad_corner(vi);
    var cross: RibbonCross;
    if (ribbon_flow_nodes()) {
        // A flow node's box (#678): both edges follow its lanes along its
        // interval, on the circle on a polar chart.
        let u = f32(quad + corner.x) / f32(k);
        let du = 1.0 / f32(k);
        cross.a = ribbon_cap_point(link.src_end, u);
        cross.b = ribbon_cap_point(link.dst_end, u);
        cross.ta = ribbon_cap_point(link.src_end, u + du) - ribbon_cap_point(link.src_end, u - du);
        cross.tb = ribbon_cap_point(link.dst_end, u + du) - ribbon_cap_point(link.dst_end, u - du);
        cross.a_outer = true;
        cross.b_outer = true;
    } else if (quad < k) {
        let u = f32(quad + corner.x) / f32(k);
        let ca = ribbon_curve(link, link.a0, link.a1);
        let cb = ribbon_curve(link, link.b0, link.b1);
        cross.a = ribbon_curve_at(ca, u);
        cross.b = ribbon_curve_at(cb, u);
        cross.ta = ribbon_curve_tangent(ca, u);
        cross.tb = ribbon_curve_tangent(cb, u);
        cross.a_outer = true;
        cross.b_outer = true;
    } else {
        // A polar cap: from the chord between the band's edges (shared
        // with the band's first or last piece) out to the circle.
        let kc = ribbon_cap_pieces();
        let cap = (quad - k) / kc;
        let v = f32((quad - k) % kc + corner.x) / f32(kc);
        var e = link.src_end;
        var p = link.a0;
        var q = link.b0;
        if (cap == 1u) {
            e = link.dst_end;
            p = link.a1;
            q = link.b1;
        }
        cross.a = ribbon_cap_point(e, v);
        cross.b = mix(p, q, v);
        // The circle's tangent: square to the radius.
        let radial = cross.a - link.centre;
        cross.ta = vec2<f32>(-radial.y, radial.x);
        cross.tb = q - p;
        cross.a_outer = true;
        cross.b_outer = false;
    }
    var out = ribbon_vs_empty();
    let d = cross.b - cross.a;
    let len = length(d);
    let dir = ribbon_unit(d, vec2<f32>(0.0, 1.0));
    // How square each edge stands to the cross line: the fringe is measured
    // square to the edge.
    let sin_a = max(abs(dir.x * ribbon_unit(cross.ta, dir).y - dir.y * ribbon_unit(cross.ta, dir).x), 0.25);
    let sin_b = max(abs(dir.x * ribbon_unit(cross.tb, dir).y - dir.y * ribbon_unit(cross.tb, dir).x), 0.25);
    let grow_a = select(0.0, grow / sin_a, cross.a_outer);
    let grow_b = select(0.0, grow / sin_b, cross.b_outer);
    var p = cross.a - dir * grow_a;
    var along = -grow_a;
    if (corner.y == 1u) {
        p = cross.b + dir * grow_b;
        along = len + grow_b;
    }
    out.edge = vec2<f32>(
        select(RIBBON_INNER_EDGE, along * sin_a, cross.a_outer),
        select(RIBBON_INNER_EDGE, (len - along) * sin_b, cross.b_outer),
    );
    out.link = vec2<f32>(0.0, f32(row));
    out.color = color;
    out.pos = ribbon_px_to_clip(p);
    return out;
}

/// Stroke vertex `vi` of `link`, `half` render pixels either side of its
/// curve and an antialiasing pixel past that.
fn ribbon_stroke_vertex(vi: u32, row: u32, link: RibbonLink, half: f32, color: vec4<f32>) -> RibbonVsOut {
    let k = ribbon_pieces();
    let quad = vi / 6u;
    let corner = ribbon_quad_corner(vi);
    let u = f32(quad + corner.x) / f32(k);
    let c = ribbon_curve(link, link.a0, link.a1);
    let at = ribbon_curve_at(c, u);
    let t = ribbon_unit(ribbon_curve_tangent(c, u), ribbon_unit(link.a1 - link.a0, vec2<f32>(1.0, 0.0)));
    let n = vec2<f32>(-t.y, t.x);
    let side = select(-1.0, 1.0, corner.y == 1u) * (half + RIBBON_AA_PX);
    var out = ribbon_vs_empty();
    out.pos = ribbon_px_to_clip(at + n * side);
    out.edge = vec2<f32>(side, ribbon_arc_length(c, u));
    out.link = vec2<f32>(half, f32(row));
    out.color = color;
    return out;
}

/// A band fragment's coverage of its link: the overlap of the pixel with
/// the strip between both edges.
fn ribbon_band_coverage(edge: vec2<f32>) -> f32 {
    return max(clamp(edge.x + 0.5, 0.0, 1.0) + clamp(edge.y + 0.5, 0.0, 1.0) - 1.0, 0.0);
}

/// A stroke fragment's coverage: within half its width of the curve.
fn ribbon_stroke_coverage(in: RibbonVsOut) -> f32 {
    return clamp(in.link.x - abs(in.edge.x) + 0.5, 0.0, 1.0);
}

// ───── Exact data pick ─────
//
// The link under the cursor, from the same tessellation the draw builds: a
// band answers at distance 0 inside its outline (even-odd, so a twisted
// band's crossing counts) and otherwise at its outline's nearest piece; a
// stroke at its curve's nearest piece less half its width. Pick work grows
// with the links and their pieces; nothing caps it (rule 10).

fn ribbon_segment_distance(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let ab = b - a;
    let t = clamp(dot(p - a, ab) / max(dot(ab, ab), 1e-6), 0.0, 1.0);
    return length(p - (a + ab * t));
}

/// Whether the edge `a`–`b` crosses the ray from `p` toward +x.
fn ribbon_crosses(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> bool {
    if ((a.y > p.y) == (b.y > p.y)) {
        return false;
    }
    let x = a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x);
    return p.x < x;
}

/// Inner points per polar cap in a band's outline (none on a rectangular
/// chart, whose ends are straight).
fn ribbon_cap_inner() -> u32 {
    return select(0u, ribbon_cap_pieces() - 1u, ribbon_has(RIBBON_FLAG_POLAR) && !ribbon_flow_nodes());
}

/// Point `u` of a band's `a` (`edge` 0) or `b` edge: its curve, or on a
/// flow node's box the edge along its lane (#678).
fn ribbon_edge_at(link: RibbonLink, c: RibbonCurve, edge: u32, u: f32) -> vec2<f32> {
    if (ribbon_flow_nodes()) {
        if (edge == 1u) {
            return ribbon_cap_point(link.dst_end, u);
        }
        return ribbon_cap_point(link.src_end, u);
    }
    return ribbon_curve_at(c, u);
}

/// Point `j` of a band's outline, walked once around: the `a` edge forward,
/// the target's cap (polar) or the straight end, the `b` edge back, then
/// the source's cap or the straight end back to point 0. `2K + 2 + 2m`
/// points for `m` inner cap points.
fn ribbon_outline_point(link: RibbonLink, ca: RibbonCurve, cb: RibbonCurve, j: u32) -> vec2<f32> {
    let k = ribbon_pieces();
    let m = ribbon_cap_inner();
    let kc = f32(ribbon_cap_pieces());
    if (j <= k) {
        return ribbon_edge_at(link, ca, 0u, f32(j) / f32(k));
    }
    if (j <= k + m) {
        // The target's interval from the `a` edge's end to the `b` edge's.
        return ribbon_cap_point(link.dst_end, f32(j - k) / kc);
    }
    if (j <= 2u * k + m + 1u) {
        return ribbon_edge_at(link, cb, 1u, 1.0 - f32(j - k - m - 1u) / f32(k));
    }
    // The source's interval from the `b` edge's start back to the `a`
    // edge's.
    return ribbon_cap_point(link.src_end, 1.0 - f32(j - 2u * k - m - 1u) / kc);
}

/// Link `row`'s distance from the cursor `cursor` in render pixels: 0
/// inside a band, or negative when it is not drawn.
fn ribbon_pick_distance(row: u32, cursor: vec2<f32>, limit: f32) -> f32 {
    let link = ribbon_link(row);
    if (!link.valid) {
        return -1.0;
    }
    let k = ribbon_pieces();
    if (ribbon_has(RIBBON_FLAG_STROKE)) {
        let width = ribbon_pick_width(row);
        if (width < 0.0) {
            return -1.0;
        }
        let c = ribbon_curve(link, link.a0, link.a1);
        // The control polygon bounds the curve.
        let lo = min(min(c.p0, c.p1), min(c.p2, c.p3));
        let hi = max(max(c.p0, c.p1), max(c.p2, c.p3));
        let reach = width * 0.5 + limit;
        if (any(cursor < lo - reach) || any(cursor > hi + reach)) {
            return -1.0;
        }
        var best = 1e30;
        var prev = c.p0;
        for (var i = 1u; i <= k; i = i + 1u) {
            let next = ribbon_curve_at(c, f32(i) / f32(k));
            best = min(best, ribbon_segment_distance(cursor, prev, next));
            prev = next;
        }
        return max(best - width * 0.5, 0.0);
    }
    let ca = ribbon_curve(link, link.a0, link.a1);
    let cb = ribbon_curve(link, link.b0, link.b1);
    // The control polygons bound the curves. A polar band's caps follow
    // the circle, which they do not bound: its outline is walked whole.
    if (!ribbon_has(RIBBON_FLAG_POLAR) && !ribbon_flow_nodes()) {
        let lo = min(min(min(ca.p0, ca.p1), min(ca.p2, ca.p3)), min(min(cb.p0, cb.p1), min(cb.p2, cb.p3)));
        let hi = max(max(max(ca.p0, ca.p1), max(ca.p2, ca.p3)), max(max(cb.p0, cb.p1), max(cb.p2, cb.p3)));
        if (any(cursor < lo - limit) || any(cursor > hi + limit)) {
            return -1.0;
        }
    }
    // Points 0..n, then point 0 again.
    let n = 2u * k + 2u + 2u * ribbon_cap_inner();
    var inside = false;
    var best = 1e30;
    var prev = ribbon_outline_point(link, ca, cb, 0u);
    let first = prev;
    for (var j = 1u; j <= n; j = j + 1u) {
        var next = first;
        if (j < n) {
            next = ribbon_outline_point(link, ca, cb, j);
        }
        if (ribbon_crosses(cursor, prev, next)) {
            inside = !inside;
        }
        best = min(best, ribbon_segment_distance(cursor, prev, next));
        prev = next;
    }
    if (inside) {
        return 0.0;
    }
    return best;
}

/// A stroke's width for the pick, in render pixels: the series' or the
/// size map's.
fn ribbon_pick_width(row: u32) -> f32 {
    return ribbon_width_px(row);
}

/// The candidate of link `row`: a histogram bin whose index is the row, as
/// a range link answers (#357).
fn ribbon_pick(row: u32) -> DataPickCandidate {
    let cursor = category_frame_px(data_pick_query.cursor_ndc_t.xy, transform.pixel_to_ndc);
    let limit = max(data_pick_query.limits.x, 0.0);
    if (!data_pick_finite(data_pick_query.limits.x)) {
        return data_pick_invalid();
    }
    let d = ribbon_pick_distance(row, cursor, limit);
    if (!(d >= 0.0) || !data_pick_finite(d) || d > limit) {
        return data_pick_invalid();
    }
    return DataPickCandidate(
        1u,
        data_pick_query.data.y,
        DATA_PICK_KIND_HISTOGRAM_BIN,
        row,
        0u,
        0u,
        d,
        row,
    );
}

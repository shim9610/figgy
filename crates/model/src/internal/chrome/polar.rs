//! The grid and axes of a polar chart (`Config.polar`): rings at the radius
//! ticks, spokes at the angle ticks, the outer ring as the angle axis with
//! its labels around it, and the ray at `radial_label_angle_degrees` as the
//! radius axis with its labels beside it. Rings and arcs are polylines on
//! the canvas, with a segment count that follows the radius so an export at
//! a higher scale stays round; a polygon grid (`GridShape::Polygon`) joins
//! each ring at the categories of a categorical angle axis instead. The
//! geometry is `Config::polar_geometry`, the same circle the GPU transform
//! draws against, and the angles are `Config::polar_angle_map`, the same
//! mapping: a categorical angle axis puts its spokes and labels at its
//! categories.

use super::*;
use crate::color::Color;
use crate::line::LineStylePreset;
use crate::polar::{AngleMap, GridShape, PolarGeometry, PolarOptions};
use crate::sink::{PlacedText, Sink, Slot, StrokeStyle, TextRef};

/// Arcs are flattened into chords of about this length in pixels.
const ARC_CHORD_PX: f32 = 3.0;
const MIN_ARC_SEGMENTS: usize = 12;
const MAX_ARC_SEGMENTS: usize = 2048;

/// The screen sweep the angle axis covers: start angle and signed sweep in
/// radians, counter-clockwise positive, y up.
fn sweep(map: &AngleMap) -> (f64, f64) {
    match map.window {
        Some([start, end]) => {
            let a0 = map.screen_angle(start);
            (a0, map.screen_angle(end) - a0)
        }
        None => (
            map.screen_angle(0.0),
            std::f64::consts::TAU * map.direction(),
        ),
    }
}

/// The ring shape of a polar chart: `Some(n)` to join every ring at the `n`
/// categories of its angle axis (a polygon grid), `None` for circles.
fn polygon_corners(polar: &PolarOptions, axis: &AxisOptions) -> Option<usize> {
    (polar.grid_shape() == GridShape::Polygon)
        .then(|| axis.category_count())
        .flatten()
        .filter(|n| *n > 0)
}

/// Place the ring of `radius` over the angle axis: the arc of the sweep
/// (`stroke_arc`), or with `corners` the chords between the category angles
/// `0, 1, ..., n` (the last one back on the first on a full circle, on the
/// sector end in a sector).
#[allow(clippy::too_many_arguments)]
fn stroke_ring(
    sink: &mut dyn Sink,
    slot: Slot,
    geometry: &PolarGeometry,
    map: &AngleMap,
    corners: Option<usize>,
    radius: f32,
    style: &StrokeStyle<'_>,
) {
    let Some(n) = corners else {
        let (start, sweep) = sweep(map);
        stroke_arc(sink, slot, geometry, radius, start, sweep, style);
        return;
    };
    if radius <= 0.0 {
        return;
    }
    let mut previous = point(geometry, map.screen_angle(0.0), radius);
    for k in 1..=n {
        let next = point(geometry, map.screen_angle(k as f64), radius);
        sink.stroke(slot, [previous.0, previous.1], [next.0, next.1], style);
        previous = next;
    }
}

/// A screen point at `angle` radians and `radius` pixels from the centre.
fn point(geometry: &PolarGeometry, angle: f64, radius: f32) -> (f32, f32) {
    (
        geometry.center[0] + angle.cos() as f32 * radius,
        geometry.center[1] - angle.sin() as f32 * radius,
    )
}

/// Place the arc of `radius` over `(start, sweep)` as chords.
#[allow(clippy::too_many_arguments)]
fn stroke_arc(
    sink: &mut dyn Sink,
    slot: Slot,
    geometry: &PolarGeometry,
    radius: f32,
    start: f64,
    sweep: f64,
    style: &StrokeStyle<'_>,
) {
    if radius <= 0.0 || sweep == 0.0 {
        return;
    }
    let length = (radius as f64 * sweep.abs()) as f32;
    let segments =
        ((length / ARC_CHORD_PX).ceil() as usize).clamp(MIN_ARC_SEGMENTS, MAX_ARC_SEGMENTS);
    let mut previous = point(geometry, start, radius);
    for i in 1..=segments {
        let angle = start + sweep * i as f64 / segments as f64;
        let next = point(geometry, angle, radius);
        sink.stroke(slot, [previous.0, previous.1], [next.0, next.1], style);
        previous = next;
    }
}

/// The pixel radius of a radius-axis `value`: the inner ring at the axis
/// start, the outer ring at its end.
fn ring_radius(geometry: &PolarGeometry, axis: &AxisOptions, value: f64) -> f32 {
    let inner = geometry.inner_radius;
    inner + (geometry.radius - inner) * crate::layout::axis_fraction(value, axis, geometry.radius)
}

/// Whether each angle-axis value of `values` draws, in order: inside the
/// sector, and on a full circle not on the same spoke as an earlier value
/// of `values`.
///
/// The tick walkers yield ascending values, so an earlier value on the
/// same spoke is a whole number of turns below or at the value and is
/// found by binary search (#589); comparing each tick with every earlier
/// one made a categorical angle axis cost the square of its categories.
/// Values that do not ascend are compared with every earlier one, as
/// before. The test is the same either way ([`same_spoke`]).
fn drawn_angles<'a>(map: &'a AngleMap, values: &'a [f64]) -> impl Iterator<Item = bool> + 'a {
    let turn = map.values_per_turn();
    let mut ascending = true;
    values.iter().enumerate().map(move |(i, &value)| {
        if i >= 2 {
            ascending &= values[i - 2] <= values[i - 1];
        }
        if !map.contains(value) {
            return false;
        }
        if map.window.is_some() {
            return true;
        }
        !on_an_earlier_spoke(turn, value, &values[..i], ascending)
    })
}

/// Whether `value` and `other` are on the same spoke of a full circle of
/// `turn` values: a whole number of turns apart.
fn same_spoke(turn: f64, value: f64, other: f64) -> bool {
    let turns = (value - other) / turn;
    (turns - turns.round()).abs() * turn < 1e-6 * turn.max(1.0)
}

/// Whether one of `earlier` is on the spoke of `value` ([`same_spoke`]).
/// With `ascending` values the candidates are the ones within the test's
/// tolerance of `value` less a whole number of turns, each found by
/// binary search and then put to the same test.
fn on_an_earlier_spoke(turn: f64, value: f64, earlier: &[f64], ascending: bool) -> bool {
    let scan = || earlier.iter().any(|&other| same_spoke(turn, value, other));
    let (Some(&lo), Some(&hi)) = (earlier.first(), earlier.last()) else {
        return false;
    };
    if !ascending || !(turn > 0.0 && turn.is_finite() && value.is_finite()) {
        return scan();
    }
    // The whole turns between the value and the earlier ones, with one to
    // spare at each end.
    let (first, last) = (
        ((value - hi) / turn).floor() - 1.0,
        ((value - lo) / turn).ceil() + 1.0,
    );
    if !(first.is_finite() && last.is_finite()) || last - first > 64.0 {
        return scan();
    }
    // Twice the test's tolerance, so rounding cannot hide a candidate.
    let reach = 2e-6 * turn.max(1.0);
    let mut turns = first;
    while turns <= last {
        let target = value - turns * turn;
        let from = earlier.partition_point(|&other| other < target - reach);
        if earlier[from..]
            .iter()
            .take_while(|&&other| other <= target + reach)
            .any(|&other| same_spoke(turn, value, other))
        {
            return true;
        }
        turns += 1.0;
    }
    false
}

/// Rings at the radius ticks and spokes at the angle ticks, from the grid
/// options: `*_y` fields are rings, `*_x` fields are spokes. Below the data.
pub(crate) fn emit_polar_grid(
    config: &Config,
    da: &DataArea,
    measure: &dyn MeasureText,
    sink: &mut dyn Sink,
) {
    let (Some(polar), Some(geometry), Some(map)) = (
        config.polar(),
        config.polar_geometry(),
        config.polar_angle_map(),
    ) else {
        return;
    };
    let g = &config.grid;
    let corners = polygon_corners(polar, &config.bottom_x);
    let inner = geometry.inner_radius;
    let rings = |sink: &mut dyn Sink,
                 values: Vec<f64>,
                 color: &Color,
                 width: f32,
                 style: &LineStylePreset,
                 prefix: &str| {
        for (i, value) in values.into_iter().enumerate() {
            let radius = ring_radius(&geometry, &config.left_y, value);
            if radius > inner + 0.5 && radius <= geometry.radius + 0.5 {
                let tag = format!("{prefix}_{i}");
                stroke_ring(
                    sink,
                    Slot::Below,
                    &geometry,
                    &map,
                    corners,
                    radius,
                    &StrokeStyle {
                        width,
                        color: *color,
                        dash: style.pattern(),
                        tag: &tag,
                    },
                );
            }
        }
    };
    let spokes = |sink: &mut dyn Sink,
                  values: Vec<f64>,
                  color: &Color,
                  width: f32,
                  style: &LineStylePreset,
                  prefix: &str| {
        for ((i, value), drawn) in values.iter().enumerate().zip(drawn_angles(&map, &values)) {
            if !drawn {
                continue;
            }
            let angle = map.screen_angle(*value);
            let tag = format!("{prefix}_{i}");
            let a = point(&geometry, angle, inner);
            let b = point(&geometry, angle, geometry.radius);
            sink.stroke(
                Slot::Below,
                [a.0, a.1],
                [b.0, b.1],
                &StrokeStyle {
                    width,
                    color: *color,
                    dash: style.pattern(),
                    tag: &tag,
                },
            );
        }
    };
    // Minor first so major paints over it, like the rectangular grid.
    if g.show_minor_x {
        spokes(
            sink,
            minor_tick_values_for_axis(
                &config.bottom_x,
                Side::Bottom,
                &data_area_rect(da),
                measure,
            ),
            &g.minor_x_color,
            g.minor_x_width,
            &g.minor_x_style,
            "grid_minor_x",
        );
    }
    if g.show_minor_y {
        rings(
            sink,
            minor_tick_values_for_axis(&config.left_y, Side::Left, &data_area_rect(da), measure),
            &g.minor_y_color,
            g.minor_y_width,
            &g.minor_y_style,
            "grid_minor_y",
        );
    }
    if g.show_major_x {
        spokes(
            sink,
            major_tick_values_for_axis(
                &config.bottom_x,
                Side::Bottom,
                &data_area_rect(da),
                measure,
            ),
            &g.major_x_color,
            g.major_x_width,
            &g.major_x_style,
            "grid_major_x",
        );
    }
    if g.show_major_y {
        rings(
            sink,
            major_tick_values_for_axis(&config.left_y, Side::Left, &data_area_rect(da), measure),
            &g.major_y_color,
            g.major_y_width,
            &g.major_y_style,
            "grid_major_y",
        );
    }
}

/// One tick label's text and extents, in the axis' label format: the text
/// every numeric tick label of every axis family is drawn, measured, hit
/// and exported with. With a [`AxisOptions::unit`] (#273) it prints the
/// shown value of the tick at data value `value`
/// ([`crate::tick::shown_tick_value`]) against the shown range.
pub(crate) fn tick_text(
    axis: &AxisOptions,
    value: f64,
    measure: &dyn MeasureText,
) -> (NumericTickText, TextExtents) {
    let ls = &axis.label_style;
    // A genomic axis inside one segment prints positions (#665).
    #[cfg(feature = "genomic")]
    if let Some(text) = crate::tick::genomic_position_label(axis, value) {
        let metrics = measure.measure_plain(&text, &ls.label_font, ls.font_size);
        return (NumericTickText::Plain(text), metrics);
    }
    let shown = crate::tick::shown_tick_value(axis, value);
    // A logarithmic axis of base 2 or e writes its powers as `2³` or `e²`
    // in the power forms (#820).
    if axis.scale == AxisScale::Logarithmic
        && axis.log_base != crate::config::LogBase::Ten
        && (matches!(ls.format, LabelFormat::Power)
            || matches!(&ls.format, LabelFormat::Auto(auto)
                if auto.notation == crate::format::ExponentNotation::Power))
        && let Some(text) = format_tick_base_power(shown, axis.log_base, ls)
    {
        let metrics = measure.measure_rich(&text);
        return (NumericTickText::Power(text), metrics);
    }
    if matches!(ls.format, LabelFormat::Power) {
        let text = format_tick_power(shown, ls.significant_digits, ls);
        let metrics = measure.measure_rich(&text);
        (NumericTickText::Power(text), metrics)
    } else if let LabelFormat::Auto(auto) = &ls.format
        && auto.notation == crate::format::ExponentNotation::Power
    {
        // The automatic form's exponent ticks typeset as `Power` does
        // (#357); its plain ticks stay plain text.
        let (min, max) = axis.shown_range();
        let written = format_tick_auto(
            shown,
            auto,
            ls.significant_digits,
            &axis.scale,
            effective_major_spacing(axis),
            min,
            max,
        );
        if written.exponent.is_some() {
            let text = format_tick_auto_power(&written, ls);
            let metrics = measure.measure_rich(&text);
            (NumericTickText::Power(text), metrics)
        } else {
            let text = written.mantissa;
            let metrics = measure.measure_plain(&text, &ls.label_font, ls.font_size);
            (NumericTickText::Plain(text), metrics)
        }
    } else {
        let (min, max) = axis.shown_range();
        let text = format_tick_value(
            shown,
            &ls.format,
            ls.significant_digits,
            &axis.scale,
            effective_major_spacing(axis),
            min,
            max,
        );
        let metrics = measure.measure_plain(&text, &ls.label_font, ls.font_size);
        (NumericTickText::Plain(text), metrics)
    }
}

/// The baseline origin of `text` centred on `center`: the one formula the
/// polar labels are placed, boxed and pruned with.
fn centered_origin(center: (f32, f32), m: TextExtents) -> (f32, f32) {
    (
        center.0 - m.width * 0.5,
        center.1 + (m.ascent - m.descent) * 0.5,
    )
}

/// The box of `text` centred on `center` ([`label_rect`] at its origin).
pub(crate) fn centered_rect(center: (f32, f32), m: TextExtents) -> RectF {
    label_rect(centered_origin(center, m), m)
}

/// Place `text` centred on `center`: the label offset fields are read in
/// polar frames (`PolarOptions::angle_label_offset`,
/// `PolarOptions::radius_label_offset`) by the walks, not as screen x / y.
pub(crate) fn place_centered(
    sink: &mut dyn Sink,
    text: TickText<'_>,
    center: (f32, f32),
    m: TextExtents,
    ls: &LabelStyle,
) {
    let placed = PlacedText {
        text: match text {
            TickText::Plain(text) => TextRef::Plain {
                text,
                family: &ls.label_font,
                size: ls.font_size,
                color: ls.color,
            },
            TickText::Power(rt) => TextRef::Rich(rt),
        },
        origin: centered_origin(center, m),
        extents: m,
        rotation: None,
        outline: None,
    };
    sink.text(Slot::Above, &placed);
}

/// The room text keeps from tick labels of font size `label_font` beside
/// it: auto_layout's title gap (#270), half the label font, at least
/// [`LABEL_GAP`](crate::layout::LABEL_GAP). Polar radius labels keep it
/// from the angle labels and ternary edge titles from their labels (#272).
pub(crate) fn label_title_gap(label_font: f32) -> f32 {
    crate::layout::LABEL_GAP.max(0.5 * label_font.max(0.0))
}

/// The outward tick extent of an axis: how far its ticks reach past the
/// line, which is where its labels start.
pub(crate) fn outward_tick(axis: &AxisOptions) -> f32 {
    match axis.tick {
        TickVisibility::None | TickVisibility::Inside => 0.0,
        TickVisibility::Outside | TickVisibility::Both => axis.major_tick_length.max(0.0),
    }
}

/// The polar chrome above the data: the angle axis (`bottom_x`) as the outer
/// ring with its ticks, its labels, then the radius axis (`left_y`) as the
/// ray at the radial label angle with its ticks and labels.
pub(crate) fn emit_polar_axes(
    config: &Config,
    da: &DataArea,
    measure: &dyn MeasureText,
    sink: &mut dyn Sink,
) {
    emit_polar_ring(config, da, measure, sink);
    emit_polar_angle_labels(config, da, measure, sink);
    emit_polar_radius_strokes(config, da, measure, sink);
    emit_polar_radius_labels(config, da, measure, sink);
}

/// The outer ring and its ticks: the data boundary, which no element owns
/// (the angle axis is not selectable).
fn emit_polar_ring(config: &Config, da: &DataArea, measure: &dyn MeasureText, sink: &mut dyn Sink) {
    let (Some(polar), Some(geometry), Some(map)) = (
        config.polar(),
        config.polar_geometry(),
        config.polar_angle_map(),
    ) else {
        return;
    };
    let axis = &config.bottom_x;
    let dash = axis.line_style.pattern();
    if axis.line_visible {
        stroke_ring(
            sink,
            Slot::Above,
            &geometry,
            &map,
            polygon_corners(polar, axis),
            geometry.radius,
            &StrokeStyle {
                width: axis.line_width,
                color: axis.line_color,
                dash,
                tag: "axis_bottom",
            },
        );
    }
    let majors = major_tick_values_for_axis(axis, Side::Bottom, &data_area_rect(da), measure);
    let minors = minor_tick_values_for_axis(axis, Side::Bottom, &data_area_rect(da), measure);
    if axis.tick != TickVisibility::None {
        // A major is compared with the earlier majors, a minor with the
        // earlier minors.
        let drawn = drawn_angles(&map, &majors).chain(drawn_angles(&map, &minors));
        for ((i, (value, length)), drawn) in majors
            .iter()
            .map(|v| (*v, axis.major_tick_length))
            .chain(minors.iter().map(|v| (*v, axis.minor_tick_length)))
            .enumerate()
            .zip(drawn)
        {
            if !drawn {
                continue;
            }
            let angle = map.screen_angle(value);
            // Past the rings docked outside the chart (#666).
            let edge = geometry.radius + config.docked_ring_band();
            let (inside, outside) = match axis.tick {
                TickVisibility::None => continue,
                TickVisibility::Outside => (edge, edge + length),
                TickVisibility::Inside => (edge - length, edge),
                TickVisibility::Both => (edge - length, edge + length),
            };
            let tag = format!("tick_bottom_{i}");
            let a = point(&geometry, angle, inside);
            let b = point(&geometry, angle, outside);
            sink.stroke(
                Slot::Above,
                [a.0, a.1],
                [b.0, b.1],
                &StrokeStyle {
                    width: axis.line_width,
                    color: axis.line_color,
                    dash,
                    tag: &tag,
                },
            );
        }
    }
}

/// The box of everything a polar chart draws around its disc: the outer
/// ring (or the sector's arc) with the angle axis' outward ticks, the angle
/// and radius labels, and the radius axis' ray and ticks, whether or not
/// the ring itself is stroked. `None` when the chart is not polar.
fn polar_chrome_bounds(config: &Config, measure: &dyn MeasureText) -> Option<RectF> {
    let (Some(polar), Some(geometry), Some(map)) = (
        config.polar(),
        config.polar_geometry(),
        config.polar_angle_map(),
    ) else {
        return None;
    };
    let da = config.data_area().ok()?;
    let mut bounds: Option<RectF> = None;
    let mut grow = |part: crate::sink::DrawnPart| {
        let r = part.extent();
        bounds = Some(bounds.map_or(r, |b| crate::sink::union(b, r)));
    };
    let mut parts = crate::sink::Parts(&mut grow);
    stroke_ring(
        &mut parts,
        Slot::Above,
        &geometry,
        &map,
        polygon_corners(polar, &config.bottom_x),
        geometry.radius + config.docked_ring_band() + outward_tick(&config.bottom_x),
        &StrokeStyle {
            width: 0.0,
            color: Color::BLACK,
            dash: &[],
            tag: "polar_bounds",
        },
    );
    emit_polar_angle_labels(config, &da, measure, &mut parts);
    emit_polar_radius_strokes(config, &da, measure, &mut parts);
    emit_polar_radius_labels(config, &da, measure, &mut parts);
    bounds
}

/// Where a polar chart's axis title on `side` goes (#272): `base` is the
/// band placement the title would have without its offsets
/// ([`axis_title_placement`](crate::layout::axis_title_placement)), and the
/// result is the move that puts it beside the disc instead, the title gap
/// past everything drawn around the disc ([`polar_chrome_bounds`]): the
/// radius axis' title (`Side::Left`) left of it and centred on it, the
/// angle axis' title (`Side::Bottom`) below it and centred on it. The
/// caller adds the move to the placement with the offsets, so a drag moves
/// the title as it does on a rectangular chart. The gap is the title gap
/// of the larger of the two axes' label fonts. `None` when the chart is not
/// polar or for another side.
pub(crate) fn polar_title_shift(
    config: &Config,
    side: &Side,
    base: &crate::layout::TitlePlacement,
    extents: TextExtents,
    measure: &dyn MeasureText,
) -> Option<(f32, f32)> {
    let bounds = polar_chrome_bounds(config, measure)?;
    let font = config
        .left_y
        .label_style
        .font_size
        .max(config.bottom_x.label_style.font_size);
    let gap = label_title_gap(font);
    match side {
        Side::Left => {
            // The left title turns about its centre, which is the centre of
            // its box: `height` across, `width` along.
            let center = base.rotation_center;
            let to = (
                bounds.x - gap - extents.height() * 0.5,
                bounds.y + bounds.height * 0.5,
            );
            Some((to.0 - center.0, to.1 - center.1))
        }
        Side::Bottom => {
            let top = base.origin.1 - extents.ascent;
            let left = base.origin.0;
            let to = (
                bounds.x + bounds.width * 0.5 - extents.width * 0.5,
                bounds.y + bounds.height + gap,
            );
            Some((to.0 - left, to.1 - top))
        }
        Side::Top | Side::Right => None,
    }
}

/// The angle axis' tick labels (`Element::AxisLabel(Side::Bottom)`).
pub(crate) fn emit_polar_angle_labels(
    config: &Config,
    da: &DataArea,
    measure: &dyn MeasureText,
    sink: &mut dyn Sink,
) {
    let (Some(geometry), Some(map)) = (config.polar_geometry(), config.polar_angle_map()) else {
        return;
    };
    let axis = &config.bottom_x;
    let majors = major_tick_values_for_axis(axis, Side::Bottom, &data_area_rect(da), measure);
    let ls = &axis.label_style;
    each_angle_label(
        &map,
        &angle_label_geometry(config, geometry),
        axis,
        &majors,
        measure,
        |_, text, center, m| {
            place_centered(sink, text, center, m, ls);
        },
    );
}

/// One category's angle label (`Element::CategoryLabel`, #309): the label
/// of category `wanted` (its index in `bottom_x.categories`) as
/// [`emit_polar_angle_labels`] places it; nothing when the chart is not
/// polar or its label is not drawn (hidden, thinned, empty or past the
/// categories).
pub(crate) fn emit_polar_category_label(
    config: &Config,
    da: &DataArea,
    wanted: usize,
    measure: &dyn MeasureText,
    sink: &mut dyn Sink,
) {
    let (Some(geometry), Some(map)) = (config.polar_geometry(), config.polar_angle_map()) else {
        return;
    };
    let axis = &config.bottom_x;
    let majors = major_tick_values_for_axis(axis, Side::Bottom, &data_area_rect(da), measure);
    let ls = &axis.label_style;
    each_angle_label(
        &map,
        &angle_label_geometry(config, geometry),
        axis,
        &majors,
        measure,
        |category, text, center, m| {
            if category == Some(wanted) {
                place_centered(sink, text, center, m, ls);
            }
        },
    );
}

/// The ring the angle labels of a polar chart start from (#309), drawn as
/// the selection's dashed circle and grabbed to move the labels together:
/// its centre and its radius, the ring plus the outward ticks, the label
/// gap and the shared radial offset, where each label's box begins before
/// its own offset. `None` when the chart is not polar or the angle labels
/// are hidden.
pub(crate) fn polar_angle_label_ring(config: &Config) -> Option<([f32; 2], f32)> {
    let geometry = config.polar_geometry()?;
    let axis = &config.bottom_x;
    let ls = &axis.label_style;
    if !(ls.visible && ls.label_visible) {
        return None;
    }
    // Past the rings docked outside the chart (#666).
    let radius = geometry.radius
        + config.docked_ring_band()
        + outward_tick(axis)
        + 4.0
        + PolarOptions::angle_label_offset(ls);
    Some((geometry.center, radius.max(0.0)))
}

/// The radius axis' ray and ticks (`Element::Axis(Side::Left)`), from the
/// walk [`each_radius_axis_stroke`] reports.
pub(crate) fn emit_polar_radius_strokes(
    config: &Config,
    da: &DataArea,
    measure: &dyn MeasureText,
    sink: &mut dyn Sink,
) {
    let (Some(polar), Some(geometry)) = (config.polar(), config.polar_geometry()) else {
        return;
    };
    let axis = &config.left_y;
    let majors = major_tick_values_for_axis(axis, Side::Left, &data_area_rect(da), measure);
    let dash = axis.line_style.pattern();
    each_radius_axis_stroke(
        polar,
        &geometry,
        axis,
        da,
        measure,
        &majors,
        |tick, a, b| {
            let tag = match tick {
                None => "axis_left".to_string(),
                Some(i) => format!("tick_left_{i}"),
            };
            sink.stroke(
                Slot::Above,
                [a.0, a.1],
                [b.0, b.1],
                &StrokeStyle {
                    width: axis.line_width,
                    color: axis.line_color,
                    dash,
                    tag: &tag,
                },
            );
        },
    );
}

/// The radius axis' tick labels (`Element::AxisLabel(Side::Left)`).
pub(crate) fn emit_polar_radius_labels(
    config: &Config,
    da: &DataArea,
    measure: &dyn MeasureText,
    sink: &mut dyn Sink,
) {
    let Some(polar) = config.polar() else {
        return;
    };
    let ls = &config.left_y.label_style;
    radius_label_walk(config, polar, da, measure, true, |text, center, m, _| {
        place_centered(sink, text.as_tick_text(), center, m, ls);
    });
}

/// The radius labels as [`emit_polar_radius_labels`] places them for the
/// ray and skip count of `polar` (the chart's own, or one the layout
/// tries, #417): `place` gets each drawn label's text, centre, extents and
/// its ring's radius. With `clear_angle_labels` off a label does not make
/// way for the angle labels (#272), which the layout's first pass over
/// every candidate ray skips.
fn radius_label_walk(
    config: &Config,
    polar: &PolarOptions,
    da: &DataArea,
    measure: &dyn MeasureText,
    clear_angle_labels: bool,
    place: impl FnMut(&NumericTickText, (f32, f32), TextExtents, f32),
) {
    let Some(geometry) = config.polar_geometry() else {
        return;
    };
    let axis = &config.left_y;
    let majors = major_tick_values_for_axis(axis, Side::Left, &data_area_rect(da), measure);
    // The angle labels the radius labels keep their distance from (#272):
    // the ones `emit_polar_angle_labels` draws, from the same walk.
    let map = config.polar_angle_map().filter(|_| clear_angle_labels);
    let angle_majors = map
        .map(|_| {
            major_tick_values_for_axis(&config.bottom_x, Side::Bottom, &data_area_rect(da), measure)
        })
        .unwrap_or_default();
    // Walked once (#589): the boxes of the labels the stride keeps, a
    // scratch list every radius label's clearance reads, dropped when the
    // walk returns. Walking the angle labels again for each radius label
    // and each of its moves measured every angle label each time.
    let mut kept_angle_boxes: Vec<RectF> = Vec::new();
    if let Some(map) = &map {
        each_angle_label(
            map,
            &angle_label_geometry(config, geometry),
            &config.bottom_x,
            &angle_majors,
            measure,
            |_, _, center, m| kept_angle_boxes.push(centered_rect(center, m)),
        );
    }
    let angle_boxes = |each: &mut dyn FnMut(RectF)| kept_angle_boxes.iter().copied().for_each(each);
    each_radius_label(
        polar,
        &geometry,
        axis,
        &majors,
        measure,
        &angle_boxes,
        place,
    );
}

// ───── The radius labels' ray over polar bars (#417) ─────
//
// A chart whose ray is not stored gets one from the layout: the ray between
// two category slots where the fewest radius labels sit over the drawn
// wedges, and the count of innermost labels that still would. The renderer
// gathers each row's drawn stack on the GPU and hands the rows here once,
// from the mapped readback; nothing per row is kept (rules 1 and 2).

/// One row of a polar chart's category bars as the layout reads it from
/// the GPU (#417): the lowest and highest category position its group's
/// members draw at, and the lowest and highest value its stack (or group)
/// reaches, zero included. Only drawn bars count: a missing, non-finite or
/// zero value draws nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PolarBarRow {
    pub positions: [f64; 2],
    pub values: [f64; 2],
}

/// The ray the layout chooses for the radius labels and how many of the
/// innermost drawn labels it skips (#417): what it writes into
/// [`PolarOptions::radial_label_angle_degrees`] and
/// [`PolarOptions::radius_labels_skipped`] when they are `None`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadialLabelRay {
    pub angle_degrees: f64,
    pub skipped: u32,
}

/// The pixels a label box keeps from a wedge.
const RAY_LABEL_CLEARANCE: f32 = 2.0;

/// The polar footprint of `rect` around `center`: its nearest and farthest
/// distance and, unless it holds the centre, the screen angles (radians,
/// counter-clockwise with y up) it spans as `(start, span)`.
fn polar_footprint(rect: RectF, center: [f32; 2]) -> (f32, f32, Option<(f64, f64)>) {
    let (x0, y0) = (rect.x - center[0], rect.y - center[1]);
    let (x1, y1) = (x0 + rect.width, y0 + rect.height);
    let near_x = 0.0f32.clamp(x0, x1);
    let near_y = 0.0f32.clamp(y0, y1);
    let near = near_x.hypot(near_y);
    let corners = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)];
    let far = corners
        .iter()
        .map(|(x, y)| x.hypot(*y))
        .fold(0.0f32, f32::max);
    if near <= 0.0 {
        return (0.0, far, None);
    }
    // A convex box clear of the centre spans its corners' angles, all
    // within half a turn of its own centre's.
    let mid = f64::from(-(y0 + y1) * 0.5).atan2(f64::from((x0 + x1) * 0.5));
    let (mut lo, mut hi) = (0.0f64, 0.0f64);
    for (x, y) in corners {
        let a = f64::from(-y).atan2(f64::from(x));
        let d = (a - mid + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
            - std::f64::consts::PI;
        lo = lo.min(d);
        hi = hi.max(d);
    }
    (near, far, Some((mid + lo, hi - lo)))
}

/// Whether the angle intervals `(start, span)` meet on the circle.
fn arcs_meet(a: (f64, f64), b: (f64, f64)) -> bool {
    use std::f64::consts::TAU;
    if a.1 >= TAU || b.1 >= TAU {
        return true;
    }
    let d = (b.0 - a.0).rem_euclid(TAU);
    d <= a.1 || d + b.1 >= TAU
}

/// The wedge `row` draws on `config`'s polar chart, `(start, span)` in
/// screen radians and its inner and outer radius in pixels, or `None` when
/// it draws nothing: the slot of its positions, the centred `width_ratio`
/// share of it, between the radii of its values.
fn row_wedge(
    geometry: &PolarGeometry,
    map: &AngleMap,
    axis: &AxisOptions,
    width_ratio: f32,
    row: PolarBarRow,
) -> Option<((f64, f64), f32, f32)> {
    let [p0, p1] = row.positions;
    let [v0, v1] = row.values;
    if !(p0.is_finite() && p1.is_finite() && v0.is_finite() && v1.is_finite()) || v0 == v1 {
        return None;
    }
    let a0 = map.screen_angle(p0 - 0.5);
    let a1 = map.screen_angle(p0 + 0.5);
    let slot = (a1 - a0).abs();
    let share = slot * f64::from(width_ratio.clamp(0.0, 1.0));
    let lo = a0.min(a1) + (slot - share) * 0.5;
    // A row whose members sit at different positions spans all of them.
    let extra = (map.screen_angle(p1) - map.screen_angle(p0)).abs();
    let start = if map.direction() < 0.0 {
        lo - extra
    } else {
        lo
    };
    let inner = geometry.inner_radius;
    let r0 = ring_radius(geometry, axis, v0).max(inner);
    let r1 = ring_radius(geometry, axis, v1).max(inner);
    let (r_in, r_out) = (r0.min(r1), r0.max(r1));
    (share > 0.0 && r_out > r_in).then_some(((start, share + extra), r_in, r_out))
}

/// Choose the radius labels' ray over polar category bars (#417): among
/// the rays between two adjacent category slots, the one where the fewest
/// drawn radius labels would sit over a drawn wedge, the nearest to the
/// default ray on a tie, with the count of innermost labels to skip there
/// (every label up to the outermost one over a wedge). A stored ray is
/// kept, and only its skip count is chosen there. `rows` hands over
/// every drawn row (it is walked once per candidate ray and label, from
/// the renderer's readback); `width_ratio` is the share of a slot the bars
/// cover. `None` when the chart is not a polar chart with a categorical
/// angle axis, or no row draws a wedge.
///
/// The cost is one label walk per category plus, per category and label,
/// one pass over the rows: it grows with the square of the categories and
/// is measured in the renderer's tests (rule 10).
pub fn choose_radial_label_ray(
    config: &Config,
    measure: &dyn MeasureText,
    width_ratio: f32,
    rows: &dyn Fn(&mut dyn FnMut(PolarBarRow)),
) -> Option<RadialLabelRay> {
    let polar = config.polar()?;
    let geometry = config.polar_geometry()?;
    let map = config.polar_angle_map()?;
    let n = config.bottom_x.category_count().filter(|n| *n > 0)?;
    let da = config.data_area().ok()?;
    let axis = &config.left_y;
    let wedge = |row| row_wedge(&geometry, &map, axis, width_ratio, row);
    let mut any = false;
    rows(&mut |row| any |= wedge(row).is_some());
    if !any {
        return None;
    }
    // Every label drawn, at the candidate ray.
    let probe = |angle: f64| {
        let mut at = polar.clone();
        at.radial_label_angle_degrees = Some(angle);
        at.radius_labels_skipped = Some(0);
        at.hide_first_radius_label = false;
        at
    };
    // (labels drawn, labels to skip) at `angle`.
    let evaluate = |angle: f64, clear: bool| -> (u32, u32) {
        let at = probe(angle);
        let mut drawn = 0u32;
        let mut blocked = f32::NEG_INFINITY;
        radius_label_walk(config, &at, &da, measure, clear, |_, center, m, radius| {
            drawn += 1;
            let rect = centered_rect(center, m);
            let grown = RectF {
                x: rect.x - RAY_LABEL_CLEARANCE,
                y: rect.y - RAY_LABEL_CLEARANCE,
                width: rect.width + 2.0 * RAY_LABEL_CLEARANCE,
                height: rect.height + 2.0 * RAY_LABEL_CLEARANCE,
            };
            let (near, far, arc) = polar_footprint(grown, geometry.center);
            let mut over = false;
            rows(&mut |row| {
                if over {
                    return;
                }
                if let Some((span, r_in, r_out)) = wedge(row) {
                    over = near < r_out && far > r_in && arc.is_none_or(|arc| arcs_meet(arc, span));
                }
            });
            if over {
                blocked = blocked.max(radius);
            }
        });
        let mut skipped = 0u32;
        if blocked.is_finite() {
            radius_label_walk(config, &at, &da, measure, clear, |_, _, _, radius| {
                skipped += u32::from(radius <= blocked);
            });
        }
        (drawn, skipped)
    };
    let default = crate::polar::DEFAULT_RADIAL_LABEL_ANGLE_DEGREES;
    let distance = |angle: f64| {
        let d = (angle - default).rem_euclid(360.0);
        d.min(360.0 - d)
    };
    // A stored ray is kept: only its skip count is chosen.
    if let Some(angle) = polar.radial_label_angle_degrees {
        let (_, skipped) = evaluate(angle, true);
        return Some(RadialLabelRay {
            angle_degrees: angle,
            skipped,
        });
    }
    let mut best: Option<(u32, f64, f64)> = None;
    for k in 0..n {
        let position = k as f64 + 0.5;
        if !map.contains(position) {
            continue;
        }
        let angle = map.screen_angle(position).to_degrees().rem_euclid(360.0);
        let (drawn, skipped) = evaluate(angle, false);
        let kept = drawn.saturating_sub(skipped);
        let better = match best {
            None => true,
            Some((best_kept, _, best_distance)) => {
                kept > best_kept || (kept == best_kept && distance(angle) < best_distance)
            }
        };
        if better {
            best = Some((kept, angle, distance(angle)));
        }
    }
    let (_, angle, _) = best?;
    // The chosen ray's labels as they are drawn, making way for the angle
    // labels.
    let (_, skipped) = evaluate(angle, true);
    Some(RadialLabelRay {
        angle_degrees: angle,
        skipped,
    })
}

/// How far `rect` moves along the unit vector `toward` so that it keeps
/// `gap` from every box `boxes` reports: 0 when it already does. Each box
/// it meets is passed on the side the move reaches first, and a box once
/// passed stays passed (the move only goes one way), so the walk ends after
/// at most one pass more than there are boxes.
fn clearance_along(
    rect: RectF,
    toward: (f32, f32),
    gap: f32,
    boxes: &dyn Fn(&mut dyn FnMut(RectF)),
) -> f32 {
    const EPS: f32 = 1e-4;
    if toward.0.abs() < EPS && toward.1.abs() < EPS {
        return 0.0;
    }
    let mut travel = 0.0f32;
    loop {
        let mut moved = false;
        boxes(&mut |other| {
            let at = RectF {
                x: rect.x + toward.0 * travel,
                y: rect.y + toward.1 * travel,
                ..rect
            };
            let (x0, y0) = (other.x - gap, other.y - gap);
            let (x1, y1) = (other.x + other.width + gap, other.y + other.height + gap);
            let meets = at.x < x1 && at.x + at.width > x0 && at.y < y1 && at.y + at.height > y0;
            if !meets {
                return;
            }
            // The move that clears the box across x, or across y.
            let pass = |lo: f32, hi: f32, start: f32, end: f32, d: f32| {
                if d > EPS {
                    (hi - start) / d
                } else if d < -EPS {
                    (end - lo) / -d
                } else {
                    f32::INFINITY
                }
            };
            let across_x = pass(x0, x1, at.x, at.x + at.width, toward.0);
            let across_y = pass(y0, y1, at.y, at.y + at.height, toward.1);
            let need = across_x.min(across_y);
            if need.is_finite() && need > 0.0 {
                travel += need;
                moved = true;
            }
        });
        if !moved {
            return travel;
        }
    }
}

/// The text of the angle-axis label at `value`, with its extents: the
/// category label of a categorical axis (`None` past its categories), else
/// the value in the axis' label format.
/// Whether the angle axis has a label at `value`: whether
/// [`angle_label_text`] gives one, found without measuring it.
fn has_angle_label(axis: &AxisOptions, value: f64) -> bool {
    axis.categories
        .as_deref()
        .is_none_or(|categories| categories.get(value as usize).is_some())
}

fn angle_label_text<'a>(
    axis: &'a AxisOptions,
    value: f64,
    measure: &dyn MeasureText,
) -> Option<(AngleLabelText<'a>, TextExtents)> {
    let ls = &axis.label_style;
    match axis.categories.as_deref() {
        // A category's rich label (#308) is drawn, and measured, in place
        // of its plain one, as on a straight categorical axis.
        Some(categories) => {
            let category = categories.get(value as usize)?;
            Some(match &category.rich_label {
                Some(rich) => (AngleLabelText::Rich(rich), measure.measure_rich(rich)),
                None => {
                    let label = category.label.as_str();
                    let m = measure.measure_plain(label, &ls.label_font, ls.font_size);
                    (AngleLabelText::Category(label), m)
                }
            })
        }
        None => {
            let (text, m) = tick_text(axis, value, measure);
            Some((AngleLabelText::Numeric(text), m))
        }
    }
}

/// An angle label's text: a category's label or rich label, borrowed, or
/// a formatted value.
enum AngleLabelText<'a> {
    Category(&'a str),
    Rich(&'a crate::text::RichText),
    Numeric(NumericTickText),
}

impl AngleLabelText<'_> {
    fn as_tick_text(&self) -> TickText<'_> {
        match self {
            AngleLabelText::Category(label) => TickText::Plain(label),
            AngleLabelText::Rich(rich) => TickText::Power(rich),
            AngleLabelText::Numeric(text) => text.as_tick_text(),
        }
    }
}

/// The circle the angle labels stand outside: the chart's ring pushed
/// past the rings docked outside it (#666).
fn angle_label_geometry(config: &Config, geometry: PolarGeometry) -> PolarGeometry {
    PolarGeometry {
        radius: geometry.radius + config.docked_ring_band(),
        ..geometry
    }
}

/// The angle axis' tick labels as [`emit_polar_angle_labels`] places them: `place`
/// gets each kept label's text, its centre on screen and its extents. A
/// categorical axis' labels are its category labels at the categories (its
/// major ticks); an empty label keeps its slot in the stride and draws
/// nothing.
fn each_angle_label(
    map: &AngleMap,
    geometry: &PolarGeometry,
    axis: &AxisOptions,
    majors: &[f64],
    measure: &dyn MeasureText,
    mut place: impl FnMut(Option<usize>, TickText<'_>, (f32, f32), TextExtents),
) {
    let ls = &axis.label_style;
    if !(ls.visible && ls.label_visible) {
        return;
    }
    let (_, sweep) = sweep(map);
    // Keep every k-th label when the labels would overlap around the
    // ring: the same 1/2/5 stride rule the straight axes use.
    let gap = ls.font_size * 0.5;
    let circumference = (geometry.radius as f64 * sweep.abs()) as f32;
    // A genomic angle axis (#645) names each drawn segment at its
    // midpoint, with the same stride rule.
    // Inside one segment its positions are labelled as numbers are (#665).
    #[cfg(feature = "genomic")]
    if let Some(genomic) = &axis.genomic
        && crate::tick::genomic_position_grid(axis).is_none()
    {
        let names = || {
            genomic
                .labels()
                .filter(|&(_, middle)| map.contains(middle))
                .map(|(name, middle)| {
                    let m = measure.measure_plain(name, &ls.label_font, ls.font_size);
                    (name, middle, m)
                })
        };
        let (total, count) = names().fold((0.0f32, 0usize), |(total, count), (_, _, m)| {
            (total + m.width + gap, count + 1)
        });
        let stride = label_stride(total, count, circumference);
        let band = outward_tick(axis) + 4.0;
        let radial = PolarOptions::angle_label_offset(ls);
        for (name, middle, m) in names().step_by(stride) {
            if name.is_empty() {
                continue;
            }
            let angle = map.screen_angle(middle);
            let (dx, dy) = (angle.cos() as f32, -(angle.sin() as f32));
            let reach = band + dx.abs() * m.width * 0.5 + dy.abs() * m.height() * 0.5;
            place(
                None,
                TickText::Plain(name),
                (
                    geometry.center[0] + dx * (geometry.radius + reach + radial),
                    geometry.center[1] + dy * (geometry.radius + reach + radial),
                ),
                m,
            );
        }
        return;
    }
    let mut total = 0.0f32;
    let mut count = 0usize;
    for (value, drawn) in majors.iter().zip(drawn_angles(map, majors)) {
        if drawn && let Some((_, m)) = angle_label_text(axis, *value, measure) {
            total += m.width + gap;
            count += 1;
        }
    }
    let stride = label_stride(total, count, circumference);
    let band = outward_tick(axis) + 4.0;
    let radial = PolarOptions::angle_label_offset(ls);
    let mut drawn = 0usize;
    for (value, is_drawn) in majors.iter().zip(drawn_angles(map, majors)) {
        // A label the stride drops keeps its place in the count and is not
        // measured again (#589).
        if !is_drawn || !has_angle_label(axis, *value) {
            continue;
        }
        drawn += 1;
        if (drawn - 1) % stride != 0 {
            continue;
        }
        let Some((text, m)) = angle_label_text(axis, *value, measure) else {
            continue;
        };
        let text = text.as_tick_text();
        let empty = match &text {
            TickText::Plain(plain) => plain.is_empty(),
            TickText::Power(rich) => rich.segments.is_empty(),
        };
        if empty {
            continue;
        }
        let angle = map.screen_angle(*value);
        let (dx, dy) = (angle.cos() as f32, -(angle.sin() as f32));
        // The label box sits just outside the ring along the spoke.
        let reach = band + dx.abs() * m.width * 0.5 + dy.abs() * m.height() * 0.5;
        let center = (
            geometry.center[0] + dx * (geometry.radius + reach),
            geometry.center[1] + dy * (geometry.radius + reach),
        );
        // Along the spoke, so every label keeps its distance to the ring,
        // then the category's own offset in its spoke's frame (#309).
        let category = axis.categories.as_deref().map(|_| *value as usize);
        let own = category
            .and_then(|index| axis.categories.as_deref()?.get(index))
            .map_or([0.0, 0.0], |c| c.label_offset);
        let [ox, oy] = crate::polar::spoke_offset_to_screen([dx, dy], own);
        place(
            category,
            text,
            (center.0 + dx * radial + ox, center.1 + dy * radial + oy),
            m,
        );
    }
}

/// The 1/2/5 stride that keeps `count` labels whose widths and gaps sum
/// to `total` round `circumference` without overlap.
fn label_stride(total: f32, count: usize, circumference: f32) -> usize {
    let mut stride = 1usize;
    while count > 0 && total / stride as f32 > circumference.max(1.0) {
        let decade = 10usize.pow(stride.ilog10());
        stride = match stride / decade {
            1 => 2 * decade,
            2 => 5 * decade,
            _ => 10 * decade,
        };
    }
    stride
}

/// The radius axis' tick labels as [`emit_polar_radius_labels`] places them, beside
/// the ray: `place` gets each label's text, centre and extents. A label
/// that would come within the gap of an angle label (`angle_boxes`, the
/// boxes of the drawn angle labels) moves inward along the ray until it
/// keeps the gap (#272); the dragged offset applies after that.
fn each_radius_label(
    polar: &PolarOptions,
    geometry: &PolarGeometry,
    axis: &AxisOptions,
    majors: &[f64],
    measure: &dyn MeasureText,
    angle_boxes: &dyn Fn(&mut dyn FnMut(RectF)),
    mut place: impl FnMut(&NumericTickText, (f32, f32), TextExtents, f32),
) {
    let inner = geometry.inner_radius;
    let ray = polar.ray_degrees().to_radians();
    let [dx, dy] = polar.ray_direction();
    let dir = (dx, dy);
    let [sx, sy] = polar.ray_side();
    let side = (sx, sy);
    let ls = &axis.label_style;
    if !(ls.visible && ls.label_visible) {
        return;
    }
    let offset = polar.radius_label_offset(ls);
    let band = outward_tick(axis) + 4.0;
    // The room a radius label keeps from an angle label.
    let gap = label_title_gap(ls.font_size);
    // Where a label is drawn: beside its tick and half a line inward, then
    // further inward along the ray while it would come within the gap of
    // an angle label (the outermost one, below the angle label on the
    // ray's spoke), then moved by the dragged offset.
    let center = |position: (f32, f32), m: TextExtents| {
        let reach = band + side.0.abs() * m.width * 0.5 + side.1.abs() * m.height() * 0.5;
        let inward = m.height() * 0.5;
        let placed = (
            position.0 + side.0 * reach - dir.0 * inward,
            position.1 + side.1 * reach - dir.1 * inward,
        );
        let clear = clearance_along(centered_rect(placed, m), (-dir.0, -dir.1), gap, angle_boxes);
        (
            placed.0 - dir.0 * clear + offset[0],
            placed.1 - dir.1 * clear + offset[1],
        )
    };
    // Thinned where the drawn boxes collide, so the ray's angle alone does
    // not change which labels stay.
    let labels = prune_numeric_labels(
        axis,
        measure,
        majors,
        |value| point(geometry, ray, ring_radius(geometry, axis, value)),
        |position, m| centered_rect(center(position, m), m),
    );
    let radius_of = |position: (f32, f32)| {
        (position.0 - geometry.center[0]).hypot(position.1 - geometry.center[1])
    };
    let drawn = |radius: f32| radius >= inner - 0.5 && radius <= geometry.radius + 0.5;
    // The innermost drawn labels the chart skips: the first when it hides
    // it (#259), or as many as the layout found over the bars (#417). A
    // label is skipped when fewer than that many drawn labels lie strictly
    // inside it.
    let hidden = polar.hidden_inner_radius_labels() as usize;
    for label in &labels {
        let radius = radius_of(label.position);
        if !drawn(radius) {
            continue;
        }
        if hidden > 0 {
            let inside = labels
                .iter()
                .map(|other| radius_of(other.position))
                .filter(|other| drawn(*other) && *other < radius)
                .count();
            if inside < hidden {
                continue;
            }
        }
        let m = extents(&label.text, ls, measure);
        place(&label.text, center(label.position, m), m, radius);
    }
}

/// Every segment the radius axis is stroked along: the ray from the inner
/// radius to the rim (`None`), then tick `i` across it on the label side
/// (`Some(i)`, majors first).
fn each_radius_axis_stroke(
    polar: &crate::polar::PolarOptions,
    geometry: &crate::polar::PolarGeometry,
    axis: &crate::config::AxisOptions,
    da: &DataArea,
    measure: &dyn MeasureText,
    majors: &[f64],
    mut each: impl FnMut(Option<usize>, (f32, f32), (f32, f32)),
) {
    let inner = geometry.inner_radius;
    let ray = polar.ray_degrees().to_radians();
    // Labels sit on the left of the ray seen from the centre
    // (`PolarOptions::ray_side`).
    let [sx, sy] = polar.ray_side();
    let side = (sx, sy);
    if axis.line_visible {
        each(
            None,
            point(geometry, ray, inner),
            point(geometry, ray, geometry.radius),
        );
    }
    if axis.tick == TickVisibility::None {
        return;
    }
    let minors = minor_tick_values_for_axis(axis, Side::Left, &data_area_rect(da), measure);
    for (i, (value, length)) in majors
        .iter()
        .map(|v| (*v, axis.major_tick_length))
        .chain(minors.iter().map(|v| (*v, axis.minor_tick_length)))
        .enumerate()
    {
        let radius = ring_radius(geometry, axis, value);
        if radius < inner - 0.5 || radius > geometry.radius + 0.5 {
            continue;
        }
        let at = point(geometry, ray, radius);
        let (a, b) = match axis.tick {
            TickVisibility::None => continue,
            TickVisibility::Outside => (0.0, length),
            TickVisibility::Inside => (-length, 0.0),
            TickVisibility::Both => (-length, length),
        };
        each(
            Some(i),
            (at.0 + side.0 * a, at.1 + side.1 * a),
            (at.0 + side.0 * b, at.1 + side.1 * b),
        );
    }
}

fn extents(text: &NumericTickText, ls: &LabelStyle, measure: &dyn MeasureText) -> TextExtents {
    match text {
        NumericTickText::Plain(text) => measure.measure_plain(text, &ls.label_font, ls.font_size),
        NumericTickText::Power(text) => measure.measure_rich(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Element, auto_layout};
    use crate::polar::{AngleUnit, PolarOptions};

    /// A logarithmic axis of base 2 or e writes its powers in the power
    /// forms as `2^k` and `e^k` (#820): the base in the script's base slot
    /// and the exponent in its superscript slot; a value between powers
    /// keeps the decimal power form and the plain formats their text.
    #[test]
    fn log_base_powers_write_their_base() {
        use crate::config::LogBase;
        let text = |axis: &AxisOptions, value: f64| -> (String, String) {
            match tick_text(axis, value, &HalfEm).0 {
                NumericTickText::Power(rich) => {
                    let slot = |k: u8| -> String {
                        rich.segments
                            .iter()
                            .filter(|seg| seg.math_parent.is_some_and(|p| p.slot == k))
                            .map(|seg| seg.text.clone())
                            .collect()
                    };
                    (slot(0), slot(1))
                }
                NumericTickText::Plain(text) => (text, String::new()),
            }
        };
        let mut axis = crate::defaults::config().left_y;
        axis.scale = AxisScale::Logarithmic;
        axis.label_style.format = LabelFormat::Power;
        axis.log_base = LogBase::Two;
        assert_eq!(text(&axis, 8.0), ("2".into(), "3".into()));
        assert_eq!(text(&axis, 0.5), ("2".into(), "-1".into()));
        assert_ne!(text(&axis, 3.0).0, "2", "between powers: not a power of 2");
        axis.log_base = LogBase::E;
        assert_eq!(
            text(&axis, std::f64::consts::E.powi(2)),
            ("e".into(), "2".into())
        );
        axis.log_base = LogBase::Ten;
        assert_eq!(text(&axis, 1000.0), ("10".into(), "3".into()));
        axis.log_base = LogBase::Two;
        axis.label_style.format = LabelFormat::Decimal;
        assert_eq!(text(&axis, 8.0), ("8".into(), String::new()));
    }

    /// Half an em per character, 0.8 em above the baseline and 0.2 below.
    struct HalfEm;
    impl MeasureText for HalfEm {
        fn measure_plain(&self, text: &str, _family: &str, size: f32) -> TextExtents {
            TextExtents {
                width: text.chars().count() as f32 * size * 0.5,
                ascent: size * 0.8,
                descent: size * 0.2,
            }
        }
        fn measure_rich(&self, text: &crate::text::RichText) -> TextExtents {
            let size = text.font_size;
            TextExtents {
                width: text.segments.len() as f32 * size * 0.5,
                ascent: size * 0.8,
                descent: size * 0.2,
            }
        }
    }

    /// The text boxes `element` of `config` draws.
    fn boxes(config: &Config, element: Element) -> Vec<RectF> {
        let mut out = Vec::new();
        crate::select::on_drawn_panel(config, |panel| {
            emit_element(
                panel,
                &element,
                &HalfEm,
                &mut crate::sink::Parts(&mut |part| {
                    if let crate::sink::DrawnPart::Text(r) = part {
                        out.push(r);
                    }
                }),
            );
        });
        out
    }

    /// How far apart `a` and `b` are: the larger of their gaps across x and
    /// across y, negative when they overlap.
    fn apart(a: &RectF, b: &RectF) -> f32 {
        let x = (b.x - (a.x + a.width)).max(a.x - (b.x + b.width));
        let y = (b.y - (a.y + a.height)).max(a.y - (b.y + b.height));
        x.max(y)
    }

    /// A 960 x 640 polar chart of `polar` over the angles `angles` labelled
    /// every `angle_step` in `format` and the radii `0..radius` every
    /// `radius_step`.
    fn polar_chart(
        polar: PolarOptions,
        angles: (f64, f64, f64),
        format: LabelFormat,
        radius: (f64, f64),
    ) -> Config {
        let mut config = crate::defaults::config();
        config.chart_area.0.width = 960;
        config.chart_area.0.height = 640;
        config.bottom_x.min = angles.0;
        config.bottom_x.max = angles.1;
        config.bottom_x.major_spacing = angles.2;
        config.bottom_x.label_style.format = format;
        config.left_y.min = 0.0;
        config.left_y.max = radius.0;
        config.left_y.major_spacing = radius.1;
        config.set_polar(Some(polar));
        config
    }

    /// The spoke test as it was before #589: `value` compared with every
    /// earlier value.
    fn angle_drawn_by_scan(map: &AngleMap, value: f64, earlier: &[f64]) -> bool {
        if !map.contains(value) {
            return false;
        }
        if map.window.is_some() {
            return true;
        }
        let turn = map.values_per_turn();
        !earlier.iter().any(|other| {
            let turns = (value - other) / turn;
            (turns - turns.round()).abs() * turn < 1e-6 * turn.max(1.0)
        })
    }

    /// A polar chart whose angle axis has `n` categories named `0..n`.
    fn rose(n: usize) -> Config {
        let mut config = polar_chart(
            crate::defaults::polar_options(),
            (0.0, 1.0, 1.0),
            crate::defaults::config().bottom_x.label_style.format,
            (1.0, 0.25),
        );
        config.bottom_x.categories = Some(
            (0..n)
                .map(|i| crate::config::Category::new(format!("c{i}"), format!("{i}")))
                .collect(),
        );
        config.grid.show_major_x = true;
        config.bottom_x.tick = TickVisibility::Outside;
        config
    }

    /// #589: which angle ticks draw is found by binary search on ascending
    /// ticks and is what comparing each tick with every earlier one gives:
    /// on category ticks, on numeric ticks whose last value is a turn past
    /// the first, on repeated and descending values, and in a sector.
    #[test]
    fn the_drawn_angles_are_the_ones_the_scan_finds() {
        let categorical = rose(360);
        let numeric = &example_charts()[0].1;
        let sector = example_charts()
            .into_iter()
            .find(|(name, _)| *name == "sector")
            .unwrap()
            .1;
        let lists: [Vec<f64>; 6] = [
            (0..360).map(f64::from).collect(),
            (0..=12).map(|k| f64::from(k) * 30.0).collect(),
            (-24..=36).map(|k| f64::from(k) * 30.0).collect(),
            vec![0.0, 0.0, 90.0, 90.0 + 1e-9, 450.0, 449.9999999, 720.0],
            vec![360.0, 300.0, 0.0, 60.0, -60.0, 420.0, f64::NAN, 60.0],
            vec![],
        ];
        for config in [&categorical, numeric, &sector] {
            let map = config.polar_angle_map().unwrap();
            for values in &lists {
                let expected: Vec<bool> = (0..values.len())
                    .map(|i| angle_drawn_by_scan(&map, values[i], &values[..i]))
                    .collect();
                let drawn: Vec<bool> = drawn_angles(&map, values).collect();
                assert_eq!(drawn, expected, "{values:?}");
            }
        }
        // The twelfth tick of a full circle is on the first one's spoke.
        let map = numeric.polar_angle_map().unwrap();
        let drawn: Vec<bool> = drawn_angles(&map, &lists[1]).collect();
        assert_eq!(drawn.iter().filter(|d| **d).count(), 12);
        assert!(!drawn[12]);
    }

    /// [`HalfEm`], counting the plain texts it measures.
    struct CountingHalfEm(std::cell::Cell<usize>);
    impl MeasureText for CountingHalfEm {
        fn measure_plain(&self, text: &str, family: &str, size: f32) -> TextExtents {
            self.0.set(self.0.get() + 1);
            HalfEm.measure_plain(text, family, size)
        }
        fn measure_rich(&self, text: &crate::text::RichText) -> TextExtents {
            HalfEm.measure_rich(text)
        }
    }

    /// #589: the chrome of a rose measures each category label a constant
    /// number of times, at 3 600 and 36 000 categories, and draws the same
    /// labels. Before, every radius label walked the angle labels again
    /// for each of its moves, each walk measured every label twice, and
    /// each tick was compared with every earlier one: 3 600 categories
    /// took over a hundred times more measures and the square of the
    /// comparisons.
    #[test]
    fn a_rose_measures_each_category_label_a_constant_number_of_times() {
        for n in [3_600usize, 36_000] {
            let config = rose(n);
            let measure = CountingHalfEm(std::cell::Cell::new(0));
            let mut texts = 0usize;
            let mut strokes = 0usize;
            emit_chart_chrome(
                &config,
                &[],
                &measure,
                &mut crate::sink::Parts(&mut |part| match part {
                    crate::sink::DrawnPart::Text(_) => texts += 1,
                    crate::sink::DrawnPart::Segment { .. } => strokes += 1,
                    _ => {}
                }),
                1.0,
            );
            let measured = measure.0.get();
            // Two walks of the angle labels (their own emit and the radius
            // labels' clearance), each measuring every label once to choose
            // the stride and the kept ones once more.
            assert!(
                measured <= 2 * n + 1_000,
                "{n} categories: {measured} measures"
            );
            // Every spoke and every ring tick is still placed: no cap.
            assert!(strokes >= 2 * n, "{n} categories: {strokes} strokes");
            // The stride keeps what fits around the ring.
            assert!(texts > 8 && texts < 400, "{n} categories: {texts} labels");
        }
    }

    // The radius axis prints its unit (#273) through the one numeric label
    // text: `0, 200, …, 1000` on the rings `0, 2, …, 10` of the data.
    #[test]
    fn the_radius_axis_prints_its_unit() {
        let mut plain = polar_chart(
            crate::defaults::polar_options(),
            (0.0, 360.0, 30.0),
            LabelFormat::Degrees,
            (10.0, 2.0),
        );
        plain.left_y.label_style.format = LabelFormat::Decimal;
        plain.left_y.label_style.significant_digits = 1;
        let mut converted = plain.clone();
        converted.left_y.unit = Some(crate::config::AxisUnit::new(100.0, 0.0));
        converted.left_y.major_spacing = 200.0;
        assert_eq!(converted.validate_chart(), Ok(()));
        let (a, b) = (
            boxes(&plain, Element::AxisLabel(Side::Left)),
            boxes(&converted, Element::AxisLabel(Side::Left)),
        );
        assert_eq!(a.len(), b.len());
        assert!(a.len() >= 3, "{a:?}");
        let size = plain.left_y.label_style.font_size;
        let widest = |r: &[RectF]| r.iter().map(|r| r.width).fold(0.0f32, f32::max);
        // "10" against "1000", half an em per character.
        assert_eq!(widest(&a), 2.0 * 0.5 * size);
        assert_eq!(widest(&b), 4.0 * 0.5 * size);
    }

    /// The polar example's scenes and the radar gallery's circular one: an
    /// antenna pattern (ray up through the 90° label), a compass rose (ray
    /// at 45° under its label), a sector in radians, a clockwise heatmap
    /// with a hole, and a radar document with value labels.
    fn example_charts() -> Vec<(&'static str, Config)> {
        use std::f64::consts::PI;
        let degrees = || LabelFormat::Degrees;
        let mut charts = vec![
            (
                "antenna",
                polar_chart(
                    crate::defaults::polar_options(),
                    (0.0, 360.0, 30.0),
                    degrees(),
                    (1.0, 0.25),
                ),
            ),
            (
                "compass",
                polar_chart(
                    PolarOptions {
                        zero_angle_degrees: 90.0,
                        clockwise: true,
                        radial_label_angle_degrees: Some(45.0),
                        ..crate::defaults::polar_options()
                    },
                    (0.0, 360.0, 45.0),
                    degrees(),
                    (3.0, 1.0),
                ),
            ),
            (
                "sector",
                polar_chart(
                    PolarOptions {
                        angle_unit: AngleUnit::Radians,
                        sector: Some([-PI / 2.0, PI / 2.0]),
                        inner_radius_fraction: 0.2,
                        radial_label_angle_degrees: Some(90.0),
                        ..crate::defaults::polar_options()
                    },
                    (-PI / 2.0, PI / 2.0, PI / 4.0),
                    LabelFormat::Radians,
                    (2.0, 0.5),
                ),
            ),
            (
                "heatmap",
                polar_chart(
                    PolarOptions {
                        zero_angle_degrees: 90.0,
                        clockwise: true,
                        inner_radius_fraction: 0.08,
                        radial_label_angle_degrees: Some(90.0),
                        ..crate::defaults::polar_options()
                    },
                    (0.0, 360.0, 30.0),
                    degrees(),
                    (6.0, 1.0),
                ),
            ),
        ];
        let document = crate::radar::RadarChart {
            categories: ["Speed", "Safety", "Size", "Docs", "Tests", "Ergonomics"]
                .into_iter()
                .map(|s| crate::categorical::Category::new(s.to_lowercase(), s))
                .collect(),
            series: vec![crate::legacy::RadarSeries::new(
                "v1",
                "Release 1",
                vec![6., 8., 4., 5., 7., 6.5],
                crate::Color::BLACK,
            )],
            font_size: 18.,
            value_range: Some([0.0, 10.0]),
            labels: crate::radar::RadarLabels::Values,
            ..crate::defaults::radar_chart()
        };
        let (mut radar, _, _) = Config::from_radar(&document);
        radar.chart_area.0.width = 960;
        radar.chart_area.0.height = 640;
        charts.push(("radar", radar));
        charts
    }

    /// Every radius (ring) label keeps the title gap from every angle
    /// (category) label, before and after auto_layout (#272): the 1.00 under
    /// the 90° label, the 3.00 beside the 45° one, the radar's 10 under its
    /// top category.
    #[test]
    fn radius_labels_keep_the_gap_from_the_angle_labels() {
        for (name, chart) in example_charts() {
            for config in [chart.clone(), auto_layout(&chart, &HalfEm)] {
                let radius = boxes(&config, Element::AxisLabel(Side::Left));
                let angle = boxes(&config, Element::AxisLabel(Side::Bottom));
                assert!(radius.len() >= 3 && angle.len() >= 3, "{name}");
                let gap = label_title_gap(config.left_y.label_style.font_size);
                for r in &radius {
                    for a in &angle {
                        assert!(apart(r, a) >= gap - 1e-3, "{name}: {r:?} {a:?}");
                    }
                }
            }
        }
    }

    /// A polar chart's axis titles sit beside its disc (#272): the radius
    /// title the title gap left of everything drawn around the disc, the
    /// angle title the gap below it, both centred on it and clear of every
    /// label, before and after auto_layout, and a title offset moves the
    /// title from there.
    #[test]
    fn polar_titles_sit_the_title_gap_beside_the_disc() {
        for (name, mut chart) in example_charts() {
            for (axis, text) in [
                (&mut chart.bottom_x, "Azimuth"),
                (&mut chart.left_y, "Gain"),
            ] {
                let title = &mut axis.title_option;
                title.visible = true;
                title.text = crate::text::RichText::plain(text, title.text.color, 16.0, "");
            }
            for config in [chart.clone(), auto_layout(&chart, &HalfEm)] {
                let bounds = polar_chrome_bounds(&config, &HalfEm).unwrap();
                let gap = label_title_gap(
                    config
                        .left_y
                        .label_style
                        .font_size
                        .max(config.bottom_x.label_style.font_size),
                );
                let labels: Vec<RectF> = [Side::Left, Side::Bottom]
                    .into_iter()
                    .flat_map(|side| boxes(&config, Element::AxisLabel(side)))
                    .collect();
                let left = boxes(&config, Element::AxisTitle(Side::Left));
                let bottom = boxes(&config, Element::AxisTitle(Side::Bottom));
                let (left, bottom) = (left[0], bottom[0]);
                assert!(
                    (bounds.x - (left.x + left.width) - gap).abs() < 0.5,
                    "{name}: {left:?} beside {bounds:?}"
                );
                assert!(
                    (bottom.y - (bounds.y + bounds.height) - gap).abs() < 0.5,
                    "{name}: {bottom:?} below {bounds:?}"
                );
                let middle = |r: &RectF| (r.x + r.width * 0.5, r.y + r.height * 0.5);
                assert!((middle(&left).1 - middle(&bounds).1).abs() < 0.5, "{name}");
                assert!(
                    (middle(&bottom).0 - middle(&bounds).0).abs() < 0.5,
                    "{name}"
                );
                for label in &labels {
                    assert!(apart(&left, label) >= gap - 1e-3, "{name}: {label:?}");
                    assert!(apart(&bottom, label) >= gap - 1e-3, "{name}: {label:?}");
                }
                // auto_layout writes no title offset on a polar chart.
                assert_eq!(
                    config.left_y.title_option.offset_y,
                    chart.left_y.title_option.offset_y
                );
            }
            let mut moved = chart.clone();
            moved.bottom_x.title_option.offset_x = 7.0;
            moved.bottom_x.title_option.offset_y = -3.0;
            let at = boxes(&chart, Element::AxisTitle(Side::Bottom))[0];
            let to = boxes(&moved, Element::AxisTitle(Side::Bottom))[0];
            assert!((to.x - at.x - 7.0).abs() < 1e-3 && (to.y - at.y + 3.0).abs() < 1e-3);
        }
    }

    /// A colour bar on a polar chart keeps auto_layout's title gap between
    /// its labels and its title, as on a rectangular chart (#270, #272).
    #[test]
    fn a_polar_colorbar_title_keeps_the_title_gap() {
        for polar in [false, true] {
            let mut config = crate::defaults::config();
            config.chart_area.0.width = 1200;
            config.chart_area.0.height = 800;
            if polar {
                config.set_polar(Some(crate::defaults::polar_options()));
            }
            let mut bar = crate::defaults::color_bar_options();
            bar.visible = true;
            bar.gap_px = 24.0;
            bar.thickness_px = 16.0;
            bar.length_frac = 0.6;
            bar.side = Side::Right;
            bar.axis.min = -30.0;
            bar.axis.max = 0.0;
            bar.axis.major_spacing = 5.0;
            bar.axis.label_style.font_size = 18.0;
            bar.axis.tick = TickVisibility::None;
            bar.offset_x = -110.0;
            bar.axis.title_option.visible = true;
            bar.axis.title_option.text =
                crate::text::RichText::plain("Energy (dB)", crate::Color::BLACK, 19.0, "");
            config.colorbar = Some(bar);
            let config = auto_layout(&config, &HalfEm);
            let labels = boxes(&config, Element::ColorBarLabel);
            let title = boxes(&config, Element::ColorBarTitle)[0];
            let right = labels
                .iter()
                .map(|r| r.x + r.width)
                .fold(f32::NEG_INFINITY, f32::max);
            let gap = label_title_gap(18.0);
            assert!(
                title.x - right >= gap - 1e-3,
                "polar {polar}: {}",
                title.x - right
            );
            assert!(
                title.x - right <= gap + 1.0,
                "polar {polar}: {}",
                title.x - right
            );
        }
    }

    /// `hide_first_radius_label` drops the innermost ring's label and keeps
    /// every other one where it was (#259).
    #[test]
    fn hiding_the_first_radius_label_drops_only_the_innermost() {
        struct Measure;
        impl crate::text::MeasureText for Measure {
            fn measure_plain(
                &self,
                text: &str,
                _family: &str,
                size: f32,
            ) -> crate::text::TextExtents {
                crate::text::TextExtents {
                    width: text.chars().count() as f32 * size * 0.5,
                    ascent: size * 0.8,
                    descent: size * 0.2,
                }
            }
            fn measure_rich(&self, _text: &crate::text::RichText) -> crate::text::TextExtents {
                TextExtents {
                    width: 0.0,
                    ascent: 0.0,
                    descent: 0.0,
                }
            }
        }
        let labels = |config: &Config| {
            let da = config.data_area().unwrap();
            let mut rects = Vec::new();
            let mut each = |part: crate::sink::DrawnPart| {
                if let crate::sink::DrawnPart::Text(rect) = part {
                    rects.push(rect);
                }
            };
            emit_polar_radius_labels(config, &da, &Measure, &mut crate::sink::Parts(&mut each));
            rects
        };
        let mut config = crate::defaults::config();
        config.bottom_x.min = 0.0;
        config.bottom_x.max = 360.0;
        config.left_y.min = 0.0;
        config.left_y.max = 10.0;
        config.set_polar(Some(crate::defaults::polar_options()));
        let all = labels(&config);
        assert!(all.len() >= 3, "{all:?}");
        let mut hidden = config.clone();
        hidden.polar_mut().unwrap().hide_first_radius_label = true;
        let kept = labels(&hidden);
        assert_eq!(kept.len(), all.len() - 1);
        let center = config.polar_geometry().unwrap().center;
        let distance = |r: &crate::layout::RectF| {
            (r.x + r.width * 0.5 - center[0]).hypot(r.y + r.height * 0.5 - center[1])
        };
        let innermost = all
            .iter()
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            .unwrap();
        assert!(!kept.contains(innermost));
        assert!(kept.iter().all(|r| all.contains(r)));
    }
}

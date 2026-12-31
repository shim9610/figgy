//! Where the chart's chrome goes (#160): the grid, the axes with their
//! ticks and labels, the colourbar's axis and labels, and the titles and
//! legend through [`crate::select::emit_element`], placed into a
//! [`Sink`] in the chart frame. Tick planning, formatting and label pruning
//! live here, measured through [`MeasureText`](crate::MeasureText); a renderer paints what the
//! sink receives, and selection, hit testing and drag containment read the
//! same placement under any measure.
//!
//! Public for the renderer crate, which paints it; not a host API, and with
//! no compatibility promise.

use crate::config::{
    AxisOptions, AxisScale, Config, LabelClearanceMode, LabelStyle, TickVisibility,
};
use crate::format::LabelFormat;
use crate::layout::{
    DataArea, Element, RectF, Side, axis_anchor, axis_offset, label_origin, label_rect,
    point_on_rect_side, visible_colorbar_rect,
};
use crate::select::emit_element;
use crate::sink::{PlacedText, Sink, Slot, StrokeStyle, TextRef};
use crate::text::{MeasureText, RichSegment, RichText, TextAlign, TextExtents};

mod tick_plan;
pub mod time;
pub use tick_plan::*;
use time::TimestampTickPlan;
mod grid;
pub use grid::*;
mod line;
pub use line::*;
mod tick_labels;
pub use tick_labels::*;
mod tick_format;
pub use tick_format::*;
mod side_tag;
pub(crate) use side_tag::*;
mod size_legend;
pub(crate) use size_legend::{MARKER_OUTLINE_WIDTH_PX, base_shape as marker_base_shape};
pub use size_legend::{
    MARKER_SHAPE_SCALE, MARKER_STAR_SCALE, emit_map_size_legend, emit_size_legend,
    size_legend_bounds, size_legend_hit, size_legend_markers, size_legend_selection_box,
};
mod box3d;
pub(crate) use box3d::box_label_reach as box3d_label_reach;
mod parallel;
mod polar;
pub(crate) use polar::polar_angle_label_ring;
pub use polar::{PolarBarRow, RadialLabelRay, choose_radial_label_ray};
pub(crate) use polar::{label_title_gap, polar_title_shift};
#[cfg(test)]
mod cross_place_tests;
#[cfg(test)]
mod extra_ticks_tests;
#[cfg(all(test, feature = "genomic"))]
mod genomic_ticks_tests;
#[cfg(test)]
mod size_legend_tests;
mod ternary;
pub(crate) use ternary::ternary_label_reach;

/// Place every decoration of `config` into `sink`: the grid below the data,
/// then above it the axes with their ticks and labels, the colourbar, the
/// axis titles, the chart title and the legend. The font policy is the
/// text twin of the stroke strategy: sketch mode forces the bundled
/// handwritten face (with per-character fallback for glyphs it lacks),
/// threaded through every measure and placement so layout and raster always
/// agree. The elements the model places go through
/// [`emit_element`], with the renderer's measure. `scale` is the display or
/// export scale `config`'s pixel values carry (1 for a config drawn as
/// stored): a broken axis snaps its piece frames to whole logical pixels
/// through it (#205), and nothing else reads it.
///
/// Each of the four axes is planned once ([`timestamp_tick_plan`], #444):
/// the grid, the axis' ticks and labels, and the labels of the axes across
/// it read that plan. Returns whether each axis, in [`CHART_SIDES`] order,
/// has a timestamp plan, which decides the tick warnings
/// ([`timestamp_plan_sides`]); all `false` without a data area.
pub fn emit_chart_chrome(
    config: &Config,
    series: &[crate::data_config::SeriesConfig],
    measure: &dyn MeasureText,
    sink: &mut dyn Sink,
    scale: f32,
) -> [bool; 4] {
    // The chart's own fill, under everything it draws (#265).
    if let Some(fill) = config.background {
        sink.rect(
            Slot::Below,
            RectF::from_rect(&config.chart_area.0),
            Some(fill),
            None,
        );
    }
    let Ok(da) = config.data_area() else {
        return [false; 4];
    };
    // The Cartesian walks take the plot rectangle.
    let plot = data_area_rect(&da);
    let drawn = CHART_SIDES.map(|side| drawn_axis(config, &side));
    let axis_of = |side: &Side| drawn[side_index(side)].as_ref();
    // The one plan of each axis in this pass, in `CHART_SIDES` order.
    let plans = CHART_SIDES.map(|side| timestamp_tick_plan(axis_of(&side), side, &plot, measure));
    let plan_of = |side: &Side| plans[side_index(side)].as_ref();

    if config.polar().is_some() {
        polar::emit_polar_grid(config, &da, measure, sink);
        // The angle axis is the outer ring, the radius axis the labelled
        // ray; the top and right axes are not drawn.
        polar::emit_polar_axes(config, &da, measure, sink);
    } else if config.ternary().is_some() {
        // The triangle's edges are the three components' axes; the top
        // axis is not drawn.
        ternary::emit_ternary_grid(config, &da, measure, sink);
        ternary::emit_ternary_axes(config, &da, measure, sink);
    } else if config.view_3d().is_some() {
        // The box's back panes carry the grid and three of its edges the
        // x, y and z axes; the top axis is not drawn.
        box3d::emit_box_grid(config, &da, measure, sink);
        box3d::emit_box_axes(config, &da, measure, sink);
    } else if config.parallel().is_some() {
        // The category axes name the parallel axes; each parallel axis
        // draws its own line, ticks and labels at its category. No grid:
        // the axes are the structure, and `left_y` is the normalized band,
        // not drawn (#141).
        // The names may sit above the plot (`names_on_top`, #357): the
        // bottom axis then draws its line and ticks at the bottom and its
        // labels at the top.
        let names = parallel::names_side(config);
        for (axis, side) in [(&config.top_x, Side::Top), (&config.bottom_x, Side::Bottom)] {
            let cross = crate::layout::axis_cross(config, &side);
            if side == Side::Bottom && names != Side::Bottom {
                let plan = plan_of(&side);
                emit_axis_strokes(axis, side, &plot, cross, None, plan, sink, scale);
                emit_axis_tick_labels(axis, names.clone(), &plot, measure, sink);
                continue;
            }
            let plan = plan_of(&side);
            emit_axis(
                axis,
                side,
                &plot,
                cross,
                None,
                [None, None],
                plan,
                measure,
                sink,
                scale,
            );
        }
        parallel::emit_parallel_axes(config, &da, measure, sink);
    } else {
        // The plot's own fill, under the grid (#203).
        if let Some(fill) = config.plot_background {
            sink.rect(crate::sink::Slot::Below, plot, Some(fill), None);
        }
        emit_grid(
            config,
            &plot,
            [plan_of(&Side::Bottom), plan_of(&Side::Left)],
            sink,
            scale,
        );
        for side in CHART_SIDES {
            let cross = crate::layout::axis_cross(config, &side);
            let across = across_axis(config, &side);
            let corners = corner_axes(config, &side, axis_of, plan_of);
            let plan = plan_of(&side);
            if let Some(rows) = genomic_row_axes(config, &side, axis_of(&side)) {
                for (row, cross) in rows {
                    emit_axis(
                        &row,
                        side.clone(),
                        &plot,
                        cross,
                        across,
                        corners,
                        None,
                        measure,
                        sink,
                        scale,
                    );
                }
                continue;
            }
            emit_axis(
                axis_of(&side),
                side,
                &plot,
                cross,
                across,
                corners,
                plan,
                measure,
                sink,
                scale,
            );
        }
        // The category group headers past the x axes' labels (#203).
        for side in [Side::Top, Side::Bottom] {
            emit_part_of(
                config,
                &Element::CategoryGroupLabel(side),
                measure,
                sink,
                scale,
            );
        }
    }

    emit_colorbar(config, measure, sink);

    for side in [Side::Top, Side::Bottom, Side::Left, Side::Right] {
        emit_element(config, &Element::AxisTitle(side), measure, sink);
    }
    emit_element(config, &Element::ChartTitle, measure, sink);
    crate::select::emit_legend(config, measure, sink, scale);
    // The size legend reads its series' size map (#798).
    emit_size_legend(config, series, None, measure, sink, scale);
    plans.each_ref().map(Option::is_some)
}

/// The four sides of a chart in the order [`emit_chart_chrome`] reports
/// its axes' timestamp plans.
pub const CHART_SIDES: [Side; 4] = [Side::Top, Side::Bottom, Side::Left, Side::Right];

/// The index of `side` in [`CHART_SIDES`].
pub fn side_index(side: &Side) -> usize {
    match side {
        Side::Top => 0,
        Side::Bottom => 1,
        Side::Left => 2,
        Side::Right => 3,
    }
}

/// Whether each axis of `config`, in [`CHART_SIDES`] order, has a timestamp
/// plan ([`timestamp_tick_plan`]) on `plot`. Whether a plan exists does not
/// depend on the measure or the axis length, only on the axis' range, scale
/// and label format, so any measure answers it; the renderer reads it from
/// the chrome pass it draws ([`emit_chart_chrome`]) where it has one.
pub fn timestamp_plan_sides(config: &Config, plot: &RectF, measure: &dyn MeasureText) -> [bool; 4] {
    CHART_SIDES.map(|side| {
        let axis = match side {
            Side::Top => &config.top_x,
            Side::Bottom => &config.bottom_x,
            Side::Left => &config.left_y,
            Side::Right => &config.right_y,
        };
        timestamp_tick_plan(axis, side, plot, measure).is_some()
    })
}

/// The axis on `side` as the chrome draws it: a top or right axis with
/// its partner's cuts ([`crate::layout::mirrored_breaks`], #200), every
/// other axis as it is.
pub(crate) fn drawn_axis<'a>(config: &'a Config, side: &Side) -> std::borrow::Cow<'a, AxisOptions> {
    let (axis, partner) = match side {
        Side::Top => (&config.top_x, Some(&config.bottom_x)),
        Side::Bottom => (&config.bottom_x, None),
        Side::Left => (&config.left_y, None),
        Side::Right => (&config.right_y, Some(&config.left_y)),
    };
    let mut drawn = match partner.and_then(|partner| crate::layout::mirrored_breaks(axis, partner))
    {
        Some(breaks) => {
            let mut mirrored = axis.clone();
            mirrored.breaks = Some(breaks);
            std::borrow::Cow::Owned(mirrored)
        }
        None => std::borrow::Cow::Borrowed(axis),
    };
    // Tracks docked to this side (#647): the axis' line, ticks and labels
    // are drawn past them, a detached-axis translation the document never
    // stores. An axis crossing the plot (`cross_at`) stays where it
    // crosses.
    let band = docked_shift(config, side, axis);
    if band != 0.0 {
        drawn.to_mut().line_offset += band;
    }
    // A stacked genomic x axis (#668) names its rows on the left axis:
    // row `r` is category `r`, in the axis' own range. Without
    // categories of its own only; the names are the rows', not stored
    // twice.
    #[cfg(feature = "genomic")]
    if *side == Side::Left
        && config.polar().is_none()
        && drawn.categories.is_none()
        && let Some(rows) = config
            .bottom_x
            .genomic
            .as_ref()
            .and_then(|genomic| genomic.rows.as_ref())
    {
        let named: std::sync::Arc<[crate::config::Category]> = rows
            .iter()
            .enumerate()
            .map(|(r, row)| crate::config::Category::new(r.to_string(), row.name.clone()))
            .collect();
        let window = [drawn.min, drawn.max];
        let labelled = drawn.to_mut();
        labelled.categories = Some(named);
        labelled.category_window = Some(window);
    }
    drawn
}

/// The axes of a stacked genomic x axis' rows (#668), each with where it
/// crosses: row `r`'s axis draws the row's segments (its names, or its
/// positions when the view is inside one segment) along the line `y = r`,
/// its ticks and labels on that line.
/// `None` for any other axis, which draws itself.
pub(crate) fn genomic_row_axes<'a>(
    config: &'a Config,
    side: &Side,
    axis: &'a AxisOptions,
) -> Option<impl Iterator<Item = (AxisOptions, Option<f32>)> + 'a> {
    #[cfg(not(feature = "genomic"))]
    {
        let _ = (config, side, axis);
        None::<std::iter::Empty<(AxisOptions, Option<f32>)>>
    }
    #[cfg(feature = "genomic")]
    {
        let genomic = axis.genomic.as_ref()?;
        let rows = genomic.rows.as_ref()?;
        if *side != Side::Bottom || config.polar().is_some() {
            return None;
        }
        Some((0..rows.len()).filter_map(move |r| {
            let mut row = axis.clone();
            row.genomic = Some(genomic.row_axis(r)?);
            row.cross_at = Some(r as f64);
            // Each row's ticks and names stand on its own line.
            row.tick_place = crate::config::AxisPlace::Line;
            row.label_place = crate::config::AxisPlace::Line;
            let cross = crate::layout::axis_cross_at(config, &Side::Bottom, r as f64);
            Some((row, cross))
        }))
    }
}

/// The translation tracks docked to `side` of a rectangular chart give its
/// axis there (#647), in the detached-axis sign of `axis_offset`: outward
/// on every side. Zero without tracks, for an axis crossing the plot and
/// off the rectangular chart.
pub(crate) fn docked_shift(config: &Config, side: &Side, axis: &AxisOptions) -> f32 {
    if !matches!(
        config.coordinates,
        crate::coordinates::Coordinates::Cartesian
    ) || axis.cross_at.is_some()
    {
        return 0.0;
    }
    let band = config.docked_band(side);
    match side {
        Side::Left | Side::Top => -band,
        Side::Right | Side::Bottom => band,
    }
}

/// Place the parts of decoration `element` this module lays out: tick
/// labels and axis strokes of the four axes and the colourbar, in
/// `config`'s chart frame, with the detached-axis offset applied. Each case
/// runs the same emit the raster draws with. Elements placed elsewhere
/// ([`crate::select::emit_element`]) return `false`.
pub fn emit_part_of(
    config: &Config,
    element: &Element,
    measure: &dyn MeasureText,
    sink: &mut dyn Sink,
    scale: f32,
) -> bool {
    let Ok(da) = config.data_area() else {
        return matches!(
            element,
            Element::AxisLabel(_)
                | Element::ColorBarLabel
                | Element::Axis(_)
                | Element::ColorBarAxis
        );
    };
    let drawn = CHART_SIDES.map(|side| drawn_axis(config, &side));
    let axis_of = |side: &Side| drawn[side_index(side)].as_ref();
    match element {
        Element::CategoryLabel(index) => {
            if config.polar().is_some() {
                polar::emit_polar_category_label(config, &da, *index, measure, sink);
            }
        }
        Element::AxisLabel(side) if config.polar().is_some() => match side {
            Side::Bottom => polar::emit_polar_angle_labels(config, &da, measure, sink),
            Side::Left => polar::emit_polar_radius_labels(config, &da, measure, sink),
            Side::Top | Side::Right => {}
        },
        Element::Axis(side) if config.polar().is_some() => {
            // The angle axis is the outer ring, the data boundary: no
            // element owns it.
            if *side == Side::Left {
                polar::emit_polar_radius_strokes(config, &da, measure, sink);
            }
        }
        Element::AxisLabel(side) if config.ternary().is_some() => {
            if let Some(k) = ternary::side_component(side) {
                ternary::emit_ternary_labels(config, &da, k, measure, sink);
            }
        }
        Element::Axis(side) if config.ternary().is_some() => {
            if let Some(k) = ternary::side_component(side) {
                ternary::emit_ternary_axis_strokes(config, &da, k, measure, sink);
            }
        }
        Element::AxisLabel(side) if config.view_3d().is_some() => {
            if let Some(k) = box3d::side_component(side) {
                box3d::emit_box_labels(config, &da, k, measure, sink);
            }
        }
        // A parallel chart's value axes are its parallel axes; `left_y` and
        // `right_y` are not drawn (#141).
        Element::AxisLabel(side) if config.parallel().is_some() => match side {
            Side::Top | Side::Bottom => {
                // `bottom_x` names the axes, on the side `names_on_top`
                // chooses (#357).
                let placed = match side {
                    Side::Bottom => parallel::names_side(config),
                    _ => side.clone(),
                };
                emit_axis_tick_labels(axis_of(side), placed, &data_area_rect(&da), measure, sink);
            }
            Side::Left | Side::Right => {}
        },
        Element::Axis(side) if config.parallel().is_some() => match side {
            Side::Top | Side::Bottom => {
                let plot = data_area_rect(&da);
                let plan = timestamp_tick_plan(axis_of(side), side.clone(), &plot, measure);
                emit_axis_strokes(
                    axis_of(side),
                    side.clone(),
                    &plot,
                    crate::layout::axis_cross(config, side),
                    None,
                    plan.as_ref(),
                    sink,
                    scale,
                );
            }
            Side::Left | Side::Right => {}
        },
        Element::ParallelAxisLabel(i) => {
            parallel::emit_parallel_labels(config, &da, *i, measure, sink);
        }
        // Group headers run along a rectangular chart's categorical x axes
        // (#203).
        Element::CategoryGroupLabel(side)
            if config.polar().is_none()
                && config.ternary().is_none()
                && config.view_3d().is_none()
                && config.parallel().is_none() =>
        {
            tick_labels::emit_category_groups(
                axis_of(side),
                side.clone(),
                &data_area_rect(&da),
                measure,
                sink,
            );
        }
        Element::CategoryGroupLabel(_) => {}
        Element::Axis(side) if config.view_3d().is_some() => {
            if let Some(k) = box3d::side_component(side) {
                box3d::emit_box_axis_strokes(config, &da, k, measure, sink);
            }
        }
        Element::AxisLabel(side) => {
            // This axis and the two across it, each planned once (#444).
            let plot = data_area_rect(&da);
            let plans = CHART_SIDES.map(|s| {
                let needed = s == *side || side_index(&s) / 2 != side_index(side) / 2;
                needed
                    .then(|| timestamp_tick_plan(axis_of(&s), s, &plot, measure))
                    .flatten()
            });
            let plan_of = |s: &Side| plans[side_index(s)].as_ref();
            if let Some(rows) = genomic_row_axes(config, side, axis_of(side)) {
                for (row, cross) in rows {
                    let clearance = LabelClearance {
                        cross,
                        scale,
                        corners: corner_axes(config, side, axis_of, plan_of),
                    };
                    emit_axis_tick_labels_clear_of(
                        &row,
                        side.clone(),
                        &plot,
                        &clearance,
                        None,
                        measure,
                        sink,
                    );
                }
                return true;
            }
            let clearance = LabelClearance {
                cross: crate::layout::axis_cross(config, side),
                scale,
                corners: corner_axes(config, side, axis_of, plan_of),
            };
            emit_axis_tick_labels_clear_of(
                axis_of(side),
                side.clone(),
                &plot,
                &clearance,
                plan_of(side),
                measure,
                sink,
            );
        }
        Element::Axis(side) => {
            let plot = data_area_rect(&da);
            if let Some(rows) = genomic_row_axes(config, side, axis_of(side)) {
                for (row, cross) in rows {
                    emit_axis_strokes(
                        &row,
                        side.clone(),
                        &plot,
                        cross,
                        across_axis(config, side),
                        None,
                        sink,
                        scale,
                    );
                }
                return true;
            }
            let plan = timestamp_tick_plan(axis_of(side), side.clone(), &plot, measure);
            emit_axis_strokes(
                axis_of(side),
                side.clone(),
                &plot,
                crate::layout::axis_cross(config, side),
                across_axis(config, side),
                plan.as_ref(),
                sink,
                scale,
            );
        }
        Element::ColorBarLabel => {
            if let Some((bar, rect)) = drawn_colorbar(config, measure) {
                emit_colorbar_tick_labels(&bar.axis, bar.side.clone(), &rect, measure, sink);
            }
        }
        Element::ColorBarAxis => {
            if let Some((bar, rect)) = drawn_colorbar(config, measure) {
                emit_colorbar_axis_strokes(&bar.axis, bar.side.clone(), &rect, sink);
            }
        }
        _ => return false,
    }
    true
}

/// The stroke of an axis line or tick of `axis`.
fn axis_stroke_style<'t>(axis: &AxisOptions, tag: &'t str) -> StrokeStyle<'t> {
    StrokeStyle {
        width: axis.line_width,
        color: axis.line_color,
        dash: axis.line_style.pattern(),
        tag,
    }
}

/// An axis drawn along an edge that is not a side of the plot rectangle (a
/// ternary triangle edge, a 3D box edge): the edge `line` when the axis line
/// is visible, then the major and minor ticks along the edge's outward
/// normal. `fraction` places a tick value on the edge (`None` skips it) and
/// `point(f, offset)` is the pixel point at fraction `f` of the edge, moved
/// `offset` pixels along its normal.
#[allow(clippy::too_many_arguments)]
fn emit_edge_axis_strokes(
    axis: &AxisOptions,
    side: Side,
    da: &DataArea,
    measure: &dyn MeasureText,
    sink: &mut dyn Sink,
    line: ([f32; 2], [f32; 2]),
    fraction: impl Fn(f64) -> Option<f32>,
    point: impl Fn(f32, f32) -> [f32; 2],
) {
    let tag_side = side_tag(&side);
    if axis.line_visible {
        let tag = format!("axis_{tag_side}");
        sink.stroke(Slot::Above, line.0, line.1, &axis_stroke_style(axis, &tag));
    }
    if axis.tick == TickVisibility::None {
        return;
    }
    let plot = data_area_rect(da);
    let majors = major_tick_values_for_axis(axis, side.clone(), &plot, measure);
    let minors = minor_tick_values_for_axis(axis, side, &plot, measure);
    for (i, (value, length)) in majors
        .iter()
        .map(|v| (*v, axis.major_tick_length))
        .chain(minors.iter().map(|v| (*v, axis.minor_tick_length)))
        .enumerate()
    {
        let Some(f) = fraction(value) else {
            continue;
        };
        let (from, to) = match axis.tick {
            TickVisibility::None => continue,
            TickVisibility::Outside => (0.0, length),
            TickVisibility::Inside => (-length, 0.0),
            TickVisibility::Both => (-length, length),
        };
        let tag = format!("tick_{tag_side}_{i}");
        sink.stroke(
            Slot::Above,
            point(f, from),
            point(f, to),
            &axis_stroke_style(axis, &tag),
        );
    }
}

/// The colourbar: its strip and border (the model's `Element::ColorBar`
/// placement), its axis line and ticks, its tick labels and its title (the
/// model's `Element::ColorBarTitle` placement).
///
/// A no-op when there is no colourbar or it is hidden — and `colorbar_parts`
/// has then reserved no band for it, so there is nothing to leave blank.
pub(crate) fn emit_colorbar(config: &Config, measure: &dyn MeasureText, sink: &mut dyn Sink) {
    let Some((bar, rect)) = drawn_colorbar(config, measure) else {
        return;
    };
    emit_element(config, &Element::ColorBar, measure, sink);
    emit_colorbar_axis_strokes(&bar.axis, bar.side.clone(), &rect, sink);
    emit_colorbar_tick_labels(&bar.axis, bar.side.clone(), &rect, measure, sink);
    emit_element(config, &Element::ColorBarTitle, measure, sink);
}

/// Which part of a colour bar [`emit_colorbar_at`] places.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorBarPiece {
    /// The strip with its border, axis line, ticks and tick labels.
    Bar,
    /// The title.
    Title,
}

/// A colour bar whose strip stands at `rect`, placed as the general
/// chart's colourbar is around its strip (#1041, the map chart's bar): the
/// strip and border, the axis line and ticks and the tick labels
/// ([`ColorBarPiece::Bar`]), or the title moved by its own offsets
/// ([`ColorBarPiece::Title`]); both with `None`.
pub fn emit_colorbar_at(
    bar: &crate::config::ColorBarOptions,
    rect: RectF,
    piece: Option<ColorBarPiece>,
    measure: &dyn MeasureText,
    sink: &mut dyn Sink,
) {
    if piece != Some(ColorBarPiece::Title) {
        crate::select::colorbar_strip_at(bar, rect, sink);
        emit_colorbar_axis_strokes(&bar.axis, bar.side.clone(), &rect, sink);
        emit_colorbar_tick_labels(&bar.axis, bar.side.clone(), &rect, measure, sink);
    }
    if piece != Some(ColorBarPiece::Bar) {
        crate::select::colorbar_title_at(bar, rect, measure, sink);
    }
}

/// The colourbar axis' line and ticks along the strip `rect`
/// (`Element::ColorBarAxis`). Like a chart axis, the colourbar axis chrome
/// may detach perpendicular to its direction; the strip and title stay put,
/// and the labels share the same translation.
pub(crate) fn emit_colorbar_axis_strokes(
    axis: &AxisOptions,
    side: Side,
    rect: &RectF,
    sink: &mut dyn Sink,
) {
    let (off_x, off_y) = axis_offset(side.clone(), axis.line_offset);
    let majors = major_tick_values(axis);
    let dash = axis.line_style.pattern();
    each_colorbar_axis_stroke(axis, side, rect, &majors, |stroke, a, b| {
        let tag = match stroke {
            AxisStroke::Line => "axis_colorbar".to_string(),
            AxisStroke::Tick(i) => format!("tick_colorbar_{i}"),
            // A colourbar axis has no breaks (validation refuses them), so
            // its walk never reports one.
            AxisStroke::Break(k, end) => format!("axis_break_colorbar_{k}_{end}"),
            AxisStroke::Frame(k, end) => format!("axis_frame_colorbar_{k}_{end}"),
        };
        sink.stroke(
            Slot::Above,
            [a.0 + off_x, a.1 + off_y],
            [b.0 + off_x, b.1 + off_y],
            &StrokeStyle {
                width: axis.line_width,
                color: axis.line_color,
                dash,
                tag: &tag,
            },
        );
    });
}

/// The colourbar and its strip rect when it is drawn
/// (`crate::layout::visible_colorbar_rect`), placed by `measure`.
pub fn drawn_colorbar<'a>(
    config: &'a Config,
    measure: &dyn MeasureText,
) -> Option<(&'a crate::config::ColorBarOptions, RectF)> {
    visible_colorbar_rect(config, measure)
}

/// The colourbar when it is drawn, without its place
/// (`crate::layout::drawn_colorbar_options`). The renderer's
/// `tick_warnings` reports the bar's axis only then.
pub fn drawn_colorbar_options(config: &Config) -> Option<&crate::config::ColorBarOptions> {
    crate::layout::drawn_colorbar_options(config)
}

/// The axes whose tick labels meet the labels of a rectangular chart's
/// axis on `side` at its two ends (#272): the x axes across a y axis and
/// the y axes across an x axis, as `axis_of` draws them, each with where
/// its line crosses and its timestamp plan in this pass (`plan_of`, #444).
fn corner_axes<'a>(
    config: &Config,
    side: &Side,
    axis_of: impl Fn(&Side) -> &'a AxisOptions,
    plan_of: impl Fn(&Side) -> Option<&'a TimestampTickPlan>,
) -> [Option<CornerAxis<'a>>; 2] {
    const X: [Side; 2] = [Side::Bottom, Side::Top];
    const Y: [Side; 2] = [Side::Left, Side::Right];
    let sides = match side {
        Side::Left | Side::Right => &X,
        Side::Top | Side::Bottom => &Y,
    };
    [0, 1].map(|k| {
        let side = &sides[k];
        Some(CornerAxis {
            axis: axis_of(side),
            side,
            cross: crate::layout::axis_cross(config, side),
            plan: plan_of(side),
        })
    })
}

/// The axis across a rectangular chart's `side` (#249): `left_y` for an x
/// axis and `bottom_x` for a y axis, whose gaps a broken axis' piece frames
/// stop at.
fn across_axis<'c>(config: &'c Config, side: &Side) -> Option<&'c AxisOptions> {
    Some(match side {
        Side::Top | Side::Bottom => &config.left_y,
        Side::Left | Side::Right => &config.bottom_x,
    })
}

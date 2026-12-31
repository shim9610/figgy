//! The model's own placements of the decoration elements.

use super::*;
use crate::layout::TitlePlacement;

// The model's own placements: the elements it can lay out from the layout
// functions and a text measure. The renderer draws them through the same
// function.

/// Place decoration `element` of `cfg` into `sink`, in `cfg`'s chart frame,
/// and return whether it could be laid out: the one placement of the chart
/// title, the axis titles, the legend, the colourbar strip and its title and
/// the data area, which the renderer's raster draws with too. Tick labels,
/// axis strokes and the colourbar's axis and labels are placed by
/// [`crate::chrome::emit_part_of`], with the tick plan, formatting and
/// pruning the raster draws, measured by `measure`.
///
/// `cfg` is drawn as it is: a caller with a layered document passes the
/// panel the layer is drawn with (the elements of this module do).
pub fn emit_element(
    cfg: &Config,
    element: &Element,
    measure: &dyn MeasureText,
    sink: &mut dyn Sink,
) -> bool {
    match element {
        Element::ChartTitle => emit_chart_title(cfg, measure, sink),
        Element::AxisTitle(side) => emit_axis_title(cfg, side, measure, sink),
        // The hit map has no display scale, as for the axis parts below.
        Element::Legend => emit_legend(cfg, measure, sink, 1.0),
        Element::ColorBar => emit_colorbar_strip(cfg, measure, sink),
        Element::ColorBarTitle => emit_colorbar_title(cfg, measure, sink),
        Element::DataArea => emit_data_area(cfg, sink),
        Element::AxisLabel(_)
        | Element::Axis(_)
        | Element::ColorBarAxis
        | Element::ColorBarLabel
        | Element::ParallelAxisLabel(_)
        | Element::CategoryGroupLabel(_)
        | Element::CategoryLabel(_) => {
            // The hit map has no display scale: a broken axis' frames snap
            // on the grid of the pixels it is given, within a logical pixel
            // of the drawn frame and well inside the stroke grab width.
            return crate::chrome::emit_part_of(cfg, element, measure, sink, 1.0);
        }
        // Resize targets: nothing of their own is drawn.
        Element::DataAreaEdge(_) | Element::ColorBarEdge(_) | Element::SubplotFrameEdge(..) => {}
        // The frame inset by the selection padding and half a handle, so
        // its selection box and handles lie inside the frame, in the
        // subplot's own panel, wherever the subplot is (#205).
        Element::SubplotFrame(index) => {
            if let Some(frame) = cfg.subplot_frame(*index) {
                let inset = SELECTION_PADDING + crate::resize::HANDLE_SIZE / 2.0;
                sink.rect(
                    Slot::Above,
                    RectF::from_rect(&frame).expanded(-inset),
                    None,
                    None,
                );
            }
        }
    }
    true
}

fn emit_chart_title(cfg: &Config, measure: &dyn MeasureText, sink: &mut dyn Sink) {
    let ct = &cfg.chart_title;
    emit_chart_title_in(
        ct,
        RectF::from_rect(&cfg.chart_area),
        ct.top_margin,
        measure,
        sink,
    );
}

/// The one placement of a chart title: `title` centred across `chart_area`
/// and on its baseline in the band `top_margin` high at its top
/// (`chart_title_placement_in`), moved by the title's offsets. A Cartesian chart passes its chart area and the title's own
/// band; a chart that lays out its own title band (the radial chart) passes
/// its canvas and that band. Places nothing for a hidden or empty title.
pub fn emit_chart_title_in(
    title: &ChartTitleOptions,
    chart_area: RectF,
    top_margin: f32,
    measure: &dyn MeasureText,
    sink: &mut dyn Sink,
) {
    let ct = title;
    if !ct.visible || ct.text.segments.is_empty() {
        return;
    }
    let measured = MeasuredTitle::of(&ct.text, measure);
    let placement =
        chart_title_placement_in(chart_area, top_margin, (ct.offset_x, ct.offset_y), measured);
    sink.text(
        Slot::Above,
        &PlacedText {
            text: TextRef::Rich(&ct.text),
            origin: placement.origin,
            extents: measured.ink,
            rotation: None,
            outline: None,
        },
    );
}

/// The axis title on `side`. A polar chart draws no top or right axis, so
/// their titles are not placed either; a ternary chart places the titles of
/// its three edges along them, a 3D chart those of its three box axes, and
/// neither draws a top title.
fn emit_axis_title(cfg: &Config, side: &Side, measure: &dyn MeasureText, sink: &mut dyn Sink) {
    if cfg.polar().is_some() && matches!(side, Side::Top | Side::Right) {
        return;
    }
    let axis = crate::layout::axis_ref(cfg, side);
    let to = &axis.title_option;
    if !to.visible || to.text.segments.is_empty() {
        return;
    }
    let Ok(da) = cfg.data_area() else {
        return;
    };
    let m = measure.measure_rich(&to.text);
    let slanted = crate::ternary::side_component(side).and_then(|k| {
        let offset = (to.offset_x, to.offset_y);
        if cfg.ternary().is_some() {
            let reach = crate::chrome::ternary_label_reach(cfg, k, measure);
            cfg.ternary_title_placement(k, offset, m, reach)
        } else {
            let reach = crate::chrome::box3d_label_reach(cfg, k, measure);
            cfg.box_title_placement(k, offset, m, reach)
        }
    });
    if (cfg.ternary().is_some() || cfg.view_3d().is_some()) && slanted.is_none() {
        return;
    }
    let ternary = slanted;
    // At the far end of the moved line (#797), level unless the title
    // asks for an angle; the offsets keep the band title's frame, so a drag
    // moves both alike.
    if let Some(origin) = axis_title_at_line_end(cfg, side, &da, m) {
        let level = TitlePlacement {
            origin,
            rotation_center: origin,
            rotation_degrees: 0.0,
        };
        let placement = turned_axis_title(level, m, to.angle_degrees);
        sink.text(
            Slot::Above,
            &PlacedText {
                text: TextRef::Rich(&to.text),
                origin: placement.origin,
                extents: m,
                rotation: (placement.rotation_degrees != 0.0)
                    .then_some((placement.rotation_degrees, placement.rotation_center)),
                outline: None,
            },
        );
        return;
    }
    let placement = ternary.unwrap_or_else(|| {
        let at = |offset| {
            axis_title_placement(
                side.clone(),
                &cfg.chart_area,
                &da,
                cfg.title_band(side),
                offset,
                m,
            )
        };
        let mut placement = at((to.offset_x, to.offset_y));
        // A polar chart's titles sit beside its disc, not at the band's
        // edge (#272); the offsets move them from there.
        if let Some((dx, dy)) = cfg
            .polar()
            .and_then(|_| crate::chrome::polar_title_shift(cfg, side, &at((0.0, 0.0)), m, measure))
        {
            placement.origin = (placement.origin.0 + dx, placement.origin.1 + dy);
            placement.rotation_center = (
                placement.rotation_center.0 + dx,
                placement.rotation_center.1 + dy,
            );
        }
        // A title angle (#819) turns the title about its centre; only a
        // rectangular chart takes one.
        turned_axis_title(placement, m, to.angle_degrees)
    });
    sink.text(
        Slot::Above,
        &PlacedText {
            text: TextRef::Rich(&to.text),
            origin: placement.origin,
            extents: m,
            rotation: (placement.rotation_degrees != 0.0)
                .then_some((placement.rotation_degrees, placement.rotation_center)),
            outline: None,
        },
    );
}

/// `placement` of a title measured `extents`, turned to `angle` degrees
/// (clockwise on screen) about the centre of the block as `placement`
/// draws it (#819). The block keeps its centre, so the offsets, which
/// `placement` applied in the side's own frame, keep moving it as they
/// did; `None` keeps `placement`.
pub(crate) fn turned_axis_title(
    placement: TitlePlacement,
    extents: crate::text::TextExtents,
    angle: Option<f32>,
) -> TitlePlacement {
    let Some(angle) = angle.filter(|a| a.is_finite()) else {
        return placement;
    };
    // The block's centre before its turn, and where the turn puts it.
    let half = (
        extents.width * 0.5,
        (extents.descent - extents.ascent) * 0.5,
    );
    let local = (placement.origin.0 + half.0, placement.origin.1 + half.1);
    let (cx, cy) = placement.rotation_center;
    let (sin, cos) = placement.rotation_degrees.to_radians().sin_cos();
    let (dx, dy) = (local.0 - cx, local.1 - cy);
    let centre = (cx + cos * dx - sin * dy, cy + sin * dx + cos * dy);
    TitlePlacement {
        origin: (centre.0 - half.0, centre.1 - half.1),
        rotation_center: centre,
        rotation_degrees: angle,
    }
}

/// The origin of the axis title on `side` at the far end of its moved line
/// (#797): with [`AxisTitlePlace::End`](crate::config::AxisTitlePlace) on
/// a rectangular chart whose `cross_at` moves the line. An x title is
/// right-aligned to the line's right end, above the line (below it on the
/// top axis); a y title stands right of the line's top end (left of it on
/// the right axis), its top at the line's end. The title's offsets, read
/// in the band title's frame ([`axis_title_offset_to_screen`]), move it.
/// `None` where the title stays in its band.
fn axis_title_at_line_end(
    cfg: &Config,
    side: &Side,
    da: &crate::layout::DataArea,
    m: crate::text::TextExtents,
) -> Option<(f32, f32)> {
    let axis = crate::layout::axis_ref(cfg, side);
    if axis.title_place != crate::config::AxisTitlePlace::End
        || cfg.ternary().is_some()
        || cfg.view_3d().is_some()
        || cfg.parallel().is_some()
    {
        return None;
    }
    let cross = crate::layout::axis_cross(cfg, side)?;
    let plot = crate::layout::RectF::from_rect(&da.0);
    let ((x0, y0), (x1, _)) = crate::layout::axis_anchor(side.clone(), &plot, Some(cross));
    let gap = crate::layout::LABEL_GAP;
    let origin = match side {
        Side::Bottom => (x1 - m.width, y0 - gap - m.descent),
        Side::Top => (x1 - m.width, y0 + gap + m.ascent),
        Side::Left => (x0 + gap, y0 + m.ascent),
        Side::Right => (x0 - gap - m.width, y0 + m.ascent),
    };
    let (dx, dy) = crate::layout::axis_title_offset_to_screen(
        side.clone(),
        (axis.title_option.offset_x, axis.title_option.offset_y),
    );
    Some((origin.0 + dx, origin.1 + dy))
}

/// The legend box in one corner of the data area: the box with its fill and
/// border, then the content, whose first baseline sits `ascent` below the
/// padded top-left corner. The border is one logical pixel wide: `scale` is
/// the display or export scale `cfg`'s pixels carry, so a 2x export draws
/// it two pixels wide, as the size legend's (#860).
pub(crate) fn emit_legend(
    cfg: &Config,
    measure: &dyn MeasureText,
    sink: &mut dyn Sink,
    scale: f32,
) {
    let lg = &cfg.legend;
    let Ok(da) = cfg.data_area() else {
        return;
    };
    let area = RectF {
        x: da.x as f32,
        y: da.y as f32,
        width: da.width as f32,
        height: da.height as f32,
    };
    emit_legend_in(lg, area, (lg.offset_x, lg.offset_y), measure, sink, scale);
}

/// The one placement of a legend box: `legend` in its corner of `area`
/// ([`crate::layout::legend_rect_in`]) moved by `offset`, the box with its
/// fill and border, then the content, whose first baseline sits `ascent`
/// below the padded top-left corner. A Cartesian chart passes its data area
/// and the legend's own offsets; the radial chart its canvas and the
/// legend's offset in its decorations (#825). The border is one logical
/// pixel times `scale`, the scale `area`'s pixels carry (#860), stroked
/// inside the box. Places nothing for a hidden or empty legend.
pub fn emit_legend_in(
    legend: &crate::legend::Legend,
    area: RectF,
    offset: (f32, f32),
    measure: &dyn MeasureText,
    sink: &mut dyn Sink,
    scale: f32,
) {
    let lg = legend;
    if !lg.visible || lg.content.segments.is_empty() {
        return;
    }
    let m = measure.measure_rich(&lg.content);
    let rect = crate::layout::legend_rect_in(area, lg.corner, lg.padding, offset, m);
    // The box, then its border on the box inset by half the width
    // ([`crate::layout::legend_border`]).
    sink.rect(Slot::Above, rect, Some(lg.bg_color), None);
    let (stroked, width) = crate::layout::legend_border(rect, scale);
    sink.rect(
        Slot::Above,
        stroked,
        None,
        Some(Border {
            color: lg.border_color,
            width,
            tag: "legend_box",
        }),
    );
    sink.text(
        Slot::Above,
        &PlacedText {
            text: TextRef::Rich(&lg.content),
            origin: (rect.x + lg.padding, rect.y + lg.padding + m.ascent),
            extents: m,
            rotation: None,
            outline: None,
        },
    );
}

/// The colourbar strip: the ramp and its border.
fn emit_colorbar_strip(cfg: &Config, measure: &dyn MeasureText, sink: &mut dyn Sink) {
    let Some((bar, rect)) = visible_colorbar_rect(cfg, measure) else {
        return;
    };
    colorbar_strip_at(bar, rect, sink);
}

/// A colour bar's strip at `rect`: the ramp and its border. The general
/// chart's strip and the map chart's (#1041) are this one placement.
pub(crate) fn colorbar_strip_at(
    bar: &crate::config::ColorBarOptions,
    rect: RectF,
    sink: &mut dyn Sink,
) {
    sink.ramp(Slot::Above, rect, bar);
    if bar.border_width > 0.0 {
        sink.rect(
            Slot::Above,
            rect,
            None,
            Some(Border {
                color: bar.border_color,
                width: bar.border_width,
                tag: "colorbar_strip",
            }),
        );
    }
}

/// The colourbar title, anchored on the painted strip so shortening,
/// aligning, dragging or resizing the bar moves the title with it.
fn emit_colorbar_title(cfg: &Config, measure: &dyn MeasureText, sink: &mut dyn Sink) {
    let Some((bar, rect)) = visible_colorbar_rect(cfg, measure) else {
        return;
    };
    colorbar_title_at(bar, rect, measure, sink);
}

/// A colour bar's title beside its strip at `rect`, past its tick labels,
/// moved by the title's own offsets: the general chart's and the map
/// chart's (#1041) placement.
pub(crate) fn colorbar_title_at(
    bar: &crate::config::ColorBarOptions,
    rect: RectF,
    measure: &dyn MeasureText,
    sink: &mut dyn Sink,
) {
    let to = &bar.axis.title_option;
    if !to.visible || to.text.segments.is_empty() {
        return;
    }
    let m = measure.measure_rich(&to.text);
    let reach = crate::chrome::colorbar_labels_reach(&bar.axis, bar.side.clone(), &rect, measure);
    let placement = colorbar_title_placement(
        bar.side.clone(),
        &rect,
        &bar.axis,
        (to.offset_x, to.offset_y),
        m,
        reach,
    );
    sink.text(
        Slot::Above,
        &PlacedText {
            text: TextRef::Rich(&to.text),
            origin: placement.origin,
            extents: m,
            rotation: (placement.rotation_degrees != 0.0)
                .then_some((placement.rotation_degrees, placement.rotation_center)),
            outline: None,
        },
    );
}

/// The data area: a rectangle that paints nothing of its own.
fn emit_data_area(cfg: &Config, sink: &mut dyn Sink) {
    if let Ok(da) = cfg.data_area() {
        sink.rect(Slot::Above, RectF::from_rect(&da.0), None, None);
    }
}

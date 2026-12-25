//! The colourbar strip and its title.

use super::*;

/// The colourbar of `cfg` when it is drawn: present, visible and its
/// strip not degenerate. Moving the strip toward a 3D chart's box
/// ([`placed_colorbar_rect`]) only translates it, so whether it is drawn
/// does not depend on the text measure.
pub(crate) fn drawn_colorbar_options(cfg: &Config) -> Option<&ColorBarOptions> {
    let bar = cfg.colorbar.as_ref()?;
    if !bar.visible {
        return None;
    }
    let da = cfg.data_area().ok()?;
    let rect = colorbar_rect(&cfg.chart_area, &da, cfg.chart_title.top_margin, bar);
    (rect.width > 0.0 && rect.height > 0.0).then_some(bar)
}

/// The colourbar and its strip rect when it is drawn: present, visible and
/// not degenerate. The renderer draws the bar, its chrome and its title only
/// then, and the strip, axis, label and title elements exist only then.
/// `measure` places a 3D chart's strip next to its box's drawn chrome
/// ([`placed_colorbar_rect`]).
pub(crate) fn visible_colorbar_rect<'a>(
    cfg: &'a Config,
    measure: &dyn MeasureText,
) -> Option<(&'a ColorBarOptions, RectF)> {
    let bar = drawn_colorbar_options(cfg)?;
    let da = cfg.data_area().ok()?;
    Some((bar, placed_colorbar_rect(cfg, &da, bar, measure)))
}

/// The strip rectangle of `cfg`'s colourbar `bar` as drawn: the
/// [`colorbar_rect`] the layout places, moved toward the box on a 3D chart
/// ([#578](https://github.com/shim9610/figgy/issues/578)). Every drawn,
/// hit-tested, dragged and laid-out strip comes from here.
pub(crate) fn placed_colorbar_rect(
    cfg: &Config,
    da: &DataArea,
    bar: &ColorBarOptions,
    measure: &dyn MeasureText,
) -> RectF {
    let rect = colorbar_rect(&cfg.chart_area, da, cfg.chart_title.top_margin, bar);
    let Some(ink) = box_ink(cfg, measure) else {
        return rect;
    };
    // The anchor moves; the user's offset stays on top of it.
    let anchored = rect.translated(-bar.offset_x, -bar.offset_y);
    toward_box(anchored, &bar.side, ink, bar.gap_px.max(0.0)).translated(bar.offset_x, bar.offset_y)
}

/// The extent a 3D chart's box draws at its current camera, in chart
/// pixels: its eight projected corners and everything its three axes draw
/// as `measure` places it (the edges moved by `line_offset`, the ticks, the
/// tick labels and the axis titles), read from the same emitters the
/// raster, the hit map and the exports draw with. `None` for a 2D chart.
fn box_ink(cfg: &Config, measure: &dyn MeasureText) -> Option<RectF> {
    let matrix = cfg.view_matrix()?;
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    let mut add = |r: RectF| {
        if [r.x, r.y, r.width, r.height].iter().all(|v| v.is_finite()) {
            x0 = x0.min(r.x);
            y0 = y0.min(r.y);
            x1 = x1.max(r.x + r.width);
            y1 = y1.max(r.y + r.height);
        }
    };
    for corner in crate::view3d::View3d::corners() {
        let p = matrix.project(corner)?;
        add(RectF {
            x: p[0] as f32,
            y: p[1] as f32,
            width: 0.0,
            height: 0.0,
        });
    }
    {
        let mut parts = Parts(&mut |part: DrawnPart| add(part.extent()));
        for k in 0..3 {
            let side = crate::ternary::component_side(k);
            for element in [
                crate::layout::Element::Axis(side.clone()),
                crate::layout::Element::AxisLabel(side.clone()),
                crate::layout::Element::AxisTitle(side),
            ] {
                crate::select::emit_element(cfg, &element, measure, &mut parts);
            }
        }
    }
    let ink = RectF {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    };
    (ink.x.is_finite() && ink.y.is_finite() && ink.width.is_finite() && ink.height.is_finite())
        .then_some(ink)
}

/// `rect`, the strip on `side`, moved toward `ink` until its inner edge is
/// `gap` past it, never outward of where the layout put it, so it stays
/// in the band the layout reserved and the data area does not reflow.
/// The move is not rounded: the strip follows an orbit smoothly, and a 2x
/// export places it at twice the 1x position, as it does the box.
fn toward_box(rect: RectF, side: &Side, ink: RectF, gap: f32) -> RectF {
    match side {
        Side::Right => {
            let x = (ink.x + ink.width + gap).min(rect.x);
            RectF { x, ..rect }
        }
        Side::Left => {
            let x = (ink.x - gap - rect.width).max(rect.x);
            RectF { x, ..rect }
        }
        Side::Bottom => {
            let y = (ink.y + ink.height + gap).min(rect.y);
            RectF { y, ..rect }
        }
        Side::Top => {
            let y = (ink.y - gap - rect.height).max(rect.y);
            RectF { y, ..rect }
        }
    }
}

/// The room [`colorbar_title_placement`] keeps between the colourbar's
/// labels and its title, and between the title and the band's outer edge:
/// half the label font ([`AUTO_LAYOUT_TITLE_GAP_EMS`]) and half the title
/// font ([`AUTO_LAYOUT_EDGE_PADDING_EMS`]), the proportional parts of what
/// [`auto_layout`] keeps (#270), so a scaled export keeps the 1x proportions.
pub(super) fn colorbar_title_gaps(axis: &AxisOptions) -> (f32, f32) {
    (
        AUTO_LAYOUT_TITLE_GAP_EMS * axis.label_style.font_size.max(0.0),
        AUTO_LAYOUT_EDGE_PADDING_EMS * axis.title_option.text.font_size.max(0.0),
    )
}

/// Place a colourbar title from the actual painted strip rectangle.
///
/// The title sits in `axis.out_margin`, immediately beyond the strip's major
/// tick reach, and is centred along the strip's own long dimension. Therefore
/// `length_frac`, `align`, `offset_{x,y}`, and resize all move the title through
/// the same rectangle that the renderer paints and the hit map selects.
///
/// `labels_reach` is how far past the strip's outer edge the tick labels
/// reach (`colorbar_labels_reach`,
/// zero without labels). A title that the band's centre would put over the
/// labels sits a small gap past them instead, as far as the band reaches
/// (#259).
pub fn colorbar_title_placement(
    side: Side,
    strip: &RectF,
    axis: &AxisOptions,
    offset: (f32, f32),
    extents: TextExtents,
    labels_reach: f32,
) -> TitlePlacement {
    let tick = axis.major_tick_length.max(0.0);
    let out_margin = axis.out_margin.max(0.0);
    // The room kept between the labels and the title, and between the title
    // and the band's outer edge: half the label font and half the title font
    // ([`colorbar_title_gaps`]).
    let (gap, edge) = colorbar_title_gaps(axis);
    let clear = if labels_reach.is_finite() && labels_reach > 0.0 {
        labels_reach + gap
    } else {
        0.0
    };
    // How far past the strip's outer edge the title's inner edge sits:
    // centred in the band, or past the labels, but no closer to the band's
    // outer edge (where the chart area may end) than the edge room.
    let centred = tick + (out_margin - extents.height()) * 0.5;
    let inner = centred.max(clear.min(tick + out_margin - extents.height() - edge));
    match side {
        Side::Top | Side::Bottom => {
            let title_top = if matches!(side, Side::Top) {
                strip.y - inner - extents.height()
            } else {
                strip.y + strip.height + inner
            };
            let origin = (
                strip.x + strip.width * 0.5 - extents.width * 0.5 + offset.0,
                title_top + extents.ascent + offset.1,
            );
            TitlePlacement {
                origin,
                rotation_center: origin,
                rotation_degrees: 0.0,
            }
        }
        Side::Left | Side::Right => {
            // The rotated title's thickness across the strip is its height.
            let reach = inner + extents.height() * 0.5;
            let center = (
                if matches!(side, Side::Left) {
                    strip.x - reach
                } else {
                    strip.x + strip.width + reach
                },
                strip.y + strip.height * 0.5,
            );
            TitlePlacement {
                origin: (
                    center.0 - extents.width * 0.5 + offset.0,
                    center.1 + (extents.ascent - extents.descent) * 0.5 + offset.1,
                ),
                rotation_center: center,
                rotation_degrees: if matches!(side, Side::Left) {
                    -90.0
                } else {
                    90.0
                },
            }
        }
    }
}

/// The colourbar strip's rectangle.
///
/// `side` alone decides the orientation: `Left` / `Right` give a vertical strip
/// `thickness_px` wide, `Top` / `Bottom` a horizontal one `thickness_px` tall.
/// The long dimension is `length_frac` of the data area's matching dimension,
/// placed by `align`, so the bar lines up with the plot it describes. The
/// strip's axis runs along its outer long edge — which is why its ends carry
/// `axis.min` / `axis.max` rather than the data area's corners.
///
/// **The short dimension is measured inward from the chart-area edge, not
/// outward from the data area.** The colourbar band is the *outermost* part of
/// its side's margin: from the chart edge inward it is the strip's own label
/// margin and tick, then the strip, then `gap_px`, and only then the chart
/// axis' band next to the data area. Placing the strip immediately outside the
/// data area instead would sit it on top of that axis' tick labels whenever
/// they are visible on the same side — and axis labels are drawn from the data
/// area outward, so they cannot move out of the way.
///
/// The two agree by construction: `gap_px` is what is left between the axis band
/// and the strip precisely because `colorbar_parts` charged the same terms to
/// that side's margin.
///
/// `offset_x` / `offset_y` shift the result and nothing else: they are
/// margin-noncontributing, exactly like the legend's and the titles' offsets, so
/// dragging the bar does not reflow the data area out from under the pointer.
///
/// On a 3D chart the drawn strip is this rectangle moved toward the box
/// (#578); this function alone gives the 2D place the layout reserves.
///
/// Callers get a rect for a hidden bar too — the visibility decision belongs to
/// the drawing code and to `colorbar_contribution`, not here.
pub fn colorbar_rect(
    chart_area: &ChartArea,
    data_area: &DataArea,
    chart_title_margin: f32,
    bar: &ColorBarOptions,
) -> RectF {
    let frac = if bar.length_frac.is_finite() {
        bar.length_frac.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let thickness = bar.thickness_px.max(0.0);
    // The strip's distance from the chart edge: its labels, then its ticks, then
    // the strip itself.
    let outer = bar.axis.out_margin.max(0.0) + bar.axis.major_tick_length.max(0.0) + thickness;
    let (dx, dy, dw, dh) = (
        data_area.x as f32,
        data_area.y as f32,
        data_area.width as f32,
        data_area.height as f32,
    );
    let (cx, cy, cw, ch) = (
        chart_area.x as f32,
        chart_area.y as f32,
        chart_area.width as f32,
        chart_area.height as f32,
    );

    // Written as one match over the four sides so a nested wildcard never stands
    // in for a side.
    let vertical_length = dh * frac;
    let horizontal_length = dw * frac;
    let anchored = match bar.side {
        Side::Left => RectF {
            x: cx + outer - thickness,
            y: dy + align_offset(dh, vertical_length, &bar.align),
            width: thickness,
            height: vertical_length,
        },
        Side::Right => RectF {
            x: cx + cw - outer,
            y: dy + align_offset(dh, vertical_length, &bar.align),
            width: thickness,
            height: vertical_length,
        },
        // The chart title owns the very top of the chart area; the colourbar
        // band is the outermost part of what is left, exactly as
        // `top_total` sums them.
        Side::Top => RectF {
            x: dx + align_offset(dw, horizontal_length, &bar.align),
            y: cy + chart_title_margin + outer - thickness,
            width: horizontal_length,
            height: thickness,
        },
        Side::Bottom => RectF {
            x: dx + align_offset(dw, horizontal_length, &bar.align),
            y: cy + ch - outer,
            width: horizontal_length,
            height: thickness,
        },
    };
    anchored.translated(bar.offset_x, bar.offset_y)
}

/// Where a strip of `length` starts within `available`. `Start` is top / left,
/// matching the screen direction the sides are named in.
fn align_offset(available: f32, length: f32, align: &BarAlign) -> f32 {
    match align {
        BarAlign::Start => 0.0,
        BarAlign::Center => (available - length) * 0.5,
        BarAlign::End => available - length,
    }
}

#[cfg(all(test, feature = "three_d"))]
mod box_anchor_tests {
    use super::*;
    use crate::text::RichText;
    use crate::view3d::View3d;

    /// Glyphs 0.6 em wide, 0.8 em above and 0.2 em below the baseline.
    struct EmMeasure;

    impl MeasureText for EmMeasure {
        fn measure_rich(&self, rt: &RichText) -> TextExtents {
            let (mut width, mut size) = (0.0f32, 0.0f32);
            for segment in &rt.segments {
                let font = segment.font_size.unwrap_or(rt.font_size);
                width += 0.6 * font;
                size = size.max(font);
            }
            TextExtents {
                width,
                ascent: 0.8 * size,
                descent: 0.2 * size,
            }
        }
    }

    /// A 3D chart `w` x `h` with a visible colour bar on `side`.
    fn space_with_bar(w: u32, h: u32, side: Side) -> Config {
        let mut cfg = crate::defaults::config();
        cfg.chart_area.0.width = w;
        cfg.chart_area.0.height = h;
        let mut bar = crate::defaults::color_bar_options();
        bar.side = side;
        bar.visible = true;
        cfg.colorbar = Some(bar);
        cfg.set_view_3d(Some(View3d::new()));
        cfg
    }

    /// The strip's distance from the box's ink, along its side's normal.
    fn gap_to_ink(cfg: &Config) -> f32 {
        let (bar, rect) = visible_colorbar_rect(cfg, &EmMeasure).expect("a drawn bar");
        let ink = box_ink(cfg, &EmMeasure).expect("a 3D box");
        match bar.side {
            Side::Right => rect.x - (ink.x + ink.width),
            Side::Left => ink.x - (rect.x + rect.width),
            Side::Bottom => rect.y - (ink.y + ink.height),
            Side::Top => ink.y - (rect.y + rect.height),
        }
    }

    /// #578: on a wide 3D chart the bar sits `gap_px` past the box's ink,
    /// at rest and after an orbit, instead of at the data area's edge
    /// (about 226 px away in a 760 x 360 panel before).
    #[test]
    fn a_wide_3d_chart_draws_its_colour_bar_next_to_the_box() {
        for side in [Side::Right, Side::Left] {
            let mut cfg = space_with_bar(760, 360, side.clone());
            let gap = cfg.colorbar.as_ref().expect("bar").gap_px;
            let da = cfg.data_area().expect("data area");
            let layout = colorbar_rect(&cfg.chart_area, &da, cfg.chart_title.top_margin, {
                cfg.colorbar.as_ref().expect("bar")
            });
            let (_, drawn) = visible_colorbar_rect(&cfg, &EmMeasure).expect("drawn");
            assert!(
                (drawn.x - layout.x).abs() > 50.0,
                "{side:?}: the bar moved toward the box ({} -> {})",
                layout.x,
                drawn.x
            );
            assert!((gap_to_ink(&cfg) - gap).abs() < 1e-3, "{side:?}: at rest");
            for _ in 0..12 {
                cfg.orbit_view(37.0, 5.0);
                assert!(
                    (gap_to_ink(&cfg) - gap).abs() < 1e-3,
                    "{side:?}: after an orbit"
                );
                // The data area does not reflow with the camera.
                assert_eq!(cfg.data_area().expect("data area"), da);
            }
        }
    }

    /// #578: the bar never moves outward of its place in the layout: in a
    /// narrow panel, where the box reaches the band, it stays there.
    #[test]
    fn the_colour_bar_never_moves_away_from_the_box() {
        let cfg = space_with_bar(300, 600, Side::Right);
        let da = cfg.data_area().expect("data area");
        let bar = cfg.colorbar.as_ref().expect("bar");
        let layout = colorbar_rect(&cfg.chart_area, &da, cfg.chart_title.top_margin, bar);
        let (_, drawn) = visible_colorbar_rect(&cfg, &EmMeasure).expect("drawn");
        assert!(drawn.x <= layout.x);
    }

    /// #578: the user's offset stays on top of the box anchor, both ways,
    /// and a 2D chart keeps the layout's rectangle exactly.
    #[test]
    fn the_offset_moves_the_anchored_bar_and_2d_is_unchanged() {
        let cfg = space_with_bar(760, 360, Side::Right);
        let (_, rest) = visible_colorbar_rect(&cfg, &EmMeasure).expect("drawn");
        for dx in [-15.0, 25.0] {
            let mut moved = cfg.clone();
            moved.colorbar.as_mut().expect("bar").offset_x = dx;
            let (_, drawn) = visible_colorbar_rect(&moved, &EmMeasure).expect("drawn");
            assert!((drawn.x - (rest.x + dx)).abs() < 1e-3, "offset {dx}");
        }
        let mut flat = cfg.clone();
        flat.set_view_3d(None);
        let da = flat.data_area().expect("data area");
        let bar = flat.colorbar.as_ref().expect("bar");
        let layout = colorbar_rect(&flat.chart_area, &da, flat.chart_title.top_margin, bar);
        assert_eq!(
            visible_colorbar_rect(&flat, &EmMeasure).expect("drawn").1,
            layout
        );
    }

    /// Every part the box's three axes draw, as `EmMeasure` places it.
    fn axes_chrome(cfg: &Config, each: &mut dyn FnMut(RectF)) {
        let mut parts = Parts(&mut |part: DrawnPart| each(part.extent()));
        for k in 0..3 {
            let side = crate::ternary::component_side(k);
            for element in [
                crate::layout::Element::Axis(side.clone()),
                crate::layout::Element::AxisLabel(side.clone()),
                crate::layout::Element::AxisTitle(side),
            ] {
                crate::select::emit_element(cfg, &element, &EmMeasure, &mut parts);
            }
        }
    }

    /// #578 review: the bar clears what the axes draw, read from their
    /// emitters: wide tick labels, axis titles and an axis moved out by
    /// `line_offset` reach past the band the camera's fit estimates, and
    /// the strip still keeps `gap_px` from all of it, through an orbit.
    #[test]
    fn the_colour_bar_clears_wide_labels_titles_and_offset_axes() {
        let mut cfg = space_with_bar(760, 360, Side::Right);
        let view = cfg.view_3d().expect("3D").clone();
        for axis in [&mut cfg.bottom_x, &mut cfg.left_y, &mut cfg.right_y] {
            // Seven-digit labels, an axis moved out and a title.
            axis.min = 0.0;
            axis.max = 5_000_000.0;
            axis.line_offset = 14.0;
            axis.title_option.visible = true;
            axis.title_option.text = RichText::plain(
                "a long axis title",
                crate::color::Color::BLACK,
                18.0,
                "sans-serif",
            );
        }
        cfg.set_view_3d(Some(view));
        let gap = cfg.colorbar.as_ref().expect("bar").gap_px;
        let band = cfg.box_axes_band();
        let mut beyond_band = false;
        for step in 0..10 {
            let (_, strip) = visible_colorbar_rect(&cfg, &EmMeasure).expect("drawn");
            let matrix = cfg.view_matrix().expect("camera");
            let corners = crate::view3d::View3d::corners()
                .map(|c| matrix.project(c).expect("projected")[0] as f32)
                .into_iter()
                .fold(f32::MIN, f32::max);
            axes_chrome(&cfg, &mut |r: RectF| {
                beyond_band |= r.x + r.width > corners + band + 1.0;
                // Chrome beside the strip along its length ends `gap` before it.
                if r.y < strip.y + strip.height && r.y + r.height > strip.y {
                    assert!(
                        r.x + r.width <= strip.x - gap + 1e-3,
                        "step {step}: chrome {r:?} reaches the strip {strip:?}"
                    );
                }
            });
            cfg.orbit_view(31.0, 4.0);
        }
        assert!(beyond_band, "the case reaches past the estimated band");
    }

    /// #578 review: dragging a thickness edge of a strip held next to the
    /// box moves the grabbed edge by the drag and keeps the other one, for
    /// both edges and both directions, as on a 2D chart.
    #[test]
    fn a_thickness_drag_moves_only_the_grabbed_edge() {
        for three_d in [true, false] {
            for (edge, dx) in [
                (Side::Right, 6.0f32),
                (Side::Right, -4.0),
                (Side::Left, -6.0),
                (Side::Left, 4.0),
            ] {
                let mut cfg = space_with_bar(760, 360, Side::Right);
                if !three_d {
                    cfg.set_view_3d(None);
                }
                let (_, before) = visible_colorbar_rect(&cfg, &EmMeasure).expect("drawn");
                let result = cfg.nudge(
                    crate::layout::Element::ColorBarEdge(edge.clone()),
                    &EmMeasure,
                    dx,
                    0.0,
                );
                assert_eq!(result, crate::layout::NudgeResult::Moved);
                let (_, after) = visible_colorbar_rect(&cfg, &EmMeasure).expect("drawn");
                let (moved, kept) = match edge {
                    Side::Right => (
                        (after.x + after.width) - (before.x + before.width),
                        after.x - before.x,
                    ),
                    _ => (
                        after.x - before.x,
                        (after.x + after.width) - (before.x + before.width),
                    ),
                };
                let what = format!("3D {three_d}, edge {edge:?}, dx {dx}");
                assert!(
                    (moved - dx).abs() < 1e-3,
                    "{what}: grabbed edge moved {moved}"
                );
                assert!(kept.abs() < 1e-3, "{what}: other edge moved {kept}");
            }
        }
    }
}

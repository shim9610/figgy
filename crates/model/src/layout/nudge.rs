use crate::select::{emit_element, on_drawn_panel};
use crate::sink::Parts;
use crate::text::MeasureText;

use super::{
    Config, RectF, Side, axis_anchor, axis_mut, axis_ref, placed_colorbar_rect, point_on_rect_side,
    screen_offset_to_axis_title,
};

// Nudge types.

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Element {
    ChartTitle,
    AxisTitle(Side),
    AxisLabel(Side),
    /// The axis line itself — a *detached* move. Shifts only perpendicular to
    /// its direction (y-axes horizontally, x-axes vertically) via
    /// `AxisOptions::line_offset`; the data area, grid, and data transform
    /// stay put, so tick positions along the axis stay aligned with the data.
    Axis(Side),
    /// One edge of the data area — moves by adjusting that side's
    /// `out_margin`, dragging the whole data area boundary with it. Used by
    /// the data-area resize handles.
    DataAreaEdge(Side),
    /// The whole data area — translates without resizing by shifting opposite
    /// margins in tandem (left grows as right shrinks, etc.). Ticks, grid,
    /// and the data transform all derive from the data area, so everything
    /// moves as one.
    DataArea,
    /// The legend box — moves freely via `legend.offset_{x,y}` relative to
    /// its corner anchor.
    Legend,
    /// The colourbar strip — moves freely via `colorbar.offset_{x,y}` relative
    /// to its `side` + `align` anchor, the same rule as [`Self::Legend`].
    ColorBar,
    /// The colourbar axis line and ticks. Like a chart axis, a drag detaches it
    /// only perpendicular to its direction through `colorbar.axis.line_offset`.
    ColorBarAxis,
    /// The colourbar tick-label band. A drag updates the z axis' label offsets.
    ColorBarLabel,
    /// The colourbar title. A drag updates the z axis' title offsets in the
    /// title's rotated local frame.
    ColorBarTitle,
    /// One edge of the colourbar strip, named by the **screen** side of the
    /// strip it is on — the resize-handle target, mirroring
    /// [`Self::DataAreaEdge`].
    ///
    /// Which dimension it changes follows the bar's orientation, not the
    /// element: on a vertical bar the left/right edges are `thickness_px` and
    /// the top/bottom edges are `length_frac`; on a horizontal bar it is the
    /// other way round. The element stays orientation-free because the handle
    /// that produced it only knows screen directions.
    ColorBarEdge(Side),
    /// The tick-label band of parallel axis `i` (`Config.parallel`, #141).
    /// A drag updates that axis's `label_offset`.
    ParallelAxisLabel(usize),
    /// The category group headers of the categorical `top_x` or
    /// `bottom_x` (#203). A drag updates the axis'
    /// `category_groups.offset`.
    CategoryGroupLabel(Side),
    /// The label of category `i` on a polar chart's categorical angle axis
    /// (#309), by its index in `bottom_x.categories`, as
    /// [`Self::ParallelAxisLabel`] names an axis. A drag moves only that
    /// label, through its `Category::label_offset` in its spoke's frame; the
    /// angle labels as a whole stay [`Self::AxisLabel`]`(Side::Bottom)`.
    CategoryLabel(usize),
    /// Subplot `i`'s frame, its `chart_area` (#205): a drag moves the
    /// subplot, plot and decorations together, by whole pixels. A frame may
    /// go anywhere; one moved past the document's top or left edge shifts
    /// the whole document so its coordinates stay non-negative.
    SubplotFrame(usize),
    /// One edge of subplot `i`'s frame: the resize target of its handles,
    /// mirroring [`Self::DataAreaEdge`]. The subplot's plot must stay
    /// feasible inside the resized frame.
    SubplotFrameEdge(usize, Side),
}

#[derive(Debug, Clone, PartialEq)]
pub enum NudgeResult {
    Moved,
    Rejected(NudgeReject),
}

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum NudgeReject {
    OutOfBounds,
}

// Containment.

impl Config {
    /// Whether `element` stays grabbable where it is drawn: at least one of
    /// the parts it draws keeps its centre inside the chart area, so a
    /// moved element can always be selected again. `None` when `measure`
    /// cannot lay the element out. The parts come from the element's one
    /// placement ([`emit_element`]), on the panel the base layer is drawn
    /// with: a layered document expands its base panel for this on every
    /// step (SSOT configuration, the renderer's own expansion); a
    /// single-layer document copies nothing.
    fn grabbable(&self, element: &Element, measure: &dyn MeasureText) -> Option<bool> {
        let chart_area = RectF::from_rect(&self.chart_area.0);
        let mut inside = false;
        let mut sink = Parts(&mut |part| {
            let (cx, cy) = part.extent().center();
            inside |= chart_area.contains(cx, cy);
        });
        let laid_out = on_drawn_panel(self, |panel| {
            emit_element(panel, element, measure, &mut sink)
        });
        laid_out.then_some(inside)
    }

    /// The stored offset an element is moved through: `None` for an element
    /// with none (a missing colourbar), or one that moves by another rule.
    fn offset_of(&self, element: &Element) -> Option<(f32, f32)> {
        Some(match element {
            Element::ChartTitle => (self.chart_title.offset_x, self.chart_title.offset_y),
            Element::AxisTitle(side) => {
                let a = axis_ref(self, side);
                (a.title_option.offset_x, a.title_option.offset_y)
            }
            Element::AxisLabel(side) => {
                let a = axis_ref(self, side);
                (a.label_style.label_offset_x, a.label_style.label_offset_y)
            }
            Element::Legend => (self.legend.offset_x, self.legend.offset_y),
            Element::ColorBar => {
                let bar = self.colorbar.as_ref()?;
                (bar.offset_x, bar.offset_y)
            }
            Element::ColorBarLabel => {
                let bar = self.colorbar.as_ref()?;
                (
                    bar.axis.label_style.label_offset_x,
                    bar.axis.label_style.label_offset_y,
                )
            }
            Element::ColorBarTitle => {
                let bar = self.colorbar.as_ref()?;
                (
                    bar.axis.title_option.offset_x,
                    bar.axis.title_option.offset_y,
                )
            }
            Element::ParallelAxisLabel(i) => {
                let axis = self.parallel()?.axes.get(*i)?;
                (axis.label_offset[0], axis.label_offset[1])
            }
            Element::CategoryGroupLabel(side) => {
                let groups = axis_ref(self, side).category_groups.as_ref()?;
                (groups.offset[0], groups.offset[1])
            }
            Element::Axis(_)
            | Element::ColorBarAxis
            | Element::DataAreaEdge(_)
            | Element::DataArea
            | Element::ColorBarEdge(_)
            | Element::SubplotFrame(_)
            | Element::SubplotFrameEdge(..)
            | Element::CategoryLabel(_) => return None,
        })
    }

    /// Store `offset` as the element's offset: the exact value, so a
    /// rejected move restores the previous state bit for bit.
    fn set_offset(&mut self, element: &Element, offset: (f32, f32)) {
        match element {
            Element::ChartTitle => {
                self.chart_title.offset_x = offset.0;
                self.chart_title.offset_y = offset.1;
            }
            Element::AxisTitle(side) => {
                let a = axis_mut(self, side);
                a.title_option.offset_x = offset.0;
                a.title_option.offset_y = offset.1;
            }
            Element::AxisLabel(side) => {
                let a = axis_mut(self, side);
                a.label_style.label_offset_x = offset.0;
                a.label_style.label_offset_y = offset.1;
            }
            Element::Legend => {
                self.legend.offset_x = offset.0;
                self.legend.offset_y = offset.1;
            }
            Element::ColorBar => {
                if let Some(bar) = self.colorbar.as_mut() {
                    bar.offset_x = offset.0;
                    bar.offset_y = offset.1;
                }
            }
            Element::ColorBarLabel => {
                if let Some(bar) = self.colorbar.as_mut() {
                    bar.axis.label_style.label_offset_x = offset.0;
                    bar.axis.label_style.label_offset_y = offset.1;
                }
            }
            Element::ColorBarTitle => {
                if let Some(bar) = self.colorbar.as_mut() {
                    bar.axis.title_option.offset_x = offset.0;
                    bar.axis.title_option.offset_y = offset.1;
                }
            }
            Element::ParallelAxisLabel(i) => {
                if let Some(axis) = self.parallel_mut().and_then(|p| p.axes.get_mut(*i)) {
                    axis.label_offset = [offset.0, offset.1];
                }
            }
            Element::CategoryGroupLabel(side) => {
                if let Some(groups) = axis_mut(self, side).category_groups.as_mut() {
                    groups.offset = [offset.0, offset.1];
                }
            }
            Element::Axis(_)
            | Element::ColorBarAxis
            | Element::DataAreaEdge(_)
            | Element::DataArea
            | Element::ColorBarEdge(_)
            | Element::SubplotFrame(_)
            | Element::SubplotFrameEdge(..)
            | Element::CategoryLabel(_) => {}
        }
    }

    /// A screen delta in the frame the element's offset is stored in: the
    /// rotated local frame of a left or right title, the screen frame of
    /// everything else.
    fn local_delta(&self, element: &Element, dx: f32, dy: f32) -> Option<(f32, f32)> {
        Some(match element {
            // A ternary title is placed along its edge with its offset in
            // screen space (`Config::ternary_title_placement`).
            Element::AxisTitle(_) if self.ternary().is_some() || self.view_3d().is_some() => {
                (dx, dy)
            }
            Element::AxisTitle(side) => screen_offset_to_axis_title(side.clone(), (dx, dy)),
            Element::ColorBarTitle => {
                let side = self.colorbar.as_ref()?.side.clone();
                screen_offset_to_axis_title(side, (dx, dy))
            }
            _ => (dx, dy),
        })
    }
}

// Nudge methods.

impl Config {
    /// Move `element` by a screen delta. The move accumulates in the config
    /// field the element is drawn from and is contained on what is drawn:
    /// `measure` lays the element out (the renderer's `CpuTextMeasure`), and
    /// the move is rejected, leaving the config untouched, when the element
    /// would no longer be grabbable afterwards or `measure` cannot place it.
    pub fn nudge(
        &mut self,
        element: Element,
        measure: &dyn MeasureText,
        dx: f32,
        dy: f32,
    ) -> NudgeResult {
        self.nudge_from(element, measure, None, dx, dy)
    }

    /// [`Self::nudge`] with the pointer position `at` the delta was measured
    /// from, when the host has one. Only a polar chart's axes and tick labels
    /// read it: the ray turns by the pointer's angle around the centre and
    /// the angle labels move along the spoke under the pointer. Without it
    /// the ray turns as if grabbed on the outer ring and the angle labels
    /// use the spoke at the zero angle.
    ///
    /// A move fixes the layout ([`crate::config::LayoutState::Fixed`], #357): the user
    /// placed part of it, so no later draw fits it again. A move that
    /// changes a panel's data area moves the insets nested in it with it
    /// ([`Self::follow_parent_areas`], #392). A rejected move changes
    /// nothing, the state included.
    pub fn nudge_from(
        &mut self,
        element: Element,
        measure: &dyn MeasureText,
        at: Option<[f32; 2]>,
        dx: f32,
        dy: f32,
    ) -> NudgeResult {
        // A move that changes a parent's data area carries its insets
        // along (#392); a moved subplot frame is placed where it was put.
        let placed = match &element {
            Element::SubplotFrame(index) | Element::SubplotFrameEdge(index, _) => Some(*index),
            _ => None,
        };
        let before = self
            .has_insets()
            .then(|| crate::layout::PanelAreas::of(self));
        let result = self.nudge_unfixed(element, measure, at, dx, dy);
        if result == NudgeResult::Moved {
            self.layout_state = crate::config::LayoutState::Fixed;
            if let Some(before) = before {
                self.follow_parent_areas_from(&before, placed);
            }
            // A dragged or resized frame is the subplot's new placement.
            if let Some(index) = placed {
                self.anchor_placed(index);
            }
        }
        result
    }

    /// The move of [`Self::nudge_from`], without the layout state.
    fn nudge_unfixed(
        &mut self,
        element: Element,
        measure: &dyn MeasureText,
        at: Option<[f32; 2]>,
        dx: f32,
        dy: f32,
    ) -> NudgeResult {
        // A subplot's frame belongs to the document, whatever the chart.
        if let Element::SubplotFrame(_) | Element::SubplotFrameEdge(..) = element {
            return self.nudge_subplot_frame(&element, at, dx, dy);
        }
        if self.polar().is_some() {
            match &element {
                Element::Axis(side) => return self.nudge_polar_axis(side.clone(), at, dx, dy),
                Element::AxisLabel(side) => {
                    return self.nudge_polar_axis_label(side.clone(), measure, at, dx, dy);
                }
                Element::CategoryLabel(index) => {
                    return self.nudge_polar_category_label(*index, measure, dx, dy);
                }
                _ => {}
            }
        }
        // A category label has its own element only on a polar chart.
        if let Element::CategoryLabel(_) = element {
            return NudgeResult::Rejected(NudgeReject::OutOfBounds);
        }
        if self.view_3d().is_some() {
            match &element {
                Element::Axis(side) => return self.nudge_box_axis(side, measure, dx, dy),
                Element::AxisLabel(side) => {
                    return self.nudge_box_axis_label(side, measure, dx, dy);
                }
                _ => {}
            }
        }
        if self.ternary().is_some() {
            match &element {
                Element::Axis(side) => return self.nudge_ternary_axis(side, measure, dx, dy),
                Element::AxisLabel(side) => {
                    return self.nudge_ternary_axis_label(side, measure, dx, dy);
                }
                _ => {}
            }
        }
        // Axis / data-area-edge moves have their own rules (perpendicular
        // only); everything else moves via stored offsets below.
        if let Element::Axis(side) = element {
            return self.nudge_axis(side, dx, dy);
        }
        if let Element::ColorBarAxis = element {
            return self.nudge_colorbar_axis(measure, dx, dy);
        }
        if let Element::DataAreaEdge(side) = element {
            return self.nudge_data_area_edge(side, dx, dy);
        }
        // A 3D chart's data area is grabbed to orbit the camera; its edges
        // still resize it.
        if let Element::DataArea = element
            && self.view_3d().is_some()
        {
            return if self.orbit_view(dx, dy) {
                NudgeResult::Moved
            } else {
                NudgeResult::Rejected(NudgeReject::OutOfBounds)
            };
        }
        if let Element::DataArea = element {
            return self.nudge_data_area(dx, dy);
        }
        if let Element::ColorBarEdge(side) = element {
            return self.nudge_colorbar_edge(side, measure, dx, dy);
        }
        let reject = NudgeResult::Rejected(NudgeReject::OutOfBounds);
        let (Some(previous), Some((local_dx, local_dy))) =
            (self.offset_of(&element), self.local_delta(&element, dx, dy))
        else {
            return reject;
        };
        // Write, then keep the element grabbable where it is now drawn, or
        // put the previous offset back exactly.
        self.set_offset(&element, (previous.0 + local_dx, previous.1 + local_dy));
        if self.grabbable(&element, measure) != Some(true) {
            self.set_offset(&element, previous);
            return reject;
        }
        if let Element::Legend = element {
            self.reanchor_legend(measure);
        }
        NudgeResult::Moved
    }

    /// Anchor a moved legend box to the plot corner nearest its centre,
    /// with the offset that keeps it where it is drawn. A box dragged next
    /// to another corner then keeps its distance from that corner when the
    /// plot is resized, as a box left in its own corner does. A box that
    /// shares its corner with the size legend stays on that corner, so the
    /// size legend keeps standing beside it.
    fn reanchor_legend(&mut self, measure: &dyn MeasureText) {
        use crate::legend::LegendCorner;
        if self
            .size_legend
            .as_ref()
            .is_some_and(|size| size.visible && size.corner == self.legend.corner)
        {
            return;
        }
        let Ok(da) = self.data_area() else {
            return;
        };
        let area = RectF {
            x: da.x as f32,
            y: da.y as f32,
            width: da.width as f32,
            height: da.height as f32,
        };
        let lg = &self.legend;
        let extents = measure.measure_rich(&lg.content);
        let rect = super::legend_rect_in(
            area,
            lg.corner,
            lg.padding,
            (lg.offset_x, lg.offset_y),
            extents,
        );
        let (cx, cy) = rect.center();
        let left = cx < area.x + area.width * 0.5;
        let top = cy < area.y + area.height * 0.5;
        let corner = match (left, top) {
            (true, true) => LegendCorner::TopLeft,
            (false, true) => LegendCorner::TopRight,
            (true, false) => LegendCorner::BottomLeft,
            (false, false) => LegendCorner::BottomRight,
        };
        if corner == lg.corner {
            return;
        }
        let base = super::legend_rect_in(area, corner, lg.padding, (0.0, 0.0), extents);
        self.legend.corner = corner;
        self.legend.offset_x = rect.x - base.x;
        self.legend.offset_y = rect.y - base.y;
    }

    /// Subplot frame rule (#205): translate subplot `i`'s `chart_area`, or
    /// move one of its edges, by whole pixels. With the pointer `at`, the
    /// step is how far the rounded pointer moved, so sub-pixel deltas add
    /// up across moves; without it the delta is rounded. A frame moved past
    /// the top or left edge shifts every chart area by the overshoot, so
    /// the layout keeps its shape in non-negative coordinates. An edge move
    /// is rejected when the frame would lose its last pixel or the
    /// subplot's plot would not fit in it ([`Self::data_area`]).
    /// A docked track's frame (#647) is placed by its dock, so a drag edits
    /// the dock: moving the frame across its side moves the track away from
    /// the plot or towards it (`gap`, at least 0); its outer edge resizes
    /// its `thickness`, and its inner edge moves `gap` and `thickness`
    /// together, so the outer edge stays. Along the side it is locked: a
    /// move along it, and the two edges across it, are rejected, as is an
    /// edit that changes nothing or leaves a thickness under
    /// [`TrackDock::MIN_THICKNESS`](crate::layer::TrackDock::MIN_THICKNESS).
    /// The caller places the tracks again.
    fn nudge_docked_frame(
        &mut self,
        index: usize,
        edge: Option<&Side>,
        at: Option<[f32; 2]>,
        dx: f32,
        dy: f32,
    ) -> NudgeResult {
        let reject = NudgeResult::Rejected(NudgeReject::OutOfBounds);
        let Some(mut dock) = self.subplots.get(index).and_then(|s| s.placed_dock()) else {
            return reject;
        };
        let Some(outer) = dock.side.side() else {
            return self.nudge_docked_ring(index, edge.is_some(), at, dx, dy);
        };
        // The pointer's whole-pixel step outward, away from the plot.
        let (from, delta, sign) = match outer {
            Side::Left => (at.map(|p| p[0]), dx, -1.0),
            Side::Right => (at.map(|p| p[0]), dx, 1.0),
            Side::Top => (at.map(|p| p[1]), dy, -1.0),
            Side::Bottom => (at.map(|p| p[1]), dy, 1.0),
        };
        let step = match from {
            Some(from) => (from + delta).round() - from.round(),
            None => delta.round(),
        };
        if !step.is_finite() || step == 0.0 {
            return reject;
        }
        let out = sign * step;
        let inner = match outer {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
            Side::Top => Side::Bottom,
            Side::Bottom => Side::Top,
        };
        match edge {
            None => dock.gap = (dock.gap + out).max(0.0),
            Some(side) if *side == outer => dock.thickness += out,
            Some(side) if *side == inner => {
                let moved = out.max(-dock.gap);
                dock.gap += moved;
                dock.thickness -= moved;
            }
            Some(_) => return reject,
        }
        let before = self.subplots[index].dock;
        if Some(dock) == before
            || !dock.thickness.is_finite()
            || dock.thickness < crate::layer::TrackDock::MIN_THICKNESS
        {
            return reject;
        }
        self.subplots[index].dock = Some(dock);
        // The placed track must keep a plot and a place on the canvas; one
        // past the top or left edge shifts the document when it is placed.
        if self.docked_origin(index).is_none() {
            self.subplots[index].dock = before;
            return reject;
        }
        NudgeResult::Moved
    }

    /// A drag of docked ring `index` (#666): it moves radially only. A move
    /// of its frame moves the ring away from the parent's ring or towards
    /// it (`gap`, at least 0); a drag of an edge resizes its `thickness`,
    /// the edge away from the parent moving. The step is the pointer's
    /// change of distance from the centre in whole pixels, or `dx` without
    /// a pointer (a keyboard nudge: right is outward). Rejected like a
    /// track's drag.
    fn nudge_docked_ring(
        &mut self,
        index: usize,
        edge: bool,
        at: Option<[f32; 2]>,
        dx: f32,
        dy: f32,
    ) -> NudgeResult {
        let reject = NudgeResult::Rejected(NudgeReject::OutOfBounds);
        let (Some(mut dock), Some((center, ..))) = (
            self.subplots.get(index).and_then(|s| s.placed_dock()),
            self.docked_ring(index),
        ) else {
            return reject;
        };
        let distance =
            |p: [f32; 2]| (f64::from(p[0]) - center[0]).hypot(f64::from(p[1]) - center[1]) as f32;
        // The step outward, away from the centre.
        let outward = match at {
            Some(p) => distance([p[0] + dx, p[1] + dy]).round() - distance(p).round(),
            None => dx.round(),
        };
        if !outward.is_finite() || outward == 0.0 {
            return reject;
        }
        // Away from the parent's ring: outward for an outer ring, towards
        // the centre for an inner one.
        let away = if dock.side == crate::layer::DockSide::Outer {
            outward
        } else {
            -outward
        };
        if edge {
            dock.thickness += away;
        } else {
            dock.gap = (dock.gap + away).max(0.0);
        }
        let before = self.subplots[index].dock;
        if Some(dock) == before
            || !dock.thickness.is_finite()
            || dock.thickness < crate::layer::TrackDock::MIN_THICKNESS
        {
            return reject;
        }
        self.subplots[index].dock = Some(dock);
        if self.docked_origin(index).is_none() {
            self.subplots[index].dock = before;
            return reject;
        }
        NudgeResult::Moved
    }

    fn nudge_subplot_frame(
        &mut self,
        element: &Element,
        at: Option<[f32; 2]>,
        dx: f32,
        dy: f32,
    ) -> NudgeResult {
        let reject = NudgeResult::Rejected(NudgeReject::OutOfBounds);
        let (index, edge) = match element {
            Element::SubplotFrame(index) => (*index, None),
            Element::SubplotFrameEdge(index, side) => (*index, Some(side)),
            _ => return reject,
        };
        let Some(rect) = self.subplots.get(index).map(|s| s.config.chart_area.0) else {
            return reject;
        };
        if self.subplots[index].placed_dock().is_some() {
            return self.nudge_docked_frame(index, edge, at, dx, dy);
        }
        let step = |from: Option<f32>, delta: f32| -> i64 {
            let moved = match from {
                Some(from) => (from + delta).round() - from.round(),
                None => delta.round(),
            };
            if moved.is_finite() { moved as i64 } else { 0 }
        };
        let sx = step(at.map(|p| p[0]), dx);
        let sy = step(at.map(|p| p[1]), dy);
        let (mut x, mut y) = (i64::from(rect.x), i64::from(rect.y));
        let (mut w, mut h) = (i64::from(rect.width), i64::from(rect.height));
        match edge {
            None => {
                x += sx;
                y += sy;
            }
            Some(Side::Left) => {
                x += sx;
                w -= sx;
            }
            Some(Side::Right) => w += sx,
            Some(Side::Top) => {
                y += sy;
                h -= sy;
            }
            Some(Side::Bottom) => h += sy,
        }
        if (x, y, w, h)
            == (
                i64::from(rect.x),
                i64::from(rect.y),
                rect.width.into(),
                rect.height.into(),
            )
        {
            return reject;
        }
        let (shift_x, shift_y) = ((-x).max(0), (-y).max(0));
        let fits = |v: i64| u32::try_from(v).ok();
        let (Some(nx), Some(ny), Some(nw), Some(nh)) =
            (fits(x + shift_x), fits(y + shift_y), fits(w), fits(h))
        else {
            return reject;
        };
        let moved = super::Rect {
            x: nx,
            y: ny,
            width: nw,
            height: nh,
        };
        if nw == 0 || nh == 0 || nx.checked_add(nw).is_none() || ny.checked_add(nh).is_none() {
            return reject;
        }
        // The plot depends on the frame's size only, so a translation never
        // needs the check.
        if edge.is_some() {
            let Some(mut probe) = self.subplot_config(index) else {
                return reject;
            };
            probe.chart_area.0 = moved;
            if probe.data_area().is_err() {
                return reject;
            }
        }
        if shift_x > 0 || shift_y > 0 {
            self.translate_areas(shift_x, shift_y);
        }
        self.subplots[index].config.chart_area.0 = moved;
        NudgeResult::Moved
    }

    /// Whole-data-area rule (drag-to-move): translate without resizing by
    /// shifting opposite margins in tandem. Each axis component applies
    /// independently and clamps at the chart edge (a blocked horizontal move
    /// doesn't kill a valid vertical one), so the area slides along the
    /// boundary like any draggable box.
    fn nudge_data_area(&mut self, dx: f32, dy: f32) -> NudgeResult {
        let mut moved = false;

        if dx != 0.0 {
            let new_left = self.left_y.out_margin + dx;
            // The right band is group geometry (overlay axes share it), so
            // the move starts from the group's band, not the parent's own.
            let new_right = super::right_out_margin_effective(self) - dx;
            if new_left >= 0.0 && new_right >= 0.0 {
                self.left_y.out_margin = new_left;
                self.right_y.out_margin = new_right;
                super::sync_overlay_right_margins(self);
                moved = true;
            }
        }
        if dy != 0.0 {
            // The top band is group geometry too (overlay X axes share it).
            let new_top = super::top_out_margin_effective(self) + dy;
            let new_bottom = self.bottom_x.out_margin - dy;
            if new_top >= 0.0 && new_bottom >= 0.0 {
                self.top_x.out_margin = new_top;
                self.bottom_x.out_margin = new_bottom;
                super::sync_overlay_top_margins(self);
                moved = true;
            }
        }

        if moved {
            NudgeResult::Moved
        } else {
            NudgeResult::Rejected(NudgeReject::OutOfBounds)
        }
    }

    /// Polar: the radius axis ray turns around the centre. With the pointer,
    /// the ray follows its angle exactly; without it, a point on the outer
    /// ring follows the drag's component across the ray. The angle axis is
    /// the outer ring, the data boundary, and has no move.
    fn nudge_polar_axis(
        &mut self,
        side: Side,
        at: Option<[f32; 2]>,
        dx: f32,
        dy: f32,
    ) -> NudgeResult {
        if side != Side::Left {
            return NudgeResult::Rejected(NudgeReject::OutOfBounds);
        }
        let Some(geometry) = self.polar_geometry() else {
            return NudgeResult::Rejected(NudgeReject::OutOfBounds);
        };
        let Some(polar) = self.polar_mut() else {
            return NudgeResult::Rejected(NudgeReject::OutOfBounds);
        };
        let turned = at
            .and_then(|p| {
                let before = geometry.screen_angle_of(p)?;
                let after = geometry.screen_angle_of([p[0] + dx, p[1] + dy])?;
                let mut turn = (after - before).to_degrees();
                if turn > 180.0 {
                    turn -= 360.0;
                } else if turn < -180.0 {
                    turn += 360.0;
                }
                Some(turn)
            })
            .or_else(|| {
                if geometry.radius <= 0.0 {
                    return None;
                }
                let s = polar.ray_side();
                Some(f64::from((dx * s[0] + dy * s[1]) / geometry.radius).to_degrees())
            });
        let Some(turn) = turned else {
            return NudgeResult::Rejected(NudgeReject::OutOfBounds);
        };
        polar.turn_ray(turn);
        NudgeResult::Moved
    }

    /// Polar: the angle tick labels move along their spokes by the drag's
    /// radial component at the pointer (`label_offset_y`, outward positive);
    /// the radius tick labels move in the ray frame (`label_offset_x` along,
    /// `label_offset_y` across). The moved labels must stay grabbable, as
    /// every other element.
    fn nudge_polar_axis_label(
        &mut self,
        side: Side,
        measure: &dyn MeasureText,
        at: Option<[f32; 2]>,
        dx: f32,
        dy: f32,
    ) -> NudgeResult {
        let reject = NudgeResult::Rejected(NudgeReject::OutOfBounds);
        let Some(geometry) = self.polar_geometry() else {
            return reject;
        };
        let Some(polar) = self.polar() else {
            return reject;
        };
        let element = Element::AxisLabel(side.clone());
        let delta = match side {
            Side::Bottom => {
                let spoke = at
                    .and_then(|p| geometry.spoke_direction(p))
                    .unwrap_or_else(|| {
                        let a = polar.zero_angle_degrees.to_radians();
                        [a.cos() as f32, -(a.sin() as f32)]
                    });
                (0.0, dx * spoke[0] + dy * spoke[1])
            }
            Side::Left => {
                let dir = polar.ray_direction();
                let across_dir = polar.ray_side();
                (
                    dx * dir[0] + dy * dir[1],
                    dx * across_dir[0] + dy * across_dir[1],
                )
            }
            Side::Top | Side::Right => return reject,
        };
        let Some(previous) = self.offset_of(&element) else {
            return reject;
        };
        self.set_offset(&element, (previous.0 + delta.0, previous.1 + delta.1));
        if self.grabbable(&element, measure) != Some(true) {
            self.set_offset(&element, previous);
            return reject;
        }
        NudgeResult::Moved
    }

    /// Polar: one category's angle label moves by the whole drag, stored in
    /// its own spoke's frame (`Category::label_offset`, #309), so it keeps
    /// its place beside the spoke when the chart turns. It must stay
    /// grabbable, as every other element.
    fn nudge_polar_category_label(
        &mut self,
        index: usize,
        measure: &dyn MeasureText,
        dx: f32,
        dy: f32,
    ) -> NudgeResult {
        let reject = NudgeResult::Rejected(NudgeReject::OutOfBounds);
        let Some(map) = self.polar_angle_map() else {
            return reject;
        };
        let angle = map.screen_angle(index as f64);
        let spoke = [angle.cos() as f32, -(angle.sin() as f32)];
        let [along, across] = crate::polar::screen_to_spoke_offset(spoke, [dx, dy]);
        let element = Element::CategoryLabel(index);
        let set = |config: &mut Config, offset: [f32; 2]| {
            if let Some(category) = config
                .bottom_x
                .categories
                .as_mut()
                .and_then(|categories| std::sync::Arc::make_mut(categories).get_mut(index))
            {
                category.label_offset = offset;
            }
        };
        let Some(previous) = self
            .bottom_x
            .categories
            .as_deref()
            .and_then(|categories| categories.get(index))
            .map(|c| c.label_offset)
        else {
            return reject;
        };
        set(self, [previous[0] + along, previous[1] + across]);
        if self.grabbable(&element, measure) != Some(true) {
            set(self, previous);
            return reject;
        }
        NudgeResult::Moved
    }

    /// 3D: a box axis moves along its edge's outward screen normal by the
    /// drag's component on it (`line_offset`), carrying its ticks and
    /// labels; the top axis is not drawn.
    fn nudge_box_axis(
        &mut self,
        side: &Side,
        measure: &dyn MeasureText,
        dx: f32,
        dy: f32,
    ) -> NudgeResult {
        let reject = NudgeResult::Rejected(NudgeReject::OutOfBounds);
        let Some(edge) = crate::ternary::side_component(side).and_then(|k| self.box_axis_edge(k))
        else {
            return reject;
        };
        let n = edge.normal;
        let d = dx * n[0] + dy * n[1];
        if d == 0.0 {
            return NudgeResult::Moved;
        }
        let previous = axis_ref(self, side).line_offset;
        axis_mut(self, side).line_offset = previous + d;
        if self.grabbable(&Element::Axis(side.clone()), measure) != Some(true) {
            axis_mut(self, side).line_offset = previous;
            return reject;
        }
        NudgeResult::Moved
    }

    /// 3D: a box axis' tick labels move in its edge frame, `label_offset_x`
    /// along the edge and `label_offset_y` along its outward normal.
    fn nudge_box_axis_label(
        &mut self,
        side: &Side,
        measure: &dyn MeasureText,
        dx: f32,
        dy: f32,
    ) -> NudgeResult {
        let reject = NudgeResult::Rejected(NudgeReject::OutOfBounds);
        let Some(edge) = crate::ternary::side_component(side).and_then(|k| self.box_axis_edge(k))
        else {
            return reject;
        };
        let along = edge.direction();
        let n = edge.normal;
        let element = Element::AxisLabel(side.clone());
        let Some(previous) = self.offset_of(&element) else {
            return reject;
        };
        self.set_offset(
            &element,
            (
                previous.0 + dx * along[0] + dy * along[1],
                previous.1 + dx * n[0] + dy * n[1],
            ),
        );
        if self.grabbable(&element, measure) != Some(true) {
            self.set_offset(&element, previous);
            return reject;
        }
        NudgeResult::Moved
    }

    /// Ternary: an edge moves along its outward normal by the drag's
    /// component on it (`line_offset`, outward positive), carrying its ticks
    /// and labels; the top axis is not drawn. The moved edge must stay
    /// grabbable, as every other element.
    fn nudge_ternary_axis(
        &mut self,
        side: &Side,
        measure: &dyn MeasureText,
        dx: f32,
        dy: f32,
    ) -> NudgeResult {
        let reject = NudgeResult::Rejected(NudgeReject::OutOfBounds);
        let (Some(k), Some(g)) = (
            crate::ternary::side_component(side),
            self.ternary_geometry(),
        ) else {
            return reject;
        };
        let n = g.outward_normal(k);
        let d = dx * n[0] + dy * n[1];
        if d == 0.0 {
            // A drag along the edge: nothing to move, but not an error.
            return NudgeResult::Moved;
        }
        let previous = axis_ref(self, side).line_offset;
        axis_mut(self, side).line_offset = previous + d;
        if self.grabbable(&Element::Axis(side.clone()), measure) != Some(true) {
            axis_mut(self, side).line_offset = previous;
            return reject;
        }
        NudgeResult::Moved
    }

    /// Ternary: an edge's tick labels move in the edge frame,
    /// `label_offset_x` along the edge (from its 0 towards its 100 % corner)
    /// and `label_offset_y` along its outward normal.
    fn nudge_ternary_axis_label(
        &mut self,
        side: &Side,
        measure: &dyn MeasureText,
        dx: f32,
        dy: f32,
    ) -> NudgeResult {
        let reject = NudgeResult::Rejected(NudgeReject::OutOfBounds);
        let (Some(k), Some(g)) = (
            crate::ternary::side_component(side),
            self.ternary_geometry(),
        ) else {
            return reject;
        };
        let along = g.edge_direction(k);
        let n = g.outward_normal(k);
        let element = Element::AxisLabel(side.clone());
        let Some(previous) = self.offset_of(&element) else {
            return reject;
        };
        self.set_offset(
            &element,
            (
                previous.0 + dx * along[0] + dy * along[1],
                previous.1 + dx * n[0] + dy * n[1],
            ),
        );
        if self.grabbable(&element, measure) != Some(true) {
            self.set_offset(&element, previous);
            return reject;
        }
        NudgeResult::Moved
    }

    /// Detached-axis drag rule: the axis line (with its ticks and labels)
    /// moves only **perpendicular to itself** — y-axes horizontally, x-axes
    /// vertically — via `line_offset`. The parallel component is discarded.
    /// The data area / grid / data transform are untouched, so tick positions
    /// along the axis stay aligned with the data; the constraint is only that
    /// the axis line, where [`axis_anchor`] draws it, stays inside the chart
    /// area (it may cross into the data area, e.g. a y-axis at x = 0).
    fn nudge_axis(&mut self, side: Side, dx: f32, dy: f32) -> NudgeResult {
        let d = match side {
            Side::Left | Side::Right => dx,
            Side::Top | Side::Bottom => dy,
        };
        if d == 0.0 {
            // Pure parallel drag — nothing to move, but not an error.
            return NudgeResult::Moved;
        }
        let Ok(da) = self.data_area() else {
            return NudgeResult::Rejected(NudgeReject::OutOfBounds);
        };
        let new_offset = axis_ref(self, &side).line_offset + d;

        // The shifted axis line must stay inside the chart area.
        let (anchor, _) = axis_anchor(
            side.clone(),
            &RectF::from_rect(&da),
            super::axis_cross(self, &side),
        );
        let line_pos = match side {
            Side::Left | Side::Right => anchor.0 + new_offset,
            Side::Top | Side::Bottom => anchor.1 + new_offset,
        };
        let ca = &self.chart_area;
        let (lo, hi) = match side {
            Side::Left | Side::Right => (ca.x as f32, (ca.x + ca.width) as f32),
            Side::Top | Side::Bottom => (ca.y as f32, (ca.y + ca.height) as f32),
        };
        if line_pos < lo || line_pos > hi {
            return NudgeResult::Rejected(NudgeReject::OutOfBounds);
        }
        axis_mut(self, &side).line_offset = new_offset;
        NudgeResult::Moved
    }

    /// Colourbar-axis drag rule: detach the z-axis chrome perpendicular to the
    /// strip without moving the strip, its title, the data area, or the z
    /// transform. Labels follow the line/ticks because they share
    /// `colorbar.axis.line_offset` in the renderer.
    fn nudge_colorbar_axis(&mut self, measure: &dyn MeasureText, dx: f32, dy: f32) -> NudgeResult {
        let Some(bar) = self.colorbar.as_ref() else {
            return NudgeResult::Rejected(NudgeReject::OutOfBounds);
        };
        let side = bar.side.clone();
        let d = match side {
            Side::Left | Side::Right => dx,
            Side::Top | Side::Bottom => dy,
        };
        if d == 0.0 {
            return NudgeResult::Moved;
        }
        let Ok(da) = self.data_area() else {
            return NudgeResult::Rejected(NudgeReject::OutOfBounds);
        };
        let rect = placed_colorbar_rect(self, &da, bar, measure);
        let new_offset = bar.axis.line_offset + d;
        // The axis runs along the strip's outer long edge, where
        // `point_on_rect_side` puts it.
        let (line_x, line_y) = point_on_rect_side(0.0, &side, &rect);
        let line_pos = match side {
            Side::Left | Side::Right => line_x + new_offset,
            Side::Top | Side::Bottom => line_y + new_offset,
        };
        let ca = &self.chart_area;
        let (lo, hi) = match side {
            Side::Left | Side::Right => (ca.x as f32, (ca.x + ca.width) as f32),
            Side::Top | Side::Bottom => (ca.y as f32, (ca.y + ca.height) as f32),
        };
        if line_pos < lo || line_pos > hi {
            return NudgeResult::Rejected(NudgeReject::OutOfBounds);
        }
        // Read above; a document without a colourbar rejects the nudge, the
        // same answer the rule gives at its start.
        let Some(bar) = self.colorbar.as_mut() else {
            return NudgeResult::Rejected(NudgeReject::OutOfBounds);
        };
        bar.axis.line_offset = new_offset;
        NudgeResult::Moved
    }

    /// Colourbar-edge rule (resize handles): the dragged edge grows the
    /// dimension it belongs to.
    ///
    /// Which dimension that is comes from the bar's orientation, not the handle:
    /// on a vertical bar the left/right edges are `thickness_px` and the
    /// top/bottom edges are `length_frac`. The sign is "away from the strip's
    /// centre grows it", the same shape as `nudge_data_area_edge`'s per-side sign.
    ///
    /// The anchor decides how a size change moves the edge under the pointer, so
    /// the delta is scaled to keep the two together: with `BarAlign::Center` both
    /// ends move by half, so the size has to change by twice the drag. With
    /// `Start` / `End` one end is pinned and the free end carries the whole
    /// change — dragging the *pinned* end's handle still resizes, from the free
    /// end, which is what an anchored box does.
    ///
    /// `thickness_px` needs no such factor. The band anchor pins the edge named
    /// by `bar.side`, so changing thickness alone already makes the opposite,
    /// inner edge follow its handle. When the pinned outer edge itself is
    /// dragged, the strip is translated by the same pointer delta as the size
    /// change. That keeps the opposite edge fixed and puts the grabbed edge
    /// under the pointer instead of leaving it behind at the band anchor.
    fn nudge_colorbar_edge(
        &mut self,
        side: Side,
        measure: &dyn MeasureText,
        dx: f32,
        dy: f32,
    ) -> NudgeResult {
        let Some(bar) = self.colorbar.as_ref() else {
            return NudgeResult::Rejected(NudgeReject::OutOfBounds);
        };
        // Growth is the drag projected onto the edge's outward normal.
        let growth = match side {
            Side::Left => -dx,
            Side::Right => dx,
            Side::Top => -dy,
            Side::Bottom => dy,
        };
        if growth == 0.0 {
            // Motion parallel to this edge — nothing to resize, not an error.
            return NudgeResult::Moved;
        }
        let bar_vertical = matches!(bar.side, Side::Left | Side::Right);
        let edge_vertical = matches!(side, Side::Left | Side::Right);
        // A vertical bar's left/right edges are its thickness; so are a
        // horizontal bar's top/bottom edges.
        let edge_is_thickness = bar_vertical == edge_vertical;

        if edge_is_thickness {
            let old_thickness = bar.thickness_px;
            let old_offset_x = bar.offset_x;
            let old_offset_y = bar.offset_y;
            let new = old_thickness + growth;
            if new < 0.0 {
                return NudgeResult::Rejected(NudgeReject::OutOfBounds);
            }
            // The edge across from the grabbed one stays where it is drawn.
            // The layout pins a strip's outer edge to its band and a 3D
            // chart's strip may be pinned by its inner edge next to the box
            // instead (#578), so the offset that holds it is read from the
            // strip as placed before and after the new thickness: an offset
            // only translates the placed strip.
            let held = |rect: RectF| match side {
                Side::Left => rect.x + rect.width,
                Side::Right => rect.x,
                Side::Top => rect.y + rect.height,
                Side::Bottom => rect.y,
            };
            let Ok(da) = self.data_area() else {
                return NudgeResult::Rejected(NudgeReject::OutOfBounds);
            };
            let before = held(placed_colorbar_rect(self, &da, bar, measure));
            // Growing the strip grows its band, which shrinks the data area —
            // so the same check `nudge_data_area_edge` makes applies, by the
            // same write-then-revert (no Config clone on a pointer-move path
            // beyond the base-panel expansion of a layered document).
            // Thickness and the offset are one transaction: a rejected
            // resize must not leave the strip translated.
            // The bar was read above; a document without one rejects the
            // nudge, the same answer the rule gives at its start.
            {
                let Some(bar) = self.colorbar.as_mut() else {
                    return NudgeResult::Rejected(NudgeReject::OutOfBounds);
                };
                bar.thickness_px = new;
            }
            let revert = |cfg: &mut Self| {
                if let Some(bar) = cfg.colorbar.as_mut() {
                    bar.thickness_px = old_thickness;
                    bar.offset_x = old_offset_x;
                    bar.offset_y = old_offset_y;
                }
                NudgeResult::Rejected(NudgeReject::OutOfBounds)
            };
            let (Ok(da), Some(bar)) = (self.data_area(), self.colorbar.as_ref()) else {
                return revert(self);
            };
            let shift = before - held(placed_colorbar_rect(self, &da, bar, measure));
            if !shift.is_finite() {
                return revert(self);
            }
            if let Some(bar) = self.colorbar.as_mut() {
                if bar_vertical {
                    bar.offset_x = old_offset_x + shift;
                } else {
                    bar.offset_y = old_offset_y + shift;
                }
            }
            return NudgeResult::Moved;
        }

        let Ok(da) = self.data_area() else {
            return NudgeResult::Rejected(NudgeReject::OutOfBounds);
        };
        let span = if bar_vertical {
            da.height as f32
        } else {
            da.width as f32
        };
        if span <= 0.0 {
            return NudgeResult::Rejected(NudgeReject::OutOfBounds);
        }
        let factor = match bar.align {
            crate::config::BarAlign::Center => 2.0,
            crate::config::BarAlign::Start | crate::config::BarAlign::End => 1.0,
        };
        let new = bar.length_frac + factor * growth / span;
        // `Config::validate`'s range: a strip of zero length has no pixel to
        // hold a colour, and one longer than its side runs past the axis it is
        // labelled against.
        if !(new > 0.0 && new <= 1.0) {
            return NudgeResult::Rejected(NudgeReject::OutOfBounds);
        }
        let Some(bar) = self.colorbar.as_mut() else {
            return NudgeResult::Rejected(NudgeReject::OutOfBounds);
        };
        bar.length_frac = new;
        NudgeResult::Moved
    }

    /// Data-area-edge rule (resize handles): one boundary moves by adjusting
    /// that side's `out_margin`, perpendicular only. The data area — and with
    /// it both the tick raster and the GPU data transform — derives from the
    /// margins, so data and ticks move as one.
    fn nudge_data_area_edge(&mut self, side: Side, dx: f32, dy: f32) -> NudgeResult {
        // Screen delta → out_margin delta. Moving an edge toward the chart
        // center grows its margin; toward the chart edge shrinks it.
        let dm = match side {
            Side::Left => dx,
            Side::Right => -dx,
            Side::Top => dy,
            Side::Bottom => -dy,
        };
        if dm == 0.0 {
            return NudgeResult::Moved;
        }
        let old = match side {
            // The right and top bands are group geometry shared with the
            // overlay axes.
            Side::Right => super::right_out_margin_effective(self),
            Side::Top => super::top_out_margin_effective(self),
            Side::Bottom | Side::Left => axis_ref(self, &side).out_margin,
        };
        let new = old + dm;
        if new < 0.0 {
            return NudgeResult::Rejected(NudgeReject::OutOfBounds);
        }
        let backup = self.clone();
        axis_mut(self, &side).out_margin = new;
        match side {
            Side::Right => super::sync_overlay_right_margins(self),
            Side::Top => super::sync_overlay_top_margins(self),
            Side::Bottom | Side::Left => {}
        }
        // The shifted margin must still leave a valid data area.
        if self.data_area().is_err() {
            *self = backup;
            return NudgeResult::Rejected(NudgeReject::OutOfBounds);
        }
        NudgeResult::Moved
    }
}

// Invariant tests.

#[cfg(test)]
mod tests {
    use super::*;
    use crate::select::tests::LaysOut;
    use crate::text::rich_segments_from_text;

    /// The default config with a visible chart title: a title that draws
    /// nothing cannot be grabbed, so it has no move.
    fn titled_config() -> Config {
        let mut cfg = crate::defaults::config();
        cfg.chart_title.text.segments = rich_segments_from_text("T");
        cfg
    }

    /// The legend box as drawn: its corner of the data area, moved by its
    /// offsets.
    fn legend_box(cfg: &Config) -> RectF {
        let da = cfg.data_area().unwrap();
        let area = RectF {
            x: da.x as f32,
            y: da.y as f32,
            width: da.width as f32,
            height: da.height as f32,
        };
        let lg = &cfg.legend;
        let m = LaysOut.measure_rich(&lg.content);
        super::super::legend_rect_in(area, lg.corner, lg.padding, (lg.offset_x, lg.offset_y), m)
    }

    // A legend dragged next to another plot corner is anchored there, drawn
    // where it was dropped, and keeps its distance from that corner when
    // the plot is resized (blind test 0.20: a box dragged to the lower left
    // drifted into the data when the chart grew). A small drag keeps the
    // corner it has.
    #[test]
    fn a_dragged_legend_anchors_to_the_nearest_plot_corner() {
        use crate::legend::LegendCorner;
        let mut cfg = crate::defaults::config();
        cfg.legend.visible = true;
        cfg.legend.corner = LegendCorner::TopRight;
        cfg.legend.content.segments = rich_segments_from_text("Normal, Tumour");
        let start = legend_box(&cfg);
        assert_eq!(
            cfg.nudge(Element::Legend, &LaysOut, -12.0, 9.0),
            NudgeResult::Moved
        );
        assert_eq!(cfg.legend.corner, LegendCorner::TopRight);
        assert_eq!((cfg.legend.offset_x, cfg.legend.offset_y), (-12.0, 9.0));
        let da = cfg.data_area().unwrap();
        let (dx, dy) = (
            -(da.width as f32) + start.width + 40.0,
            da.height as f32 - start.height - 30.0,
        );
        let before = legend_box(&cfg);
        assert_eq!(
            cfg.nudge(Element::Legend, &LaysOut, dx, dy),
            NudgeResult::Moved
        );
        assert_eq!(cfg.legend.corner, LegendCorner::BottomLeft);
        let dropped = legend_box(&cfg);
        assert!((dropped.x - (before.x + dx)).abs() < 1e-3, "{dropped:?}");
        assert!((dropped.y - (before.y + dy)).abs() < 1e-3, "{dropped:?}");
        let gap = |cfg: &Config| {
            let da = cfg.data_area().unwrap();
            let b = legend_box(cfg);
            (
                b.x - da.x as f32,
                (da.y + da.height) as f32 - (b.y + b.height),
            )
        };
        let kept = gap(&cfg);
        cfg.chart_area.0.width += 220;
        cfg.chart_area.0.height += 160;
        let after = gap(&cfg);
        assert!((after.0 - kept.0).abs() < 1e-3, "{kept:?} -> {after:?}");
        assert!((after.1 - kept.1).abs() < 1e-3, "{kept:?} -> {after:?}");
    }

    // data_area() must be identical before and after nudge().
    #[test]
    fn nudge_preserves_data_area() {
        let mut cfg = titled_config();
        let da_before = cfg.data_area().unwrap();
        let r = cfg.nudge(Element::ChartTitle, &LaysOut, 5.0, 3.0);
        assert_eq!(r, NudgeResult::Moved);
        let da_after = cfg.data_area().unwrap();
        assert_eq!(da_before, da_after);
    }

    // On Rejected, Config must remain unchanged.
    #[test]
    fn nudge_rejected_preserves_state() {
        let mut cfg = titled_config();
        let before = cfg.clone();
        let r = cfg.nudge(Element::ChartTitle, &LaysOut, -1e6, 0.0);
        assert_eq!(r, NudgeResult::Rejected(NudgeReject::OutOfBounds));
        assert_eq!(cfg, before);
    }

    // On Moved, only the target offset must change. The tick labels are
    // contained on their drawn parts, which the model places under any
    // measure (#160): a plain fixed-width measure moves them as the layout
    // measure does.
    #[test]
    fn nudge_moved_changes_only_target_offset() {
        let before = crate::defaults::config();
        let mut expected = before.clone();
        expected.left_y.label_style.label_offset_x += 1.0;
        for measure in [
            &crate::select::tests::FixedMeasure as &dyn MeasureText,
            &LaysOut,
        ] {
            let mut cfg = before.clone();
            assert_eq!(
                cfg.nudge(Element::AxisLabel(Side::Left), measure, 1.0, 0.0),
                NudgeResult::Moved
            );
            assert_eq!(cfg, expected);
        }
    }

    // A y-axis moves only horizontally, *detached*: the parallel (dy)
    // component is discarded, the motion lands in line_offset, and the data
    // area does NOT move — the axis floats away while tick positions along
    // the axis stay aligned with the data. A drag on the axis element takes
    // the same path.
    #[test]
    fn y_axis_nudge_and_drag_detach_horizontally_and_keep_data_area() {
        use crate::drag::Draggable;
        use crate::select::AxisElement;

        let mut cfg = crate::defaults::config();
        let da_before = cfg.data_area().unwrap();
        let margin_before = cfg.left_y.out_margin;

        let r = cfg.nudge(Element::Axis(Side::Left), &LaysOut, 10.0, 999.0);
        assert_eq!(r, NudgeResult::Moved);
        assert_eq!(cfg.left_y.line_offset, 10.0);
        // Layout untouched — margin and data area identical.
        assert_eq!(cfg.left_y.out_margin, margin_before);
        assert_eq!(cfg.data_area().unwrap(), da_before);

        let mut dragged = crate::defaults::config();
        let el = AxisElement { side: Side::Left };
        assert_eq!(
            el.drag_by(&mut dragged, &LaysOut, 12.0, -40.0),
            NudgeResult::Moved
        );
        assert_eq!(dragged.left_y.line_offset, 12.0);
        assert_eq!(dragged.left_y.out_margin, margin_before);
        assert_eq!(dragged.data_area().unwrap(), da_before);
    }

    // An x-axis moves only vertically (the dx component is discarded), by
    // nudge or by drag, and neither its margin nor the data area moves.
    #[test]
    fn x_axis_nudge_and_drag_detach_vertically_and_keep_data_area() {
        use crate::drag::Draggable;
        use crate::select::AxisElement;

        let mut cfg = crate::defaults::config();
        let da_before = cfg.data_area().unwrap();
        let margin_before = cfg.bottom_x.out_margin;

        let r = cfg.nudge(Element::Axis(Side::Bottom), &LaysOut, 999.0, -8.0);
        assert_eq!(r, NudgeResult::Moved);
        assert_eq!(cfg.bottom_x.line_offset, -8.0);
        assert_eq!(cfg.bottom_x.out_margin, margin_before);
        assert_eq!(cfg.data_area().unwrap(), da_before);

        let mut dragged = crate::defaults::config();
        let el = AxisElement { side: Side::Bottom };
        assert_eq!(
            el.drag_by(&mut dragged, &LaysOut, -40.0, -6.0),
            NudgeResult::Moved
        );
        assert_eq!(dragged.bottom_x.line_offset, -6.0);
        assert_eq!(dragged.bottom_x.out_margin, margin_before);
        assert_eq!(dragged.data_area().unwrap(), da_before);
    }

    // The detached axis may cross INTO the data area (e.g. y-axis at x = 0)
    // but never leave the chart area.
    #[test]
    fn axis_nudge_allows_crossing_into_data_area() {
        let mut cfg = crate::defaults::config();
        let r = cfg.nudge(Element::Axis(Side::Left), &LaysOut, 50.0, 0.0);
        assert_eq!(r, NudgeResult::Moved);
        assert_eq!(cfg.left_y.line_offset, 50.0);
    }

    #[test]
    fn axis_nudge_rejects_leaving_chart_area() {
        let mut cfg = crate::defaults::config();
        let before = cfg.clone();
        let r = cfg.nudge(Element::Axis(Side::Left), &LaysOut, -1e6, 0.0);
        assert_eq!(r, NudgeResult::Rejected(NudgeReject::OutOfBounds));
        assert_eq!(cfg, before);
    }

    // Data-area edges (resize path) still move via margins.
    #[test]
    fn data_area_edge_nudge_moves_margin_and_data_area() {
        let mut cfg = crate::defaults::config();
        let da_before = cfg.data_area().unwrap();
        let margin_before = cfg.left_y.out_margin;

        let r = cfg.nudge(Element::DataAreaEdge(Side::Left), &LaysOut, 10.0, 999.0);
        assert_eq!(r, NudgeResult::Moved);
        assert_eq!(cfg.left_y.out_margin, margin_before + 10.0);
        let da_after = cfg.data_area().unwrap();
        assert_eq!(da_after.x, da_before.x + 10);
        assert_eq!(da_after.width, da_before.width - 10);
    }

    #[test]
    fn data_area_edge_rejects_negative_margin() {
        let mut cfg = crate::defaults::config();
        let before = cfg.clone();
        let r = cfg.nudge(Element::DataAreaEdge(Side::Left), &LaysOut, -1e6, 0.0);
        assert_eq!(r, NudgeResult::Rejected(NudgeReject::OutOfBounds));
        assert_eq!(cfg, before);
    }

    #[test]
    fn data_area_edge_rejects_margin_overflow() {
        let mut cfg = crate::defaults::config();
        let before = cfg.clone();
        let w = cfg.chart_area.width as f32;
        let r = cfg.nudge(Element::DataAreaEdge(Side::Left), &LaysOut, w * 2.0, 0.0);
        assert_eq!(r, NudgeResult::Rejected(NudgeReject::OutOfBounds));
        assert_eq!(cfg, before);
    }
}

//! egui pointer and key input mapped to figgy's interactions.
//!
//! The routes follow the web wrapper's press, move and release
//! (`crates/web/src/web/picking.rs`): the active annotation layer first,
//! then the selected element's resize handles, then the chart's elements,
//! then data, then the plot area. Positions and deltas are in the target's
//! physical pixels, the document's own pixels here (no display placement).

use renderer::layout::{Element, NudgeResult, SnapGuides};
use renderer::{
    Config, CpuTextMeasure, DataSelectionsConfig, GpuPickRequest, HitMap, LayerRef, PickedData,
    Renderer, TryResolve,
};

use crate::Error;
use crate::slot::{Gesture, HitmapKey, Pointer, Target, WidgetSlot};

/// The input of one frame, gathered from egui by the widget.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Events {
    /// A primary press on the widget, at this point.
    pub(crate) press: Option<[f32; 2]>,
    /// The pointer's movement while the press is held.
    pub(crate) drag: Option<[f32; 2]>,
    /// The primary button was released.
    pub(crate) release: bool,
    /// The primary button is down.
    pub(crate) down: bool,
    /// The pointer over the widget, when it is.
    pub(crate) hover: Option<[f32; 2]>,
    /// Arrow keys while the widget has focus.
    pub(crate) step: Option<(i32, i32)>,
    /// Escape while the widget has focus.
    pub(crate) escape: bool,
    /// Whether the snap modifier (Alt) is held.
    pub(crate) snap_modifier: bool,
    /// The pick reach around drawn ink, in physical pixels.
    pub(crate) reach_px: f32,
    /// A drag that starts on the plot pans the view (the plot's
    /// `allow_drag`) instead of moving the plot area.
    pub(crate) plot_drag_pans: bool,
    /// The typesetting takes the pointer (the plot's `edit_decorations`):
    /// the title, legend, axes, colour bar and annotations select, move and
    /// resize. Off, none of them is hit: the press is on the plot.
    pub(crate) edit: bool,
    /// The plot area moves and resizes with the pointer (`edit`, or the
    /// plot's `allow_plot_area_edit`).
    pub(crate) plot_area_edit: bool,
    /// A click selects data and the plot area (the click's propagation
    /// lets the widget act on it).
    pub(crate) select: bool,
    /// A press asks a data pick (the plot's `select`).
    pub(crate) press_pick: bool,
    /// The pointer asks a hover pick (the plot's `hover`).
    pub(crate) hover_pick: bool,
    /// A wheel or pinch zoom acts this frame: the view moves again after
    /// this frame's input, so the hover pick waits until it holds still.
    pub(crate) zooming: bool,
}

/// What the input asks of the widget after it was applied.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Outcome {
    /// A monotonic plot's plot-area resize to apply with the sources.
    pub(crate) plot_resize: Option<renderer::layout::Rect>,
    /// A pick is pending: draw again to read it.
    pub(crate) repaint: bool,
    /// How far a drag on the plot panned, in physical pixels.
    pub(crate) pan: [f32; 2],
}

/// Applies one frame of input to a registered widget.
pub(crate) fn handle(
    renderer: &mut Renderer,
    slot: &mut WidgetSlot,
    events: &Events,
) -> Result<Outcome, Error> {
    let target = slot.target;
    let mut outcome = Outcome::default();
    sync_hitmap(renderer, target, &mut slot.pointer)?;
    set_snap_modifier(renderer, target, &mut slot.pointer, events.snap_modifier)?;
    // Picks read the ink the chart's first prepare draws: nothing is picked
    // before the widget has a view.
    let drawn = slot.view.is_some();
    if !events.edit {
        // A locked plot holds no element or annotation selection: one left
        // from when it was unlocked is dropped with its box and handles.
        slot.pointer.selected_annotation = None;
        let keeps_plot_area = events.plot_area_edit
            && target.selection(renderer)?.is_some_and(|id| {
                slot.pointer
                    .hitmap
                    .get(id)
                    .is_some_and(|el| el.element_id() == "data_area")
            });
        if !keeps_plot_area && target.selection(renderer)?.is_some() {
            target.set_selection(renderer, None)?;
        }
    }
    if let Some(at) = events.press {
        slot.pointer.pressed = true;
        press(renderer, slot, target, at, events, drawn)?;
    }
    if slot.pointer.pressed
        && let Some([dx, dy]) = events.drag
        && (dx != 0.0 || dy != 0.0)
    {
        let pan = drag(renderer, slot, target, dx, dy, events.plot_drag_pans)?;
        outcome.pan = [outcome.pan[0] + pan[0], outcome.pan[1] + pan[1]];
    }
    // A release the widget did not see (it was not shown that frame) ends
    // the gesture as a release would (B11).
    if slot.pointer.pressed && (events.release || !events.down) {
        slot.pointer.pressed = false;
        outcome.plot_resize = release(renderer, &mut slot.pointer, target, events.select)?;
    }
    if let Some((dx, dy)) = events.step {
        target.step_selection(renderer, dx, dy)?;
    }
    if events.escape {
        clear_selection(renderer, &mut slot.pointer, target)?;
        clear_region(renderer, slot)?;
    }
    if drawn {
        outcome.repaint = hover(renderer, slot, target, events)?;
    }
    Ok(outcome)
}

/// Rebuilds the hit map when its registration set changed. A layer change
/// also ends the gesture and the annotation selection.
fn sync_hitmap(renderer: &Renderer, target: Target, pointer: &mut Pointer) -> Result<(), Error> {
    let config = target.config(renderer)?;
    let key = hitmap_key(config);
    if pointer.hitmap_key == Some(key) {
        return Ok(());
    }
    let layer_changed = pointer.hitmap_key.map(|previous| previous.0) != Some(key.0);
    pointer.hitmap = HitMap::for_active_layer(config);
    pointer.hitmap_key = Some(key);
    pointer.gesture = Gesture::Idle;
    if layer_changed {
        pointer.selected_annotation = None;
    }
    Ok(())
}

fn hitmap_key(config: &Config) -> HitmapKey {
    let layer = config.active_layer();
    let subplot_overlays = match layer {
        LayerRef::Subplot(index) | LayerRef::SubplotOverlay(index, _) => config
            .subplots
            .get(index)
            .map(|subplot| subplot.config.overlays.len()),
        _ => None,
    };
    // A fingerprint of the polar category label counts, folded without a
    // list: each polar category label is its own element (#309).
    let categories = config
        .polar_category_label_counts()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, count| {
            (hash ^ count as u64).wrapping_mul(0x0100_0000_01b3)
        });
    (
        layer,
        config.overlays.len(),
        subplot_overlays,
        config.subplots.len(),
        config
            .overlay_of_layer(layer)
            .map(|overlay| (overlay.link_x, overlay.link_y)),
        categories,
    )
}

/// The snap state of a new drag: on unless the document turns snapping off
/// or the modifier is held ([#440](https://github.com/shim9610/figgy/issues/440)).
fn new_drag_snap(config: &Config, modifier: bool) -> renderer::layout::DragSnap {
    if modifier || !config.snaps_while_dragging() {
        renderer::layout::DragSnap::off()
    } else {
        renderer::layout::DragSnap::new(1.0)
    }
}

fn set_snap_modifier(
    renderer: &mut Renderer,
    target: Target,
    pointer: &mut Pointer,
    held: bool,
) -> Result<(), Error> {
    if pointer.snap_modifier == held {
        return Ok(());
    }
    pointer.snap_modifier = held;
    let enabled = !held && target.config(renderer)?.snaps_while_dragging();
    pointer.drag_snap.set_enabled(enabled);
    if !enabled {
        target.set_snap_guides(renderer, SnapGuides::NONE)?;
        pointer.annotation_guides = SnapGuides::NONE;
    }
    Ok(())
}

fn press(
    renderer: &mut Renderer,
    slot: &mut WidgetSlot,
    target: Target,
    at: [f32; 2],
    events: &Events,
    drawn: bool,
) -> Result<(), Error> {
    let reach_px = events.reach_px;
    let pointer = &mut slot.pointer;
    pointer.gesture = Gesture::Idle;
    pointer.plot_resize = None;
    let config = target.config(renderer)?;
    // A widget's annotations are its own items: they take the pointer
    // whenever they are shown and the plot is unlocked, over the chart's
    // hit map, as the active annotation layer does in the document editors.
    let routes_annotations = events.edit && routes_annotations(config);
    // The active annotation layer: the selected item's handles, then the
    // item under the pointer.
    if let Some(view) = slot.view.as_ref() {
        let map = view.annotation_map();
        if routes_annotations
            && let Some(index) = pointer.selected_annotation
            && let Some(id) = map.find(index)
            && let Some(handle) = map.hit_resize_handle(id, at)
        {
            pointer.gesture = Gesture::Annotation {
                index,
                handle: Some(handle),
            };
            return Ok(());
        }
        if routes_annotations
            && let Some(index) = map
                .hit_test(at)
                .and_then(|id| map.element(id))
                .map(|element| element.index)
        {
            pointer.drag_snap = new_drag_snap(config, pointer.snap_modifier);
            pointer.selected_annotation = Some(index);
            pointer.gesture = Gesture::Annotation {
                index,
                handle: None,
            };
            if target.selection(renderer)?.is_some() {
                target.set_selection(renderer, None)?;
            }
            return Ok(());
        }
    }
    // The size legend lies above the chart's own elements (#798): it reads
    // the series, so the view's route finds it, and it drags as a whole.
    if events.edit
        && let Some(view) = slot.view.as_ref()
        && let Some(renderer::LayerHit::SizeLegend(part)) =
            view.hit_test_active_layer(config, target.series(renderer)?, &pointer.hitmap, at)
    {
        pointer.selected_annotation = None;
        pointer.gesture = Gesture::SizeLegend(part);
        if target.size_legend_selection(renderer)? != Some(part) {
            target.set_size_legend_selection(renderer, Some(part))?;
        }
        return Ok(());
    }
    if target.size_legend_selection(renderer)?.is_some() {
        target.set_size_legend_selection(renderer, None)?;
    }
    let config = target.config(renderer)?;
    let measure = CpuTextMeasure::for_style(&config.draw_style);
    let selected = target.selection(renderer)?;
    // The selected element's resize handles win over hit testing. On a
    // locked plot only the plot area can be selected, where its edit is on.
    if let Some(id) = selected
        && let Some(resizable) = pointer.hitmap.get(id).and_then(|el| el.as_resizable())
        && let Some(handle) = resizable.hit_resize_handle(config, &measure, at[0], at[1])
    {
        pointer.gesture = Gesture::Element {
            id,
            handle: Some(handle),
            at,
        };
        return Ok(());
    }
    // A parent that only holds subplots is hit as a bare frame (#1062).
    let hit = pointer.hitmap.hit_test_drawn(
        config,
        target
            .series(renderer)?
            .iter()
            .map(|series| series.series_id.as_str()),
        &measure,
        at[0],
        at[1],
    );
    let on_plot = hit.is_none_or(|id| {
        pointer
            .hitmap
            .get(id)
            .is_some_and(|el| el.element_id() == "data_area")
    });
    // A locked plot's typesetting takes no pointer: a press on the title,
    // the legend or an axis is a press on the plot, and the plot area is an
    // element only where its edit is on.
    let (hit, on_plot) = if events.edit {
        (hit, on_plot)
    } else {
        (hit.filter(|_| on_plot && events.plot_area_edit), true)
    };
    pointer.drag_snap = new_drag_snap(config, pointer.snap_modifier);
    if routes_annotations || hit.is_some() {
        pointer.selected_annotation = None;
    }
    if !on_plot {
        // A foreground element: select it and drag it.
        if hit != selected {
            target.set_selection(renderer, hit)?;
        }
        if let Some(id) = hit {
            pointer.gesture = Gesture::Element {
                id,
                handle: None,
                at,
            };
        }
        return Ok(());
    }
    // The plot: data first. One pick, read back now, decides whether the
    // press is on a value label (which drags it) or on the plot.
    let document = config.document_area();
    let picked = if drawn && events.press_pick {
        slot.picks += 1;
        target
            .pick_data(renderer, GpuPickRequest::new(at, document, 1.0, reach_px))?
            .resolve_blocking()
            .map_err(|error| Error::from(renderer::FiggyError::from(error)))?
    } else {
        None
    };
    if events.edit
        && let Some(picked @ PickedData::ValueLabel { .. }) = &picked
    {
        if selected.is_some() {
            target.set_selection(renderer, None)?;
        }
        select_data(renderer, target, Some(picked))?;
        slot.pointer.gesture = Gesture::ValueLabel;
        return Ok(());
    }
    slot.pointer.gesture = Gesture::Plot {
        data_area: hit,
        picked,
        at,
    };
    Ok(())
}

/// Applies one move of the drag in progress. Returns how far it panned the
/// view, in physical pixels.
fn drag(
    renderer: &mut Renderer,
    slot: &mut WidgetSlot,
    target: Target,
    dx: f32,
    dy: f32,
    plot_drag_pans: bool,
) -> Result<[f32; 2], Error> {
    let pointer = &mut slot.pointer;
    match std::mem::replace(&mut pointer.gesture, Gesture::Idle) {
        Gesture::Idle => {}
        Gesture::Pan { from } => {
            pointer.gesture = Gesture::Pan { from };
            return Ok([dx, dy]);
        }
        Gesture::Annotation { index, handle } => {
            pointer.gesture = Gesture::Annotation { index, handle };
            let Some(view) = slot.view.as_ref() else {
                return Ok([0.0; 2]);
            };
            let map = view.annotation_map();
            let Some(id) = map.find(index) else {
                return Ok([0.0; 2]);
            };
            let mut config = target.config(renderer)?.clone();
            let moved = match handle {
                Some(handle) => map.resize_by(&mut config.annotations, id, handle, dx, dy),
                None => {
                    let moved = map.drag_snapped(
                        &mut config.annotations,
                        id,
                        dx,
                        dy,
                        &mut pointer.drag_snap,
                    );
                    pointer.annotation_guides = pointer.drag_snap.guides();
                    moved
                }
            };
            if moved == Some(NudgeResult::Moved) {
                write_drag(renderer, target, config)?;
            }
        }
        Gesture::Element {
            id,
            handle: Some(handle),
            at,
        } => {
            pointer.gesture = Gesture::Element {
                id,
                handle: Some(handle),
                at: [at[0] + dx, at[1] + dy],
            };
            let Some(resizable) = pointer.hitmap.get(id).and_then(|el| el.as_resizable()) else {
                return Ok([0.0; 2]);
            };
            let config = target.config(renderer)?;
            let measure = CpuTextMeasure::for_style(&config.draw_style);
            let (horizontal, vertical) = resizable.resize_targets(handle);
            let plot_edge = |edge: &Option<Element>| matches!(edge, Some(Element::DataAreaEdge(_)));
            if matches!(target, Target::Monotonic(_))
                && (plot_edge(&horizontal) || plot_edge(&vertical))
            {
                // A plot-area resize of a monotonic plot is a `resize`,
                // which takes the groups' sources (M4): the drag proposes
                // the plot rect and the release applies it.
                let mut proposed = match pointer.plot_resize.take() {
                    Some(proposed) => proposed,
                    None => config.clone(),
                };
                let _moved = resizable.resize_from(&mut proposed, &measure, handle, at, dx, dy);
                pointer.plot_resize = Some(proposed);
            } else {
                let mut config = config.clone();
                if resizable.resize_from(&mut config, &measure, handle, at, dx, dy)
                    == NudgeResult::Moved
                {
                    write_drag(renderer, target, config)?;
                }
            }
        }
        Gesture::Element {
            id,
            handle: None,
            at,
        } => {
            pointer.gesture = Gesture::Element {
                id,
                handle: None,
                at: [at[0] + dx, at[1] + dy],
            };
            if pointer
                .hitmap
                .get(id)
                .and_then(|el| el.as_draggable())
                .is_none()
            {
                return Ok([0.0; 2]);
            }
            let mut config = target.config(renderer)?.clone();
            let measure = CpuTextMeasure::for_style(&config.draw_style);
            let areas = config.snap_areas();
            let moved = pointer.hitmap.drag_snapped(
                id,
                &mut config,
                &measure,
                Some(at),
                dx,
                dy,
                areas,
                &mut pointer.drag_snap,
            );
            if moved == Some(NudgeResult::Moved) {
                write_drag(renderer, target, config)?;
            }
            target.set_snap_guides(renderer, pointer.drag_snap.guides())?;
        }
        Gesture::ValueLabel => {
            pointer.gesture = Gesture::ValueLabel;
            move_value_label(renderer, target, dx, dy)?;
        }
        Gesture::SizeLegend(part) => {
            pointer.gesture = Gesture::SizeLegend(part);
            let mut config = target.config(renderer)?.clone();
            let measure = CpuTextMeasure::for_style(&config.draw_style);
            let moved = config.nudge_size_legend(part, target.series(renderer)?, &measure, dx, dy);
            if moved == NudgeResult::Moved {
                write_drag(renderer, target, config)?;
            }
        }
        Gesture::Plot { data_area, at, .. } => {
            // The press turned into a drag: it pans the view, or moves the
            // plot area where the plot allows that instead.
            if plot_drag_pans {
                pointer.gesture = Gesture::Pan { from: at };
                return Ok([dx, dy]);
            }
            if let Some(id) = data_area {
                if target.selection(renderer)? != Some(id) {
                    target.set_selection(renderer, Some(id))?;
                }
                pointer.gesture = Gesture::Element {
                    id,
                    handle: None,
                    at,
                };
                return drag(renderer, slot, target, dx, dy, plot_drag_pans);
            }
        }
    }
    Ok([0.0; 2])
}

/// Applies the config a drag moved. A monotonic plot's editor refuses a
/// move that would move its x-to-pixel mapping; the drag then keeps
/// the chart as it is.
fn write_drag(renderer: &mut Renderer, target: Target, config: Config) -> Result<(), Error> {
    match (target.write_config(renderer, config), target) {
        (Ok(()), _) => Ok(()),
        (Err(Error::Renderer(error)), Target::Monotonic(_))
            if matches!(
                error.figgy(),
                Some(renderer::FiggyError::InvalidConfig { .. })
            ) =>
        {
            Ok(())
        }
        (Err(error), _) => Err(error),
    }
}

/// Moves the selected value label by the drag's delta.
fn move_value_label(
    renderer: &mut Renderer,
    target: Target,
    dx: f32,
    dy: f32,
) -> Result<(), Error> {
    let Some(renderer::config::PickedDataRef::ValueLabel {
        series_id,
        category_index,
        ..
    }) = target
        .config(renderer)?
        .picked_data
        .as_ref()
        .and_then(|picked| picked.refs.first())
        .cloned()
    else {
        return Ok(());
    };
    let mut series = target.series(renderer)?.to_vec();
    let Some(item) = series.iter_mut().find(|s| s.series_id == series_id) else {
        return Ok(());
    };
    let count = item.value_label_text().map_or(0, <[String]>::len);
    if item.drag_value_label(category_index, count, dx, dy) == NudgeResult::Moved {
        target.write_series(renderer, series)?;
    }
    Ok(())
}

/// Ends the gesture. A click on the plot selects the datum it picked, or
/// the plot area on a miss. Returns a monotonic plot's proposed plot rect.
fn release(
    renderer: &mut Renderer,
    pointer: &mut Pointer,
    target: Target,
    select: bool,
) -> Result<Option<renderer::layout::Rect>, Error> {
    if let Gesture::Plot {
        data_area, picked, ..
    } = std::mem::replace(&mut pointer.gesture, Gesture::Idle)
        && select
    {
        let selected = target.selection(renderer)?;
        match &picked {
            Some(picked) => {
                if selected.is_some() {
                    target.set_selection(renderer, None)?;
                }
                select_data(renderer, target, Some(picked))?;
            }
            None => {
                select_data(renderer, target, None)?;
                if selected != data_area {
                    target.set_selection(renderer, data_area)?;
                }
            }
        }
    }
    pointer.gesture = Gesture::Idle;
    let current = target.config(renderer)?.data_area().ok().map(|area| area.0);
    let plot_resize = pointer
        .plot_resize
        .take()
        .and_then(|proposed| proposed.data_area().ok().map(|area| area.0))
        .filter(|&area| Some(area) != current);
    pointer.drag_snap.release();
    pointer.annotation_guides = SnapGuides::NONE;
    target.set_snap_guides(renderer, SnapGuides::NONE)?;
    Ok(plot_resize)
}

/// Writes the data selection (`Config::picked_data`): `picked`, or none.
pub(crate) fn select_data(
    renderer: &mut Renderer,
    target: Target,
    picked: Option<&PickedData>,
) -> Result<(), Error> {
    let reference = picked.map(PickedData::to_ref);
    let current = target.config(renderer)?.picked_data.as_ref();
    let unchanged = match (&reference, current) {
        (None, None) => true,
        (None, Some(selection)) => selection.refs.is_empty(),
        (Some(reference), Some(selection)) => {
            selection.refs.len() == 1 && selection.refs.first() == Some(reference)
        }
        (Some(_), None) => false,
    };
    if unchanged {
        return Ok(());
    }
    let write = |slot: &mut Option<DataSelectionsConfig>| match reference {
        Some(reference) => {
            let selection = slot.get_or_insert_with(DataSelectionsConfig::empty);
            selection.refs.clear();
            selection.refs.push(reference);
        }
        None => *slot = None,
    };
    match target {
        Target::Chart(id) => {
            let mut config = renderer.chart(id)?.config().clone();
            write(&mut config.picked_data);
            renderer.chart_mut(id)?.set_config(config)?;
        }
        Target::Monotonic(id) => {
            renderer
                .monotonic_chart(id)?
                .edit_config(|editor| write(editor.picked_data()))?;
        }
    }
    Ok(())
}

/// Ends every selection and gesture: the element, the annotation and the
/// data selection.
fn clear_selection(
    renderer: &mut Renderer,
    pointer: &mut Pointer,
    target: Target,
) -> Result<(), Error> {
    if target.selection(renderer)?.is_some() {
        target.set_selection(renderer, None)?;
    }
    pointer.selected_annotation = None;
    pointer.gesture = Gesture::Idle;
    pointer.plot_resize = None;
    pointer.drag_snap.release();
    pointer.annotation_guides = SnapGuides::NONE;
    target.set_snap_guides(renderer, SnapGuides::NONE)?;
    select_data(renderer, target, None)
}

/// Polls the hover pick and submits a new one when the pointer moved.
/// `true` while a pick is pending.
fn hover(
    renderer: &mut Renderer,
    slot: &mut WidgetSlot,
    target: Target,
    events: &Events,
) -> Result<bool, Error> {
    let pointer = &mut slot.pointer;
    if !events.hover_pick {
        // No hover pick: one still pending is dropped unread.
        pointer.hover_ticket = None;
        pointer.hovered = None;
        pointer.hover_stale = false;
        return Ok(false);
    }
    if let Some(ticket) = pointer.hover_ticket.take() {
        match ticket
            .try_resolve()
            .map_err(|error| Error::from(renderer::FiggyError::from(error)))?
        {
            TryResolve::Ready(hit) => pointer.hovered = hit,
            TryResolve::Pending(ticket) => pointer.hover_ticket = Some(ticket),
        }
    }
    if events.hover != pointer.hover_at {
        pointer.hover_at = events.hover;
        pointer.hover_stale = true;
    }
    // A zoom or pan under a still pointer: other data is under it.
    let view = crate::shell::bounds_of(target.config(renderer)?);
    if pointer.hover_view != Some(view) {
        pointer.hover_view = Some(view);
        pointer.hover_stale = true;
    }
    let Some(at) = events.hover else {
        pointer.hovered = None;
        pointer.hover_stale = false;
        return Ok(pointer.hover_ticket.is_some());
    };
    // A zoom in progress asks no pick: a pick per wheel notch reads the
    // whole data for a view the next notch moves again (on a driver whose
    // submit waits for the work, it holds every notch's frame). The
    // hovered datum stays as last picked, as during a drag, and the frame
    // after the wheel stops picks once.
    if pointer.hover_stale
        && pointer.hover_ticket.is_none()
        && matches!(pointer.gesture, Gesture::Idle)
        && !events.zooming
    {
        let document = target.config(renderer)?.document_area();
        let request = GpuPickRequest::new(at, document, 1.0, events.reach_px);
        pointer.hover_ticket = Some(target.pick_data(renderer, request)?);
        pointer.hover_stale = false;
        slot.picks += 1;
    }
    // A pick deferred by a zoom needs a frame after the zoom.
    Ok(pointer.hover_ticket.is_some() || (pointer.hover_stale && events.zooming))
}

/// Whether the widget's annotations take the pointer: the layer is shown
/// and holds items.
pub(crate) fn routes_annotations(config: &Config) -> bool {
    config.annotations.visible && !config.annotations.items.is_empty()
}

/// The rows of the plot's series drawn inside a released lasso (`lasso`)
/// or box (the first and last of `vertices`), in document pixels, joined
/// into the plot's region selection by `mode` (#684). Each series the
/// region selection takes (points and lines on flat axes) is asked; one it
/// refuses (bars, 3D) keeps no selection. The rows are
/// read back now, as a press pick is. A live plot selects nothing.
pub(crate) fn select_region(
    renderer: &mut Renderer,
    slot: &mut WidgetSlot,
    vertices: &[[f32; 2]],
    lasso: bool,
    mode: renderer::SelectionMode,
) -> Result<(), Error> {
    let Target::Chart(id) = slot.target else {
        return Ok(());
    };
    // Picks read the ink of the chart's first prepare.
    if slot.view.is_none() || vertices.len() < 2 {
        return Ok(());
    }
    let region = if lasso {
        renderer::SelectionRegion::Lasso(vertices)
    } else {
        let ([x0, y0], [x1, y1]) = (vertices[0], vertices[vertices.len() - 1]);
        renderer::SelectionRegion::Box([x0, y0, x1, y1])
    };
    let document = renderer.chart(id)?.config().document_area();
    let mut changed = Vec::new();
    for index in 0..renderer.chart(id)?.series().len() {
        let series = renderer.chart(id)?.series()[index].series_id.clone();
        let request = renderer::RegionSelectRequest::new(&series, region, document, 1.0);
        let picked = match renderer.chart_mut(id)?.select_region(request) {
            Ok(ticket) => {
                slot.picks += 1;
                ticket
                    .resolve_blocking()
                    .map_err(|error| Error::from(renderer::FiggyError::from(error)))?
            }
            Err(renderer::FiggyError::GpuPick(renderer::GpuPickError::RegionNotSupported {
                ..
            })) => {
                // A series the selection does not take holds none.
                if slot.regions.remove(&series).is_some() {
                    changed.push(series);
                }
                continue;
            }
            Err(error) => return Err(error.into()),
        };
        let before = slot.regions.remove(&series);
        let held = before.is_some();
        // A selection made before the series' data changed length starts
        // afresh. The mask is joined in place: no second copy.
        let mut next = match before {
            Some(before) if before.series_len() == picked.series_len() => before,
            _ => renderer::RowSelection::empty(picked.series_len())
                .map_err(|error| Error::from(renderer::FiggyError::from(error)))?,
        };
        next.combine(&picked, mode)
            .map_err(|error| Error::from(renderer::FiggyError::from(error)))?;
        if held || !next.is_empty() {
            changed.push(series.clone());
        }
        if !next.is_empty() {
            slot.regions.insert(series, next);
        }
    }
    write_region_highlights(renderer, slot, &changed)
}

/// Drops the plot's region selection: Escape, or data uploaded again.
pub(crate) fn clear_region(renderer: &mut Renderer, slot: &mut WidgetSlot) -> Result<(), Error> {
    if slot.regions.is_empty() {
        return Ok(());
    }
    let changed: Vec<String> = slot.regions.drain().map(|(series, _)| series).collect();
    write_region_highlights(renderer, slot, &changed)
}

/// Uploads the row sets of the `changed` series' selections (and removes
/// those of series that hold none now), then points each series'
/// `highlight_rows` at its set.
fn write_region_highlights(
    renderer: &mut Renderer,
    slot: &mut WidgetSlot,
    changed: &[String],
) -> Result<(), Error> {
    if changed.is_empty() {
        return Ok(());
    }
    slot.region_changed = true;
    let target = slot.target;
    for series in changed {
        let row_set = crate::slot::region_row_set(target, series);
        match slot.regions.get(series) {
            Some(rows) => {
                renderer.upsert_row_set(row_set, &renderer::RowSetSource { rows })?;
            }
            None => {
                renderer.remove_row_set(&row_set)?;
            }
        }
    }
    let mut series = target.series(renderer)?.to_vec();
    if region_highlights(target, &slot.regions, &mut series) {
        target.write_series(renderer, series)?;
    }
    Ok(())
}

/// Points each series' `highlight_rows` at its region selection's row set,
/// or at none: the series a plot writes carry the selection (#684).
/// `true` when a series changed.
pub(crate) fn region_highlights(
    target: Target,
    regions: &std::collections::HashMap<String, renderer::RowSelection>,
    series: &mut [renderer::SeriesConfig],
) -> bool {
    let mut changed = false;
    for series in series {
        let wanted = regions
            .contains_key(&series.series_id)
            .then(|| crate::slot::region_row_set(target, &series.series_id));
        if series.highlight_rows != wanted {
            series.highlight_rows = wanted;
            changed = true;
        }
    }
    changed
}

//! What [`Plot`](crate::Plot) and [`MonotonicPlot`](crate::MonotonicPlot)
//! share: the rect, egui_plot's navigation (drag pan, scroll, zoom, box
//! zoom, double-click reset, legend toggling, linked axes and cursors),
//! figgy's own interactions, the per-plot memory, and the paint callback.

use std::hash::{Hash, Hasher};

use renderer::layout::{ChartArea, Rect};
use renderer::{Config, CpuTextMeasure, Renderer, SelectionGeometry};

use crate::input::{self, Events};
use crate::interaction::{Consumed, DragAction, Interaction, Propagation};
use crate::options::Options;
use crate::paint::FiggyPaint;
use crate::response::{DataIndex, PlotBounds, PlotResponse};
use crate::slot::{Gesture, Target, WidgetSlot};
use crate::{Error, FiggyContext, FiggyStyle};

/// How far from drawn ink a hover or click still picks it, in egui points.
pub(crate) const PICK_REACH_POINTS: f32 = 6.0;

/// What one plot type does in the shared `show`.
pub(crate) trait PlotKind {
    /// Registers the plot's chart on its first show.
    fn create(&mut self, renderer: &mut Renderer, frame: &Frame<'_>) -> Result<Target, Error>;

    /// Uploads or reduces the frame's data and writes the document when the
    /// builders, items or hidden items changed. Bumps
    /// `slot.data_generation` when the automatic bounds must be fitted
    /// again.
    fn sync(
        &mut self,
        renderer: &mut Renderer,
        slot: &mut WidgetSlot,
        frame: &Frame<'_>,
    ) -> Result<(), Error>;

    /// Fits what the plot fits automatically. With `axes` the renderer
    /// fits the axes to the data; without it only what follows the axes is
    /// done (the colour bar, a polar plot's angle, a 3D plot's spacing),
    /// for bounds the host fixed.
    fn auto_fit(
        &mut self,
        renderer: &mut Renderer,
        slot: &mut WidgetSlot,
        axes: bool,
    ) -> Result<(), Error>;

    /// The extents of the visible items' data, from the pool's column
    /// statistics, for the fit policy: `None` when the kind cannot say (the
    /// plot then fits whenever its data generation moves).
    fn data_extents(
        &self,
        _renderer: &Renderer,
        _frame: &Frame<'_>,
    ) -> Result<Option<DataExtents>, Error> {
        Ok(None)
    }

    /// Shows the colour range `color` on the colour bar, when the plot has
    /// one, without touching the axes.
    fn fit_colors(
        &mut self,
        _renderer: &mut Renderer,
        _slot: &mut WidgetSlot,
        _color: [f64; 2],
    ) -> Result<(), Error> {
        Ok(())
    }

    /// Shows `bounds`.
    fn set_bounds(
        &mut self,
        renderer: &mut Renderer,
        slot: &mut WidgetSlot,
        bounds: PlotBounds,
    ) -> Result<(), Error>;

    /// Applies a plot-area resize the pointer proposed (a monotonic plot's
    /// takes the sources; a general chart's was applied by the drag).
    fn resize_plot(
        &mut self,
        renderer: &mut Renderer,
        target: Target,
        panel: Rect,
        plot: Rect,
    ) -> Result<(), Error>;

    /// The identities of the legend's rows, in order: the items that have
    /// an entry (an empty item has none). The legend hides by identity, so
    /// an item whose label changes stays hidden, and two items of one name
    /// hide apart.
    fn legend_identities(&self) -> Vec<u64>;

    /// The hovered datum's values for the tooltip, read from the sources
    /// lent this frame; `None` where the kind has none to read.
    fn readout(
        &self,
        _renderer: &Renderer,
        _target: Target,
        _hovered: &DataIndex,
    ) -> Option<String> {
        None
    }

    /// A key of the data the plot uploads (each column's revision and
    /// length): a refused upload is not tried again while it holds. `None`
    /// for a kind that uploads no host columns.
    fn upload_key(&self) -> Option<u64> {
        None
    }

    /// The column uploads asked of the renderer since the last call, taken
    /// (test support).
    #[cfg(feature = "test-internals")]
    fn upload_attempts(&self) -> u64 {
        0
    }

    /// A double click's reset of what the kind keeps beyond the bounds (a
    /// 3D plot's camera); the automatic bounds are fitted again after it.
    fn reset(&mut self, _renderer: &mut Renderer, _slot: &mut WidgetSlot) -> Result<(), Error> {
        Ok(())
    }

    /// The x of the newest sample of a live plot's shown lines, with the
    /// items `hidden` hides; `None` for a plot that follows nothing.
    fn newest_x(&self, _hidden: &[u64]) -> Option<f64> {
        None
    }

    /// The x of the oldest sample a live plot's sources hold for its shown
    /// lines, as [`Self::newest_x`]; `None` for a plot that follows nothing.
    fn oldest_x(&self, _hidden: &[u64]) -> Option<f64> {
        None
    }
}

/// The extents of a plot's data on each axis and on its colour scale, read
/// from the pool's scalar column statistics: `[min, max]`, empty as
/// `[inf, -inf]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DataExtents {
    pub(crate) x: [f64; 2],
    pub(crate) y: [f64; 2],
    pub(crate) z: [f64; 2],
    pub(crate) color: [f64; 2],
}

impl DataExtents {
    pub(crate) const EMPTY: Self = Self {
        x: EMPTY_EXTENT,
        y: EMPTY_EXTENT,
        z: EMPTY_EXTENT,
        color: EMPTY_EXTENT,
    };
}

pub(crate) const EMPTY_EXTENT: [f64; 2] = [f64::INFINITY, f64::NEG_INFINITY];

/// `extent` grown to hold `[min, max]`.
pub(crate) fn grown(extent: [f64; 2], [min, max]: [f64; 2]) -> [f64; 2] {
    [extent[0].min(min), extent[1].max(max)]
}

/// Whether `[min, max]` lies inside `range` (an empty extent lies inside
/// any range).
fn inside([min, max]: [f64; 2], range: [f64; 2]) -> bool {
    min > max || (min >= range[0].min(range[1]) && max <= range[0].max(range[1]))
}

/// Whether a plot with automatic bounds asks for a fit after a data
/// revision, under `policy`: `now` is the data's extents, `last` those of
/// the last fit and `shown` the bounds on screen.
fn asks_for_fit(
    policy: crate::AutoFit,
    now: DataExtents,
    last: DataExtents,
    shown: PlotBounds,
) -> bool {
    match policy {
        crate::AutoFit::Once => false,
        crate::AutoFit::Always => (now.x, now.y, now.z) != (last.x, last.y, last.z),
        // The data left the bounds shown. The z of a 3D box has no bounds
        // here, so it is held against the extent of the last fit.
        _ => !(inside(now.x, shown.x()) && inside(now.y, shown.y()) && inside(now.z, last.z)),
    }
}

/// The colour range a data revision that asked for no fit shows, under
/// `policy`; `None` leaves the colour bar as it is.
fn asks_for_colors(policy: crate::AutoFit, now: [f64; 2], last: [f64; 2]) -> Option<[f64; 2]> {
    match policy {
        crate::AutoFit::Once => None,
        crate::AutoFit::Always => (now != last && now[0] <= now[1]).then_some(now),
        _ => (!inside(now, last)).then(|| grown(last, now)),
    }
}

/// What a plot type's calls read about this frame.
pub(crate) struct Frame<'a> {
    pub(crate) id: egui::Id,
    pub(crate) options: &'a Options,
    /// The colours of the `Ui`'s visuals, which a plot without a host
    /// style writes into its chrome, so its text and axes follow egui's
    /// dark or light mode.
    pub(crate) ink: &'a crate::style::VisualsStyle,
    pub(crate) panel: Rect,
    pub(crate) pixels_per_point: f32,
    /// The identities of the items the legend hid.
    pub(crate) hidden: &'a [u64],
    /// The bounds the user chose (`None`: automatic).
    pub(crate) manual: Option<PlotBounds>,
    /// A live plot follows its newest samples: appends slide the window.
    pub(crate) following: bool,
    /// The egui pass being shown.
    pub(crate) pass: u64,
}

/// Per-plot state in egui's memory, by the plot's id: the bounds the user
/// chose, the hidden items and the gesture in progress.
#[derive(Clone, Debug, Default)]
struct PlotMemory {
    bounds: Option<PlotBounds>,
    /// The identities of the hidden items: the plot's hidden-item list.
    hidden: Vec<u64>,
    box_start: Option<egui::Pos2>,
    /// The axis a primary drag on its tick labels is zooming, and where
    /// the drag started.
    axis_drag: Option<(usize, egui::Pos2)>,
    /// Where a `ScaleX` or `ScaleY` drag started.
    scale_at: Option<egui::Pos2>,
    /// Until when (egui's input time) the wheel's smoothed scroll belongs
    /// to a zoom on the widget's own modifiers, released or not.
    zoom_wheel_until: f64,
    /// The axes a zoom gesture over the tick labels began with, and until
    /// when (egui's input time) its smoothed remainder keeps them: a
    /// layout that grows the plot under the pointer mid-zoom does not turn
    /// an x zoom into a zoom of both axes.
    zoom_strip: Option<([bool; 2], f64)>,
    /// The link group generation this plot last adopted or wrote.
    link_seen: u64,
    /// Whether a live plot follows its newest samples; `None` until it is
    /// shown, when the plot's `follow` option decides.
    following: Option<bool>,
    /// The plot area last shown, in points: its axis strips zoom one axis.
    plot_rect: Option<egui::Rect>,
    /// The chart's own area last shown, in points: the axis strips end at
    /// its edge (a figure's docked panel beyond it is a plot of its own).
    chart_rect: Option<egui::Rect>,
    /// The primary drag action chosen at run time (the toolbox or
    /// `set_primary_drag`); `None` keeps the builder's.
    tool: Option<DragAction>,
    /// The data selection reported last frame, to report a change.
    last_selected: Option<DataIndex>,
    /// The axes the box zoom in progress moves.
    box_axes: [bool; 2],
    /// The lasso (`true`) or selection box being dragged (#684) and its
    /// path in points: the lasso's every move, a box's two corners. Host
    /// chrome, drawn by the widget and never part of the document.
    region: Option<(bool, Vec<egui::Pos2>)>,
    /// The toolbox's Fit, applied on the next frame.
    fit: bool,
    /// Which axes hold bounds the user set (here or in a linked plot), as
    /// egui_plot's `bounds_modified`; the others are automatic.
    user: [bool; 2],
    /// The bounds the plot showed last frame: where an unlinked axis
    /// starts when a link writes the other (G1).
    shown: Option<PlotBounds>,
    /// The data the renderer refused last ([`PlotKind::upload_key`]) and
    /// why: the same data is not uploaded again.
    refused: Option<Refusal>,
}

/// A refused upload: the key of the data refused, the context's free count
/// then, the item and the reason.
#[derive(Clone, Debug)]
struct Refusal {
    key: u64,
    freed: u64,
    item: String,
    reason: String,
}

impl Refusal {
    fn error(&self) -> Error {
        Error::UploadRefused {
            item: self.item.clone(),
            reason: self.reason.clone(),
        }
    }
}

/// A host's choice of primary drag action, waiting for the plot's next
/// frame: `Some` sets it, `None` returns to the builder's.
#[derive(Clone, Copy, Debug, Default)]
struct DragRequest(Option<DragAction>);

/// Asks the plot `id` to take `action` as its primary drag from its next
/// frame (`None`: the builder's again).
/// Removes what `ctx`'s memory keeps for the plot or pie `id`.
pub(crate) fn forget_memory(ctx: &egui::Context, id: egui::Id) {
    ctx.data_mut(|data| {
        data.remove::<PlotMemory>(id);
        data.remove::<DragRequest>(id.with("egui_figure::primary_drag"));
        data.remove::<bool>(follow_request_id(id));
        data.remove::<Option<DataIndex>>(id.with("egui_figure::pie_selected"));
    });
}

pub(crate) fn request_primary_drag(ctx: &egui::Context, id: egui::Id, action: Option<DragAction>) {
    ctx.data_mut(|data| {
        data.insert_temp(id.with("egui_figure::primary_drag"), DragRequest(action))
    });
}

/// Where a host's request to follow or pause a live plot waits for its
/// next frame.
pub(crate) fn follow_request_id(id: egui::Id) -> egui::Id {
    id.with("egui_figure::follow")
}

/// The bounds a link group shares, by the group's id.
#[derive(Clone, Copy, Debug)]
struct LinkMemory {
    bounds: PlotBounds,
    generation: u64,
    /// The bounds came from a fit or a reset, not from the user (as
    /// egui_plot's `bounds_modified`): a linked plot keeps fitting its own
    /// data instead of holding them as the user's (N4).
    auto: bool,
}

/// The pointer a cursor group shares, by the group's id.
#[derive(Clone, Copy, Debug)]
struct CursorMemory {
    owner: egui::Id,
    at: Option<[f64; 2]>,
}

/// A lasso or selection box released this frame (#684).
#[derive(Clone, Debug)]
struct RegionAsk {
    /// A lasso, or a box from the first to the last point of `path`.
    lasso: bool,
    /// The path in physical pixels.
    path: Vec<[f32; 2]>,
    /// How it joins the selection: Shift adds, Alt subtracts, both
    /// intersect.
    mode: renderer::SelectionMode,
}

/// egui_plot's navigation input of one frame.
#[derive(Clone, Debug, Default)]
struct Nav {
    /// Zoom factors in x and y around a point, in physical pixels.
    zoom: Option<([f32; 2], [f32; 2])>,
    /// A scroll that pans, in physical pixels.
    scroll: [f32; 2],
    /// A finished box zoom, in physical pixels.
    boxed: Option<[f32; 4]>,
    /// The axes the box zoom moves.
    boxed_axes: [bool; 2],
    /// A secondary drag bound to `DragAction::Pan`, in physical pixels.
    drag_pan: [f32; 2],
    /// A lasso or selection box released this frame.
    region: Option<RegionAsk>,
    /// The wheel the widget's own zoom modifiers turned into a zoom: it
    /// also sits in egui's scroll delta, which the widget then takes.
    wheel_zoom: bool,
    reset: bool,
}

/// What the locked part of `show` reports.
struct Shown {
    error: Option<Error>,
    bounds: Option<PlotBounds>,
    pointer: Option<[f64; 2]>,
    hovered: Option<DataIndex>,
    selected: Option<DataIndex>,
    selected_annotation: Option<String>,
    tooltip: Option<String>,
    repaint: bool,
    /// The data area in egui points, for the overlays.
    plot_rect: Option<egui::Rect>,
    /// The chart's own area in egui points.
    chart_rect: Option<egui::Rect>,
    following: Option<bool>,
    selected_in_view: Option<bool>,
    /// The automatic bounds were fitted this frame (a reset, new data).
    fitted: bool,
    /// The region selection was made or cleared this frame.
    region_selected: bool,
    /// The plot was evicted and uploaded again this frame.
    reloaded: bool,
}

/// Whether a widget takes drags and clicks at all: egui senses per widget,
/// not per button or input.
fn sense(options: &Options, primary: DragAction) -> egui::Sense {
    let input = &options.input;
    let rectangular = !options.polar && !options.three_d;
    // A polar or 3D plot's primary drag is its own (orbit, the radius
    // labels): it is taken unless the policy passes it.
    let primary = if rectangular {
        primary != DragAction::None
    } else {
        true
    };
    let secondary = rectangular && options.secondary_drag != DragAction::None;
    let drag = (primary && input.primary_drag.acts())
        || (secondary && input.secondary_drag.acts())
        || options.edit_decorations
        || options.allow_plot_area_edit;
    let click = input.click.acts() || input.double_click.acts() || input.keys.acts();
    match (click, drag) {
        (true, true) => egui::Sense::click_and_drag(),
        (true, false) => egui::Sense::click(),
        (false, true) => egui::Sense::drag(),
        (false, false) => egui::Sense::hover(),
    }
}

/// The shared `show`.
pub(crate) fn show<R, K: PlotKind>(
    ui: &mut egui::Ui,
    id: egui::Id,
    options: &Options,
    kind: &mut K,
    inner: R,
) -> PlotResponse<R> {
    let pixels_per_point = ui.ctx().pixels_per_point();
    let available = ui.available_size();
    let width = options.width.unwrap_or(available.x).max(1.0);
    let height = options
        .height
        .or_else(|| options.view_aspect.map(|aspect| width / aspect.max(1e-3)))
        .unwrap_or(available.y)
        .max(1.0);
    // The primary drag in effect: a tool chosen at run time, else the
    // builder's. A polar or 3D plot keeps its own drag.
    let rectangular = !options.polar && !options.three_d;
    let mut memory: PlotMemory = ui.ctx().data(|data| data.get_temp(id)).unwrap_or_default();
    // Without a host style, the chrome takes the `Ui`'s colours.
    let visuals_ink = crate::style::VisualsStyle::of(ui.visuals());
    let request: Option<DragRequest> = ui
        .ctx()
        .data_mut(|data| data.remove_temp(id.with("egui_figure::primary_drag")));
    let mut tool_changed = false;
    if let Some(DragRequest(action)) = request {
        tool_changed = memory.tool != action;
        memory.tool = action;
    }
    let primary = if rectangular {
        memory.tool.unwrap_or(options.primary_drag)
    } else {
        DragAction::Pan
    };
    // The space, then the response under the plot's own id (A2), as
    // egui_plot does: the response's id is the plot's.
    let sense = sense(options, primary);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let mut response = ui.interact(rect, id, sense);
    // Each plot's state lives under its id: a second plot with the same id
    // in a frame shares it. egui's id-clash warning marks both places (in
    // builds where egui warns, by default debug builds); egui checks an
    // interactive widget itself.
    if !(sense.interactive() || sense.is_focusable()) {
        ui.ctx().check_for_id_clash(id, rect, "egui_figure plot");
    }
    if response.clicked() || response.drag_started() {
        response.request_focus();
    }
    if response.has_focus() && options.input.keys.acts() && options.select {
        ui.memory_mut(|memory| {
            memory.set_focus_lock_filter(
                response.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: true,
                    ..Default::default()
                },
            );
        });
    }
    let Some(figgy) = FiggyContext::get(ui.ctx()) else {
        if options.show_errors {
            paint_error(ui, rect, &Error::NotInstalled);
        }
        return PlotResponse {
            inner,
            response,
            id,
            plot_rect: None,
            bounds: None,
            pointer: None,
            hovered_data: None,
            selected_data: None,
            selected_annotation: None,
            following: None,
            selected_in_view: None,
            primary_drag: primary,
            interaction: Interaction::default(),
            reloaded: false,
            error: Some(Error::NotInstalled),
        };
    };

    // A linked plot adopts the bounds another plot of its group wrote.
    let link = options.link_axis.map(|(group, axes)| {
        let shared: Option<LinkMemory> = ui.ctx().data(|data| data.get_temp(group));
        (group, axes, shared)
    });
    if let Some((_, axes, Some(shared))) = link
        && shared.generation > memory.link_seen
    {
        memory.link_seen = shared.generation;
        // Per axis, as egui_plot's `bounds_modified`: a linked axis takes
        // the group's state (the user's bounds, or automatic ones); an
        // unlinked axis keeps this plot's own (N4, F3).
        for (axis, linked) in axes.into_iter().enumerate() {
            if linked {
                memory.user[axis] = !shared.auto;
            }
        }
        if memory.user == [false, false] {
            // Automatic on every axis: the plot fits its own data.
            if memory.bounds.take().is_some() {
                memory.fit = true;
            }
        } else {
            // Only the linked axes are written. An unlinked axis starts
            // from this plot's own bounds and stays automatic unless the
            // user set it: `update` fits it per axis (G1).
            let mut bounds = memory.bounds.or(memory.shown).unwrap_or(shared.bounds);
            for (axis, linked) in axes.into_iter().enumerate() {
                if linked {
                    bounds.min[axis] = shared.bounds.min[axis];
                    bounds.max[axis] = shared.bounds.max[axis];
                }
            }
            memory.bounds = Some(bounds);
        }
    }

    // A live plot follows its newest samples until the user pans back, and
    // again when the host asks or the user returns to the newest sample.
    let live = kind.newest_x(&memory.hidden);
    let oldest = kind.oldest_x(&memory.hidden);
    let request: Option<bool> = ui
        .ctx()
        .data_mut(|data| data.remove_temp(follow_request_id(id)));
    let was_following = memory.following.unwrap_or(options.follow);
    let mut following = live.is_some() && request.unwrap_or(was_following);
    let resume = following && !was_following;

    // Where the chart is prepared and how far the paint moves it: at the
    // corner (0, 0), moved to the widget's place by the paint offset alone,
    // so a scroll edits nothing (`place_px`).
    // The toolbox has its own band above the chart, so a legend in a top
    // corner never sits under it.
    let chart_rect = if shows_toolbox(options, rect) {
        rect.with_min_y((rect.top() + TOOLBOX_BAND).min(rect.bottom()))
    } else {
        rect
    };
    let (panel, offset) = place_px(chart_rect, pixels_per_point);
    let space = Space {
        pixels_per_point,
        offset,
    };
    let nav = navigation(ui, &response, rect, space, options, &mut memory, primary);
    // A drag on an axis's tick labels zooms that axis; it does not pan.
    let pan_primary = if memory.axis_drag.is_some() {
        DragAction::None
    } else {
        primary
    };
    let mut events = gather(ui, &response, rect, space, options, pan_primary);
    events.zooming = nav.zoom.is_some();
    let mut consumed = Consumed::default();
    // The keys the widget acted on are taken from egui's input, so a
    // parent does not act on them too.
    // `.select(false)` acts on no key, so it takes none (the parent
    // keeps them).
    // Under `ConsumeWhenUsed` the keys act only while there is something
    // to step or clear: a data selection, or a decoration while editing.
    let keys_act = memory.last_selected.is_some() || options.edit_decorations;
    let take_keys = match options.input.keys {
        Propagation::AlwaysConsume => true,
        Propagation::ConsumeWhenUsed => keys_act,
        Propagation::PassThrough => false,
    };
    if take_keys && options.select && response.has_focus() {
        ui.input_mut(|input| {
            for key in [
                egui::Key::ArrowLeft,
                egui::Key::ArrowRight,
                egui::Key::ArrowUp,
                egui::Key::ArrowDown,
                egui::Key::Escape,
            ] {
                consumed.keys |= input.consume_key(egui::Modifiers::NONE, key);
            }
        });
    }
    let clicked_at = response
        .clicked()
        .then(|| response.interact_pointer_pos())
        .flatten()
        .filter(|_| options.input.click.acts())
        .map(|pos| space.px(pos));
    let hidden = std::mem::take(&mut memory.hidden);
    let mut toggled: Option<u64> = None;
    let mut wrote_bounds = false;
    let mut moved = [false; 2];

    // The pass guards input against a frame run again; the viewport's
    // frame number orders widgets for eviction (A1).
    let pass = ui.ctx().cumulative_pass_nr();
    let shown_at = crate::context::ShownAt::now(ui.ctx());
    let mut body = |state: &mut crate::context::FiggyState| -> Shown {
        let shown_at = state.note_shown(shown_at);
        let crate::context::FiggyState {
            renderer,
            widgets,
            evicted,
            freed,
            #[cfg(feature = "test-internals")]
            upload_attempts,
            ..
        } = state;
        let frame = Frame {
            id,
            options,
            ink: &visuals_ink,
            panel,
            pixels_per_point,
            hidden: &hidden,
            manual: memory.bounds,
            following,
            pass,
        };
        // Data the renderer refused is not uploaded again: the plot reports
        // the refusal until an item's revision or length changes.
        let upload_key = kind.upload_key();
        #[cfg(feature = "test-internals")]
        let mut count = |kind: &K| {
            *upload_attempts.entry(id).or_default() += kind.upload_attempts();
        };
        #[cfg(not(feature = "test-internals"))]
        let count = |_: &K| {};
        let freed = *freed;
        if let Some(refused) = &memory.refused {
            // The same data, and no memory freed since: refused again
            // without asking the renderer.
            if upload_key == Some(refused.key) && refused.freed == freed {
                return failed(refused.error());
            }
            memory.refused = None;
        }
        let refuse = |memory: &mut PlotMemory, error: Error| -> Error {
            if let (Some(key), Error::UploadRefused { item, reason }) = (upload_key, &error) {
                memory.refused = Some(Refusal {
                    key,
                    freed,
                    item: item.clone(),
                    reason: reason.clone(),
                });
            }
            error
        };
        let mut reloaded = false;
        let slot = match widgets.entry(id) {
            std::collections::hash_map::Entry::Occupied(entry) => {
                if entry.get().shown.same_pass(&shown_at) {
                    return failed(Error::DuplicateId { id });
                }
                entry.into_mut()
            }
            std::collections::hash_map::Entry::Vacant(entry) => {
                let created = kind.create(renderer, &frame);
                count(kind);
                let target = match created {
                    Ok(target) => target,
                    Err(error) => return failed(refuse(&mut memory, error)),
                };
                // An evicted plot shown again takes its selection back.
                if let Some(crate::context::Kept::Plot(selection)) = evicted.remove(&id) {
                    reloaded = true;
                    if let Ok(config) = target.config(renderer)
                        && config.picked_data != selection
                    {
                        let mut config = config.clone();
                        config.picked_data = selection;
                        if let Err(error) = target.write_config(renderer, config) {
                            return failed(error);
                        }
                    }
                }
                entry.insert(WidgetSlot::new(target))
            }
        };
        slot.shown = shown_at;
        slot.backdrop = visuals_ink.background;
        slot.keep_alive = options.keep_alive;
        slot.pixels_per_point = pixels_per_point;
        slot.offset_px = offset;
        let error = slot.prepare_error.take().map(Error::from);
        let fits_before = slot.fits;
        let updated = update(
            renderer,
            slot,
            kind,
            &frame,
            &mut memory,
            &nav,
            &events,
            clicked_at,
            &mut toggled,
            &mut wrote_bounds,
            &mut moved,
            Follow {
                newest: live,
                oldest,
                following: &mut following,
                resume,
            },
        );
        count(kind);
        let updated = updated.map_err(|error| refuse(&mut memory, error));
        if memory.refused.is_some() {
            // The plot shows only the refusal (no chart, no input).
            return failed(
                memory
                    .refused
                    .as_ref()
                    .map_or(Error::UnknownWidget, Refusal::error),
            );
        }
        let target = slot.target;
        let repaint = slot.prepared.is_none() || matches!(updated, Ok(true));
        let config = target.config(renderer).ok();
        let bounds = config.map(bounds_of);
        let plot_rect = config
            .and_then(|config| config.data_area().ok())
            .map(|area| space.points(area.0));
        let chart_rect = config.map(|config| space.points(config.chart_area.0));
        let pointer = events
            .hover
            .zip(config.and_then(|config| config.data_area().ok()))
            .zip(bounds)
            .and_then(
                |((at, area), bounds)| match config.and_then(Config::polar) {
                    Some(_) => config.and_then(|config| polar_to_data(config, at)),
                    None => config.and_then(|config| px_to_data(config, at, area.0, bounds, false)),
                },
            );
        let hovered = slot
            .pointer
            .hovered
            .as_ref()
            .map(|picked| DataIndex::from_picked(picked).summarized(&slot.summaries));
        let tooltip = options
            .show_tooltip
            .then(|| {
                let values = hovered
                    .as_ref()
                    .and_then(|hovered| kind.readout(renderer, target, hovered));
                // The pointer's coordinates read as the plot's axes: angle
                // and radius on a polar plot; a 3D plot's screen position
                // is no data coordinate, so it shows none.
                let pointer = match config {
                    Some(config) if config.view_3d().is_some() => None,
                    Some(config) if config.polar().is_some() => {
                        pointer.map(|at| (["angle", "radius"], at))
                    }
                    _ => pointer.map(|at| (["x", "y"], at)),
                };
                tooltip_text(renderer, target, hovered.as_ref(), pointer, values)
            })
            .flatten();
        let (selected, selected_error) = match selected(renderer, target) {
            Ok(selected) => (
                selected.map(|index| index.summarized(&slot.summaries)),
                None,
            ),
            Err(error) => (None, Some(error)),
        };
        let selected_annotation = slot.pointer.selected_annotation.and_then(|index| {
            let config = target.config(renderer).ok()?;
            let item = config.annotations.items.get(index)?;
            Some(item.id.clone())
        });
        // A selected sample of a live plot is in view while the window
        // keeps it: once it slid out, it keeps its index and has no ring.
        let selected_in_view = match (&selected, target, bounds) {
            (Some(DataIndex::Point { series_id, index }), Target::Monotonic(chart), Some(b)) => {
                Some(
                    renderer
                        .monotonic_chart_ref(chart)
                        .ok()
                        .and_then(|chart| chart.kept_point(series_id, *index).ok().flatten())
                        .is_some_and(|(x, _)| x >= b.min[0] && x <= b.max[0]),
                )
            }
            _ => None,
        };
        Shown {
            error: error.or(updated.err()).or(selected_error),
            bounds,
            pointer,
            hovered,
            selected,
            selected_annotation,
            tooltip,
            repaint,
            plot_rect,
            chart_rect,
            following: live.map(|_| following),
            selected_in_view,
            fitted: slot.fits != fits_before || nav.reset,
            region_selected: std::mem::take(&mut slot.region_changed),
            reloaded,
        }
    };
    let shown = figgy.with_state(|state| {
        loop {
            let shown = body(state);
            // A refused upload: room is made from the plots not shown this
            // frame, least recently shown first, and the frame tried again;
            // the refusal stands only when none is left (A1).
            // Running the frame again is sound only because a refused upload
            // fails in `sync`, before any input is applied: the refused frame
            // took no click, drag or key. A frame that did apply input (it
            // never should) is not run again, so no input is applied twice.
            let input_applied = state
                .widgets
                .get(&id)
                .is_some_and(|slot| slot.input_pass == pass);
            if matches!(shown.error, Some(Error::UploadRefused { .. })) && !input_applied {
                match state.evict_one(id) {
                    Ok(true) => continue,
                    Ok(false) => {}
                    Err(error) => break failed(error),
                }
            }
            break shown;
        }
    });
    let shown = shown.unwrap_or_else(failed);

    // The memory: hidden items, the link group and the cursor group.
    memory.hidden = hidden;
    if live.is_some() {
        memory.following = Some(following);
    }
    if let Some(identity) = toggled {
        match memory.hidden.iter().position(|hidden| *hidden == identity) {
            Some(index) => {
                memory.hidden.remove(index);
            }
            None => memory.hidden.push(identity),
        }
        ui.ctx().request_repaint();
    }
    // The bounds the user set, and those a reset or a fit chose, reach the
    // linked plots (B7). A fit is shared as automatic only when every linked axis is
    // automatic: a fit of an unlinked axis leaves the group alone (G1).
    let linked_automatic = link.is_some_and(|(_, axes, _)| {
        (0..2).all(|axis| !axes[axis] || memory.bounds.is_none() || !memory.user[axis])
    });
    // A move reaches the group when it moved a linked axis.
    let moved_linked =
        link.is_some_and(|(_, axes, _)| (0..2).any(|axis| axes[axis] && moved[axis]));
    let published = if wrote_bounds && moved_linked {
        memory.bounds
    } else if shown.fitted && linked_automatic {
        memory.bounds.or(shown.bounds)
    } else {
        None
    };
    if let (Some((group, _, shared)), Some(bounds)) = (link, published) {
        let generation = shared.map_or(0, |shared| shared.generation) + 1;
        memory.link_seen = generation;
        let auto = !(wrote_bounds && moved_linked);
        ui.ctx().data_mut(|data| {
            data.insert_temp(
                group,
                LinkMemory {
                    bounds,
                    generation,
                    auto,
                },
            );
        });
    }
    let cursor = options
        .link_cursor
        .filter(|_| !options.polar && !options.three_d)
        .map(|(group, axes)| {
            let shared: Option<CursorMemory> = ui.ctx().data(|data| data.get_temp(group));
            if shown.pointer.is_some() || shared.is_some_and(|shared| shared.owner == id) {
                ui.ctx().data_mut(|data| {
                    data.insert_temp(
                        group,
                        CursorMemory {
                            owner: id,
                            at: shown.pointer,
                        },
                    );
                });
            }
            (shared, axes)
        });
    memory.plot_rect = shown.plot_rect;
    memory.chart_rect = shown.chart_rect;
    memory.shown = shown.bounds;
    ui.ctx()
        .data_mut(|data| data.insert_temp(id, memory.clone()));

    if shown.repaint {
        ui.ctx().request_repaint();
    }
    // A plot with an error and no chart to show (a refused upload, a
    // chart that could not be created) paints none: the rectangle holds
    // only the message.
    let blank = shown.error.is_some() && shown.plot_rect.is_none();
    if !blank {
        ui.painter().add(egui_wgpu::Callback::new_paint_callback(
            chart_rect,
            FiggyPaint { key: id },
        ));
    }
    if options.show_errors
        && let Some(error) = &shown.error
    {
        paint_error(ui, rect, error);
    }
    overlays(
        ui,
        rect,
        &memory,
        &response,
        shown.plot_rect,
        shown.bounds,
        cursor,
        id,
        [primary, options.secondary_drag],
    );
    // The toolbox's tools are rectangular: a polar or 3D plot has none.
    let tools = shows_toolbox(options, rect);
    let mut primary = primary;
    if tools && let Some(clicked) = toolbox(ui, rect, id, &mut memory, primary) {
        // A tool chosen this frame is reported this frame; Fit is no tool.
        if let Some(tool) = clicked {
            tool_changed |= tool != primary;
            primary = tool;
        }
        ui.ctx()
            .data_mut(|data| data.insert_temp(id, memory.clone()));
        ui.ctx().request_repaint();
    }
    // What the widget took: the scroll it used is cleared from egui's
    // `smooth_scroll_delta`, which a parent `ScrollArea` reads after its
    // contents.
    let input = &options.input;
    let hovered = response.hovered();
    let scroll_taken: [bool; 2] = match input.scroll {
        Propagation::AlwaysConsume => [hovered, hovered],
        Propagation::ConsumeWhenUsed => [
            nav.scroll[0] != 0.0 && moved[0],
            nav.scroll[1] != 0.0 && moved[1],
        ],
        _ => [false, false],
    };
    // A zoom on the widget's own modifiers came from the wheel, which egui
    // also left in the scroll delta.
    let zoom_used = nav.zoom.is_some() && (moved[0] || moved[1]);
    consumed.zoom = match input.zoom {
        Propagation::AlwaysConsume => hovered && nav.zoom.is_some(),
        Propagation::ConsumeWhenUsed => zoom_used,
        _ => false,
    };
    // The wheel the widget's own zoom modifiers own (this frame's turn and
    // egui's smoothed remainder) is taken while the zoom acts.
    let wheel_taken = nav.wheel_zoom && hovered && input.zoom.acts();
    consumed.zoom |= wheel_taken;
    consumed.scroll = [
        scroll_taken[0] || wheel_taken,
        scroll_taken[1] || wheel_taken,
    ];
    if consumed.scroll != [false, false] {
        ui.input_mut(|input| {
            for (axis, taken) in consumed.scroll.into_iter().enumerate() {
                if taken {
                    input.smooth_scroll_delta[axis] = 0.0;
                }
            }
        });
    }
    let senses_drag = response.sense.senses_drag();
    consumed.primary_drag = senses_drag
        && input.primary_drag.acts()
        && response.dragged_by(egui::PointerButton::Primary);
    consumed.secondary_drag = senses_drag
        && input.secondary_drag.acts()
        && response.dragged_by(egui::PointerButton::Secondary);
    consumed.click = input.click.acts() && response.clicked();
    consumed.double_click = input.double_click.acts() && response.double_clicked();
    let picked = shown.selected != memory.last_selected;
    if picked {
        memory.last_selected = shown.selected.clone();
        ui.ctx()
            .data_mut(|data| data.insert_temp(id, memory.clone()));
    }
    let interaction = Interaction {
        view_changed: moved[0] || moved[1] || nav.reset,
        tool_changed,
        picked,
        region_selected: shown.region_selected,
        consumed,
    };
    if let Some(text) = &shown.tooltip
        && response.hovered()
    {
        response = response.on_hover_text_at_pointer(text);
    }
    PlotResponse {
        inner,
        response,
        id,
        plot_rect: shown.plot_rect,
        bounds: shown.bounds,
        pointer: shown.pointer,
        hovered_data: shown.hovered,
        selected_data: shown.selected,
        selected_annotation: shown.selected_annotation,
        following: shown.following,
        selected_in_view: shown.selected_in_view,
        primary_drag: primary,
        interaction,
        reloaded: shown.reloaded,
        error: shown.error,
    }
}

/// Draws `error` in `rect`: egui's error colour and body font, wrapped to
/// the rectangle and centred in it, clipped to it.
pub(crate) fn paint_error(ui: &egui::Ui, rect: egui::Rect, error: &Error) {
    const MARGIN: f32 = 8.0;
    let color = ui.visuals().error_fg_color;
    let font = egui::TextStyle::Body.resolve(ui.style());
    let wrap = (rect.width() - 2.0 * MARGIN).max(1.0);
    let painter = ui.painter_at(rect);
    let galley = painter.layout(error.to_string(), font, color, wrap);
    let size = galley.size();
    let at = egui::pos2(
        (rect.center().x - size.x / 2.0).max(rect.min.x + MARGIN),
        (rect.center().y - size.y / 2.0).max(rect.min.y + MARGIN),
    );
    painter.galley(at, galley, color);
}

fn failed(error: Error) -> Shown {
    Shown {
        error: Some(error),
        bounds: None,
        pointer: None,
        hovered: None,
        selected: None,
        selected_annotation: None,
        tooltip: None,
        repaint: false,
        plot_rect: None,
        chart_rect: None,
        following: None,
        selected_in_view: None,
        fitted: false,
        region_selected: false,
        reloaded: false,
    }
}

/// The locked part of `show`: data, document, bounds, input. `true` when
/// the plot should draw again (a pick is pending).
#[allow(clippy::too_many_arguments)]
fn update<K: PlotKind>(
    renderer: &mut Renderer,
    slot: &mut WidgetSlot,
    kind: &mut K,
    frame: &Frame<'_>,
    memory: &mut PlotMemory,
    nav: &Nav,
    events: &Events,
    clicked_at: Option<[f32; 2]>,
    toggled: &mut Option<u64>,
    wrote_bounds: &mut bool,
    moved: &mut [bool; 2],
    follow: Follow<'_>,
) -> Result<bool, Error> {
    kind.sync(renderer, slot, frame)?;
    // Read after the sync: a monotonic plot restyled or moved to another
    // display scale is registered afresh (`WidgetSlot::retarget`).
    let target = slot.target;

    // The bounds: automatic ones are fitted once per data and document;
    // the user's are applied when the chart drifted from them.
    if nav.reset {
        memory.bounds = None;
        memory.user = [false, false];
        slot.fitted = None;
        // A double click on a live plot resumes the follow, autoscaled.
        *follow.following = follow.newest.is_some();
        kind.reset(renderer, slot)?;
        kind.sync(renderer, slot, frame)?;
    }
    // A following live plot's x is the window its appends slid: the bounds
    // the user chose keep their y and their x span, never their x place. On
    // the frame the follow resumes, the window returns to the newest sample
    // at that span.
    if let (Some(newest), true, Some(chosen)) =
        (follow.newest, *follow.following, memory.bounds.as_mut())
    {
        let shown = bounds_of(target.config(renderer)?);
        if follow.resume {
            let span = chosen.max[0] - chosen.min[0];
            chosen.min[0] = newest - span;
            chosen.max[0] = newest;
        } else {
            chosen.min[0] = shown.min[0];
            chosen.max[0] = shown.max[0];
        }
    }
    // Automatic bounds resume too: the window paused while samples
    // arrived returns to the newest sample at its span, on this frame.
    if let (Some(newest), true, true, None) = (
        follow.newest,
        *follow.following,
        follow.resume,
        memory.bounds,
    ) {
        let shown = bounds_of(target.config(renderer)?);
        let span = shown.max[0] - shown.min[0];
        let mut at_newest = shown;
        at_newest.min[0] = newest - span;
        at_newest.max[0] = newest;
        if at_newest != shown && at_newest.is_valid() {
            kind.set_bounds(renderer, slot, at_newest)?;
        }
    }
    // Per axis, as egui_plot's `bounds_modified`: an axis the user set is
    // held at `memory.bounds`, any other is fitted to the data (G1).
    let automatic = match memory.bounds {
        None => [true, true],
        Some(_) => [!memory.user[0], !memory.user[1]],
    };
    if automatic != [false, false] {
        // A data revision or a change of the series set: the plot asks
        // the renderer for a fit on the first data, when the series set
        // changed, and after that only when its policy says the data
        // calls for one. Bounds the host fixed on both axes are written
        // and never fitted.
        // The shape, not the whole document: a title or a label that
        // changes asks no fit (B3).
        let key = (slot.data_generation, slot.shape.unwrap_or(0));
        if slot.fitted != Some(key) {
            let fixed = frame.options.default_x.is_some() && frame.options.default_y.is_some();
            let extents = kind.data_extents(renderer, frame)?;
            let first = slot.fitted.map(|(_, spec)| spec) != Some(key.1);
            let shown = bounds_of(target.config(renderer)?);
            let fit = first
                || match (extents, slot.fit_extents) {
                    (Some(now), Some(last)) => {
                        !fixed
                            && (slot.reshaped
                                || asks_for_fit(frame.options.auto_fit, now, last, shown))
                    }
                    // The kind cannot read its data's extents: fit.
                    _ => !fixed || slot.fit_extents.is_none(),
                };
            if fit {
                kind.auto_fit(renderer, slot, !fixed)?;
                if !fixed {
                    slot.fits += 1;
                }
                let fitted = bounds_of(target.config(renderer)?);
                let adjusted = adjust(fitted, frame.options);
                if adjusted != fitted && adjusted.is_valid() {
                    kind.set_bounds(renderer, slot, adjusted)?;
                }
                slot.fit_extents = extents.or(Some(DataExtents::EMPTY));
                slot.reshaped = false;
            } else if let (Some(now), Some(mut last)) = (extents, slot.fit_extents)
                && let Some(color) = asks_for_colors(frame.options.auto_fit, now.color, last.color)
            {
                kind.fit_colors(renderer, slot, color)?;
                last.color = color;
                slot.fit_extents = Some(last);
            }
            slot.fitted = Some(key);
        }
    }
    if let Some(chosen) = memory.bounds {
        // The user's axes are applied when the chart drifted from them; an
        // automatic axis keeps what the fit chose.
        let shown = bounds_of(target.config(renderer)?);
        let mut bounds = chosen;
        for axis in 0..2 {
            if automatic[axis] {
                bounds.min[axis] = shown.min[axis];
                bounds.max[axis] = shown.max[axis];
            }
        }
        memory.bounds = Some(bounds);
        if shown != bounds && bounds.is_valid() {
            kind.set_bounds(renderer, slot, bounds)?;
        }
    }

    // figgy's interactions, then egui_plot's navigation on what they left.
    // An upload is refused in `sync` above, before this: the shell's
    // eviction retry (A1) relies on it.
    let outcome = input::handle(renderer, slot, events)?;
    if let Some(ask) = &nav.region {
        input::select_region(renderer, slot, &ask.path, ask.lasso, ask.mode)?;
    }
    slot.input_pass = frame.pass;
    if let Some(plot) = outcome.plot_resize {
        kind.resize_plot(renderer, target, frame.panel, plot)?;
    }
    let config = target.config(renderer)?;
    let current = bounds_of(config);
    let area = config.data_area().ok().map(|area| area.0);
    if let Some(area) = area {
        // A drag pans only the axes `allow_drag` names.
        let drag = frame.options.allow_drag;
        let dragged = [
            outcome.pan[0] + nav.drag_pan[0],
            outcome.pan[1] + nav.drag_pan[1],
        ];
        let pan = [
            if drag.x { dragged[0] } else { 0.0 } + nav.scroll[0],
            if drag.y { dragged[1] } else { 0.0 } + nav.scroll[1],
        ];
        let mut next = current;
        if config.view_3d().is_some() {
            // A drag orbits the camera (by egui points), a zoom moves it;
            // the box keeps its ranges. A scroll has nothing to pan: it is
            // not an orbit, and stays the page's.
            let mut view = config.clone();
            let ppp = frame.pixels_per_point.max(1e-3);
            let mut camera_moved = false;
            let orbit = [
                if drag.x { dragged[0] } else { 0.0 },
                if drag.y { dragged[1] } else { 0.0 },
            ];
            if orbit != [0.0, 0.0] {
                camera_moved |= view.orbit_view(orbit[0] / ppp, orbit[1] / ppp);
            }
            if let Some((factor, _)) = nav.zoom {
                // The factor that moved, in or out: a scroll zooms on its
                // vertical factor while the horizontal one stays at 1.
                let factor = if factor[0].ln().abs() > factor[1].ln().abs() {
                    factor[0]
                } else {
                    factor[1]
                };
                // The box is fitted at the first camera distance and never
                // drawn larger, so a zoom in from there moves no pixel: it
                // is no move (the wheel stays the zoom's, as at any zoom
                // limit).
                let mut zoomed = view.clone();
                if zoomed.zoom_view(f64::from(factor)) && box_moved(&view, &zoomed) {
                    view = zoomed;
                    camera_moved = true;
                }
            }
            if camera_moved {
                target.write_config(renderer, view)?;
                // The view moved: reported, and the wheel it used is taken.
                *moved = [true, true];
            }
        } else if config.polar().is_some() {
            // The radius zooms about the centre; the angle axis only picks
            // its ticks.
            if let Some((factor, _)) = nav.zoom {
                let f = f64::from(factor[1]);
                if f > 0.0 && f.is_finite() {
                    next.max[1] = next.min[1] + (next.max[1] - next.min[1]) / f;
                }
            }
        } else if let Some(at) = nav.zoom.map(|(_, at)| at).or(match slot.pointer.gesture {
            Gesture::Pan { from } if pan != [0.0, 0.0] => Some(from),
            _ => None,
        }) && let Some((index, panel)) = subplot_at(target.config(renderer)?, at)
        {
            // A subplot panel under the pointer (a figure's docked track or
            // second panel) pans and zooms its own axes; an axis it links
            // moves the axis it links to, which the link carries back.
            *moved = move_subplot(renderer, target, index, panel, pan, nav.zoom)?;
        } else {
            let config = target.config(renderer)?;
            if pan != [0.0, 0.0] {
                next = panned(config, next, area, pan);
            }
            if let Some((factor, at)) = nav.zoom {
                next = zoomed(config, next, area, factor, at);
            }
        }
        if let Some([x0, y0, x1, y1]) = nav.boxed {
            // On a live plot the box's x is held to the plot area: one
            // ending in the right margin keeps its span from where the user
            // pressed to the plot's edge (B5).
            let (x0, x1) = if follow.newest.is_some() {
                let (left, right) = (area.x as f32, (area.x + area.width) as f32);
                (x0.clamp(left, right), x1.clamp(left, right))
            } else {
                (x0, x1)
            };
            let config = target.config(renderer)?;
            let corner = |at| px_to_data(config, at, area, current, true);
            let (a, b) = match (corner([x0, y0]), corner([x1, y1])) {
                (Some(a), Some(b)) => (a, b),
                _ => (
                    [current.min[0], current.min[1]],
                    [current.max[0], current.max[1]],
                ),
            };
            // A box zooms the axes its tool names; the others keep theirs.
            let [x, y] = nav.boxed_axes;
            next = PlotBounds::from_ranges(
                if x {
                    [a[0].min(b[0]), a[0].max(b[0])]
                } else {
                    next.x()
                },
                if y {
                    [a[1].min(b[1]), a[1].max(b[1])]
                } else {
                    next.y()
                },
            );
        }
        if let Some(newest) = follow.newest {
            let was_following = *follow.following;
            next = followed(
                current,
                next,
                newest,
                area,
                // A drag or scroll mostly along x moves the window in x;
                // one mostly along y is a y pan. A box in x is its own move.
                pan[0].abs() > pan[1].abs(),
                nav.boxed.is_some() && nav.boxed_axes[0],
                follow.following,
            );
            // x navigation stays inside what the host lent: a zoom out
            // stops at the retained history, a pan back at its oldest
            // sample.
            // Only a move the user made is held in: a paused window the
            // host's dropped samples left behind stays where it was.
            // The limits are the history or, where the window already
            // reaches past it (paused while the host dropped samples), the
            // window's own edges: a zoom in stays anchored at the pointer
            // and a pan does not jump into the retained history.
            if let Some(oldest) = follow.oldest.filter(|_| next.x() != current.x()) {
                // A move that resumed the follow put the right edge on the
                // newest sample: it stays there, whatever the paused window
                // reached (a host that restarted its data leaves it past
                // the newest sample).
                let (low, high) = if *follow.following && !was_following {
                    (oldest.min(next.min[0]), newest)
                } else {
                    (oldest.min(current.min[0]), newest.max(current.max[0]))
                };
                next = within_x(next, low, high);
                // A pan back that had no history to reach moved nothing:
                // the plot keeps following.
                if was_following && next.max[0] >= current.max[0] {
                    *follow.following = true;
                }
            }
        }
        if next != current && next.is_valid() {
            *moved = [next.x() != current.x(), next.y() != current.y()];
            memory.bounds = Some(next);
            // Only the axes the move changed are the user's (as egui_plot).
            for axis in 0..2 {
                memory.user[axis] |= moved[axis];
            }
            kind.set_bounds(renderer, slot, next)?;
            *wrote_bounds = true;
        }
    }
    // A click on a legend entry hides or shows its item.
    if let (Some(at), Some(_)) = (clicked_at, frame.options.legend) {
        let rows = kind.legend_identities();
        *toggled = legend_entry_at(target.config(renderer)?, slot, at, rows.len())
            .and_then(|entry| rows.get(entry).copied());
    }
    Ok(outcome.repaint)
}

/// Whether the 3D box of `after` is drawn elsewhere than `before`'s: a
/// corner moves by a hundredth of a pixel or more. A camera distance change
/// that only moves depth (an orthographic camera inside its first fit) is
/// not.
fn box_moved(before: &Config, after: &Config) -> bool {
    let (Some(a), Some(b)) = (before.view_matrix(), after.view_matrix()) else {
        return true;
    };
    (0..8).any(|corner| {
        let t = [
            f64::from(corner & 1),
            f64::from((corner >> 1) & 1),
            f64::from((corner >> 2) & 1),
        ];
        match (a.project(t), b.project(t)) {
            (Some(p), Some(q)) => (p[0] - q[0]).abs() >= 0.01 || (p[1] - q[1]).abs() >= 0.01,
            _ => true,
        }
    })
}

/// A live plot's follow state for one frame.
struct Follow<'a> {
    /// The x of the newest sample; `None` for a plot that is not live.
    newest: Option<f64>,
    /// The x of the oldest sample the sources hold.
    oldest: Option<f64>,
    following: &'a mut bool,
    /// The follow resumed this frame from a pause.
    resume: bool,
}

/// The bounds a live plot takes from the navigation's `next`, and its
/// follow state after it. x and y are independent: y is taken as it is.
///
/// - **Following.** The right edge stays on the newest sample. A zoom in x
///   changes the window's span about that edge, wherever the pointer is. A
///   pan back in x (`x_pan`, towards older samples) pauses the follow; any
///   other x movement is dropped.
/// - **Paused.** The window is where the user puts it. Panning its right
///   edge forward to within a pixel column of the newest sample resumes
///   the follow at the newest sample.
/// - **A box in x** (`x_box`) zooms to its span. Its right edge within a
///   pixel column of the newest sample keeps (or resumes) the follow at
///   the box's span; a box that ends before it pauses on the box.
fn followed(
    current: PlotBounds,
    mut next: PlotBounds,
    newest: f64,
    area: Rect,
    x_pan: bool,
    x_box: bool,
    following: &mut bool,
) -> PlotBounds {
    // No x movement: nothing to keep or drop. (Recomputing the edges from
    // the span would move them by rounding and cost a full call a frame.)
    if next.x() == current.x() {
        return next;
    }
    let span = next.max[0] - next.min[0];
    let column = span / f64::from(area.width.max(1));
    if x_box {
        // A box zooms to its span (B5). One whose right edge reaches the
        // newest sample keeps a following window following, at the box's
        // span; one that ends before it pauses there.
        if *following && next.max[0] >= current.max[0].min(newest) - column {
            next.max[0] = current.max[0];
            next.min[0] = current.max[0] - span;
        } else if next.max[0] >= newest - column {
            *following = true;
            next.max[0] = newest;
            next.min[0] = newest - span;
        } else {
            *following = false;
        }
        return next;
    }
    if *following {
        if x_pan && next.max[0] < current.max[0] {
            *following = false;
        } else if x_pan {
            // A pan forward has nothing newer to reach: dropped, x exactly
            // as it was (rebuilding it from the moved span would shift the
            // edges by rounding and report a move).
            next.min[0] = current.min[0];
            next.max[0] = current.max[0];
        } else {
            next.max[0] = current.max[0];
            next.min[0] = current.max[0] - span;
        }
    } else if next.max[0] > current.max[0] {
        if next.max[0] >= newest - column {
            *following = true;
            next.max[0] = newest;
            next.min[0] = newest - span;
        }
    }
    next
}

/// `bounds` with its x range moved, then narrowed, into `[oldest, newest]`:
/// a span wider than the extent becomes the extent. y is kept.
fn within_x(mut bounds: PlotBounds, oldest: f64, newest: f64) -> PlotBounds {
    let extent = newest - oldest;
    if extent.is_nan() || extent <= 0.0 {
        return bounds;
    }
    let span = (bounds.max[0] - bounds.min[0]).min(extent);
    if bounds.max[0] > newest {
        bounds.max[0] = newest;
        bounds.min[0] = newest - span;
    }
    if bounds.min[0] < oldest {
        bounds.min[0] = oldest;
        bounds.max[0] = oldest + span;
    }
    bounds
}

/// The legend entry under `at`, by row: the legend box split into one row
/// per entry (`count`: the items with an entry, hidden ones included).
fn legend_entry_at(
    config: &Config,
    slot: &WidgetSlot,
    at: [f32; 2],
    count: usize,
) -> Option<usize> {
    let hitmap = &slot.pointer.hitmap;
    let id = hitmap.find("legend")?;
    let measure = CpuTextMeasure::for_style(&config.draw_style);
    let bounds = hitmap.get(id)?.bounds(config, &measure)?;
    let inside = at[0] >= bounds.x
        && at[0] <= bounds.x + bounds.width
        && at[1] >= bounds.y
        && at[1] <= bounds.y + bounds.height;
    if !inside || count == 0 {
        return None;
    }
    let padding = config.legend.padding;
    let rows = (bounds.height - 2.0 * padding).max(1.0);
    let row = ((at[1] - bounds.y - padding) / rows * count as f32).floor();
    (row >= 0.0).then_some((row as usize).min(count - 1))
}

/// egui_plot's navigation: scroll pans, Ctrl + scroll or a pinch zooms, a
/// secondary-button drag zooms to its box, a double click resets.
fn navigation(
    ui: &egui::Ui,
    response: &egui::Response,
    rect: egui::Rect,
    space: Space,
    options: &Options,
    memory: &mut PlotMemory,
    primary: DragAction,
) -> Nav {
    let pixels_per_point = space.pixels_per_point;
    let input = &options.input;
    let mut nav = Nav {
        reset: (options.allow_double_click_reset
            && input.double_click.acts()
            && response.double_clicked())
            || std::mem::take(&mut memory.fit),
        boxed_axes: [true, true],
        ..Nav::default()
    };
    let hovered = response.hovered();
    let hover = response.hover_pos();
    // The zoom: egui's own (`zoom_delta_2d`: Ctrl + scroll, with Shift x
    // only and Alt y only), or the widget's modifiers read from the wheel
    // events. A pinch zooms both axes either way.
    let (line_speed, zoom_speed) = ui.ctx().options(|options| {
        (
            options.input_options.line_scroll_speed,
            options.input_options.scroll_zoom_speed,
        )
    });
    let zoom_wheel_until = memory.zoom_wheel_until;
    let (zoom, wheel_zoom, scroll, now) = ui.input(|state| {
        let now = state.time;
        let scroll = state.smooth_scroll_delta;
        let Some(modifiers) = options.zoom_modifiers else {
            return (state.zoom_delta_2d(), false, scroll, now);
        };
        // While the widget's zoom modifiers are held, egui's smoothed
        // scroll still spends the wheel over the next frames: it belongs
        // to the zoom, not to a pan.
        // egui spends a wheel turn over a few frames; what is left of one
        // that zoomed is the zoom's, even once the modifier is released.
        let held = modifiers.axes(state.modifiers).is_some() || state.time < zoom_wheel_until;
        let scroll = if held { egui::Vec2::ZERO } else { scroll };
        if state.multi_touch().is_some() {
            return (state.zoom_delta_2d(), false, scroll, now);
        }
        let mut delta = 0.0;
        let mut axes = None;
        // A pinch (a trackpad's zoom gesture arrives as `Event::Zoom`) zooms
        // both axes whatever the modifiers.
        let pinch: f32 = state
            .events
            .iter()
            .filter_map(|event| match event {
                egui::Event::Zoom(factor) => Some(*factor),
                _ => None,
            })
            .product();
        for event in &state.events {
            if let egui::Event::MouseWheel {
                unit,
                delta: wheel,
                modifiers: held,
                ..
            } = event
                && let Some(zoomed) = modifiers.axes(*held)
            {
                let points = match unit {
                    egui::MouseWheelUnit::Point => *wheel,
                    egui::MouseWheelUnit::Line => *wheel * line_speed,
                    egui::MouseWheelUnit::Page => *wheel * state.content_rect().height(),
                };
                delta += points.x + points.y;
                axes = Some(zoomed);
            }
        }
        match axes {
            Some([x, y]) => {
                let factor = (zoom_speed * delta).exp();
                let zoom = egui::vec2(if x { factor } else { 1.0 }, if y { factor } else { 1.0 });
                (zoom * pinch, true, scroll, now)
            }
            None if pinch != 1.0 => (egui::Vec2::splat(pinch), held, scroll, now),
            // The wheel's smoothed remainder while the modifiers are held:
            // the zoom's, not a pan's.
            None => (egui::Vec2::splat(1.0), held, scroll, now),
        }
    });
    nav.wheel_zoom = wheel_zoom;
    if wheel_zoom && zoom != egui::Vec2::splat(1.0) {
        // egui's scroll smoothing lasts a fraction of a second.
        memory.zoom_wheel_until = now + 0.5;
    }
    if hovered && let Some(pos) = hover {
        let at = space.px(pos);
        // Over an axis's tick labels, beside the plot area, a zoom moves
        // only that axis.
        let under = match axis_strip(memory, pos) {
            Some(0) => [true, false],
            Some(_) => [false, true],
            None => [true, true],
        };
        let strip = match memory.zoom_strip {
            Some((strip, until)) if now < until => strip,
            _ => under,
        };
        if zoom != egui::Vec2::splat(1.0) {
            // egui's zoom smoothing lasts a fraction of a second.
            memory.zoom_strip = Some((strip, now + 0.5));
        }
        let zooms = [
            options.allow_zoom.x && strip[0],
            options.allow_zoom.y && strip[1],
        ];
        let factor = [
            if zooms[0] { zoom.x } else { 1.0 },
            if zooms[1] { zoom.y } else { 1.0 },
        ];
        if zoom != egui::Vec2::splat(1.0) || wheel_zoom {
            if input.zoom.acts() && factor != [1.0, 1.0] {
                nav.zoom = Some((factor, at));
            }
        } else if (options.polar || options.three_d)
            && options.allow_zoom.any()
            && input.zoom.acts()
            && input.scroll.acts()
            && options.allow_scroll.y
            && scroll.y != 0.0
        {
            // On polar axes a scroll zooms the radius: there is nothing
            // linear to pan. A plain wheel is a scroll gesture, so it
            // zooms only where the plot takes the scroll: with
            // `allow_scroll(false)` or a `PassThrough` scroll it is the
            // page's.
            nav.zoom = Some(([1.0, (scroll.y / 200.0).exp()], at));
            nav.wheel_zoom = true;
        } else if input.scroll.acts() {
            let scroll = [
                if options.allow_scroll.x {
                    scroll.x
                } else {
                    0.0
                },
                if options.allow_scroll.y {
                    scroll.y
                } else {
                    0.0
                },
            ];
            if scroll != [0.0, 0.0] {
                nav.scroll = [scroll[0] * pixels_per_point, scroll[1] * pixels_per_point];
            }
        }
    }
    // A primary drag on an axis's tick labels zooms that axis, as in
    // egui_plot: right or down zooms in, about where the drag started.
    let rectangular = !options.polar && !options.three_d;
    if rectangular && !options.edit_decorations && input.primary_drag.acts() {
        let primary_button = egui::PointerButton::Primary;
        if response.drag_started_by(primary_button) {
            let origin = ui.input(|state| state.pointer.press_origin());
            memory.axis_drag = origin.and_then(|at| {
                let axis = axis_strip(memory, at);
                // Where the axis cannot zoom, the drag is a drag on the
                // plot: the primary action.
                axis.filter(|&axis| options.allow_axis_zoom_drag[axis] && options.allow_zoom[axis])
                    .map(|axis| (axis, at))
            });
        }
        if !response.dragged_by(primary_button) && !response.drag_started_by(primary_button) {
            memory.axis_drag = None;
        }
        if let Some((axis, at)) = memory.axis_drag
            && response.dragged_by(primary_button)
        {
            let factor = drag_zoom(response.drag_delta()[axis]);
            if factor != 1.0 {
                let mut zoom = [1.0, 1.0];
                zoom[axis] = factor;
                // About the press on this axis, the plot's middle on the other.
                let mut centre = memory.plot_rect.map_or(at, |plot| plot.center());
                centre[axis] = at[axis];
                nav.zoom = Some((zoom, space.px(centre)));
            }
        }
    }
    if rectangular {
        let actions = [
            (
                egui::PointerButton::Primary,
                primary,
                input.primary_drag.acts(),
            ),
            (
                egui::PointerButton::Secondary,
                options.secondary_drag,
                input.secondary_drag.acts(),
            ),
        ];
        for (button, action, acts) in actions {
            if !acts || (button == egui::PointerButton::Primary && memory.axis_drag.is_some()) {
                continue;
            }
            // A secondary drag that pans; the primary pan is figgy's own
            // gesture (`gather`), which starts on the plot.
            if action == DragAction::Pan && button == egui::PointerButton::Secondary {
                if response.dragged_by(button) {
                    let delta = response.drag_delta();
                    nav.drag_pan = [delta.x * pixels_per_point, delta.y * pixels_per_point];
                }
                continue;
            }
            // A continuous scale of one axis, about the press, at the
            // speed of a drag on that axis's tick labels.
            if let Some(axis) = action.scale_axis() {
                if response.drag_started_by(button) {
                    memory.scale_at = ui.input(|state| state.pointer.press_origin());
                }
                if let Some(at) = memory.scale_at
                    && response.dragged_by(button)
                    && options.allow_zoom[axis]
                {
                    let factor = drag_zoom(response.drag_delta()[axis]);
                    if factor != 1.0 {
                        let mut zoom = [1.0, 1.0];
                        zoom[axis] = factor;
                        let mut centre = memory.plot_rect.map_or(at, |plot| plot.center());
                        centre[axis] = at[axis];
                        nav.zoom = Some((zoom, space.px(centre)));
                    }
                }
                if response.drag_stopped_by(button) {
                    memory.scale_at = None;
                }
                continue;
            }
            if let Some(lasso) = action.region_lasso() {
                region_drag(ui, response, space, memory, &mut nav, button, lasso);
                continue;
            }
            let Some(axes) = action.box_axes() else {
                continue;
            };
            if response.drag_started_by(button) {
                // Where the button went down, not where the drag was
                // recognised a few points later.
                memory.box_start = ui
                    .input(|input| input.pointer.press_origin())
                    .or_else(|| response.interact_pointer_pos());
                memory.box_axes = axes;
            }
            if response.drag_stopped_by(button)
                && let (Some(start), Some(end)) =
                    (memory.box_start.take(), response.interact_pointer_pos())
            {
                // Held to the widget: a box over the tick labels zooms as
                // the input table says. A box past the plot's right edge on
                // a following live plot is a box, not a forward pan
                // (`followed`, B5).
                let a = start.clamp(rect.min, rect.max);
                let b = end.clamp(rect.min, rect.max);
                let wide = !axes[0] || (a.x - b.x).abs() > 4.0;
                let tall = !axes[1] || (a.y - b.y).abs() > 4.0;
                if wide && tall {
                    let (a, b) = (space.px(a), space.px(b));
                    nav.boxed = Some([a[0], a[1], b[0], b[1]]);
                    nav.boxed_axes = axes;
                }
            }
        }
    }
    nav
}

/// One frame of a lasso or selection box dragged with `button` (#684):
/// the path grows while the button is held; on release it is asked of the
/// plot (`nav.region`), joined by the modifiers held then.
fn region_drag(
    ui: &egui::Ui,
    response: &egui::Response,
    space: Space,
    memory: &mut PlotMemory,
    nav: &mut Nav,
    button: egui::PointerButton,
    lasso: bool,
) {
    if response.drag_started_by(button) {
        // From where the button went down, as a box zoom.
        let start = ui
            .input(|input| input.pointer.press_origin())
            .or_else(|| response.interact_pointer_pos());
        memory.region = start.map(|start| (lasso, vec![start]));
    }
    let at = response.interact_pointer_pos();
    if (response.dragged_by(button) || response.drag_stopped_by(button))
        && let (Some((lasso, path)), Some(at)) = (memory.region.as_mut(), at)
    {
        if !*lasso {
            path.truncate(1);
            path.push(at);
        } else if path.last().is_none_or(|last| last.distance(at) >= 1.0) {
            // A point per point moved: the path is as fine as the pointer.
            path.push(at);
        }
    }
    if response.drag_stopped_by(button)
        && let Some((lasso, path)) = memory.region.take()
    {
        let held = ui.input(|input| input.modifiers);
        let mode = match (held.shift, held.alt) {
            (true, true) => renderer::SelectionMode::Intersect,
            (true, false) => renderer::SelectionMode::Add,
            (false, true) => renderer::SelectionMode::Subtract,
            (false, false) => renderer::SelectionMode::Replace,
        };
        nav.region = Some(RegionAsk {
            lasso,
            path: path.into_iter().map(|at| space.px(at)).collect(),
            mode,
        });
    }
}

/// The toolbox in the plot's top right corner: Pan, Box, X, Y, Sx and Sy
/// choose
/// what a primary drag does, Fit returns to the automatic bounds on the next
/// frame. Returns whether a click changed `memory`.
/// The height of the toolbox's band at the top of the widget, in points.
const TOOLBOX_BAND: f32 = 22.0;

/// The least height, in points, the chart keeps under the toolbox's band:
/// a plot shorter than both shows no toolbox, so its data area does not
/// vanish under the band.
const TOOLBOX_MIN_CHART: f32 = 80.0;

/// Whether the plot shows its toolbox: asked for, rectangular, and tall
/// enough for the band and a chart under it.
fn shows_toolbox(options: &Options, rect: egui::Rect) -> bool {
    options.toolbox
        && !options.polar
        && !options.three_d
        && rect.height() >= TOOLBOX_BAND + TOOLBOX_MIN_CHART
}

/// The toolbox: `Some(Some(tool))` when a tool was clicked, `Some(None)`
/// when Fit was, `None` when nothing was.
fn toolbox(
    ui: &egui::Ui,
    rect: egui::Rect,
    id: egui::Id,
    memory: &mut PlotMemory,
    primary: DragAction,
) -> Option<Option<DragAction>> {
    const TOOLS: [(&str, Option<DragAction>, &str); 7] = [
        ("Pan", Some(DragAction::Pan), "Left drag pans the plot."),
        (
            "Box",
            Some(DragAction::BoxZoom),
            "Left drag draws a box; the plot zooms to it.",
        ),
        (
            "X",
            Some(DragAction::ZoomX),
            "Left drag marks an x span; the plot zooms x to it.",
        ),
        (
            "Y",
            Some(DragAction::ZoomY),
            "Left drag marks a y span; the plot zooms y to it.",
        ),
        (
            "Sx",
            Some(DragAction::ScaleX),
            "Left drag scales x while you drag: right zooms in, left out.",
        ),
        (
            "Sy",
            Some(DragAction::ScaleY),
            "Left drag scales y while you drag: down zooms in, up out.",
        ),
        ("Fit", None, "Back to the whole data (as a double click)."),
    ];
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    let font = egui::FontId::proportional(11.0);
    let mut right = rect.right() - 4.0;
    let top = rect.top() + 4.0;
    let mut clicked = None;
    for (index, (label, tool, tip)) in TOOLS.iter().enumerate().rev() {
        let galley =
            painter.layout_no_wrap((*label).to_owned(), font.clone(), visuals.text_color());
        let button = egui::Rect::from_min_max(
            egui::pos2(right - galley.size().x - 10.0, top),
            egui::pos2(right, top + galley.size().y + 4.0),
        );
        right = button.left() - 2.0;
        let response = ui.interact(
            button,
            id.with(("egui_figure::tool", index)),
            egui::Sense::click(),
        );
        let response = response.on_hover_text(*tip);
        // Named for screen readers and UI tests, selected when chosen.
        let chosen = tool.is_some_and(|tool| tool == primary);
        response
            .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, chosen, *label));
        if response.clicked() {
            match tool {
                Some(tool) => memory.tool = Some(*tool),
                None => memory.fit = true,
            }
            clicked = Some(*tool);
        }
        let chosen = tool.is_some_and(|tool| tool == primary);
        let fill = if chosen {
            visuals.selection.bg_fill
        } else if response.hovered() {
            visuals.widgets.hovered.weak_bg_fill
        } else {
            visuals.widgets.inactive.weak_bg_fill
        };
        painter.rect_filled(button, 3.0, fill);
        let text = if chosen {
            visuals.selection.stroke.color
        } else {
            visuals.text_color()
        };
        painter.galley_with_override_text_color(
            button.center() - galley.size() / 2.0,
            galley,
            text,
        );
    }
    clicked
}

/// The box zoom in progress and the linked cursor.
#[allow(clippy::too_many_arguments)]
fn overlays(
    ui: &egui::Ui,
    rect: egui::Rect,
    memory: &PlotMemory,
    response: &egui::Response,
    plot_rect: Option<egui::Rect>,
    bounds: Option<PlotBounds>,
    cursor: Option<(Option<CursorMemory>, [bool; 2])>,
    id: egui::Id,
    [primary, secondary]: [DragAction; 2],
) {
    let painter = ui.painter_at(rect);
    let stroke = ui.visuals().widgets.active.fg_stroke;
    let boxing = (secondary.box_axes().is_some()
        && response.dragged_by(egui::PointerButton::Secondary))
        || (primary.box_axes().is_some() && response.dragged_by(egui::PointerButton::Primary));
    if let (Some(start), Some(now), true) = (memory.box_start, response.hover_pos(), boxing) {
        // An axis the box leaves alone spans the whole plot area.
        let span = plot_rect.unwrap_or(rect);
        let [x, y] = memory.box_axes;
        let boxed = egui::Rect::from_x_y_ranges(
            if x {
                start.x.min(now.x)..=start.x.max(now.x)
            } else {
                span.x_range().into()
            },
            if y {
                start.y.min(now.y)..=start.y.max(now.y)
            } else {
                span.y_range().into()
            },
        );
        painter.rect_stroke(boxed, 0.0, stroke, egui::StrokeKind::Inside);
    }
    // The lasso or selection box being dragged, closed back to its start.
    // A drag whose release the widget missed draws nothing.
    if let Some((lasso, path)) = memory.region.as_ref().filter(|_| response.dragged())
        && let (Some(&first), Some(&last)) = (path.first(), path.last())
    {
        if *lasso {
            for pair in path.windows(2) {
                painter.line_segment([pair[0], pair[1]], stroke);
            }
            let closing = egui::Stroke::new(stroke.width, stroke.color.gamma_multiply(0.5));
            painter.line_segment([last, first], closing);
        } else {
            let boxed = egui::Rect::from_two_pos(first, last);
            painter.rect_stroke(boxed, 0.0, stroke, egui::StrokeKind::Inside);
        }
    }
    if let (Some((Some(shared), axes)), Some(plot), Some(bounds)) = (cursor, plot_rect, bounds)
        && shared.owner != id
        && let Some([x, y]) = shared.at
    {
        let weak = egui::Stroke::new(1.0, ui.visuals().weak_text_color());
        if axes[0] {
            let t = ((x - bounds.min[0]) / (bounds.max[0] - bounds.min[0])) as f32;
            let px = plot.left() + t * plot.width();
            if (plot.left()..=plot.right()).contains(&px) {
                painter.vline(px, plot.y_range(), weak);
            }
        }
        if axes[1] {
            let t = ((y - bounds.min[1]) / (bounds.max[1] - bounds.min[1])) as f32;
            let py = plot.bottom() - t * plot.height();
            if (plot.top()..=plot.bottom()).contains(&py) {
                painter.hline(plot.x_range(), py, weak);
            }
        }
    }
}

/// The bounds the document shows: its bottom x and left y ranges.
pub(crate) fn bounds_of(config: &Config) -> PlotBounds {
    // A categorical axis shows its category window, in category
    // coordinates (category `i` at `i`).
    let (x0, x1) = config.bottom_x.data_range();
    let (y0, y1) = config.left_y.data_range();
    PlotBounds::from_ranges([x0, x1], [y0, y1])
}

/// Fitted bounds with the builders' default bounds and included values.
/// The axis whose tick-label strip holds `pos` (0 x, 1 y): beside the
/// plot area last shown and inside the chart's own area.
fn axis_strip(memory: &PlotMemory, pos: egui::Pos2) -> Option<usize> {
    let plot = memory.plot_rect?;
    let chart = memory.chart_rect.unwrap_or(egui::Rect::EVERYTHING);
    if pos.y > plot.bottom() && pos.y <= chart.bottom() && plot.x_range().contains(pos.x) {
        Some(0)
    } else if pos.x < plot.left() && pos.x >= chart.left() && plot.y_range().contains(pos.y) {
        Some(1)
    } else {
        None
    }
}

/// The zoom factor of a scale or tick-label drag moved `delta` points this
/// frame: exponential, so a fast drag keeps zooming the way a slow one
/// does (`1 + 0.02 delta` reached zero at 50 points and was dropped).
fn drag_zoom(delta: f32) -> f32 {
    (0.02 * delta).clamp(-8.0, 8.0).exp()
}

fn adjust(fitted: PlotBounds, options: &Options) -> PlotBounds {
    let mut x = options.default_x.unwrap_or(fitted.x());
    let mut y = options.default_y.unwrap_or(fitted.y());
    if let Some([min, max]) = options.include_x {
        x = [x[0].min(min), x[1].max(max)];
    }
    if let Some([min, max]) = options.include_y {
        y = [y[0].min(min), y[1].max(max)];
    }
    PlotBounds::from_ranges(x, y)
}

/// A physical pixel in a polar plot's data coordinates, `[angle,
/// radius]`: the inverse of the display mapping through the document's
/// polar geometry and options.
fn polar_to_data(config: &Config, at: [f32; 2]) -> Option<[f64; 2]> {
    let polar = config.polar()?;
    let geometry = config.polar_geometry()?;
    let dx = f64::from(at[0] - geometry.center[0]);
    let dy = f64::from(geometry.center[1] - at[1]);
    let span = f64::from(geometry.radius - geometry.inner_radius).max(1e-9);
    let fraction = (dx.hypot(dy) - f64::from(geometry.inner_radius)) / span;
    let (r0, r1) = config.left_y.data_range();
    let screen = dy.atan2(dx).to_degrees();
    let degrees = if polar.clockwise {
        polar.zero_angle_degrees - screen
    } else {
        screen - polar.zero_angle_degrees
    }
    .rem_euclid(360.0);
    let turn = match polar.angle_unit {
        renderer::AngleUnit::Radians => std::f64::consts::TAU,
        _ => 360.0,
    };
    Some([degrees / 360.0 * turn, r0 + fraction * (r1 - r0)])
}

/// A physical pixel in data coordinates, through the document's axes: their
/// scale (linear, logarithmic, probability) and their cuts (#200).
/// `across_gaps` reads a pixel inside a broken axis' gap as the cut it stands
/// for, mapped linearly across the gap (navigation); without it such a pixel
/// has no value (the pointer's readout). An axis without values (a polar or
/// 3D document) reads linearly between `bounds`.
fn px_to_data(
    config: &Config,
    at: [f32; 2],
    area: Rect,
    bounds: PlotBounds,
    across_gaps: bool,
) -> Option<[f64; 2]> {
    let [fx, fy] = px_fraction(at, area);
    let space = renderer::pixel_space_for_config(config);
    let x = match axis_value(&space.x, fx, across_gaps) {
        Value::At(x) => x,
        Value::InGap => return None,
        Value::NoAxis => bounds.min[0] + fx * (bounds.max[0] - bounds.min[0]),
    };
    let y = match axis_value(&space.y, fy, across_gaps) {
        Value::At(y) => y,
        Value::InGap => return None,
        Value::NoAxis => bounds.min[1] + fy * (bounds.max[1] - bounds.min[1]),
    };
    Some([x, y])
}

/// A physical pixel as fractions of the data area, from its left and its
/// bottom edge. Not clamped.
fn px_fraction(at: [f32; 2], area: Rect) -> [f64; 2] {
    let tx = f64::from(at[0] - area.x as f32) / f64::from(area.width.max(1));
    let ty = f64::from(at[1] - area.y as f32) / f64::from(area.height.max(1));
    [tx, 1.0 - ty]
}

/// What [`axis_value`] found.
enum Value {
    At(f64),
    /// Inside a broken axis' gap, read without `across_gaps`.
    InGap,
    /// The axis has no values, or no value there (beyond a probability
    /// scale's ends).
    NoAxis,
}

/// The value at visual `fraction` of `axis` (from its left or bottom
/// edge, not clamped), through its scale and cuts (#200).
fn axis_value(axis: &renderer::AxisSpace, fraction: f64, across_gaps: bool) -> Value {
    if !axis.has_values() || !fraction.is_finite() {
        return Value::NoAxis;
    }
    if let Some(value) = axis.value(fraction) {
        return Value::At(value);
    }
    if !across_gaps {
        // `value` refuses only a gap's fraction on a scale that holds the
        // fraction; a scale that holds none has no value there at all.
        return match unbroken_value(axis, fraction) {
            Some(_) => Value::InGap,
            None => Value::NoAxis,
        };
    }
    unbroken_value(axis, fraction).map_or(Value::NoAxis, Value::At)
}

/// The value at visual `fraction` of `axis` with its gaps read as the cuts
/// they stand for: the raw position whose drawn place is `fraction`,
/// found on the break map's remap (monotonic and continuous; outside `0..1`
/// its end pieces extend), then read on the unbroken scale.
fn unbroken_value(axis: &renderer::AxisSpace, fraction: f64) -> Option<f64> {
    let drawn = if axis.inverted {
        1.0 - fraction
    } else {
        fraction
    };
    let raw = axis.breaks.unmap(drawn).unwrap_or_else(|| {
        // Inside a gap, which lies inside 0..1: halve the raw span until
        // its drawn place is the fraction's to within f64.
        let (mut low, mut high) = (0.0_f64, 1.0_f64);
        for _ in 0..64 {
            let mid = 0.5 * (low + high);
            if axis.breaks.remap(mid) < drawn {
                low = mid;
            } else {
                high = mid;
            }
        }
        0.5 * (low + high)
    });
    let unbroken = renderer::AxisSpace {
        breaks: renderer::AxisSpace::NONE.breaks,
        ..*axis
    };
    unbroken.value(if axis.inverted { 1.0 - raw } else { raw })
}

/// The bounds shown between visual fractions `x` and `y` of the data area
/// (from its left and bottom edges): `current` moved or scaled through the
/// document's axes, so a pan and a zoom keep the data under the pointer on
/// a logarithmic or broken axis as on a linear one. An axis that reads no
/// value at an end keeps its current range.
fn bounds_between(config: &Config, current: PlotBounds, x: [f64; 2], y: [f64; 2]) -> PlotBounds {
    let space = renderer::pixel_space_for_config(config);
    let mut next = current;
    for (axis, (space, [from, to])) in [(space.x, x), (space.y, y)].into_iter().enumerate() {
        // An axis the move leaves alone keeps its range to the bit: read
        // back through the map, its far end could round.
        if from == 0.0 && to == 1.0 {
            continue;
        }
        let linear = |f: f64| current.min[axis] + f * (current.max[axis] - current.min[axis]);
        let read = |f: f64| match axis_value(&space, f, true) {
            Value::At(value) => Some(value),
            Value::InGap => None,
            Value::NoAxis if space.has_values() => None,
            Value::NoAxis => Some(linear(f)),
        };
        if let (Some(a), Some(b)) = (read(from), read(to)) {
            next.min[axis] = a.min(b);
            next.max[axis] = a.max(b);
        }
    }
    next
}

/// `bounds` panned by `pan` physical pixels: the content follows the drag.
/// The subplot whose data area holds `at` (panel pixels), with that area;
/// the last drawn wins where panels overlap.
fn subplot_at(config: &Config, at: [f32; 2]) -> Option<(usize, Rect)> {
    config
        .subplots
        .iter()
        .enumerate()
        .rev()
        .find_map(|(index, subplot)| {
            let area = subplot.config.data_area().ok()?.0;
            let inside = at[0] >= area.x as f32
                && at[0] <= (area.x + area.width) as f32
                && at[1] >= area.y as f32
                && at[1] <= (area.y + area.height) as f32;
            inside.then_some((index, area))
        })
}

/// Pans by `pan` and zooms by `zoom` subplot `index`'s axes, drawn in
/// `area`, through the view state; each axis writes the root of its link
/// group. The axes that moved.
fn move_subplot(
    renderer: &mut Renderer,
    target: Target,
    index: usize,
    area: Rect,
    pan: [f32; 2],
    zoom: Option<([f32; 2], [f32; 2])>,
) -> Result<[bool; 2], Error> {
    let Target::Chart(id) = target else {
        return Ok([false, false]);
    };
    let config = renderer.chart(id)?.config();
    let Some(subplot) = config.subplots.get(index) else {
        return Ok([false, false]);
    };
    let shown = bounds_of(&subplot.config);
    let mut next = shown;
    if pan != [0.0, 0.0] {
        next = panned(&subplot.config, next, area, pan);
    }
    if let Some((factor, at)) = zoom {
        next = zoomed(&subplot.config, next, area, factor, at);
    }
    if next == shown || !next.is_valid() {
        return Ok([false, false]);
    }
    let roots = [
        config.subplot_link_root(index, true),
        config.subplot_link_root(index, false),
    ];
    let mut view = renderer.chart(id)?.view_state();
    let moved = [next.x() != shown.x(), next.y() != shown.y()];
    for (axis, root) in roots.into_iter().enumerate() {
        if !moved[axis] {
            continue;
        }
        let cell = match root {
            renderer::CellRef::Subplot(at) => match view.subplots.get_mut(at) {
                Some(cell) => cell,
                None => continue,
            },
            _ => &mut view,
        };
        let state = if axis == 0 {
            &mut cell.bottom_x
        } else {
            &mut cell.left_y
        };
        state.min = next.min[axis];
        state.max = next.max[axis];
    }
    renderer.chart_mut(id)?.set_view_state(view)?;
    Ok(moved)
}

fn panned(config: &Config, bounds: PlotBounds, area: Rect, pan: [f32; 2]) -> PlotBounds {
    let dx = f64::from(pan[0]) / f64::from(area.width.max(1));
    let dy = f64::from(pan[1]) / f64::from(area.height.max(1));
    bounds_between(config, bounds, [-dx, 1.0 - dx], [dy, 1.0 + dy])
}

/// `bounds` zoomed by `factor` about the physical pixel `at`, which keeps
/// its data.
fn zoomed(
    config: &Config,
    bounds: PlotBounds,
    area: Rect,
    factor: [f32; 2],
    at: [f32; 2],
) -> PlotBounds {
    let anchor = px_fraction(at, area);
    let span = |axis: usize| {
        let f = f64::from(factor[axis]);
        // A factor of 1 leaves the axis alone (`bounds_between`).
        if f > 0.0 && f.is_finite() && f != 1.0 {
            [
                anchor[axis] - anchor[axis] / f,
                anchor[axis] + (1.0 - anchor[axis]) / f,
            ]
        } else {
            [0.0, 1.0]
        }
    };
    bounds_between(config, bounds, span(0), span(1))
}

fn px_to_points(rect: Rect, pixels_per_point: f32) -> egui::Rect {
    egui::Rect::from_min_size(
        egui::pos2(
            rect.x as f32 / pixels_per_point,
            rect.y as f32 / pixels_per_point,
        ),
        egui::vec2(
            rect.width as f32 / pixels_per_point,
            rect.height as f32 / pixels_per_point,
        ),
    )
}

/// Where the chart of a widget at `rect` is prepared, in the target's
/// physical pixels, and the offset its paint moves it by.
///
/// The chart is prepared at the corner `(0, 0)` and its whole position on
/// the target is the paint offset (`PaintTarget::with_offset`, [#586](https://github.com/shim9610/figgy/issues/586)).
/// A scroll then changes only the offset: the document is not edited, and
/// nothing is laid out or rastered again. The corner may be negative, left
/// of or above the window ([#581](https://github.com/shim9610/figgy/issues/581)): the chart keeps its place and size and
/// the target cuts it. The offset is snapped to whole pixels, and the size
/// is the widget's own, whatever its corner, so a scroll by a fraction of
/// a pixel neither resizes nor resamples the chart.
pub(crate) fn place_px(rect: egui::Rect, pixels_per_point: f32) -> (Rect, [i32; 2]) {
    let x0 = (rect.min.x * pixels_per_point).round();
    let y0 = (rect.min.y * pixels_per_point).round();
    let width = (rect.width() * pixels_per_point).round().max(1.0);
    let height = (rect.height() * pixels_per_point).round().max(1.0);
    let panel = Rect {
        x: 0,
        y: 0,
        width: width as u32,
        height: height as u32,
    };
    (panel, [x0 as i32, y0 as i32])
}

/// The chart's pixel space: the target's physical pixels, less the offset
/// the paint moves the chart by. Pointer positions go into it before the
/// renderer sees them, and its rectangles come back out to egui's points.
#[derive(Clone, Copy)]
struct Space {
    pixels_per_point: f32,
    offset: [i32; 2],
}

impl Space {
    /// `pos` in the chart's pixels.
    fn px(self, pos: egui::Pos2) -> [f32; 2] {
        [
            pos.x * self.pixels_per_point - self.offset[0] as f32,
            pos.y * self.pixels_per_point - self.offset[1] as f32,
        ]
    }

    /// `rect`, in the chart's pixels, in egui's points.
    fn points(self, rect: Rect) -> egui::Rect {
        let shift = egui::vec2(self.offset[0] as f32, self.offset[1] as f32);
        px_to_points(rect, self.pixels_per_point).translate(shift / self.pixels_per_point)
    }
}

/// The chart area moved to `panel`, with the parent's insets followed.
/// A layout the widget keeps fitted starts from `natural`, the outer
/// margins it last had at a size that needed no shrinking, so a plot that
/// was once too short for them takes them back when it grows; one the user
/// laid out keeps its own. `true` when the margins had to shrink.
pub(crate) fn place(config: &mut Config, panel: Rect, natural: Option<[f32; 4]>) -> bool {
    let before = config.has_insets().then(|| config.clone());
    config.chart_area = ChartArea(panel);
    if let Some(before) = before {
        config.follow_parent_areas(&before, None);
    }
    if let Some(natural) = natural
        && config.layout_state.is_fitted()
    {
        set_out_margins(config, natural);
    }
    let margins = out_margins(config);
    leave_data_area(config);
    out_margins(config) != margins
}

/// Writes the four axes' outer margins: top, bottom, left, right.
pub(crate) fn set_out_margins(config: &mut Config, [top, bottom, left, right]: [f32; 4]) {
    config.top_x.out_margin = top;
    config.bottom_x.out_margin = bottom;
    config.left_y.out_margin = left;
    config.right_y.out_margin = right;
}

/// The four axes' outer margins: top, bottom, left, right.
pub(crate) fn out_margins(config: &Config) -> [f32; 4] {
    [
        config.top_x.out_margin,
        config.bottom_x.out_margin,
        config.left_y.out_margin,
        config.right_y.out_margin,
    ]
}

/// Halves the axes' outer margins until the panel keeps a data area: a
/// short or narrow plot (the default margins are up to 110 pt) is
/// registered with room to draw, and the layout fit that follows sets its
/// margins from its labels.
pub(crate) fn leave_data_area(config: &mut Config) {
    for _ in 0..8 {
        if config.data_area().is_ok() {
            return;
        }
        for axis in [
            &mut config.top_x,
            &mut config.bottom_x,
            &mut config.left_y,
            &mut config.right_y,
        ] {
            axis.out_margin *= 0.5;
        }
    }
}

/// The frame's figgy input over the plot, in physical pixels.
fn gather(
    ui: &egui::Ui,
    response: &egui::Response,
    rect: egui::Rect,
    space: Space,
    options: &Options,
    primary: DragAction,
) -> Events {
    let input = &options.input;
    // A primary drag pans when its action is `Pan` (a polar plot pans
    // nothing; a 3D plot's drag orbits).
    let plot_drag_pans = options.allow_drag.any()
        && !options.allow_plot_area_edit
        && !options.polar
        && (options.three_d || primary == DragAction::Pan)
        && input.primary_drag.acts();
    let edit = options.edit_decorations;
    // The plot area is typesetting too: it moves with the general unlock or
    // with its own (`allow_plot_area_edit`).
    let plot_area_edit = edit || options.allow_plot_area_edit;
    let pixels_per_point = space.pixels_per_point;
    let px = |pos: egui::Pos2| space.px(pos);
    // Read from the response before `ui.input` locks the context: the
    // response reads it too.
    let focused = response.has_focus();
    let hovered = response.hovered();
    let hover = response.hover_pos().map(px);
    // `.select(false)` turns the data selection off: no click selects, no
    // key steps or clears, and a press asks no pick.
    let keys = options.input.keys.acts() && options.select;
    let select = options.input.click.acts() && options.select;
    ui.input(|input| {
        let pointer = &input.pointer;
        let press = pointer
            .primary_pressed()
            .then(|| pointer.press_origin())
            .flatten()
            .filter(|origin| hovered && rect.contains(*origin))
            .map(px);
        let delta = pointer.delta();
        let key = |key: egui::Key| keys && focused && input.key_pressed(key);
        let step = if key(egui::Key::ArrowLeft) {
            Some((-1, 0))
        } else if key(egui::Key::ArrowRight) {
            Some((1, 0))
        } else if key(egui::Key::ArrowUp) {
            Some((0, -1))
        } else if key(egui::Key::ArrowDown) {
            Some((0, 1))
        } else {
            None
        };
        Events {
            press,
            drag: pointer
                .primary_down()
                .then_some([delta.x * pixels_per_point, delta.y * pixels_per_point]),
            release: pointer.primary_released(),
            down: pointer.primary_down(),
            hover,
            step,
            escape: key(egui::Key::Escape),
            snap_modifier: input.modifiers.alt,
            reach_px: PICK_REACH_POINTS * pixels_per_point,
            plot_drag_pans,
            edit,
            plot_area_edit,
            select,
            press_pick: options.select,
            hover_pick: options.hover,
            zooming: false,
        }
    })
}

/// Applies `style` to the document and series of `target`.
/// `explicit` names the colour the host gave a series (by series id): a
/// theme's palette does not replace it.
pub(crate) fn apply_style(
    renderer: &mut Renderer,
    target: Target,
    style: &FiggyStyle,
    pixels_per_point: f32,
    explicit: &dyn Fn(&str) -> Option<egui::Color32>,
) -> Result<(), Error> {
    let mut config = target.config(renderer)?.clone();
    let mut series = target.series(renderer)?.to_vec();
    style.apply(&mut config, &mut series, pixels_per_point)?;
    for item in &mut series {
        if let Some(color) = explicit(&item.series_id) {
            *item = item.clone().color(crate::items::color(color));
        }
    }
    match target {
        Target::Chart(id) => renderer.chart_mut(id)?.set_state(config, series)?,
        Target::Monotonic(_) => {
            // The style's tick lengths and axis widths change the margins,
            // and so the plot's width: the x-to-pixel mapping, which only
            // the calls that take the sources move (M4). The styled
            // document keeps the current mapping here, and the `fit_layout`
            // that follows a restyle fits the margins with the sources.
            keep_mapping(target.config(renderer)?, &mut config);
            target.write_series(renderer, series)?;
            target.write_config(renderer, config)?;
        }
    }
    Ok(())
}

/// The export options of a widget drawn on `backdrop`: the document at
/// `scale`, cleared to the fill the widget sits on, so the PNG is what the
/// screen shows rather than a transparent cut-out.
pub(crate) fn export_options(scale: f32, backdrop: egui::Color32) -> renderer::ExportOptions {
    let mut options = renderer::ExportOptions::document(scale);
    let [r, g, b, a] = backdrop.to_srgba_unmultiplied();
    options.clear = renderer::Color::from_rgba8(r, g, b, a);
    options
}

/// Writes the visuals' ink into the chrome of a plot without a host style
/// (colours only: the margins and the x-to-pixel mapping stay).
pub(crate) fn write_ink(
    renderer: &mut Renderer,
    target: Target,
    ink: &crate::style::VisualsStyle,
) -> Result<(), Error> {
    let mut config = target.config(renderer)?.clone();
    ink.write_ink(&mut config);
    target.write_config(renderer, config)?;
    // The strokes series draw over the plot follow it (`document` writes
    // them into a rebuilt document; a mode switch rewrites them here).
    let current = target.series(renderer)?;
    let mut series = current.to_vec();
    ink.write_series_ink(&mut series);
    if series.as_slice() != current {
        target.write_series(renderer, series)?;
    }
    Ok(())
}

/// `styled` with the x-to-pixel mapping of `current`: its chart area, its
/// x axes' ranges and scales, and margins that leave the plot where it is.
pub(crate) fn keep_mapping(current: &Config, styled: &mut Config) {
    styled.chart_area = current.chart_area.clone();
    let (before, after) = (current.margins(), styled.margins());
    styled.left_y.out_margin -= after.left - before.left;
    styled.right_y.out_margin -= after.right - before.right;
    styled.top_x.out_margin -= after.top - before.top;
    styled.bottom_x.out_margin -= after.bottom - before.bottom;
    let keep_x = |from: &renderer::config::AxisOptions, to: &mut renderer::config::AxisOptions| {
        to.min = from.min;
        to.max = from.max;
        to.scale = from.scale.clone();
        to.inverted = from.inverted;
        to.breaks = from.breaks.clone();
        to.categories = from.categories.clone();
        to.category_window = from.category_window;
    };
    keep_x(&current.bottom_x, &mut styled.bottom_x);
    for (from, to) in current.overlays.iter().zip(styled.overlays.iter_mut()) {
        keep_x(&from.x_axis, &mut to.x_axis);
    }
}

/// The selected datum of `target`.
pub(crate) fn selected(renderer: &Renderer, target: Target) -> Result<Option<DataIndex>, Error> {
    Ok(target
        .config(renderer)?
        .picked_data
        .as_ref()
        .and_then(|picked| picked.refs.first())
        .map(DataIndex::from_ref))
}

/// The hover readout: the picked datum (with a monotonic sample's kept
/// `(x, y)`) and the pointer's data coordinates, with their axes' names.
pub(crate) fn tooltip_text(
    renderer: &Renderer,
    target: Target,
    hovered: Option<&DataIndex>,
    pointer: Option<([&str; 2], [f64; 2])>,
    values: Option<String>,
) -> Option<String> {
    let datum = hovered.map(|hovered| {
        let series_id = hovered.series_id();
        let name = target
            .series(renderer)
            .ok()
            .and_then(|series| series.iter().find(|s| s.series_id == series_id))
            .and_then(|series| series.label.as_ref())
            .map(|label| {
                label
                    .segments
                    .iter()
                    .map(|segment| segment.text)
                    .collect::<String>()
            })
            .unwrap_or_else(|| series_id.to_owned());
        let kept = match (target, hovered) {
            (Target::Monotonic(id), DataIndex::Point { index, .. }) => renderer
                .monotonic_chart_ref(id)
                .and_then(|chart| chart.kept_point(series_id, *index))
                .ok()
                .flatten(),
            _ => None,
        };
        match (hovered, kept) {
            (DataIndex::Point { index, .. }, Some((x, y))) => {
                format!("{name} #{index}\nx = {x:.6}\ny = {y:.6}")
            }
            // A plot item's values, from the host's sources this frame.
            (
                DataIndex::Point { index, .. }
                | DataIndex::Bin { index, .. }
                | DataIndex::ViolinHalf { index, .. },
                None,
            ) if values.is_some() => {
                format!("{name} #{index}\n{}", values.as_deref().unwrap_or_default())
            }
            (DataIndex::Cell { x, y, .. }, _) if values.is_some() => {
                format!(
                    "{name} [{x}, {y}]\n{}",
                    values.as_deref().unwrap_or_default()
                )
            }
            (
                DataIndex::Point { index, .. }
                | DataIndex::Bin { index, .. }
                | DataIndex::ViolinHalf { index, .. },
                None,
            )
            | (DataIndex::ValueLabel { index, .. }, _) => format!("{name} #{index}"),
            (DataIndex::Cell { x, y, .. }, _) => format!("{name} [{x}, {y}]"),
            (DataIndex::Range { first, last, .. }, _) => format!("{name} #{first}..={last}"),
            (DataIndex::ContourLevel { level, .. }, _) => format!("{name} level {level}"),
            _ => name,
        }
    });
    match (datum, pointer) {
        (Some(datum), _) => Some(datum),
        (None, Some(([first, second], [a, b]))) => {
            Some(format!("{first} = {a:.4}\n{second} = {b:.4}"))
        }
        (None, None) => None,
    }
}

/// The renderer's default document with its chrome (text sizes, tick
/// lengths, strokes, paddings) sized for a display of `pixels_per_point`:
/// the widget draws in physical pixels, so a plot without a host style
/// reads at the same size in points on every display.
pub(crate) fn default_config(pixels_per_point: f32) -> Config {
    let mut config = renderer::default::default_config();
    if pixels_per_point.is_finite() && pixels_per_point > 0.0 && pixels_per_point != 1.0 {
        let layout = config.layout_state.clone();
        config.scale_in_place(pixels_per_point);
        // Scaling marks a drawing at another scale as fixed; this is the
        // document itself, laid out as before.
        config.layout_state = layout;
    }
    config
}

/// The document's chrome from the builders, and the legend over the items
/// (hidden items dimmed), written into `config`.
pub(crate) fn write_chrome(
    config: &mut Config,
    options: &Options,
    entries: &[(renderer::SeriesConfig, bool)],
) {
    let text = |current: &renderer::text::RichText, text: &str| {
        renderer::text::RichText::plain(
            text,
            current.color,
            current.font_size,
            current.font.clone(),
        )
    };
    config.chart_title.visible = options.title.is_some();
    if let Some(title) = &options.title {
        config.chart_title.text = text(&config.chart_title.text, title);
    }
    config.bottom_x.title_option.visible = options.x_label.is_some();
    if let Some(label) = &options.x_label {
        config.bottom_x.title_option.text = text(&config.bottom_x.title_option.text, label);
    }
    config.left_y.title_option.visible = options.y_label.is_some();
    if let Some(label) = &options.y_label {
        config.left_y.title_option.text = text(&config.left_y.title_option.text, label);
    }
    config.grid.show_major_x = options.show_grid;
    config.grid.show_major_y = options.show_grid;
    config.legend.visible = options.legend.is_some() && !entries.is_empty();
    if let Some(legend) = options.legend {
        config.legend.corner = match legend.position {
            crate::Corner::LeftTop => renderer::legend::LegendCorner::TopLeft,
            crate::Corner::RightTop => renderer::legend::LegendCorner::TopRight,
            crate::Corner::LeftBottom => renderer::legend::LegendCorner::BottomLeft,
            crate::Corner::RightBottom => renderer::legend::LegendCorner::BottomRight,
        };
        let colormap = config.colorbar.as_ref().map(|bar| bar.colormap.clone());
        let mut content = config.legend.content.clone();
        content.segments.clear();
        for (series, hidden) in entries {
            // The entry holds the series' symbol and label (`series_legend_entry`).
            if !content.segments.is_empty() {
                content
                    .segments
                    .push(renderer::text::RichSegment::plain('\n'));
            }
            let start = content.segments.len();
            content
                .segments
                .extend(renderer::legend::series_legend_entry(
                    series,
                    colormap.as_ref(),
                ));
            if *hidden {
                let base = content.color;
                for segment in content.segments.iter_mut().skip(start) {
                    let mut ink = segment.color.unwrap_or(base);
                    ink.a *= 0.3;
                    segment.color = Some(ink);
                }
            }
        }
        config.legend.content = content;
    }
}

/// A fingerprint of `value`.
pub(crate) fn fingerprint(
    write: impl FnOnce(&mut std::collections::hash_map::DefaultHasher),
) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    write(&mut hasher);
    hasher.finish()
}

/// Hashes the parts of a frame every plot's document depends on.
pub(crate) fn hash_frame(frame: &Frame<'_>, hasher: &mut impl Hasher) {
    frame.options.hash_document(hasher);
    frame.hidden.hash(hasher);
    frame.pixels_per_point.to_bits().hash(hasher);
}

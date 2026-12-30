//! The map widget (#971 part 3, the renderer's `map` feature, #699): a map
//! chart drawn from tiles the host lends each frame (rule G1).

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use renderer::layout::{DragSnap, NudgeResult, SnapGuides};
use renderer::resize::ResizeHandle;
use renderer::{
    BoundedAnnotationFrame, Color, DecorationId, MapCamera, MapChartId, MapConfig, MapFeature,
    MapFrame, MapSource, Renderer,
};

use crate::annotations::{self, Arrows, Mark, Note, Text};
use crate::response::{DataIndex, PlotResponse};
use crate::{Error, ExportScale, FiggyContext};

/// A map chart: the tiles of one archive (a [`MapSource`] the host owns,
/// such as `figgy-geo`'s `PmTilesSource` or `PmTilesRanges`), drawn with
/// the layer styles of the renderer's [`MapConfig`].
///
/// The source is lent to [`show`](Self::show) every frame and never kept:
/// each tile in view is copied once, unchanged, into the renderer's GPU
/// tile arena. The styles, title, legend, scale bar and highlight are the
/// document's, set through [`MapUi::configure`]. The widget owns the
/// camera: a drag pans, the wheel or a pinch zooms about the pointer, a
/// double click returns to [`default_camera`](Self::default_camera).
/// [`FiggyContext::map_camera`] reads it and
/// [`FiggyContext::set_map_camera`] moves it.
///
/// ```no_run
/// # fn ui(ui: &mut egui::Ui, source: &dyn egui_figure::renderer::MapSource, revision: u64) {
/// use egui_figure::MapPlot;
/// use egui_figure::renderer::{Color, MapCamera, MapLayerStyle};
///
/// MapPlot::new("world")
///     .default_camera(MapCamera::new(127.0, 37.5, 4.0))
///     .show(ui, source, |map| {
///         map.configure(revision, |doc| {
///             doc.layers = vec![MapLayerStyle::new(0).with_fill(Color::from_rgb8(200, 210, 190))];
///         });
///     });
/// # }
/// ```
#[derive(Clone, Debug)]
pub struct MapPlot {
    id: crate::options::WidgetId,
    camera: MapCamera,
    width: Option<f32>,
    height: Option<f32>,
    show_tooltip: bool,
    hover: bool,
    select: bool,
    allow_drag: bool,
    allow_zoom: bool,
    allow_double_click_reset: bool,
    edit_decorations: bool,
    input: crate::InputPolicy,
    show_errors: bool,
}

impl MapPlot {
    /// A map with the id `id_source` (unique within the parent `Ui`'s id
    /// scope: in a loop, use `ui.push_id` or `.id`).
    pub fn new(id_source: impl Hash + std::fmt::Debug) -> Self {
        Self {
            id: crate::options::WidgetId::new(id_source),
            camera: MapCamera::new(0.0, 0.0, 0.0),
            width: None,
            height: None,
            show_tooltip: true,
            hover: true,
            select: true,
            allow_drag: true,
            allow_zoom: true,
            allow_double_click_reset: true,
            edit_decorations: false,
            input: crate::InputPolicy::default(),
            show_errors: true,
        }
    }

    /// Sets the widget's id, used as given ([`Plot::id`](crate::Plot::id)).
    pub fn id(mut self, id: egui::Id) -> Self {
        self.id = self.id.with(id);
        self
    }

    /// The camera of the first show and of a double click (default: the
    /// whole world, zoom 0).
    pub fn default_camera(mut self, camera: MapCamera) -> Self {
        self.camera = camera;
        self
    }

    /// The widget's width in points (default: the available width).
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// The widget's height in points (default: the available height).
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    /// Whether hovering a feature shows its layer and id (default on).
    pub fn show_tooltip(mut self, on: bool) -> Self {
        self.show_tooltip = on;
        self
    }

    /// Whether the pointer asks a hover pick (default on).
    pub fn hover(mut self, on: bool) -> Self {
        self.hover = on;
        self
    }

    /// Whether a click and the arrow keys select a feature (default on).
    pub fn select(mut self, on: bool) -> Self {
        self.select = on;
        self
    }

    /// Whether a drag pans the map (default on).
    pub fn allow_drag(mut self, on: bool) -> Self {
        self.allow_drag = on;
        self
    }

    /// Whether the wheel and a pinch zoom the map (default on).
    pub fn allow_zoom(mut self, on: bool) -> Self {
        self.allow_zoom = on;
        self
    }

    /// Whether a double click returns to the default camera (default on).
    pub fn allow_double_click_reset(mut self, on: bool) -> Self {
        self.allow_double_click_reset = on;
        self
    }

    /// Unlocks the typesetting: the title, legend and scale bar, the map's
    /// area, the labels and the annotations select and move with the
    /// pointer (default off). A press on the map away from its area's
    /// edges still pans.
    pub fn edit_decorations(mut self, on: bool) -> Self {
        self.edit_decorations = on;
        self
    }

    /// Which inputs the map consumes ([`Plot::input_policy`](crate::Plot::input_policy)).
    pub fn input_policy(mut self, policy: crate::InputPolicy) -> Self {
        self.input = policy;
        self
    }

    /// Whether an error is painted in the widget's rectangle (default on).
    pub fn show_errors(mut self, on: bool) -> Self {
        self.show_errors = on;
        self
    }

    /// Shows the map with the tiles `source` lends this frame and the
    /// document and annotations `build` gives.
    pub fn show<'a, R>(
        self,
        ui: &mut egui::Ui,
        source: &dyn MapSource,
        build: impl FnOnce(&mut MapUi<'a>) -> R,
    ) -> PlotResponse<R> {
        let mut map = MapUi {
            marks: Vec::new(),
            edit: None,
        };
        let inner = build(&mut map);
        show(ui, &self, source, &mut map, inner)
    }

    /// The map `id` as a PNG at `scale`, at its size in points, with the
    /// tiles `source` lends to the export only. `None` when `id` names no
    /// map.
    pub fn export_png(
        ctx: &egui::Context,
        id: egui::Id,
        scale: ExportScale,
        source: &dyn MapSource,
    ) -> Option<Result<Vec<u8>, Error>> {
        let figgy = FiggyContext::get(ctx)?;
        let result = figgy.with_state(|state| {
            let slot = state.maps.get(&id)?;
            let factor = match scale {
                ExportScale::X1 => 1.0,
                _ => 2.0,
            };
            let options = crate::shell::export_options(factor, slot.backdrop);
            let mut export = || -> Result<Vec<u8>, Error> {
                let mut chart = state.renderer.map_chart(slot.chart)?;
                Ok(chart.export_png_blocking(source, slot.logical, options)?)
            };
            Some(export())
        });
        match result {
            Ok(found) => found,
            Err(error) => Some(Err(error)),
        }
    }
}

/// The document edit and annotations of one frame of a [`MapPlot`].
pub struct MapUi<'a> {
    marks: Vec<Mark<'a>>,
    /// The host's edit of the document (`configure`).
    edit: Option<crate::options::Edit<'a, MapConfig>>,
}

crate::options::ui_configure!(MapUi, MapConfig, "map document");

impl<'a> MapUi<'a> {
    /// Adds text at `[longitude, latitude]` in degrees.
    pub fn text(&mut self, text: Text) {
        self.marks.push(Mark::Text(text));
    }

    /// Adds a boxed note at `[longitude, latitude]`.
    pub fn note(&mut self, note: Note) {
        self.marks.push(Mark::Note(note));
    }

    /// Adds arrows between `[longitude, latitude]` points.
    pub fn arrows(&mut self, arrows: Arrows<'a>) {
        self.marks.push(Mark::Arrows(arrows));
    }

    fn marks_hash(&self) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.marks.len().hash(&mut hasher);
        for mark in &self.marks {
            mark.hash(&mut hasher);
        }
        hasher.finish()
    }
}

/// What a press on the map started.
#[derive(Clone, Copy, Debug)]
enum Gesture {
    Idle,
    /// The camera follows the pointer.
    Pan,
    /// A decoration (the title, legend, scale bar or the map's area), or
    /// one of its resize handles.
    Decoration {
        id: renderer::HitId,
        handle: Option<ResizeHandle>,
    },
    /// An annotation.
    Annotation {
        index: usize,
    },
    /// A feature's label.
    Label(MapFeature),
}

/// One map's entry in the figgy context.
pub(crate) struct MapSlot {
    chart: MapChartId,
    /// The fill the map is drawn on, for its export.
    backdrop: egui::Color32,
    spec: Option<u64>,
    marks: Option<u64>,
    frame: Option<Arc<MapFrame>>,
    annotations: Option<Arc<BoundedAnnotationFrame>>,
    gesture: Gesture,
    snap: DragSnap,
    guides: SnapGuides,
    selected_annotation: Option<usize>,
    /// The logical size the map was last drawn at, which an export takes.
    logical: (u32, u32),
    /// The picks the map asked the renderer for (hover and click).
    pub(crate) picks: u64,
    /// The viewport and frame the map was last shown in.
    pub(crate) shown: crate::context::ShownAt,
    /// The last hover pick: where, on which frame, and what it found.
    last_hover: Option<(([u32; 2], usize), Option<MapFeature>)>,
}

impl MapSlot {
    /// Removes the chart from the renderer; its tiles leave the arena as
    /// the arena needs the space.
    pub(crate) fn release(self, renderer: &mut Renderer) -> Result<(), Error> {
        renderer.map_chart(self.chart)?.remove()?;
        Ok(())
    }

    /// The camera the map shows.
    pub(crate) fn camera(&self, renderer: &mut Renderer) -> Result<MapCamera, Error> {
        Ok(renderer.map_chart(self.chart)?.config()?.camera)
    }

    /// Moves the camera to `camera`.
    pub(crate) fn set_camera(
        &self,
        renderer: &mut Renderer,
        camera: MapCamera,
    ) -> Result<(), Error> {
        renderer
            .map_chart(self.chart)?
            .edit_config(|config| config.camera = camera)?;
        Ok(())
    }

    /// The tiles the last frame asked the source for and did not get.
    pub(crate) fn pending(&self) -> &[renderer::TileId] {
        self.frame
            .as_ref()
            .map_or(&[], |frame| frame.pending_tile_ids())
    }
}

/// One map's paint callback for one frame.
struct MapPaint {
    key: egui::Id,
}

impl egui_wgpu::CallbackTrait for MapPaint {
    fn paint(
        &self,
        info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &egui_wgpu::CallbackResources,
    ) {
        let Some(slot) = callback_resources
            .get::<crate::context::FiggyState>()
            .and_then(|state| state.maps.get(&self.key))
        else {
            return;
        };
        let Some(frame) = &slot.frame else {
            return;
        };
        // The frame at its own size, at the widget's corner in physical
        // pixels, cut by the target and egui's clip (rule 11), as a pie's.
        let left = (info.viewport.min.x * info.pixels_per_point).round() as i32;
        let top = (info.viewport.min.y * info.pixels_per_point).round() as i32;
        let (area, target) = crate::paint::paint_target(&info).place([left, top], frame.size());
        if frame.draw_to(render_pass, target, area).is_err() {
            return;
        }
        if let Some(annotations) = &slot.annotations
            && annotations.draws_overlay()
        {
            let _same_area = annotations.draw_overlay_to(render_pass, target, area);
        }
    }
}

/// The input of one frame, read before the figgy state is taken.
struct Input {
    /// The pointer over the map, in map-local points.
    hover: Option<[f32; 2]>,
    press: Option<[f32; 2]>,
    drag: Option<[f32; 2]>,
    release: bool,
    click: Option<[f32; 2]>,
    reset: bool,
    /// A zoom about a map-local point: the factor and the point.
    zoom: Option<(f64, [f32; 2])>,
    /// Arrow keys: features (x) and layers (y).
    step: Option<[i32; 2]>,
    escape: bool,
}

fn input(
    ui: &mut egui::Ui,
    response: &egui::Response,
    rect: egui::Rect,
    map: &MapPlot,
) -> (Input, crate::Consumed) {
    let policy = map.input;
    let local = |pos: egui::Pos2| [pos.x - rect.min.x, pos.y - rect.min.y];
    let hover = response.hover_pos().filter(|_| map.hover).map(local);
    let press = response
        .drag_started_by(egui::PointerButton::Primary)
        .then(|| ui.input(|input| input.pointer.press_origin()))
        .flatten()
        .map(local);
    let delta = response.drag_delta();
    let drag = (response.dragged_by(egui::PointerButton::Primary) && delta != egui::Vec2::ZERO)
        .then_some([delta.x, delta.y]);
    let release = response.drag_stopped() || !ui.input(|input| input.pointer.primary_down());
    let click = response
        .clicked()
        .then(|| response.interact_pointer_pos())
        .flatten()
        .filter(|_| policy.click.acts())
        .map(local);
    let reset =
        map.allow_double_click_reset && policy.double_click.acts() && response.double_clicked();
    let mut consumed = crate::Consumed {
        click: click.is_some(),
        primary_drag: drag.is_some(),
        double_click: reset,
        ..crate::Consumed::default()
    };
    // The wheel zooms a map, as in every map viewer: a scroll of 200 points
    // is one level; a pinch or Ctrl + scroll zooms by egui's factor.
    let zoom = response
        .hover_pos()
        .filter(|_| map.allow_zoom && (policy.zoom.acts() || policy.scroll.acts()))
        .and_then(|pos| {
            let (scroll, pinch) =
                ui.input(|input| (input.smooth_scroll_delta.y, input.zoom_delta()));
            let factor = if pinch != 1.0 && policy.zoom.acts() {
                f64::from(pinch)
            } else if scroll != 0.0 && policy.scroll.acts() {
                (f64::from(scroll) / 200.0).exp2()
            } else {
                return None;
            };
            Some((factor, local(pos)))
        });
    if zoom.is_some() {
        consumed.zoom = true;
        consumed.scroll = [false, true];
        ui.input_mut(|input| input.smooth_scroll_delta = egui::Vec2::ZERO);
    }
    let focused = response.has_focus() && policy.keys.acts() && map.select;
    let (step, escape) = ui.input(|input| {
        let pressed = |key| focused && input.key_pressed(key);
        let step = if pressed(egui::Key::ArrowRight) {
            Some([1, 0])
        } else if pressed(egui::Key::ArrowLeft) {
            Some([-1, 0])
        } else if pressed(egui::Key::ArrowDown) {
            Some([0, 1])
        } else if pressed(egui::Key::ArrowUp) {
            Some([0, -1])
        } else {
            None
        };
        (step, pressed(egui::Key::Escape))
    });
    let selecting = ui
        .ctx()
        .data(|data| {
            data.get_temp::<Option<DataIndex>>(response.id.with("egui_figure::map_selected"))
        })
        .flatten()
        .is_some()
        || map.edit_decorations;
    let take = match policy.keys {
        crate::Propagation::AlwaysConsume => true,
        crate::Propagation::ConsumeWhenUsed => selecting,
        crate::Propagation::PassThrough => false,
    };
    if focused && take {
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
    let input = Input {
        hover,
        press,
        drag,
        release,
        click,
        reset,
        zoom,
        step,
        escape,
    };
    (input, consumed)
}

/// What the locked part of `show` reports.
#[derive(Default)]
struct Shown {
    error: Option<Error>,
    hovered: Option<DataIndex>,
    selected: Option<DataIndex>,
    selected_annotation: Option<String>,
    tooltip: Option<String>,
    /// The pointer's longitude and latitude.
    pointer: Option<[f64; 2]>,
    drawn: bool,
    /// The map's area, in map-local points.
    plot_area: Option<egui::Rect>,
    view_changed: bool,
    repaint: bool,
    pending: bool,
}

fn index(feature: MapFeature) -> DataIndex {
    DataIndex::MapFeature {
        layer: feature.layer,
        feature: feature.feature,
    }
}

fn show<R>(
    ui: &mut egui::Ui,
    map: &MapPlot,
    source: &dyn MapSource,
    items: &mut MapUi<'_>,
    inner: R,
) -> PlotResponse<R> {
    let id = map.id.resolve(ui);
    let ppp = ui.ctx().pixels_per_point();
    let available = ui.available_size();
    let size = egui::vec2(
        map.width.unwrap_or(available.x).max(1.0),
        map.height.unwrap_or(available.y).max(1.0),
    );
    let policy = map.input;
    let drag = (map.allow_drag || map.edit_decorations) && policy.primary_drag.acts();
    let click = policy.click.acts() || policy.keys.acts() || policy.double_click.acts();
    let sense = match (click, drag) {
        (true, true) => egui::Sense::click_and_drag(),
        (true, false) => egui::Sense::click(),
        (false, true) => egui::Sense::drag(),
        (false, false) => egui::Sense::hover(),
    };
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let mut response = ui.interact(rect, id, sense);
    if !(sense.interactive() || sense.is_focusable()) {
        ui.ctx().check_for_id_clash(id, rect, "egui_figure map");
    }
    if response.clicked() || response.drag_started() {
        response.request_focus();
    }
    if response.has_focus() && policy.keys.acts() && map.select {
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
    let respond = |response, shown: Shown, interaction, inner| PlotResponse {
        inner,
        response,
        id,
        plot_rect: shown
            .plot_area
            .map(|area| area.translate(rect.min.to_vec2())),
        bounds: None,
        pointer: shown.pointer,
        hovered_data: shown.hovered,
        selected_data: shown.selected,
        selected_annotation: shown.selected_annotation,
        following: None,
        selected_in_view: None,
        primary_drag: crate::DragAction::None,
        interaction,
        reloaded: false,
        error: shown.error,
    };
    let Some(figgy) = FiggyContext::get(ui.ctx()) else {
        if map.show_errors {
            crate::shell::paint_error(ui, rect, &Error::NotInstalled);
        }
        let shown = Shown {
            error: Some(Error::NotInstalled),
            ..Shown::default()
        };
        return respond(response, shown, crate::Interaction::default(), inner);
    };
    let (input, consumed) = input(ui, &response, rect, map);
    let logical = (rect.width().floor() as u32, rect.height().floor() as u32);
    let shown_at = crate::context::ShownAt::now(ui.ctx());
    let backdrop = ui.visuals().panel_fill;
    let ink = Ink {
        text: ui.visuals().text_color(),
        fill: ui.visuals().extreme_bg_color,
        border: ui.visuals().widgets.noninteractive.bg_stroke.color,
    };
    let shown = figgy.with_state(|state| {
        let mut shown = Shown::default();
        if let Err(error) = update(
            state, id, shown_at, map, source, items, &input, logical, ppp, backdrop, ink,
            &mut shown,
        ) {
            shown.error = Some(error);
        }
        shown
    });
    let shown = shown.unwrap_or_else(|error| Shown {
        error: Some(error),
        ..Shown::default()
    });
    let last = id.with("egui_figure::map_selected");
    let before: Option<Option<DataIndex>> = ui.ctx().data(|data| data.get_temp(last));
    let picked = before.is_some_and(|before| before != shown.selected);
    ui.ctx()
        .data_mut(|data| data.insert_temp(last, shown.selected.clone()));
    let interaction = crate::Interaction {
        picked,
        view_changed: shown.view_changed,
        consumed,
        ..crate::Interaction::default()
    };
    if shown.repaint {
        ui.ctx().request_repaint();
    } else if shown.pending {
        // Tiles the source did not have yet: look again shortly, as the
        // host fetches them.
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(50));
    }
    if shown.drawn {
        ui.painter().add(egui_wgpu::Callback::new_paint_callback(
            rect,
            MapPaint { key: id },
        ));
    }
    if map.show_errors
        && let Some(error) = &shown.error
    {
        crate::shell::paint_error(ui, rect, error);
    }
    if let Some(text) = &shown.tooltip
        && response.hovered()
    {
        response = response.on_hover_text_at_pointer(text);
    }
    respond(response, shown, interaction, inner)
}

/// The title colour of `MapConfig::with_title`.
const DEFAULT_TITLE: Color = Color::new(0.1, 0.1, 0.1, 1.0);

/// The map's background: the `Ui`'s panel fill, until the host's edit
/// sets its own.
fn background(backdrop: egui::Color32) -> Color {
    crate::items::color(backdrop)
}

/// The colours of the host's annotations: the `Ui`'s text on its field
/// fill, as a plot's chrome follows egui's visuals.
#[derive(Clone, Copy, Hash)]
struct Ink {
    text: egui::Color32,
    fill: egui::Color32,
    border: egui::Color32,
}

/// The locked part of `show`: the document, the input and the frame the
/// paint callback draws.
#[allow(clippy::too_many_arguments)]
fn update(
    state: &mut crate::context::FiggyState,
    id: egui::Id,
    shown_at: crate::context::ShownAt,
    map: &MapPlot,
    source: &dyn MapSource,
    items: &mut MapUi<'_>,
    input: &Input,
    logical: (u32, u32),
    ppp: f32,
    backdrop: egui::Color32,
    ink: Ink,
    shown: &mut Shown,
) -> Result<(), Error> {
    let shown_at = state.note_shown(shown_at);
    let renderer = &mut state.renderer;
    let edit = items.edit.take();
    let items = &*items;
    let spec = {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        edit.as_ref().map(|edit| edit.revision).hash(&mut hasher);
        backdrop.hash(&mut hasher);
        ink.hash(&mut hasher);
        hasher.finish()
    };
    let mut wrote = false;
    let slot = match state.maps.entry(id) {
        std::collections::hash_map::Entry::Occupied(entry) => {
            if entry.get().shown.same_pass(&shown_at) {
                return Err(Error::DuplicateId { id });
            }
            entry.into_mut()
        }
        std::collections::hash_map::Entry::Vacant(entry) => {
            let config = MapConfig::new(map.camera, background(backdrop));
            let chart = renderer.register_map_chart(config)?;
            wrote = true;
            entry.insert(MapSlot {
                chart,
                backdrop,
                spec: None,
                marks: None,
                frame: None,
                annotations: None,
                gesture: Gesture::Idle,
                snap: DragSnap::off(),
                guides: SnapGuides::NONE,
                selected_annotation: None,
                logical,
                picks: 0,
                shown: shown_at,
                last_hover: None,
            })
        }
    };
    slot.shown = shown_at;
    slot.backdrop = backdrop;
    let marks = items.marks_hash();
    let restyled = slot.spec != Some(spec);
    let remarked = slot.marks != Some(marks);
    if restyled || remarked || wrote {
        let mut chart = renderer.map_chart(slot.chart)?;
        let mut config = chart.config()?.clone();
        let camera = config.camera;
        config.background = background(backdrop);
        // The annotations at longitude and latitude, in the map's label
        // ink; unchanged marks keep where the user dragged them.
        let mark_ink = annotations::Ink {
            color: crate::items::color(ink.text),
            font_size: 12.0,
            font: "sans-serif",
            fill: crate::items::color(ink.fill),
            border: crate::items::color(ink.border),
            pixels_per_point: 1.0,
            ratio: false,
        };
        let mut written = annotations::layer_items(&items.marks, &mark_ink);
        if !remarked {
            annotations::keep_places(&config.annotations.items, &mut written);
        } else {
            slot.selected_annotation = None;
        }
        config.annotations.visible = true;
        config.annotations.items = written;
        // The host's edit, after the widget's writes. The camera stays the
        // widget's (the user's navigation and `set_map_camera` own it).
        if let Some(edit) = edit {
            edit.apply(&mut config);
        }
        config.camera = camera;
        // Text the map draws on the widget's own fill, the title and the
        // scale bar, takes the `Ui`'s text colour while it keeps the
        // model's default (readable on a dark panel too); a colour the
        // host set stays. The legend has its own box.
        let text = crate::items::color(ink.text);
        if let Some(title) = &mut config.chart_title
            && title.text.color == DEFAULT_TITLE
        {
            title.text.color = text;
        }
        if let Some(bar) = &mut config.scale_bar
            && bar.color == renderer::MapScaleBar::new().color
        {
            bar.color = text;
        }
        if let Err(error) = chart.set_config(config) {
            slot.spec = None;
            return Err(error.into());
        }
        slot.spec = Some(spec);
        slot.marks = Some(marks);
    }
    slot.logical = logical;

    // The input, on the last frame's layout.
    if let Some(frame) = slot.frame.clone() {
        pointer(renderer, slot, &frame, source, input, map, shown)?;
    }

    // The frame the paint callback draws.
    let guides = slot.guides;
    let mut chart = renderer.map_chart(slot.chart)?;
    let frame = match chart.prepare_with_guides(source, logical, ppp, guides) {
        Ok(frame) => frame,
        Err(error) => {
            slot.frame = None;
            slot.annotations = None;
            slot.gesture = Gesture::Idle;
            return Err(error.into());
        }
    };
    let annotations = if items.marks.is_empty() {
        None
    } else {
        Some(chart.prepare_annotations_with_guides(&frame, guides)?)
    };
    let config = chart.config()?;
    let space = frame.annotation_space();
    let area = space.plot;
    shown.plot_area = Some(egui::Rect::from_min_size(
        egui::pos2(area.x, area.y),
        egui::vec2(area.width, area.height),
    ));
    shown.pointer = input
        .hover
        .and_then(|at| lon_lat_at(&config.camera, area, at));
    shown.selected = config.selected.map(index);
    shown.selected_annotation = slot
        .selected_annotation
        .and_then(|i| config.annotations.items.get(i))
        .map(|item| item.id.clone());
    shown.pending = frame.pending_tiles() > 0;
    slot.frame = Some(frame);
    slot.annotations = annotations;
    shown.drawn = true;
    Ok(())
}

/// The longitude and latitude under map-local point `at` of the map's
/// area `area`, `None` outside it.
fn lon_lat_at(camera: &MapCamera, area: renderer::layout::RectF, at: [f32; 2]) -> Option<[f64; 2]> {
    let inside = at[0] >= area.x
        && at[0] <= area.x + area.width
        && at[1] >= area.y
        && at[1] <= area.y + area.height;
    if !inside {
        return None;
    }
    // The camera centred on the point: the map moved the other way.
    let offset = [
        f64::from(at[0] - (area.x + area.width / 2.0)),
        f64::from(at[1] - (area.y + area.height / 2.0)),
    ];
    let there = camera.panned(-offset[0], -offset[1]);
    Some([there.lon, there.lat])
}

/// Whether map-local `at` lies inside `area` within the resize handles'
/// size of one of its edges: where a press takes the map's area instead
/// of panning (the web page's rule).
fn on_edge_band(area: renderer::layout::RectF, at: [f32; 2]) -> bool {
    let band = renderer::resize::HANDLE_SIZE;
    let (x0, y0) = (area.x, area.y);
    let (x1, y1) = (area.x + area.width, area.y + area.height);
    let inside = at[0] >= x0 && at[0] <= x1 && at[1] >= y0 && at[1] <= y1;
    inside && (at[0] - x0 < band || x1 - at[0] < band || at[1] - y0 < band || y1 - at[1] < band)
}

/// The pointer's work on the last frame: the gesture in progress, a click,
/// the wheel, the arrow keys and the hover pick.
fn pointer(
    renderer: &mut Renderer,
    slot: &mut MapSlot,
    frame: &Arc<MapFrame>,
    source: &dyn MapSource,
    input: &Input,
    map: &MapPlot,
    shown: &mut Shown,
) -> Result<(), Error> {
    let edit = map.edit_decorations;
    let mut chart = renderer.map_chart(slot.chart)?;
    let current = chart.config()?.clone();
    if !edit {
        slot.selected_annotation = None;
        if current.decorations.selected.is_some() {
            chart.edit_config(|config| config.decorations.selected = None)?;
        }
    }
    let area = frame.annotation_space().plot;
    let annotation_at = |at: [f32; 2]| {
        if !edit {
            return None;
        }
        let hits = slot.annotations.as_ref()?.annotations();
        let id = hits.hit_test(at)?;
        hits.element(id).map(|element| element.index)
    };
    // A decoration under `at`: the map's own area only on its edge band.
    let decoration_at = |at: [f32; 2]| {
        let id = frame.decoration_at(&current, at)?;
        match frame.decoration_id(id) {
            Some(DecorationId::DataArea) if !on_edge_band(area, at) => None,
            _ => Some(id),
        }
    };
    let pick = |picks: &mut u64, at: [f32; 2]| {
        *picks += 1;
        frame
            .pick(at)
            .ok()
            .and_then(|ticket| ticket.resolve_blocking().ok().flatten())
    };
    if let Some(at) = input.press {
        slot.snap = DragSnap::new(1.0);
        slot.gesture = Gesture::Idle;
        if edit {
            if let Some(index) = annotation_at(at) {
                slot.selected_annotation = Some(index);
                slot.gesture = Gesture::Annotation { index };
            } else if let Some(id) = current
                .decorations
                .selected
                .as_ref()
                .and_then(|selected| frame.decoration(selected))
                && let Some(handle) = frame.decoration_resize_handle(&current, id, at)
            {
                slot.gesture = Gesture::Decoration {
                    id,
                    handle: Some(handle),
                };
            } else if let Some(id) = decoration_at(at) {
                slot.selected_annotation = None;
                let decoration = frame.decoration_id(id);
                chart.edit_config(|config| config.decorations.selected = decoration)?;
                slot.gesture = Gesture::Decoration { id, handle: None };
            } else if let Some(picked) = pick(&mut slot.picks, at).filter(|picked| picked.label) {
                slot.gesture = Gesture::Label(picked.feature);
            }
        }
        if matches!(slot.gesture, Gesture::Idle) && map.allow_drag {
            slot.gesture = Gesture::Pan;
        }
    }
    if let Some([dx, dy]) = input.drag {
        match slot.gesture {
            Gesture::Idle => {}
            Gesture::Pan => {
                chart.edit_config(|config| {
                    config.camera = config.camera.panned(f64::from(dx), f64::from(dy));
                })?;
                shown.view_changed = true;
            }
            Gesture::Decoration { id, handle } => {
                let snap = &mut slot.snap;
                let moved = chart.edit_config(|config| {
                    let before = config.decorations.clone();
                    let moved = match handle {
                        Some(handle) => frame.resize_decoration(config, id, handle, dx, dy),
                        None => frame.drag_decoration_snapped(config, id, dx, dy, snap),
                    };
                    if moved != Some(NudgeResult::Moved) {
                        config.decorations = before;
                    }
                    moved
                })?;
                if moved == Some(NudgeResult::Moved) {
                    slot.guides = slot.snap.guides();
                }
            }
            Gesture::Annotation { index } => {
                if let Some(bounded) = slot.annotations.clone() {
                    let hits = bounded.annotations();
                    if let Some(id) = hits.find(index) {
                        let snap = &mut slot.snap;
                        chart.edit_config(|config| {
                            hits.drag_snapped(&mut config.annotations, id, dx, dy, snap)
                        })?;
                        slot.guides = slot.snap.guides();
                    }
                }
            }
            Gesture::Label(feature) => {
                chart.edit_config(|config| frame.drag_label(config, feature, dx, dy))?;
            }
        }
    }
    if input.release {
        slot.gesture = Gesture::Idle;
        slot.guides = SnapGuides::NONE;
    }
    if let Some((factor, at)) = input.zoom {
        let offset = [
            f64::from(at[0] - (area.x + area.width / 2.0)),
            f64::from(at[1] - (area.y + area.height / 2.0)),
        ];
        chart.edit_config(|config| config.camera = config.camera.zoomed_at(offset, factor))?;
        shown.view_changed = true;
    }
    if input.reset {
        chart.edit_config(|config| config.camera = map.camera)?;
        shown.view_changed = true;
    }
    // A click selects what is under it: an annotation, a decoration, or a
    // feature; empty map clears the selections.
    if let Some(at) = input.click {
        if let Some(index) = annotation_at(at) {
            slot.selected_annotation = Some(index);
            chart.edit_config(|config| config.decorations.selected = None)?;
        } else {
            slot.selected_annotation = None;
            let decoration = decoration_at(at)
                .filter(|_| edit)
                .and_then(|id| frame.decoration_id(id))
                .filter(|id| *id != DecorationId::DataArea);
            let feature = if map.select && decoration.is_none() {
                pick(&mut slot.picks, at).map(|picked| picked.feature)
            } else {
                None
            };
            chart.edit_config(|config| {
                if decoration.is_some() {
                    config.decorations.selected = decoration;
                } else if map.select {
                    config.selected = feature;
                    config.decorations.selected = None;
                }
            })?;
        }
    }
    if let Some([dx, dy]) = input.step {
        chart.step_selection(source, dx, dy)?;
    }
    if input.escape {
        slot.selected_annotation = None;
        chart.edit_config(|config| {
            config.selected = None;
            config.decorations.selected = None;
        })?;
    }
    // The hover: a pick where no decoration or annotation is under the
    // pointer. A still pointer over the same frame keeps what it found.
    let hovered = match input.hover {
        Some(at) if matches!(slot.gesture, Gesture::Idle) => {
            let over = annotation_at(at).is_some()
                || (edit
                    && decoration_at(at)
                        .is_some_and(|id| frame.decoration_id(id) != Some(DecorationId::DataArea)));
            let key = (at.map(f32::to_bits), Arc::as_ptr(frame) as usize);
            if over {
                None
            } else if let Some((last, found)) = slot.last_hover
                && last == key
            {
                found
            } else {
                let found = pick(&mut slot.picks, at).map(|picked| picked.feature);
                slot.last_hover = Some((key, found));
                found
            }
        }
        _ => None,
    };
    shown.hovered = hovered.map(index);
    shown.tooltip = hovered
        .filter(|_| map.show_tooltip)
        .map(|feature| format!("layer {}\nfeature {}", feature.layer, feature.feature));
    Ok(())
}

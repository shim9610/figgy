//! [`PieChart`]: pie, donut and sunburst charts on figgy's radial chart.
//!
//! The radial chart takes no columns: the slices are its document (it is
//! DataLess), so a pie keeps the host's slices as configuration and the
//! renderer's own limits apply (`MAX_RADIAL_SLICES` per ring,
//! `MAX_SUNBURST_DEPTH` rings). The widget adds none.
//!
//! The radial frame draws over a whole render target, so the pie draws
//! into an offscreen texture of its own, registered with egui-wgpu and
//! shown as an image: the pattern of `examples/egui/radial_editor.rs`.

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use renderer::layout::{DragSnap, NudgeResult, SnapGuides};
use renderer::resize::ResizeHandle;
use renderer::theme::RadialTheme;
use renderer::{
    BoundedAnnotationFrame, Color, DecorationId, ExportOptions, RadialChart, RadialChartId,
    RadialFrame, RadialKind, RadialLabels, RadialSlice, RadialTarget, Renderer,
};

use crate::annotations::{self, Arrows, Mark, Note, Text};
use crate::items::color;
use crate::response::{DataIndex, PlotResponse};
use crate::{Error, ExportScale, FiggyContext, FiggyStyle};

/// The label format of a [`PieChart`]'s slices.
pub use renderer::RadialLabelFormat as PieLabelFormat;

/// Where a [`PieChart`]'s slice labels go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PieLabels {
    /// No labels.
    None,
    /// Inside each slice.
    Inside,
    /// Outside, with leader lines (default).
    #[default]
    Outside,
}

impl PieLabels {
    fn figgy(self) -> RadialLabels {
        match self {
            Self::None => RadialLabels::None,
            Self::Inside => RadialLabels::Inside,
            Self::Outside => RadialLabels::Outside,
        }
    }
}

/// One slice of a [`PieChart`]: a name and the host's value; children make
/// the chart a sunburst, their values summing to at most the parent's.
#[derive(Clone, Debug, PartialEq)]
pub struct Slice {
    label: String,
    value: f64,
    color: Option<egui::Color32>,
    explode: f32,
    children: Vec<Slice>,
}

impl Slice {
    /// A slice named `label`, `value` wide.
    pub fn new(label: impl Into<String>, value: f64) -> Self {
        Self {
            label: label.into(),
            value,
            color: None,
            explode: 0.0,
            children: Vec::new(),
        }
    }

    /// The slice's colour (default: the style's palette; a child takes its
    /// parent's, tinted).
    pub fn color(mut self, color: impl Into<egui::Color32>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// Pulls the slice out from the centre, as a share of the radius
    /// (`0..0.35`).
    pub fn explode(mut self, share: f32) -> Self {
        self.explode = share;
        self
    }

    /// The slice's children, on the next ring out.
    pub fn children(mut self, children: impl IntoIterator<Item = Slice>) -> Self {
        self.children = children.into_iter().collect();
        self
    }

    fn hash(&self, hasher: &mut impl Hasher) {
        self.label.hash(hasher);
        self.value.to_bits().hash(hasher);
        self.color.hash(hasher);
        self.explode.to_bits().hash(hasher);
        self.children.len().hash(hasher);
        for child in &self.children {
            child.hash(hasher);
        }
    }

    /// The radial slice, in `fallback` until a theme or the host colours it.
    fn figgy(&self, fallback: Color) -> RadialSlice {
        let mut slice = RadialSlice::new(
            self.label.clone(),
            self.value,
            self.color.map_or(fallback, color),
        );
        slice.explode = self.explode;
        slice.children = self
            .children
            .iter()
            .map(|child| child.figgy(slice.color))
            .collect();
        slice
    }

    /// Writes the host's explicit colours over a theme's.
    fn keep_colors(&self, slice: &mut RadialSlice) {
        if let Some(own) = self.color {
            slice.color = color(own);
        }
        for (child, written) in self.children.iter().zip(slice.children.iter_mut()) {
            child.keep_colors(written);
        }
    }
}

/// A pie, donut or sunburst chart of the host's slices, drawn by figgy's
/// radial chart.
///
/// ```no_run
/// # fn ui(ui: &mut egui::Ui) {
/// use egui_figure::{PieChart, Slice};
///
/// let response = PieChart::new("share").donut(0.5).show(ui, |pie| {
///     pie.slice(Slice::new("A", 42.0));
///     pie.slice(Slice::new("B", 30.0).children([Slice::new("B1", 18.0), Slice::new("B2", 12.0)]));
/// });
/// if let Some(hovered) = &response.hovered {
///     ui.label(format!("{hovered:?}"));
/// }
/// # }
/// ```
///
/// A hover lifts the slice under the pointer and reports it
/// ([`DataIndex::Slice`]); a click selects it, highlighted by the renderer;
/// the arrow keys step the selection ring by ring and Escape clears it. The
/// title, the pie (moved, or resized by its handles) and each slice label
/// drag, with snap guides, and annotations (positions as fractions of the
/// chart) select and drag.
#[derive(Clone, Debug)]
pub struct PieChart {
    id: egui::Id,
    title: Option<String>,
    kind: RadialKind,
    start: f32,
    labels: PieLabels,
    format: PieLabelFormat,
    decimals: usize,
    suffix: String,
    width: Option<f32>,
    height: Option<f32>,
    style: Option<FiggyStyle>,
    show_tooltip: bool,
}

impl PieChart {
    /// A pie chart with the id `id_salt` (unique among the app's plots).
    pub fn new(id_salt: impl Hash + std::fmt::Debug) -> Self {
        Self {
            id: egui::Id::unique(id_salt),
            title: None,
            kind: RadialKind::Pie,
            start: -90.0,
            labels: PieLabels::Outside,
            format: PieLabelFormat::NamePercent,
            decimals: 1,
            suffix: String::new(),
            width: None,
            height: None,
            style: None,
            show_tooltip: true,
        }
    }

    /// The chart's id, for [`export_png`](crate::export_png) and
    /// [`FiggyContext::forget`].
    pub fn id(&self) -> egui::Id {
        self.id
    }

    /// A title above the chart.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// A donut with a hole of `inner_radius` (a share of the radius,
    /// `0.1..=0.85`).
    pub fn donut(mut self, inner_radius: f32) -> Self {
        self.kind = RadialKind::Donut { inner_radius };
        self
    }

    /// Where the first slice starts, in degrees clockwise from the right
    /// (default -90: the top).
    pub fn start_angle(mut self, degrees: f32) -> Self {
        self.start = degrees;
        self
    }

    /// Where the labels go.
    pub fn labels(mut self, labels: PieLabels) -> Self {
        self.labels = labels;
        self
    }

    /// What a label says (default: the name and the percentage).
    pub fn label_format(mut self, format: PieLabelFormat) -> Self {
        self.format = format;
        self
    }

    /// The decimals of a written value or percentage (default 1).
    pub fn decimals(mut self, decimals: usize) -> Self {
        self.decimals = decimals;
        self
    }

    /// Text after a written value, such as a unit.
    pub fn value_suffix(mut self, suffix: impl Into<String>) -> Self {
        self.suffix = suffix.into();
        self
    }

    /// The width in points (default: the available width).
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// The height in points (default: the available height).
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    /// The style: egui's visuals or a figgy theme family (default: the
    /// `Ui`'s visuals).
    pub fn style(mut self, style: FiggyStyle) -> Self {
        self.style = Some(style);
        self
    }

    /// A tooltip naming the hovered slice (default on).
    pub fn show_tooltip(mut self, on: bool) -> Self {
        self.show_tooltip = on;
        self
    }

    /// Shows the chart with the slices `build` adds.
    pub fn show<'a, R>(
        self,
        ui: &mut egui::Ui,
        build: impl FnOnce(&mut PieUi<'a>) -> R,
    ) -> PlotResponse<R> {
        let mut pie = PieUi {
            slices: Vec::new(),
            marks: Vec::new(),
        };
        let inner = build(&mut pie);
        show(ui, &self, &pie, inner)
    }

    /// The fingerprint of the document the builders and slices write.
    fn spec(&self, pie: &PieUi<'_>, style: &FiggyStyle) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.title.hash(&mut hasher);
        match self.kind {
            RadialKind::Donut { inner_radius } => inner_radius.to_bits().hash(&mut hasher),
            _ => 0_u8.hash(&mut hasher),
        }
        self.start.to_bits().hash(&mut hasher);
        self.labels.hash(&mut hasher);
        format!("{:?}", self.format).hash(&mut hasher);
        self.decimals.hash(&mut hasher);
        self.suffix.hash(&mut hasher);
        format!("{style:?}").hash(&mut hasher);
        pie.slices.len().hash(&mut hasher);
        for slice in &pie.slices {
            slice.hash(&mut hasher);
        }
        hasher.finish()
    }

    /// Writes the builders, the slices and the style into `chart`, keeping
    /// what the user moved (decorations) and a selection that still names
    /// a slice.
    fn write(&self, chart: &mut RadialChart, pie: &PieUi<'_>, style: &FiggyStyle) {
        let palette = renderer::ColorCycle::DEFAULT;
        chart.slices = pie
            .slices
            .iter()
            .enumerate()
            .map(|(index, slice)| slice.figgy(palette.color(index)))
            .collect();
        chart.kind = self.kind;
        chart.start_angle_degrees = self.start;
        chart.labels = self.labels.figgy();
        chart.label_format = self.format;
        chart.label_decimals = self.decimals;
        chart.value_suffix = self.suffix.clone();
        theme(style).apply(chart);
        for (slice, written) in pie.slices.iter().zip(chart.slices.iter_mut()) {
            slice.keep_colors(written);
        }
        match &self.title {
            Some(title) => chart.set_title_text(title),
            None => chart.chart_title = None,
        }
        chart.format_labels();
        let interaction = &mut chart.interaction;
        if interaction
            .selected
            .is_some_and(|t| chart_slice(&chart.slices, t).is_none())
        {
            interaction.selected = None;
        }
        interaction.hovered = None;
    }
}

/// Whether `target` names a slice of `slices`.
fn chart_slice(slices: &[RadialSlice], target: RadialTarget) -> Option<&RadialSlice> {
    // Ring `group` holds the nodes at that depth, in document order.
    let mut ring: Vec<&RadialSlice> = slices.iter().collect();
    for _ in 0..target.group {
        ring = ring
            .iter()
            .flat_map(|slice| slice.children.iter())
            .collect();
    }
    ring.get(target.index).copied()
}

/// The radial theme of `style`.
fn theme(style: &FiggyStyle) -> RadialTheme {
    match style {
        FiggyStyle::Visuals(visuals) => {
            let background = color(visuals.background);
            let mut theme = RadialTheme::dashboard_on(background);
            theme.label_color = color(visuals.text);
            theme.font_size = visuals.font_size.max(8.0);
            theme.title_size = visuals.font_size.max(8.0) * 1.3;
            theme.outline.color = background;
            theme
        }
        FiggyStyle::Named(family) => family.radial(),
    }
}

/// The slices and annotations of one frame of a [`PieChart`].
pub struct PieUi<'a> {
    slices: Vec<Slice>,
    marks: Vec<Mark<'a>>,
}

impl<'a> PieUi<'a> {
    /// Adds a slice.
    pub fn slice(&mut self, slice: Slice) {
        self.slices.push(slice);
    }

    /// Adds text at a fraction of the chart (`[0, 0]` its top-left corner).
    pub fn text(&mut self, text: Text) {
        self.marks.push(Mark::Text(text));
    }

    /// Adds a boxed note at a fraction of the chart.
    pub fn note(&mut self, note: Note) {
        self.marks.push(Mark::Note(note));
    }

    /// Adds arrows between fractions of the chart.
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

/// What a press on the chart started.
#[derive(Clone, Copy, Debug)]
enum Gesture {
    Idle,
    /// A decoration (the title, the pie, a slice label), or one of its
    /// resize handles.
    Decoration {
        id: renderer::HitId,
        handle: Option<ResizeHandle>,
    },
    /// An annotation.
    Annotation {
        index: usize,
    },
}

/// One pie's entry in the figgy context.
pub(crate) struct PieSlot {
    chart: RadialChartId,
    spec: Option<u64>,
    marks: Option<u64>,
    frame: Option<Arc<RadialFrame>>,
    annotations: Option<Arc<BoundedAnnotationFrame>>,
    /// The offscreen texture, its egui id, and the frame it holds.
    texture: Option<(wgpu::Texture, egui::TextureId)>,
    drawn: Option<(Arc<RadialFrame>, Option<Arc<BoundedAnnotationFrame>>)>,
    gesture: Gesture,
    snap: DragSnap,
    guides: SnapGuides,
    selected_annotation: Option<usize>,
    pixels_per_point: f32,
}

impl PieSlot {
    /// Removes the chart from the renderer and frees the texture.
    pub(crate) fn release(
        self,
        renderer: &mut Renderer,
        egui_renderer: &mut egui_wgpu::Renderer,
    ) -> Result<(), Error> {
        self.free_texture(egui_renderer);
        renderer.radial_chart(self.chart)?.remove()?;
        Ok(())
    }

    /// Frees the egui texture.
    pub(crate) fn free_texture(&self, egui_renderer: &mut egui_wgpu::Renderer) {
        if let Some((_, id)) = &self.texture {
            egui_renderer.free_texture(id);
        }
    }
}

/// The input of one frame, read before the figgy state is taken.
struct Input {
    /// The pointer over the chart, in chart-local points.
    hover: Option<[f32; 2]>,
    press: Option<[f32; 2]>,
    drag: Option<[f32; 2]>,
    release: bool,
    click: Option<[f32; 2]>,
    /// `Some(backwards)` for an arrow key.
    step: Option<bool>,
    escape: bool,
    dt: f32,
}

fn input(ui: &egui::Ui, response: &egui::Response, rect: egui::Rect) -> Input {
    let local = |pos: egui::Pos2| [pos.x - rect.min.x, pos.y - rect.min.y];
    let hover = response.hover_pos().map(local);
    // A drag starts where the button went down, not where the pointer is
    // once it moved far enough to be a drag.
    let press = response
        .drag_started_by(egui::PointerButton::Primary)
        .then(|| ui.input(|input| input.pointer.press_origin()))
        .flatten()
        .map(local);
    let delta = response.drag_delta();
    let drag = (response.dragged_by(egui::PointerButton::Primary) && delta != egui::Vec2::ZERO)
        .then_some([delta.x, delta.y]);
    let release = response.drag_stopped();
    let click = response
        .clicked()
        .then(|| response.interact_pointer_pos())
        .flatten()
        .map(local);
    let focused = response.has_focus();
    let (step, escape, dt) = ui.input(|input| {
        let pressed = |key| focused && input.key_pressed(key);
        let step = if pressed(egui::Key::ArrowRight) || pressed(egui::Key::ArrowDown) {
            Some(false)
        } else if pressed(egui::Key::ArrowLeft) || pressed(egui::Key::ArrowUp) {
            Some(true)
        } else {
            None
        };
        (step, pressed(egui::Key::Escape), input.stable_dt)
    });
    Input {
        hover,
        press,
        drag,
        release,
        click,
        step,
        escape,
        dt,
    }
}

/// What the locked part of `show` reports.
#[derive(Default)]
struct Shown {
    error: Option<Error>,
    hovered: Option<DataIndex>,
    selected: Option<DataIndex>,
    selected_annotation: Option<String>,
    tooltip: Option<String>,
    texture: Option<egui::TextureId>,
    repaint: bool,
}

fn index(target: RadialTarget) -> DataIndex {
    DataIndex::Slice {
        ring: target.group,
        index: target.index,
    }
}

fn show<R>(ui: &mut egui::Ui, pie: &PieChart, items: &PieUi<'_>, inner: R) -> PlotResponse<R> {
    let ppp = ui.ctx().pixels_per_point();
    let available = ui.available_size();
    let size = egui::vec2(
        pie.width.unwrap_or(available.x).max(1.0),
        pie.height.unwrap_or(available.y).max(1.0),
    );
    let (rect, mut response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    if response.clicked() || response.drag_started() {
        response.request_focus();
    }
    if response.has_focus() {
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
    let respond = |response, shown: Shown, inner| PlotResponse {
        inner,
        response,
        id: pie.id,
        plot_rect: Some(rect),
        bounds: None,
        pointer: None,
        hovered: shown.hovered,
        selected: shown.selected,
        selected_annotation: shown.selected_annotation,
        error: shown.error,
    };
    let Some(figgy) = FiggyContext::get(ui.ctx()) else {
        let shown = Shown {
            error: Some(Error::NotInstalled),
            ..Shown::default()
        };
        return respond(response, shown, inner);
    };
    let style = pie
        .style
        .clone()
        .unwrap_or_else(|| FiggyStyle::from_visuals(ui.visuals()));
    let input = input(ui, &response, rect);
    // The chart is drawn at its size in whole points; the radial chart
    // takes logical sizes and the display scale.
    let logical = (rect.width().floor() as u32, rect.height().floor() as u32);
    let render_state = figgy.render_state().clone();
    let shown = figgy.with_state_and_egui(|state, egui_renderer| {
        let mut shown = Shown::default();
        if let Err(error) = update(
            state,
            egui_renderer,
            &render_state,
            pie,
            items,
            &style,
            &input,
            logical,
            ppp,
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
    if shown.repaint {
        ui.ctx().request_repaint();
    }
    if let Some(texture) = shown.texture {
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        let drawn =
            egui::Rect::from_min_size(rect.min, egui::vec2(logical.0 as f32, logical.1 as f32));
        ui.painter_at(rect)
            .image(texture, drawn, uv, egui::Color32::WHITE);
    }
    if let Some(text) = &shown.tooltip
        && response.hovered()
    {
        response = response.on_hover_text_at_pointer(text);
    }
    respond(response, shown, inner)
}

/// The locked part of `show`: the document, the input, the frame and the
/// offscreen draw.
#[allow(clippy::too_many_arguments)]
fn update(
    state: &mut crate::context::FiggyState,
    egui_renderer: &mut egui_wgpu::Renderer,
    render_state: &egui_wgpu::RenderState,
    pie: &PieChart,
    items: &PieUi<'_>,
    style: &FiggyStyle,
    input: &Input,
    logical: (u32, u32),
    ppp: f32,
    shown: &mut Shown,
) -> Result<(), Error> {
    let renderer = &mut state.renderer;
    // The document: registered on the first show, rewritten when the
    // builders, slices or style changed.
    let spec = pie.spec(items, style);
    let slot = match state.pies.entry(pie.id) {
        std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
        std::collections::hash_map::Entry::Vacant(entry) => {
            let mut chart = RadialChart::new();
            pie.write(&mut chart, items, style);
            let id = renderer.register_radial_chart(chart)?;
            entry.insert(PieSlot {
                chart: id,
                spec: Some(spec),
                marks: None,
                frame: None,
                annotations: None,
                texture: None,
                drawn: None,
                gesture: Gesture::Idle,
                snap: DragSnap::off(),
                guides: SnapGuides::NONE,
                selected_annotation: None,
                pixels_per_point: ppp,
            })
        }
    };
    slot.pixels_per_point = ppp;
    let restyled = slot.spec != Some(spec);
    if restyled {
        renderer
            .radial_chart(slot.chart)?
            .edit_chart(|chart| pie.write(chart, items, style))?;
        slot.spec = Some(spec);
    }
    // The annotations: positions as fractions of the chart, in its label
    // ink; a restyle keeps where the user dragged them.
    let marks = items.marks_hash();
    if slot.marks != Some(marks) || restyled {
        let changed = slot.marks != Some(marks);
        renderer.radial_chart(slot.chart)?.edit_chart(|chart| {
            let font = chart.font_family.clone();
            let ink = annotations::Ink {
                color: chart.label_color,
                font_size: chart.font_size,
                font: &font,
                fill: chart.background,
                border: chart.label_color,
                pixels_per_point: 1.0,
                ratio: true,
            };
            let mut written = annotations::layer_items(&items.marks, &ink);
            if !changed {
                annotations::keep_places(&chart.annotations.items, &mut written);
            }
            chart.annotations.visible = true;
            chart.annotations.items = written;
        })?;
        if changed {
            slot.selected_annotation = None;
        }
        slot.marks = Some(marks);
    }
    if logical.0 < 160 || logical.1 < 160 {
        return Ok(());
    }

    // The input, on the last frame's layout.
    let mut hovered = None;
    if let Some(frame) = slot.frame.clone() {
        pointer(renderer, slot, &frame, input, &mut hovered)?;
    }

    // The frame, and the offscreen draw when it changed.
    let guides = slot.guides;
    let mut chart = renderer.radial_chart(slot.chart)?;
    let frame = chart.prepare_with_guides(logical, ppp, guides)?;
    let annotations = if items.marks.is_empty() {
        None
    } else {
        Some(chart.prepare_annotations_with_guides(logical, ppp, guides)?)
    };
    let stored = chart.chart()?.clone();
    slot.frame = Some(frame.clone());
    slot.annotations = annotations.clone();
    draw(
        renderer,
        egui_renderer,
        render_state,
        slot,
        &frame,
        annotations.as_ref(),
    )?;

    let interaction = &stored.interaction;
    shown.hovered = interaction.hovered.map(index);
    shown.selected = interaction.selected.map(index);
    shown.selected_annotation = slot
        .selected_annotation
        .and_then(|i| stored.annotations.items.get(i))
        .map(|item| item.id.clone());
    shown.tooltip = pie
        .show_tooltip
        .then_some(interaction.hovered)
        .flatten()
        .and_then(|target| {
            let slice = stored.slice(target)?;
            Some(match &slice.text {
                Some(text) if !text.is_empty() => text.clone(),
                _ => format!("{}: {}", slice.label, slice.value),
            })
        });
    shown.texture = slot.texture.as_ref().map(|(_, id)| *id);
    let animating = interaction.hover_progress > 0.0 && interaction.hover_progress < 1.0;
    shown.repaint = animating || hovered.is_some() != interaction.hovered.is_some();
    Ok(())
}

/// The pointer's work on the last frame: the gesture in progress, a click,
/// the arrow keys and the hover pick with its lift animation.
fn pointer(
    renderer: &mut Renderer,
    slot: &mut PieSlot,
    frame: &Arc<RadialFrame>,
    input: &Input,
    hovered: &mut Option<RadialTarget>,
) -> Result<(), Error> {
    let mut chart = renderer.radial_chart(slot.chart)?;
    let current = chart.chart()?.clone();
    let annotation_at = |at: [f32; 2]| {
        let map = slot.annotations.as_ref()?.annotations();
        let id = map.hit_test(at)?;
        map.element(id).map(|element| element.index)
    };
    // A press: an annotation, a selected decoration's handle, then any
    // decoration (the pie area only where no slice is under it, unless it
    // is selected already).
    if let Some(at) = input.press {
        slot.snap = DragSnap::new(1.0);
        slot.gesture = Gesture::Idle;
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
        } else if let Some(id) = frame.decoration_at(&current, at) {
            slot.selected_annotation = None;
            let decoration = frame.decoration_id(&current, id);
            chart.edit_chart(|chart| chart.decorations.selected = decoration)?;
            slot.gesture = Gesture::Decoration { id, handle: None };
        }
    }
    if let Some([dx, dy]) = input.drag {
        match slot.gesture {
            Gesture::Idle => {}
            Gesture::Decoration { id, handle } => {
                let snap = &mut slot.snap;
                let moved = chart.edit_chart(|chart| {
                    let before = chart.decorations.clone();
                    let moved = match handle {
                        Some(handle) => frame.resize_decoration(chart, id, handle, dx, dy),
                        None => frame.drag_decoration_snapped(chart, id, dx, dy, snap),
                    };
                    if moved != Some(NudgeResult::Moved) {
                        chart.decorations = before;
                    }
                    moved
                })?;
                if moved == Some(NudgeResult::Moved) {
                    slot.guides = slot.snap.guides();
                }
            }
            Gesture::Annotation { index } => {
                if let Some(bounded) = slot.annotations.clone() {
                    let map = bounded.annotations();
                    if let Some(id) = map.find(index) {
                        let snap = &mut slot.snap;
                        chart.edit_chart(|chart| {
                            map.drag_snapped(&mut chart.annotations, id, dx, dy, snap)
                        })?;
                        slot.guides = slot.snap.guides();
                    }
                }
            }
        }
    }
    if input.release {
        slot.gesture = Gesture::Idle;
        slot.guides = SnapGuides::NONE;
    }
    // A click selects what is under it: an annotation, a decoration (the
    // pie area only where no slice is), or a slice; empty space clears
    // the selections.
    if let Some(at) = input.click {
        if let Some(index) = annotation_at(at) {
            slot.selected_annotation = Some(index);
            chart.edit_chart(|chart| chart.decorations.selected = None)?;
        } else {
            slot.selected_annotation = None;
            let target = pick(frame, at, current.interaction.hovered);
            let decoration = frame
                .decoration_at(&current, at)
                .and_then(|id| frame.decoration_id(&current, id))
                .filter(|id| *id != DecorationId::DataArea || target.is_none());
            chart.edit_chart(|chart| {
                if decoration.is_some() {
                    chart.decorations.selected = decoration;
                } else {
                    chart.interaction.selected = target;
                    chart.decorations.selected = None;
                }
            })?;
        }
    }
    if let Some(backwards) = input.step {
        chart.edit_chart(|chart| {
            chart.step_selection(backwards);
        })?;
    }
    if input.escape {
        slot.selected_annotation = None;
        chart.edit_chart(|chart| {
            chart.interaction.selected = None;
            chart.decorations.selected = None;
        })?;
    }
    // The hover: a pick where no decoration is under the pointer, held by
    // the renderer's rest pick; the lift animates toward it.
    *hovered = match input.hover {
        Some(at) if matches!(slot.gesture, Gesture::Idle) => {
            let over = annotation_at(at).is_some()
                || frame.decoration_at(&current, at).is_some_and(|id| {
                    frame.decoration_id(&current, id) != Some(DecorationId::DataArea)
                });
            if over {
                None
            } else {
                pick(frame, at, current.interaction.hovered)
            }
        }
        _ => None,
    };
    let target = *hovered;
    chart.edit_chart(|chart| {
        chart
            .interaction
            .animate_hover(target, input.dt.min(0.1), 0.16)
    })?;
    Ok(())
}

/// The slice under `at`: the lifted surface, or the resting one while it
/// still names the hovered slice (the renderer's hover hysteresis).
fn pick(
    frame: &Arc<RadialFrame>,
    at: [f32; 2],
    hovered: Option<RadialTarget>,
) -> Option<RadialTarget> {
    let resolved = |ticket: renderer::Result<renderer::RadialPickTicket>| {
        ticket.ok()?.resolve_blocking().ok().flatten()
    };
    resolved(frame.pick(at))
        .or_else(|| resolved(frame.pick_at_rest(at)).filter(|target| Some(*target) == hovered))
}

/// Draws `frame` and its annotations into the pie's offscreen texture when
/// either changed, and points the egui texture at it.
fn draw(
    renderer: &mut Renderer,
    egui_renderer: &mut egui_wgpu::Renderer,
    render_state: &egui_wgpu::RenderState,
    slot: &mut PieSlot,
    frame: &Arc<RadialFrame>,
    annotations: Option<&Arc<BoundedAnnotationFrame>>,
) -> Result<(), Error> {
    let same = slot
        .drawn
        .as_ref()
        .is_some_and(|(drawn, drawn_annotations)| {
            Arc::ptr_eq(drawn, frame)
                && match (drawn_annotations, annotations) {
                    (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                    (None, None) => true,
                    _ => false,
                }
        });
    if same && slot.texture.is_some() {
        return Ok(());
    }
    let device = &render_state.device;
    let (width, height) = frame.size();
    let format = render_state.target_format;
    // The frame writes display-encoded colour, as it would into the
    // window; egui's shader takes a native texture's samples as they are,
    // so it reads the bytes through a view without sRGB decoding.
    let sampled = format.remove_srgb_suffix();
    let fits = slot
        .texture
        .as_ref()
        .is_some_and(|(texture, _)| texture.width() == width && texture.height() == height);
    if !fits {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("egui_figure pie"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[sampled],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(sampled),
            ..Default::default()
        });
        let id = match slot.texture.take() {
            Some((_, id)) => {
                egui_renderer.update_egui_texture_from_wgpu_texture(
                    device,
                    &view,
                    wgpu::FilterMode::Linear,
                    id,
                );
                id
            }
            None => egui_renderer.register_native_texture(device, &view, wgpu::FilterMode::Linear),
        };
        slot.texture = Some((texture, id));
    }
    let Some((texture, _)) = &slot.texture else {
        return Ok(());
    };
    let target = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("egui_figure pie"),
    });
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("egui_figure pie"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        frame.draw(&mut pass);
        if let Some(annotations) = annotations
            && annotations.draws_overlay()
        {
            annotations.draw_overlay(&mut pass);
        }
    }
    render_state.queue.submit([encoder.finish()]);
    renderer.end_gpu_frame();
    slot.drawn = Some((frame.clone(), annotations.cloned()));
    Ok(())
}

/// Exports the pie chart `id` as PNG, at its size in points (`X1`) or
/// twice that (`X2`), without the hover.
pub(crate) fn export_png(
    ctx: &egui::Context,
    id: egui::Id,
    scale: ExportScale,
) -> Option<Result<Vec<u8>, Error>> {
    let figgy = FiggyContext::get(ctx)?;
    let result = figgy.with_state(|state| {
        let slot = state.pies.get(&id)?;
        let size = slot.frame.as_ref().map(|frame| {
            let (w, h) = frame.size();
            let ppp = slot.pixels_per_point.max(1e-3);
            (
                (w as f32 / ppp).round() as u32,
                (h as f32 / ppp).round() as u32,
            )
        })?;
        let factor = match scale {
            ExportScale::X1 => 1.0,
            _ => 2.0,
        };
        let mut export = || -> Result<Vec<u8>, Error> {
            let mut chart = state.renderer.radial_chart(slot.chart)?;
            let hovered = chart.edit_chart(|chart| chart.interaction.hovered.take())?;
            let png = chart.export_png_blocking(size, ExportOptions::document(factor));
            chart.edit_chart(|chart| chart.interaction.hovered = hovered)?;
            Ok(png?)
        };
        Some(export())
    });
    match result {
        Ok(found) => found,
        Err(error) => Some(Err(error)),
    }
}

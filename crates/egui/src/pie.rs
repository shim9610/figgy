//! [`PieChart`]: pie, donut and sunburst charts on figgy's radial chart.
//!
//! The radial chart takes no columns: the slices are its document (it is
//! DataLess), so a pie keeps the host's slices as configuration and the
//! renderer's own limits apply (`MAX_RADIAL_SLICES` per ring,
//! `MAX_SUNBURST_DEPTH` rings). The widget adds none.
//!
//! The pie draws in egui's own pass, as the plots do: a paint callback
//! places the radial frame and its annotation layer in the widget's
//! rectangle with `RadialFrame::draw_to` ([#572](https://github.com/shim9610/figgy/issues/572), [#581](https://github.com/shim9610/figgy/issues/581)), cut by egui's clip
//! rectangle. No texture is kept.

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use renderer::layout::{DragSnap, NudgeResult, Rect, SnapGuides};
use renderer::resize::ResizeHandle;
use renderer::theme::RadialTheme;
use renderer::{
    BoundedAnnotationFrame, Color, DecorationId, RadialChart, RadialChartId, RadialFrame,
    RadialKind, RadialLabels, RadialSlice, RadialTarget, Renderer,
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
/// if let Some(hovered) = &response.hovered_data {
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
///
/// Below 160 × 160 points the layout's margins shrink with the widget
/// (#904); when its labels have no room it draws nothing and reports the
/// renderer's "radial labels have no room on this canvas" in
/// `PlotResponse::error`. Labels outside the slices take room around the
/// ring, so about 300 × 300 points reads well.
#[derive(Clone, Debug)]
pub struct PieChart {
    id: crate::options::WidgetId,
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
    edit_decorations: bool,
    input: crate::InputPolicy,
    hover: bool,
    select: bool,
    show_errors: bool,
    keep_alive: bool,
}

impl PieChart {
    /// A pie chart with the id `id_source` (unique within the
    /// parent `Ui`'s id scope: in a loop, use `ui.push_id` or `.id`).
    pub fn new(id_source: impl Hash + std::fmt::Debug) -> Self {
        Self {
            id: crate::options::WidgetId::new(id_source),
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
            edit_decorations: false,
            input: crate::InputPolicy::default(),
            hover: true,
            select: true,
            show_errors: true,
            keep_alive: false,
        }
    }

    /// Sets the widget's id, used as given. Without it, the id is the
    /// id source given to `new` in the parent `Ui`'s id scope, read back from
    /// [`PlotResponse::id`](crate::PlotResponse::id). Set it to know the id
    /// before `show`: for [`export_png`](crate::export_png)
    /// or [`FiggyContext::forget`](crate::FiggyContext::forget).
    pub fn id(mut self, id: egui::Id) -> Self {
        self.id = self.id.with(id);
        self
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

    /// Pick the slice under the pointer (default: on): the lift, the
    /// tooltip and [`PlotResponse::hovered_data`]. Off, the pointer asks the
    /// renderer for nothing; with [`Self::select`] off too the chart never
    /// asks a pick.
    pub fn hover(mut self, on: bool) -> Self {
        self.hover = on;
        self
    }

    /// Select a slice with a click, and step and clear the selection with
    /// the arrow keys and Escape (default: on). Off, a click asks no pick.
    pub fn select(mut self, on: bool) -> Self {
        self.select = on;
        self
    }

    /// Keep the chart's GPU data while it is not shown (default: off); see
    /// [`Plot::keep_alive`](crate::Plot::keep_alive).
    pub fn keep_alive(mut self, on: bool) -> Self {
        self.keep_alive = on;
        self
    }

    /// Draw a frame's error in the chart's rectangle, in egui's error
    /// colour (default: on). It is reported in
    /// [`PlotResponse::error`] either way.
    pub fn show_errors(mut self, on: bool) -> Self {
        self.show_errors = on;
        self
    }

    /// Let the user select, move and resize the chart's typesetting with
    /// the pointer: the title, the pie's area, the slice labels and the
    /// annotations (default: off). A chart is locked by default: a click or
    /// drag on a label moves nothing. Hover, the slice selection and the
    /// arrow keys work either way.
    pub fn edit_decorations(mut self, on: bool) -> Self {
        self.edit_decorations = on;
        self
    }

    /// Which inputs the chart consumes ([`InputPolicy`](crate::InputPolicy)).
    /// A pie takes clicks, the primary drag (its typesetting, when
    /// unlocked) and the arrow keys; it has no scroll, zoom or secondary
    /// drag.
    pub fn input_policy(mut self, policy: crate::InputPolicy) -> Self {
        self.input = policy;
        self
    }

    /// Whether the chart takes a click (slice selection).
    pub fn click_propagation(mut self, propagation: crate::Propagation) -> Self {
        self.input.click = propagation;
        self
    }

    /// Whether the chart takes a primary drag.
    pub fn primary_drag_propagation(mut self, propagation: crate::Propagation) -> Self {
        self.input.primary_drag = propagation;
        self
    }

    /// Whether the chart takes the arrow keys and Escape.
    pub fn key_propagation(mut self, propagation: crate::Propagation) -> Self {
        self.input.keys = propagation;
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
            edit: None,
        };
        let inner = build(&mut pie);
        show(ui, &self, &mut pie, inner)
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
        std::mem::discriminant(&self.format).hash(&mut hasher);
        self.decimals.hash(&mut hasher);
        self.suffix.hash(&mut hasher);
        format!("{style:?}").hash(&mut hasher);
        pie.slices.len().hash(&mut hasher);
        for slice in &pie.slices {
            slice.hash(&mut hasher);
        }
        pie.edit
            .as_ref()
            .map(|edit| edit.revision)
            .hash(&mut hasher);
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

/// The slice `target` names in `slices`, if any: ring `group` holds the
/// nodes at that depth, in document order. Walked in place, with no list.
fn chart_slice(slices: &[RadialSlice], target: RadialTarget) -> Option<&RadialSlice> {
    fn nth_at_depth<'s>(
        slices: &'s [RadialSlice],
        depth: usize,
        n: &mut usize,
    ) -> Option<&'s RadialSlice> {
        for slice in slices {
            if depth == 0 {
                if *n == 0 {
                    return Some(slice);
                }
                *n -= 1;
            } else if let Some(found) = nth_at_depth(&slice.children, depth - 1, n) {
                return Some(found);
            }
        }
        None
    }
    let mut n = target.index;
    nth_at_depth(slices, target.group, &mut n)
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
    /// The host's edit of the document (`configure`).
    edit: Option<crate::options::Edit<'a, RadialChart>>,
}

crate::options::ui_configure!(PieUi, RadialChart, "radial document");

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

/// The window of a chart of logical `size` at `ppp` that its frame draws
/// (#615): `None`, the whole chart, while the chart fits the device's
/// texture `limit`. Past it, the part `visible` (chart-local points) shows,
/// grown by half its size on every side so a scroll does not lay the labels
/// out each frame, cut by the chart and the limit; `last` is kept while it
/// still holds the visible part. A chart scrolled out of view keeps a
/// one-pixel window at its nearest corner.
fn window(
    size: (u32, u32),
    ppp: f32,
    visible: egui::Rect,
    last: Option<Rect>,
    limit: u32,
) -> Option<Rect> {
    let physical = |v: u32| (f64::from(v) * f64::from(ppp)).round();
    let (width, height) = (physical(size.0), physical(size.1));
    if width <= f64::from(limit) && height <= f64::from(limit) {
        return None;
    }
    let (width, height) = (
        width.min(f64::from(u32::MAX)),
        height.min(f64::from(u32::MAX)),
    );
    // The shown part in physical pixels, whole pixels outward, inside the
    // chart and at least one pixel.
    let span = |lo: f32, hi: f32, whole: f64| {
        let lo = (f64::from(lo) * f64::from(ppp))
            .floor()
            .clamp(0.0, whole - 1.0);
        let hi = (f64::from(hi) * f64::from(ppp))
            .ceil()
            .clamp(lo + 1.0, whole);
        (lo, hi)
    };
    let (x0, x1) = span(visible.min.x, visible.max.x, width);
    let (y0, y1) = span(visible.min.y, visible.max.y, height);
    if let Some(last) = last {
        let (lx, ly) = (f64::from(last.x), f64::from(last.y));
        let (lw, lh) = (f64::from(last.width), f64::from(last.height));
        if lx <= x0
            && ly <= y0
            && x1 <= lx + lw
            && y1 <= ly + lh
            && lx + lw <= width
            && ly + lh <= height
        {
            return Some(last);
        }
    }
    // Grown on both sides, at most `room` long, and placed so it still
    // holds the shown span: shifted back from the chart's far edge and
    // never starting after the span. A shown span longer than the limit
    // keeps its start and the limit's length.
    let grow = |lo: f64, hi: f64, whole: f64| {
        let room = f64::from(limit).min(whole);
        let margin = ((hi - lo) / 2.0).floor();
        let length = (hi - lo + 2.0 * margin).min(room);
        let start = (lo - margin)
            .max(hi - length)
            .min(lo)
            .min(whole - length)
            .max(0.0);
        (start, start + length)
    };
    let (x0, x1) = grow(x0, x1, width);
    let (y0, y1) = grow(y0, y1, height);
    Some(Rect {
        x: x0 as u32,
        y: y0 as u32,
        width: (x1 - x0) as u32,
        height: (y1 - y0) as u32,
    })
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
    /// The fill the pie is drawn on, for its export (as for a plot).
    backdrop: egui::Color32,
    spec: Option<u64>,
    marks: Option<u64>,
    frame: Option<Arc<RadialFrame>>,
    annotations: Option<Arc<BoundedAnnotationFrame>>,
    gesture: Gesture,
    snap: DragSnap,
    guides: SnapGuides,
    /// The part of the chart, in its physical pixels, the frame was last
    /// prepared for when the chart is larger than the device's texture
    /// limit (#615); `None` while the whole chart fits.
    window: Option<Rect>,
    selected_annotation: Option<usize>,
    pixels_per_point: f32,
    /// The logical size the chart was last asked to draw at, which an
    /// export takes.
    logical: (u32, u32),
    /// The picks the chart asked the renderer for (hover and click).
    pub(crate) picks: u64,
    /// The viewport and frame the chart was last shown in.
    pub(crate) shown: crate::context::ShownAt,
    /// `.keep_alive(true)`: never evicted to make room.
    pub(crate) keep_alive: bool,
    /// The last hover pick: where, on which document and size, and the
    /// slice it found.
    last_hover: Option<(([u32; 2], Option<u64>, (u32, u32)), Option<RadialTarget>)>,
}

impl PieSlot {
    /// The selected slice, kept across an eviction.
    pub(crate) fn selected(&self, renderer: &mut Renderer) -> Option<renderer::RadialTarget> {
        renderer
            .radial_chart(self.chart)
            .ok()?
            .chart()
            .ok()?
            .interaction
            .selected
    }

    /// Removes the chart from the renderer.
    pub(crate) fn release(self, renderer: &mut Renderer) -> Result<(), Error> {
        renderer.radial_chart(self.chart)?.remove()?;
        Ok(())
    }
}

/// One pie's paint callback for one frame.
struct PiePaint {
    key: egui::Id,
}

impl egui_wgpu::CallbackTrait for PiePaint {
    fn paint(
        &self,
        info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &egui_wgpu::CallbackResources,
    ) {
        // Shared access is enough: `draw_to` takes `&self`.
        let Some(slot) = callback_resources
            .get::<crate::context::FiggyState>()
            .and_then(|state| state.pies.get(&self.key))
        else {
            return;
        };
        let Some(frame) = &slot.frame else {
            return;
        };
        // The frame's region: its own size at the widget's corner in
        // physical pixels. A radial area is unsigned, so `place` puts a
        // corner left of or above the target at 0 and the paint moves the
        // frame back by the difference (#581).
        // egui's own pixel viewport is clamped to the screen, so the corner
        // is taken from the callback's rectangle in points.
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

fn input(
    ui: &mut egui::Ui,
    response: &egui::Response,
    rect: egui::Rect,
    policy: crate::InputPolicy,
    pie: &PieChart,
) -> (Input, crate::Consumed) {
    let local = |pos: egui::Pos2| [pos.x - rect.min.x, pos.y - rect.min.y];
    let hover = response.hover_pos().filter(|_| pie.hover).map(local);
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
    // A drag the chart lost sight of (it was not shown when the button
    // came up) ends as a release (B11).
    let release = response.drag_stopped() || !ui.input(|input| input.pointer.primary_down());
    let click = response
        .clicked()
        .then(|| response.interact_pointer_pos())
        .flatten()
        .filter(|_| policy.click.acts())
        .map(local);
    // `.select(false)`: no key steps or clears the selection.
    let focused = response.has_focus() && policy.keys.acts() && pie.select;
    let mut consumed = crate::Consumed::default();
    consumed.click = click.is_some();
    consumed.primary_drag = drag.is_some();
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
    // The keys the chart acted on are taken from egui's input: under
    // `ConsumeWhenUsed`, only while there is a selection to step or clear
    // (last frame's slice, or a decoration while editing).
    let selecting = ui
        .ctx()
        .data(|data| {
            data.get_temp::<Option<DataIndex>>(response.id.with("egui_figure::pie_selected"))
        })
        .flatten()
        .is_some()
        || pie.edit_decorations;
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
        step,
        escape,
        dt,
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
    /// Whether the slot holds a frame to draw.
    drawn: bool,
    /// The pie was evicted and registered again this frame.
    reloaded: bool,
    /// The pie's area, in chart-local points.
    plot_area: Option<egui::Rect>,
    repaint: bool,
    interaction: crate::Interaction,
}

fn index(target: RadialTarget) -> DataIndex {
    DataIndex::Slice {
        ring: target.group,
        index: target.index,
    }
}

fn show<R>(ui: &mut egui::Ui, pie: &PieChart, items: &mut PieUi<'_>, inner: R) -> PlotResponse<R> {
    let id = pie.id.resolve(ui);
    let ppp = ui.ctx().pixels_per_point();
    let available = ui.available_size();
    let size = egui::vec2(
        pie.width.unwrap_or(available.x).max(1.0),
        pie.height.unwrap_or(available.y).max(1.0),
    );
    // egui senses per widget: a drag is taken when the typesetting is
    // unlocked and the policy keeps it, a click when clicks or keys are.
    let policy = pie.input;
    let drag = pie.edit_decorations && policy.primary_drag.acts();
    let click = policy.click.acts() || policy.keys.acts();
    let sense = match (click, drag) {
        (true, true) => egui::Sense::click_and_drag(),
        (true, false) => egui::Sense::click(),
        (false, true) => egui::Sense::drag(),
        (false, false) => egui::Sense::hover(),
    };
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let mut response = ui.interact(rect, id, sense);
    // A second pie with the same id in a frame shares its state: egui's
    // id-clash warning marks both places (egui checks an interactive
    // widget itself).
    if !(sense.interactive() || sense.is_focusable()) {
        ui.ctx()
            .check_for_id_clash(id, rect, "egui_figure pie chart");
    }
    if response.clicked() || response.drag_started() {
        response.request_focus();
    }
    if response.has_focus() && policy.keys.acts() && pie.select {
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
        id,
        // The pie's area on screen, not the whole widget.
        plot_rect: shown
            .plot_area
            .map(|area| area.translate(rect.min.to_vec2())),
        bounds: None,
        pointer: None,
        hovered_data: shown.hovered,
        selected_data: shown.selected,
        selected_annotation: shown.selected_annotation,
        following: None,
        selected_in_view: None,
        primary_drag: crate::DragAction::None,
        interaction: shown.interaction,
        reloaded: shown.reloaded,
        error: shown.error,
    };
    let Some(figgy) = FiggyContext::get(ui.ctx()) else {
        if pie.show_errors {
            crate::shell::paint_error(ui, rect, &Error::NotInstalled);
        }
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
    let (input, consumed) = input(ui, &response, rect, policy, pie);
    // The chart is drawn at its size in whole points; the radial chart
    // takes logical sizes and the display scale.
    let logical = (rect.width().floor() as u32, rect.height().floor() as u32);
    // The part of the widget egui's clip leaves, in chart-local points:
    // what a chart past the texture limit draws (#615).
    let visible = rect
        .intersect(ui.clip_rect())
        .translate(-rect.min.to_vec2());
    let shown_at = crate::context::ShownAt::now(ui.ctx());
    let shown = figgy.with_state(|state| {
        let mut shown = Shown::default();
        if let Err(error) = update(
            state,
            id,
            shown_at,
            pie,
            items,
            &style,
            &input,
            logical,
            visible,
            ppp,
            ui.visuals().panel_fill,
            &mut shown,
        ) {
            shown.error = Some(error);
        }
        shown
    });
    let mut shown = shown.unwrap_or_else(|error| Shown {
        error: Some(error),
        ..Shown::default()
    });
    // A changed selection is a pick, against the one reported last frame.
    let last = id.with("egui_figure::pie_selected");
    let before: Option<Option<DataIndex>> = ui.ctx().data(|data| data.get_temp(last));
    let picked = before.is_some_and(|before| before != shown.selected);
    ui.ctx()
        .data_mut(|data| data.insert_temp(last, shown.selected.clone()));
    shown.interaction = crate::Interaction {
        picked,
        consumed,
        ..crate::Interaction::default()
    };
    if shown.repaint {
        ui.ctx().request_repaint();
    }
    if shown.drawn {
        ui.painter().add(egui_wgpu::Callback::new_paint_callback(
            rect,
            PiePaint { key: id },
        ));
    }
    if pie.show_errors
        && let Some(error) = &shown.error
    {
        crate::shell::paint_error(ui, rect, error);
    }
    if let Some(text) = &shown.tooltip
        && response.hovered()
    {
        response = response.on_hover_text_at_pointer(text);
    }
    respond(response, shown, inner)
}

/// The locked part of `show`: the document, the input and the frame the
/// paint callback draws.
#[allow(clippy::too_many_arguments)]
fn update(
    state: &mut crate::context::FiggyState,
    id: egui::Id,
    shown_at: crate::context::ShownAt,
    pie: &PieChart,
    items: &mut PieUi<'_>,
    style: &FiggyStyle,
    input: &Input,
    logical: (u32, u32),
    visible: egui::Rect,
    ppp: f32,
    backdrop: egui::Color32,
    shown: &mut Shown,
) -> Result<(), Error> {
    let shown_at = state.note_shown(shown_at);
    let renderer = &mut state.renderer;
    // The document: registered on the first show, rewritten when the
    // builders, slices or style changed.
    let spec = pie.spec(items, style);
    let edit = items.edit.take();
    let items = &*items;
    // Whether this frame wrote the document: the host's edit runs after
    // the last write.
    let mut wrote = false;
    let kept = state.evicted.remove(&id);
    let slot = match state.pies.entry(id) {
        std::collections::hash_map::Entry::Occupied(entry) => {
            if entry.get().shown.same_pass(&shown_at) {
                return Err(Error::DuplicateId { id });
            }
            entry.into_mut()
        }
        std::collections::hash_map::Entry::Vacant(entry) => {
            let mut chart = RadialChart::new();
            pie.write(&mut chart, items, style);
            // An evicted pie shown again takes its selection back (A1).
            if let Some(crate::context::Kept::Pie(selected)) = kept {
                shown.reloaded = true;
                chart.interaction.selected = selected;
            }
            let id = renderer.register_radial_chart(chart)?;
            wrote = true;
            entry.insert(PieSlot {
                chart: id,
                spec: Some(spec),
                marks: None,
                frame: None,
                annotations: None,
                gesture: Gesture::Idle,
                snap: DragSnap::off(),
                guides: SnapGuides::NONE,
                window: None,
                selected_annotation: None,
                pixels_per_point: ppp,
                picks: 0,
                shown: shown_at,
                backdrop,
                keep_alive: false,
                last_hover: None,
                logical,
            })
        }
    };
    slot.shown = shown_at;
    slot.backdrop = backdrop;
    slot.keep_alive = pie.keep_alive;
    slot.pixels_per_point = ppp;
    let restyled = slot.spec != Some(spec);
    wrote |= restyled;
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
        wrote = true;
    }
    // The host's edit, validated as every edit of the document is: a
    // refused one leaves the document as the widget wrote it, and the next
    // frame writes it again and retries.
    if wrote && let Some(edit) = edit {
        let edited = renderer
            .radial_chart(slot.chart)?
            .edit_chart(|chart| edit.apply(chart));
        if let Err(error) = edited {
            slot.spec = None;
            return Err(error.into());
        }
    }
    // The size the chart is drawn and exported at: the renderer decides
    // whether it can lay one out there (B10).
    slot.logical = logical;

    // The input, on the last frame's layout.
    let mut hovered = None;
    if let Some(frame) = slot.frame.clone() {
        pointer(
            renderer,
            slot,
            &frame,
            input,
            pie.edit_decorations,
            pie.select,
            &mut hovered,
        )?;
    }

    // The frame the paint callback draws.
    let guides = slot.guides;
    let limit = renderer
        .renderer_device()
        .device()
        .limits()
        .max_texture_dimension_2d;
    slot.window = window(logical, ppp, visible, slot.window, limit);
    let mut chart = renderer.radial_chart(slot.chart)?;
    let prepared = match slot.window {
        None => chart.prepare_with_guides(logical, ppp, guides),
        Some(window) => chart.prepare_visible(logical, ppp, window, guides),
    };
    let frame = match prepared {
        Ok(frame) => frame,
        Err(error) => {
            // The renderer cannot draw the chart at this size (too small,
            // past the texture limit): nothing is drawn, nothing is under
            // the pointer, and the error is reported (B10).
            slot.frame = None;
            slot.annotations = None;
            slot.gesture = Gesture::Idle;
            chart.edit_chart(|chart| chart.interaction.hovered = None)?;
            return Err(error.into());
        }
    };
    let annotations = if items.marks.is_empty() {
        None
    } else {
        Some(chart.prepare_frame_annotations(&frame, guides)?)
    };
    // Read in place: the chart is not written again this frame.
    let stored = chart.chart()?;
    // The pie's own area, chart-local: the response's plot rect.
    shown.plot_area = frame
        .decoration(&DecorationId::DataArea)
        .and_then(|hit| frame.decoration_bounds(stored, hit))
        .map(|area| {
            egui::Rect::from_min_size(
                egui::pos2(area.x, area.y),
                egui::vec2(area.width, area.height),
            )
        });
    slot.frame = Some(frame);
    slot.annotations = annotations;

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
    shown.drawn = true;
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
    edit: bool,
    select: bool,
    hovered: &mut Option<RadialTarget>,
) -> Result<(), Error> {
    let mut chart = renderer.radial_chart(slot.chart)?;
    let current = chart.chart()?.clone();
    // A locked chart's typesetting takes no pointer: no annotation and no
    // decoration is hit, and a selection left from when it was unlocked is
    // dropped.
    if !edit {
        slot.selected_annotation = None;
        slot.gesture = Gesture::Idle;
        if current.decorations.selected.is_some() {
            chart.edit_chart(|chart| chart.decorations.selected = None)?;
        }
    }
    let annotation_at = |at: [f32; 2]| {
        if !edit {
            return None;
        }
        let map = slot.annotations.as_ref()?.annotations();
        let id = map.hit_test(at)?;
        map.element(id).map(|element| element.index)
    };
    // A press: an annotation, a selected decoration's handle, then any
    // decoration (the pie area only where no slice is under it, unless it
    // is selected already).
    if let Some(at) = input.press.filter(|_| edit) {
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
            // `.select(false)`: a click asks no pick and selects no slice.
            let target = if select {
                slot.picks += 1;
                pick(frame, at, current.interaction.hovered)
            } else {
                None
            };
            let decoration = frame
                .decoration_at(&current, at)
                .filter(|_| edit)
                .and_then(|id| frame.decoration_id(&current, id))
                .filter(|id| *id != DecorationId::DataArea || target.is_none());
            chart.edit_chart(|chart| {
                if decoration.is_some() {
                    chart.decorations.selected = decoration;
                } else if select {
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
                || (edit
                    && frame.decoration_at(&current, at).is_some_and(|id| {
                        frame.decoration_id(&current, id) != Some(DecorationId::DataArea)
                    }));
            // A still pointer over an unchanged chart has the slice it had:
            // no pick is asked again (A5).
            let key = (at.map(f32::to_bits), slot.spec, slot.logical);
            if over {
                None
            } else if slot.last_hover.is_some_and(|(last, _)| last == key) {
                slot.last_hover.and_then(|(_, target)| target)
            } else {
                slot.picks += 1;
                let target = pick(frame, at, current.interaction.hovered);
                slot.last_hover = Some((key, target));
                target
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

/// Exports the pie chart `id` as PNG, at its size in points (`X1`) or
/// twice that (`X2`), without the hover.
pub(crate) fn export_png(
    ctx: &egui::Context,
    id: egui::Id,
    scale: ExportScale,
) -> Option<Result<Vec<u8>, Error>> {
    export(
        ctx,
        id,
        scale,
        |_| {},
        |chart, size, options| chart.export_png_blocking(size, options),
    )
}

/// Exports the pie chart `id` through `write` (PNG, SVG or PDF), at its
/// size in points (`X1`) or twice that (`X2`), without the hover, with the
/// export options `edit` set. `None` when `id` names no pie chart.
pub(crate) fn export<T>(
    ctx: &egui::Context,
    id: egui::Id,
    scale: ExportScale,
    edit: impl FnOnce(&mut renderer::ExportOptions),
    write: impl FnOnce(
        &mut renderer::RadialChartMut<'_>,
        (u32, u32),
        renderer::ExportOptions,
    ) -> renderer::Result<T>,
) -> Option<Result<T, Error>> {
    let figgy = FiggyContext::get(ctx)?;
    let result = figgy.with_state(|state| {
        let slot = state.pies.get(&id)?;
        // The size it was last shown at: one the renderer cannot draw
        // reports the renderer's error, as the widget did (B10).
        let size = slot.logical;
        let factor = match scale {
            ExportScale::X1 => 1.0,
            _ => 2.0,
        };
        let mut options = crate::shell::export_options(factor, slot.backdrop);
        edit(&mut options);
        let export = || -> Result<T, Error> {
            let mut chart = state.renderer.radial_chart(slot.chart)?;
            let hovered = chart.edit_chart(|chart| chart.interaction.hovered.take())?;
            let written = write(&mut chart, size, options);
            chart.edit_chart(|chart| chart.interaction.hovered = hovered)?;
            Ok(written?)
        };
        Some(export())
    });
    match result {
        Ok(found) => found,
        Err(error) => Some(Err(error)),
    }
}

#[cfg(test)]
mod window_tests {
    use super::window;

    /// The grown window holds the shown part wherever it lies, also when
    /// the part is wider than two thirds of the limit (#615).
    #[test]
    fn the_window_holds_the_shown_part() {
        let limit = 2048;
        for (min_x, width) in [
            (0.0, 600.0),
            (700.0, 1500.0),
            (300.0, 1300.0),
            (2000.0, 1000.0),
        ] {
            let shown =
                egui::Rect::from_min_size(egui::pos2(min_x, 100.0), egui::vec2(width, 400.0));
            let w = window((3000, 3000), 1.0, shown, None, limit).expect("past the limit");
            assert!(w.width <= limit && w.height <= limit, "{w:?}");
            assert!(w.x + w.width <= 3000 && w.y + w.height <= 3000, "{w:?}");
            let (x0, x1) = (min_x as u32, (min_x + width) as u32);
            assert!(w.x <= x0 && x1 <= w.x + w.width, "{shown:?} in {w:?}");
            assert!(w.y <= 100 && 500 <= w.y + w.height, "{shown:?} in {w:?}");
        }
        // The whole chart fits: no window.
        let shown = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(100.0, 100.0));
        assert_eq!(window((1000, 1000), 2.0, shown, None, limit), None);
    }
}

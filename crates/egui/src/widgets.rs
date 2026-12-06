//! The widgets: [`MonotonicPlot`], [`Chart`] and [`PreparedChart`].

use std::marker::PhantomData;

use renderer::layout::{ChartArea, Rect};
use renderer::monotonic::{MonotonicAppend, MonotonicConfig, MonotonicSource, MonotonicUpdate};
use renderer::{
    ChartId, Config, DataRenderType, ExportOptions, ExportSource, FrameGuard, LogicalColumn,
    MonotonicChartId, MonotonicGroupRef, MonotonicRange, PreparedFrame, Renderer, SeriesConfig,
};

use crate::context::{FiggyContext, WidgetKey};
use crate::input::{self, Events};
use crate::paint::FiggyPaint;
use crate::response::{DataIndex, FiggyResponse};
use crate::slot::{SlotKind, Target, WidgetSlot};
use crate::{Error, ExportScale, FiggyStyle};

/// How far from drawn ink a hover or click still picks it, in egui points.
const PICK_REACH_POINTS: f32 = 6.0;

/// A live plot of monotonic-x lines: telemetry, oscilloscope and sensor
/// views (figgy's monotonic chart, rules M1–M7).
///
/// The plot holds the chart's id, never the samples. The host keeps them
/// and lends them as a [`MonotonicSource`] to each call that reads them:
/// [`Self::set_monotonic`] (the whole data, and the only call that sets the
/// x range or autoscales), [`Self::append_monotonic`] (new samples only; a
/// sliding append scrolls the window), [`Self::show`] (which resizes the
/// chart when the egui rect changed) and [`Self::export_png`]. None of them
/// keeps a reference after it returns.
///
/// ```no_run
/// # fn frame(plot: &mut figgy_egui::MonotonicPlot, ui: &mut egui::Ui, window: &[f32], fresh: &[f32])
/// # -> Result<(), figgy_egui::Error> {
/// use renderer::monotonic::{MonotonicAppend, MonotonicSlices};
/// use renderer::MonotonicGroupRef;
///
/// // New samples scroll the window; the grid continues the last full call.
/// plot.append_monotonic("daq", &MonotonicSlices::new(0.0, 1e-3, &[fresh]), MonotonicAppend::sliding())?;
/// // `show` takes the sources too, for a resize.
/// let channels = [window];
/// let source = MonotonicSlices::new(0.0, 1e-3, &channels);
/// plot.show(ui, &[MonotonicGroupRef::new("daq", &source)]);
/// # Ok(()) }
/// ```
#[derive(Debug)]
pub struct MonotonicPlot {
    ctx: FiggyContext,
    id: MonotonicChartId,
    key: WidgetKey,
    style: Option<FiggyStyle>,
    tooltip: bool,
}

impl MonotonicPlot {
    /// Registers a monotonic chart over `config` and `series`
    /// ([`SeriesConfig::monotonic_line`] for each channel). Its lines draw
    /// nothing until their group's first [`Self::set_monotonic`].
    pub fn new(
        ctx: &FiggyContext,
        config: Config,
        series: Vec<SeriesConfig>,
    ) -> Result<Self, Error> {
        let key = WidgetKey::issue()?;
        let id = ctx.with_state(|state| -> Result<MonotonicChartId, Error> {
            let id = state.renderer.register_monotonic_chart(config, series)?;
            let slot = WidgetSlot::new(SlotKind::Registered(Target::Monotonic(id)));
            state.widgets.insert(key, slot);
            Ok(id)
        })??;
        Ok(Self {
            ctx: ctx.clone(),
            id,
            key,
            style: None,
            tooltip: true,
        })
    }

    /// The chart's id, for the renderer's own monotonic calls through
    /// [`FiggyContext::with_renderer`].
    pub fn id(&self) -> MonotonicChartId {
        self.id
    }

    /// The full call of group `group`: reduces every series of the group
    /// from `source` (its values, `start` and `interval`) and sets the x
    /// range, or fits both axes with [`MonotonicRange::Autoscale`].
    pub fn set_monotonic<S: MonotonicSource + ?Sized>(
        &self,
        group: &str,
        source: &S,
        range: MonotonicRange,
    ) -> Result<MonotonicUpdate, Error> {
        self.ctx
            .with_renderer(|renderer| {
                renderer
                    .monotonic_chart(self.id)?
                    .set_monotonic(group, source, range)
            })?
            .map_err(Error::from)
    }

    /// Appends `new`, the new samples of group `group` only. With
    /// [`MonotonicAppend::sliding`] the window keeps its length and scrolls
    /// by exactly their span.
    pub fn append_monotonic<S: MonotonicSource>(
        &self,
        group: &str,
        new: &S,
        options: MonotonicAppend,
    ) -> Result<MonotonicUpdate, Error> {
        self.ctx
            .with_renderer(|renderer| {
                renderer
                    .monotonic_chart(self.id)?
                    .append_monotonic(group, new, options)
            })?
            .map_err(Error::from)
    }

    /// Edits the document through the monotonic chart's editor: everything
    /// but the x-to-pixel mapping.
    pub fn edit_config<R>(
        &self,
        edit: impl FnOnce(&mut MonotonicConfig<'_>) -> R,
    ) -> Result<R, Error> {
        self.ctx
            .with_renderer(|renderer| renderer.monotonic_chart(self.id)?.edit_config(edit))?
            .map_err(Error::from)
    }

    /// Replaces the series: a style, a channel, a group, series added or
    /// removed.
    pub fn set_series(&self, series: Vec<SeriesConfig>) -> Result<(), Error> {
        self.ctx
            .with_renderer(|renderer| renderer.monotonic_chart(self.id)?.set_series(series))?
            .map_err(Error::from)
    }

    /// The style the plot applies on its next [`Self::show`].
    pub fn set_style(&mut self, style: FiggyStyle) {
        self.style = Some(style);
    }

    /// Shows or hides the hover tooltip (on by default).
    pub fn set_tooltip(&mut self, tooltip: bool) {
        self.tooltip = tooltip;
    }

    /// Draws the plot in the space `ui` has left and handles its input.
    /// `groups` lends every group's source: a resize of the egui rect
    /// reduces from them (M4). Nothing of them is kept.
    pub fn show(&mut self, ui: &mut egui::Ui, groups: &[MonotonicGroupRef<'_>]) -> FiggyResponse {
        show_registered(
            ui,
            Registered {
                ctx: &self.ctx,
                key: self.key,
                target: Target::Monotonic(self.id),
                style: self.style.as_ref(),
                tooltip: self.tooltip,
                groups,
            },
        )
    }

    /// The plot as an [`egui::Widget`], for `ui.add` and `ui.add_sized`.
    /// Read the hovered and selected data with [`Self::show`] instead when
    /// you need them.
    pub fn widget<'a>(&'a mut self, groups: &'a [MonotonicGroupRef<'a>]) -> impl egui::Widget + 'a {
        move |ui: &mut egui::Ui| self.show(ui, groups).response
    }

    /// The selected datum, if any.
    pub fn selected(&self) -> Result<Option<DataIndex>, Error> {
        self.ctx
            .with_renderer(|renderer| selected(renderer, Target::Monotonic(self.id)))?
    }

    /// The plot as a PNG at `scale`. `groups` lends the sources: an export
    /// at another mapping than the screen's reduces from them for the
    /// export only.
    pub fn export_png(
        &self,
        scale: ExportScale,
        groups: &[MonotonicGroupRef<'_>],
    ) -> Result<Vec<u8>, Error> {
        let pixels_per_point = self.pixels_per_point()?;
        self.ctx
            .with_renderer(|renderer| {
                renderer.export_png_blocking(
                    ExportSource::Monotonic {
                        chart: self.id,
                        monotonic: groups,
                    },
                    ExportOptions::document(scale.renderer_scale(pixels_per_point)),
                )
            })?
            .map_err(Error::from)
    }

    fn pixels_per_point(&self) -> Result<f32, Error> {
        self.ctx
            .with_slot(self.key, |_, slot| slot.pixels_per_point)
    }

    /// Removes the plot's chart, its envelopes and its registry entry.
    pub fn remove(self) -> Result<(), Error> {
        let (ctx, id, key) = (self.ctx, self.id, self.key);
        ctx.with_state(|state| {
            state.widgets.remove(&key);
            state.renderer.monotonic_chart(id)?.remove()
        })?
        .map_err(Error::from)
    }
}

/// A registered chart of line and scatter (`Xy`), category bar and heatmap
/// (`Field`) series.
///
/// Data enters only through columns registered with
/// [`FiggyContext::add_column`] (or any `ColumnSource` registration through
/// [`FiggyContext::with_renderer`]); the series name them. The widget holds
/// the chart's id, never data. Other series kinds go through
/// [`PreparedChart`], and monotonic lines through [`MonotonicPlot`].
#[derive(Debug)]
pub struct Chart {
    ctx: FiggyContext,
    id: ChartId,
    key: WidgetKey,
    style: Option<FiggyStyle>,
    tooltip: bool,
}

impl Chart {
    /// Registers a chart over `config` and `series`. A new chart's config
    /// (`LayoutState::Fitted`) has its axis ranges and layout fitted to the
    /// data (`Renderer::register_chart`).
    ///
    /// Refused with [`Error::UnsupportedSeries`] for a series that is not
    /// an `Xy`, category bar or `Field` series, and with
    /// [`Error::StreamedSource`] for a series that reads a streamed column.
    pub fn new(
        ctx: &FiggyContext,
        config: Config,
        series: Vec<SeriesConfig>,
    ) -> Result<Self, Error> {
        let key = WidgetKey::issue()?;
        let id = ctx.with_state(|state| -> Result<ChartId, Error> {
            check_series(&state.renderer, &series)?;
            let id = state.renderer.register_chart(config, series)?;
            let slot = WidgetSlot::new(SlotKind::Registered(Target::Chart(id)));
            state.widgets.insert(key, slot);
            Ok(id)
        })??;
        Ok(Self {
            ctx: ctx.clone(),
            id,
            key,
            style: None,
            tooltip: true,
        })
    }

    /// The chart's id, for the renderer's chart calls through
    /// [`FiggyContext::with_renderer`] (`renderer.chart_mut(id)`).
    pub fn id(&self) -> ChartId {
        self.id
    }

    /// Replaces the document.
    pub fn set_config(&self, config: Config) -> Result<(), Error> {
        self.ctx
            .with_renderer(|renderer| renderer.chart_mut(self.id)?.set_config(config))?
            .map_err(Error::from)
    }

    /// Replaces the series, refused as [`Self::new`] refuses them.
    pub fn set_series(&self, series: Vec<SeriesConfig>) -> Result<(), Error> {
        self.ctx.with_renderer(|renderer| {
            check_series(renderer, &series)?;
            renderer
                .chart_mut(self.id)?
                .set_series(series)
                .map_err(Error::from)
        })?
    }

    /// The style the chart applies on its next [`Self::show`].
    pub fn set_style(&mut self, style: FiggyStyle) {
        self.style = Some(style);
    }

    /// Shows or hides the hover tooltip (on by default).
    pub fn set_tooltip(&mut self, tooltip: bool) {
        self.tooltip = tooltip;
    }

    /// Draws the chart in the space `ui` has left and handles its input.
    pub fn show(&mut self, ui: &mut egui::Ui) -> FiggyResponse {
        show_registered(
            ui,
            Registered {
                ctx: &self.ctx,
                key: self.key,
                target: Target::Chart(self.id),
                style: self.style.as_ref(),
                tooltip: self.tooltip,
                groups: &[],
            },
        )
    }

    /// The selected datum, if any.
    pub fn selected(&self) -> Result<Option<DataIndex>, Error> {
        self.ctx
            .with_renderer(|renderer| selected(renderer, Target::Chart(self.id)))?
    }

    /// The chart as a PNG at `scale`.
    pub fn export_png(&self, scale: ExportScale) -> Result<Vec<u8>, Error> {
        let pixels_per_point = self
            .ctx
            .with_slot(self.key, |_, slot| slot.pixels_per_point)?;
        self.ctx
            .with_renderer(|renderer| {
                renderer.export_png_blocking(
                    ExportSource::Registered(self.id),
                    ExportOptions::document(scale.renderer_scale(pixels_per_point)),
                )
            })?
            .map_err(Error::from)
    }

    /// Removes the chart and its registry entry. Its columns stay
    /// registered.
    pub fn remove(self) -> Result<(), Error> {
        let (ctx, id, key) = (self.ctx, self.id, self.key);
        ctx.with_state(|state| {
            state.widgets.remove(&key);
            state.renderer.chart_mut(id)?.remove()
        })?
        .map_err(Error::from)
    }
}

impl egui::Widget for &mut Chart {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        self.show(ui).response
    }
}

/// A chart the host prepares itself, for the escape hatch
/// [`PreparedChart`].
///
/// `prepare` runs inside the widget's paint callback, in a frame guard the
/// widget opens and closes around it: prepare the chart into `panel_px`
/// (the widget's rect in the target's physical pixels) and return the
/// token. The widget records it in its paint.
pub trait PrepareChart: Send + Sync + 'static {
    /// Prepares this frame's draw of the chart at `panel_px`.
    fn prepare(
        &mut self,
        frame: &mut FrameGuard<'_>,
        panel_px: Rect,
    ) -> renderer::Result<PreparedFrame>;
}

/// The escape hatch: a widget that paints any chart the host prepares
/// itself through [`PrepareChart`], such as a polar, ternary or 3D chart,
/// a radial chart or a streamed display.
///
/// The host owns that chart and its interactions: [`Self::with`] lends the
/// preparer and the renderer, and [`Self::show`]'s response carries the
/// pointer in egui points (multiply by `pixels_per_point` for the chart's
/// physical pixels).
pub struct PreparedChart<T: PrepareChart> {
    ctx: FiggyContext,
    key: WidgetKey,
    _preparer: PhantomData<fn() -> T>,
}

impl<T: PrepareChart> std::fmt::Debug for PreparedChart<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreparedChart")
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

impl<T: PrepareChart> PreparedChart<T> {
    /// Registers `preparer` as a widget.
    pub fn new(ctx: &FiggyContext, preparer: T) -> Result<Self, Error> {
        let key = WidgetKey::issue()?;
        ctx.with_state(|state| {
            let slot = WidgetSlot::new(SlotKind::Prepared(Box::new(preparer)));
            state.widgets.insert(key, slot);
        })?;
        Ok(Self {
            ctx: ctx.clone(),
            key,
            _preparer: PhantomData,
        })
    }

    /// Runs `f` with the preparer and the renderer.
    pub fn with<R>(&self, f: impl FnOnce(&mut T, &mut Renderer) -> R) -> Result<R, Error> {
        self.ctx
            .with_slot(self.key, |renderer, slot| match &mut slot.kind {
                SlotKind::Prepared(preparer) => preparer
                    .as_any_mut()
                    .downcast_mut::<T>()
                    .map(|preparer| f(preparer, renderer))
                    .ok_or(Error::UnknownWidget),
                SlotKind::Registered(_) => Err(Error::UnknownWidget),
            })?
    }

    /// The rect of the last [`Self::show`] in the target's physical pixels.
    pub fn panel_px(&self) -> Result<Rect, Error> {
        self.ctx.with_slot(self.key, |_, slot| slot.panel_px)
    }

    /// Draws the chart in the space `ui` has left.
    pub fn show(&mut self, ui: &mut egui::Ui) -> FiggyResponse {
        let pixels_per_point = ui.ctx().pixels_per_point();
        let (rect, response) =
            ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        let panel = panel_px(rect, pixels_per_point);
        let error = self
            .ctx
            .with_slot(self.key, |_, slot| {
                slot.panel_px = panel;
                slot.pixels_per_point = pixels_per_point;
                slot.prepare_error.take()
            })
            .map_or_else(Some, |error| error.map(Error::Figgy));
        ui.painter().add(egui_wgpu::Callback::new_paint_callback(
            rect,
            FiggyPaint { key: self.key },
        ));
        FiggyResponse {
            response,
            hovered: None,
            selected: None,
            error,
        }
    }

    /// Removes the widget and returns its preparer.
    pub fn remove(self) -> Result<(), Error> {
        let (ctx, key) = (self.ctx, self.key);
        ctx.with_state(|state| {
            state.widgets.remove(&key);
        })
    }
}

/// What [`show_registered`] draws.
struct Registered<'a> {
    ctx: &'a FiggyContext,
    key: WidgetKey,
    target: Target,
    style: Option<&'a FiggyStyle>,
    tooltip: bool,
    groups: &'a [MonotonicGroupRef<'a>],
}

/// The shared `show` of [`Chart`] and [`MonotonicPlot`]: allocate the
/// rect, place the chart on it, apply the style, map the input, and add
/// the paint callback.
fn show_registered(ui: &mut egui::Ui, widget: Registered<'_>) -> FiggyResponse {
    let pixels_per_point = ui.ctx().pixels_per_point();
    let (rect, mut response) =
        ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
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
    let events = gather(ui, &response, rect, pixels_per_point);
    let panel = panel_px(rect, pixels_per_point);
    let mut repaint = false;
    let result = widget.ctx.with_slot(widget.key, |renderer, slot| {
        slot.pixels_per_point = pixels_per_point;
        slot.panel_px = panel;
        let error = slot.prepare_error.take().map(Error::Figgy);
        let updated = update(renderer, slot, &widget, panel, pixels_per_point, &events);
        // Without a token the widget draws nothing this frame: ask for the
        // next one, whose prepare issues it.
        repaint = slot.prepared.is_none() || matches!(updated, Ok(true));
        let hovered = slot.pointer.hovered.as_ref().map(DataIndex::from_picked);
        let tooltip = hovered
            .as_ref()
            .filter(|_| widget.tooltip)
            .map(|hovered| tooltip_text(renderer, widget.target, hovered));
        let selected = selected(renderer, widget.target);
        (error.or(updated.err()), hovered, tooltip, selected)
    });
    let (error, hovered, tooltip, selected) = match result {
        Ok((error, hovered, tooltip, selected)) => match selected {
            Ok(selected) => (error, hovered, tooltip, selected),
            Err(selected_error) => (error.or(Some(selected_error)), hovered, tooltip, None),
        },
        Err(error) => (Some(error), None, None, None),
    };
    if repaint {
        ui.ctx().request_repaint();
    }
    if let Some(text) = tooltip {
        response = response.on_hover_text_at_pointer(text);
    }
    ui.painter().add(egui_wgpu::Callback::new_paint_callback(
        rect,
        FiggyPaint { key: widget.key },
    ));
    FiggyResponse {
        response,
        hovered,
        selected,
        error,
    }
}

/// Places the chart on `panel`, applies a changed style and maps the input.
/// `true` when the widget should draw again (a pick is pending).
fn update(
    renderer: &mut Renderer,
    slot: &mut WidgetSlot,
    widget: &Registered<'_>,
    panel: Rect,
    pixels_per_point: f32,
    events: &Events,
) -> Result<bool, Error> {
    let target = widget.target;
    // The style first: a monotonic plot fits its layout after it, at the
    // placement below.
    let restyled = match widget.style {
        Some(style)
            if slot
                .applied_style
                .as_ref()
                .is_none_or(|(applied, ppp)| applied != style || *ppp != pixels_per_point) =>
        {
            apply_style(renderer, target, style, pixels_per_point)?;
            slot.applied_style = Some((style.clone(), pixels_per_point));
            true
        }
        _ => false,
    };
    let placed = target.config(renderer)?.chart_area.0 == panel;
    match target {
        Target::Chart(id) => {
            if !placed {
                let mut config = renderer.chart(id)?.config().clone();
                place(&mut config, panel);
                renderer.chart_mut(id)?.set_config(config)?;
            }
        }
        Target::Monotonic(id) => {
            let mut chart = renderer.monotonic_chart(id)?;
            if !placed {
                // The rect moved or resized: a resize with every group's
                // source (M1, M4), then the layout fitted to the labels.
                chart.resize(panel, None, None, widget.groups)?;
            }
            if !placed || restyled {
                chart.fit_layout(widget.groups)?;
            }
        }
    }
    let outcome = input::handle(renderer, slot, events)?;
    if let (Some(plot), Target::Monotonic(id)) = (outcome.plot_resize, target) {
        renderer
            .monotonic_chart(id)?
            .resize(panel, Some(plot), None, widget.groups)?;
    }
    Ok(outcome.repaint)
}

/// The chart area moved to `panel`, with the parent's insets followed.
fn place(config: &mut Config, panel: Rect) {
    let before = config.has_insets().then(|| config.clone());
    config.chart_area = ChartArea(panel);
    if let Some(before) = before {
        config.follow_parent_areas(&before, None);
    }
}

fn apply_style(
    renderer: &mut Renderer,
    target: Target,
    style: &FiggyStyle,
    pixels_per_point: f32,
) -> Result<(), Error> {
    let mut config = target.config(renderer)?.clone();
    let mut series = target.series(renderer)?.to_vec();
    style.apply(&mut config, &mut series, pixels_per_point)?;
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

/// `styled` with the x-to-pixel mapping of `current`: its chart area, its
/// x axes' ranges and scales, and margins that leave the plot where it is.
fn keep_mapping(current: &Config, styled: &mut Config) {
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
fn selected(renderer: &Renderer, target: Target) -> Result<Option<DataIndex>, Error> {
    Ok(target
        .config(renderer)?
        .picked_data
        .as_ref()
        .and_then(|picked| picked.refs.first())
        .map(DataIndex::from_ref))
}

/// The hover tooltip: the series' id and the datum's index, and a
/// monotonic sample's kept `(x, y)`.
fn tooltip_text(renderer: &Renderer, target: Target, hovered: &DataIndex) -> String {
    let series_id = hovered.series_id();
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
            format!("{series_id} #{index}\nx = {x}\ny = {y}")
        }
        (DataIndex::Point { index, .. } | DataIndex::Bin { index, .. }, None)
        | (DataIndex::ValueLabel { index, .. }, _) => format!("{series_id} #{index}"),
        (DataIndex::Cell { x, y, .. }, _) => format!("{series_id} [{x}, {y}]"),
        (DataIndex::ContourLevel { level, .. }, _) => format!("{series_id} level {level}"),
        _ => series_id.to_owned(),
    }
}

/// Refuses a series [`Chart`] does not draw, or one that reads a streamed
/// column (rule 8).
fn check_series(renderer: &Renderer, series: &[SeriesConfig]) -> Result<(), Error> {
    for item in series {
        if !matches!(
            item.render_type,
            DataRenderType::Xy(_) | DataRenderType::Field(_) | DataRenderType::CategoryBars(_)
        ) {
            return Err(Error::UnsupportedSeries {
                series_id: item.series_id.clone(),
            });
        }
        for column in [
            Some(&item.x_column),
            Some(&item.y_column),
            item.z_column.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            if let Some(LogicalColumn::Streamed(_)) = renderer.logical_column(column) {
                return Err(Error::StreamedSource {
                    series_id: item.series_id.clone(),
                    column: column.clone(),
                });
            }
        }
    }
    Ok(())
}

/// `rect` in the target's physical pixels.
fn panel_px(rect: egui::Rect, pixels_per_point: f32) -> Rect {
    let x0 = (rect.min.x * pixels_per_point).round().max(0.0);
    let y0 = (rect.min.y * pixels_per_point).round().max(0.0);
    let x1 = (rect.max.x * pixels_per_point).round().max(x0 + 1.0);
    let y1 = (rect.max.y * pixels_per_point).round().max(y0 + 1.0);
    Rect {
        x: x0 as u32,
        y: y0 as u32,
        width: (x1 - x0) as u32,
        height: (y1 - y0) as u32,
    }
}

/// The frame's input over the widget, in physical pixels.
fn gather(
    ui: &egui::Ui,
    response: &egui::Response,
    rect: egui::Rect,
    pixels_per_point: f32,
) -> Events {
    let px = |pos: egui::Pos2| [pos.x * pixels_per_point, pos.y * pixels_per_point];
    // Read from the response before `ui.input` locks the context: the
    // response reads it too.
    let focused = response.has_focus();
    let hovered = response.hovered();
    let hover = response.hover_pos().map(px);
    ui.input(|input| {
        let pointer = &input.pointer;
        let press = pointer
            .primary_pressed()
            .then(|| pointer.press_origin())
            .flatten()
            .filter(|origin| hovered && rect.contains(*origin))
            .map(px);
        let delta = pointer.delta();
        let key = |key: egui::Key| focused && input.key_pressed(key);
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
            hover,
            step,
            escape: key(egui::Key::Escape),
            snap_modifier: input.modifiers.alt,
            reach_px: PICK_REACH_POINTS * pixels_per_point,
        }
    })
}

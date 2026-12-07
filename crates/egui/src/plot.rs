//! [`Plot`]: the general plot, used as egui_plot's `Plot` is.

use std::hash::Hash;

use renderer::layout::Rect;
use renderer::{ExportOptions, ExportSource, LayoutState, Renderer, SeriesConfig};

use crate::annotations::{self, Arrows, HLine, Mark, Note, Span, Text, VLine};
use crate::items::{BarChart, Heatmap, Histogram, Item, Line, Points};
use crate::options::{Options, plot_builders};
use crate::response::{PlotBounds, PlotResponse};
use crate::shell::{self, Frame, PlotKind};
use crate::slot::{ColumnGeneration, Target, WidgetSlot};
use crate::{Error, ExportScale, FiggyContext};

/// A plot of lines, points, bars and heatmaps, drawn by figgy.
///
/// Used as egui_plot's `Plot` is: build it every frame, add the items in
/// `show`'s closure, and read the [`PlotResponse`]. The plot's state (its
/// bounds, selection and hidden items) lives in egui's memory under its id,
/// and its chart and GPU columns in the figgy context; the host keeps no
/// handle.
///
/// ```no_run
/// # fn ui(ui: &mut egui::Ui, xs: &[f64], ys: &[f64], revision: u64) {
/// use egui_figure::{Legend, Line, Plot};
///
/// let response = Plot::new("signal")
///     .legend(Legend::default())
///     .x_axis_label("t [s]")
///     .show(ui, |plot_ui| {
///         plot_ui.line(Line::new("signal", xs, ys).width(2.0).revision(revision));
///     });
/// if let Some(hovered) = &response.hovered {
///     ui.label(format!("{hovered:?}"));
/// }
/// # }
/// ```
///
/// Built in, as in egui_plot: drag to pan, scroll to pan, Ctrl + scroll or
/// a pinch to zoom, a secondary-button drag to zoom to a box, a double
/// click to reset, a click on a legend entry to hide or show its item, and
/// linked axes and cursors. figgy adds on top: the hover pick and its
/// tooltip, click selection, the arrow keys stepping the selection, the
/// picked highlight, and dragging the title, legend, axes and labels.
#[derive(Clone, Debug)]
pub struct Plot {
    id: egui::Id,
    pub(crate) options: Options,
}

plot_builders!(Plot);

impl Plot {
    /// A plot with the id `id_salt` (unique among the app's plots).
    pub fn new(id_salt: impl Hash + std::fmt::Debug) -> Self {
        Self {
            id: egui::Id::unique(id_salt),
            options: Options::default(),
        }
    }

    /// The plot's id, for [`export_png`] and
    /// [`FiggyContext::forget`].
    pub fn id(&self) -> egui::Id {
        self.id
    }

    /// Shows the plot with the items `build` adds.
    pub fn show<'a, R>(
        self,
        ui: &mut egui::Ui,
        build: impl FnOnce(&mut PlotUi<'a>) -> R,
    ) -> PlotResponse<R> {
        let mut plot_ui = PlotUi {
            items: Vec::new(),
            marks: Vec::new(),
        };
        let inner = build(&mut plot_ui);
        let mut kind = General {
            items: plot_ui.items,
            marks: plot_ui.marks,
            created: false,
        };
        shell::show(ui, self.id, &self.options, &mut kind, inner)
    }
}

/// The items of one frame of a [`Plot`].
pub struct PlotUi<'a> {
    /// The frame's items, in drawing and legend order.
    items: Vec<Item<'a>>,
    /// The frame's annotations, in drawing order.
    marks: Vec<Mark<'a>>,
}

impl<'a> PlotUi<'a> {
    /// Adds a line.
    pub fn line(&mut self, line: Line<'a>) {
        self.items.push(Item::Line(line));
    }

    /// Adds markers.
    pub fn points(&mut self, points: Points<'a>) {
        self.items.push(Item::Points(points));
    }

    /// Adds a bar chart.
    pub fn bar_chart(&mut self, bars: BarChart<'a>) {
        self.items.push(Item::Bars(bars));
    }

    /// Adds a histogram of host-binned data.
    pub fn histogram(&mut self, histogram: Histogram<'a>) {
        self.items.push(Item::Histogram(histogram));
    }

    /// Adds a heatmap.
    pub fn heatmap(&mut self, heatmap: Heatmap<'a>) {
        self.items.push(Item::Heatmap(heatmap));
    }

    /// Adds text at a data position.
    pub fn text(&mut self, text: Text) {
        self.marks.push(Mark::Text(text));
    }

    /// Adds a boxed note.
    pub fn note(&mut self, note: Note) {
        self.marks.push(Mark::Note(note));
    }

    /// Adds a horizontal line.
    pub fn hline(&mut self, line: HLine) {
        self.marks.push(Mark::HLine(line));
    }

    /// Adds a vertical line.
    pub fn vline(&mut self, line: VLine) {
        self.marks.push(Mark::VLine(line));
    }

    /// Adds a shaded span.
    pub fn span(&mut self, span: Span) {
        self.marks.push(Mark::Span(span));
    }

    /// Adds arrows.
    pub fn arrows(&mut self, arrows: Arrows<'a>) {
        self.marks.push(Mark::Arrows(arrows));
    }
}

/// A general plot's frame.
struct General<'a> {
    items: Vec<Item<'a>>,
    marks: Vec<Mark<'a>>,
    /// The chart was registered this frame, with the columns uploaded.
    created: bool,
}

/// The internal id of an item's column: never shown to the host.
fn column_id(plot: egui::Id, index: usize, role: crate::items::Role) -> String {
    format!("egui_figure/{:016x}/{index}/{role}", plot.value())
}

impl General<'_> {
    /// The document and the visible series, written from the builders and
    /// items over `base`.
    fn document(
        &self,
        base: renderer::Config,
        frame: &Frame<'_>,
    ) -> (renderer::Config, Vec<SeriesConfig>) {
        let mut config = base;
        let all: Vec<(SeriesConfig, bool)> = self
            .items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let series = item.series(index, frame.pixels_per_point, |role| {
                    column_id(frame.id, index, role)
                });
                let hidden = frame.hidden.iter().any(|name| name == item.name());
                (series, hidden)
            })
            .collect();
        // Bars run along the first bar chart's categories; a heatmap reads
        // its colour bar.
        let bars = self.items.iter().find_map(|item| match item {
            Item::Bars(bars) => Some(bars),
            _ => None,
        });
        config.bottom_x.categories = bars.map(|bars| {
            let names: Vec<renderer::config::Category> = (0..bars.values.len())
                .map(|i| {
                    let name = bars
                        .categories
                        .as_ref()
                        .and_then(|names| names.get(i).cloned())
                        .unwrap_or_else(|| i.to_string());
                    renderer::config::Category::new(format!("c{i}"), name)
                })
                .collect();
            names.into()
        });
        if let Some(width) = bars.and_then(|bars| bars.width) {
            config.set_bar_groups(Some(
                renderer::data_config::BarGroups::new().with_group_width(width),
            ));
        }
        let heatmap = self.items.iter().find_map(|item| match item {
            Item::Heatmap(heatmap) => Some(heatmap),
            _ => None,
        });
        if let Some(heatmap) = heatmap {
            let mut colorbar = config
                .colorbar
                .take()
                .unwrap_or_else(renderer::default::default_colorbar_options);
            if let Some(map) = &heatmap.colormap {
                colorbar.colormap = map.clone();
            }
            config.colorbar = Some(colorbar);
        }
        shell::write_chrome(&mut config, frame.options, &all);
        let series = all
            .into_iter()
            .filter(|(_, hidden)| !hidden)
            .map(|(series, _)| series)
            .collect();
        (config, series)
    }

    /// Uploads each column whose generation changed. `true` when one did.
    fn upload(
        &self,
        renderer: &mut Renderer,
        slot: Option<&mut WidgetSlot>,
        plot: egui::Id,
    ) -> Result<bool, Error> {
        let mut uploaded = false;
        let mut fresh = Vec::new();
        let columns = slot.map(|slot| &mut slot.columns);
        let mut error = None;
        for (index, item) in self.items.iter().enumerate() {
            let revision = item.revision();
            item.for_each_column(|role, source| {
                if error.is_some() {
                    return;
                }
                let id = column_id(plot, index, role);
                let generation = ColumnGeneration {
                    revision,
                    len: source.len(),
                };
                let known = columns
                    .as_ref()
                    .and_then(|columns| columns.get(&id))
                    .copied();
                if known == Some(generation) {
                    return;
                }
                match renderer.upsert_column(id.as_str(), source) {
                    Ok(_) => {
                        uploaded = true;
                        fresh.push((id, generation));
                    }
                    Err(e) => error = Some(e),
                }
            });
        }
        if let Some(error) = error {
            return Err(error.into());
        }
        if let Some(columns) = columns {
            columns.extend(fresh);
        }
        Ok(uploaded)
    }
}

impl PlotKind for General<'_> {
    fn create(&mut self, renderer: &mut Renderer, frame: &Frame<'_>) -> Result<Target, Error> {
        // The first upload is recorded by the first `sync`, which finds the
        // columns unchanged only if their generations were kept: keep them
        // by uploading here and again in `sync` only when they differ.
        self.upload(renderer, None, frame.id)?;
        let mut base = renderer::default::default_config();
        base.layout_state = LayoutState::Fitted;
        base.chart_area = renderer::layout::ChartArea(frame.panel);
        let (config, series) = self.document(base, frame);
        let id = renderer.register_chart(config, series)?;
        self.created = true;
        Ok(Target::Chart(id))
    }

    fn sync(
        &mut self,
        renderer: &mut Renderer,
        slot: &mut WidgetSlot,
        frame: &Frame<'_>,
    ) -> Result<(), Error> {
        let Target::Chart(id) = slot.target else {
            return Err(Error::UnknownWidget);
        };
        if self.created {
            // The columns `create` uploaded: record their generations.
            for (index, item) in self.items.iter().enumerate() {
                let revision = item.revision();
                item.for_each_column(|role, source| {
                    slot.columns.insert(
                        column_id(frame.id, index, role),
                        ColumnGeneration {
                            revision,
                            len: source.len(),
                        },
                    );
                });
            }
            slot.data_generation += 1;
        } else if self.upload(renderer, Some(slot), frame.id)? {
            slot.data_generation += 1;
        }
        let spec = shell::fingerprint(|hasher| {
            shell::hash_frame(frame, hasher);
            self.items.len().hash(hasher);
            for item in &self.items {
                item.hash_style(hasher);
            }
        });
        let placed = renderer.chart(id)?.config().chart_area.0 == frame.panel;
        if slot.spec != Some(spec) || !placed {
            let mut base = renderer.chart(id)?.config().clone();
            shell::place(&mut base, frame.panel);
            let (config, series) = self.document(base, frame);
            renderer.chart_mut(id)?.set_state(config, series)?;
            if slot.spec != Some(spec) {
                slot.applied_style = None;
            }
            slot.spec = Some(spec);
        }
        let mut restyled = false;
        if let Some(style) = &frame.options.style
            && slot
                .applied_style
                .as_ref()
                .is_none_or(|(applied, ppp)| applied != style || *ppp != frame.pixels_per_point)
        {
            shell::apply_style(renderer, Target::Chart(id), style, frame.pixels_per_point)?;
            slot.applied_style = Some((style.clone(), frame.pixels_per_point));
            restyled = true;
        }
        // The annotations, written after the style so they take its text
        // colour and font. A user's drag stays until the host changes them.
        let marks = shell::fingerprint(|hasher| {
            self.marks.len().hash(hasher);
            for mark in &self.marks {
                mark.hash(hasher);
            }
            frame.pixels_per_point.to_bits().hash(hasher);
        });
        if slot.annotations != Some(marks) || restyled {
            let mut config = renderer.chart(id)?.config().clone();
            annotations::write_layer(&mut config, &self.marks, frame.pixels_per_point);
            renderer.chart_mut(id)?.set_config(config)?;
            slot.annotations = Some(marks);
            slot.pointer.selected_annotation = None;
        }
        Ok(())
    }

    fn auto_fit(&mut self, renderer: &mut Renderer, slot: &mut WidgetSlot) -> Result<(), Error> {
        let Target::Chart(id) = slot.target else {
            return Err(Error::UnknownWidget);
        };
        if renderer.chart(id)?.series().is_empty() {
            return Ok(());
        }
        // The fit reduces the columns on the GPU: its engine is created on
        // the first fit and kept.
        renderer.ensure_errorbar_extent_engine_blocking()?;
        let ticket = renderer.chart(id)?.begin_auto_fit_all(0.05)?;
        let resolved = ticket.resolve_blocking().map_err(Error::Extent)?;
        renderer.commit_auto_fit_all(resolved)?;
        Ok(())
    }

    fn set_bounds(
        &mut self,
        renderer: &mut Renderer,
        slot: &mut WidgetSlot,
        bounds: PlotBounds,
    ) -> Result<(), Error> {
        let Target::Chart(id) = slot.target else {
            return Err(Error::UnknownWidget);
        };
        let mut view = renderer.chart(id)?.view_state();
        view.bottom_x.min = bounds.min[0];
        view.bottom_x.max = bounds.max[0];
        view.left_y.min = bounds.min[1];
        view.left_y.max = bounds.max[1];
        renderer.chart_mut(id)?.set_view_state(view)?;
        Ok(())
    }

    fn resize_plot(
        &mut self,
        _renderer: &mut Renderer,
        _target: Target,
        _panel: Rect,
        _plot: Rect,
    ) -> Result<(), Error> {
        // A general chart's plot-area resize was applied by the drag.
        Ok(())
    }

    fn item_names(&self) -> Vec<&str> {
        self.items.iter().map(Item::name).collect()
    }
}

/// The plot `plot` (a [`PlotResponse::id`]) as a PNG at `scale`, as it was
/// last shown.
pub fn export_png(
    ctx: &egui::Context,
    plot: egui::Id,
    scale: ExportScale,
) -> Result<Vec<u8>, Error> {
    let figgy = FiggyContext::get(ctx).ok_or(Error::NotInstalled)?;
    figgy.with_state(|state| {
        let slot = state.widgets.get(&plot).ok_or(Error::UnknownWidget)?;
        let Target::Chart(id) = slot.target else {
            return Err(Error::UnknownWidget);
        };
        let options = ExportOptions::document(scale.renderer_scale(slot.pixels_per_point));
        Ok(state
            .renderer
            .export_png_blocking(ExportSource::Registered(id), options)?)
    })?
}

//! [`Plot`]: the general plot, used as egui_plot's `Plot` is.

use std::hash::Hash;

use renderer::layout::Rect;
use renderer::{ExportSource, LayoutState, Renderer, SeriesConfig};

use crate::annotations::{self, Arrows, HLine, Mark, Note, Span, Text, VLine};
use crate::items::{
    Band, BarChart, BoxPlot, Candles, Heatmap, Histogram, Item, Line, Points, Role, Upload,
};
use crate::options::{Options, plot_builders, rectangular_builders};
use crate::plot3d::View3dSpec;
use crate::polar::PolarSpec;
use crate::response::{PlotBounds, PlotResponse};
use crate::shell::{self, DataExtents, Frame, PlotKind};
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
/// if let Some(hovered) = &response.hovered_data {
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
    id: crate::options::WidgetId,
    pub(crate) options: Options,
}

plot_builders!(Plot);
rectangular_builders!(Plot);

impl Plot {
    /// A plot with the id `id_source` (unique within the
    /// parent `Ui`'s id scope: in a loop, use `ui.push_id` or `.id`).
    pub fn new(id_source: impl Hash + std::fmt::Debug) -> Self {
        Self {
            id: crate::options::WidgetId::new(id_source),
            options: Options::default(),
        }
    }

    /// Sets the widget's id, used as given. Without it, the id is the
    /// id source given to `new` in the parent `Ui`'s id scope, read back from
    /// [`PlotResponse::id`](crate::PlotResponse::id). Set it to know the id
    /// before `show`: for `set_primary_drag`, [`export_png`](crate::export_png)
    /// or [`FiggyContext::forget`](crate::FiggyContext::forget).
    pub fn id(mut self, id: egui::Id) -> Self {
        self.id = self.id.with(id);
        self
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
            edit: None,
        };
        let inner = build(&mut plot_ui);
        let mut kind = General::new(plot_ui.items, plot_ui.marks, None).with_edit(plot_ui.edit);
        shell::show(ui, self.id.resolve(ui), &self.options, &mut kind, inner)
    }
}

/// The items of one frame of a [`Plot`].
pub struct PlotUi<'a> {
    /// The frame's items, in drawing and legend order.
    items: Vec<Item<'a>>,
    /// The frame's annotations, in drawing order.
    marks: Vec<Mark<'a>>,
    /// The host's edit of the document (`configure`).
    edit: Option<crate::options::Edit<'a, renderer::Config>>,
}

crate::options::ui_configure!(PlotUi, renderer::Config, "document");

impl<'a> PlotUi<'a> {
    /// No items yet (a map's plot items).
    #[cfg(feature = "map")]
    pub(crate) fn empty() -> Self {
        Self {
            items: Vec::new(),
            marks: Vec::new(),
            edit: None,
        }
    }

    /// The items, the annotations and the host's edit of the document.
    #[cfg(feature = "map")]
    #[allow(clippy::type_complexity)]
    pub(crate) fn into_parts(
        self,
    ) -> (
        Vec<Item<'a>>,
        Vec<Mark<'a>>,
        Option<crate::options::Edit<'a, renderer::Config>>,
    ) {
        (self.items, self.marks, self.edit)
    }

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

    /// Adds box plots of host summaries.
    pub fn box_plot(&mut self, boxes: BoxPlot<'a>) {
        self.items.push(Item::BoxPlot(boxes));
    }

    /// Adds candlesticks.
    pub fn candles(&mut self, candles: Candles<'a>) {
        self.items.push(Item::Candles(candles));
    }

    /// Adds a band between two lines.
    pub fn band(&mut self, band: Band<'a>) {
        self.items.push(Item::Band(band));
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
pub(crate) struct General<'a> {
    items: Vec<Item<'a>>,
    marks: Vec<Mark<'a>>,
    /// The host's edit of the document (`configure`).
    edit: Option<crate::options::Edit<'a, renderer::Config>>,
    /// The polar axes of a polar plot or radar chart.
    polar: Option<PolarSpec>,
    /// The box and camera of a 3D plot.
    view_3d: Option<View3dSpec>,
    /// The chart was registered this frame, with the columns uploaded.
    created: bool,
    /// The plot's id, from this frame's sync.
    plot: Option<egui::Id>,
    /// The identities of the hidden items, from this frame's sync: their
    /// data takes no part in a fit.
    hidden: Vec<u64>,
    /// The column uploads asked of the renderer this frame.
    attempts: std::cell::Cell<u64>,
    /// Each item's identity (`item_keys`), by index: its columns, summary,
    /// selection and legend-hidden state follow it, not its place in the
    /// list or its label.
    identities: Vec<u64>,
    /// Each item's column key, by index, from its identity
    /// (`resolve_keys`, at the frame's sync).
    keys: Vec<u64>,
    /// The kind-and-name groups whose order shifted this frame (N3): a
    /// pick on one of their items ends.
    shifted: std::collections::HashSet<u64>,
}

/// Each item's identity: its kind, its name and, for items of one kind
/// sharing a name, their order among them. An item removed or moved keeps
/// its identity, so the next item never draws its columns.
fn item_keys(items: &[Item<'_>]) -> Vec<u64> {
    let mut seen: std::collections::HashMap<(std::mem::Discriminant<Item<'_>>, &str), u64> =
        std::collections::HashMap::new();
    items
        .iter()
        .map(|item| {
            let kind = std::mem::discriminant(item);
            if let Some(id) = item.explicit_id() {
                // The host's id: the item's identity whatever its name and
                // place (N2).
                return shell::fingerprint(|hasher| {
                    kind.hash(hasher);
                    id.hash(hasher);
                });
            }
            let nth = seen.entry((kind, item.name())).or_insert(0);
            let key = shell::fingerprint(|hasher| {
                kind.hash(hasher);
                item.name().hash(hasher);
                nth.hash(hasher);
            });
            *nth += 1;
            key
        })
        .collect()
}

/// The group an item without an id is told apart in: its kind and name.
fn name_group(item: &Item<'_>) -> u64 {
    shell::fingerprint(|hasher| {
        std::mem::discriminant(item).hash(hasher);
        item.name().hash(hasher);
    })
}

impl<'a> General<'a> {
    pub(crate) fn new(
        items: Vec<Item<'a>>,
        marks: Vec<Mark<'a>>,
        polar: Option<PolarSpec>,
    ) -> Self {
        let identities = item_keys(&items);
        Self {
            identities,
            keys: Vec::new(),
            shifted: std::collections::HashSet::new(),
            items,
            marks,
            edit: None,
            polar,
            view_3d: None,
            created: false,
            plot: None,
            hidden: Vec::new(),
            attempts: std::cell::Cell::new(0),
        }
    }

    /// The general plot with the host's edit of its document.
    pub(crate) fn with_edit(
        mut self,
        edit: Option<crate::options::Edit<'a, renderer::Config>>,
    ) -> Self {
        self.edit = edit;
        self
    }

    /// The general plot as a 3D plot.
    pub(crate) fn with_view_3d(mut self, view: View3dSpec) -> Self {
        self.view_3d = Some(view);
        self
    }
}

/// The internal id of an item's column, by the item's identity
/// (`item_keys`): never shown to the host.
fn column_id(plot: egui::Id, key: u64, role: crate::items::Role) -> String {
    format!("egui_figure/{:016x}/{key:016x}/{role}", plot.value())
}

/// Removes `columns` from the pool, every one even when one fails: the
/// clean-up of a creation that failed. The first failure is returned, and
/// the caller reports it in place of its own error: memory left in the
/// pool is the graver of the two.
fn remove_columns(
    renderer: &mut Renderer,
    columns: &[(String, ColumnGeneration)],
) -> Result<(), Error> {
    let mut first = Ok(());
    for (column, generation) in columns {
        let removed = generation.kind.remove(renderer, column);
        if first.is_ok() {
            first = removed.map(drop);
        }
    }
    first.map_err(Error::from)
}

impl General<'_> {
    /// Runs the host's edits (`configure`) on the document this frame
    /// wrote: the document's on the document, each item's on its own
    /// series (`item{index}`). The chart area stays the plot's. A refused
    /// edit leaves the document as the plot wrote it and is the frame's
    /// error; the next frame writes the document again, so the edit is
    /// tried, and its error shown, while the host keeps it.
    fn apply_edits(
        &mut self,
        renderer: &mut Renderer,
        slot: &mut WidgetSlot,
        id: renderer::ChartId,
    ) -> Result<(), Error> {
        if self.edit.is_none() && self.items.iter().all(|item| item.edit().is_none()) {
            return Ok(());
        }
        let chart = renderer.chart(id)?;
        let mut config = chart.config().clone();
        // `set_state` takes the series list by value.
        let mut series = chart.series().to_vec();
        if let Some(edit) = self.edit.take() {
            let area = config.chart_area.0;
            edit.apply(&mut config);
            config.chart_area = renderer::layout::ChartArea(area);
        }
        for (index, item) in self.items.iter_mut().enumerate() {
            let Some(edit) = item.take_edit() else {
                continue;
            };
            let own = format!("item{index}");
            if let Some(written) = series.iter_mut().find(|written| written.series_id == own) {
                edit.apply(written);
                // The plot's name for the series stays: its readout, legend
                // toggle and selection find the item by it.
                written.series_id = own;
            }
        }
        if let Err(error) = renderer.chart_mut(id)?.set_state(config, series) {
            slot.spec = None;
            return Err(error.into());
        }
        Ok(())
    }

    /// The extents of the visible items' data on each axis and on the
    /// colour scale, from the pool's statistics of their columns: scalars
    /// the upload computed, no data read. `None` when a column has none
    /// (a record's fields), so the caller fits.
    fn extents(&self, renderer: &Renderer, hidden: &[u64]) -> Option<DataExtents> {
        let plot = self.plot?;
        let mut all = DataExtents::EMPTY;
        let mut known = true;
        for (index, item) in self.items.iter().enumerate() {
            if hidden.contains(&self.identities[index]) || empty(item) {
                continue;
            }
            // An error column widens its axis by its largest error.
            let (mut x, mut y) = (shell::EMPTY_EXTENT, shell::EMPTY_EXTENT);
            let (mut x_error, mut y_error) = (0.0_f64, 0.0_f64);
            item.for_each_upload(|role, upload| {
                // A record's fields and a ragged column have no statistics
                // under the upload's id.
                if !matches!(upload, Upload::Column(_)) {
                    known = false;
                    return;
                }
                let Ok(column) = renderer::Chart::slot_extent(
                    renderer,
                    &column_id(plot, self.keys[index], role),
                ) else {
                    known = false;
                    return;
                };
                let range = [column.min, column.max];
                match (item, role) {
                    (_, Role::X) => x = shell::grown(x, range),
                    (_, Role::Y | Role::Open | Role::Low | Role::High | Role::Lower) => {
                        y = shell::grown(y, range);
                    }
                    (_, Role::XErrors) => x_error = x_error.max(column.max.abs()),
                    (_, Role::YErrors) => y_error = y_error.max(column.max.abs()),
                    (Item::Heatmap(_), Role::Matrix(_)) => {
                        all.color = shell::grown(all.color, range);
                    }
                    (_, Role::Matrix(_)) => {
                        all.z = shell::grown(all.z, range);
                        all.color = shell::grown(all.color, range);
                    }
                    (Item::Points3D(points), Role::Z) => {
                        all.z = shell::grown(all.z, range);
                        if points.colors_by_z() {
                            all.color = shell::grown(all.color, range);
                        }
                    }
                    (_, Role::Z) => all.z = shell::grown(all.z, range),
                    (
                        _,
                        Role::Record | Role::Density(_) | Role::PointPositions | Role::PointValues,
                    ) => {
                        known = false;
                    }
                    // Ragged: returned above.
                    (_, Role::Curve(_)) => known = false,
                }
            });
            all.x = shell::grown(all.x, [x[0] - x_error, x[1] + x_error]);
            all.y = shell::grown(all.y, [y[0] - y_error, y[1] + y_error]);
        }
        known.then_some(all)
    }

    /// Shows `color` on the colour bar (a heatmap's or a surface's cells,
    /// the heights of points coloured by height): a display range the
    /// renderer rounds and ticks, as the axes' fit is. The document is
    /// written only when the range changes.
    fn write_colorbar(
        renderer: &mut Renderer,
        id: renderer::ChartId,
        [min, max]: [f64; 2],
    ) -> Result<(), Error> {
        let current = renderer.chart(id)?.config();
        let Some(before) = current
            .colorbar
            .as_ref()
            .map(|bar| (bar.axis.min, bar.axis.max))
        else {
            return Ok(());
        };
        if min > max {
            return Ok(());
        }
        let mut chart = renderer::Chart::as_given(current.clone());
        chart.auto_fit_colorbar_extent(
            &renderer::FitExtent {
                min,
                max,
                min_positive: None,
            },
            0.0,
        );
        let after = chart
            .config()
            .colorbar
            .as_ref()
            .map(|bar| (bar.axis.min, bar.axis.max));
        if after != Some(before) {
            renderer.chart_mut(id)?.set_config(chart.config().clone())?;
        }
        Ok(())
    }

    /// The document and the visible series, written from the builders and
    /// items over `base`.
    /// `host_ray` is the radius label ray the host's builders asked for
    /// when the document was last written: a ray the user dragged is kept
    /// until the host asks for another.
    fn document(
        &self,
        renderer: &Renderer,
        base: renderer::Config,
        frame: &Frame<'_>,
        host_ray: Option<f64>,
    ) -> (renderer::Config, Vec<SeriesConfig>) {
        let mut config = base;
        // Every series, with whether its item is hidden, and the legend's
        // entries: each item's own (first) series.
        let mut all: Vec<(SeriesConfig, bool)> = Vec::new();
        let mut legend: Vec<(SeriesConfig, bool)> = Vec::new();
        let mut written = Vec::new();
        for (index, item) in self.items.iter().enumerate() {
            if empty(item) {
                continue;
            }
            item.write_series(
                index,
                frame.pixels_per_point,
                |role| column_id(frame.id, self.keys[index], role),
                |role| {
                    renderer::Chart::slot_extent(
                        renderer,
                        &column_id(frame.id, self.keys[index], role),
                    )
                    .ok()
                    .map(|extent| extent.max)
                },
                &mut written,
            );
            let hidden = frame.hidden.contains(&self.identities[index]);
            if let Some(own) = written.first() {
                legend.push((own.clone(), hidden));
            }
            all.extend(written.drain(..).map(|series| (series, hidden)));
        }
        // Bars and boxes run along the first bar or box chart's categories;
        // a heatmap reads its colour bar.
        let categories = first_categories(&self.items);
        config.bottom_x.categories = categories.map(|(count, names)| {
            let names: Vec<renderer::config::Category> = (0..count)
                .map(|i| {
                    let name = names
                        .and_then(|names| names.get(i).cloned())
                        .unwrap_or_else(|| i.to_string());
                    renderer::config::Category::new(format!("c{i}"), name)
                })
                .collect();
            names.into()
        });
        let bars = self.items.iter().find_map(|item| match item {
            Item::Bars(bars) => Some(bars),
            _ => None,
        });
        if let Some(width) = bars.and_then(|bars| bars.width) {
            config.set_bar_groups(Some(
                renderer::data_config::BarGroups::new().with_group_width(width),
            ));
        }
        // A heatmap, a surface or points coloured by height read the
        // colour bar.
        let colormap = self.items.iter().find_map(|item| match item {
            Item::Heatmap(heatmap) => Some(heatmap.colormap.as_ref()),
            Item::Surface(surface) => Some(surface.colormap.as_ref()),
            Item::Points3D(points) if points.colors_by_z() => Some(points.colormap.as_ref()),
            _ => None,
        });
        if let Some(map) = colormap {
            let mut colorbar = config
                .colorbar
                .take()
                .unwrap_or_else(renderer::default::default_colorbar_options);
            if let Some(map) = map {
                colorbar.colormap = map.clone();
            }
            config.colorbar = Some(colorbar);
        } else {
            // Nothing reads a colour bar (points no longer coloured by
            // height, a heatmap removed): it goes (B12).
            config.colorbar = None;
        }
        // A 3D plot's box and camera (the one the user orbited to).
        if let Some(view) = &self.view_3d {
            view.write(&mut config);
        }
        // A polar plot's axes; a radar chart's categories run around them.
        if let Some(polar) = &self.polar {
            if let Some(names) = &polar.categories {
                let names: Vec<renderer::config::Category> = names
                    .iter()
                    .enumerate()
                    .map(|(i, name)| renderer::config::Category::new(format!("c{i}"), name.clone()))
                    .collect();
                config.bottom_x.categories = Some(names.into());
            }
            let current = config.polar().cloned();
            config.set_polar(Some(polar.options(current.as_ref(), host_ray)));
            write_angle_labels(&mut config, polar.angle_labels);
        }
        shell::write_chrome(&mut config, frame.options, &legend);
        let mut series: Vec<SeriesConfig> = all
            .into_iter()
            .filter(|(_, hidden)| !hidden)
            .map(|(series, _)| series)
            .collect();
        // Without a host style, strokes drawn over the plot take the
        // visuals' ink, as the chrome does (`shell::write_ink`).
        if frame.options.style.is_none() {
            frame.ink.write_series_ink(&mut series);
        }
        if self.view_3d.as_ref().is_some_and(|view| view.publication) {
            config.apply_publication_3d(&mut series);
        }
        (config, series)
    }

    /// Uploads each column whose generation changed. `true` when one did.
    /// A record, and a category or cell column that changed its length,
    /// mark the slot `reshaped`: statistics cannot say the bounds still
    /// hold.
    /// Summarises each candle item that would draw narrower than a few
    /// pixels at the view shown, reusing the summary while its data and
    /// level hold.
    fn summarize_candles(
        &mut self,
        renderer: &mut Renderer,
        slot: &mut WidgetSlot,
        id: renderer::ChartId,
    ) -> Result<(), Error> {
        let config = renderer.chart(id)?.config();
        let [min, max] = shell::bounds_of(config).x();
        let width = config
            .data_area()
            .ok()
            .map_or(0.0, |area| f64::from(area.0.width));
        // A data selection on a series whose summary changed names a row
        // of the old summary: it ends, whichever candle series it is on
        // (R1: every changed series counts, not only the last).
        let selected = |series: &str| {
            config.picked_data.as_ref().is_some_and(|selection| {
                selection
                    .refs
                    .iter()
                    .any(|picked| picked.series_id() == series)
            })
        };
        let mut drop_selection = false;
        for (index, item) in self.items.iter_mut().enumerate() {
            let Item::Candles(candles) = item else {
                continue;
            };
            let series = format!("item{index}");
            let was = slot.summaries.get(&series).map(|(key, _)| key.level);
            let level = if candles.summarize {
                // The view's span, but never more than the data's own: data
                // replaced while the view still shows the old, longer one
                // would otherwise merge into a few summary candles at the
                // old scale, and the fit would follow them.
                let span = candles
                    .ohlc()
                    .x_span(candles.slot)
                    .map_or(max - min, |data| data.min(max - min));
                crate::summary::level(candles.slot, f64::from(candles.width), span, width)
            } else {
                0
            };
            if level == 0 {
                slot.summaries.remove(&series);
                candles.summary = None;
                drop_selection |= was.is_some() && selected(&series);
                continue;
            }
            drop_selection |= was != Some(level) && selected(&series);
            let ohlc = candles.ohlc();
            let key = crate::summary::SummaryKey {
                item: self.keys[index],
                revision: candles.revision,
                len: ohlc.len(),
                level,
                slot: candles.slot.to_bits(),
            };
            let summary = match slot.summaries.get(&series) {
                Some((made, summary)) if *made == key => summary.clone(),
                _ => {
                    let summary = ohlc.summarize(candles.slot, level);
                    slot.summaries.insert(series, (key, summary.clone()));
                    summary
                }
            };
            candles.summary = Some(summary);
        }
        if drop_selection {
            let mut config = renderer.chart(id)?.config().clone();
            config.picked_data = None;
            renderer.chart_mut(id)?.set_config(config)?;
        }
        Ok(())
    }

    /// The items' column keys, from their identities (`item_keys`, held in
    /// `self.keys` until now). An identity seen before keeps its key; an
    /// item with an `.id` keeps its identity whatever its name (N2). Items
    /// without an id whose kind-and-name group grew or shrank are told
    /// apart by their order only, which shifted: they upload again (N3).
    fn resolve_keys(&mut self, slot: &mut WidgetSlot, plot: egui::Id) {
        use std::collections::{HashMap, HashSet};
        let identities = &self.identities;
        let mut used: HashSet<u64> = HashSet::new();
        let mut keys = Vec::with_capacity(identities.len());
        for identity in identities {
            // An identity keeps its key. A new identity is a new item and
            // uploads: without an `.id`, a name change is not told from
            // another dataset of the same length and revision (F1).
            let mut key = slot.aliases.get(identity).copied().unwrap_or(*identity);
            // Two items never share columns: a key taken (an old name
            // another item now carries) gives way to a fresh one.
            while !used.insert(key) {
                key = shell::fingerprint(|hasher| (key, 1_u8).hash(hasher));
            }
            keys.push(key);
        }
        let mut counts: HashMap<u64, u32> = HashMap::new();
        for item in self
            .items
            .iter()
            .filter(|item| item.explicit_id().is_none())
        {
            *counts.entry(name_group(item)).or_default() += 1;
        }
        for (item, key) in self.items.iter().zip(&keys) {
            if item.explicit_id().is_some() {
                continue;
            }
            let group = name_group(item);
            if slot.group_counts.contains_key(&group)
                && slot.group_counts.get(&group) != counts.get(&group)
            {
                item.for_each_upload(|role, _| {
                    slot.columns.remove(&column_id(plot, *key, role));
                });
                self.shifted.insert(group);
            }
        }
        slot.group_counts = counts;
        slot.aliases.clear();
        slot.aliases
            .extend(identities.iter().copied().zip(keys.iter().copied()));
        slot.identities.clone_from(identities);
        self.keys = keys;
    }

    fn upload(
        &self,
        renderer: &mut Renderer,
        slot: Option<&mut WidgetSlot>,
        plot: egui::Id,
    ) -> Result<bool, Error> {
        let mut uploaded = false;
        let mut reshaped = false;
        let (columns, mark) = match slot {
            Some(slot) => (Some(&mut slot.columns), Some(&mut slot.reshaped)),
            None => (None, None),
        };
        let mut fresh = Vec::new();
        let mut error = None;
        let mut attempts = 0_u64;
        for (index, item) in self.items.iter().enumerate() {
            if empty(item) {
                continue;
            }
            let revision = item.revision();
            item.for_each_upload(|role, upload| {
                if error.is_some() {
                    return;
                }
                let id = column_id(plot, self.keys[index], role);
                let generation = ColumnGeneration {
                    revision,
                    len: upload.len(),
                    kind: upload.stored(),
                };
                let known = columns
                    .as_ref()
                    .and_then(|columns| columns.get(&id))
                    .copied();
                if known == Some(generation) {
                    return;
                }
                let result = match upload {
                    Upload::Column(source) => renderer.upsert_column(id.as_str(), source).map(drop),
                    Upload::Record(record) => renderer.upsert_record(id.as_str(), record).map(drop),
                    Upload::Ragged(ragged) => renderer.upsert_ragged(id.as_str(), ragged).map(drop),
                    Upload::Tree(tree) => renderer.upsert_tree(id.as_str(), tree).map(drop),
                };
                attempts += 1;
                match result {
                    Ok(()) => {
                        uploaded = true;
                        // A record has no column statistics, and the length
                        // of a category, cell or vertex column is the plot's
                        // shape (its categories, its grid). The length of a
                        // point or line column is only more data.
                        let shaped = matches!(
                            item,
                            Item::Bars(_)
                                | Item::BoxPlot(_)
                                | Item::Heatmap(_)
                                | Item::Surface(_)
                                | Item::Radar(_)
                        );
                        reshaped |= generation.record()
                            || (shaped && known.is_some_and(|known| known.len != generation.len));
                        fresh.push((id, generation));
                    }
                    Err(e) => {
                        error = Some(Error::UploadRefused {
                            item: item.name().to_owned(),
                            reason: e.to_string(),
                        });
                    }
                }
            });
        }
        self.attempts.set(self.attempts.get() + attempts);
        match columns {
            // The columns uploaded before a refusal are the slot's: its
            // release frees them.
            Some(columns) => columns.extend(fresh),
            // A plot being created has no slot to own them yet: a refusal
            // takes back what this call uploaded.
            None if error.is_some() => remove_columns(renderer, &fresh)?,
            None => {}
        }
        if let Some(error) = error {
            return Err(error);
        }
        if let Some(mark) = mark {
            *mark |= reshaped;
        }
        Ok(uploaded)
    }
}

impl PlotKind for General<'_> {
    fn create(&mut self, renderer: &mut Renderer, frame: &Frame<'_>) -> Result<Target, Error> {
        // A new chart's keys are its identities (`resolve_keys` keeps them
        // at the first sync: nothing was keyed before).
        self.keys.clone_from(&self.identities);
        // Candles too narrow to draw are summarised before the first
        // upload, at the panel's width and the data's span: the raw series
        // is never uploaded for a summary (#5).
        let width = f64::from(frame.panel.width);
        for item in &mut self.items {
            if let Item::Candles(candles) = item
                && candles.summarize
                && let Some(span) = candles.ohlc().x_span(candles.slot)
            {
                let level =
                    crate::summary::level(candles.slot, f64::from(candles.width), span, width);
                if level > 0 {
                    candles.summary = Some(candles.ohlc().summarize(candles.slot, level));
                }
            }
        }
        // The first upload is recorded by the first `sync`, which finds the
        // columns unchanged only if their generations were kept: keep them
        // by uploading here and again in `sync` only when they differ.
        self.upload(renderer, None, frame.id)?;
        let mut base = shell::default_config(frame.pixels_per_point);
        base.layout_state = LayoutState::Fitted;
        base.chart_area = renderer::layout::ChartArea(frame.panel);
        shell::leave_data_area(&mut base);
        let (config, series) = self.document(renderer, base, frame, None);
        let id = match renderer.register_chart(config, series) {
            Ok(id) => id,
            Err(error) => {
                // No chart and no slot: the columns go with the refusal.
                let mut uploaded = Vec::new();
                for (index, item) in self.items.iter().enumerate() {
                    if empty(item) {
                        continue;
                    }
                    let revision = item.revision();
                    item.for_each_upload(|role, upload| {
                        uploaded.push((
                            column_id(frame.id, self.keys[index], role),
                            ColumnGeneration {
                                revision,
                                len: upload.len(),
                                kind: upload.stored(),
                            },
                        ));
                    });
                }
                remove_columns(renderer, &uploaded)?;
                return Err(error.into());
            }
        };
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
        self.plot = Some(frame.id);
        frame.hidden.clone_into(&mut self.hidden);
        self.resolve_keys(slot, frame.id);
        if !self.created {
            self.summarize_candles(renderer, slot, id)?;
        }
        if self.created {
            // The columns `create` uploaded: record their generations.
            for (index, item) in self.items.iter().enumerate() {
                if empty(item) {
                    continue;
                }
                let revision = item.revision();
                item.for_each_upload(|role, upload| {
                    slot.columns.insert(
                        column_id(frame.id, self.keys[index], role),
                        ColumnGeneration {
                            revision,
                            len: upload.len(),
                            kind: upload.stored(),
                        },
                    );
                });
            }
            slot.data_generation += 1;
        } else if self.upload(renderer, Some(slot), frame.id)? {
            slot.data_generation += 1;
            // Rows a lasso selected are rows of the old data: dropped, as a
            // pick asked of it is.
            crate::input::clear_region(renderer, slot)?;
            // Other data is under a still pointer: ask the hover again,
            // and drop a pick asked of the old data (B4).
            slot.pointer.hover_stale = true;
            slot.pointer.hover_ticket = None;
        }
        drop_stale_picks(&self.items, &self.keys, &self.shifted, renderer, slot, id)?;
        let spec = shell::fingerprint(|hasher| {
            shell::hash_frame(frame, hasher);
            self.items.len().hash(hasher);
            for item in &self.items {
                item.hash_style(hasher);
                // An item that empties or fills loses or gains its series.
                empty(item).hash(hasher);
                // The host's edit of its series: added, removed or at
                // another revision.
                item.edit().map(|edit| edit.revision).hash(hasher);
                // A violin's scale is its density's maximum: new data
                // writes it again.
                item.scale_revision().hash(hasher);
            }
            self.edit.as_ref().map(|edit| edit.revision).hash(hasher);
            if let Some(polar) = &self.polar {
                polar.hash(hasher);
            }
            if let Some(view) = &self.view_3d {
                view.hash(hasher);
            }
        });
        slot.shape = Some(shell::fingerprint(|hasher| {
            self.keys.hash(hasher);
            for item in &self.items {
                empty(item).hash(hasher);
                // Candles summarised at another level are other candles.
                if let Item::Candles(candles) = item {
                    candles.drawn_slot().to_bits().hash(hasher);
                }
            }
            frame.hidden.hash(hasher);
            if let Some(polar) = &self.polar {
                polar.hash(hasher);
            }
            self.view_3d.is_some().hash(hasher);
        }));
        let placed = renderer.chart(id)?.config().chart_area.0 == frame.panel;
        // A host style removed: the chrome it wrote goes with it. The
        // document is rebuilt from the default one, as a new chart's is,
        // and keeps its view (#619 review, 2).
        // Without a host style, the default chrome is sized for the
        // display: a plot moved to a display of another scale is rebuilt
        // the same way.
        let created_at = *slot.default_scale.get_or_insert(frame.pixels_per_point);
        let unstyled = frame.options.style.is_none()
            && (slot.applied_style.is_some() || created_at != frame.pixels_per_point);
        let rewritten = slot.spec != Some(spec) || !placed || unstyled;
        // Whether this frame wrote the document: the host's edits run
        // after the last write.
        let mut wrote = rewritten;
        if rewritten {
            let view = renderer.chart(id)?.view_state();
            let mut base = if unstyled {
                let mut base = shell::default_config(frame.pixels_per_point);
                base.layout_state = LayoutState::Fitted;
                slot.default_scale = Some(frame.pixels_per_point);
                base
            } else {
                renderer.chart(id)?.config().clone()
            };
            let natural = if unstyled { None } else { slot.natural_margins };
            // Until a roomy size has fitted them, the margins start from
            // the default document's: a plot made short does not keep the
            // halved ones once it has room.
            let start = natural.unwrap_or_else(|| {
                shell::out_margins(&shell::default_config(frame.pixels_per_point))
            });
            let shrunk = shell::place(&mut base, frame.panel, Some(start));
            let (mut config, mut series) = self.document(renderer, base, frame, slot.host_ray);
            // The document's series carry the plot's region selection.
            crate::input::region_highlights(slot.target, &slot.regions, &mut series);
            if !shrunk && natural.is_none() && config.layout_state.is_fitted() {
                // No margins kept from a roomy size yet (the plot was made
                // short, or rebuilt from the default document): fit them
                // now, as registration fits a new chart's, since a state
                // edit keeps the margins it is given.
                let fitted = renderer::Chart::new(config.clone());
                shell::set_out_margins(&mut config, shell::out_margins(fitted.config()));
            }
            renderer.chart_mut(id)?.set_state(config, series)?;
            if !shrunk {
                slot.natural_margins = Some(shell::out_margins(renderer.chart(id)?.config()));
            }
            if unstyled {
                renderer.chart_mut(id)?.set_view_state(view)?;
            }
            slot.host_ray = self.polar.as_ref().map(PolarSpec::host_ray);
            // The items changed: the columns of an item that went (or
            // emptied) are freed now, not when the plot is forgotten (A9).
            let mut live = std::collections::HashSet::new();
            for (index, item) in self.items.iter().enumerate() {
                if !empty(item) {
                    item.for_each_upload(|role, _| {
                        live.insert(column_id(frame.id, self.keys[index], role));
                    });
                }
            }
            let mut freed = Ok(());
            slot.columns.retain(|column, generation| {
                if live.contains(column) {
                    return true;
                }
                let removed = generation.kind.remove(renderer, column);
                if freed.is_ok() {
                    freed = removed.map(drop);
                }
                false
            });
            freed?;
            if slot.spec != Some(spec) || unstyled {
                slot.applied_style = None;
                slot.applied_ink = None;
            }
            slot.spec = Some(spec);
        }
        // Without a host style, the chrome's ink follows egui's mode.
        if frame.options.style.is_none() && slot.applied_ink.as_ref() != Some(frame.ink) {
            shell::write_ink(renderer, Target::Chart(id), frame.ink)?;
            slot.applied_ink = Some(frame.ink.clone());
            wrote = true;
        }
        // A 3D plot's camera: the builder's when it changed (the first
        // show, or the host moved it); the user's orbit otherwise.
        let camera_written = self
            .view_3d
            .as_ref()
            .is_some_and(|view| slot.camera != Some(view.camera()));
        if let Some(view) = &self.view_3d
            && camera_written
        {
            let mut config = renderer.chart(id)?.config().clone();
            config.set_view_3d(Some(view.view(view.camera())));
            renderer.chart_mut(id)?.set_config(config)?;
            slot.camera = Some(view.camera());
            wrote = true;
        }
        let mut restyled = false;
        if let Some(style) = &frame.options.style
            && slot
                .applied_style
                .as_ref()
                .is_none_or(|(applied, ppp)| applied != style || *ppp != frame.pixels_per_point)
        {
            // An item's series are `item{index}` and, for its other
            // series, `item{index}.{part}` (a band's lower edge): all take
            // the item's explicit colour.
            let explicit = |series: &str| {
                let index: usize = series
                    .strip_prefix("item")?
                    .split('.')
                    .next()?
                    .parse()
                    .ok()?;
                self.items.get(index)?.explicit_color()
            };
            shell::apply_style(
                renderer,
                Target::Chart(id),
                style,
                frame.pixels_per_point,
                &explicit,
            )?;
            slot.applied_style = Some((style.clone(), frame.pixels_per_point));
            restyled = true;
            // The style writes its theme's colour map; one the host named
            // on a heatmap, a surface or points coloured by height stays.
            let named = self.items.iter().find_map(|item| match item {
                Item::Heatmap(heatmap) => heatmap.colormap.as_ref(),
                Item::Surface(surface) => surface.colormap.as_ref(),
                Item::Points3D(points) if points.colors_by_z() => points.colormap.as_ref(),
                _ => None,
            });
            if let Some(map) = named {
                let mut config = renderer.chart(id)?.config().clone();
                if let Some(bar) = config.colorbar.as_mut()
                    && bar.colormap != *map
                {
                    bar.colormap = map.clone();
                    renderer.chart_mut(id)?.set_config(config)?;
                }
            }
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
        let changed = slot.annotations != Some(marks);
        if changed || restyled {
            let mut config = renderer.chart(id)?.config().clone();
            if changed {
                annotations::write_layer(
                    &mut config,
                    &self.marks,
                    frame.pixels_per_point,
                    self.polar.is_some() || self.view_3d.is_some(),
                );
                slot.pointer.selected_annotation = None;
            } else {
                // Only the style moved: the new ink and font, where the user
                // left each annotation.
                let placed = std::mem::take(&mut config.annotations.items);
                annotations::write_layer(
                    &mut config,
                    &self.marks,
                    frame.pixels_per_point,
                    self.polar.is_some() || self.view_3d.is_some(),
                );
                annotations::keep_places(&placed, &mut config.annotations.items);
            }
            renderer.chart_mut(id)?.set_config(config)?;
            slot.annotations = Some(marks);
            wrote = true;
        }
        wrote |= restyled;
        if wrote {
            self.apply_edits(renderer, slot, id)?;
        }
        Ok(())
    }

    fn auto_fit(
        &mut self,
        renderer: &mut Renderer,
        slot: &mut WidgetSlot,
        axes: bool,
    ) -> Result<(), Error> {
        let Target::Chart(id) = slot.target else {
            return Err(Error::UnknownWidget);
        };
        if renderer.chart(id)?.series().is_empty() {
            return Ok(());
        }
        if axes {
            // The fit reduces the columns on the GPU: its engine is created
            // on the first fit and kept.
            renderer.ensure_errorbar_extent_engine_blocking()?;
            // Points and lines get a margin around their extent. A field's
            // extent is the outer edges of its cells, which the renderer's
            // fit already takes: a margin would show area that holds no
            // data, so a plot with a heatmap is fitted tight.
            let field = self.items.iter().enumerate().any(|(index, item)| {
                matches!(item, Item::Heatmap(_)) && !self.hidden.contains(&self.identities[index])
            });
            let padding = if field { 0.0 } else { 0.05 };
            let ticket = renderer.chart(id)?.begin_auto_fit_all(padding)?;
            let resolved = ticket
                .resolve_blocking()
                .map_err(|error| Error::Fit(crate::error::RendererError::new(error)))?;
            renderer.commit_auto_fit_all(resolved)?;
            // The renderer's fit leaves an axis alone when the data has no
            // span (one point, equal values) or a magnitude its GPU
            // reduction cannot hold. The pool's statistics name the extent: the axis is fitted to
            // them so the data is in view.
            if self.polar.is_none()
                && self.view_3d.is_none()
                && let Some(extents) = self.extents(renderer, &self.hidden)
            {
                let config = renderer.chart(id)?.config();
                let shown = shell::bounds_of(config);
                let x = if config.bottom_x.categories.is_some() {
                    shown.x()
                } else {
                    cover(shown.x(), extents.x, padding)
                };
                let y = cover(shown.y(), extents.y, padding);
                if x != shown.x() || y != shown.y() {
                    let mut view = renderer.chart(id)?.view_state();
                    [view.bottom_x.min, view.bottom_x.max] = x;
                    [view.left_y.min, view.left_y.max] = y;
                    renderer.chart_mut(id)?.set_view_state(view)?;
                }
            }
        }
        if let Some(extents) = self.extents(renderer, &self.hidden) {
            Self::write_colorbar(renderer, id, extents.color)?;
        }
        // The host's tick spacing on a 3D plot's axes outlasts the fit. The
        // renderer places the colour bar next to the box (#578).
        if let Some(view) = &self.view_3d {
            let mut config = renderer.chart(id)?.config().clone();
            if view.write_spacing(&mut config) {
                renderer.chart_mut(id)?.set_config(config)?;
            }
        }
        if let Some(polar) = &self.polar {
            fit_polar(renderer, id, polar)?;
        }
        Ok(())
    }

    fn data_extents(
        &self,
        renderer: &Renderer,
        frame: &Frame<'_>,
    ) -> Result<Option<DataExtents>, Error> {
        Ok(self.extents(renderer, frame.hidden))
    }

    fn fit_colors(
        &mut self,
        renderer: &mut Renderer,
        slot: &mut WidgetSlot,
        color: [f64; 2],
    ) -> Result<(), Error> {
        let Target::Chart(id) = slot.target else {
            return Err(Error::UnknownWidget);
        };
        Self::write_colorbar(renderer, id, color)
    }

    fn reset(&mut self, renderer: &mut Renderer, slot: &mut WidgetSlot) -> Result<(), Error> {
        // A 3D plot's camera returns to the builder's.
        if self.view_3d.is_some() {
            slot.camera = None;
        }
        // A categorical axis shows every slot again: the fit leaves its
        // window where a zoom or pan put it.
        let Target::Chart(id) = slot.target else {
            return Ok(());
        };
        let config = renderer.chart(id)?.config();
        let windowed = |axis: &renderer::config::AxisOptions| {
            axis.categories.is_some() && axis.category_window.is_some()
        };
        if windowed(&config.bottom_x) || windowed(&config.left_y) {
            let mut config = config.clone();
            config.bottom_x.category_window = None;
            config.left_y.category_window = None;
            renderer.chart_mut(id)?.set_config(config)?;
        }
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
        // A polar plot's zoom moves only the radius: its angle ticks stay.
        if let Some(polar) = &self.polar {
            write_angle_spacing(renderer, id, polar)?;
        }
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

    fn readout(
        &self,
        _renderer: &Renderer,
        _target: Target,
        hovered: &crate::DataIndex,
    ) -> Option<String> {
        // Series ids are `item{index}`, with a suffix for an item's other
        // series (`item0.lower`).
        let index: usize = hovered
            .series_id()
            .strip_prefix("item")?
            .split('.')
            .next()?
            .parse()
            .ok()?;
        self.items
            .get(index)?
            .readout(hovered, self.polar.is_some())
    }

    fn legend_identities(&self) -> Vec<u64> {
        // The legend's rows: an empty item has no series and no entry (B2).
        self.items
            .iter()
            .zip(&self.identities)
            .filter(|(item, _)| !empty(item))
            .map(|(_, identity)| *identity)
            .collect()
    }

    fn upload_key(&self) -> Option<u64> {
        Some(shell::fingerprint(|hasher| {
            for (index, item) in self.items.iter().enumerate() {
                let revision = item.revision();
                item.for_each_upload(|role, upload| {
                    (index, role.to_string(), revision, upload.len()).hash(hasher);
                    upload.stored().hash(hasher);
                });
            }
        }))
    }

    #[cfg(feature = "test-internals")]
    fn upload_attempts(&self) -> u64 {
        // Taken: each upload is counted once.
        self.attempts.replace(0)
    }
}

/// The plot or pie `plot` (a [`PlotResponse::id`]) as a PNG at `scale`,
/// as it was last shown. A [`MonotonicPlot`](crate::MonotonicPlot) exports
/// with its sources through
/// [`MonotonicPlot::export_png`](crate::MonotonicPlot::export_png); its id
/// here is [`Error::ExportNeedsSources`].
/// The PNG is what the screen shows: the same ink, and, where the chart's
/// own background is transparent, the `Ui`'s panel fill the widget was
/// last shown on, not transparency.
pub fn export_png(
    ctx: &egui::Context,
    plot: egui::Id,
    scale: ExportScale,
) -> Result<Vec<u8>, Error> {
    if let Some(png) = crate::pie::export_png(ctx, plot, scale) {
        return png;
    }
    export_chart(
        ctx,
        plot,
        scale,
        |_| {},
        |renderer, source, options| renderer.export_png_blocking(source, options),
    )
}

/// The plot or pie `plot` as an SVG document at `scale`, as it was last
/// shown, on the same background as [`export_png`]. `options` edits the
/// renderer's export options after the widget has set the scale and the
/// background: a size on paper (`paper`, with
/// [`PaperSize`](renderer::PaperSize)), the data written as vector marks
/// (`vector_data`), text as text (`text`). Pass `|_| {}` to keep them.
/// A [`MonotonicPlot`](crate::MonotonicPlot) exports through
/// [`MonotonicPlot::export_svg`](crate::MonotonicPlot::export_svg).
///
/// ```no_run
/// # fn save(ctx: &egui::Context, id: egui::Id) -> Result<(), egui_figure::Error> {
/// use egui_figure::renderer::PaperSize;
///
/// // 85 mm wide, as a journal column; the height follows the plot.
/// let svg = egui_figure::export_svg(ctx, id, egui_figure::ExportScale::X1, |options| {
///     options.paper = Some(PaperSize::width_millimetres(85.0));
/// })?;
/// # let _ = svg; Ok(()) }
/// ```
pub fn export_svg(
    ctx: &egui::Context,
    plot: egui::Id,
    scale: ExportScale,
    options: impl FnOnce(&mut renderer::ExportOptions),
) -> Result<String, Error> {
    export_vector(
        ctx,
        plot,
        scale,
        options,
        |chart, size, options| chart.export_svg_blocking(size, options),
        |renderer, source, options| renderer.export_svg_blocking(source, options),
    )
}

/// The plot or pie `plot` as a one-page PDF at `scale`, laid out as
/// [`export_svg`] lays it out, with the same `options`.
pub fn export_pdf(
    ctx: &egui::Context,
    plot: egui::Id,
    scale: ExportScale,
    options: impl FnOnce(&mut renderer::ExportOptions),
) -> Result<Vec<u8>, Error> {
    export_vector(
        ctx,
        plot,
        scale,
        options,
        |chart, size, options| chart.export_pdf_blocking(size, options),
        |renderer, source, options| renderer.export_pdf_blocking(source, options),
    )
}

/// A pie through `pie`, else a plot through `chart`.
fn export_vector<T>(
    ctx: &egui::Context,
    plot: egui::Id,
    scale: ExportScale,
    options: impl FnOnce(&mut renderer::ExportOptions),
    pie: impl FnOnce(
        &mut renderer::RadialChartMut<'_>,
        (u32, u32),
        renderer::ExportOptions,
    ) -> renderer::Result<T>,
    chart: impl FnOnce(&mut Renderer, ExportSource<'_>, renderer::ExportOptions) -> renderer::Result<T>,
) -> Result<T, Error> {
    // The options edit goes to whichever widget `plot` names: held until
    // the pie lookup says which.
    let mut options = Some(options);
    let edit = |target: &mut renderer::ExportOptions| {
        if let Some(edit) = options.take() {
            edit(target);
        }
    };
    let mut edit = edit;
    if let Some(written) = crate::pie::export(ctx, plot, scale, &mut edit, pie) {
        return written;
    }
    export_chart(ctx, plot, scale, edit, chart)
}

/// The registered chart of plot `plot` through `write`, with the export
/// options `edit` set.
fn export_chart<T>(
    ctx: &egui::Context,
    plot: egui::Id,
    scale: ExportScale,
    edit: impl FnOnce(&mut renderer::ExportOptions),
    write: impl FnOnce(&mut Renderer, ExportSource<'_>, renderer::ExportOptions) -> renderer::Result<T>,
) -> Result<T, Error> {
    let figgy = FiggyContext::get(ctx).ok_or(Error::NotInstalled)?;
    figgy.with_state(|state| {
        let slot = state.widgets.get(&plot).ok_or(Error::UnknownWidget)?;
        let Target::Chart(id) = slot.target else {
            // A live plot exports with its sources (M1, A7).
            return Err(Error::ExportNeedsSources);
        };
        let mut options =
            shell::export_options(scale.renderer_scale(slot.pixels_per_point), slot.backdrop);
        edit(&mut options);
        Ok(write(
            &mut state.renderer,
            ExportSource::Registered(id),
            options,
        )?)
    })?
}

/// A polar plot's display ranges after the fit: the angle axis shows the
/// sector or one turn (a categorical one keeps its window), the radius
/// starts at 0 unless the data goes below it (or takes a radar chart's
/// fixed range), and the radius labels are placed for the fitted plot.
fn fit_polar(
    renderer: &mut Renderer,
    id: renderer::ChartId,
    polar: &PolarSpec,
) -> Result<(), Error> {
    let config = renderer.chart(id)?.config();
    let categorical = config.bottom_x.categories.is_some();
    let mut view = renderer.chart(id)?.view_state();
    if !categorical {
        let [from, to] = polar.angle_range();
        view.bottom_x.min = from;
        view.bottom_x.max = to;
    }
    match polar.radius {
        Some([min, max]) => {
            view.left_y.min = min;
            view.left_y.max = max;
        }
        None => view.left_y.min = view.left_y.min.min(0.0),
    }
    renderer.chart_mut(id)?.set_view_state(view)?;
    write_angle_spacing(renderer, id, polar)?;
    renderer.chart_mut(id)?.fit_radial_labels()?;
    keep_legend_off_the_circle(renderer, id)?;
    Ok(())
}

/// A numeric angle axis ticks every twelfth of a turn (30°, or every k-th
/// of those with `AngleLabels::Every(k)`). Every view write sets the
/// axis's spacing back to automatic, so each one that a polar plot makes
/// (the fit and a zoom of the radius) writes it again after.
fn write_angle_spacing(
    renderer: &mut Renderer,
    id: renderer::ChartId,
    polar: &PolarSpec,
) -> Result<(), Error> {
    let config = renderer.chart(id)?.config();
    if config.bottom_x.categories.is_some() {
        return Ok(());
    }
    let every = match polar.angle_labels {
        crate::AngleLabels::Every(k) => f64::from(k.max(1)),
        _ => 1.0,
    };
    let spacing = polar.turn() / 12.0 * every;
    if config.bottom_x.major_spacing == spacing {
        return Ok(());
    }
    let mut config = config.clone();
    config.bottom_x.major_spacing = spacing;
    renderer.chart_mut(id)?.set_config(config)?;
    Ok(())
}

/// Writes a polar plot's angle label choice: hidden labels, or every k-th
/// category's (a numeric axis takes its spacing in [`fit_polar`]).
fn write_angle_labels(config: &mut renderer::Config, labels: crate::AngleLabels) {
    let axis = &mut config.bottom_x;
    axis.label_style.visible = labels != crate::AngleLabels::Hidden;
    let crate::AngleLabels::Every(k) = labels else {
        return;
    };
    let k = k.max(1) as usize;
    let style = &axis.label_style;
    // A blank rich label keeps the category's slot, its spoke and its
    // name; the renderer draws nothing for it.
    let blank =
        renderer::text::RichText::plain("", style.color, style.font_size, &style.label_font);
    let Some(categories) = axis.categories.as_mut() else {
        return;
    };
    // The document's categories were made this frame: unshared, so this
    // writes them in place.
    for (i, category) in std::sync::Arc::make_mut(categories).iter_mut().enumerate() {
        if i % k != 0 {
            category.rich_label = Some(blank.clone());
        }
    }
}

/// The distance a legend box keeps from the data area's inner corner,
/// in pixels (the model's legend inset).
const LEGEND_INSET: f32 = 6.0;

/// Moves a polar plot's legend, while the user has not moved it, past the
/// data area's right edge: the fitted layout then keeps room for it beside
/// the circle instead of over it.
fn keep_legend_off_the_circle(renderer: &mut Renderer, id: renderer::ChartId) -> Result<(), Error> {
    let config = renderer.chart(id)?.config();
    let legend = &config.legend;
    if !legend.visible || legend.offset_x != 0.0 || legend.offset_y != 0.0 {
        return Ok(());
    }
    use renderer::SelectionGeometry;
    let hitmap = renderer::HitMap::for_active_layer(config);
    let measure = renderer::CpuTextMeasure::for_style(&config.draw_style);
    let Some(width) = hitmap
        .find("legend")
        .and_then(|legend| hitmap.get(legend))
        .and_then(|legend| legend.bounds(config, &measure))
        .map(|bounds| bounds.width)
    else {
        return Ok(());
    };
    let mut config = config.clone();
    config.legend.offset_x = width + 2.0 * LEGEND_INSET;
    renderer.chart_mut(id)?.set_config(config)?;
    Ok(())
}

/// Whether an item has no rows. It draws nothing and has no series: the
/// column pool takes no empty source. It keeps its place in the list, so
/// the items after it keep their series ids (`item{index}`) and columns.
fn empty(item: &Item<'_>) -> bool {
    let mut empty = false;
    item.for_each_upload(|_, upload| empty |= upload.len() == 0);
    empty
}

/// Whether a picked or selected datum names something the data no longer
/// has: its item is gone, empty or another item now (`keys` against
/// `before`, the identities of the frame it was picked on), its point
/// index is past the rows, or its cell is past the grid.
fn names_stale_data(
    reference: &renderer::config::PickedDataRef,
    items: &[Item<'_>],
    keys: &[u64],
    before: &[u64],
    shifted: &std::collections::HashSet<u64>,
) -> bool {
    use renderer::config::PickedDataRef;
    // Series ids are `item{index}`, with a suffix for an item's other
    // series (`item0.lower`).
    let Some(index) = reference
        .series_id()
        .strip_prefix("item")
        .and_then(|rest| rest.split('.').next())
        .and_then(|digits| digits.parse::<usize>().ok())
    else {
        return false;
    };
    let Some(item) = items.get(index) else {
        return true;
    };
    // The index changed owner: another item took the place (B1).
    if before
        .get(index)
        .is_some_and(|key| Some(key) != keys.get(index))
    {
        return true;
    }
    if empty(item) {
        return true;
    }
    // Told apart by an order that shifted: this may be another item (N3).
    if item.explicit_id().is_none() && shifted.contains(&name_group(item)) {
        return true;
    }
    match reference {
        PickedDataRef::Point { point_index, .. } => {
            let mut rows = 0;
            item.for_each_upload(|_, upload| rows = rows.max(upload.len()));
            *point_index >= rows
        }
        PickedDataRef::MatrixCell {
            x_index, y_index, ..
        } => item
            .grid()
            .is_some_and(|[columns, rows]| *x_index >= columns || *y_index >= rows),
        _ => false,
    }
}

/// Ends a data selection, and drops a hover pick, that names data the
/// plot no longer has (`names_stale_data`). Left in place, either would
/// report an index the host cannot look up, and the selection would draw
/// its highlight on nothing.
fn drop_stale_picks(
    items: &[Item<'_>],
    keys: &[u64],
    shifted: &std::collections::HashSet<u64>,
    renderer: &mut Renderer,
    slot: &mut WidgetSlot,
    id: renderer::ChartId,
) -> Result<(), Error> {
    let before = &slot.item_keys;
    if slot
        .pointer
        .hovered
        .as_ref()
        .is_some_and(|hovered| names_stale_data(&hovered.to_ref(), items, keys, before, shifted))
    {
        slot.pointer.hovered = None;
    }
    let stale = renderer
        .chart(id)?
        .config()
        .picked_data
        .as_ref()
        .is_some_and(|selection| {
            selection
                .refs
                .iter()
                .any(|reference| names_stale_data(reference, items, keys, before, shifted))
        });
    if stale {
        let mut config = renderer.chart(id)?.config().clone();
        config.picked_data = None;
        renderer.chart_mut(id)?.set_config(config)?;
    }
    slot.item_keys.clear();
    slot.item_keys.extend_from_slice(keys);
    Ok(())
}

/// The first non-empty bar or box chart's category count and names: the
/// plot's categorical x axis.
fn first_categories<'i>(items: &'i [Item<'_>]) -> Option<(usize, Option<&'i Vec<String>>)> {
    items
        .iter()
        .filter(|item| !empty(item))
        .find_map(|item| match item {
            Item::Bars(bars) => Some((bars.values.len(), bars.categories.as_ref())),
            Item::BoxPlot(boxes) => Some((boxes.len(), boxes.categories.as_ref())),
            _ => None,
        })
}

/// The range `shown` when it holds the data's `extent`, else one fitted to
/// the extent: padded by `padding` of its span, or centred on a value with
/// no span. An empty or non-finite extent keeps `shown`.
fn cover(shown: [f64; 2], extent: [f64; 2], padding: f64) -> [f64; 2] {
    let [lo, hi] = extent;
    if !(lo.is_finite() && hi.is_finite() && lo <= hi) {
        return shown;
    }
    if hi > lo {
        if shown[0] <= lo && hi <= shown[1] && shown[0] < shown[1] {
            return shown;
        }
        let pad = (hi - lo) * padding;
        let padded = [lo - pad, hi + pad];
        return if padded[0].is_finite() && padded[1].is_finite() && padded[0] < padded[1] {
            padded
        } else {
            extent
        };
    }
    // One value: centred, a tenth of its magnitude either side (half a unit
    // around zero).
    let half = if lo == 0.0 { 0.5 } else { lo.abs() * 0.1 };
    let range = [lo - half, lo + half];
    if range[0].is_finite() && range[1].is_finite() && range[0] < range[1] {
        range
    } else {
        shown
    }
}

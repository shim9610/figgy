//! A widget for a document a builder writes (#971): the renderer's chart
//! builders (`renderer::bio::Volcano`, `Oncoprint`, …, or a host's own)
//! take column ids and return a whole fixed document. [`Figure`] lends the
//! host's columns to the pool under ids the builder can name, runs the
//! builder when its input or the widget's size changes, and from there the
//! chart is an ordinary plot: hover, click selection, steps, highlight,
//! decoration drag, plot-area drag, pan, zoom, annotations and export.

use std::hash::Hash;

use renderer::{Renderer, SeriesConfig};

use crate::Error;
use crate::annotations::{self, Arrows, HLine, Mark, Note, Span, Text, VLine};
use crate::items::{Column, PlotColumn, Upload, lend};
use crate::options::{Edit, Options, WidgetId, interaction_builders, rectangular_builders};
use crate::response::{DataIndex, PlotBounds, PlotResponse};
use crate::shell::{self, Frame, PlotKind};
use crate::slot::{ColumnGeneration, Target, WidgetSlot};
use renderer::layout::Rect;

/// What a figure's builder returns: a chart and its series, as every
/// `renderer::bio` builder's `build` does.
pub type FigureDocument = (renderer::Chart, Vec<SeriesConfig>);

/// The builder a [`FigureUi::build`] holds for one frame.
type Builder<'a> = Box<dyn FnOnce(&Renderer, u32, u32) -> renderer::Result<FigureDocument> + 'a>;

/// A chart whose whole document a builder writes, such as the renderer's
/// bio charts (`renderer::bio`, 34 builders) or a host's own.
///
/// The host lends its columns with [`FigureUi::column`] (and
/// [`ragged`](FigureUi::ragged), [`tree`](FigureUi::tree)), which return
/// the ids the builder takes, and hands the builder to
/// [`FigureUi::build`]. The builder runs on the first show, when its
/// `revision` or a column's revision or length moves, and when the widget's
/// size in points changes (builders size text and tracks by the chart):
/// not on other frames. The builder owns the text, series colours and
/// ranges (the chrome's ink follows egui's visuals, as a plot's does); the
/// widget keeps the user's pan and zoom across a resize, and a double click
/// returns to the builder's ranges. Nothing is copied: each column is
/// uploaded once to the GPU pool and the builder reads only its
/// statistics. The renderer's builders need the crate's `bio` feature
/// (off by default); a host's own builder needs none.
///
/// ```no_run
/// # #[cfg(feature = "bio")]
/// # fn ui(ui: &mut egui::Ui, fold: &[f64], log_p: &[f64], revision: u64) {
/// use egui_figure::Figure;
/// use egui_figure::renderer::bio::Volcano;
///
/// Figure::new("volcano").show(ui, |fig| {
///     let fold = fig.column("fold", revision, fold);
///     let log_p = fig.column("log_p", revision, log_p);
///     fig.build(revision, move |renderer, width, height| {
///         Volcano::new(fold, log_p).build(renderer, width, height)
///     });
/// });
/// # }
/// ```
#[derive(Clone, Debug)]
pub struct Figure {
    id: WidgetId,
    pub(crate) options: Options,
}

interaction_builders!(Figure);
rectangular_builders!(Figure);

impl Figure {
    /// A figure with the id `id_source` (unique within the parent `Ui`'s
    /// id scope, as [`Plot::new`](crate::Plot::new)).
    pub fn new(id_source: impl Hash + std::fmt::Debug) -> Self {
        Self {
            id: WidgetId::new(id_source),
            options: Options::default(),
        }
    }

    /// Sets the widget's id, used as given ([`Plot::id`](crate::Plot::id)).
    pub fn id(mut self, id: egui::Id) -> Self {
        self.id = self.id.with(id);
        self
    }

    /// Shows the figure with the columns and the builder `build` gives.
    pub fn show<'a, R>(
        self,
        ui: &mut egui::Ui,
        build: impl FnOnce(&mut FigureUi<'a>) -> R,
    ) -> PlotResponse<R> {
        let id = self.id.resolve(ui);
        let mut figure = FigureUi {
            plot: id,
            columns: Vec::new(),
            builder: None,
            edit: None,
            marks: Vec::new(),
        };
        let inner = build(&mut figure);
        let mut kind = Built { figure };
        shell::show(ui, id, &self.options, &mut kind, inner)
    }
}

/// One column a figure lends to the pool this frame.
struct Lent<'a> {
    name: String,
    revision: u64,
    data: Data<'a>,
}

enum Data<'a> {
    Column(Column<'a>),
    Ragged {
        values: Column<'a>,
        offsets: Column<'a>,
    },
    Tree(Column<'a>),
}

impl Lent<'_> {
    /// Visits the upload the column is.
    fn upload(&self, visit: impl FnOnce(Upload<'_>)) {
        match &self.data {
            Data::Column(column) => visit(Upload::Column(column.as_ref())),
            Data::Ragged { values, offsets } => visit(Upload::Ragged(&renderer::RaggedSource {
                values: values.as_ref(),
                offsets: offsets.as_ref(),
            })),
            Data::Tree(parent) => visit(Upload::Tree(&renderer::TreeSource {
                parent: parent.as_ref(),
            })),
        }
    }
}

/// The columns and the builder of one frame of a [`Figure`].
pub struct FigureUi<'a> {
    plot: egui::Id,
    columns: Vec<Lent<'a>>,
    builder: Option<(u64, Builder<'a>)>,
    /// The host's edit of the document (`configure`).
    edit: Option<Edit<'a, renderer::Config>>,
    marks: Vec<Mark<'a>>,
}

crate::options::ui_configure!(FigureUi, renderer::Config, "document");

impl<'a> FigureUi<'a> {
    /// The pool id of the figure's column `name`.
    fn id(&self, name: &str) -> String {
        format!("egui_figure/{:016x}/figure/{name}", self.plot.value())
    }

    /// Lends `data` as the figure's column `name` and returns its id, for
    /// the builder. Uploaded when `revision` or its length moves, freed
    /// when a frame no longer lends it or the figure goes. A name lent
    /// twice in one frame keeps the first.
    pub fn column(
        &mut self,
        name: &str,
        revision: u64,
        data: impl Into<PlotColumn<'a>>,
    ) -> renderer::ColumnId {
        self.lend(name, revision, Data::Column(lend(data)))
    }

    /// Lends a ragged column: group `g` is `values[offsets[g]..offsets[g +
    /// 1]]` (a cell's polygon, a violin's curve). `offsets` starts at 0,
    /// never decreases and ends at the number of values.
    pub fn ragged(
        &mut self,
        name: &str,
        revision: u64,
        values: impl Into<PlotColumn<'a>>,
        offsets: impl Into<PlotColumn<'a>>,
    ) -> renderer::ColumnId {
        self.lend(
            name,
            revision,
            Data::Ragged {
                values: lend(values),
                offsets: lend(offsets),
            },
        )
    }

    /// Lends a tree column: node `i`'s parent is `parent[i]`
    /// (`renderer::TREE_ROOT` for a root), as a phylogeny or a clustering
    /// takes it.
    pub fn tree(
        &mut self,
        name: &str,
        revision: u64,
        parent: impl Into<PlotColumn<'a>>,
    ) -> renderer::ColumnId {
        self.lend(name, revision, Data::Tree(lend(parent)))
    }

    fn lend(&mut self, name: &str, revision: u64, data: Data<'a>) -> renderer::ColumnId {
        if !self.columns.iter().any(|lent| lent.name == name) {
            self.columns.push(Lent {
                name: name.to_owned(),
                revision,
                data,
            });
        }
        self.id(name).into()
    }

    /// The builder: called with the renderer (to check the columns and
    /// read their statistics) and the widget's size in points. It runs
    /// again when `revision` moves (a new option), when a lent column
    /// changes, or at a new size.
    pub fn build(
        &mut self,
        revision: u64,
        build: impl FnOnce(&Renderer, u32, u32) -> renderer::Result<FigureDocument> + 'a,
    ) {
        self.builder = Some((revision, Box::new(build)));
    }

    /// Adds a text label over the figure.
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

/// A figure's frame.
struct Built<'a> {
    figure: FigureUi<'a>,
}

impl Built<'_> {
    /// The size the builder lays the figure out at: the panel in points.
    fn size(frame: &Frame<'_>) -> (u32, u32) {
        let points = |px: u32| (px as f32 / frame.pixels_per_point).round().max(1.0) as u32;
        (points(frame.panel.width), points(frame.panel.height))
    }

    /// The fingerprint of the builder's input: its revision and each lent
    /// column's name, revision and length.
    fn content(&self) -> u64 {
        shell::fingerprint(|hasher| {
            self.figure.builder.as_ref().map(|(r, _)| *r).hash(hasher);
            for lent in &self.figure.columns {
                lent.name.hash(hasher);
                lent.revision.hash(hasher);
                lent.upload(|upload| upload.len().hash(hasher));
            }
        })
    }

    /// Uploads each lent column whose generation moved, and frees the
    /// figure's columns no frame lends now. `true` when one uploaded.
    fn upload(&self, renderer: &mut Renderer, slot: &mut WidgetSlot) -> Result<bool, Error> {
        let mut uploaded = false;
        for lent in &self.figure.columns {
            let id = self.figure.id(&lent.name);
            let mut result = Ok(());
            lent.upload(|upload| {
                let generation = ColumnGeneration {
                    revision: lent.revision,
                    len: upload.len(),
                    kind: upload.stored(),
                };
                if slot.columns.get(&id) == Some(&generation) {
                    return;
                }
                // A name lent as another kind is removed first.
                if let Some(old) = slot.columns.remove(&id)
                    && old.kind != generation.kind
                    && let Err(error) = old.kind.remove(renderer, &id)
                {
                    result = Err(Error::from(error));
                    return;
                }
                let stored = match upload {
                    Upload::Column(source) => renderer.upsert_column(id.as_str(), source).map(drop),
                    Upload::Record(record) => renderer.upsert_record(id.as_str(), record).map(drop),
                    Upload::Ragged(ragged) => renderer.upsert_ragged(id.as_str(), ragged).map(drop),
                    Upload::Tree(tree) => renderer.upsert_tree(id.as_str(), tree).map(drop),
                };
                result = match stored {
                    Ok(()) => {
                        slot.columns.insert(id.clone(), generation);
                        uploaded = true;
                        Ok(())
                    }
                    Err(error) => Err(Error::UploadRefused {
                        item: lent.name.clone(),
                        reason: error.to_string(),
                    }),
                };
            });
            result?;
        }
        let prefix = self.figure.id("");
        let lent = |column: &str| {
            column
                .strip_prefix(prefix.as_str())
                .is_some_and(|name| self.figure.columns.iter().any(|lent| lent.name == name))
        };
        let mut freed = Ok(());
        slot.columns.retain(|column, generation| {
            if lent(column) {
                return true;
            }
            let removed = generation.kind.remove(renderer, column);
            if freed.is_ok() {
                freed = removed.map(drop);
            }
            false
        });
        freed?;
        Ok(uploaded)
    }

    /// Runs the builder at the frame's size and places its document in
    /// the widget's panel, at the display's scale.
    fn document(
        &mut self,
        renderer: &Renderer,
        frame: &Frame<'_>,
    ) -> Result<(renderer::Config, Vec<SeriesConfig>), Error> {
        let (_, build) = self
            .figure
            .builder
            .take()
            .ok_or(Error::FigureWithoutBuilder)?;
        let (width, height) = Self::size(frame);
        let (chart, series) = build(renderer, width, height)?;
        let mut config = chart.config().clone();
        if frame.pixels_per_point != 1.0 {
            let layout = config.layout_state.clone();
            config.scale_in_place(frame.pixels_per_point);
            config.layout_state = layout;
        }
        // The builder placed its panels from the origin over the panel's
        // size (the main panel may take only part of it, docked panels the
        // rest), and the panel is at the origin too: its places stay.
        Ok((config, series))
    }

    /// The host's edit and annotations, after the builder's document: the
    /// annotations follow the builder's own (`notes` of them).
    fn finish(
        &mut self,
        renderer: &mut Renderer,
        slot: &mut WidgetSlot,
        id: renderer::ChartId,
        frame: &Frame<'_>,
        wrote: bool,
    ) -> Result<(), Error> {
        let marks = shell::fingerprint(|hasher| {
            self.figure.marks.len().hash(hasher);
            for mark in &self.figure.marks {
                mark.hash(hasher);
            }
            frame.pixels_per_point.to_bits().hash(hasher);
        });
        let mut config = None;
        if wrote || slot.annotations != Some(marks) {
            let mut edited = renderer.chart(id)?.config().clone();
            let host =
                annotations::layer_for(&edited, &self.figure.marks, frame.pixels_per_point, false);
            edited.annotations.items.truncate(slot.figure_notes);
            edited.annotations.items.extend(host);
            edited.annotations.visible = true;
            slot.annotations = Some(marks);
            slot.pointer.selected_annotation = None;
            config = Some(edited);
        }
        if (wrote || config.is_some())
            && let Some(edit) = self.figure.edit.take()
        {
            let mut edited = match config.take() {
                Some(config) => config,
                None => renderer.chart(id)?.config().clone(),
            };
            let area = edited.chart_area.0;
            edit.apply(&mut edited);
            edited.chart_area = renderer::layout::ChartArea(area);
            config = Some(edited);
        }
        if let Some(config) = config
            && let Err(error) = renderer.chart_mut(id)?.set_config(config)
        {
            slot.spec = None;
            return Err(error.into());
        }
        Ok(())
    }
}

impl PlotKind for Built<'_> {
    fn create(&mut self, renderer: &mut Renderer, frame: &Frame<'_>) -> Result<Target, Error> {
        // An empty chart in the panel: the first sync uploads the columns,
        // which the builder checks, and writes the builder's document.
        let mut config = shell::default_config(frame.pixels_per_point);
        shell::place(&mut config, frame.panel, None);
        Ok(Target::Chart(
            renderer.register_chart_as_given(config, Vec::new())?,
        ))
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
        if self.upload(renderer, slot)? {
            slot.data_generation += 1;
            slot.pointer.hover_stale = true;
            slot.pointer.hover_ticket = None;
        }
        let content = self.content();
        let spec = shell::fingerprint(|hasher| {
            content.hash(hasher);
            Self::size(frame).hash(hasher);
            frame.pixels_per_point.to_bits().hash(hasher);
            self.figure
                .edit
                .as_ref()
                .map(|edit| edit.revision)
                .hash(hasher);
        });
        let rewritten = slot.spec != Some(spec);
        if rewritten {
            // A new size alone keeps the view the user panned or zoomed to;
            // new input writes the builder's ranges, over which the shell
            // puts back the bounds the user chose, as for a plot.
            let kept = (slot.figure_content == Some(content))
                .then(|| renderer.chart(id).map(|chart| chart.view_state()))
                .transpose()?;
            let (config, series) = self.document(renderer, frame)?;
            let notes = config.annotations.items.len();
            renderer.chart_mut(id)?.set_state(config, series)?;
            if let Some(view) = kept {
                renderer.chart_mut(id)?.set_view_state(view)?;
            }
            slot.figure_notes = notes;
            slot.figure_content = Some(content);
            slot.spec = Some(spec);
        }
        // The chrome's ink follows egui's visuals, as a plot's does: the
        // builder's text and axes are readable on a dark panel too. Series
        // colours stay the builder's.
        let mut wrote = rewritten;
        if rewritten || slot.applied_ink.as_ref() != Some(frame.ink) {
            shell::write_ink(renderer, Target::Chart(id), frame.ink)?;
            slot.applied_ink = Some(frame.ink.clone());
            wrote = true;
        }
        self.finish(renderer, slot, id, frame, wrote)
    }

    fn auto_fit(
        &mut self,
        _renderer: &mut Renderer,
        _slot: &mut WidgetSlot,
        _axes: bool,
    ) -> Result<(), Error> {
        // The builder chose the ranges (its layout is fixed).
        Ok(())
    }

    fn reset(&mut self, _renderer: &mut Renderer, slot: &mut WidgetSlot) -> Result<(), Error> {
        // A double click returns to the builder's ranges: the next frame
        // runs it again.
        slot.spec = None;
        slot.figure_content = None;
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
        // Applied by the drag, as a general chart's.
        Ok(())
    }

    fn legend_identities(&self) -> Vec<u64> {
        // The builder's legend: it names classes, not items to hide.
        Vec::new()
    }

    fn readout(&self, renderer: &Renderer, target: Target, hovered: &DataIndex) -> Option<String> {
        // A point of a series whose x and y are lent columns: their values
        // at its row, read from the host's data (nothing kept).
        let DataIndex::Point { series_id, index } = hovered else {
            return None;
        };
        let Target::Chart(id) = target else {
            return None;
        };
        let chart = renderer.chart(id).ok()?;
        let series = chart.series().iter().find(|s| &s.series_id == series_id)?;
        let prefix = self.figure.id("");
        let value = |column: &str| {
            let name = column.strip_prefix(prefix.as_str())?;
            self.figure
                .columns
                .iter()
                .find(|lent| lent.name == name)
                .and_then(|lent| match &lent.data {
                    Data::Column(data) => data.value(*index),
                    _ => None,
                })
                .map(crate::items::shown_value)
        };
        Some(format!(
            "x = {}\ny = {}",
            value(series.x_column.as_str())?,
            value(series.y_column.as_str())?
        ))
    }

    fn upload_key(&self) -> Option<u64> {
        Some(self.content())
    }
}

//! [`MonotonicPlot`]: the live plot of monotonic-x lines (rules M1–M7),
//! used as [`Plot`](crate::Plot) is.

use std::collections::HashMap;
use std::hash::Hash;

use renderer::layout::Rect;
use renderer::monotonic::{MonotonicAppend, MonotonicSource};
use renderer::{ExportSource, MonotonicGroupRef, MonotonicRange, Renderer, SeriesConfig};

use crate::buffer::{ErasedTail, MonotonicBuffer};
use crate::items::color;
use crate::options::{Options, plot_builders, rectangular_builders};
use crate::response::{PlotBounds, PlotResponse};
use crate::shell::{self, Frame, PlotKind};
use crate::slot::{Target, WidgetSlot};
use crate::{Error, ExportScale, FiggyContext};

/// A host's `MonotonicSource` behind a reference the plot can hold for one
/// frame: the source's element type is erased, never its data.
pub(crate) trait ErasedSource: Sync {
    fn group<'s>(&'s self, name: &'s str) -> MonotonicGroupRef<'s>;
    /// The x of the source's last sample.
    fn newest_x(&self) -> f64;
    /// The x of the source's first sample.
    fn oldest_x(&self) -> f64;
    /// The source's channel count.
    fn channels(&self) -> usize;
}

impl<S: MonotonicSource + Sync> ErasedSource for S {
    fn group<'s>(&'s self, name: &'s str) -> MonotonicGroupRef<'s> {
        MonotonicGroupRef::new(name, self)
    }

    fn newest_x(&self) -> f64 {
        self.start() + self.len().saturating_sub(1) as f64 * self.interval()
    }

    fn oldest_x(&self) -> f64 {
        self.start()
    }

    fn channels(&self) -> usize {
        self.channel_count()
    }
}

/// No new sample of a group's `channels` channels: the entry of a group
/// that did not change, in an append of several groups (#618).
struct NoSamples {
    channels: usize,
}

impl MonotonicSource for NoSamples {
    type Element = f64;

    fn start(&self) -> f64 {
        0.0
    }

    fn interval(&self) -> f64 {
        1.0
    }

    fn len(&self) -> usize {
        0
    }

    fn channel_count(&self) -> usize {
        self.channels
    }

    fn lend(
        &self,
        _: std::ops::Range<usize>,
        _: &mut dyn FnMut(renderer::monotonic::MonotonicRun<'_, f64>),
    ) {
    }
}

/// What a frame does with one shown group's data.
enum Step<'s> {
    /// Nothing: its revision is the one reduced.
    Keep,
    /// Merges only these new samples.
    Append(NewSamples<'s>),
    /// Reduces it from its whole source.
    Full,
}

/// A group's new samples: the host's source of them, or a buffer's tail.
enum NewSamples<'s> {
    Lent(&'s dyn ErasedSource),
    Tail(Box<dyn ErasedSource + 's>),
}

impl NewSamples<'_> {
    fn source(&self) -> &dyn ErasedSource {
        match self {
            Self::Lent(source) => *source,
            Self::Tail(tail) => tail.as_ref(),
        }
    }
}

/// One channel of a [`MonotonicGroup`], drawn as a line.
#[derive(Clone, Debug, PartialEq)]
pub struct MonotonicLine {
    name: String,
    id: Option<egui::Id>,
    channel: Option<usize>,
    color: Option<egui::Color32>,
    width: f32,
    fill: Option<f32>,
}

impl MonotonicLine {
    /// The line named `name` (its legend entry), for the group's next
    /// channel.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            id: None,
            channel: None,
            color: None,
            width: 1.5,
            fill: None,
        }
    }

    /// The line's identity in the legend: a line the legend hid stays
    /// hidden while its name changes. Set one for a name carrying a live
    /// value (`"sig (60 fps)"`). Without one, a line is told apart by its
    /// group's and its own name. An `egui::Id` is used as given; a string
    /// or an integer is hashed once ([`IdSource`](crate::IdSource)).
    pub fn id(mut self, id: impl Into<crate::items::IdSource>) -> Self {
        self.id = Some(id.into().0);
        self
    }

    /// The channel it draws (default: its order in the group).
    pub fn channel(mut self, channel: usize) -> Self {
        self.channel = Some(channel);
        self
    }

    /// The line's colour (default: the next palette colour).
    pub fn color(mut self, color: impl Into<egui::Color32>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// The line's width, in points.
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Fills between the line and `y = y_reference`.
    pub fn fill(mut self, y_reference: f32) -> Self {
        self.fill = Some(y_reference);
        self
    }
}

/// A group of channels on one x grid: the host's `MonotonicSource`, lent
/// for the frame.
///
/// The plot reduces the group from `source` when it first sees it, when the
/// revision changes, and when the view or the plot's width changes. With
/// [`Self::appended`], a revision one past the last merges only the new
/// samples: the window slides while the plot follows the data, and
/// stays where it is while the user has panned back (see
/// [`MonotonicPlot`]'s "Following").
///
/// **Several groups share the plot's x axis**
/// ([#618](https://github.com/shim9610/figgy/issues/618)): series sampled
/// at other rates or starts are groups of one plot. A zoom, a pan or a fit
/// reduces every shown group from its source in one call, and while the
/// plot follows, the groups' appends slide the window together, by the
/// largest span among them; channels of one source are lines of one
/// group.
pub struct MonotonicGroup<'a> {
    name: String,
    source: &'a dyn ErasedSource,
    appended: Option<Appended<'a>>,
    /// The lent buffer's issued number; `None` for a host's source, whose
    /// revision alone names its data.
    buffer: Option<u64>,
    revision: u64,
    /// A lent buffer's samples pushed so far (`MonotonicBuffer::pushed`);
    /// 0 for a host's source.
    pushed: u64,
    lines: Vec<MonotonicLine>,
}

/// The new samples of a revision one on.
#[derive(Clone, Copy)]
enum Appended<'a> {
    /// A source of only the new samples.
    Source(&'a dyn ErasedSource),
    /// A buffer: the samples pushed since the plot last reduced it.
    Buffer(&'a dyn ErasedTail),
}

impl<'a> MonotonicGroup<'a> {
    /// The group `name` over the host's [`MonotonicBuffer`]: its revision
    /// and the samples its last push added come with it, so a push is
    /// merged as an append and a revision that moved by more is reduced
    /// again.
    pub fn from_buffer<T>(name: impl Into<String>, buffer: &'a MonotonicBuffer<T>) -> Self
    where
        T: renderer::monotonic::MonotonicElement + Sync,
    {
        let mut group = Self::new(name, buffer).revision(buffer.revision());
        group.buffer = buffer.issued();
        group.pushed = buffer.pushed();
        // The plot merges every sample pushed since it last reduced the
        // group, however many pushes that was.
        group.appended = Some(Appended::Buffer(buffer));
        group
    }

    /// The group `name` over the host's `source`: the whole window, with
    /// its `start` and `interval`.
    pub fn new<S: MonotonicSource + Sync>(name: impl Into<String>, source: &'a S) -> Self {
        Self {
            name: name.into(),
            source,
            appended: None,
            buffer: None,
            revision: 0,
            pushed: 0,
            lines: Vec::new(),
        }
    }

    /// The data's revision: change it when the samples change.
    pub fn revision(mut self, revision: u64) -> Self {
        self.revision = revision;
        self
    }

    /// The samples added since the previous revision, when the revision
    /// moved by one: only they are reduced, and the window slides by their
    /// span while the plot follows the data.
    pub fn appended<S: MonotonicSource + Sync>(mut self, new: &'a S) -> Self {
        self.appended = Some(Appended::Source(new));
        self
    }

    /// Draws a channel as `line`.
    pub fn line(mut self, line: MonotonicLine) -> Self {
        self.lines.push(line);
        self
    }

    fn group_ref(&self) -> MonotonicGroupRef<'_> {
        self.source.group(&self.name)
    }
}

/// A live plot of monotonic-x lines: telemetry, oscilloscope and sensor
/// views at display resolution, whatever the sample count.
///
/// **Several groups share the plot's x axis**
/// ([#618](https://github.com/shim9610/figgy/issues/618)): series sampled
/// at other rates or starts are groups of one plot. A zoom, a pan or a fit
/// reduces every shown group from its source in one call, and while the
/// plot follows, the groups' appends slide the window together, by the
/// largest span among them; channels of one source are lines of one
/// group.
///
/// Used as [`Plot`](crate::Plot) is, with groups in place of items:
///
/// ```no_run
/// # fn ui(ui: &mut egui::Ui, window: &[f32], fresh: &[f32], start: f64, revision: u64) {
/// use egui_figure::{MonotonicGroup, MonotonicLine, MonotonicPlot};
/// use egui_figure::MonotonicSlices;
///
/// let channels = [window];
/// let source = MonotonicSlices::new(start, 1e-3, &channels);
/// let new = [fresh];
/// let appended = MonotonicSlices::new(0.0, 1e-3, &new);
/// MonotonicPlot::new("sensors").show(ui, |plot_ui| {
///     plot_ui.group(
///         MonotonicGroup::new("daq", &source)
///             .revision(revision)
///             .appended(&appended)
///             .line(MonotonicLine::new("pressure")),
///     );
/// });
/// # }
/// ```
///
/// The plot keeps no samples: each frame lends the sources, and the
/// plot reduces from them only when they changed. Panning and zooming the x
/// axis reduces the visible samples from the source at the new range.
///
/// # Following
///
/// A live plot follows its newest samples: each append slides the window,
/// and its right edge stays on the newest sample. x and y are independent,
/// so a zoom or pan of y never stops it.
///
/// - **A zoom in x while following** changes the window's span and keeps
///   the right edge on the newest sample, wherever the pointer is.
/// - **A pan back in x** (a drag or scroll mostly along x, towards older
///   samples, or a box zoom) pauses the follow. The window stays where the
///   user put it while samples keep arriving.
/// - **The follow resumes** when the user pans the window's right edge
///   forward to the newest sample, on a double click (which also
///   autoscales), and through [`Self::set_following`].
/// - **Every line hidden.** A group whose lines the legend all hid is not
///   reduced, so the window holds still while it is hidden; when a line is
///   shown again the group is reduced from its source, at the newest sample
///   while the plot follows.
/// - **A new buffer.** A [`MonotonicBuffer`](crate::MonotonicBuffer) that
///   replaces the one a group lent is reduced from scratch, and a
///   selection on its lines ends.
///
/// [`Self::follow`] sets the initial state, and
/// [`PlotResponse::following`](crate::PlotResponse::following) reports it
/// each frame, so a host can draw a "Live" toggle.
#[derive(Clone, Debug)]
pub struct MonotonicPlot {
    id: crate::options::WidgetId,
    pub(crate) options: Options,
}

plot_builders!(MonotonicPlot);
rectangular_builders!(MonotonicPlot);

impl MonotonicPlot {
    /// A live plot with the id `id_source` (unique within the parent
    /// `Ui`'s id scope: in a loop, use `ui.push_id` or `.id`).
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

    /// Whether the plot starts following its newest samples (default
    /// `true`). It is read when the plot is first shown; afterwards the
    /// user and [`Self::set_following`] decide.
    pub fn follow(mut self, follow: bool) -> Self {
        self.options.follow = follow;
        self
    }

    /// Follows the newest samples of the live plot `plot` (`true`) or
    /// pauses it where it is (`false`), from its next frame. Resuming puts
    /// the window's right edge on the newest sample at its present span.
    pub fn set_following(ctx: &egui::Context, plot: egui::Id, following: bool) {
        ctx.data_mut(|data| data.insert_temp(shell::follow_request_id(plot), following));
        ctx.request_repaint();
    }

    /// Shows the plot with the groups `build` adds.
    pub fn show<'a, R>(
        self,
        ui: &mut egui::Ui,
        build: impl FnOnce(&mut MonotonicPlotUi<'a>) -> R,
    ) -> PlotResponse<R> {
        let mut plot_ui = MonotonicPlotUi {
            groups: Vec::new(),
            edit: None,
        };
        let inner = build(&mut plot_ui);
        let groups = plot_ui.groups;
        let identities = line_identities(&groups);
        let mut kind = Live {
            groups,
            edit: plot_ui.edit,
            identities,
            hidden: Vec::new(),
        };
        shell::show(ui, self.id.resolve(ui), &self.options, &mut kind, inner)
    }

    /// The plot `plot` as a PNG at `scale`, as the screen shows it: the same
    /// ink, and the `Ui`'s panel fill where the chart's own background is
    /// transparent. `groups` lends the sources: an
    /// export at another mapping than the screen's reduces from them for
    /// the export only.
    pub fn export_png(
        ctx: &egui::Context,
        plot: egui::Id,
        scale: ExportScale,
        groups: &[MonotonicGroup<'_>],
    ) -> Result<Vec<u8>, Error> {
        Self::export(
            ctx,
            plot,
            scale,
            groups,
            |_| {},
            |renderer, source, options| renderer.export_png_blocking(source, options),
        )
    }

    /// The plot `plot` as an SVG document at `scale`, drawn from the
    /// sources `groups` lends as [`Self::export_png`] is, with the export
    /// options `options` edits ([`export_svg`](crate::export_svg) says
    /// which).
    pub fn export_svg(
        ctx: &egui::Context,
        plot: egui::Id,
        scale: ExportScale,
        groups: &[MonotonicGroup<'_>],
        options: impl FnOnce(&mut renderer::ExportOptions),
    ) -> Result<String, Error> {
        Self::export(
            ctx,
            plot,
            scale,
            groups,
            options,
            |renderer, source, options| renderer.export_svg_blocking(source, options),
        )
    }

    /// The plot `plot` as a one-page PDF at `scale`, as
    /// [`Self::export_svg`] lays it out.
    pub fn export_pdf(
        ctx: &egui::Context,
        plot: egui::Id,
        scale: ExportScale,
        groups: &[MonotonicGroup<'_>],
        options: impl FnOnce(&mut renderer::ExportOptions),
    ) -> Result<Vec<u8>, Error> {
        Self::export(
            ctx,
            plot,
            scale,
            groups,
            options,
            |renderer, source, options| renderer.export_pdf_blocking(source, options),
        )
    }

    /// The plot `plot` through `write`, with its sources and the export
    /// options `edit` set.
    fn export<T>(
        ctx: &egui::Context,
        plot: egui::Id,
        scale: ExportScale,
        groups: &[MonotonicGroup<'_>],
        edit: impl FnOnce(&mut renderer::ExportOptions),
        write: impl FnOnce(
            &mut Renderer,
            ExportSource<'_>,
            renderer::ExportOptions,
        ) -> renderer::Result<T>,
    ) -> Result<T, Error> {
        let figgy = FiggyContext::get(ctx).ok_or(Error::NotInstalled)?;
        let refs: Vec<MonotonicGroupRef<'_>> =
            groups.iter().map(MonotonicGroup::group_ref).collect();
        figgy.with_state(|state| {
            let slot = state.widgets.get(&plot).ok_or(Error::UnknownWidget)?;
            let Target::Monotonic(chart) = slot.target else {
                return Err(Error::UnknownWidget);
            };
            let mut options =
                shell::export_options(scale.renderer_scale(slot.pixels_per_point), slot.backdrop);
            edit(&mut options);
            Ok(write(
                &mut state.renderer,
                ExportSource::Monotonic {
                    chart,
                    monotonic: &refs,
                },
                options,
            )?)
        })?
    }
}

/// The groups of one frame of a [`MonotonicPlot`].
pub struct MonotonicPlotUi<'a> {
    groups: Vec<MonotonicGroup<'a>>,
    /// The host's edit of the document (`configure`).
    edit: Option<crate::options::Edit<'a, renderer::Config>>,
}

crate::options::ui_configure!(MonotonicPlotUi, renderer::Config, "document");

impl<'a> MonotonicPlotUi<'a> {
    /// Adds a group of channels.
    pub fn group(&mut self, group: MonotonicGroup<'a>) {
        self.groups.push(group);
    }
}

/// A live plot's frame.
struct Live<'a> {
    groups: Vec<MonotonicGroup<'a>>,
    /// The host's edit of the document (`configure`).
    edit: Option<crate::options::Edit<'a, renderer::Config>>,

    /// Each line's identity, in legend order: its series id
    /// (`line_ids`), so the legend hides a line, not a name.
    identities: Vec<u64>,
    /// The identities of the lines the legend hid, from this frame's sync.
    hidden: Vec<u64>,
}

/// Each line's identity, in legend order: the host's id when it gave one,
/// whatever the line's name, else its series id (`line_ids`).
fn line_identities(groups: &[MonotonicGroup<'_>]) -> Vec<u64> {
    line_ids(groups)
        .iter()
        .zip(groups.iter().flat_map(|group| &group.lines))
        .map(|(series, line)| match line.id {
            Some(id) => shell::fingerprint(|hasher| id.hash(hasher)),
            None => shell::fingerprint(|hasher| series.hash(hasher)),
        })
        .collect()
}

/// Each line's series id, in legend order: `group/line`, with `#n` after
/// the second and later lines sharing both names. A selection, a hover and
/// the envelope columns follow the line, wherever it moves in the list, and
/// a removed group or line takes nothing of the others with it.
fn line_ids(groups: &[MonotonicGroup<'_>]) -> Vec<String> {
    let mut seen: HashMap<(&str, &str), u32> = HashMap::new();
    let mut ids = Vec::new();
    for group in groups {
        for line in &group.lines {
            let nth = seen
                .entry((group.name.as_str(), line.name.as_str()))
                .or_insert(0);
            ids.push(match *nth {
                0 => format!("{}/{}", group.name, line.name),
                n => format!("{}/{}#{}", group.name, line.name, n + 1),
            });
            *nth += 1;
        }
    }
    ids
}

impl Live<'_> {
    /// Every line with its series, in legend order. The envelope columns
    /// are named under the plot's id (`plot`): the column pool is the
    /// context's, so two live plots' `line0` must not share them.
    fn series(&self, plot: egui::Id, pixels_per_point: f32) -> Vec<(SeriesConfig, &str)> {
        let ids = line_ids(&self.groups);
        let mut index = 0;
        let mut all = Vec::new();
        for group in &self.groups {
            for (order, line) in group.lines.iter().enumerate() {
                let channel = line.channel.unwrap_or(order);
                let mut series =
                    SeriesConfig::monotonic_line(ids[index].clone(), group.name.clone(), channel)
                        .label(&line.name)
                        .color(
                            line.color
                                .map_or_else(|| renderer::ColorCycle::DEFAULT.color(index), color),
                        )
                        .width(line.width * pixels_per_point);
                if let Some(y) = line.fill {
                    series = series.fill_to(f64::from(y));
                }
                let (x, y) = SeriesConfig::monotonic_column_ids(&format!(
                    "egui_figure/{:016x}/{}",
                    plot.value(),
                    ids[index]
                ));
                series.x_column = x.into();
                series.y_column = y.into();
                all.push((series, line.name.as_str()));
                index += 1;
            }
        }
        all
    }

    /// The groups with a line shown. A group whose every line the legend
    /// hid has no series in the chart, so no call names it (the renderer
    /// refuses a group no series names); it is reduced again when a line
    /// returns.
    fn shown(&self) -> impl Iterator<Item = &MonotonicGroup<'_>> {
        self.shown_with(&self.hidden)
    }

    /// The groups with a line that `hidden` does not hide.
    fn shown_with<'h>(&'h self, hidden: &'h [u64]) -> impl Iterator<Item = &'h MonotonicGroup<'h>> {
        let mut first = 0;
        self.groups.iter().filter(move |group| {
            let lines = first..first + group.lines.len();
            first = lines.end;
            self.identities
                .get(lines)
                .is_some_and(|lines| lines.iter().any(|line| !hidden.contains(line)))
        })
    }

    /// The groups whose extent the follow and the x navigation read: the
    /// shown ones, so a hidden group never moves the window of the groups
    /// drawn, or every group while the legend hides them all, where the
    /// window holds still.
    fn followed<'h>(&'h self, hidden: &'h [u64]) -> impl Iterator<Item = &'h MonotonicGroup<'h>> {
        let any_shown = self.shown_with(hidden).next().is_some();
        let mut first = 0;
        self.groups.iter().filter(move |group| {
            let lines = first..first + group.lines.len();
            first = lines.end;
            !any_shown
                || self
                    .identities
                    .get(lines)
                    .is_some_and(|lines| lines.iter().any(|line| !hidden.contains(line)))
        })
    }

    fn refs(&self) -> Vec<MonotonicGroupRef<'_>> {
        self.shown().map(MonotonicGroup::group_ref).collect()
    }

    /// The document and the visible series over `base`.
    fn document(
        &self,
        base: renderer::Config,
        frame: &Frame<'_>,
    ) -> (renderer::Config, Vec<SeriesConfig>) {
        let mut config = base;
        let all: Vec<(SeriesConfig, bool)> = self
            .series(frame.id, frame.pixels_per_point)
            .into_iter()
            .zip(&self.identities)
            .map(|((series, _), identity)| (series, frame.hidden.contains(identity)))
            .collect();
        shell::write_chrome(&mut config, frame.options, &all);
        let visible = all
            .into_iter()
            .filter(|(_, hidden)| !hidden)
            .map(|(series, _)| series)
            .collect();
        (config, visible)
    }
}

impl PlotKind for Live<'_> {
    fn create(&mut self, renderer: &mut Renderer, frame: &Frame<'_>) -> Result<Target, Error> {
        frame.hidden.clone_into(&mut self.hidden);
        let mut base = shell::default_config(frame.pixels_per_point);
        base.chart_area = renderer::layout::ChartArea(frame.panel);
        shell::leave_data_area(&mut base);
        let (config, series) = self.document(base, frame);
        Ok(Target::Monotonic(
            renderer.register_monotonic_chart(config, series)?,
        ))
    }

    fn sync(
        &mut self,
        renderer: &mut Renderer,
        slot: &mut WidgetSlot,
        frame: &Frame<'_>,
    ) -> Result<(), Error> {
        let Target::Monotonic(mut id) = slot.target else {
            return Err(Error::UnknownWidget);
        };
        frame.hidden.clone_into(&mut self.hidden);
        // A host style removed: the chart is registered afresh from the
        // default document, as a new plot's is, and reduced again from the
        // sources; the selection is kept (#619 review, 2). Its mapping is
        // the new chart's, so no edit moves it (M4).
        // Without a host style the default chrome is sized for the display
        // (`shell::default_config`): a plot moved to a display of another
        // scale is registered afresh the same way.
        let created_at = *slot.default_scale.get_or_insert(frame.pixels_per_point);
        if frame.options.style.is_none()
            && (slot.applied_style.is_some() || created_at != frame.pixels_per_point)
        {
            let picked = renderer
                .monotonic_chart_ref(id)?
                .config()
                .picked_data
                .clone();
            let mut base = shell::default_config(frame.pixels_per_point);
            base.chart_area = renderer::layout::ChartArea(frame.panel);
            shell::leave_data_area(&mut base);
            slot.default_scale = Some(frame.pixels_per_point);
            let (mut config, series) = self.document(base, frame);
            config.picked_data = picked;
            // The new chart first: a refused one leaves the slot on the
            // chart it has.
            let fresh = renderer.register_monotonic_chart(config, series)?;
            let old = std::mem::replace(&mut id, fresh);
            slot.retarget(Target::Monotonic(id));
            slot.groups.clear();
            slot.spec = None;
            slot.applied_style = None;
            slot.applied_ink = None;
            renderer.monotonic_chart(old)?.remove()?;
        }
        // The host's edit, run below once this frame's writes are done.
        let edit = self.edit.take();
        let refs = self.refs();
        // The document: series and chrome, written when they changed. The
        // editor keeps the mapping; the layout fit below takes the sources.
        let spec = shell::fingerprint(|hasher| {
            shell::hash_frame(frame, hasher);
            for group in &self.groups {
                group.name.hash(hasher);
                for line in &group.lines {
                    line.name.hash(hasher);
                    line.channel.hash(hasher);
                    line.color.hash(hasher);
                    line.width.to_bits().hash(hasher);
                    line.fill.map(f32::to_bits).hash(hasher);
                }
            }
            edit.as_ref().map(|edit| edit.revision).hash(hasher);
        });
        slot.shape = Some(shell::fingerprint(|hasher| {
            frame.hidden.hash(hasher);
            for group in &self.groups {
                group.name.hash(hasher);
                for line in &group.lines {
                    line.name.hash(hasher);
                    line.channel.hash(hasher);
                }
            }
        }));
        let respec = slot.spec != Some(spec);
        // Whether this frame wrote the document: the host's edit runs after
        // the last write.
        let mut wrote = respec;
        if respec {
            let current = renderer.monotonic_chart_ref(id)?.config().clone();
            let (mut config, series) = self.document(current.clone(), frame);
            shell::keep_mapping(&current, &mut config);
            let mut chart = renderer.monotonic_chart(id)?;
            chart.set_series(series)?;
            chart
                .edit_config(|editor| editor.assign(config))?
                .map_err(|kind| renderer::FiggyError::InvalidConfig {
                    field: "config",
                    kind,
                })?;
            slot.spec = Some(spec);
            slot.applied_style = None;
            slot.applied_ink = None;
        }
        // Without a host style, the chrome's ink follows egui's mode.
        if frame.options.style.is_none() && slot.applied_ink.as_ref() != Some(frame.ink) {
            shell::write_ink(renderer, Target::Monotonic(id), frame.ink)?;
            slot.applied_ink = Some(frame.ink.clone());
            wrote = true;
        }
        let restyle = frame.options.style.as_ref().filter(|style| {
            slot.applied_style
                .as_ref()
                .is_none_or(|(applied, ppp)| applied != *style || *ppp != frame.pixels_per_point)
        });
        if let Some(style) = restyle {
            let ids = line_ids(&self.groups);
            let colors = self
                .groups
                .iter()
                .flat_map(|group| group.lines.iter().map(|line| line.color));
            let explicit = |series: &str| {
                ids.iter()
                    .zip(colors.clone())
                    .find(|(id, _)| *id == series)
                    .and_then(|(_, color)| color)
            };
            shell::apply_style(
                renderer,
                Target::Monotonic(id),
                style,
                frame.pixels_per_point,
                &explicit,
            )?;
            slot.applied_style = Some((style.clone(), frame.pixels_per_point));
            wrote = true;
        }
        // The host's edit, through the editor that keeps the mapping (M4):
        // an edit that would move it is refused, and the plot keeps the
        // document it wrote; the next frame writes it again and retries.
        if wrote && let Some(edit) = edit {
            let mut config = renderer.monotonic_chart_ref(id)?.config().clone();
            edit.apply(&mut config);
            config.chart_area = renderer::layout::ChartArea(
                renderer.monotonic_chart_ref(id)?.config().chart_area.0,
            );
            let assigned = renderer
                .monotonic_chart(id)?
                .edit_config(|editor| editor.assign(config))?
                .map_err(|kind| renderer::FiggyError::InvalidConfig {
                    field: "config",
                    kind,
                });
            if let Err(error) = assigned {
                slot.spec = None;
                return Err(error.into());
            }
        }
        // The data: a group never reduced, or whose revision moved, is
        // reduced again; one revision on with the new samples given merges
        // only them.
        // While the plot follows, an append slides the window; while it is
        // paused the window stays and the append only grows the data.
        let manual_x = frame.manual.map(|bounds| bounds.x());
        let mut reduced = false;
        // The series of a group whose buffer was replaced: a selection on
        // one names a sample of the old buffer, and ends.
        let ids = line_ids(&self.groups);
        let mut replaced: Vec<&str> = Vec::new();
        // Each shown group's step. The groups share the plot's x axis, so
        // a call that moves it takes every shown group at once (#618): one
        // full call of all of them, or one append of all of them.
        let mut steps: Vec<(&MonotonicGroup<'_>, Step<'_>)> = Vec::new();
        let mut first_line = 0;
        for group in &self.groups {
            let lines = first_line..first_line + group.lines.len();
            first_line = lines.end;
            if slot
                .groups
                .get(&group.name)
                .is_some_and(|(buffer, _, _)| *buffer != group.buffer)
            {
                replaced.extend(ids[lines].iter().map(String::as_str));
            }
            if !refs.iter().any(|shown| shown.group == group.name) {
                // Hidden: reduced from scratch when a line is shown again.
                slot.groups.remove(&group.name);
                continue;
            }
            // The data reduced last: the same buffer (or the host's source)
            // at a revision. A buffer that replaced it starts its own
            // revisions, which may match: it is reduced from scratch.
            let last = slot
                .groups
                .get(&group.name)
                .copied()
                .filter(|(buffer, _, _)| *buffer == group.buffer)
                .map(|(_, revision, pushed)| (revision, pushed));
            if last.map(|(revision, _)| revision) == Some(group.revision) {
                steps.push((group, Step::Keep));
                continue;
            }
            // What the new samples since the last reduction are: one
            // revision on for a host's source; for a buffer, every sample
            // pushed since, however many pushes (B6).
            let step = match (last, group.appended) {
                (Some((revision, _)), Some(Appended::Source(new)))
                    if revision.checked_add(1) == Some(group.revision) =>
                {
                    Step::Append(NewSamples::Lent(new))
                }
                (Some((_, pushed)), Some(Appended::Buffer(buffer)))
                    if buffer.since(pushed).is_some() =>
                {
                    Step::Append(NewSamples::Tail(buffer.tail(pushed)))
                }
                _ => Step::Full,
            };
            steps.push((group, step));
        }
        let newest = steps
            .iter()
            .map(|(group, _)| group.source.newest_x())
            .reduce(f64::max);
        // The window at the newest sample, at the span shown.
        let at_newest = |[min, max]: [f64; 2]| MonotonicRange::X {
            min: newest.unwrap_or(max) - (max - min),
            max: newest.unwrap_or(max),
        };
        let full = steps.iter().any(|(_, step)| matches!(step, Step::Full));
        let appends = steps
            .iter()
            .any(|(_, step)| matches!(step, Step::Append(_)));
        let mut chart = renderer.monotonic_chart(id)?;
        if full {
            match manual_x {
                Some(x) if frame.following => {
                    chart.set_monotonic_groups(&refs, at_newest(x))?;
                    slot.full_reductions += 1;
                }
                Some([min, max]) => {
                    chart.set_monotonic_groups(&refs, MonotonicRange::X { min, max })?;
                    slot.full_reductions += 1;
                }
                // The automatic bounds reduce them with an autoscale.
                None => reduced = true,
            }
        } else if appends {
            // While the plot follows, the append slides the window; while
            // it is paused the window stays and the append only grows the
            // data. A group with no new sample lends none.
            let unchanged: Vec<NoSamples> = steps
                .iter()
                .filter(|(_, step)| matches!(step, Step::Keep))
                .map(|(group, _)| NoSamples {
                    channels: group.source.channels(),
                })
                .collect();
            let mut none = unchanged.iter();
            let entries: Vec<MonotonicGroupRef<'_>> = steps
                .iter()
                .filter_map(|(group, step)| match step {
                    Step::Append(new) => Some(new.source().group(&group.name)),
                    Step::Keep => none
                        .next()
                        .map(|none| MonotonicGroupRef::new(&group.name, none)),
                    Step::Full => None,
                })
                .collect();
            let options = MonotonicAppend::new(frame.following);
            let slid = chart.append_monotonic_groups(&entries, options);
            if slid.is_err() && frame.following {
                // A slide the envelopes cannot make (the window was paused
                // while samples arrived beyond its edge): a full call at the
                // newest sample, from the sources.
                let shown = shell::bounds_of(chart.config()?).x();
                chart.set_monotonic_groups(&refs, at_newest(shown))?;
                slot.full_reductions += 1;
            } else {
                slid?;
                // A slide moves the window by the new samples' span: a
                // window that was not on the newest sample (one sample has
                // no span to autoscale to, so its axis stayed) would stay
                // off it. More than half a pixel column off, it is placed at
                // the newest sample.
                if frame.following
                    && let Some(newest) = newest
                {
                    let config = chart.config()?;
                    let shown = shell::bounds_of(config).x();
                    let width = config.data_area().map_or(1, |area| area.0.width);
                    let column = (shown[1] - shown[0]) / f64::from(width.max(1));
                    if (shown[1] - newest).abs() > 0.5 * column {
                        chart.set_monotonic_groups(&refs, at_newest(shown))?;
                        slot.full_reductions += 1;
                    }
                }
            }
        }
        for (group, step) in &steps {
            if !matches!(step, Step::Keep) {
                slot.groups.insert(
                    group.name.clone(),
                    (group.buffer, group.revision, group.pushed),
                );
            }
        }
        if reduced {
            slot.data_generation += 1;
        }
        // A group the host stopped showing is forgotten: shown again, it is
        // reduced from scratch (R2).
        slot.groups
            .retain(|name, _| self.groups.iter().any(|group| group.name == *name));
        // A pick on a line the plot no longer has (its group or the line
        // removed), or on a buffer that was replaced, ends. The others keep
        // theirs: series ids follow the lines (R2).
        let gone = |series: &str| replaced.contains(&series) || !ids.iter().any(|id| id == series);
        if slot
            .pointer
            .hovered
            .as_ref()
            .is_some_and(|hovered| gone(hovered.to_ref().series_id()))
        {
            slot.pointer.hovered = None;
        }
        let mut chart = renderer.monotonic_chart(id)?;
        let stale = chart
            .config()?
            .picked_data
            .as_ref()
            .is_some_and(|selection| selection.refs.iter().any(|picked| gone(picked.series_id())));
        if stale {
            chart.edit_config(|editor| *editor.picked_data() = None)?;
        }
        // The placement: a moved or resized rect is a resize with every
        // group's source, then a layout fit (M4).
        let mut chart = renderer.monotonic_chart(id)?;
        let placed = chart.config()?.chart_area.0 == frame.panel;
        if !placed {
            chart.resize(frame.panel, None, None, &refs)?;
        }
        if !placed || respec || restyle.is_some() {
            chart.fit_layout(&refs)?;
        }
        Ok(())
    }

    fn auto_fit(
        &mut self,
        renderer: &mut Renderer,
        slot: &mut WidgetSlot,
        axes: bool,
    ) -> Result<(), Error> {
        let Target::Monotonic(id) = slot.target else {
            return Err(Error::UnknownWidget);
        };
        // A live plot's fit is its full call: the group is reduced from the
        // source either way, and the host's bounds are written after it.
        let _ = axes;
        let refs = self.refs();
        if !refs.is_empty() {
            renderer
                .monotonic_chart(id)?
                .set_monotonic_groups(&refs, MonotonicRange::Autoscale)?;
            slot.full_reductions += 1;
        }
        Ok(())
    }

    fn set_bounds(
        &mut self,
        renderer: &mut Renderer,
        slot: &mut WidgetSlot,
        bounds: PlotBounds,
    ) -> Result<(), Error> {
        let Target::Monotonic(id) = slot.target else {
            return Err(Error::UnknownWidget);
        };
        let current = shell::bounds_of(renderer.monotonic_chart_ref(id)?.config());
        let mut chart = renderer.monotonic_chart(id)?;
        if current.x() != bounds.x() {
            // A pan or zoom of x is a full call at the new range, from the
            // lent sources of every shown group at once (M4, #618).
            let refs = self.refs();
            if !refs.is_empty() {
                chart.set_monotonic_groups(
                    &refs,
                    MonotonicRange::X {
                        min: bounds.min[0],
                        max: bounds.max[0],
                    },
                )?;
                slot.full_reductions += 1;
            }
        }
        if current.y() != bounds.y() {
            chart
                .edit_config(|editor| {
                    editor
                        .axis(renderer::layout::Side::Left)
                        .set_range(bounds.min[1], bounds.max[1])
                })?
                .map_err(|kind| renderer::FiggyError::InvalidConfig {
                    field: "left_y",
                    kind,
                })?;
        }
        // New ranges are new tick labels: where they need more room than
        // the plot leaves (a deeper zoom's wider y labels), the layout is
        // fitted to them, so they are not cut. A fit that moves the plot's
        // edges reduces every group again from its source (M4), so it is
        // made only when a band must grow: labels that shrink, or change
        // within the room they have, keep the plot where it is during a
        // zoom or pan (the next resize or restyle fits it).
        let key = label_key(chart.config()?);
        if current != bounds && slot.label_key != Some(key) {
            slot.label_key = Some(key);
            let config = chart.config()?;
            let measure = renderer::CpuTextMeasure::for_style(&config.draw_style);
            let fitted = renderer::layout::auto_layout(config, &measure);
            let grows = match (config.data_area(), fitted.data_area()) {
                (Ok(now), Ok(wanted)) => {
                    let (now, wanted) = (now.0, wanted.0);
                    wanted.x > now.x
                        || wanted.y > now.y
                        || wanted.x + wanted.width < now.x + now.width
                        || wanted.y + wanted.height < now.y + now.height
                }
                _ => false,
            };
            if grows {
                chart.fit_layout(&self.refs())?;
            }
        }
        Ok(())
    }

    fn resize_plot(
        &mut self,
        renderer: &mut Renderer,
        target: Target,
        panel: Rect,
        plot: Rect,
    ) -> Result<(), Error> {
        let Target::Monotonic(id) = target else {
            return Err(Error::UnknownWidget);
        };
        let refs = self.refs();
        renderer
            .monotonic_chart(id)?
            .resize(panel, Some(plot), None, &refs)?;
        Ok(())
    }

    fn legend_identities(&self) -> Vec<u64> {
        self.identities.clone()
    }

    fn newest_x(&self, hidden: &[u64]) -> Option<f64> {
        self.followed(hidden)
            .map(|group| group.source.newest_x())
            .reduce(f64::max)
    }

    fn oldest_x(&self, hidden: &[u64]) -> Option<f64> {
        self.followed(hidden)
            .map(|group| group.source.oldest_x())
            .reduce(f64::min)
    }
}

impl std::fmt::Debug for MonotonicGroup<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MonotonicGroup")
            .field("name", &self.name)
            .field("revision", &self.revision)
            .field("lines", &self.lines)
            .finish_non_exhaustive()
    }
}

/// What decides the width of the x and y axes' tick labels: the major
/// spacing (the decimals a label prints) and the decimal magnitude and sign
/// of each end of the range (the digits). A pan at one span moves none of
/// them until a label gains or loses a digit.
fn label_key(config: &renderer::Config) -> [u64; 6] {
    let end = |v: f64| {
        let magnitude = if v == 0.0 || !v.is_finite() {
            i64::MIN
        } else {
            v.abs().log10().floor() as i64
        };
        ((magnitude as u64) << 1) | u64::from(v.is_sign_negative())
    };
    let (x, y) = (&config.bottom_x, &config.left_y);
    [
        x.major_spacing.to_bits(),
        end(x.min),
        end(x.max),
        y.major_spacing.to_bits(),
        end(y.min),
        end(y.max),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hidden group's extent moves neither the follow nor the x
    /// navigation of the groups drawn (#618); with every group hidden, the
    /// extent of all of them holds the window.
    #[test]
    fn the_follow_reads_the_extent_of_the_shown_groups() {
        let fast = [vec![0.0_f32; 4]];
        let slow = [vec![0.0_f32; 3]];
        let fast = [fast[0].as_slice()];
        let slow = [slow[0].as_slice()];
        // fast spans [1, 4], slow [0, 10].
        let fast = renderer::monotonic::MonotonicSlices::new(1.0, 1.0, &fast);
        let slow = renderer::monotonic::MonotonicSlices::new(0.0, 5.0, &slow);
        let groups = vec![
            MonotonicGroup::new("fast", &fast).line(MonotonicLine::new("a")),
            MonotonicGroup::new("slow", &slow).line(MonotonicLine::new("b")),
        ];
        let identities = line_identities(&groups);
        let live = Live {
            groups,
            edit: None,
            identities: identities.clone(),
            hidden: Vec::new(),
        };
        assert_eq!(live.newest_x(&[]), Some(10.0));
        assert_eq!(live.oldest_x(&[]), Some(0.0));
        let slow_hidden = [identities[1]];
        assert_eq!(live.newest_x(&slow_hidden), Some(4.0));
        assert_eq!(live.oldest_x(&slow_hidden), Some(1.0));
        assert_eq!(live.newest_x(&identities), Some(10.0));
        assert_eq!(live.oldest_x(&identities), Some(0.0));
    }
}

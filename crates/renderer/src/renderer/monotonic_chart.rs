//! The monotonic chart handle (#271): a chart with monotonic-x line series
//! is registered by [`Renderer::register_monotonic_chart`] and reached only
//! through its [`MonotonicChartId`]. No general chart call takes that id, so
//! none can move a monotonic chart's x-to-pixel mapping: the type keeps
//! them apart. The handle's calls reuse the registry's own steps, so a
//! monotonic chart draws, picks and exports through the same paths as any
//! chart.

use super::*;
use crate::monotonic::{MonotonicAppend, MonotonicConfig, MonotonicSource, MonotonicUpdate};
use crate::renderer::monotonic::{MonotonicGroupRef, MonotonicRange, MonotonicSourceNeed};

/// A registered monotonic chart (#271). Issued by
/// [`Renderer::register_monotonic_chart`]; the general chart calls, which
/// take a [`ChartId`], cannot be given one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MonotonicChartId(pub(crate) ChartId);

/// A monotonic chart and the view it draws into, for
/// [`Renderer::prepare_monotonic`].
pub struct MonotonicChartDrawItem<'a> {
    pub chart: MonotonicChartId,
    pub view: &'a mut ChartView,
}

/// The calls of one monotonic chart (#271), from
/// [`Renderer::monotonic_chart`]. Four move its x-to-pixel mapping, and each
/// takes the groups' source: [`Self::set_monotonic`],
/// [`Self::append_monotonic`], [`Self::resize`] and [`Self::fit_layout`]
/// (the first two also for several groups at once,
/// [`Self::set_monotonic_groups`] and [`Self::append_monotonic_groups`]).
/// Everything else (the document through [`Self::edit_config`], the series,
/// the selection, picks) works with no source.
pub struct MonotonicChart<'r> {
    renderer: &'r mut Renderer,
    id: ChartId,
}

/// The read-only calls of one monotonic chart (#498), from
/// [`Renderer::monotonic_chart_ref`]: what [`MonotonicChart`] reads, through
/// a shared borrow. The reads borrow the renderer for `'r`.
#[derive(Clone, Copy)]
pub struct MonotonicChartRef<'r> {
    renderer: &'r Renderer,
    id: ChartId,
    state: &'r ChartRenderState,
}

impl Renderer {
    /// Registers a monotonic chart (#271): `config` and `series`, which may
    /// hold monotonic line series ([`SeriesConfig::monotonic_line`]) and any
    /// other series but a Feynman one (`RuleKind::MonotonicFeynman`, #468).
    /// Its monotonic series draw nothing until their group's
    /// first [`MonotonicChart::set_monotonic`]. Its layout is stored
    /// [`crate::LayoutState::Fixed`] whatever `config` says (#357): no draw
    /// moves its mapping (M4), and [`MonotonicChart::fit_layout`] fits it.
    pub fn register_monotonic_chart(
        &mut self,
        config: Config,
        series: Vec<SeriesConfig>,
    ) -> Result<MonotonicChartId> {
        // Only the chart's own four calls move its mapping (M4), so no draw
        // fits its layout: it is registered and kept `Fixed` (#357), and
        // `MonotonicChart::fit_layout` fits it.
        let mut config = config;
        config.layout_state = crate::LayoutState::Fixed;
        let result = super::registry::refuse_feynman_series(&series)
            .and_then(|()| refuse_docked_tracks(&config))
            .and_then(|()| self.register_chart_unreported(config, series, true, false))
            .map(MonotonicChartId);
        self.reported(result)
    }

    /// Sets the most threads a monotonic full call reduces on (#962): the
    /// full calls ([`MonotonicChart::set_monotonic`], `resize`, `fit_layout`
    /// and the exports that read a source) split the samples in view into
    /// whole pixel columns, one share per thread. A share holds at least
    /// 2M samples (the core's `MIN_SAMPLES_PER_THREAD`), so a view below 4M
    /// stays on the calling thread. 1 reduces on
    /// the calling thread only; 0 counts as 1. The threads live for the call
    /// only and write disjoint columns: no lock and no copy of the samples,
    /// and the kept points are the same for any count. Appends reduce on the
    /// calling thread. The default is the machine's threads, at most 4. In
    /// wasm every call runs on the calling thread, whatever is set.
    pub fn set_monotonic_threads(&mut self, threads: usize) {
        self.monotonic.threads = threads.max(1);
    }

    /// The most threads a monotonic full call reduces on
    /// ([`Self::set_monotonic_threads`]).
    pub fn monotonic_threads(&self) -> usize {
        self.monotonic.threads
    }

    /// The calls of monotonic chart `id`.
    pub fn monotonic_chart(&mut self, id: MonotonicChartId) -> Result<MonotonicChart<'_>> {
        if !self.chart_states.contains_key(&id.0) {
            return Err(FiggyError::UnknownChart { id: id.0 });
        }
        Ok(MonotonicChart {
            renderer: self,
            id: id.0,
        })
    }

    /// The read-only calls of monotonic chart `id` (#498): what
    /// [`MonotonicChart`] reads, through a shared borrow.
    pub fn monotonic_chart_ref(&self, id: MonotonicChartId) -> Result<MonotonicChartRef<'_>> {
        let state = self
            .chart_states
            .get(&id.0)
            .ok_or(FiggyError::UnknownChart { id: id.0 })?;
        Ok(MonotonicChartRef {
            renderer: self,
            id: id.0,
            state,
        })
    }

    /// [`Self::prepare_registered`] for monotonic charts: each item's chart
    /// drawn into its view, at its display placement.
    pub fn prepare_monotonic(
        &mut self,
        items: &mut [MonotonicChartDrawItem<'_>],
    ) -> Result<PreparedFrame> {
        self.frame_prepare();
        let mut registered = Vec::new();
        let result = registered
            .try_reserve_exact(items.len())
            .map_err(|error| FiggyError::StateAllocationFailed {
                resource: "monotonic draw items",
                reason: error.to_string(),
            })
            .and_then(|()| {
                registered.extend(items.iter_mut().map(|item| RegisteredChartDrawItem {
                    chart_id: item.chart.0,
                    view: &mut *item.view,
                }));
                self.prepare_registered_items_unreported(&mut registered)
            })
            .and_then(|frame| self.with_offscreen(frame));
        self.reported(result)
    }
}

/// A monotonic chart has no docked tracks (#647): a track's frame is
/// derived from its parent's plot, which no call but the chart's own four
/// may move (M4). Its subplot editor cannot add a dock.
fn refuse_docked_tracks(config: &Config) -> Result<()> {
    if config.subplots.iter().any(|subplot| subplot.dock.is_some()) {
        return Err(FiggyError::InvalidConfig {
            field: "subplots",
            kind: crate::RuleKind::SubplotDockMonotonic,
        });
    }
    Ok(())
}

impl<'r> MonotonicChartRef<'r> {
    /// The chart's handle.
    pub fn id(&self) -> MonotonicChartId {
        MonotonicChartId(self.id)
    }

    /// The document.
    pub fn config(&self) -> &'r Config {
        &self.state.config
    }

    /// The series.
    pub fn series(&self) -> &'r [SeriesConfig] {
        self.state.series.as_slice()
    }

    /// The selected element.
    pub fn selection(&self) -> Option<HitId> {
        self.state.selected
    }

    /// The selected part of the size legend (#798).
    pub fn size_legend_selection(&self) -> Option<crate::size_legend::SizeLegendRef> {
        self.state.size_legend_selected
    }

    /// The series whose group was never supplied: they draw nothing until
    /// its first [`MonotonicChart::set_monotonic`].
    pub fn needs_source(&self) -> Result<Vec<MonotonicSourceNeed>> {
        self.renderer.needs_source(self.id)
    }

    /// The kept point of series `series_id` with logical sample index
    /// `index`, `(x, y)` in data units, read from its envelope; `None` when
    /// the envelope does not keep it.
    pub fn kept_point(&self, series_id: &str, index: usize) -> Result<Option<(f64, f64)>> {
        self.renderer.kept_point_of(self.id, series_id, index)
    }

    /// The document as drawn on its display ([`ChartRef::display_config`]).
    pub fn display_config(&self) -> (std::borrow::Cow<'r, Config>, Rect, f32) {
        super::chart_handle::display_config_of(self.state)
    }

    /// The render stamp ([`ChartRef::render_stamp`]).
    pub fn render_stamp(&self) -> ChartRenderStamp {
        ChartRenderStamp {
            renderer_identity: self.renderer.renderer_identity,
            chart_id: self.id,
            desired: self.state.revisions.desired,
            raster: self.state.revisions.raster,
            annotation: self.state.revisions.annotation,
        }
    }

    /// What one series draws ([`ChartRef::series_draw_info`]).
    pub fn series_draw_info(&self, series_id: &str) -> Result<SeriesDrawInfo> {
        self.renderer.series_draw_info(self.id, series_id)
    }

    /// The selected rows of one series ([`ChartRef::selected_rows`], #651):
    /// a monotonic line's rows are logical sample indices (M6).
    pub fn selected_rows(&self, series_id: &str) -> Result<impl Iterator<Item = u32> + 'r> {
        self.renderer.selected_rows(self.id, series_id)
    }
}

impl MonotonicChart<'_> {
    /// The selected element.
    pub fn selection(&self) -> Result<Option<HitId>> {
        self.renderer.chart_selection(self.id)
    }

    /// The chart's handle.
    pub fn id(&self) -> MonotonicChartId {
        MonotonicChartId(self.id)
    }

    /// The document, read only.
    pub fn config(&self) -> Result<&Config> {
        self.renderer.chart_config(self.id)
    }

    /// The series, read only.
    pub fn series(&self) -> Result<&[SeriesConfig]> {
        self.renderer.chart_series(self.id)
    }

    /// Edits the document through a [`MonotonicConfig`]: everything but the
    /// x-to-pixel mapping (#271). The edit applies when it keeps the mapping
    /// ([`model::internal::monotonic::same_mapping`]); otherwise it is refused with
    /// `RuleKind::MonotonicMappingEdit` and changes nothing.
    pub fn edit_config<R>(
        &mut self,
        edit: impl FnOnce(&mut MonotonicConfig<'_>) -> R,
    ) -> Result<R> {
        let result = self.edit_config_unreported(edit);
        self.renderer.reported(result)
    }

    fn edit_config_unreported<R>(
        &mut self,
        edit: impl FnOnce(&mut MonotonicConfig<'_>) -> R,
    ) -> Result<R> {
        let current = self.renderer.chart_config(self.id)?;
        let mut config = current.clone();
        let value = edit(&mut MonotonicConfig::new(&mut config));
        if !model::internal::monotonic::same_mapping(current, &config) {
            return Err(FiggyError::InvalidConfig {
                field: "config",
                kind: crate::RuleKind::MonotonicMappingEdit,
            });
        }
        self.renderer.set_chart_config_unreported(self.id, config)?;
        Ok(value)
    }

    /// Replaces the series: a style, a channel, a group, series added or
    /// removed. A Feynman series is refused (`RuleKind::MonotonicFeynman`). A series of a group never supplied draws nothing until its
    /// first [`Self::set_monotonic`]. A group whose series fit their y
    /// range to the view (`MonotonicLineSeries::fit_y`) is fitted at once,
    /// from the envelope it holds: turning the fit on needs no source.
    pub fn set_series(&mut self, series: Vec<SeriesConfig>) -> Result<()> {
        let result = super::registry::refuse_feynman_series(&series)
            .and_then(|()| self.renderer.set_chart_series_unreported(self.id, series))
            .and_then(|()| self.renderer.fit_monotonic_y_to_view(self.id));
        self.renderer.reported(result)
    }

    /// The full call of group `group` (#271): every series of the chart that
    /// names the group is reduced in full from `source` (its values, `start`
    /// and `interval`) at the mapping it is drawn at, and its envelope
    /// uploaded. The only call that sets the x range of the group's axes:
    /// [`MonotonicRange::X`] writes it (the rest of the axis stays),
    /// [`MonotonicRange::Autoscale`] fits it to the samples' span and each y
    /// axis the group draws on, padded by 5 %, to the values every monotonic
    /// series on that axis keeps (this group's and any other's). Reads only
    /// the visible samples and one on each side; keeps no reference to the
    /// source.
    pub fn set_monotonic<S: MonotonicSource + ?Sized>(
        &mut self,
        group: &str,
        source: &S,
        range: MonotonicRange,
    ) -> Result<MonotonicUpdate> {
        self.renderer.set_monotonic(self.id, group, source, range)
    }

    /// The append call of group `group` (#271): `new` holds only the new
    /// samples, which continue the full call's grid (its `start` and
    /// `interval` are not read). With [`MonotonicAppend::sliding`] the x
    /// range moves by exactly their span. Never reads earlier samples.
    pub fn append_monotonic<S: MonotonicSource>(
        &mut self,
        group: &str,
        new: &S,
        options: MonotonicAppend,
    ) -> Result<MonotonicUpdate> {
        self.renderer.append_monotonic(self.id, group, new, options)
    }

    /// The full call of several groups at once (#618), for groups that
    /// share an x axis (series sampled at other rates or starts on one time
    /// axis): every group in `sources` is reduced in full from its source,
    /// in one atomic call. [`MonotonicRange::X`] writes the range to the
    /// axes their series are drawn against; [`MonotonicRange::Autoscale`]
    /// fits it to the union of the sources' spans and each y axis to every
    /// monotonic series on it. A group on a moved axis left out of
    /// `sources` refuses the call with
    /// [`FiggyError::MonotonicSourceRequired`] and nothing changes; a group
    /// named twice is refused (`RuleKind::MonotonicGroupRepeated`). Returns
    /// each group's update, in `sources`' order. Keeps no reference to a
    /// source. [`Self::set_monotonic`] is this call with one group.
    pub fn set_monotonic_groups(
        &mut self,
        sources: &[MonotonicGroupRef<'_>],
        range: MonotonicRange,
    ) -> Result<Vec<MonotonicUpdate>> {
        self.renderer.set_monotonic_groups(self.id, sources, range)
    }

    /// The append call of several groups at once (#618): each entry of
    /// `new` holds only that group's new samples, which continue its own
    /// full call's grid (an entry may hold none). With
    /// [`MonotonicAppend::sliding`] every group moves by the same distance,
    /// the largest span (`new samples × interval`) among the entries, so
    /// groups of other rates appended for the same time slide together. A
    /// group on a moved axis left out of `new` refuses the call and nothing
    /// changes; a group named twice is refused
    /// (`RuleKind::MonotonicGroupRepeated`). Returns each group's update, in
    /// `new`'s order. Never reads earlier samples.
    pub fn append_monotonic_groups(
        &mut self,
        new: &[MonotonicGroupRef<'_>],
        options: MonotonicAppend,
    ) -> Result<Vec<MonotonicUpdate>> {
        self.renderer.append_monotonic_groups(self.id, new, options)
    }

    /// The resize (#271): the chart area, the plot area (data area, in
    /// document pixels) a plot-area resize proposes (`None` keeps the
    /// margins), and the display surface (`None`: no display). Each group
    /// whose series it moves to other device pixels is reduced again from
    /// its source in `monotonic`. Atomic: without a source a moved group
    /// needs, refused with [`FiggyError::MonotonicSourceRequired`] and
    /// nothing changes; a plot rect the margins cannot place is refused
    /// with `RuleKind::NoFeasibleLayout`.
    pub fn resize(
        &mut self,
        chart_area: crate::layout::Rect,
        plot_area: Option<crate::layout::Rect>,
        surface: Option<(u32, u32)>,
        monotonic: &[MonotonicGroupRef<'_>],
    ) -> Result<()> {
        self.renderer
            .resize_monotonic(self.id, chart_area, plot_area, surface, monotonic)
    }

    /// Fits the layout to the labels and titles (`layout::auto_layout`,
    /// measured with the chart's font) and applies it (#271). It can move
    /// the plot's edges, so it takes the sources of the groups it moves,
    /// refused as [`Self::resize`] is without them.
    pub fn fit_layout(&mut self, monotonic: &[MonotonicGroupRef<'_>]) -> Result<()> {
        self.renderer.fit_layout(self.id, monotonic)
    }

    /// Steps the selection ([`ChartMut::step_selection`]): a monotonic
    /// point over the kept points.
    pub fn step_selection(&mut self, dx: i32, dy: i32) -> Result<bool> {
        self.renderer.step_chart_selection(self.id, dx, dy)
    }

    /// Selects a chart element ([`ChartMut::set_selection`]).
    pub fn set_selection(&mut self, selected: Option<HitId>) -> Result<()> {
        self.renderer.set_chart_selection(self.id, selected)
    }

    /// Selects a part of the size legend
    /// ([`ChartMut::set_size_legend_selection`], #798).
    pub fn set_size_legend_selection(
        &mut self,
        part: Option<crate::size_legend::SizeLegendRef>,
    ) -> Result<()> {
        self.renderer.set_chart_size_legend_selection(self.id, part)
    }

    /// Shows the snap guides of the decoration drag in progress with the
    /// selection box ([`ChartMut::set_snap_guides`], #440). Chrome
    /// only: the x-to-pixel mapping and the document are untouched.
    pub fn set_snap_guides(&mut self, guides: crate::layout::SnapGuides) -> Result<()> {
        self.renderer.set_chart_snap_guides(self.id, guides)
    }

    /// A typed data pick ([`ChartMut::pick_data`]): a monotonic
    /// series reports the logical sample index of a kept point.
    pub fn pick_data(&mut self, request: GpuPickRequest) -> Result<crate::GpuDataPickTicket> {
        self.renderer.pick_chart_data(self.id, request)
    }

    /// A point pick ([`ChartMut::pick`]).
    pub fn pick(
        &mut self,
        request: GpuPickRequest,
    ) -> crate::Result<crate::gpu_pick::GpuPickTicket> {
        self.renderer.pick_chart(self.id, request)
    }

    /// The nearest-datum pick ([`ChartMut::pick_nearest`], #381): a
    /// monotonic series answers the logical sample index of the kept point
    /// nearest to the cursor, mapped through the envelope its columns were
    /// written from, without the source.
    pub fn pick_nearest(
        &mut self,
        request: GpuPickRequest,
    ) -> crate::Result<crate::gpu_pick::NearestPickTicket> {
        self.renderer.pick_chart_nearest(self.id, request)
    }

    /// Builds the chart's GPU picker
    /// ([`ChartMut::prepare_picking`]).
    pub fn prepare_picking(&mut self) -> crate::Result<()> {
        self.renderer.prepare_gpu_picking_for_chart(self.id)
    }

    /// Removes the chart, its envelopes and their columns
    /// ([`ChartMut::remove`]).
    pub fn remove(self) -> Result<()> {
        self.renderer.remove_chart(self.id)
    }
}

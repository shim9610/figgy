//! The calls that move the x-to-pixel mapping: the full call, `resize`,
//! `fit_layout` and `append_monotonic`.

use super::*;

impl Renderer {
    /// The full call of a monotonic group (#271): reduce `source` (the
    /// group's whole data, with its `start` and `interval`) in full for every
    /// series of chart `chart` that names group `group`, at the x-to-pixel
    /// mapping each is drawn at, and upload each series' envelope to its two
    /// pool columns. With it `range` sets the x range of the axes the
    /// group's series are drawn against: the only call that does
    /// ([`MonotonicRange::X`]), or fits it to the samples and the y range to
    /// the values this reduction keeps ([`MonotonicRange::Autoscale`]: the
    /// x range `start ..= start + (len - 1) × interval` by arithmetic, the y
    /// range padded by 5 % on each side; a display parameter, rule 1, read
    /// with no other pass over the data). An extent without width (one
    /// sample, a constant channel) leaves its axis as it is.
    ///
    /// Reads only the visible samples and one on each side; keeps no
    /// reference to the source. Fails with [`FiggyError::UnknownMonotonicGroup`]
    /// when no series of the chart names the group, with
    /// [`FiggyError::Monotonic`] for the core's errors (an invalid grid, an x
    /// axis that is not linear and unbroken), with
    /// [`FiggyError::InvalidConfig`] for an x range that is not finite and
    /// increasing, and with [`FiggyError::InvalidSeriesConfig`] for a channel
    /// past the source's or envelope columns another series or chart owns.
    pub(in crate::renderer) fn set_monotonic<S: MonotonicSource + ?Sized>(
        &mut self,
        chart: ChartId,
        group: &str,
        source: &S,
        range: MonotonicRange,
    ) -> Result<MonotonicUpdate> {
        let result = range
            .x_range(
                source.start(),
                source.start() + source.len().saturating_sub(1) as f64 * source.interval(),
            )
            .and_then(|x| {
                self.with_monotonic_follow(chart, &|name| name == group, range.follow(), |r| {
                    r.set_monotonic_unreported(
                        chart,
                        group,
                        x,
                        range == MonotonicRange::Autoscale,
                        &mut |envelope, mapping| envelope.set_monotonic(source, mapping),
                    )
                })
            });
        let result = self.then_fit_y(chart, result);
        self.reported(result)
    }

    /// The full call of several groups at once (#618): every group in
    /// `sources` is reduced in full from its source at the mapping each of
    /// its series is drawn at, in one plan, as [`Self::set_monotonic`]
    /// reduces one. [`MonotonicRange::Autoscale`] fits the x range to the
    /// union of the sources' spans and each y axis the groups draw on to
    /// the values every monotonic series on it keeps. Atomic: a group on a
    /// moved axis that `sources` leaves out refuses the call with
    /// [`FiggyError::MonotonicSourceRequired`], and nothing changes. A
    /// group named twice is refused (`RuleKind::MonotonicGroupRepeated`), a
    /// group no series names with [`FiggyError::UnknownMonotonicGroup`].
    /// Returns each group's update, in `sources`' order.
    pub(in crate::renderer) fn set_monotonic_groups(
        &mut self,
        chart: ChartId,
        sources: &[MonotonicGroupRef<'_>],
        range: MonotonicRange,
    ) -> Result<Vec<MonotonicUpdate>> {
        let result = self.set_monotonic_groups_checked(chart, sources, range);
        let result = self.then_fit_y(chart, result);
        self.reported(result)
    }

    fn set_monotonic_groups_checked(
        &mut self,
        chart: ChartId,
        sources: &[MonotonicGroupRef<'_>],
        range: MonotonicRange,
    ) -> Result<Vec<MonotonicUpdate>> {
        let Some(first) = sources.first() else {
            return Ok(Vec::new());
        };
        super::plan::refuse_repeated_groups(sources.iter().map(|data| data.group))?;
        for data in sources {
            self.monotonic_members(chart, data.group)?;
        }
        let (oldest, newest) =
            sources
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(min, max), data| {
                    let source = data.source;
                    let start = source.start();
                    let end = start + source.len().saturating_sub(1) as f64 * source.interval();
                    (min.min(start), max.max(end))
                });
        let x = range.x_range(oldest, newest)?;
        let autoscale = range == MonotonicRange::Autoscale;
        let mut updates = Vec::new();
        updates.try_reserve_exact(sources.len()).map_err(|error| {
            FiggyError::StateAllocationFailed {
                resource: "monotonic group updates",
                reason: error.to_string(),
            }
        })?;
        updates.resize(sources.len(), None);
        let mut lend =
            |name: &str, envelope: &mut MonotonicEnvelope, mapping: &MonotonicMapping| {
                let index = sources.iter().position(|data| data.group == name)?;
                let built = envelope.set_monotonic_ref(sources[index].source, mapping);
                if let Ok(built) = &built {
                    updates[index].get_or_insert(*built);
                }
                Some(built)
            };
        let lent = |name: &str| sources.iter().any(|data| data.group == name);
        self.with_monotonic_follow(chart, &lent, range.follow(), |r| {
            r.set_monotonic_groups_unreported(chart, &lent, first.group, x, autoscale, &mut lend)
        })?;
        updates
            .into_iter()
            .map(|update| update.ok_or(FiggyError::internal("a monotonic group has a member")))
            .collect()
    }

    /// Resizes chart `chart` (#271): its document's chart area to
    /// `chart_area`, its plot (data area, in document pixels) to `plot_area`
    /// (`None` keeps the margins: the plot follows the chart area), and the
    /// display surface it is shown on to `surface` (`None`: no display, as
    /// [`ChartMut::set_display`] takes it). The resize call of a chart with
    /// monotonic series, for a canvas or chart-area resize and for a
    /// plot-area resize alike: each monotonic group whose series this moves
    /// to another plot width is reduced again from its source in `monotonic`
    /// in the same call; a group whose mapping stays needs none.
    ///
    /// Atomic: the document, the display and the envelopes are planned and
    /// checked together before any is written. Without a source a moved
    /// group needs, the call is refused the same way and changes nothing; a
    /// plot rect the margins cannot place inside the chart area is refused
    /// with [`FiggyError::InvalidConfig`] (`RuleKind::NoFeasibleLayout`).
    pub(in crate::renderer) fn resize_monotonic(
        &mut self,
        chart: ChartId,
        chart_area: crate::layout::Rect,
        plot_area: Option<crate::layout::Rect>,
        surface: Option<(u32, u32)>,
        monotonic: &[MonotonicGroupRef<'_>],
    ) -> Result<()> {
        let result =
            self.resize_monotonic_unreported(chart, chart_area, plot_area, surface, monotonic);
        let result = self.then_fit_y(chart, result);
        self.reported(result)
    }

    fn resize_monotonic_unreported(
        &mut self,
        chart: ChartId,
        chart_area: crate::layout::Rect,
        plot_area: Option<crate::layout::Rect>,
        surface: Option<(u32, u32)>,
        monotonic: &[MonotonicGroupRef<'_>],
    ) -> Result<()> {
        let state = self
            .chart_states
            .get(&chart)
            .ok_or(FiggyError::UnknownChart { id: chart })?;
        let mut config = state.config.clone();
        config.chart_area = crate::layout::ChartArea(chart_area);
        if let Some(plot) = plot_area {
            place_plot_area(&mut config, plot)?;
        }
        // Its insets keep their place in the plot they are nested in (#392).
        if state.config.has_insets() {
            config.follow_parent_areas(&state.config, None);
        }
        let config = self.prepared_chart_config(chart, config)?;
        let state = self
            .chart_states
            .get(&chart)
            .ok_or(FiggyError::UnknownChart { id: chart })?;
        let config_changes = state.config != config;
        let surface_changes = state.display.as_ref().map(|display| display.surface) != surface;
        if !config_changes && !surface_changes {
            return Ok(());
        }
        // One plan for the document and the display together: a refusal
        // comes before anything is written.
        let placement = if surface_changes {
            Placement::Surface(surface)
        } else {
            Placement::Current
        };
        let touched = self.reconcile_monotonic(
            chart,
            Some(&config),
            None,
            placement,
            &mut lend_refs(monotonic),
        )?;
        let result = self.commit_resize(
            chart,
            config_changes.then_some(config),
            surface_changes.then_some(surface),
        );
        if result.is_err() && touched {
            self.forget_monotonic_chart(chart);
        }
        result
    }

    /// Writes a resize's display and document. A commit fails only before it
    /// writes, so a document that fails after the display was written puts
    /// the display back: no half-applied resize remains.
    fn commit_resize(
        &mut self,
        chart: ChartId,
        config: Option<Config>,
        surface: Option<Option<(u32, u32)>>,
    ) -> Result<()> {
        let mut previous = None;
        if let Some(surface) = surface {
            let display = self
                .chart_states
                .get_mut(&chart)
                .ok_or(FiggyError::UnknownChart { id: chart })?
                .display
                .take();
            if let Err(error) = self.commit_chart_display(chart, surface) {
                self.restore_display(chart, display);
                return Err(error);
            }
            previous = Some(display);
        }
        if let Some(config) = config
            && let Err(error) = self.commit_chart_config(chart, config)
        {
            if let Some(display) = previous {
                self.restore_display(chart, display);
            }
            return Err(error);
        }
        Ok(())
    }

    fn restore_display(&mut self, chart: ChartId, display: Option<ChartDisplay>) {
        if let Some(state) = self.chart_states.get_mut(&chart) {
            state.display = display;
        }
    }

    /// Fits chart `chart`'s layout to its labels and titles
    /// ([`crate::layout::auto_layout`], measured with the font its draw
    /// style renders) and applies it (#271): the auto-layout of a registered
    /// chart. It can move the plot's edges, so each monotonic group whose
    /// series it moves is reduced again from its source in `monotonic` in
    /// the same call; without a source a moved group needs, the call is
    /// refused with [`FiggyError::MonotonicSourceRequired`] and changes
    /// nothing. A chart without monotonic series takes no source.
    pub(in crate::renderer) fn fit_layout(
        &mut self,
        chart: ChartId,
        monotonic: &[MonotonicGroupRef<'_>],
    ) -> Result<()> {
        let result = self.fit_layout_unreported(chart, monotonic);
        let result = self.then_fit_y(chart, result);
        self.reported(result)
    }

    fn fit_layout_unreported(
        &mut self,
        chart: ChartId,
        monotonic: &[MonotonicGroupRef<'_>],
    ) -> Result<()> {
        let config = self
            .chart_states
            .get(&chart)
            .ok_or(FiggyError::UnknownChart { id: chart })?
            .config
            .clone();
        let measure = crate::CpuTextMeasure::for_style(&config.draw_style);
        let laid_out = crate::layout::auto_layout(&config, &measure);
        self.set_chart_config_lent(chart, laid_out, &mut lend_refs(monotonic))
    }

    /// The append call of a monotonic group (#271): `new` holds only the new
    /// samples of every channel; sample `j` of it is the group's logical
    /// sample `len + j`. The renderer compares nothing and never changes the
    /// scale: the new samples inside the kept columns are merged into the
    /// envelope and later ones are counted, not kept. With
    /// [`MonotonicAppend::sliding`] the window keeps its length: the chart's
    /// x range moves by exactly `new.len() × interval`, written to the
    /// document (the x axis of each panel the group is drawn on), and the
    /// columns that left are dropped. Never reads earlier samples, so the
    /// host may drop them; the new samples continue the grid of the full
    /// call, so `new`'s `start` and `interval` are not read.
    pub(in crate::renderer) fn append_monotonic<S: MonotonicSource>(
        &mut self,
        chart: ChartId,
        group: &str,
        new: &S,
        options: MonotonicAppend,
    ) -> Result<MonotonicUpdate> {
        // A following group slides whatever the options say (#587).
        let options = options.with_sliding(options.sliding || self.monotonic_follows(chart, group));
        let result =
            self.append_monotonic_unreported(chart, group, options.sliding, &mut |envelope| {
                envelope.append_monotonic(new, options)
            });
        let result = self.then_fit_y(chart, result);
        self.reported(result)
    }

    /// The append call of several groups at once (#618): each entry of
    /// `new` lends only that group's new samples, which continue its own
    /// grid (an entry with no new sample is allowed). With
    /// [`MonotonicAppend::sliding`] every group's window moves by the same
    /// distance, the largest span among the entries (`new samples ×
    /// interval`), so groups sampled at other rates and appended for the
    /// same time move together; each drops the columns that left. A group
    /// on a moved axis that `new` leaves out refuses the call, and nothing
    /// changes. A group named twice is refused
    /// (`RuleKind::MonotonicGroupRepeated`). Returns each group's update,
    /// in `new`'s order.
    pub(in crate::renderer) fn append_monotonic_groups(
        &mut self,
        chart: ChartId,
        new: &[MonotonicGroupRef<'_>],
        options: MonotonicAppend,
    ) -> Result<Vec<MonotonicUpdate>> {
        let result = self.append_monotonic_groups_checked(chart, new, options);
        let result = self.then_fit_y(chart, result);
        self.reported(result)
    }

    fn append_monotonic_groups_checked(
        &mut self,
        chart: ChartId,
        new: &[MonotonicGroupRef<'_>],
        options: MonotonicAppend,
    ) -> Result<Vec<MonotonicUpdate>> {
        let mut groups = Vec::new();
        groups
            .try_reserve_exact(new.len())
            .map_err(|error| FiggyError::StateAllocationFailed {
                resource: "monotonic append groups",
                reason: error.to_string(),
            })?;
        groups.extend(new.iter().map(|data| data.group));
        // A following group slides whatever the options say (#587), and the
        // groups of one call slide together.
        let follows = groups
            .iter()
            .any(|group| self.monotonic_follows(chart, group));
        let options = options.with_sliding(options.sliding || follows);
        // Each entry's grid and logical length before the append, each on
        // its own group's grid (the new samples' `start` and `interval`
        // are not read). A group not built yet is refused by the append
        // itself.
        let grid = |data: &MonotonicGroupRef<'_>| {
            let envelope = self
                .monotonic
                .groups
                .get(&chart)?
                .get(data.group)?
                .panels
                .first()?;
            Some((*envelope.grid()?, envelope.len()))
        };
        let by = if follows {
            // Following, the window ends at the newest sample of the groups
            // (#587): it moves by how far that newest sample moves, which
            // is less than the largest span when a lagging group appends
            // more without passing the others.
            let newest = |extra: bool| {
                new.iter()
                    .filter_map(|data| {
                        let (grid, len) = grid(data)?;
                        let added = if extra { data.source.len() } else { 0 };
                        (len + added).checked_sub(1).map(|last| grid.x(last))
                    })
                    .fold(f64::NEG_INFINITY, f64::max)
            };
            let moved = newest(true) - newest(false);
            if moved.is_finite() {
                moved.max(0.0)
            } else {
                0.0
            }
        } else {
            // The distance every group slides: the largest span among the
            // entries.
            new.iter()
                .filter_map(|data| {
                    let (grid, _) = grid(data)?;
                    Some(data.source.len() as f64 * grid.interval())
                })
                .fold(0.0, f64::max)
        };
        self.append_groups_unreported(chart, &groups, options.sliding, &mut |index, envelope| {
            let source = new[index].source;
            if options.sliding {
                envelope.append_monotonic_by_ref(source, by)
            } else {
                envelope.append_monotonic_ref(source, options)
            }
        })
    }
}

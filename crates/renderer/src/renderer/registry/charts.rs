//! Registering, reading and replacing charts, their configs and their series.

use super::*;

impl Renderer {
    /// Move chart `chart`'s first typed data selection by `dx` along its
    /// series and `dy` across series, and return whether it moved
    /// ([`Config::step_selection`]). A point of a monotonic series (#271)
    /// steps over the points its envelope keeps, in x order; `dy` moves it
    /// to the previous or next monotonic series of the chart, at the kept
    /// point nearest its index. Every other selection steps as
    /// `Config::step_selection` steps it, over the registered column
    /// lengths.
    pub(crate) fn step_chart_selection(
        &mut self,
        chart: ChartId,
        dx: i32,
        dy: i32,
    ) -> Result<bool> {
        let result = self.step_chart_selection_unreported(chart, dx, dy);
        self.reported(result)
    }

    fn step_chart_selection_unreported(
        &mut self,
        chart: ChartId,
        dx: i32,
        dy: i32,
    ) -> Result<bool> {
        self.check_device_and_pool()?;
        let state = self
            .chart_states
            .get(&chart)
            .ok_or(FiggyError::UnknownChart { id: chart })?;
        let mut config = state.config.clone();
        let selected = config
            .picked_data
            .as_ref()
            .and_then(|s| s.refs.first())
            .cloned();
        let moved = match selected {
            #[cfg(feature = "monotonic")]
            Some(PickedDataRef::Point {
                series_id,
                point_index,
                ..
            }) if state
                .series
                .iter()
                .any(|s| s.series_id == series_id && s.monotonic().is_some()) =>
            {
                let Some(next) =
                    self.stepped_monotonic(&state.series, &series_id, point_index, dx, dy)
                else {
                    return Ok(false);
                };
                let Some(current) = config.picked_data.as_mut().and_then(|s| s.refs.first_mut())
                else {
                    return Ok(false);
                };
                if *current == next {
                    return Ok(false);
                }
                *current = next;
                true
            }
            _ => {
                let pool = &self.pool;
                let sources = &self.streaming_sources;
                config
                    .step_selection(&state.series, dx, dy, |column| {
                        pool.slot(column)
                            .map(|slot| slot.len_values)
                            .or_else(|| {
                                sources
                                    .get(column)
                                    .and_then(|source| usize::try_from(source.len).ok())
                            })
                            .or_else(|| {
                                pool.triangles(column)
                                    .map(|triangles| triangles.stats().triangles as usize * 3)
                            })
                            // A polygon series' ragged vertex column: one
                            // group per polygon (#650).
                            .or_else(|| {
                                pool.ragged_stats(column).map(|stats| stats.groups as usize)
                            })
                            // A tree column (#646) holds one row per node.
                            .or_else(|| pool.tree(column).map(|tree| tree.stats().nodes as usize))
                            // A flow column (#678) holds one row per link.
                            .or_else(|| pool.flow(column).map(|flow| flow.stats().links as usize))
                            // A fish column (#674): one row per clone.
                            .or_else(|| pool.fish_stats(column).map(|stats| stats.clones as usize))
                    })
                    .map_err(|kind| FiggyError::InvalidConfig {
                        field: "picked_data",
                        kind,
                    })?
            }
        };
        if moved {
            self.set_chart_config_unreported(chart, config)?;
        }
        Ok(moved)
    }

    /// Current renderer-owned visual state identity.
    pub fn visual_revision(&self) -> RenderRevision {
        self.visual_revision
    }

    #[cfg(test)]
    pub(crate) fn visual_stamp(&self) -> RendererVisualStamp {
        RendererVisualStamp {
            revision: self.visual_revision,
            font_generation: crate::text_render::font_generation(),
        }
    }

    /// Chart composition order. This slice, never `HashMap` iteration order,
    /// defines panel ordering for renderer-owned composition.
    pub fn chart_order(&self) -> &[ChartId] {
        &self.chart_order
    }

    /// Every registered chart, the general ones in [`Self::chart_order`]
    /// and then the monotonic ones (#271): what internal passes over the
    /// charts walk.
    pub(in crate::renderer) fn every_chart(&self) -> impl Iterator<Item = &ChartId> + '_ {
        self.chart_order.iter().chain(&self.monotonic_order)
    }

    pub(in crate::renderer) fn chart_count(&self) -> usize {
        self.chart_order.len() + self.monotonic_order.len()
    }

    pub(crate) fn chart_config(&self, id: ChartId) -> Result<&Config> {
        self.chart_states
            .get(&id)
            .map(|state| &state.config)
            .ok_or(FiggyError::UnknownChart { id })
    }

    pub(crate) fn chart_series(&self, id: ChartId) -> Result<&[SeriesConfig]> {
        self.chart_states
            .get(&id)
            .map(|state| state.series.as_slice())
            .ok_or(FiggyError::UnknownChart { id })
    }

    /// What one series of a renderer-owned chart draws right now — and whether
    /// the data made it smaller than the declaration asked for.
    ///
    /// The reporting window for the smallest-common-extent rule: a length mismatch is drawn to the
    /// smallest common extent, never raised as an error, so this is how a host
    /// learns that its 11-edge / 9-count histogram describes 9 bars. Reads current
    /// logical lengths, so the answer follows a replacement without a re-prepare.
    /// This is the complete declared extent, not streaming progress.
    /// The selected rows of series `series_id` (#651): the row of every
    /// data selection in `Config::picked_data.refs` that names the series,
    /// in ref order, borrowing the config. See [`ChartRef::selected_rows`].
    pub(crate) fn selected_rows(
        &self,
        id: ChartId,
        series_id: &str,
    ) -> Result<impl Iterator<Item = u32> + '_> {
        let state = self
            .chart_states
            .get(&id)
            .ok_or(FiggyError::UnknownChart { id })?;
        let series = state
            .series
            .iter()
            .find(|series| series.series_id == series_id)
            .ok_or_else(|| FiggyError::InvalidSeriesConfig {
                series_id: series_id.to_string(),
                kind: crate::RuleKind::SeriesNotInChart,
            })?;
        let x_cells = matrix_x_cells(series, |id| {
            self.pool.handle_for(id).map_or(0, |h| h.len_values)
        });
        let primary = SelectionRowSpace::of(&series.render_type);
        let refs = state
            .config
            .picked_data
            .as_ref()
            .map_or(&[][..], |selection| selection.refs.as_slice());
        let series_id = series.series_id.as_str();
        Ok(refs
            .iter()
            .filter(move |reference| reference.series_id() == series_id)
            .filter_map(move |reference| primary.row(reference, x_cells))
            .filter_map(|row| u32::try_from(row).ok()))
    }

    pub(crate) fn series_draw_info(&self, id: ChartId, series_id: &str) -> Result<SeriesDrawInfo> {
        let state = self
            .chart_states
            .get(&id)
            .ok_or(FiggyError::UnknownChart { id })?;
        let series = state
            .series
            .iter()
            .find(|series| series.series_id == series_id)
            .ok_or_else(|| FiggyError::InvalidSeriesConfig {
                series_id: series_id.to_string(),
                kind: crate::RuleKind::SeriesNotInChart,
            })?;
        let mut info = series_draw_info_from_pool(
            &(&self.pool, &self.streaming_sources),
            series,
            state.config.drawn_z_column(series),
        );
        // A monotonic group whose channels differ in length draws their
        // common extent (#271).
        if series.monotonic().is_some() {
            info.truncated = self.monotonic.truncated(series);
        }
        // A link naming a row past its bars' rows draws nothing (#357): the
        // declaration asked for more than the data supports.
        if let Some(links) = series.render_type.range_links() {
            let rows = state
                .series
                .iter()
                .find(|s| s.series_id == links.bars && s.render_type.range_bars().is_some())
                .map_or(0, |bars| {
                    series_draw_info_from_pool(
                        &(&self.pool, &self.streaming_sources),
                        bars,
                        state.config.drawn_z_column(bars),
                    )
                    .drawn_count
                });
            info.truncated = links
                .links
                .iter()
                .any(|l| u64::from(l.from) >= rows || u64::from(l.to) >= rows);
        }
        Ok(info)
    }

    /// The monotonic chart handle's selection read (#620: with that
    /// feature), and the tests'.
    #[cfg(any(test, feature = "monotonic"))]
    pub(crate) fn chart_selection(&self, id: ChartId) -> Result<Option<HitId>> {
        self.chart_states
            .get(&id)
            .map(|state| state.selected)
            .ok_or(FiggyError::UnknownChart { id })
    }

    #[cfg(test)]
    pub(crate) fn chart_render_stamp(&self, id: ChartId) -> Result<ChartRenderStamp> {
        let state = self
            .chart_states
            .get(&id)
            .ok_or(FiggyError::UnknownChart { id })?;
        Ok(ChartRenderStamp {
            renderer_identity: self.renderer_identity,
            chart_id: id,
            desired: state.revisions.desired,
            raster: state.revisions.raster,
            annotation: state.revisions.annotation,
        })
    }

    #[cfg(test)]
    pub(crate) fn chart_view_state(&self, id: ChartId) -> Result<ChartViewState> {
        self.chart_states
            .get(&id)
            .map(|state| ChartViewState::from_config(&state.config))
            .ok_or(FiggyError::UnknownChart { id })
    }

    /// Register one renderer-owned chart. The id issuer and visual revision
    /// are checked before any state is published.
    /// A monotonic line series lives only in a monotonic chart
    /// ([`Self::register_monotonic_chart`], #271): refused with
    /// `RuleKind::MonotonicGeneralChart`.
    ///
    /// A new chart's config ([`crate::LayoutState::Fitted`]: `Chart::sized`,
    /// `default::config_for_series`, the family presets) is fitted here,
    /// once, when the renderer first holds the chart and its series (#357):
    /// the axis ranges by the code [`Self::fit_ranges`] runs, then the
    /// layout ([`crate::layout::auto_layout`]), then the scale of every
    /// auto-scaled vector series ([`Self::fit_vector_scales`], which
    /// consumes `VectorStyle::auto_scale`). The fitted values are stored in
    /// the chart's config and series and nothing fits them again on its
    /// own: draws and exports read them as stored, and only an explicit fit
    /// or an edit of a kept layout fits again. The fit refuses what
    /// [`Self::fit_ranges`] refuses, a streamed source with
    /// `ColumnNotResident` (rule 8) among them, and a refused fit registers
    /// nothing. A `Fixed` config (every stored document) is registered
    /// exactly as given; [`Self::register_chart_as_given`] registers any
    /// config without the fit.
    pub fn register_chart(&mut self, config: Config, series: Vec<SeriesConfig>) -> Result<ChartId> {
        let result = refuse_monotonic_series(&series)
            .and_then(|()| self.register_chart_unreported(config, series, false, true));
        self.reported(result)
    }

    /// Register one renderer-owned chart exactly as given (#357): no axis
    /// range, layout or vector scale is fitted, whatever its
    /// [`crate::LayoutState`], so the chart draws the SSOT it was handed.
    /// The opt-out of the one-time fit [`Self::register_chart`] makes. A
    /// `Fitted` config stays `Fitted`: a later config edit through the
    /// registry still fits its layout, as for any registered chart. Refused
    /// as [`Self::register_chart`] refuses a chart, the fit's refusals
    /// aside.
    pub fn register_chart_as_given(
        &mut self,
        config: Config,
        series: Vec<SeriesConfig>,
    ) -> Result<ChartId> {
        let result = refuse_monotonic_series(&series)
            .and_then(|()| self.register_chart_unreported(config, series, false, false));
        self.reported(result)
    }

    /// Registers a chart: a general one, or a monotonic one (`monotonic`),
    /// kept out of [`Self::chart_order`]; `fit` makes the one-time fit of a
    /// new chart ([`Self::register_chart`]).
    pub(in crate::renderer) fn register_chart_unreported(
        &mut self,
        mut config: Config,
        mut series: Vec<SeriesConfig>,
        monotonic: bool,
        fit: bool,
    ) -> Result<ChartId> {
        crate::chart::validate_renderer_config(&config)?;
        validate_renderer_series(&(&self.pool, &self.streaming_sources), &config, &series)?;
        self.monotonic.refuse_envelope_readers(&series)?;
        self.require_resident_overlay_series(&config, &series)?;
        config.set_active_layer(config.active_layer());
        // Linked subplot axes are stored equal to their targets.
        config.sync_subplot_links(None);
        // The chart is created with its fitted values (#357): a new chart's
        // ranges, layout and vector scales are fitted here, once. A
        // monotonic chart is registered `Fixed` (M4).
        if fit && !monotonic {
            // A native first fit measures a stacked bar group's stacks
            // (#466) and error-bar ends (#1039): the reductions are created
            // here, by the fit, and kept.
            #[cfg(not(target_arch = "wasm32"))]
            if config.layout_state.is_fitted() {
                self.ensure_category_stack_fit_for(&config, &series);
                self.ensure_errorbar_extent_engine_for(&config, &series)?;
            }
            config = self.first_fit(config, &mut series)?;
        }
        let id_value = self
            .next_chart_id
            .checked_add(1)
            .ok_or(FiggyError::CounterExhausted {
                counter: "chart id",
            })?;
        let visual_revision = self.visual_revision.successor("renderer visual revision")?;
        let chart_revision =
            RenderRevision::initial(self.renderer_identity).successor("chart revision")?;
        self.chart_states
            .try_reserve(1)
            .map_err(|error| FiggyError::StateAllocationFailed {
                resource: "chart registry",
                reason: error.to_string(),
            })?;
        let order = if monotonic {
            &mut self.monotonic_order
        } else {
            &mut self.chart_order
        };
        order
            .try_reserve(1)
            .map_err(|error| FiggyError::StateAllocationFailed {
                resource: "chart order",
                reason: error.to_string(),
            })?;

        let id = ChartId {
            renderer_identity: self.renderer_identity,
            sequence: id_value,
        };
        if self.chart_states.contains_key(&id) {
            return Err(FiggyError::internal("a new chart id is never registered"));
        }
        // A chart with an axis break, a probability axis or polar
        // coordinates compiles the full shaders, before a host asks which preparation groups are ready (#299).
        self.admit_shaders(config_shader_set(&config));
        self.chart_states.insert(
            id,
            ChartRenderState {
                config,
                series,
                prepared_styles: None,
                selected: None,
                size_legend_selected: None,
                snap_guides: crate::layout::SnapGuides::NONE,
                stream_auto_fit_padding: None,
                revisions: ChartRevisions::initial(chart_revision),
                fit_extents: HashMap::new(),
                display: None,
                inked: false,
                ink_view: None,
                ink_stamp: None,
                #[cfg(target_arch = "wasm32")]
                pick_warmup: None,
                link_exit_fit: None,
                radial_label_fit: None,
            },
        );
        if monotonic {
            self.monotonic_order.push(id);
        } else {
            self.chart_order.push(id);
        }
        self.next_chart_id = id_value;
        self.visual_revision = visual_revision;
        // A browser cannot wait for the links' exits in the first fit
        // (#357): their gather is submitted here and written by the frame
        // that finds it complete. Native fits them in `first_fit`.
        #[cfg(target_arch = "wasm32")]
        if fit
            && !monotonic
            && self
                .chart_states
                .get(&id)
                .is_some_and(|s| s.config.layout_state.is_fitted())
        {
            self.fit_chart_link_exits_unreported(id)?;
            self.fit_chart_radial_labels_unreported(id)?;
        }
        Ok(id)
    }

    pub(crate) fn remove_chart(&mut self, id: ChartId) -> Result<()> {
        let result = self.remove_chart_unreported(id);
        self.reported(result)
    }

    pub(super) fn remove_chart_unreported(&mut self, id: ChartId) -> Result<()> {
        if !self.chart_states.contains_key(&id) {
            return Err(FiggyError::UnknownChart { id });
        }
        let visual_revision = self.visual_revision.successor("renderer visual revision")?;
        self.chart_states.remove(&id);
        #[cfg(feature = "map")]
        self.forget_map_links(super::map_link::Side::Chart(id));
        self.chart_order.retain(|candidate| *candidate != id);
        self.ink_masks.retain(|mask| mask.chart != id);
        // Its value label atlases and cells go with it (#443).
        for entry in self.contour_cache.values_mut() {
            if let ScratchEntry::ValueLabels(scratch) = entry {
                scratch.forget_chart(id);
            }
        }
        self.monotonic_order.retain(|candidate| *candidate != id);
        if self
            .picker
            .active
            .as_ref()
            .is_some_and(|active| active.chart_id == id)
        {
            self.picker.active = None;
        }
        self.visual_revision = visual_revision;
        // The chart's monotonic envelopes and their columns go with it
        // (#271).
        self.forget_monotonic_chart(id);
        Ok(())
    }

    pub(crate) fn set_chart_config(&mut self, id: ChartId, config: Config) -> Result<()> {
        // A map linked to the chart follows the edit at once (#699).
        let result = self
            .set_chart_config_unreported(id, config)
            .and_then(|()| self.sync_chart_map_links(id));
        self.reported(result)
    }

    pub(in crate::renderer) fn set_chart_config_unreported(
        &mut self,
        id: ChartId,
        config: Config,
    ) -> Result<()> {
        self.set_chart_config_lent(id, config, &mut lend_none)
    }

    /// [`ChartMut::set_config`] with the sources `lend` lends: a config
    /// that moves a monotonic series' mapping rebuilds its envelope from
    /// them, or is refused before anything changes (#271).
    pub(in crate::renderer) fn set_chart_config_lent(
        &mut self,
        id: ChartId,
        config: Config,
        lend: &mut Lender<'_>,
    ) -> Result<()> {
        let config = self.prepared_chart_config(id, config)?;
        let touched =
            self.reconcile_monotonic(id, Some(&config), None, Placement::Current, lend)?;
        let result = self.commit_chart_config(id, config);
        if result.is_err() && touched {
            self.forget_monotonic_chart(id);
        }
        result
    }

    /// `config` validated for chart `id` and normalized as the registry
    /// holds it: reads only, so a refusal changes nothing.
    pub(in crate::renderer) fn prepared_chart_config(
        &self,
        id: ChartId,
        mut config: Config,
    ) -> Result<Config> {
        crate::chart::validate_renderer_config(&config)?;
        let state = self
            .chart_states
            .get(&id)
            .ok_or(FiggyError::UnknownChart { id })?;
        validate_renderer_series(
            &(&self.pool, &self.streaming_sources),
            &config,
            &state.series,
        )?;
        self.require_resident_overlay_series(&config, &state.series)?;
        // The registry never holds a layer address past the overlay list: an
        // out-of-range `Overlay(i)` recovers to `Base` here, as the setter does.
        config.set_active_layer(config.active_layer());
        // A linked subplot axis edited in this call moves its whole link
        // group here, inside this one `&mut self` call: no frame can show one
        // member moved and another not.
        config.sync_subplot_links(Some(&state.config));
        // A layout the chart keeps fitted is fitted to the edit as part of
        // it (#357); an identical config changes nothing, and an edit that
        // sets `Fixed` keeps its margins. A monotonic chart's layout moves
        // only through its own calls (M4): it stays `Fixed`.
        if self.monotonic_order.contains(&id) {
            config.layout_state = crate::LayoutState::Fixed;
        } else if config != state.config {
            config = kept_layout(config);
        }
        Ok(config)
    }

    /// The revisions and the write of a validated config.
    pub(in crate::renderer) fn commit_chart_config(
        &mut self,
        id: ChartId,
        config: Config,
    ) -> Result<()> {
        // A break, a probability axis or polar coordinates given to a
        // registered chart move the renderer to the full shaders now (#299),
        // before the host asks which preparation groups are ready or enables
        // picking for it.
        self.admit_shaders(config_shader_set(&config));
        let state = self
            .chart_states
            .get(&id)
            .ok_or(FiggyError::UnknownChart { id })?;
        // Each revision follows exactly the fields it depends on: an identical
        // config changes nothing, a layer-only or selection-only edit draws
        // again without re-rasterizing the axis chrome.
        let changed = state.config != config;
        // Element selection lives one level below the layer: a `HitId` names
        // an entry of the hit map registered for the previous layer, so a
        // change of the registered set (the layer, or the active overlay's
        // links) clears it, and its selection chrome must be redrawn.
        let layer_changed = registration_changed(&state.config, &config);
        let clear_selection = layer_changed && state.selected.is_some();
        let ChartRevisions {
            desired: desired_before,
            config: config_before,
            // A config edit leaves the series declarations and their data.
            series,
            data,
            view: view_before,
            selection: selection_before,
            raster: raster_before,
            annotation: annotation_before,
            labels: labels_before,
        } = state.revisions;
        let desired = if changed {
            desired_before.successor("chart desired revision")?
        } else {
            desired_before
        };
        let config_revision = if changed {
            config_before.successor("chart config revision")?
        } else {
            config_before
        };
        let view = if !stream_config_equal(&state.config, &config, &state.series) {
            view_before.successor("chart view revision")?
        } else {
            view_before
        };
        let raster = if raster_config_equal(&state.config, &config) && !clear_selection {
            raster_before
        } else {
            raster_before.successor("chart raster revision")?
        };
        let visual = self.visual_revision.successor("renderer visual revision")?;
        let mut selection = selection_config_revision(selection_before, &state.config, &config)?;
        if clear_selection {
            selection = selection.successor("chart selection revision")?;
        }
        let next_revisions = ChartRevisions {
            desired,
            config: config_revision,
            series,
            data,
            view,
            selection,
            raster,
            annotation: annotation_config_revision(annotation_before, &state.config, &config)?,
            labels: labels_revision(
                labels_before,
                (&state.config, &state.series),
                (&config, &state.series),
            )?,
        };

        let chart_state = self.chart_states.get_mut(&id).ok_or(FiggyError::internal(
            "validated chart remains registered during config preparation",
        ))?;
        let picker = self.picker.prepare_active_chart_mutation(
            &self.pool,
            id,
            &config,
            &chart_state.series,
        )?;
        if clear_selection {
            chart_state.selected = None;
            chart_state.snap_guides = crate::layout::SnapGuides::NONE;
        }
        PreparedChartMutation {
            chart_state,
            visual_revision: &mut self.visual_revision,
            next_revisions,
            next_visual_revision: visual,
            values: ChartMutationValues::Config(config),
            picker,
        }
        .commit();
        Ok(())
    }

    /// Set the layer that receives pointer interaction and the hit map
    /// registers (`HitMap::for_active_layer`). An `Overlay` index past the
    /// end of the overlay list is stored as `Base`; the stored layer is
    /// returned. When the layer actually changes, the element selection is
    /// cleared (a `HitId` belongs to the previous layer's map) and, if there
    /// was one, the raster revision advances so the selection chrome is
    /// redrawn on the next refresh; the data revision is untouched. This is
    /// the document's `active_layer` field, so `chart_config` reflects it.
    pub(crate) fn set_active_layer(
        &mut self,
        id: ChartId,
        layer: crate::LayerRef,
    ) -> Result<crate::LayerRef> {
        let result = self.set_active_layer_unreported(id, layer);
        self.reported(result)
    }

    pub(super) fn set_active_layer_unreported(
        &mut self,
        id: ChartId,
        layer: crate::LayerRef,
    ) -> Result<crate::LayerRef> {
        let state = self
            .chart_states
            .get(&id)
            .ok_or(FiggyError::UnknownChart { id })?;
        let mut config = state.config.clone();
        let stored = config.set_active_layer(layer);
        if config != state.config {
            self.set_chart_config(id, config)?;
        }
        Ok(stored)
    }

    /// The layer that receives pointer interaction, with the out-of-range
    /// fallback applied.
    pub(crate) fn active_layer(&self, id: ChartId) -> Result<crate::LayerRef> {
        let result = self.active_layer_unreported(id);
        self.reported(result)
    }

    pub(super) fn active_layer_unreported(&self, id: ChartId) -> Result<crate::LayerRef> {
        Ok(self.chart_config(id)?.active_layer())
    }

    /// A series an overlay layer scales or a subplot draws must be resident:
    /// the nonresident stream pass draws one panel, so a streamed series on
    /// another panel is an explicit error rather than a silently mis-scaled
    /// drawing. A line offset member is new and not streamed at all (rule
    /// 8): a nonresident member is an explicit error too.
    pub(in crate::renderer) fn require_resident_overlay_series(
        &self,
        config: &Config,
        series: &[SeriesConfig],
    ) -> Result<()> {
        for item in series {
            // A series drawn beside its data is new and not streamed (rule
            // 8, #903).
            if item.has_pixel_offset() && self.require_resident_series(item).is_err() {
                return Err(FiggyError::InvalidSeriesConfig {
                    series_id: item.series_id.clone(),
                    kind: crate::RuleKind::PixelOffsetStreamed,
                });
            }
            if config.line_offset_of(&item.series_id).is_some()
                && self.require_resident_series(item).is_err()
            {
                return Err(FiggyError::InvalidSeriesConfig {
                    series_id: item.series_id.clone(),
                    kind: crate::RuleKind::LineOffsetMemberStreamed,
                });
            }
            let layer = config.layer_of_series(&item.series_id);
            if !matches!(layer, crate::LayerRef::Base)
                && self.require_resident_series(item).is_err()
            {
                let reason = if matches!(layer, crate::LayerRef::Overlay(_)) {
                    crate::RuleKind::NonresidentOverlaySeries
                } else {
                    crate::RuleKind::NonresidentSubplotSeries
                };
                return Err(FiggyError::InvalidSeriesConfig {
                    series_id: item.series_id.clone(),
                    kind: reason,
                });
            }
        }
        Ok(())
    }

    /// Commit the automatic layout of the Feynman series `series_id` of
    /// chart `id` (#234): every vertex without a position gets the one it
    /// is drawn at ([`crate::FeynmanSeries::place_vertices`]), so the
    /// diagram stays where it is once drawn. The auto-fit pattern: the
    /// renderer writes the display parameter into the registered SSOT and
    /// the host reads it back through [`ChartRef::series`]. Returns
    /// whether anything was written. Synchronous: the layout is CPU work.
    pub(crate) fn place_feynman_vertices(&mut self, id: ChartId, series_id: &str) -> Result<bool> {
        let result = self.place_feynman_vertices_unreported(id, series_id);
        self.reported(result)
    }

    #[cfg_attr(not(feature = "feynman"), allow(unused_variables))]
    pub(super) fn place_feynman_vertices_unreported(
        &mut self,
        id: ChartId,
        series_id: &str,
    ) -> Result<bool> {
        let state = self
            .chart_states
            .get(&id)
            .ok_or(FiggyError::UnknownChart { id })?;
        let Some(position) = state
            .series
            .iter()
            .position(|s| s.series_id == series_id && s.render_type.feynman().is_some())
        else {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series_id.into(),
                kind: crate::RuleKind::PlaceFeynmanVerticesNotFeynman,
            });
        };
        if !state.series[position]
            .render_type
            .feynman()
            .is_some_and(|d| d.has_unplaced())
        {
            return Ok(false);
        }
        // Configuration only is copied (rule 2).
        let mut series = state.series.clone();
        let laid_out = match series[position].render_type.feynman_mut() {
            Some(diagram) => crate::kind_call!("feynman", bool, diagram.place_vertices())
                .map_err(|error| crate::renderer::feynman_error(series_id, error))?,
            None => false,
        };
        self.set_chart_series_unreported(id, series)?;
        Ok(laid_out)
    }

    /// The anchor space of the panel that draws series `series_id` of chart
    /// `id`, in document logical pixels: where a Feynman drag (#234)
    /// converts its delta, as an annotation drag does. A layered document
    /// answers the series' own panel.
    pub(crate) fn series_panel_space(
        &self,
        id: ChartId,
        series_id: &str,
    ) -> Result<model::annotation::PixelSpace> {
        let state = self
            .chart_states
            .get(&id)
            .ok_or(FiggyError::UnknownChart { id })?;
        let panels = super::expand_for_render(&state.config)?;
        let index = super::series_panel_index(&state.config, panels.len(), series_id);
        Ok(crate::annotation::pixel_space_for_config(&panels[index]))
    }

    /// Drag a part of the Feynman series `series_id` of chart `id` by
    /// `(dx, dy)` document logical pixels (#234), in the series' panel
    /// space: a vertex moves through the axes
    /// ([`crate::FeynmanSeries::drag_vertex`]; the first drag
    /// commits the layout) and a propagator bends
    /// ([`crate::FeynmanSeries::drag_bend`]). A label moves in
    /// logical pixels through the value-label drag
    /// ([`crate::FeynmanSeries::drag_label`]), which needs no
    /// panel space, and is refused here. The registered series is replaced
    /// on a move; the host reads it back through [`ChartRef::series`].
    pub(crate) fn drag_feynman(
        &mut self,
        id: ChartId,
        series_id: &str,
        drag: crate::FeynmanHit,
        dx: f32,
        dy: f32,
    ) -> Result<crate::layout::NudgeResult> {
        let result = self.drag_feynman_unreported(id, series_id, drag, dx, dy);
        self.reported(result)
    }

    #[cfg_attr(not(feature = "feynman"), allow(unused_variables))]
    pub(super) fn drag_feynman_unreported(
        &mut self,
        id: ChartId,
        series_id: &str,
        drag: crate::FeynmanHit,
        dx: f32,
        dy: f32,
    ) -> Result<crate::layout::NudgeResult> {
        use crate::FeynmanHit;
        if let FeynmanHit::Label(..) = drag {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series_id.into(),
                kind: crate::RuleKind::FeynmanLabelDrag,
            });
        }
        let space = self.series_panel_space(id, series_id)?;
        let state = self
            .chart_states
            .get(&id)
            .ok_or(FiggyError::UnknownChart { id })?;
        let Some(position) = state
            .series
            .iter()
            .position(|s| s.series_id == series_id && s.render_type.feynman().is_some())
        else {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series_id.into(),
                kind: crate::RuleKind::DragFeynmanNotFeynman,
            });
        };
        // Configuration only is copied (rule 2).
        let mut series = state.series.clone();
        let Some(diagram) = series[position].render_type.feynman_mut() else {
            return Err(FiggyError::internal("the found series is a Feynman series"));
        };
        let moved = match drag {
            FeynmanHit::Vertex(index) => {
                crate::kind_call!(
                    "feynman",
                    crate::layout::NudgeResult,
                    diagram.drag_vertex(index, dx, dy, &space)
                )
            }
            FeynmanHit::Propagator(index) => {
                crate::kind_call!(
                    "feynman",
                    crate::layout::NudgeResult,
                    diagram.drag_bend(index, dx, dy, &space)
                )
            }
            FeynmanHit::Label(..) => Ok(crate::layout::NudgeResult::Rejected(
                crate::layout::NudgeReject::OutOfBounds,
            )),
            // #551: a variant this renderer does not know; covered by
            // `FeynmanHit::ALL`. The drag is rejected, as a
            // label's is.
            _ => Ok(crate::layout::NudgeResult::Rejected(
                crate::layout::NudgeReject::OutOfBounds,
            )),
        }
        .map_err(|error| crate::renderer::feynman_error(series_id, error))?;
        if moved == crate::layout::NudgeResult::Moved {
            self.set_chart_series_unreported(id, series)?;
        }
        Ok(moved)
    }

    /// A monotonic line series is refused (`RuleKind::MonotonicGeneralChart`):
    /// it lives only in a monotonic chart (#271).
    pub(crate) fn set_chart_series(
        &mut self,
        id: ChartId,
        series: Vec<SeriesConfig>,
    ) -> Result<()> {
        let result = refuse_monotonic_series(&series)
            .and_then(|()| self.set_chart_series_unreported(id, series));
        self.reported(result)
    }

    pub(in crate::renderer) fn set_chart_series_unreported(
        &mut self,
        id: ChartId,
        series: Vec<SeriesConfig>,
    ) -> Result<()> {
        let state = self
            .chart_states
            .get(&id)
            .ok_or(FiggyError::UnknownChart { id })?;
        // Validated against the chart's *current* config: this call replaces the
        // series only, so that config is what the new series will be drawn with.
        validate_renderer_series(
            &(&self.pool, &self.streaming_sources),
            &state.config,
            &series,
        )?;
        self.monotonic.refuse_envelope_readers(&series)?;
        self.require_resident_overlay_series(&state.config, &series)?;
        let touched =
            self.reconcile_monotonic(id, None, Some(&series), Placement::Current, &mut lend_none)?;
        let result = self.commit_chart_series(id, series);
        if result.is_err() && touched {
            self.forget_monotonic_chart(id);
        }
        result
    }

    /// The revisions and the write of validated series.
    fn commit_chart_series(&mut self, id: ChartId, series: Vec<SeriesConfig>) -> Result<()> {
        let state = self
            .chart_states
            .get(&id)
            .ok_or(FiggyError::UnknownChart { id })?;
        let ChartRevisions {
            desired: desired_before,
            // A series edit leaves the config and everything derived from it
            // alone; the raster follows the series (legend, tick guards).
            config,
            series: series_before,
            data: data_before,
            view,
            selection,
            raster: raster_before,
            annotation,
            labels: labels_before,
        } = state.revisions;
        let desired = desired_before.successor("chart desired revision")?;
        let series_revision = series_before.successor("chart series revision")?;
        let data = if data_series_declarations_equal(&state.series, &series) {
            data_before
        } else {
            data_before.successor("chart data revision")?
        };
        let raster = raster_before.successor("chart raster revision")?;
        let visual = self.visual_revision.successor("renderer visual revision")?;
        let next_revisions = ChartRevisions {
            desired,
            config,
            series: series_revision,
            data,
            view,
            selection,
            raster,
            annotation,
            labels: labels_revision(
                labels_before,
                (&state.config, &state.series),
                (&state.config, &series),
            )?,
        };

        let chart_state = self.chart_states.get_mut(&id).ok_or(FiggyError::internal(
            "validated chart remains registered during series preparation",
        ))?;
        let picker = self.picker.prepare_active_chart_mutation(
            &self.pool,
            id,
            &chart_state.config,
            &series,
        )?;
        PreparedChartMutation {
            chart_state,
            visual_revision: &mut self.visual_revision,
            next_revisions,
            next_visual_revision: visual,
            values: ChartMutationValues::Series(series),
            picker,
        }
        .commit();
        Ok(())
    }
}

impl Renderer {
    /// The one-time fit of a new chart (#357, [`Self::register_chart`]):
    /// `config` with its ranges and layout fitted and `series` with their
    /// vector scales fitted, when `config` is `Fitted`; a `Fixed` config is
    /// returned as given. Every refusal comes before `series` is written.
    pub(in crate::renderer) fn first_fit(
        &self,
        config: Config,
        series: &mut [SeriesConfig],
    ) -> Result<Config> {
        if !config.layout_state.is_fitted() {
            return Ok(config);
        }
        // The chart object fits the layout it is created with; the range
        // fit fits it again to the new tick labels, and the vector scales
        // read the data area of that layout.
        let mut chart = crate::chart::Chart::new(config);
        self.fit_ranges_unreported(&mut chart, series)?;
        Ok(chart.config().clone())
    }
}

/// A general chart holds no monotonic line series (#271): they live only in
/// a monotonic chart (`Renderer::register_monotonic_chart`). A build
/// without the `monotonic` feature has no monotonic chart, so it refuses
/// the series by name (#620).
pub(in crate::renderer) fn refuse_monotonic_series(series: &[SeriesConfig]) -> Result<()> {
    match series.iter().find(|series| series.monotonic().is_some()) {
        Some(series) => Err(FiggyError::InvalidSeriesConfig {
            series_id: series.series_id.clone(),
            kind: if cfg!(feature = "monotonic") {
                crate::RuleKind::MonotonicGeneralChart
            } else {
                crate::RuleKind::FeatureDisabled {
                    feature: "monotonic".into(),
                }
            },
        }),
        None => Ok(()),
    }
}

/// A monotonic chart holds no Feynman series (#468): its handle edits only
/// series that need no general chart call, and a diagram's drags are
/// general chart calls.
#[cfg(feature = "monotonic")]
pub(in crate::renderer) fn refuse_feynman_series(series: &[SeriesConfig]) -> Result<()> {
    match series
        .iter()
        .find(|series| series.render_type.feynman().is_some())
    {
        Some(series) => Err(FiggyError::InvalidSeriesConfig {
            series_id: series.series_id.clone(),
            kind: crate::RuleKind::MonotonicFeynman,
        }),
        None => Ok(()),
    }
}

/// `config` with its layout fitted when the chart keeps it fitted
/// ([`crate::LayoutState::Fitted`], #357): the fit
/// [`crate::layout::auto_layout`] makes, measured with the font the draw
/// style renders. A `Fixed` config is returned as given. A registered
/// chart's layout is fitted here when the chart is registered and when a
/// config edit commits, never by a draw or an export.
pub(in crate::renderer) fn kept_layout(config: Config) -> Config {
    if !config.layout_state.is_fitted() {
        return config;
    }
    let measure = crate::CpuTextMeasure::for_style(&config.draw_style);
    crate::layout::auto_layout(&config, &measure)
}

/// A matrix cell's row is `y * x_cells + x`, in the matrix's canonical cell
/// order (#651): the cells along x of `series`' matrix, 0 for a series
/// without one. `len` is a resident column's length in values.
pub(crate) fn matrix_x_cells(series: &SeriesConfig, len: impl Fn(&str) -> usize) -> usize {
    super::super::fit::fit_matrix(&series.render_type).map_or(0, |matrix| {
        let extent = super::super::fit::matrix_extent(
            matrix,
            len(&series.x_column),
            len(&series.y_column),
            &len,
        );
        match matrix.orientation {
            crate::data_config::MatrixOrientation::ColumnsAreX => extent.cols,
            crate::data_config::MatrixOrientation::ColumnsAreY => extent.rows,
        }
    })
}

/// The rows a series highlights and exports (#651): its points, its
/// categories, bins, cells or triangles. A selection of another element of
/// the series (a molecule bond, a Feynman propagator, an energy-level
/// transition, a contour level or a label) has no row in that space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SelectionRowSpace {
    /// `PickedDataRef::Point`: a point, an atom, a residue, a parallel row.
    Points,
    /// `PickedDataRef::HistogramBin`: a bin, a bar's or a box's category,
    /// an energy level.
    Bins,
    /// `PickedDataRef::MatrixCell`, as `y * x_cells + x`.
    Cells,
    /// `PickedDataRef::MeshTriangle`.
    Triangles,
    /// `PickedDataRef::FeynmanVertex`.
    FeynmanVertices,
    /// `PickedDataRef::Polygon`: a polygon, a fish series' clone (#674).
    Polygons,
    /// `PickedDataRef::Edge`.
    Edges,
}

impl SelectionRowSpace {
    pub(crate) fn of(render_type: &DataRenderType) -> Self {
        match render_type {
            DataRenderType::Histogram(_)
            | DataRenderType::CategoryBars(_)
            | DataRenderType::RangeBars(_)
            | DataRenderType::EnergyLevels(_)
            | DataRenderType::Ribbon(_) => Self::Bins,
            DataRenderType::BoxPlot(boxes) if boxes.points.is_none() => Self::Bins,
            DataRenderType::Field(_)
            | DataRenderType::RgbImage(_)
            | DataRenderType::ChannelImage(_) => Self::Cells,
            DataRenderType::Vector(vector) if vector.components.grid().is_some() => Self::Cells,
            DataRenderType::TriMesh(_) => Self::Triangles,
            DataRenderType::Feynman(_) => Self::FeynmanVertices,
            DataRenderType::Polygons(_) | DataRenderType::Fish(_) => Self::Polygons,
            DataRenderType::Edges(_) => Self::Edges,
            _ => Self::Points,
        }
    }

    /// The row `reference` selects in this space, `None` when it selects
    /// something else.
    pub(crate) fn row(self, reference: &PickedDataRef, x_cells: usize) -> Option<usize> {
        match (self, reference) {
            (Self::Points, PickedDataRef::Point { point_index, .. }) => Some(*point_index),
            (Self::Bins, PickedDataRef::HistogramBin { bin_index, .. }) => Some(*bin_index),
            (
                Self::Cells,
                PickedDataRef::MatrixCell {
                    x_index, y_index, ..
                },
            ) => y_index
                .checked_mul(x_cells)
                .and_then(|row| row.checked_add(*x_index)),
            (Self::Triangles, PickedDataRef::MeshTriangle { triangle_index, .. }) => {
                Some(*triangle_index)
            }
            (Self::FeynmanVertices, PickedDataRef::FeynmanVertex { vertex_index, .. }) => {
                Some(*vertex_index)
            }
            (Self::Polygons, PickedDataRef::Polygon { polygon_index, .. }) => Some(*polygon_index),
            (Self::Edges, PickedDataRef::Edge { edge_index, .. }) => Some(*edge_index),
            _ => None,
        }
    }
}

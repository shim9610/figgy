//! The chart handles (#498): [`Renderer::chart`] reads one registered
//! chart and [`Renderer::chart_mut`] edits, fits and picks it, the way
//! [`MonotonicChart`] groups a monotonic chart's calls. A handle is made for
//! a chart the renderer holds, so its reads cannot fail for an unknown
//! chart; each call runs the registry's own step, so a chart reached
//! through a handle validates, reports and invalidates as before.

use super::*;

/// The read-only calls of one registered chart, from [`Renderer::chart`].
/// The reads borrow the renderer for `'r`, so a value read through a
/// temporary handle outlives it: `renderer.chart(id)?.config()`.
#[derive(Clone, Copy)]
pub struct ChartRef<'r> {
    renderer: &'r Renderer,
    id: ChartId,
    state: &'r ChartRenderState,
}

/// The calls of one registered chart that edit, fit or pick it, from
/// [`Renderer::chart_mut`]. Read through [`Renderer::chart`].
pub struct ChartMut<'r> {
    renderer: &'r mut Renderer,
    id: ChartId,
}

/// Whether a chart's display placement is held during a drag (#205), for
/// [`ChartMut::hold_display`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DisplayHold {
    /// The document is fitted to its surface again on every edit.
    #[default]
    Released,
    /// The document keeps the scale and position it had when the hold
    /// began.
    Held,
}

impl std::fmt::Debug for ChartRef<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChartRef").field("id", &self.id).finish()
    }
}

impl std::fmt::Debug for ChartMut<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChartMut").field("id", &self.id).finish()
    }
}

impl Renderer {
    /// Syncs the map links of chart `id` (#699 phase 4) before a prepare,
    /// an export or a pick reads its document; nothing without the `map`
    /// feature.
    pub(in crate::renderer) fn sync_chart_map_links(&mut self, id: ChartId) -> Result<()> {
        #[cfg(feature = "map")]
        return self.sync_map_links(map_link::Side::Chart(id));
        #[cfg(not(feature = "map"))]
        {
            let _ = id;
            Ok(())
        }
    }

    /// The read-only calls of registered chart `id`. Refused with
    /// [`FiggyError::UnknownChart`] for a chart this renderer does not
    /// hold.
    pub fn chart(&self, id: ChartId) -> Result<ChartRef<'_>> {
        let state = self
            .chart_states
            .get(&id)
            .ok_or(FiggyError::UnknownChart { id })?;
        Ok(ChartRef {
            renderer: self,
            id,
            state,
        })
    }

    /// The calls of registered chart `id` that edit, fit or pick it.
    /// Refused with [`FiggyError::UnknownChart`] for a chart this renderer
    /// does not hold.
    pub fn chart_mut(&mut self, id: ChartId) -> Result<ChartMut<'_>> {
        if !self.chart_states.contains_key(&id) {
            return Err(FiggyError::UnknownChart { id });
        }
        Ok(ChartMut { renderer: self, id })
    }
}

impl<'r> ChartRef<'r> {
    /// The chart's id.
    pub fn id(&self) -> ChartId {
        self.id
    }

    /// The stored document.
    pub fn config(&self) -> &'r Config {
        &self.state.config
    }

    /// The series, in drawing order.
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

    /// The render stamp: what changed since a host last drew the chart.
    pub fn render_stamp(&self) -> ChartRenderStamp {
        ChartRenderStamp {
            renderer_identity: self.renderer.renderer_identity,
            chart_id: self.id,
            desired: self.state.revisions.desired,
            raster: self.state.revisions.raster,
            annotation: self.state.revisions.annotation,
        }
    }

    /// The view state (axis ranges and the 3D camera) of the stored
    /// document.
    pub fn view_state(&self) -> ChartViewState {
        ChartViewState::from_config(&self.state.config)
    }

    /// The document as [`Renderer::prepare_registered`] draws it, the rect
    /// its parent panel lands on, and the scale: the placed config of
    /// [`ChartMut::set_display`], borrowed when it is current; or the
    /// stored config at scale 1 when no display is set.
    pub fn display_config(&self) -> (std::borrow::Cow<'r, Config>, Rect, f32) {
        display_config_of(self.state)
    }

    /// The active layer of the document. Fails only with a GPU error the
    /// renderer has not reported yet.
    pub fn active_layer(&self) -> Result<crate::LayerRef> {
        self.renderer.active_layer(self.id)
    }

    /// What series `series_id` draws right now, and whether the data made
    /// it smaller than the declaration asked for: the reporting window for
    /// the smallest-common-extent rule. A length mismatch is drawn to the
    /// smallest common extent, never raised as an error, so this is how a
    /// host learns that its 11-edge / 9-count histogram describes 9 bars.
    /// Reads current logical lengths, so the answer follows a replacement
    /// without a re-prepare. This is the complete declared extent, not
    /// streaming progress. A series the chart does not have is refused
    /// with `RuleKind::SeriesNotInChart`.
    pub fn series_draw_info(&self, series_id: &str) -> Result<SeriesDrawInfo> {
        self.renderer.series_draw_info(self.id, series_id)
    }

    /// The selected rows of series `series_id`, for a host that links
    /// charts (#651): the row of every data selection
    /// (`Config::picked_data.refs`) that names the series, in ref order,
    /// borrowing the config; nothing is allocated. A row is the index the
    /// series highlights by (`SeriesConfig::highlight_rows`): a point's,
    /// an atom's, a parallel row's, a tile matrix entry's or a tree node's
    /// index; a bar's, a box's, a bin's or an energy level's category; a
    /// ribbon's link; a network edge; a polygon; a triangle; a Feynman
    /// vertex; a matrix cell's `y * x_cells + x` in canonical cell order. A selection of
    /// another element (a molecule bond, a Feynman propagator, an
    /// energy-level transition, a contour level or a label) is skipped:
    /// read it from the refs. A series the chart does not have is refused
    /// with `RuleKind::SeriesNotInChart`.
    pub fn selected_rows(&self, series_id: &str) -> Result<impl Iterator<Item = u32> + 'r> {
        self.renderer.selected_rows(self.id, series_id)
    }

    /// A token that a later [`Renderer::commit_auto_fit_all_if_current`]
    /// checks: the fit commits only while the chart's config and series are
    /// the ones it was taken from.
    pub fn begin_fit_commit(&self) -> Result<FitCommitToken> {
        self.renderer.begin_fit_commit(self.id)
    }

    /// Begin fitting the active layer's axes to the data it draws
    /// ([`Renderer::commit_auto_fit_all`] commits the resolved ticket).
    /// The ticket owns its reductions and does not borrow the renderer. A
    /// series that needs a reduction requires the extent engine, and a
    /// stacked group the stack reduction (both `EngineNotReady` while
    /// missing): await [`Renderer::ensure_errorbar_extent_engine`] first. A
    /// streamed source is refused with `ColumnNotResident`.
    pub fn begin_auto_fit_all(&self, padding: f64) -> Result<AutoFitAllTicket> {
        self.renderer.begin_auto_fit_all(self.id, padding)
    }
}

impl<'r> ChartMut<'r> {
    /// The chart's id.
    pub fn id(&self) -> ChartId {
        self.id
    }

    /// Replaces the document. A layout the chart keeps fitted is fitted to
    /// the edit (#357); a linked subplot axis moves its whole link group.
    pub fn set_config(&mut self, config: Config) -> Result<()> {
        self.renderer.set_chart_config(self.id, config)
    }

    /// Replaces the series.
    pub fn set_series(&mut self, series: Vec<SeriesConfig>) -> Result<()> {
        self.renderer.set_chart_series(self.id, series)
    }

    /// Replaces the document and the series atomically: the mutation
    /// boundary for one logical edit that affects both, such as an
    /// auto-managed legend update. Validation and every revision successor
    /// complete before either value is replaced.
    pub fn set_state(&mut self, config: Config, series: Vec<SeriesConfig>) -> Result<()> {
        self.renderer.set_chart_state(self.id, config, series)
    }

    /// Draws the chart scaled and letterboxed onto a surface of `surface`
    /// physical pixels in [`Renderer::prepare_registered`] and
    /// [`WindowedRenderer::draw_registered`] (the document fitted as
    /// [`display_config_for_surface`] fits it), or as stored for `None`.
    /// The stored config is unchanged: this is how the chart is shown, not
    /// what it is, so a fit token taken before the call stays current.
    pub fn set_display(&mut self, surface: Option<(u32, u32)>) -> Result<()> {
        self.renderer.set_chart_display(self.id, surface)
    }

    /// Holds the display placement ([`DisplayHold::Held`]) or releases it
    /// (#205). While held, the document keeps the scale and the position of
    /// its parent chart it had when the hold began, so a subplot dragged
    /// past the document's edge (which grows the document) does not rescale
    /// the page under the pointer; parts that leave the surface are cut.
    /// The release fits the document to the surface again. A host holds on
    /// a press that starts a drag and releases on the pointer's release. A
    /// chart without a display ([`Self::set_display`]) ignores it.
    pub fn hold_display(&mut self, hold: DisplayHold) -> Result<()> {
        self.renderer
            .hold_chart_display(self.id, matches!(hold, DisplayHold::Held))
    }

    /// Sets the view state (axis ranges and the 3D camera).
    pub fn set_view_state(&mut self, view: ChartViewState) -> Result<()> {
        self.renderer.set_chart_view_state(self.id, view)
    }

    /// Selects a chart element (`None`: nothing). Clears a size legend
    /// selection.
    pub fn set_selection(&mut self, selected: Option<HitId>) -> Result<()> {
        self.renderer.set_chart_selection(self.id, selected)
    }

    /// Selects a part of the size legend (#798), which reads its series and
    /// so has no [`HitId`]: a pointer finds it through
    /// [`crate::ChartView::hit_test_active_layer`], and a drag moves it
    /// through [`crate::Config::nudge_size_legend`]. Clears the element
    /// selection; `None` clears this one.
    pub fn set_size_legend_selection(
        &mut self,
        part: Option<crate::size_legend::SizeLegendRef>,
    ) -> Result<()> {
        self.renderer.set_chart_size_legend_selection(self.id, part)
    }

    /// Shows `guides`, the snap guides of the decoration drag in progress,
    /// with the selection box (#440); [`crate::layout::SnapGuides::NONE`]
    /// removes them, as a host does on release. The guides are selection
    /// chrome, not part of the document: no export draws them.
    pub fn set_snap_guides(&mut self, guides: crate::layout::SnapGuides) -> Result<()> {
        self.renderer.set_chart_snap_guides(self.id, guides)
    }

    /// Steps the selection by `dx` and `dy`: a data point over the
    /// registered column lengths, every other selection as
    /// `Config::step_selection` steps it. `true` when the selection moved.
    pub fn step_selection(&mut self, dx: i32, dy: i32) -> Result<bool> {
        self.renderer.step_chart_selection(self.id, dx, dy)
    }

    /// Makes `layer` the active layer and returns the layer it was set to:
    /// an overlay past the overlay list recovers to the base layer.
    pub fn set_active_layer(&mut self, layer: crate::LayerRef) -> Result<crate::LayerRef> {
        self.renderer.set_active_layer(self.id, layer)
    }

    /// Places the vertices of Feynman series `series_id` that have no
    /// position (#468). `true` when a vertex moved.
    pub fn place_feynman_vertices(&mut self, series_id: &str) -> Result<bool> {
        self.renderer.place_feynman_vertices(self.id, series_id)
    }

    /// Drags the part `drag` of Feynman series `series_id` by `dx` and `dy`
    /// document pixels (#468).
    pub fn drag_feynman(
        &mut self,
        series_id: &str,
        drag: crate::FeynmanHit,
        dx: f32,
        dy: f32,
    ) -> Result<crate::layout::NudgeResult> {
        self.renderer.drag_feynman(self.id, series_id, drag, dx, dy)
    }

    /// The range link exit fit over the stored config and series (#357):
    /// on native it runs to the end here and the written series are
    /// committed as a series edit; in the browser, which cannot wait, the
    /// gather is submitted here and its exits are written by the frame that
    /// finds it complete ([`Renderer::service_link_exit_fits`]).
    pub fn fit_link_exits(&mut self) -> Result<()> {
        self.renderer.fit_chart_link_exits(self.id)
    }

    /// The radius label fit over the stored config and series (#417), as
    /// [`Self::fit_link_exits`] runs it ([`Renderer::service_radial_label_fits`]
    /// in the browser).
    pub fn fit_radial_labels(&mut self) -> Result<()> {
        self.renderer.fit_chart_radial_labels(self.id)
    }

    /// Builds the chart's GPU picker cache and, once the chart has been
    /// shown, draws its ink masks (#569). A pick does both as well; this
    /// call only moves the work ahead of the first pick.
    pub fn prepare_picking(&mut self) -> Result<()> {
        self.renderer.ensure_registered_category_orders(self.id)?;
        self.renderer.prepare_gpu_picking_for_chart(self.id)
    }

    /// Submits one pick (#381): every series' datum nearest to the cursor
    /// ([`Self::pick_nearest`]), and the series that owns the drawn ink
    /// nearest to the cursor within `request.max_distance_px` canvas pixels
    /// ([`crate::PickResult::owner`]). The hit is that series' nearest datum
    /// when it has point data; a body or fill owner answers no hit here (its
    /// typed hit is [`Self::pick_data`]'s). The ink is read from each
    /// panel's ink mask, drawn here when the chart's data layer changed
    /// since it was last drawn (#569): the first pick after a change pays
    /// for it, and a frame nothing picks draws none. It is the ink of the
    /// chart as it stands, at its display placement, whether or not a
    /// frame has shown that change yet. Before the chart's first on-screen
    /// prepare ([`Renderer::prepare_registered`]) the pick is refused with
    /// [`FiggyError::NotPrepared`](crate::FiggyError::NotPrepared).
    /// [`crate::GpuPickTicket::resolve`] answers the hit,
    /// [`crate::GpuPickTicket::resolve_full`] the hit, the owner and every series'
    /// nearest datum.
    pub fn pick(&mut self, request: GpuPickRequest) -> Result<crate::GpuPickTicket> {
        self.renderer.sync_chart_map_links(self.id)?;
        self.renderer.ensure_registered_category_orders(self.id)?;
        self.renderer.pick_chart(self.id, request)
    }

    /// Submits a region selection (#684): the rows of series
    /// `request.series_id` drawn inside `request.region` (a lasso or a box
    /// in canvas pixels), each placed as the nearest-datum pick places it
    /// ([`Self::pick_nearest`]), so a row is selected exactly where the draw
    /// puts it. A row the draw does not place, or places outside its
    /// panel's data area (where the draw clips it), is not selected. The region is routed to
    /// the layer group under its first vertex, as a pick there is.
    ///
    /// [`crate::RegionSelectTicket::resolve`] answers a
    /// [`crate::RowSelection`], a bit mask the host owns; the renderer keeps
    /// no selection. Upload it with [`Renderer::upsert_row_set`] and name
    /// the set in `SeriesConfig::highlight_rows` to draw it (#651), and
    /// combine selections with [`crate::RowSelection::combine`].
    ///
    /// Flat xy series only: markers, lines (by their points), stems and
    /// error bars by their anchors, point vectors, ternary series and a box
    /// plot's raw points, on rectangular and polar panels and on genomic
    /// axes (each row at its segment's start plus its position, #645). Any
    /// other series (3D, every family the nearest pick does not place) is
    /// refused with [`crate::GpuPickError::RegionNotSupported`], a non-finite
    /// vertex with [`crate::GpuPickError::InvalidRegion`], and a chart that
    /// reads a streamed source with `ColumnNotResident` (rule 8). The cost
    /// grows with rows times vertices; nothing is capped (rule 10).
    #[cfg(feature = "region_select")]
    pub fn select_region(
        &mut self,
        request: crate::RegionSelectRequest<'_>,
    ) -> Result<crate::RegionSelectTicket> {
        self.renderer.select_chart_region(self.id, request)
    }

    /// The nearest-datum pick (#381): each series' datum nearest to the
    /// cursor, with no ink test.
    pub fn pick_nearest(&mut self, request: GpuPickRequest) -> Result<crate::NearestPickTicket> {
        self.renderer.sync_chart_map_links(self.id)?;
        self.renderer.ensure_registered_category_orders(self.id)?;
        self.renderer.pick_chart_nearest(self.id, request)
    }

    /// A typed data pick: the point, bar, cell or contour under the cursor,
    /// matching the drawn shape (#327).
    pub fn pick_data(&mut self, request: GpuPickRequest) -> Result<crate::GpuDataPickTicket> {
        self.renderer.sync_chart_map_links(self.id)?;
        self.renderer.ensure_registered_category_orders(self.id)?;
        self.renderer.pick_chart_data(self.id, request)
    }

    /// Compiles, through the browser's async API, the pipelines a
    /// [`Self::pick`] needs and has not created yet (#299, #381): the
    /// nearest-datum kernel of the renderer's shader set, and its 3D
    /// projection for a 3D chart. The pick then creates them from the
    /// device's compilation cache instead of compiling on the page's
    /// thread. `request` is not read: one pipeline serves every cursor.
    #[cfg(target_arch = "wasm32")]
    pub async fn compile_pick_pipelines(&mut self, request: GpuPickRequest) -> Result<()> {
        self.renderer
            .compile_pick_pipelines_async(self.id, request)
            .await
    }

    /// Compiles, through the browser's async API, the typed data pick
    /// kernels a [`Self::pick_data`] at `request` dispatches and has not
    /// created yet (#327).
    #[cfg(target_arch = "wasm32")]
    pub async fn compile_data_pick_pipelines(&mut self, request: GpuPickRequest) -> Result<()> {
        self.renderer
            .compile_data_pick_pipelines_async(self.id, request)
            .await
    }

    /// Removes column `column_id` and sets the document to `next_config` in
    /// one edit, for a removal the document must stop naming first. `true`
    /// when the column existed.
    pub fn remove_column_with_config(
        &mut self,
        column_id: &str,
        next_config: Config,
    ) -> Result<bool> {
        self.renderer
            .remove_column_with_chart_config(column_id, self.id, next_config)
    }

    /// Prepares one commit (#311) that uploads `columns` and replaces the
    /// chart's state with what `prepare_state` builds from the pool the
    /// uploads land in ([`Renderer`]'s replacement rules apply).
    pub fn begin_replace_columns<const N: usize, F>(
        self,
        columns: [(&str, &dyn ColumnSource); N],
        prepare_state: F,
    ) -> Result<ChartColumnsReplacement<'r, N>>
    where
        F: FnOnce(&ColumnPool) -> Result<(Config, Vec<SeriesConfig>)>,
    {
        self.renderer
            .begin_replace_chart_columns(self.id, columns, prepare_state)
    }

    /// Prepares one commit (#311) that uploads `uploads` (plain columns,
    /// chunked uploads, records, ragged and triangle sources), removes
    /// `removals` and replaces the chart's state with what `prepare_state`
    /// builds.
    pub fn begin_replace_sources<'a, F>(
        self,
        uploads: &[(&str, BatchSource<'_>)],
        removals: &'a [&'a str],
        prepare_state: F,
    ) -> Result<ChartSourcesReplacement<'a>>
    where
        'r: 'a,
        F: FnOnce(&ColumnPool) -> Result<(Config, Vec<SeriesConfig>)>,
    {
        self.renderer
            .begin_replace_chart_sources(self.id, uploads, removals, prepare_state)
    }

    /// Commits chunked column uploads (#334) and, with `state`, the chart's
    /// new config and series, in one edit.
    pub fn commit_column_uploads(
        &mut self,
        uploads: Vec<ColumnUpload>,
        state: Option<(Config, Vec<SeriesConfig>)>,
    ) -> Result<()> {
        self.renderer.commit_column_uploads(self.id, uploads, state)
    }

    /// Removes the chart.
    pub fn remove(self) -> Result<()> {
        self.renderer.remove_chart(self.id)
    }
}

/// A chart's document as drawn on its display ([`ChartRef::display_config`]).
pub(in crate::renderer) fn display_config_of(
    state: &ChartRenderState,
) -> (std::borrow::Cow<'_, Config>, Rect, f32) {
    let Some(display) = &state.display else {
        return (
            std::borrow::Cow::Borrowed(&state.config),
            state.config.chart_area.0,
            1.0,
        );
    };
    if let Some(placed) = display
        .placed
        .as_ref()
        .filter(|placed| placed.config_revision == state.revisions.config)
    {
        return (
            std::borrow::Cow::Borrowed(&placed.config),
            placed.panel_rect,
            placed.scale,
        );
    }
    let (config, panel_rect, scale) = display.place(&state.config);
    (std::borrow::Cow::Owned(config), panel_rect, scale)
}

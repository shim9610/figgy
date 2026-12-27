//! Per-chart registry state: revisions, displays, mutation, replacement and removal plans.

use super::*;

pub(in crate::renderer) fn selection_config_revision(
    current: RenderRevision,
    before: &Config,
    after: &Config,
) -> Result<RenderRevision> {
    if before.picked_data != after.picked_data {
        current.successor("chart selection revision")
    } else {
        Ok(current)
    }
}

/// Whether two configs rasterize the same axis chrome (grid and decoration
/// textures). This is the single classification of `Config` fields for the
/// raster revision: a field listed as `_` here never touches the CPU raster,
/// every other field does. Exhaustive so a new field must be classified.
///
/// - `picked_data` is the GPU selection overlay
///   (`selection_config_revision`).
/// - `active_layer` only routes interaction; `annotations` is the dedicated
///   annotation layer, rasterized by its own pass under its own revision
///   (`annotation_config_revision`).
pub(in crate::renderer) fn raster_config_equal(left: &Config, right: &Config) -> bool {
    let model::internal::fields::ConfigFields {
        chart_area,
        top_x,
        bottom_x,
        left_y,
        right_y,
        chart_title,
        grid,
        legend,
        picked_data: _,
        colorbar,
        // Drawn with the chrome, from its series' size map (#798).
        size_legend,
        draw_style,
        coordinates,
        overlays,
        subplots,
        active_layer: _,
        annotations: _,
        // The bars' layout is drawn by the GPU pass, not rasterized.
        bar_groups: _,
        line_offsets,
        plot_background,
        // Markers drawn whole past the plot edge (#895): the GPU data
        // pass's transforms and scissors, not rasterized.
        clip_markers: _,
        background,
        // Who owns the layout: the margins it chose are drawn through the
        // axes, the title and the legend above; the state draws nothing.
        layout_state: _,
        // An interaction option (#440): no raster, no view state.
        snap_to_guides: _,
    } = model::internal::fields::config(left);
    chart_area == &right.chart_area
        && top_x == &right.top_x
        && bottom_x == &right.bottom_x
        && left_y == &right.left_y
        && right_y == &right.right_y
        && chart_title == &right.chart_title
        && grid == &right.grid
        && legend == &right.legend
        && colorbar == &right.colorbar
        && size_legend == &right.size_legend
        && draw_style == &right.draw_style
        // The grid, axes and labels are rings and spokes, a triangle, a box
        // that follows the camera, parallel axes with their own ranges, or
        // a rectangle.
        && coordinates == right.coordinates()
        // Every overlay field is chrome of its own panel (its axis, its
        // legend) or decides which panel draws a series.
        && overlays == &right.overlays
        // A subplot is a chart of its own: every field is its panels' chrome,
        // its series list or its links.
        && subplots == &right.subplots
        // Each member is a panel of its own with textures of its own, like
        // an overlay: the group decides how many panels the view holds and
        // which panel draws a series.
        && line_offsets == &right.line_offsets
        // The plot fill is the grid raster's first part (#203).
        && plot_background == &right.plot_background
        // The chart fill is the grid raster's first part (#265).
        && background == &right.background
}

/// Whether the hit map `HitMap::for_active_layer` registers for `after`
/// can differ from `before`'s in what a `HitId` names: another active layer,
/// other links of the active overlay (an own X axis registers on the top
/// side, a followed Y axis registers the chart's left one), or another
/// number of polar category labels (#309), each its own element.
pub(in crate::renderer) fn registration_changed(before: &Config, after: &Config) -> bool {
    let links = |config: &Config| {
        config
            .overlay_of_layer(config.active_layer())
            .map(|overlay| (overlay.link_x, overlay.link_y))
    };
    before.active_layer() != after.active_layer()
        || links(before) != links(after)
        || !before
            .polar_category_label_counts()
            .eq(after.polar_category_label_counts())
}

/// Whether two configs map data to the same pixels on every layer: the
/// overlay count, each overlay's links, X and Y ranges and the series each
/// one scales. Decoration-only overlay edits (axis colour, legend) are not
/// geometry.
pub(in crate::renderer) fn overlay_geometry_equal(left: &Config, right: &Config) -> bool {
    let axis_equal = |a: &AxisOptions, b: &AxisOptions| {
        AxisViewState::from_axis(a) == AxisViewState::from_axis(b)
            && break_geometry_equal(a, b)
            && genomic_geometry_equal(a, b)
            && a.category_order == b.category_order
    };
    left.overlays.len() == right.overlays.len()
        && left.overlays.iter().zip(&right.overlays).all(|(a, b)| {
            axis_equal(&a.y_axis, &b.y_axis)
                && axis_equal(&a.x_axis, &b.x_axis)
                && a.link_x == b.link_x
                && a.link_y == b.link_y
                && a.series == b.series
        })
}

/// Whether two axes' breaks map data to the same pixels (#200): the same
/// cut ranges, style, gap and piece sizing (#205). The mark and the piece
/// frames are chrome.
pub(in crate::renderer) fn break_geometry_equal(left: &AxisOptions, right: &AxisOptions) -> bool {
    fn geometry(
        axis: &AxisOptions,
    ) -> Option<(
        &[crate::config::AxisBreak],
        crate::config::AxisBreakStyle,
        f32,
        &crate::config::PieceSizing,
    )> {
        axis.breaks.as_ref().map(|breaks| {
            let model::internal::fields::AxisBreaksFields {
                ranges,
                style,
                gap_px,
                // Drawn on the axis line, not part of the mapping.
                mark: _,
                frame_each_panel: _,
                sizing,
            } = model::internal::fields::axis_breaks(breaks);
            (ranges.as_slice(), *style, *gap_px, sizing)
        })
    }
    geometry(left) == geometry(right)
}

/// Whether two axes' segment tables place data at the same coordinates
/// (#645): the same segment lengths, drawing order and gap. The names are
/// tick text, not part of the mapping.
pub(in crate::renderer) fn genomic_geometry_equal(left: &AxisOptions, right: &AxisOptions) -> bool {
    match (&left.genomic, &right.genomic) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.order == b.order
                && a.gap_fraction.to_bits() == b.gap_fraction.to_bits()
                // Stacked rows (#668): the segments each row draws; the
                // row names are tick text.
                && match (&a.rows, &b.rows) {
                    (None, None) => true,
                    (Some(a), Some(b)) => {
                        a.len() == b.len()
                            && a.iter().zip(b.iter()).all(|(a, b)| a.segments == b.segments)
                    }
                    _ => false,
                }
                // A compressed display (#670) moves the data too.
                && a.compress == b.compress
                && a.segments.len() == b.segments.len()
                && a.segments
                    .iter()
                    .zip(b.segments.iter())
                    .all(|(a, b)| a.length.to_bits() == b.length.to_bits())
        }
        _ => false,
    }
}

/// Whether two configs map data to the same pixels in every subplot: the
/// subplot count, the series each one draws and, per subplot chart with its
/// links applied, the same geometry `stream_config_equal` compares for the
/// parent.
pub(in crate::renderer) fn subplot_geometry_equal(
    left: &Config,
    right: &Config,
    series: &[SeriesConfig],
) -> bool {
    left.subplots.len() == right.subplots.len()
        && (0..left.subplots.len()).all(|index| {
            left.subplots[index].series == right.subplots[index].series
                && match (left.subplot_config(index), right.subplot_config(index)) {
                    (Some(a), Some(b)) => stream_config_equal(&a, &b, series),
                    _ => false,
                }
        })
}

/// The labels revision of a config and series edit (#443): the next one
/// when a series' value-label text differs (or the series list does) or the
/// categories and bar groups the labels are laid out over differ in any
/// panel, else `current`. Both sides are compared in place; nothing is
/// copied. A label drag changes offsets only and keeps it.
pub(in crate::renderer) fn labels_revision(
    current: RenderRevision,
    before: (&Config, &[SeriesConfig]),
    after: (&Config, &[SeriesConfig]),
) -> Result<RenderRevision> {
    let text_equal = before.1.len() == after.1.len()
        && before.1.iter().zip(after.1).all(|(a, b)| {
            a.series_id == b.series_id
                && data_render::value_label_text(&a.render_type)
                    == data_render::value_label_text(&b.render_type)
        });
    if text_equal && label_layout_equal(before.0, after.0) {
        Ok(current)
    } else {
        current.successor("chart labels revision")
    }
}

/// Whether two configs lay value labels out over the same categories: the
/// categorical axes, the bar groups, the overlays and each subplot with
/// the series it draws.
fn label_layout_equal(a: &Config, b: &Config) -> bool {
    a.bottom_x.categories == b.bottom_x.categories
        && a.left_y.categories == b.left_y.categories
        && a.top_x.categories == b.top_x.categories
        && a.right_y.categories == b.right_y.categories
        && a.bar_groups() == b.bar_groups()
        && a.overlays == b.overlays
        && a.subplots.len() == b.subplots.len()
        && a.subplots
            .iter()
            .zip(&b.subplots)
            .all(|(x, y)| x.series == y.series && label_layout_equal(&x.config, &y.config))
}

/// The annotation raster revision follows the layer's items only. Its
/// `visible` flag skips the composite without touching any texture, and the
/// anchor space (axes, data area) is chrome, so a change there already bumps
/// the raster revision whose refresh redoes the annotation rasters too.
pub(in crate::renderer) fn annotation_config_revision(
    current: RenderRevision,
    before: &Config,
    after: &Config,
) -> Result<RenderRevision> {
    if before.annotations.items != after.annotations.items {
        current.successor("chart annotation revision")
    } else {
        Ok(current)
    }
}

#[derive(Clone, Copy, Debug)]
pub(in crate::renderer) struct ChartRevisions {
    pub(in crate::renderer) desired: RenderRevision,
    pub(in crate::renderer) config: RenderRevision,
    pub(in crate::renderer) series: RenderRevision,
    pub(in crate::renderer) data: RenderRevision,
    pub(in crate::renderer) view: RenderRevision,
    pub(in crate::renderer) selection: RenderRevision,
    pub(in crate::renderer) raster: RenderRevision,
    /// The annotation layer's own raster revision: follows
    /// `annotations.items` only, so an annotation edit re-rasterizes the two
    /// annotation textures and nothing else, and a `visible` toggle
    /// re-rasterizes nothing.
    pub(in crate::renderer) annotation: RenderRevision,
    /// What the series' value labels are baked and laid out from (#443):
    /// moves only when [`labels_revision`] finds a series' label text, or
    /// the categories and groups the labels follow, changed. The value
    /// label atlas of a registered chart is keyed by it, so a pan, a zoom,
    /// a resize or a label drag never re-bakes.
    pub(in crate::renderer) labels: RenderRevision,
}

impl ChartRevisions {
    pub(in crate::renderer) fn initial(revision: RenderRevision) -> Self {
        Self {
            desired: revision,
            config: revision,
            series: revision,
            data: revision,
            view: revision,
            selection: revision,
            raster: revision,
            annotation: revision,
            labels: revision,
        }
    }
}

pub(in crate::renderer) struct ChartRenderState {
    pub(in crate::renderer) config: Config,
    pub(in crate::renderer) series: Vec<SeriesConfig>,
    pub(in crate::renderer) prepared_styles: Option<RegisteredChartStyles>,
    pub(in crate::renderer) selected: Option<HitId>,
    /// The selected part of the size legend (#798): an element that reads
    /// the series, so not in the config's hit map. At most one of it and
    /// `selected` is set.
    pub(in crate::renderer) size_legend_selected: Option<crate::size_legend::SizeLegendRef>,
    /// The snap guides of the decoration drag in progress (#440), drawn
    /// with the selection box only: selection chrome, never the document.
    pub(in crate::renderer) snap_guides: crate::layout::SnapGuides,
    /// One-shot renderer-owned request consumed by the next automatic stream.
    /// `None` preserves the caller-specified axis ranges.
    pub(in crate::renderer) stream_auto_fit_padding: Option<f64>,
    pub(in crate::renderer) revisions: ChartRevisions,
    /// Each series' fit extent from the last committed whole-chart auto-fit,
    /// by its fit stamp. A stamp names the series' columns by allocation, so a
    /// repeated fit over unchanged columns reuses the extent instead of
    /// rerunning the reduction; a fit replaces the whole map (#160).
    pub(in crate::renderer) fit_extents:
        HashMap<FitSeriesStamp, Option<crate::gpu_extent::GpuSeriesExtent>>,
    /// The surface a host draws this chart on through
    /// [`Renderer::prepare_registered`], when it set one with
    /// [`ChartMut::set_display`]; `None` draws the document as stored.
    pub(in crate::renderer) display: Option<ChartDisplay>,
    /// Whether an on-screen prepare has shown this chart, so an inked pick
    /// may draw and read its ink masks (#381, #569); a pick before it is
    /// refused with [`FiggyError::NotPrepared`] (#498).
    pub(in crate::renderer) inked: bool,
    /// The view this chart's ink masks are prepared into, built by the
    /// first inked pick ([`Renderer::refresh_ink_masks`], #569).
    pub(in crate::renderer) ink_view: Option<ChartView>,
    /// The generations this chart's ink masks were last brought up to date
    /// at; `None` until a pick has, and after a preparation that failed.
    pub(in crate::renderer) ink_stamp: Option<InkStamp>,
    /// The pick warm-up a browser renderer last scheduled for this chart
    /// (#363, #381, [`Renderer::warm_first_pick`]).
    #[cfg(target_arch = "wasm32")]
    pub(in crate::renderer) pick_warmup: Option<PickWarmup>,
    /// The range link exit fit in flight for this chart (#357): a browser
    /// cannot wait for its gather, so the frame that finds it complete
    /// writes the exits ([`Renderer::service_link_exit_fits`]). Always
    /// `None` on native, where the fit runs to the end when it is asked.
    pub(in crate::renderer) link_exit_fit: Option<PendingLinkExitFit>,
    /// The radius label fit in flight for this chart (#417), written by the
    /// frame that finds its gather complete
    /// ([`Renderer::service_radial_label_fits`]). Always `None` on native.
    pub(in crate::renderer) radial_label_fit: Option<PendingRadialLabelFit>,
}

/// A registered chart's radius label fit in flight (#417): the gather and
/// the config and series revisions it was begun from, a generation stamp,
/// so an edit before it completes fits the new document instead.
pub(in crate::renderer) struct PendingRadialLabelFit {
    pub(in crate::renderer) ticket: crate::renderer::RadialLabelFitTicket,
    pub(in crate::renderer) revision: (RenderRevision, RenderRevision),
}

/// A registered chart's range link exit fit in flight (#357): the gather
/// and the series revision it was begun from, a generation stamp, so a
/// series edit before it completes fits the new series instead.
pub(in crate::renderer) struct PendingLinkExitFit {
    pub(in crate::renderer) ticket: crate::renderer::LinkExitFitTicket,
    pub(in crate::renderer) revision: RenderRevision,
}

/// One chart's pick warm-up (#363): scalars only.
#[cfg(target_arch = "wasm32")]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::renderer) struct PickWarmup {
    /// The config and series revisions and the shader set it was scheduled
    /// for: a generation stamp, so an edit that moves either revision
    /// schedules it again.
    pub(in crate::renderer) stamp: (RenderRevision, RenderRevision, AssemblySet),
    /// The compile queue's settled count when the frame last created the
    /// pipelines whose compiles had resolved; `None` once every one has
    /// been created or has ended any other way.
    pub(in crate::renderer) adopting: Option<u64>,
}

/// A registered chart drawn scaled onto a surface (#160). The placed config
/// and the styles at the display scale are display parameters (rule 1): built
/// from the stored config and series when they change, never edited.
pub(in crate::renderer) struct ChartDisplay {
    pub(in crate::renderer) surface: (u32, u32),
    pub(in crate::renderer) placed: Option<PlacedDisplay>,
    /// The series' styles at `placed.scale`, with that scale's bits.
    pub(in crate::renderer) styles: Option<(u32, RegisteredChartStyles)>,
    /// The placement held by [`ChartMut::hold_display`] while the
    /// host drags a subplot (#205), instead of the surface fit.
    pub(in crate::renderer) hold: Option<HeldPlacement>,
}

/// A held placement: the scale and the surface position of the parent's
/// `chart_area` origin, as they were when the hold began.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::renderer) struct HeldPlacement {
    pub(in crate::renderer) scale: f32,
    pub(in crate::renderer) origin: [i64; 2],
}

impl ChartDisplay {
    /// `config` placed on this display: fitted to the surface
    /// ([`display_config_for_surface`]), or at the held scale and parent
    /// origin while a hold is on.
    pub(in crate::renderer) fn place(&self, config: &Config) -> (Config, Rect, f32) {
        match self.hold {
            Some(hold) => super::frame::held_display_config(config, hold.scale, hold.origin),
            None => display_config_for_surface(config, self.surface),
        }
    }
}

/// The stored config scaled and placed on the display surface, for one
/// config revision.
pub(in crate::renderer) struct PlacedDisplay {
    pub(in crate::renderer) config_revision: RenderRevision,
    pub(in crate::renderer) config: Config,
    pub(in crate::renderer) panel_rect: Rect,
    pub(in crate::renderer) scale: f32,
}

// GPU-only derivative; authoritative options stay in ChartRenderState.series.
// Style bindings use stable layouts and scale 1, independent of target format.
pub(in crate::renderer) struct RegisteredChartStyles {
    pub(in crate::renderer) series_revision: RenderRevision,
    pub(in crate::renderer) styles: Vec<ChartStyle>,
}

pub(in crate::renderer) enum ChartMutationValues {
    Config(Config),
    Series(Vec<SeriesConfig>),
    State {
        config: Config,
        series: Vec<SeriesConfig>,
    },
}

pub(in crate::renderer) struct PreparedChartMutation<'a> {
    pub(in crate::renderer) chart_state: &'a mut ChartRenderState,
    pub(in crate::renderer) visual_revision: &'a mut RenderRevision,
    pub(in crate::renderer) next_revisions: ChartRevisions,
    pub(in crate::renderer) next_visual_revision: RenderRevision,
    pub(in crate::renderer) values: ChartMutationValues,
    pub(in crate::renderer) picker: Option<PreparedActivePickerMutation<'a>>,
}

impl PreparedChartMutation<'_> {
    pub(in crate::renderer) fn commit(self) {
        if let Some(picker) = self.picker {
            picker.commit();
        }
        // Hosts may submit the full SSOT after a config-only edit or repeat
        // an identical state. Keep valid GPU style bindings when the ordered
        // declarations are unchanged, without altering mutation revisions.
        let same_series = match &self.values {
            ChartMutationValues::Config(_) => true,
            ChartMutationValues::Series(series) | ChartMutationValues::State { series, .. } => {
                self.chart_state.series == *series
            }
        };
        if same_series {
            if let Some(styles) = &mut self.chart_state.prepared_styles {
                if styles.series_revision == self.chart_state.revisions.series {
                    styles.series_revision = self.next_revisions.series;
                }
            }
            if let Some((_, styles)) = self
                .chart_state
                .display
                .as_mut()
                .and_then(|display| display.styles.as_mut())
            {
                if styles.series_revision == self.chart_state.revisions.series {
                    styles.series_revision = self.next_revisions.series;
                }
            }
        }
        match self.values {
            ChartMutationValues::Config(config) => self.chart_state.config = config,
            ChartMutationValues::Series(series) => self.chart_state.series = series,
            ChartMutationValues::State { config, series } => {
                self.chart_state.config = config;
                self.chart_state.series = series;
            }
        }
        // A fit belongs to the declarations that requested it. Replacing a
        // document (including a tab restore) must not inherit that request.
        self.chart_state.stream_auto_fit_padding = None;
        self.chart_state.revisions = self.next_revisions;
        *self.visual_revision = self.next_visual_revision;
    }
}

pub(in crate::renderer) struct ChartColumnInvalidation {
    pub(in crate::renderer) id: ChartId,
    pub(in crate::renderer) desired: RenderRevision,
    pub(in crate::renderer) data: RenderRevision,
}

pub(in crate::renderer) struct ColumnInvalidationPlan {
    pub(in crate::renderer) charts: Vec<ChartColumnInvalidation>,
    pub(in crate::renderer) visual: Option<RenderRevision>,
}

pub(in crate::renderer) struct ChartReplacementRevision {
    pub(in crate::renderer) id: ChartId,
    pub(in crate::renderer) revisions: ChartRevisions,
}

pub(in crate::renderer) struct ChartReplacementPlan {
    pub(in crate::renderer) target_id: ChartId,
    pub(in crate::renderer) config: Config,
    pub(in crate::renderer) series: Vec<SeriesConfig>,
    pub(in crate::renderer) revisions: Vec<ChartReplacementRevision>,
    pub(in crate::renderer) visual: RenderRevision,
    /// The target's element selection ends: the registration it was made
    /// in changes.
    pub(in crate::renderer) clear_selection: bool,
}

impl ChartReplacementPlan {
    pub(in crate::renderer) fn publish(
        self,
        chart_states: &mut HashMap<ChartId, ChartRenderState>,
        visual_revision: &mut RenderRevision,
    ) {
        // The plan's ids were read from this map, which the guard has held
        // exclusively since: every chart is still registered, and a chart
        // that were not would have nothing to publish to.
        if let Some(target) = chart_states.get_mut(&self.target_id) {
            target.config = self.config;
            target.series = self.series;
            if self.clear_selection {
                target.selected = None;
                target.size_legend_selected = None;
                target.snap_guides = crate::layout::SnapGuides::NONE;
            }
        }
        for update in self.revisions {
            if let Some(state) = chart_states.get_mut(&update.id) {
                state.revisions = update.revisions;
            }
        }
        *visual_revision = self.visual;
    }
}

impl ColumnInvalidationPlan {
    pub(in crate::renderer) fn prospective_desired_revision(
        &self,
        id: ChartId,
        current: RenderRevision,
    ) -> RenderRevision {
        self.charts
            .iter()
            .find(|update| update.id == id)
            .map_or(current, |update| update.desired)
    }

    pub(in crate::renderer) fn publish(
        self,
        chart_states: &mut HashMap<ChartId, ChartRenderState>,
        visual_revision: &mut RenderRevision,
    ) {
        for update in self.charts {
            // The plan's ids were read from this map, which the guard has
            // held exclusively since; see `ChartReplacementPlan::publish`.
            let Some(state) = chart_states.get_mut(&update.id) else {
                continue;
            };
            // A column edit changes what is drawn, not any declaration.
            let ChartRevisions {
                desired,
                config: _,
                series: _,
                data,
                view: _,
                selection: _,
                raster: _,
                annotation: _,
                labels: _,
            } = &mut state.revisions;
            *desired = update.desired;
            *data = update.data;
        }
        if let Some(visual) = self.visual {
            *visual_revision = visual;
        }
    }
}

pub(in crate::renderer) struct ChartSeriesRemoval {
    pub(in crate::renderer) id: ChartId,
    /// Set when the chart's series that reference the column are removed.
    pub(in crate::renderer) referencing: Option<SeriesRemovalRevisions>,
    /// Set when the chart's config is replaced with the removal.
    pub(in crate::renderer) replacement: Option<ChartConfigReplacement>,
    pub(in crate::renderer) desired: RenderRevision,
    pub(in crate::renderer) raster: RenderRevision,
}

/// The revisions a chart publishes when its referencing series are removed.
pub(in crate::renderer) struct SeriesRemovalRevisions {
    pub(in crate::renderer) series: RenderRevision,
    pub(in crate::renderer) data: RenderRevision,
}

/// A chart config published with a column removal, and its revisions.
pub(in crate::renderer) struct ChartConfigReplacement {
    pub(in crate::renderer) config: Config,
    pub(in crate::renderer) config_revision: RenderRevision,
    pub(in crate::renderer) selection: RenderRevision,
    pub(in crate::renderer) annotation: RenderRevision,
    pub(in crate::renderer) view: Option<RenderRevision>,
}

pub(in crate::renderer) struct ColumnRemovalPlan {
    pub(in crate::renderer) charts: Vec<ChartSeriesRemoval>,
    pub(in crate::renderer) visual: Option<RenderRevision>,
}

impl ColumnRemovalPlan {
    pub(in crate::renderer) fn publish(
        self,
        chart_states: &mut HashMap<ChartId, ChartRenderState>,
        visual_revision: &mut RenderRevision,
        dropped: impl Fn(&SeriesConfig) -> bool,
    ) {
        for update in self.charts {
            // The plan's ids were read from this map, which the guard has
            // held exclusively since; see `ChartReplacementPlan::publish`.
            let Some(state) = chart_states.get_mut(&update.id) else {
                continue;
            };
            let ChartRevisions {
                desired,
                config: config_revision,
                series: series_revision,
                data,
                view,
                selection,
                raster,
                annotation,
                // A removed column drops the series that read it and the
                // links to it: no remaining label text or category moves.
                labels: _,
            } = &mut state.revisions;
            if let Some(referencing) = update.referencing {
                state.series.retain(|series| !dropped(series));
                *series_revision = referencing.series;
                *data = referencing.data;
            }
            if let Some(replacement) = update.replacement {
                state.config = replacement.config;
                *config_revision = replacement.config_revision;
                *selection = replacement.selection;
                *annotation = replacement.annotation;
                if let Some(next_view) = replacement.view {
                    *view = next_view;
                }
            }
            *desired = update.desired;
            *raster = update.raster;
        }
        if let Some(visual) = self.visual {
            *visual_revision = visual;
        }
    }
}

/// The series that stay when every series `dropped` recognizes leaves
/// (`series_dropped_with_column`, for one column or several).
pub(in crate::renderer) fn series_after_column_removal(
    series: &[SeriesConfig],
    dropped: impl Fn(&SeriesConfig) -> bool,
) -> Result<Vec<SeriesConfig>> {
    let retained = series.iter().filter(|series| !dropped(series)).count();
    let mut candidate = Vec::new();
    candidate
        .try_reserve_exact(retained)
        .map_err(|error| FiggyError::StateAllocationFailed {
            resource: "column removal series candidate",
            reason: error.to_string(),
        })?;
    candidate.extend(series.iter().filter(|series| !dropped(series)).cloned());
    Ok(candidate)
}

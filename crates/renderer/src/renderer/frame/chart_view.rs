//! Chart views, their layer stamps and panel raster keys.

use super::*;

/// Per-panel GPU resources: separate grid + decoration textures (for layered
/// compositing) plus the transform uniform.
///
/// Grid (below data) and decoration (axis lines, labels — above data) are
/// rasterized to two textures so the GPU can composite in order:
/// `grid → data → decoration`.
pub struct ChartView {
    pub(in crate::renderer) grid_texture: TrackedTexture,
    pub(in crate::renderer) grid_bind_group: wgpu::BindGroup,
    pub(in crate::renderer) decoration_texture: TrackedTexture,
    pub(in crate::renderer) decoration_bind_group: wgpu::BindGroup,
    /// The annotation layer: spans below the data, everything else above
    /// every panel of the document (#414), as GPU marks (#603). A slot that
    /// draws nothing holds no layer.
    /// Refreshed by `refresh_axis*` (the anchor space may have moved) and by
    /// `refresh_annotations` (the items changed); never by anything else.
    pub(in crate::renderer) annotation_marks: crate::annotation_marks::LayerMarks,
    pub(in crate::renderer) annotation_map: crate::annotation::AnnotationMap,
    /// The annotation whose selection box the overlay carries.
    pub(in crate::renderer) annotation_selected: Option<usize>,
    /// The snap guides of the annotation drag in progress (#440), drawn
    /// with that selection box; never part of the document.
    pub(in crate::renderer) annotation_guides: crate::layout::SnapGuides,
    /// Where the annotation textures are drawn, in surface coordinates: the
    /// document's area (#414), the panel rect on a view without subplots.
    pub(in crate::renderer) annotation_rect: Rect,
    pub(in crate::renderer) layer_stamps: ChartViewLayerStamps,
    pub(in crate::renderer) transform_buffer: TrackedBuffer,
    pub(in crate::renderer) transform_bg: wgpu::BindGroup,
    /// The panel's genomic start table and the group 0 of its genomic
    /// entries (#645), present only while the panel has a genomic axis.
    /// Kept to the configuration by every raster refresh.
    #[cfg(feature = "genomic")]
    pub(in crate::renderer) genomic: Option<data_render::GenomicStarts>,
    /// Moves on every content change, so a prepared token can tell it is
    /// stale. The cell's allocation is also the panel's identity (the
    /// resident display cache keys on it), so it is created once and never
    /// replaced. See "Identity and staleness checks" in `ARCHITECTURE.md`.
    pub(in crate::renderer) content_revision: Arc<std::sync::atomic::AtomicU64>,
    /// Changes only when the streamed data prefix's coordinate space changes.
    /// Decoration texture rewrites deliberately leave this revision untouched.
    pub(in crate::renderer) stream_revision: Arc<std::sync::atomic::AtomicU64>,
    /// Panel pixel rect in surface coordinates.
    pub(in crate::renderer) panel_rect: Rect,
    /// The display or export scale the view's rasters were drawn at
    /// ([`Renderer::create_chart_view`] with [`ViewOptions::with_display_scale`];
    /// 1 otherwise; [`Renderer::refresh_axis`] redraws at it), the one a
    /// broken axis' piece frames snapped on (#205).
    pub(in crate::renderer) display_scale: f32,
    /// Generation of the renderer's cached constellation backdrop currently
    /// uploaded into `grid_texture` (`None` = non-cached content). Lets
    /// `refresh_axis` skip the full-panel texture write on cache hits.
    pub(in crate::renderer) grid_space_gen: Option<u64>,
    /// Tick-guard substitutions in the current axis raster, derived from the
    /// chart that `create_chart_view` or the last successful `refresh_axis*`
    /// rasterized. On a layered view this is the merged list of every panel,
    /// overlay warnings tagged `WarningAxis::OverlayY(index)` or
    /// `WarningAxis::OverlayX(index)`.
    pub(in crate::renderer) tick_warnings: Vec<crate::RenderWarning>,
    /// Legend symbols that do not draw the series they name (#483),
    /// derived where the renderer holds the chart's series: a registered
    /// chart's view, when it is redrawn from the chart. Always empty on a
    /// view of a held `Chart`.
    pub(in crate::renderer) legend_warnings: Vec<crate::RenderWarning>,
    /// Hexagonal grids whose coordinates the GPU check found not uniform
    /// (#692), refreshed by every prepare once the check has been read back.
    pub(in crate::renderer) lattice_warnings: Vec<crate::RenderWarning>,
    /// `tick_warnings`, then the annotation layer's skipped items, then
    /// `legend_warnings`, then `lattice_warnings`.
    pub(in crate::renderer) render_warnings: Vec<crate::RenderWarning>,
    /// One nested single-panel view per overlay layer, in `Config::overlays`
    /// order. Each holds its own grid and decoration textures and transform
    /// uniform; none nests further (one level of layering).
    pub(in crate::renderer) overlay_views: Vec<ChartView>,
    /// What this panel's textures hold: the internal panel config, the
    /// selection boxes composited into its decoration texture, the font
    /// generation and the panel rect of the last raster. A refresh that
    /// arrives with the same key uploads nothing, which is what keeps the
    /// other layers' textures untouched when one layer is edited.
    pub(in crate::renderer) raster_key: Option<PanelRasterKey>,
    /// Counts the rasters uploaded into this panel's textures.
    pub(in crate::renderer) raster_generation: u64,
    /// What the base view's raster was last drawn from by
    /// [`Renderer::prepare`] or [`Renderer::prepare_registered`] (#265):
    /// they redraw it when this no longer matches. A view made or refreshed
    /// from a held chart as `prepare` would draw it records that chart;
    /// otherwise it is `None` and the next prepare redraws once. A redraw
    /// whose raster keys all match uploads nothing.
    pub(in crate::renderer) raster_source: Option<RasterSource>,
    /// What the annotation layer was last rasterized from: a refresh that
    /// arrives with the same key uploads nothing, as [`Self::raster_key`]
    /// does for the panel rasters (#265).
    pub(in crate::renderer) annotation_key: Option<AnnotationRasterKey>,
}

/// The chart content and font a view's raster was drawn from, compared by
/// prepare before it draws (#265).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::renderer) struct RasterSource {
    pub(in crate::renderer) chart: RasterChart,
    /// [`crate::text_render::font_generation`] when it was drawn.
    pub(in crate::renderer) font_generation: u64,
    /// The panel rect and scale it was drawn at: a registered chart's
    /// display placement can move without a document change.
    pub(in crate::renderer) panel_rect: Rect,
    pub(in crate::renderer) scale: f32,
}

/// Which chart content a raster was drawn from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::renderer) enum RasterChart {
    /// A host-held [`Chart`] at its raster stamp, drawn as a bare frame
    /// for its subplots or as written: the series it is drawn with decide
    /// that, not the stamp (#1062).
    Held { stamp: u64, bare: bool },
    /// A registered chart at its raster and annotation revisions.
    Registered {
        chart: ChartId,
        raster: RenderRevision,
        annotation: RenderRevision,
    },
}

/// Cache key of the annotation layer's rasters: the whole document (the
/// anchor space follows the axes and the data area), the selected item, the
/// font and the panel rect the raster is sized by.
#[derive(Clone, PartialEq)]
pub(in crate::renderer) struct AnnotationRasterKey {
    pub(in crate::renderer) config: Config,
    pub(in crate::renderer) selected: Option<usize>,
    pub(in crate::renderer) guides: crate::layout::SnapGuides,
    pub(in crate::renderer) font_generation: u64,
    pub(in crate::renderer) panel_rect: Rect,
}

/// Cache key of one panel's grid and decoration rasters.
#[derive(Clone, PartialEq)]
pub(in crate::renderer) struct PanelRasterKey {
    pub(in crate::renderer) config: Config,
    pub(in crate::renderer) selection: Vec<crate::select::SelectionBox>,
    pub(in crate::renderer) font_generation: u64,
    pub(in crate::renderer) panel_rect: Rect,
    /// The display or export scale the raster snapped its piece frames on
    /// (#205).
    pub(in crate::renderer) scale: f32,
    /// What the size legend (#798) drew from its series: the size map,
    /// marker shape and colour, configuration only. A series edit moves it
    /// without a config edit.
    pub(in crate::renderer) size_legend: SizeLegendKey,
}

/// The series settings a drawn size legend read ([`PanelRasterKey`]).
pub(in crate::renderer) type SizeLegendKey = Option<(
    crate::data_config::PointSizeMap,
    crate::data_config::ScatterShape,
    crate::Color,
)>;

/// The size legend key of `config` drawn with `series`.
pub(in crate::renderer) fn size_legend_key(
    config: &Config,
    series: &[crate::data_config::SeriesConfig],
) -> SizeLegendKey {
    crate::chrome::size_legend_markers(config, series)
        .map(|(map, shape, color)| (map.clone(), shape.clone(), color))
}

impl PanelRasterKey {
    /// The annotation layer has its own rasters and revision, so it is not
    /// part of the axis key: an annotation edit keeps every panel's cache.
    pub(in crate::renderer) fn new(
        config: &Config,
        series: &[crate::data_config::SeriesConfig],
        selection: &[crate::select::SelectionBox],
        font_generation: u64,
        panel_rect: Rect,
        scale: f32,
    ) -> Self {
        let mut config = config.clone();
        config.annotations = crate::AnnotationLayer::empty();
        let size_legend = size_legend_key(&config, series);
        Self {
            config,
            selection: selection.to_vec(),
            font_generation,
            panel_rect,
            scale,
            size_legend,
        }
    }
}

/// How many times each raster layer of a [`ChartView`] has been written,
/// starting at 1 for the view's creation. Lets a host or a test prove that a
/// refresh touched only the layer it was asked for. A refresh that writes
/// no texture leaves its layer's count alone: an annotation layer that
/// draws nothing before and after a refresh keeps `annotations` (#569).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChartViewLayerStamps {
    pub grid: u64,
    pub decoration: u64,
    pub annotations: u64,
}

impl ChartView {
    pub fn panel_rect(&self) -> Rect {
        self.panel_rect
    }

    /// The number of overlay layers this view holds textures for, which is
    /// the overlay count of the config it was created or last refreshed with.
    pub fn overlay_count(&self) -> usize {
        self.overlay_views.len()
    }

    /// How many rasters have been uploaded into each panel's textures, base
    /// panel first and then one entry per overlay. An edit of one layer
    /// advances only that layer's entry (and the top panel's, when the
    /// selection boxes it carries change); a frame that reuses a panel's
    /// cached raster leaves its entry alone.
    pub fn layer_raster_generations(&self) -> Vec<u64> {
        std::iter::once(self.raster_generation)
            .chain(self.overlay_views.iter().map(|view| view.raster_generation))
            .collect()
    }

    /// Renderer-measured annotation hit map of the current annotation
    /// raster, in the chart's own coordinates (the chart area's frame).
    /// Rebuilt by `refresh_axis*` and `refresh_annotations`; a `HitId` from
    /// it is valid until the next of those calls.
    pub fn annotation_map(&self) -> &crate::annotation::AnnotationMap {
        &self.annotation_map
    }

    /// The pointer route of the active layer at `position`: while
    /// `config.active_layer()` is `Annotations` (and the layer is shown) the
    /// annotation items of this view sit on top of `hit_map`, otherwise only
    /// `hit_map` answers and clicks pass through the items. `config` is the
    /// config the view was last refreshed with (the display config of a
    /// scaled view) and `hit_map` its [`crate::HitMap::for_active_layer`] map, so
    /// both maps measure in the same pixels.
    ///
    /// The size legends (#798) lie above the chart's own elements: the
    /// chart's and the subplots' on the base layer, a subplot's on its own
    /// layer ([`crate::chrome::size_legend_hit`]). `series` are the chart's
    /// series, borrowed for them, and they are measured at the view's
    /// display scale, as they were drawn. They also decide whether a parent
    /// that only holds subplots is drawn, and so hit, as a bare frame
    /// ([`crate::HitMap::hit_test_drawn`], #1062).
    pub fn hit_test_active_layer(
        &self,
        config: &Config,
        series: &[crate::data_config::SeriesConfig],
        hit_map: &crate::HitMap,
        position: [f32; 2],
    ) -> Option<crate::annotation::LayerHit> {
        let measure = crate::CpuTextMeasure::for_style(&config.draw_style);
        if let Some(hit) =
            self.annotation_map
                .route(config.active_layer(), &config.annotations, position, || {
                    None
                })
        {
            return Some(hit);
        }
        if let Some(part) = crate::chrome::size_legend_hit(
            config,
            series,
            &measure,
            self.display_scale,
            position[0],
            position[1],
        ) {
            return Some(crate::annotation::LayerHit::SizeLegend(part));
        }
        // A parent that only holds subplots is hit as it is drawn: a bare
        // frame (#1062).
        hit_map
            .hit_test_drawn(
                config,
                series.iter().map(|series| series.series_id.as_str()),
                &measure,
                position[0],
                position[1],
            )
            .map(crate::annotation::LayerHit::Element)
    }

    /// The annotation whose selection box the overlay currently carries, as
    /// last passed to [`Renderer::refresh_annotations`].
    pub fn annotation_selected(&self) -> Option<usize> {
        self.annotation_selected
    }

    /// The snap guides the annotation overlay currently draws with its
    /// selection box (#440), as last passed to
    /// [`Renderer::refresh_annotations`] ([`AnnotationRefresh::with_guides`]).
    pub fn annotation_snap_guides(&self) -> crate::layout::SnapGuides {
        self.annotation_guides
    }

    pub fn layer_stamps(&self) -> ChartViewLayerStamps {
        self.layer_stamps
    }

    pub(in crate::renderer) fn rebuild_render_warnings(&mut self) {
        self.render_warnings = self
            .tick_warnings
            .iter()
            .chain(self.annotation_map.warnings())
            .chain(&self.legend_warnings)
            .chain(&self.lattice_warnings)
            .cloned()
            .collect();
    }

    /// The annotation marks' draws for the stream display composition,
    /// which draws underlay and overlay itself.
    pub(crate) fn annotation_draws(
        &self,
        visible: bool,
    ) -> (
        Option<crate::annotation_marks::MarkDraw>,
        Option<crate::annotation_marks::MarkDraw>,
    ) {
        if !visible {
            return (None, None);
        }
        self.annotation_marks.draws()
    }

    /// The tick settings this view's current axis raster drew differently
    /// from how its chart's config wrote them: an impossible `major_spacing`
    /// drawn at automatic spacing, a clamped `minor_count`, an adjusted log
    /// decade step. Empty when every setting is drawn as written.
    ///
    /// [`Renderer::create_chart_view`] sets it, and every successful
    /// [`Renderer::refresh_axis`]
    /// re-derives it from the chart it rasterized; nothing else changes it.
    /// A host that refreshes only when its dirty flag or
    /// [`ChartRenderStamp::needs_raster_since`] says the raster changed reads
    /// it right after that refresh. Compare with the previous list to report
    /// changes only; a NaN `requested` never compares equal.
    ///
    /// The tick warnings are followed by the annotation layer's
    /// `AnnotationSkipped` warnings, re-derived by `refresh_annotations` and
    /// by every `refresh_axis*` (the latter redoes the annotation raster),
    /// and then by `LegendSymbolMismatch` warnings (#483). Those need the
    /// chart's series, so only a registered chart's view reports them,
    /// re-derived whenever `prepare_registered` redraws it (a series or
    /// config edit does); a view of a held `Chart` never does.
    pub fn render_warnings(&self) -> &[crate::RenderWarning] {
        &self.render_warnings
    }

    pub(in crate::renderer) fn advance_content_revision(&self) -> Result<u64> {
        self.content_revision
            .try_update(
                std::sync::atomic::Ordering::AcqRel,
                std::sync::atomic::Ordering::Acquire,
                |current| current.checked_add(1),
            )
            .map(|previous| previous + 1)
            .map_err(|_| FiggyError::CounterExhausted {
                counter: "chart view content revision",
            })
    }

    pub(in crate::renderer) fn advance_stream_revision(&self) -> Result<u64> {
        self.stream_revision
            .try_update(
                std::sync::atomic::Ordering::AcqRel,
                std::sync::atomic::Ordering::Acquire,
                |current| current.checked_add(1),
            )
            .map(|previous| previous + 1)
            .map_err(|_| FiggyError::CounterExhausted {
                counter: "chart view stream revision",
            })
    }
}

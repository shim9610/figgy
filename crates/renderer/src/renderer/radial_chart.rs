//! The radial chart handle (#512): a radial chart is registered by
//! [`Renderer::register_radial_chart`] and reached only through its
//! [`RadialChartId`]. The Cartesian chart calls take a [`ChartId`] and the
//! radial calls a [`RadialChartId`], so neither can be given the other's id:
//! the types keep them apart.
//!
//! The radial chart is DataLess. The renderer owns its document
//! ([`RadialChart`]), as it owns a registered Cartesian chart's config: the
//! document is registered with the chart, read by every call that draws or
//! exports it ([`RadialChartRef::chart`]), and replaced or edited through the
//! handle ([`RadialChartMut::set_chart`], [`RadialChartMut::edit_chart`]),
//! validated before the document changes. Next to it the renderer keeps the
//! chart's caches (the frame, the label raster and the annotation layer),
//! so several radial charts on one renderer each keep their own. The radial
//! pipelines are the renderer's, created with its first radial chart and
//! again when its target format changes.

use super::*;
use crate::radial::{
    RadialCache, RadialChart, RadialError, RadialExportBackground, RadialFrame, RadialPipelines,
};

/// A registered radial chart (#512). Issued by
/// [`Renderer::register_radial_chart`]; the Cartesian chart calls, which
/// take a [`ChartId`], cannot be given one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RadialChartId(pub(crate) ChartId);

/// One registered radial chart (#512): its document, the single source of
/// truth, and the caches built from it.
pub(super) struct RadialEntry {
    chart: RadialChart,
    cache: RadialCache,
}

/// The calls of one radial chart (#512), from [`Renderer::radial_chart`]:
/// its document's edits, prepare, export and the cache. Every call reads the
/// document the renderer stores for the chart. The frames it returns pick,
/// hit-test and drag decorations on their own ([`RadialFrame`]); a drag
/// edits the document through [`Self::edit_chart`].
///
/// The radial chart guide follows; the radial types it names are exported
/// at the crate root.
///
#[doc = include_str!("../../RADIAL.md")]
pub struct RadialChartMut<'r> {
    renderer: &'r mut Renderer,
    id: ChartId,
}

/// The read-only calls of one radial chart (#512), from
/// [`Renderer::radial_chart_ref`]: its document and its cached frame.
#[derive(Clone, Copy)]
pub struct RadialChartRef<'r> {
    id: ChartId,
    entry: &'r RadialEntry,
}

impl std::fmt::Debug for RadialChartMut<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RadialChartMut")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for RadialChartRef<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RadialChartRef")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// The document rules a radial chart is held to before the renderer stores
/// it ([`RadialChart::validate`]): values, options and the split. The layout
/// at a size and scale (the labels fitting the canvas) is checked by each
/// prepare and export.
fn validated(chart: &RadialChart) -> Result<()> {
    chart
        .validate()
        .map_err(|error| FiggyError::Radial(RadialError::Invalid(error.into_kind())))
}

impl Renderer {
    /// Registers radial chart `chart` (#512) and returns its id: the
    /// renderer stores the document, validated first
    /// ([`RadialChart::validate`]). Nothing is drawn until
    /// [`RadialChartMut::prepare`]. The first radial chart creates the
    /// renderer's radial pipelines, synchronously; in the browser use
    /// [`Self::register_radial_chart_async`], which compiles them through
    /// WebGPU's asynchronous compiler first.
    ///
    /// A radial chart draws into RGBA8 or BGRA8 targets, linear or sRGB: on
    /// another target format this is
    /// `FiggyError::Radial(RadialError::Invalid(RuleKind::RadialTargetFormat))`.
    pub fn register_radial_chart(&mut self, chart: RadialChart) -> Result<RadialChartId> {
        let result = self.register_radial_chart_unreported(chart);
        self.reported(result)
    }

    /// [`Self::register_radial_chart`], creating the radial pipelines
    /// through the browser's asynchronous compile path (#512), as the
    /// renderer's other browser pipelines are. On native it is
    /// [`Self::register_radial_chart`].
    pub async fn register_radial_chart_async(
        &mut self,
        chart: RadialChart,
    ) -> Result<RadialChartId> {
        #[cfg(target_arch = "wasm32")]
        if self.radial_pipelines_stale() {
            self.check_device_and_pool()?;
            validated(&chart)?;
            RadialPipelines::compile_async(
                &self.device,
                self.surface_format,
                self.host_sample_count,
            )
            .await?;
        }
        self.register_radial_chart(chart)
    }

    fn register_radial_chart_unreported(&mut self, chart: RadialChart) -> Result<RadialChartId> {
        // A lost device refuses here (#469), as every later call would.
        self.check_device_and_pool()?;
        validated(&chart)?;
        self.ensure_radial_pipelines()?;
        let id_value = self
            .next_chart_id
            .checked_add(1)
            .ok_or(FiggyError::CounterExhausted {
                counter: "chart id",
            })?;
        let pipelines = self.pipelines.radial.as_ref().ok_or(FiggyError::internal(
            "the radial pipelines were just created",
        ))?;
        let cache = RadialCache::new(self.renderer_device(), pipelines);
        let id = ChartId {
            renderer_identity: self.renderer_identity,
            sequence: id_value,
        };
        self.radial_charts
            .try_reserve(1)
            .map_err(|error| FiggyError::StateAllocationFailed {
                resource: "radial chart",
                reason: error.to_string(),
            })?;
        self.radial_charts.insert(id, RadialEntry { chart, cache });
        self.next_chart_id = id_value;
        Ok(RadialChartId(id))
    }

    /// The calls of radial chart `id`.
    pub fn radial_chart(&mut self, id: RadialChartId) -> Result<RadialChartMut<'_>> {
        if !self.radial_charts.contains_key(&id.0) {
            return Err(FiggyError::UnknownChart { id: id.0 });
        }
        Ok(RadialChartMut {
            renderer: self,
            id: id.0,
        })
    }

    /// The read-only calls of radial chart `id`.
    pub fn radial_chart_ref(&self, id: RadialChartId) -> Result<RadialChartRef<'_>> {
        let entry = self
            .radial_charts
            .get(&id.0)
            .ok_or(FiggyError::UnknownChart { id: id.0 })?;
        Ok(RadialChartRef { id: id.0, entry })
    }

    /// The registered radial charts' ids, in no particular order.
    pub fn radial_chart_ids(&self) -> impl Iterator<Item = RadialChartId> + '_ {
        self.radial_charts.keys().copied().map(RadialChartId)
    }

    /// Whether the target pipeline set has no radial pipelines yet. A
    /// target change replaces the set without them ([`Self::ensure_target`]),
    /// so the ones held always match the target's format and sample count.
    fn radial_pipelines_stale(&self) -> bool {
        self.pipelines.radial.is_none()
    }

    /// Create the radial pipelines in the target pipeline set, for the
    /// renderer's target format and the host's sample count (its frames
    /// are drawn into the host's pass, #986), when they are missing
    /// (#512, #572): with the first radial chart, and with the first radial
    /// call after a target change.
    pub(in crate::renderer) fn ensure_radial_pipelines(&mut self) -> Result<()> {
        if self.radial_pipelines_stale() {
            let pipelines = RadialPipelines::create(
                &self.device,
                self.pipeline_cache.as_ref(),
                self.surface_format,
                self.host_sample_count,
            )?;
            self.pipelines.radial = Some(pipelines);
        }
        Ok(())
    }
}

impl<'r> RadialChartRef<'r> {
    /// The chart's handle.
    pub fn id(&self) -> RadialChartId {
        RadialChartId(self.id)
    }

    /// The chart's document, as the renderer stores it: what every draw and
    /// export of the chart reads, and what a host saves.
    pub fn chart(&self) -> &'r RadialChart {
        &self.entry.chart
    }

    /// The frame the chart's last [`RadialChartMut::prepare`] cached, if
    /// any: the one a prepare with the same arguments returns again while
    /// the document is unchanged.
    pub fn cached_frame(&self) -> Option<Arc<RadialFrame>> {
        self.entry.cache.cached_frame()
    }
    /// Where the chart is drawn at logical `size` (#832): its circle and
    /// its labels' bounds, as every frame and export at that size draws
    /// them ([`crate::RadialLayout`]). Computed on the CPU from the stored
    /// document on each call; nothing is prepared or kept.
    pub fn layout(&self, size: (u32, u32)) -> Result<crate::RadialLayout> {
        crate::radial::layout_of(&self.entry.chart, size)
    }
}

impl RadialChartMut<'_> {
    /// The chart's handle.
    pub fn id(&self) -> RadialChartId {
        RadialChartId(self.id)
    }

    /// The chart's document, as the renderer stores it.
    pub fn chart(&self) -> Result<&RadialChart> {
        self.renderer
            .radial_charts
            .get(&self.id)
            .map(|entry| &entry.chart)
            .ok_or(FiggyError::UnknownChart { id: self.id })
    }

    /// Replaces the document. It is validated first
    /// ([`RadialChart::validate`]); a refused document changes nothing. The
    /// next prepare or export draws the new document: the cached frame and
    /// label raster are reused only for what the edit left unchanged (a
    /// hover reuses the labels, #313).
    pub fn set_chart(&mut self, chart: RadialChart) -> Result<()> {
        let result = validated(&chart).and_then(|()| {
            self.entry()?.chart = chart;
            Ok(())
        });
        self.renderer.reported(result)
    }

    /// Edits the document through `edit`, as
    /// [`crate::MonotonicChart::edit_config`] does: `edit` works on a copy,
    /// which replaces the document once it validates; a refused edit
    /// changes nothing. A decoration drag or resize on a frame, an
    /// annotation edit and a label regeneration go through it, for example
    /// `chart.edit_chart(|c| frame.drag_decoration(c, hit, dx, dy))`.
    pub fn edit_chart<R>(&mut self, edit: impl FnOnce(&mut RadialChart) -> R) -> Result<R> {
        let result = self.chart().cloned().and_then(|mut chart| {
            let value = edit(&mut chart);
            validated(&chart)?;
            self.entry()?.chart = chart;
            Ok(value)
        });
        self.renderer.reported(result)
    }

    fn entry(&mut self) -> Result<&mut RadialEntry> {
        self.renderer
            .radial_charts
            .get_mut(&self.id)
            .ok_or(FiggyError::UnknownChart { id: self.id })
    }

    /// The chart's document and caches, the caches on the renderer's
    /// current radial pipelines.
    fn state(&mut self) -> Result<(&RadialChart, &mut RadialCache)> {
        self.renderer.health.check()?;
        self.renderer.ensure_radial_pipelines()?;
        let offscreen = self.renderer.self_drawn_offscreen();
        let renderer = &mut *self.renderer;
        let pipelines = renderer
            .pipelines
            .radial
            .as_ref()
            .ok_or(FiggyError::internal(
                "the radial pipelines were just ensured",
            ))?;
        let entry = renderer
            .radial_charts
            .get_mut(&self.id)
            .ok_or(FiggyError::UnknownChart { id: self.id })?;
        entry.cache.use_pipelines(pipelines);
        entry.cache.offscreen = offscreen;
        Ok((&entry.chart, &mut entry.cache))
    }

    /// The frame step every prepare takes first (#494, #512): outside a
    /// frame open on the bundle it retires what earlier frames left.
    fn begin_prepare(&mut self) -> Result<(&RadialChart, &mut RadialCache)> {
        self.renderer.frame_prepare();
        self.state()
    }

    /// Remove the chart with its document. Its caches retire at the
    /// renderer's next boundary; frames the host still holds stay valid.
    pub fn remove(self) -> Result<()> {
        self.renderer.radial_charts.remove(&self.id);
        Ok(())
    }

    /// The chart at logical `size` and `scale`: `scale` (at least 0.5)
    /// increases actual geometry AND glyph resolution without changing the
    /// layout. A document whose layout does not fit is refused and the
    /// last valid snapshot stays cached. All document fields participate in
    /// reuse. Each logical dimension must be at least 1 (below 160 the
    /// layout's reserves shrink with the canvas, and labels without room
    /// fail with `RuleKind::RadialLabelsNoRoom`, #904); physical output
    /// must fit the device texture limit. Document edits need no manual
    /// cache invalidation.
    ///
    /// The frame owns an immutable GPU snapshot: draw it with
    /// [`RadialFrame::draw`] into a single-sample target of the renderer's
    /// format. Its decoration calls take the document it was prepared from
    /// ([`RadialChartRef::chart`]). Like every `prepare*`, outside a frame
    /// guard ([`Renderer::begin_frame`]) it first retires what earlier
    /// frames left; inside one it retires nothing.
    pub fn prepare(&mut self, size: (u32, u32), scale: f32) -> Result<Arc<RadialFrame>> {
        let (chart, cache) = self.begin_prepare()?;
        Ok(cache.prepare(chart, size, scale)?)
    }

    /// [`Self::prepare`] with `guides`, the snap guides of the decoration
    /// drag in progress (a host's [`crate::layout::DragSnap::guides`], #440),
    /// drawn with the selected decoration's selection box in the chart's
    /// logical frame; nothing without a selected decoration.
    /// [`crate::layout::SnapGuides::NONE`] draws as [`Self::prepare`]. The
    /// guides are chrome: they are not part of the chart, and exports never
    /// draw them (they prepare without guides).
    pub fn prepare_with_guides(
        &mut self,
        size: (u32, u32),
        scale: f32,
        guides: crate::layout::SnapGuides,
    ) -> Result<Arc<RadialFrame>> {
        let (chart, cache) = self.begin_prepare()?;
        Ok(cache.prepare_with_guides(chart, size, scale, guides)?)
    }

    /// [`Self::prepare_with_guides`] for the part `visible` of the chart
    /// (#615): `visible` is a rectangle in the chart's physical pixels
    /// (logical `size` times `scale`, rounded), such as the part of a
    /// widget's rectangle that the host's clip leaves. The frame is laid
    /// out for the whole chart: [`RadialFrame::size`] is the chart's size,
    /// it is drawn into an area of that size as any frame is
    /// ([`RadialFrame::draw_to`]), and its picks, hit map and decorations
    /// answer for the whole chart. Its label raster covers only `visible`
    /// ([`RadialFrame::window`]), and a draw paints only that part, so only
    /// `visible` has to fit the device's texture limit, not the chart.
    ///
    /// The window's pixels are the same pixels [`Self::prepare_with_guides`]
    /// draws there, byte for byte at a scale of 1 or 2 (at other scales the
    /// glyphs may differ by rounding). Each new window rasters the labels
    /// again: a host that scrolls keeps a window larger than what it shows
    /// and prepares a new one when the shown part leaves it. A `visible`
    /// that is empty or reaches past the chart is refused with
    /// [`crate::RuleKind::RadialVisibleWindow`]; one past the texture
    /// limit with [`RadialError::TextureLimit`]. Exports draw the whole
    /// chart and still need it to fit.
    ///
    /// # See also
    ///
    /// [`Self::prepare_frame_annotations`], the annotation layer for the
    /// same window.
    pub fn prepare_visible(
        &mut self,
        size: (u32, u32),
        scale: f32,
        visible: crate::layout::Rect,
        guides: crate::layout::SnapGuides,
    ) -> Result<Arc<RadialFrame>> {
        let (chart, cache) = self.begin_prepare()?;
        Ok(cache.prepare_visible(chart, size, scale, visible, guides)?)
    }

    /// The annotation layer of the chart over `frame`, a frame this chart
    /// prepared, covering the frame's window ([`RadialFrame::window`],
    /// #615), with `guides` drawn with the selected annotation's selection
    /// box as [`Self::prepare_annotations_with_guides`] draws them. Draw it
    /// after the frame, into the same area. For a frame of the whole chart
    /// it is the layer [`Self::prepare_annotations_with_guides`] returns.
    pub fn prepare_frame_annotations(
        &mut self,
        frame: &RadialFrame,
        guides: crate::layout::SnapGuides,
    ) -> Result<Arc<crate::annotation::BoundedAnnotationFrame>> {
        let (chart, cache) = self.begin_prepare()?;
        Ok(cache.prepare_frame_annotations(frame, chart, guides)?)
    }

    /// The annotation layer of the chart for the frame [`Self::prepare`]
    /// returns for the same arguments: its texture and its hit map, cached
    /// like the frame. Draw it over the frame (the frame, then
    /// `draw_overlay`). The radial chart has no value axes, so it draws no
    /// span: every item is drawn above the slices.
    pub fn prepare_annotations(
        &mut self,
        size: (u32, u32),
        scale: f32,
    ) -> Result<Arc<crate::annotation::BoundedAnnotationFrame>> {
        let (chart, cache) = self.begin_prepare()?;
        Ok(cache.prepare_annotations(chart, size, scale)?)
    }

    /// [`Self::prepare_annotations`] with `guides`, the snap guides of the
    /// annotation drag in progress (a host's
    /// [`crate::layout::DragSnap::guides`], #440), drawn with the selected
    /// annotation's selection box; nothing without a selected annotation.
    /// Exports never draw them: they prepare without guides.
    pub fn prepare_annotations_with_guides(
        &mut self,
        size: (u32, u32),
        scale: f32,
        guides: crate::layout::SnapGuides,
    ) -> Result<Arc<crate::annotation::BoundedAnnotationFrame>> {
        let (chart, cache) = self.begin_prepare()?;
        Ok(cache.prepare_annotations_with_guides(chart, size, scale, guides)?)
    }

    /// Drop the chart's cached frame and annotation layer. Frames the host
    /// holds stay valid; the dropped resources retire at the renderer's
    /// next boundary.
    pub fn clear_cache(&mut self) -> Result<()> {
        self.state()?.1.clear_cache();
        Ok(())
    }

    /// Render the chart at logical `size` and `options.scale`, over
    /// `options.clear`, and read it back as straight-alpha RGBA8 (#160).
    /// Available on native and WASM; includes the document's current
    /// hover/selection. A radial chart has one panel, so `options.scope`
    /// does not change the image. [`Self::export_png`] encodes it. The
    /// export's own boundary retires nothing while a frame is open on the
    /// bundle (#512).
    pub async fn export_rgba(
        &mut self,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> Result<RasterImage> {
        let (chart, cache) = self.state()?;
        Ok(cache.export_rgba(chart, size, options).await?)
    }

    /// [`Self::export_rgba`] over `background` instead of the chart's own
    /// (#313): transparent, or another colour. The override is the
    /// export's alone: the document is read, never edited, and the frame
    /// [`Self::prepare`] returns keeps drawing the chart's background (the
    /// export binds its own copy of the frame's globals).
    pub async fn export_rgba_with_background(
        &mut self,
        size: (u32, u32),
        options: crate::ExportOptions,
        background: RadialExportBackground,
    ) -> Result<RasterImage> {
        let (chart, cache) = self.state()?;
        Ok(cache
            .export_rgba_with_background(chart, size, options, background)
            .await?)
    }

    /// [`Self::export_rgba_with_background`] in two halves (#722): draw and
    /// submit the export now, and return a ticket that reads it back
    /// without borrowing the renderer. A radial chart waits for no
    /// background compile, so this never returns [`crate::ExportStep::NotReady`].
    pub fn begin_export_rgba(
        &mut self,
        size: (u32, u32),
        options: crate::ExportOptions,
        background: RadialExportBackground,
    ) -> Result<crate::ExportStep> {
        let (chart, cache) = self.state()?;
        let ticket = cache.begin_export_rgba(chart, size, options, background)?;
        Ok(crate::ExportStep::Submitted(ticket))
    }

    /// [`Self::export_svg`] in steps (#722): the slices are drawn and
    /// submitted now as the one image; resolve the ticket and hand the
    /// image to [`Self::continue_vector_export`], which writes the rest.
    pub fn begin_export_svg(
        &mut self,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> Result<crate::VectorExportStep> {
        self.begin_vector_export(size, options, false)
    }

    /// [`Self::begin_export_svg`] for [`Self::export_pdf`]'s document.
    pub fn begin_export_pdf(
        &mut self,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> Result<crate::VectorExportStep> {
        self.begin_vector_export(size, options, true)
    }

    /// Write the image of a stepped vector export of this chart and the
    /// rest of its document (#722).
    pub fn continue_vector_export(
        &mut self,
        export: crate::VectorExport,
        image: RasterImage,
    ) -> Result<crate::VectorExportStep> {
        let crate::renderer::VectorJob::Radial(job) = export.0 else {
            return Err(FiggyError::StaleStateToken {
                reason: "a chart's vector export continues on the renderer".into(),
            });
        };
        let (_, cache) = self.state()?;
        Ok(crate::VectorExportStep::Done(
            cache.finish_vector(*job, image)?,
        ))
    }

    fn begin_vector_export(
        &mut self,
        size: (u32, u32),
        options: crate::ExportOptions,
        pdf: bool,
    ) -> Result<crate::VectorExportStep> {
        let (chart, cache) = self.state()?;
        Ok(match cache.begin_vector(chart, size, options, pdf)? {
            Ok((job, ticket)) => crate::VectorExportStep::Image(
                crate::VectorExport(crate::renderer::VectorJob::Radial(Box::new(job))),
                ticket,
            ),
            // The slices as marks (#792): nothing to wait for.
            Err(document) => crate::VectorExportStep::Done(document),
        })
    }

    /// [`Self::export_rgba`], polling the device on this thread until the
    /// readback completes.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn export_rgba_blocking(
        &mut self,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> Result<RasterImage> {
        let (chart, cache) = self.state()?;
        Ok(cache.export_rgba_blocking(chart, size, options)?)
    }

    /// [`Self::export_rgba_with_background`], polling the device on this
    /// thread until the readback completes.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn export_rgba_with_background_blocking(
        &mut self,
        size: (u32, u32),
        options: crate::ExportOptions,
        background: RadialExportBackground,
    ) -> Result<RasterImage> {
        let (chart, cache) = self.state()?;
        Ok(cache.export_rgba_with_background_blocking(chart, size, options, background)?)
    }

    /// [`Self::export_rgba`], encoded as PNG bytes in memory.
    pub async fn export_png(
        &mut self,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> Result<Vec<u8>> {
        let (chart, cache) = self.state()?;
        Ok(cache.export_png(chart, size, options).await?)
    }

    /// [`Self::export_rgba_with_background`], encoded as PNG bytes in
    /// memory.
    pub async fn export_png_with_background(
        &mut self,
        size: (u32, u32),
        options: crate::ExportOptions,
        background: RadialExportBackground,
    ) -> Result<Vec<u8>> {
        let (chart, cache) = self.state()?;
        Ok(cache
            .export_png_with_background(chart, size, options, background)
            .await?)
    }

    /// [`Self::export_png`], polling the device on this thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn export_png_blocking(
        &mut self,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> Result<Vec<u8>> {
        let (chart, cache) = self.state()?;
        Ok(cache.export_png_blocking(chart, size, options)?)
    }

    /// The chart at logical `size` as an SVG document: the slices as one
    /// image at `options.scale`, the title, labels, leader lines and
    /// annotations as text and paths. With [`crate::VectorData::Marks`]
    /// flat slices are written as paths, and slices that are not flat (a
    /// lit material, a tilt, depth, a shadow or rounded corners) fail with
    /// [`FiggyError::VectorDataUnsupported`] (#792).
    pub async fn export_svg(
        &mut self,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> Result<String> {
        let (chart, cache) = self.state()?;
        Ok(cache.export_svg(chart, size, options).await?)
    }

    /// The chart at logical `size` as a one-page PDF, laid out as
    /// [`Self::export_svg`].
    pub async fn export_pdf(
        &mut self,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> Result<Vec<u8>> {
        let (chart, cache) = self.state()?;
        Ok(cache.export_pdf(chart, size, options).await?)
    }

    /// [`Self::export_svg`], polling the device on this thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn export_svg_blocking(
        &mut self,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> Result<String> {
        let (chart, cache) = self.state()?;
        Ok(cache.export_svg_blocking(chart, size, options)?)
    }

    /// [`Self::export_pdf`], polling the device on this thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn export_pdf_blocking(
        &mut self,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> Result<Vec<u8>> {
        let (chart, cache) = self.state()?;
        Ok(cache.export_pdf_blocking(chart, size, options)?)
    }
}

//! The radial chart handle (#512): a radial chart is registered by
//! [`Renderer::register_radial_chart`] and reached only through its
//! [`RadialChartId`]. The Cartesian chart calls take a [`ChartId`] and the
//! radial calls a [`RadialChartId`], so neither can be given the other's id:
//! the types keep them apart.
//!
//! The radial chart is DataLess: the host keeps its document
//! ([`RadialChart`]) and lends it to every call that reads it, as before.
//! What the renderer keeps per chart is its caches (the frame, the label
//! raster and the annotation layer), so several radial charts on one
//! renderer each keep their own. The radial pipelines are the renderer's,
//! created with its first radial chart and again when its target format
//! changes.

use super::*;
use crate::radial::{
    RadialChart, RadialExportBackground, RadialFrame, RadialPipelines, RadialState,
};

/// A registered radial chart (#512). Issued by
/// [`Renderer::register_radial_chart`]; the Cartesian chart calls, which
/// take a [`ChartId`], cannot be given one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RadialChartId(pub(crate) ChartId);

/// The calls of one radial chart (#512), from [`Renderer::radial_chart`]:
/// prepare, export and the cache. Each takes the chart's document, which the
/// host keeps. The frames it returns pick, hit-test and drag decorations on
/// their own ([`RadialFrame`]).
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
/// [`Renderer::radial_chart_ref`].
#[derive(Clone, Copy)]
pub struct RadialChartRef<'r> {
    id: ChartId,
    state: &'r RadialState,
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

impl Renderer {
    /// Registers a radial chart (#512) and returns its id. Nothing is drawn
    /// until [`RadialChartMut::prepare`]. The first radial chart creates the
    /// renderer's radial pipelines, synchronously; in the browser use
    /// [`Self::register_radial_chart_async`], which compiles them through
    /// WebGPU's asynchronous compiler first.
    ///
    /// A radial chart draws into RGBA8 or BGRA8 targets, linear or sRGB: on
    /// another target format this is
    /// `FiggyError::Radial(RadialError::Invalid(RuleKind::RadialTargetFormat))`.
    pub fn register_radial_chart(&mut self) -> Result<RadialChartId> {
        let result = self.register_radial_chart_unreported();
        self.reported(result)
    }

    /// [`Self::register_radial_chart`], creating the radial pipelines
    /// through the browser's asynchronous compile path (#512), as the
    /// renderer's other browser pipelines are. On native it is
    /// [`Self::register_radial_chart`].
    pub async fn register_radial_chart_async(&mut self) -> Result<RadialChartId> {
        #[cfg(target_arch = "wasm32")]
        if self.radial_pipelines_stale() {
            self.health.check()?;
            RadialPipelines::compile_async(&self.device, self.surface_format).await?;
        }
        self.register_radial_chart()
    }

    fn register_radial_chart_unreported(&mut self) -> Result<RadialChartId> {
        // A lost device refuses here (#469), as every later call would.
        self.health.check()?;
        self.ensure_radial_pipelines()?;
        let id_value = self
            .next_chart_id
            .checked_add(1)
            .ok_or(FiggyError::CounterExhausted {
                counter: "chart id",
            })?;
        let pipelines = self.radial_pipelines.as_ref().ok_or(FiggyError::internal(
            "the radial pipelines were just created",
        ))?;
        let state = RadialState::new(self.renderer_device(), pipelines);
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
        self.radial_charts.insert(id, state);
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
        let state = self
            .radial_charts
            .get(&id.0)
            .ok_or(FiggyError::UnknownChart { id: id.0 })?;
        Ok(RadialChartRef { id: id.0, state })
    }

    /// The registered radial charts' ids, in no particular order.
    pub fn radial_chart_ids(&self) -> impl Iterator<Item = RadialChartId> + '_ {
        self.radial_charts.keys().copied().map(RadialChartId)
    }

    /// Whether the radial pipelines are missing or built for another target
    /// format than the renderer's.
    fn radial_pipelines_stale(&self) -> bool {
        self.radial_pipelines
            .as_ref()
            .is_none_or(|pipelines| pipelines.format != self.surface_format)
    }

    /// Create the radial pipelines for the renderer's target format when
    /// they are missing or stale (#512): with the first radial chart, and
    /// again after [`Self::ensure_target_format`] changed the format.
    fn ensure_radial_pipelines(&mut self) -> Result<()> {
        if self.radial_pipelines_stale() {
            let pipelines = RadialPipelines::create(
                &self.device,
                self.pipeline_cache.as_ref(),
                self.surface_format,
            )?;
            self.radial_pipelines = Some(pipelines);
        }
        Ok(())
    }
}

impl<'r> RadialChartRef<'r> {
    /// The chart's handle.
    pub fn id(&self) -> RadialChartId {
        RadialChartId(self.id)
    }

    /// The frame the chart's last [`RadialChartMut::prepare`] cached, if
    /// any: the one a prepare with the same arguments returns again.
    pub fn cached_frame(&self) -> Option<Arc<RadialFrame>> {
        self.state.cached_frame()
    }
}

impl RadialChartMut<'_> {
    /// The chart's handle.
    pub fn id(&self) -> RadialChartId {
        RadialChartId(self.id)
    }

    /// The chart's caches, on the renderer's current radial pipelines.
    fn state(&mut self) -> Result<&mut RadialState> {
        self.renderer.health.check()?;
        self.renderer.ensure_radial_pipelines()?;
        let renderer = &mut *self.renderer;
        let pipelines = renderer
            .radial_pipelines
            .as_ref()
            .ok_or(FiggyError::internal(
                "the radial pipelines were just ensured",
            ))?;
        let state = renderer
            .radial_charts
            .get_mut(&self.id)
            .ok_or(FiggyError::UnknownChart { id: self.id })?;
        state.use_pipelines(pipelines);
        Ok(state)
    }

    /// The frame step every prepare takes first (#494, #512): outside a
    /// frame open on the bundle it retires what earlier frames left.
    fn begin_prepare(&mut self) -> Result<&mut RadialState> {
        self.renderer.frame_prepare();
        self.state()
    }

    /// Remove the chart. Its caches retire at the renderer's next boundary;
    /// frames the host still holds stay valid.
    pub fn remove(self) -> Result<()> {
        self.renderer.radial_charts.remove(&self.id);
        Ok(())
    }

    /// `size` is logical pixels. `scale` (at least 0.5) increases actual
    /// geometry AND glyph resolution without changing the layout. Invalid
    /// edits do not evict the last valid snapshot. All chart/model fields
    /// participate in reuse. Each logical dimension must be at least 160;
    /// physical output must fit the device texture limit. Model edits need
    /// no manual cache invalidation.
    ///
    /// The frame owns an immutable GPU snapshot: draw it with
    /// [`RadialFrame::draw`] into a single-sample target of the renderer's
    /// format. Like every `prepare*`, outside a frame guard
    /// ([`Renderer::begin_frame`]) it first retires what earlier frames
    /// left; inside one it retires nothing.
    pub fn prepare(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        scale: f32,
    ) -> Result<Arc<RadialFrame>> {
        let result = self.begin_prepare()?.prepare(chart, size, scale);
        Ok(result?)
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
        chart: &RadialChart,
        size: (u32, u32),
        scale: f32,
        guides: crate::layout::SnapGuides,
    ) -> Result<Arc<RadialFrame>> {
        let result = self
            .begin_prepare()?
            .prepare_with_guides(chart, size, scale, guides);
        Ok(result?)
    }

    /// The annotation layer of `chart` for the frame [`Self::prepare`]
    /// returns for the same arguments: its texture and its hit map, cached
    /// like the frame. Draw it over the frame (the frame, then
    /// `draw_overlay`). The radial chart has no value axes, so it draws no
    /// span: every item is drawn above the slices.
    pub fn prepare_annotations(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        scale: f32,
    ) -> Result<Arc<crate::annotation::BoundedAnnotationFrame>> {
        let result = self
            .begin_prepare()?
            .prepare_annotations(chart, size, scale);
        Ok(result?)
    }

    /// [`Self::prepare_annotations`] with `guides`, the snap guides of the
    /// annotation drag in progress (a host's
    /// [`crate::layout::DragSnap::guides`], #440), drawn with the selected
    /// annotation's selection box; nothing without a selected annotation.
    /// Exports never draw them: they prepare without guides.
    pub fn prepare_annotations_with_guides(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        scale: f32,
        guides: crate::layout::SnapGuides,
    ) -> Result<Arc<crate::annotation::BoundedAnnotationFrame>> {
        let result = self
            .begin_prepare()?
            .prepare_annotations_with_guides(chart, size, scale, guides);
        Ok(result?)
    }

    /// Drop the chart's cached frame and annotation layer. Frames the host
    /// holds stay valid; the dropped resources retire at the renderer's
    /// next boundary.
    pub fn clear_cache(&mut self) -> Result<()> {
        self.state()?.clear_cache();
        Ok(())
    }

    /// Render `chart` at logical `size` and `options.scale`, over
    /// `options.clear`, and read it back as straight-alpha RGBA8 (#160).
    /// Available on native and WASM; includes the model's current
    /// hover/selection. A radial chart has one panel, so `options.scope`
    /// does not change the image. [`Self::export_png`] encodes it. The
    /// export's own boundary retires nothing while a frame is open on the
    /// bundle (#512).
    pub async fn export_rgba(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> Result<RasterImage> {
        Ok(self.state()?.export_rgba(chart, size, options).await?)
    }

    /// [`Self::export_rgba`] over `background` instead of the chart's own
    /// (#313): transparent, or another colour. The override is the
    /// export's alone: the chart is read, never edited, and the frame
    /// [`Self::prepare`] returns for it keeps drawing the chart's
    /// background (the export binds its own copy of the frame's globals).
    pub async fn export_rgba_with_background(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
        background: RadialExportBackground,
    ) -> Result<RasterImage> {
        Ok(self
            .state()?
            .export_rgba_with_background(chart, size, options, background)
            .await?)
    }

    /// [`Self::export_rgba`], polling the device on this thread until the
    /// readback completes.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn export_rgba_blocking(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> Result<RasterImage> {
        Ok(self.state()?.export_rgba_blocking(chart, size, options)?)
    }

    /// [`Self::export_rgba_with_background`], polling the device on this
    /// thread until the readback completes.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn export_rgba_with_background_blocking(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
        background: RadialExportBackground,
    ) -> Result<RasterImage> {
        Ok(self
            .state()?
            .export_rgba_with_background_blocking(chart, size, options, background)?)
    }

    /// [`Self::export_rgba`], encoded as PNG bytes in memory.
    pub async fn export_png(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> Result<Vec<u8>> {
        Ok(self.state()?.export_png(chart, size, options).await?)
    }

    /// [`Self::export_rgba_with_background`], encoded as PNG bytes in
    /// memory.
    pub async fn export_png_with_background(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
        background: RadialExportBackground,
    ) -> Result<Vec<u8>> {
        Ok(self
            .state()?
            .export_png_with_background(chart, size, options, background)
            .await?)
    }

    /// [`Self::export_png`], polling the device on this thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn export_png_blocking(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> Result<Vec<u8>> {
        Ok(self.state()?.export_png_blocking(chart, size, options)?)
    }

    /// `chart` at logical `size` as an SVG document: the slices as one image
    /// at `options.scale`, the title, labels, leader lines and annotations
    /// as text and paths.
    pub async fn export_svg(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> Result<String> {
        Ok(self.state()?.export_svg(chart, size, options).await?)
    }

    /// `chart` at logical `size` as a one-page PDF, laid out as
    /// [`Self::export_svg`].
    pub async fn export_pdf(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> Result<Vec<u8>> {
        Ok(self.state()?.export_pdf(chart, size, options).await?)
    }

    /// [`Self::export_svg`], polling the device on this thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn export_svg_blocking(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> Result<String> {
        Ok(self.state()?.export_svg_blocking(chart, size, options)?)
    }

    /// [`Self::export_pdf`], polling the device on this thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn export_pdf_blocking(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> Result<Vec<u8>> {
        Ok(self.state()?.export_pdf_blocking(chart, size, options)?)
    }

    /// `chart` at `size` exported as `format`, in memory: the radial
    /// counterpart of [`Renderer::export_bytes`].
    pub async fn export_bytes(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
        format: crate::ExportFormat,
    ) -> Result<Vec<u8>> {
        match format {
            crate::ExportFormat::Png => self.export_png(chart, size, options).await,
            crate::ExportFormat::Svg => self
                .export_svg(chart, size, options)
                .await
                .map(String::into_bytes),
            crate::ExportFormat::Pdf => self.export_pdf(chart, size, options).await,
        }
    }

    /// [`Self::export_bytes`], polling the device on this thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn export_bytes_blocking(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
        format: crate::ExportFormat,
    ) -> Result<Vec<u8>> {
        match format {
            crate::ExportFormat::Png => self.export_png_blocking(chart, size, options),
            crate::ExportFormat::Svg => self
                .export_svg_blocking(chart, size, options)
                .map(String::into_bytes),
            crate::ExportFormat::Pdf => self.export_pdf_blocking(chart, size, options),
        }
    }

    /// Export `chart` and write it to `path`, in the format its extension
    /// names.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn save_blocking(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
        path: impl AsRef<std::path::Path>,
    ) -> Result<()> {
        let path = path.as_ref();
        let format = crate::helpers::save::format_of(path)?;
        self.save_as_blocking(chart, size, options, path, format)
    }

    /// Export `chart` as `format` and write it to `path`, whatever its
    /// extension: the radial counterpart of [`Renderer::save_as_blocking`].
    #[cfg(not(target_arch = "wasm32"))]
    pub fn save_as_blocking(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
        path: impl AsRef<std::path::Path>,
        format: crate::ExportFormat,
    ) -> Result<()> {
        let bytes = self.export_bytes_blocking(chart, size, options, format)?;
        crate::helpers::save::write(path.as_ref(), &bytes)
    }
}

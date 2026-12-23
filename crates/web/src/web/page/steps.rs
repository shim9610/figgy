//! The page's long calls in steps (#722). wasm-bindgen keeps `&mut self`
//! borrowed across an `await`, so an awaited page call would hold every
//! chart on the page until it settles. Each long call is therefore begun by
//! a sync page call that submits the GPU work and returns a step object;
//! the step is awaited on its own, without the page, and handed back to the
//! page for the next step. The JS `FiggyPage` (`figgy-chart.js`) runs the
//! steps behind its awaitable `exportPng`, `exportSvg`, `exportPdf` and
//! `releaseUnusedGpuMemory`.

use super::*;

/// What an export writes.
#[derive(Clone, Copy)]
pub(crate) enum ExportFormat {
    Png,
    Svg,
    Pdf,
}

impl ExportFormat {
    fn parse(format: &str) -> Result<Self, JsValue> {
        match format {
            "png" => Ok(Self::Png),
            "svg" => Ok(Self::Svg),
            "pdf" => Ok(Self::Pdf),
            _ => Err(web_error(
                "invalid_argument",
                format!("unknown export format '{format}': expected png, svg or pdf"),
            )),
        }
    }
}

/// Where an export stands between its steps.
pub(crate) enum ExportState {
    /// Its pipelines are still compiling: await, then begin again.
    NotReady(renderer::ExportReadiness),
    /// A raster export, submitted: await reads the image back.
    Raster(renderer::ExportTicket),
    /// A vector export with one data image submitted: await reads it back.
    Vector(renderer::VectorExport, renderer::ExportTicket),
    /// A vector export with its last image read back: the page writes it
    /// and takes the next step.
    VectorImage(renderer::VectorExport, renderer::RasterImage),
    /// A raster export's image.
    Image(renderer::RasterImage),
    /// A vector export's document.
    Done(renderer::VectorDocument),
    /// Taken, cancelled, or not ready and awaited: nothing left.
    Spent,
}

impl ExportState {
    /// Begin `format`'s export of `source` on `renderer`.
    pub(crate) fn begin(
        renderer: &mut WindowedRenderer<'static>,
        format: ExportFormat,
        source: renderer::ExportSource<'_>,
        options: renderer::ExportOptions,
    ) -> Result<Self, JsValue> {
        match format {
            ExportFormat::Png => renderer
                .begin_export_rgba(source, options)
                .map(Self::from_raster),
            ExportFormat::Svg => renderer
                .begin_export_svg(source, options)
                .map(Self::from_vector),
            ExportFormat::Pdf => renderer
                .begin_export_pdf(source, options)
                .map(Self::from_vector),
        }
        .map_err(js_err)
    }

    fn from_raster(step: renderer::ExportStep) -> Self {
        match step {
            renderer::ExportStep::NotReady(readiness) => Self::NotReady(readiness),
            renderer::ExportStep::Submitted(ticket) => Self::Raster(ticket),
        }
    }

    fn from_vector(step: renderer::VectorExportStep) -> Self {
        match step {
            renderer::VectorExportStep::NotReady(readiness) => Self::NotReady(readiness),
            renderer::VectorExportStep::Image(export, ticket) => Self::Vector(export, ticket),
            renderer::VectorExportStep::Done(document) => Self::Done(document),
        }
    }
}

/// One export between its steps (#722). It holds no borrow of the page:
/// the page draws, edits and exports other charts while it is awaited.
///
/// `next()` names what to do with it: `"wait"` (await `wait()`),
/// `"begin_again"` (the export's pipelines were compiling and are done:
/// begin the export again), `"continue"` (hand it to
/// `page._continueExport`), `"png"` (`takePng()`), `"document"`
/// (`takeDocument()`) or `"spent"`. A vector export that is abandoned
/// between steps is handed to `page._cancelExport`, which releases what
/// it holds in the renderer.
#[wasm_bindgen]
pub struct FiggyExportStep {
    state: ExportState,
    /// The step's GPU work has been awaited (a not-ready step awaited is
    /// begun again).
    waited: bool,
}

impl FiggyExportStep {
    pub(crate) fn new(state: ExportState) -> Self {
        Self {
            state,
            waited: false,
        }
    }
}

#[wasm_bindgen]
impl FiggyExportStep {
    /// What to do with this step next (see the type).
    pub fn next(&self) -> String {
        match &self.state {
            ExportState::NotReady(_) | ExportState::Raster(_) | ExportState::Vector(..) => "wait",
            ExportState::VectorImage(..) => "continue",
            ExportState::Image(_) => "png",
            ExportState::Done(_) => "document",
            ExportState::Spent if self.waited => "begin_again",
            ExportState::Spent => "spent",
        }
        .into()
    }

    /// Await the step's GPU work: the compiles a not-ready export waits for,
    /// or the readback of the image it submitted. Borrows only this step.
    pub async fn wait(&mut self) -> Result<(), JsValue> {
        self.state = match std::mem::replace(&mut self.state, ExportState::Spent) {
            ExportState::NotReady(readiness) => {
                readiness.ready().await;
                self.waited = true;
                ExportState::Spent
            }
            ExportState::Raster(ticket) => {
                ExportState::Image(ticket.resolve().await.map_err(js_err)?)
            }
            ExportState::Vector(export, ticket) => {
                ExportState::VectorImage(export, ticket.resolve().await.map_err(js_err)?)
            }
            other => other,
        };
        Ok(())
    }

    /// The raster export's image as PNG bytes. Takes the image: a second
    /// call throws.
    #[wasm_bindgen(js_name = takePng)]
    pub fn take_png(&mut self) -> Result<js_sys::Uint8Array, JsValue> {
        match std::mem::replace(&mut self.state, ExportState::Spent) {
            ExportState::Image(image) => {
                let bytes = renderer::encode_png(&image).map_err(js_err)?;
                Ok(js_sys::Uint8Array::from(bytes.as_slice()))
            }
            other => {
                self.state = other;
                Err(step_error("takePng needs a resolved raster export"))
            }
        }
    }

    /// The vector export's document: SVG text, or PDF bytes as a
    /// `Uint8Array`. Takes the document: a second call throws.
    #[wasm_bindgen(js_name = takeDocument, unchecked_return_type = "string | Uint8Array")]
    pub fn take_document(&mut self) -> Result<JsValue, JsValue> {
        match std::mem::replace(&mut self.state, ExportState::Spent) {
            ExportState::Done(renderer::VectorDocument::Svg(text)) => Ok(JsValue::from(text)),
            ExportState::Done(renderer::VectorDocument::Pdf(bytes)) => {
                Ok(js_sys::Uint8Array::from(bytes.as_slice()).into())
            }
            other => {
                self.state = other;
                Err(step_error("takeDocument needs a finished vector export"))
            }
        }
    }
}

fn step_error(message: &str) -> JsValue {
    web_error("invalid_step", message)
}

/// A release of unused pool memory between its steps (#722): `wait()`,
/// then `page._continueReleaseUnusedGpuMemory(step)`, until it reports
/// `done()`.
#[wasm_bindgen]
pub struct FiggyPoolRelease {
    step: Option<renderer::PoolRelease>,
}

#[wasm_bindgen]
impl FiggyPoolRelease {
    /// Await the GPU work queued before this step. Borrows only this step.
    pub async fn wait(&mut self) {
        if let Some(step) = self.step.as_mut() {
            step.wait().await;
        }
    }

    /// Whether the release is complete.
    pub fn done(&self) -> bool {
        self.step.is_none()
    }
}

#[wasm_bindgen]
impl FiggyPage {
    /// Begin chart `chart`'s export as `format` (`"png"`, `"svg"` or
    /// `"pdf"`) at `scale ×` resolution (#722): the step the JS
    /// `FiggyPage.exportPng` / `exportSvg` / `exportPdf` run. Refused for a
    /// monotonic chart with sources to lend: use
    /// `_beginExportMonotonic`.
    #[wasm_bindgen(js_name = _beginExport)]
    pub fn begin_export(
        &mut self,
        chart: &str,
        format: &str,
        scale: f32,
    ) -> Result<FiggyExportStep, JsValue> {
        let format = ExportFormat::parse(format)?;
        let state = self.chart(chart)?.begin_export(format, scale)?;
        Ok(FiggyExportStep::new(state))
    }

    /// [`Self::begin_export`] with the sources of the chart's monotonic
    /// groups (#271), lent to this call only: `sources` as
    /// `exportPngMonotonic` takes them.
    #[cfg(feature = "monotonic")]
    #[wasm_bindgen(js_name = _beginExportMonotonic)]
    pub fn begin_export_monotonic(
        &mut self,
        chart: &str,
        format: &str,
        scale: f32,
        #[wasm_bindgen(unchecked_param_type = "FiggyMonotonicSource[]")] sources: js_sys::Array,
    ) -> Result<FiggyExportStep, JsValue> {
        let format = ExportFormat::parse(format)?;
        let state = self
            .chart(chart)?
            .begin_export_monotonic(format, scale, &sources)?;
        Ok(FiggyExportStep::new(state))
    }

    /// Write the image a vector export's last step read back and take the
    /// next step. An upload or a pool relocation since the export began
    /// fails with `stale`; begin the export again.
    #[wasm_bindgen(js_name = _continueExport)]
    pub fn continue_export(&mut self, step: &mut FiggyExportStep) -> Result<(), JsValue> {
        match std::mem::replace(&mut step.state, ExportState::Spent) {
            ExportState::VectorImage(export, image) => {
                let next = self
                    .renderer
                    .continue_vector_export(export, image)
                    .map_err(js_err)?;
                step.state = ExportState::from_vector(next);
                Ok(())
            }
            other => {
                step.state = other;
                Err(step_error(
                    "_continueExport needs a vector export with its image read back",
                ))
            }
        }
    }

    /// Abandon an export between its steps, releasing what a vector export
    /// holds in the renderer (a monotonic chart's transient envelopes).
    #[wasm_bindgen(js_name = _cancelExport)]
    pub fn cancel_export(&mut self, step: &mut FiggyExportStep) {
        match std::mem::replace(&mut step.state, ExportState::Spent) {
            ExportState::Vector(export, _) | ExportState::VectorImage(export, _) => {
                self.renderer.cancel_vector_export(export);
            }
            _ => {}
        }
    }

    /// Begin releasing unused pool memory (#722): compact the live resident
    /// columns and drop the unused pool slab, the startup slab staying as
    /// the minimum reusable pool. Refused while a chart on the page has an
    /// active stream. The JS `FiggyPage.releaseUnusedGpuMemory` runs the
    /// steps and resolves to `gpuMemoryStatus`.
    #[wasm_bindgen(js_name = _beginReleaseUnusedGpuMemory)]
    pub fn begin_release_unused_gpu_memory(&mut self) -> Result<FiggyPoolRelease, JsValue> {
        for chart in &self.charts {
            let status = self
                .renderer
                .stream_status(chart.state.chart_id)
                .map_err(js_err)?;
            if matches!(
                status.status,
                renderer::StreamingState::Active
                    | renderer::StreamingState::AllSubmitted
                    | renderer::StreamingState::Cancelling
            ) {
                return Err(web_error(
                    "stream_active",
                    "finish or cancel the active stream before GPU pool cleanup",
                ));
            }
        }
        let step = self
            .renderer
            .begin_release_unused_pool_memory(POOL_CAPACITY)
            .map_err(column_registration_error)?;
        Ok(FiggyPoolRelease { step: Some(step) })
    }

    /// Take the next step of a release once its `wait()` is done. Returns
    /// `gpuMemoryStatus` once the release is complete, `undefined` before.
    #[wasm_bindgen(
        js_name = _continueReleaseUnusedGpuMemory,
        unchecked_return_type = "FiggyGpuMemoryStatus | undefined"
    )]
    pub fn continue_release_unused_gpu_memory(
        &mut self,
        step: &mut FiggyPoolRelease,
    ) -> Result<JsValue, JsValue> {
        let Some(current) = step.step.take() else {
            return Err(step_error("the pool release is complete"));
        };
        step.step = self
            .renderer
            .continue_release_unused_pool_memory(current)
            .map_err(column_registration_error)?;
        if step.step.is_some() {
            return Ok(JsValue::UNDEFINED);
        }
        self.renderer.web_gpu_memory_status()
    }
}

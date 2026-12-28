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
    /// A vector export with one chunk of data marks submitted (#752):
    /// await reads it back.
    Marks(renderer::VectorExport, renderer::VectorMarksTicket),
    /// A vector export with its last chunk of marks read back: the page
    /// writes it and takes the next step.
    VectorMarks(renderer::VectorExport, renderer::VectorMarks),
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

    pub(super) fn from_raster(step: renderer::ExportStep) -> Self {
        match step {
            renderer::ExportStep::NotReady(readiness) => Self::NotReady(readiness),
            renderer::ExportStep::Submitted(ticket) => Self::Raster(ticket),
        }
    }

    pub(super) fn from_vector(step: renderer::VectorExportStep) -> Self {
        match step {
            renderer::VectorExportStep::NotReady(readiness) => Self::NotReady(readiness),
            renderer::VectorExportStep::Image(export, ticket) => Self::Vector(export, ticket),
            renderer::VectorExportStep::Marks(export, ticket) => Self::Marks(export, ticket),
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
    /// The radial chart a radial export draws: its vector export
    /// continues on that chart.
    #[cfg(feature = "radial")]
    radial: Option<renderer::RadialChartId>,
}

impl FiggyExportStep {
    pub(crate) fn new(state: ExportState) -> Self {
        Self {
            state,
            waited: false,
            #[cfg(feature = "radial")]
            radial: None,
        }
    }

    /// The step of an export of radial chart `radial`.
    #[cfg(feature = "radial")]
    pub(super) fn on_radial(mut self, radial: renderer::RadialChartId) -> Self {
        self.radial = Some(radial);
        self
    }
}

#[wasm_bindgen]
impl FiggyExportStep {
    /// What to do with this step next (see the type).
    pub fn next(&self) -> String {
        match &self.state {
            ExportState::NotReady(_)
            | ExportState::Raster(_)
            | ExportState::Vector(..)
            | ExportState::Marks(..) => "wait",
            ExportState::VectorImage(..) | ExportState::VectorMarks(..) => "continue",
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
            ExportState::Marks(export, ticket) => {
                ExportState::VectorMarks(export, ticket.resolve().await.map_err(js_err)?)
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
        #[cfg(feature = "map")]
        if self
            .charts
            .iter()
            .any(|entry| entry.id == chart && matches!(entry.kind, PageKind::Map(_)))
        {
            return self.map(chart)?.begin_document_export(format, scale);
        }
        #[cfg(feature = "radial")]
        if self
            .charts
            .iter()
            .any(|entry| entry.id == chart && entry.state().is_none())
        {
            return self.radial(chart)?.begin_document_export(
                format,
                scale,
                renderer::VectorData::Image,
                renderer::VectorText::Outlines,
                None,
            );
        }
        let state = self.chart(chart)?.begin_export(
            format,
            scale,
            renderer::VectorData::Image,
            renderer::VectorText::Outlines,
            None,
        )?;
        Ok(FiggyExportStep::new(state))
    }

    /// Begin chart `chart`'s export as `format` (`"svg"` or `"pdf"`) at
    /// `scale ×` resolution with its data marks written as vector content
    /// (`VectorData::Marks`, #752): `_beginExportVector` with marks and
    /// outlined text.
    #[wasm_bindgen(js_name = _beginExportMarks)]
    pub fn begin_export_marks(
        &mut self,
        chart: &str,
        format: &str,
        scale: f32,
    ) -> Result<FiggyExportStep, JsValue> {
        self.begin_export_vector(
            chart,
            format,
            scale,
            true,
            "outlines",
            f64::NAN,
            f64::NAN,
            "",
        )
    }

    /// Begin chart `chart`'s export as `format` (`"svg"` or `"pdf"`) at
    /// `scale ×` resolution: the step `FiggyPage.exportSvg` and
    /// `exportPdf` run. `marks` writes the data marks as vector content
    /// (`VectorData::Marks`, #752; `{ vectorData: "marks" }`): a radial
    /// chart writes flat slices as paths (#792), and a series the marks do
    /// not cover fails with `vector_data_unsupported`, as do a radial chart
    /// whose slices are not flat, map charts and a monotonic chart with
    /// sources to lend. `text` (#793) is `"outlines"` (glyph paths),
    /// `"text"` (text naming its faces; a PDF embeds them anyway) or
    /// `"embedded"` (text with its faces embedded as subsets). The page
    /// has the size on paper (#904) `paper_width` by `paper_height` in
    /// `paper_unit` (`"pt"` or `"mm"`), its height following the chart's
    /// aspect when `paper_height` is NaN; `paper_unit` `""` keeps the
    /// logical size at 1 px = 0.75 pt. `"png"` fails with
    /// `invalid_argument`.
    #[wasm_bindgen(js_name = _beginExportVector)]
    #[allow(clippy::too_many_arguments)]
    pub fn begin_export_vector(
        &mut self,
        chart: &str,
        format: &str,
        scale: f32,
        marks: bool,
        #[wasm_bindgen(unchecked_param_type = "\"outlines\" | \"text\" | \"embedded\"")] text: &str,
        paper_width: f64,
        paper_height: f64,
        #[wasm_bindgen(unchecked_param_type = "\"\" | \"pt\" | \"mm\"")] paper_unit: &str,
    ) -> Result<FiggyExportStep, JsValue> {
        let paper = paper_size(paper_width, paper_height, paper_unit)?;
        let format = ExportFormat::parse(format)?;
        if matches!(format, ExportFormat::Png) {
            return Err(web_error(
                "invalid_argument",
                "a PNG export has no vector data or text: vectorData and text apply to SVG and PDF",
            ));
        }
        let text = match text {
            "outlines" => renderer::VectorText::Outlines,
            "text" => renderer::VectorText::Text { embed_fonts: false },
            "embedded" => renderer::VectorText::Text { embed_fonts: true },
            other => {
                return Err(web_error(
                    "invalid_argument",
                    format!("unknown text '{other}': expected outlines, text or embedded"),
                ));
            }
        };
        let vector_data = if marks {
            renderer::VectorData::Marks
        } else {
            renderer::VectorData::Image
        };
        #[cfg(feature = "radial")]
        if self
            .charts
            .iter()
            .any(|entry| entry.id == chart && matches!(entry.kind, PageKind::Radial(_)))
        {
            return self.radial(chart)?.begin_document_export(
                format,
                scale,
                vector_data,
                text,
                paper,
            );
        }
        if self
            .charts
            .iter()
            .any(|entry| entry.id == chart && entry.state().is_none())
        {
            return Err(match marks {
                true => web_error(
                    "vector_data_unsupported",
                    format!(
                        "chart '{chart}' is a map chart: its vector export writes no data marks"
                    ),
                ),
                false => web_error(
                    "unsupported_export",
                    format!("chart '{chart}' is a map chart: it exports PNG only"),
                ),
            });
        }
        let state = self
            .chart(chart)?
            .begin_export(format, scale, vector_data, text, paper)?;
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

    /// Begin preparing chart `chart`'s export at `scale ×` resolution
    /// (#795): the step the JS `FiggyPage.prepareExport` runs. The step's
    /// `next()` is `"wait"` while the browser compiles what the export
    /// waits for (await it, then begin again), and `"spent"` once the
    /// renderer keeps the export's pipelines, so the next PNG, SVG or PDF
    /// export of the chart compiles none. A map or radial chart's export
    /// draws with its own pipelines: nothing to prepare, `"spent"`.
    #[wasm_bindgen(js_name = _beginPrepareExport)]
    pub fn begin_prepare_export(
        &mut self,
        chart: &str,
        scale: f32,
    ) -> Result<FiggyExportStep, JsValue> {
        if self
            .charts
            .iter()
            .any(|entry| entry.id == chart && entry.state().is_none())
        {
            return Ok(FiggyExportStep::new(ExportState::Spent));
        }
        let state = self.chart(chart)?.begin_prepare_export(scale)?;
        Ok(FiggyExportStep::new(state))
    }

    /// Drop the export pipelines the renderer keeps between exports
    /// (#795); the next export compiles them again.
    #[wasm_bindgen(js_name = releaseExportPipelines)]
    pub fn release_export_pipelines(&mut self) {
        self.renderer.release_export_pipelines();
    }

    /// Write the image a vector export's last step read back and take the
    /// next step. An upload or a pool relocation since the export began
    /// fails with `stale`; begin the export again.
    #[wasm_bindgen(js_name = _continueExport)]
    pub fn continue_export(&mut self, step: &mut FiggyExportStep) -> Result<(), JsValue> {
        match std::mem::replace(&mut step.state, ExportState::Spent) {
            ExportState::VectorImage(export, image) => {
                #[cfg(feature = "radial")]
                if let Some(radial) = step.radial {
                    let next = self
                        .renderer
                        .radial_chart(radial)
                        .and_then(|mut chart| chart.continue_vector_export(export, image))
                        .map_err(js_err)?;
                    step.state = ExportState::from_vector(next);
                    return Ok(());
                }
                let next = self
                    .renderer
                    .continue_vector_export(export, image)
                    .map_err(js_err)?;
                step.state = ExportState::from_vector(next);
                Ok(())
            }
            ExportState::VectorMarks(export, marks) => {
                let next = self
                    .renderer
                    .continue_vector_export_marks(export, marks)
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
            ExportState::Vector(export, _)
            | ExportState::VectorImage(export, _)
            | ExportState::Marks(export, _)
            | ExportState::VectorMarks(export, _) => {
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
        for state in self.charts.iter().filter_map(PageChart::state) {
            let status = self
                .renderer
                .stream_status(state.chart_id)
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

/// A `selectionDetails` call between its reads (#722). The page works the
/// details out from the words read so far; when it needs more it submits
/// them and hands back this step: `wait()` resolves that read without the
/// page, then `page._continueSelectionDetails(step)` works them out again,
/// until `details()` holds the answer.
#[wasm_bindgen]
pub struct FiggySelectionRead {
    chart: String,
    reads: crate::web::picking::SelectionReads,
    pending: Option<(
        Vec<(renderer::ColumnHandle, usize)>,
        renderer::ColumnWordsRead,
    )>,
    details: Option<JsValue>,
}

#[wasm_bindgen]
impl FiggySelectionRead {
    /// Await the submitted read. Borrows only this step.
    pub async fn wait(&mut self) -> Result<(), JsValue> {
        if let Some((reads, read)) = self.pending.take() {
            let words = read.resolve().await.map_err(js_err)?;
            self.reads.add(&reads, &words);
        }
        Ok(())
    }

    /// Whether the details are worked out: then `details()` returns them.
    #[wasm_bindgen(js_name = isDone)]
    pub fn is_done(&self) -> bool {
        self.details.is_some()
    }

    /// The selection's details, or `null` when nothing is selected.
    #[wasm_bindgen(unchecked_return_type = "FiggySelectionDetails | null")]
    pub fn details(&self) -> JsValue {
        self.details.clone().unwrap_or(JsValue::NULL)
    }
}

impl FiggyPage {
    /// One pass of chart `chart`'s selection details over the words read so
    /// far: done, or the words it still needs submitted.
    fn selection_pass(&mut self, step: &mut FiggySelectionRead) -> Result<(), JsValue> {
        let chart = self.chart(&step.chart)?;
        let outcome = chart.selection_details(&mut step.reads);
        let missing = step.reads.take_missing();
        if missing.is_empty() {
            step.details = Some(outcome?);
            return Ok(());
        }
        let read = chart
            .renderer
            .begin_read_column_words(&missing)
            .map_err(js_err)?;
        step.pending = Some((missing, read));
        Ok(())
    }
}

#[wasm_bindgen]
impl FiggyPage {
    /// Begin chart `chart`'s selection details. JS: `selectionDetails(chart)`
    /// on the page wrapper runs the steps.
    #[wasm_bindgen(js_name = _beginSelectionDetails)]
    pub fn begin_selection_details(
        &mut self,
        chart: String,
    ) -> Result<FiggySelectionRead, JsValue> {
        let mut step = FiggySelectionRead {
            chart,
            reads: Default::default(),
            pending: None,
            details: None,
        };
        self.selection_pass(&mut step)?;
        Ok(step)
    }

    /// Work the details out again once `step.wait()` resolved.
    #[wasm_bindgen(js_name = _continueSelectionDetails)]
    pub fn continue_selection_details(
        &mut self,
        step: &mut FiggySelectionRead,
    ) -> Result<(), JsValue> {
        if step.details.is_some() || step.pending.is_some() {
            return Err(step_error("wait for the step before continuing it"));
        }
        self.selection_pass(step)
    }
}

/// An owned pipeline preparation between its compile and its install
/// (#722): a step of a prewarm, a pick or a fit awaits `run()`, which
/// borrows only the preparation; then `install` installs what it compiled.
pub(crate) struct FiggyPreparation {
    job: Option<renderer::PipelinePreparation>,
    prepared: Option<renderer::Result<renderer::PreparedPipelines>>,
    on_progress: Option<js_sys::Function>,
}

impl FiggyPreparation {
    fn new(job: renderer::PipelinePreparation, on_progress: Option<js_sys::Function>) -> Self {
        Self {
            job: Some(job),
            prepared: None,
            on_progress,
        }
    }

    /// Compile the job, reporting each stage to the step's `onProgress`.
    async fn run(&mut self) -> Result<(), JsValue> {
        let Some(job) = self.job.take() else {
            return Ok(());
        };
        let mut failed = None;
        let progress = self.on_progress.clone();
        let mut observer =
            |event| crate::web::chart::observe_init_progress(progress.as_ref(), event, &mut failed);
        let prepared = job.compile(&mut observer).await;
        if let Some(error) = failed {
            return Err(error);
        }
        self.prepared = Some(prepared);
        Ok(())
    }
}

/// Install a compiled preparation into the page's renderer.
fn install(page: &mut FiggyPage, step: &mut FiggyPreparation) -> Result<(), JsValue> {
    match step.prepared.take() {
        Some(prepared) => page
            .renderer
            .install_preparation(prepared.map_err(js_err)?)
            .map_err(js_err),
        None => Err(step_error("compile the preparation before installing it")),
    }
}

/// What a pick step waits for.
enum PickWait {
    Nothing,
    Compile(FiggyPreparation),
    Data(
        Option<renderer::GpuDataPickTicket>,
        Option<Result<renderer::DataPickResult, renderer::GpuPickError>>,
    ),
    Point(
        Option<renderer::GpuPickTicket>,
        Option<Result<renderer::PickResult, renderer::GpuPickError>>,
    ),
}

/// What a pick step does next.
#[derive(Clone, Copy)]
enum PickPhase {
    PreparePoint,
    PrepareData,
    DataTicket,
    PointTicket,
}

/// A `pickPoint` or `pickData` between its steps (#722): the preparation
/// it compiles and the ticket it resolves, each awaited by `wait()`
/// without the page; `page._continuePick(step)` takes the next step until
/// `isDone()`. A streamed chart answers through `page._pickStream`, which
/// the page wrapper runs alone (`needsStream()`).
#[wasm_bindgen]
pub struct FiggyPickStep {
    chart: String,
    at: [f32; 2],
    max_distance_px: f32,
    data: bool,
    stream: bool,
    phase: PickPhase,
    wait: PickWait,
    done: Option<JsValue>,
}

#[wasm_bindgen]
impl FiggyPickStep {
    /// Await what the step waits for. Borrows only this step.
    pub async fn wait(&mut self) -> Result<(), JsValue> {
        match &mut self.wait {
            PickWait::Nothing => {}
            PickWait::Compile(preparation) => preparation.run().await?,
            PickWait::Data(ticket, result) => {
                if let Some(ticket) = ticket.take() {
                    *result = Some(ticket.resolve_full().await);
                }
            }
            PickWait::Point(ticket, result) => {
                if let Some(ticket) = ticket.take() {
                    *result = Some(ticket.resolve_full().await);
                }
            }
        }
        Ok(())
    }

    #[wasm_bindgen(js_name = isDone)]
    pub fn is_done(&self) -> bool {
        self.done.is_some()
    }

    /// Whether the chart draws from a stream: then the page wrapper asks
    /// `page._pickStream(chart, x, y, maxDistancePx, data)` instead.
    #[wasm_bindgen(js_name = needsStream)]
    pub fn needs_stream(&self) -> bool {
        self.stream
    }

    /// The pick's answer, once done.
    pub fn result(&self) -> JsValue {
        self.done.clone().unwrap_or(JsValue::UNDEFINED)
    }
}

impl FiggyPage {
    /// Take the pick's next steps until one waits or it is done.
    fn pick_steps(&mut self, step: &mut FiggyPickStep) -> Result<(), JsValue> {
        loop {
            match std::mem::replace(&mut step.wait, PickWait::Nothing) {
                PickWait::Nothing => {}
                PickWait::Compile(mut preparation) => install(self, &mut preparation)?,
                PickWait::Data(_, Some(result)) => {
                    let result = result.map_err(js_err)?;
                    let chart = self.chart(&step.chart)?;
                    if step.data {
                        let json = match &result.picked {
                            Some(picked) => parse_text(
                                &crate::picked_data_json_string(picked).map_err(js_err)?,
                            )?,
                            None => JsValue::UNDEFINED,
                        };
                        step.done = Some(json);
                        return Ok(());
                    }
                    if let Some(answer) = chart.point_pick_data_answer(result.data)? {
                        step.done = Some(answer);
                        return Ok(());
                    }
                    step.phase = PickPhase::PointTicket;
                }
                PickWait::Point(_, Some(result)) => {
                    let result = result.map_err(js_err)?;
                    // A miss still answers every series' nearest datum (#381).
                    let json = crate::picked_point_with_nearest_json_string(
                        result.hit.as_ref(),
                        &result.nearest,
                    )
                    .map_err(js_err)?;
                    step.done = Some(parse_text(&json)?);
                    return Ok(());
                }
                PickWait::Data(..) | PickWait::Point(..) => {
                    return Err(step_error("wait for the pick before continuing it"));
                }
            }
            let mut chart = self.chart(&step.chart)?;
            match step.phase {
                PickPhase::PreparePoint => {
                    step.phase = if step.data || chart.point_pick_asks_data()? {
                        PickPhase::PrepareData
                    } else {
                        PickPhase::PointTicket
                    };
                    if let Some(job) =
                        chart.begin_pick_preparation(step.at, step.max_distance_px, false)?
                    {
                        step.wait = PickWait::Compile(FiggyPreparation::new(job, None));
                        return Ok(());
                    }
                }
                PickPhase::PrepareData => {
                    step.phase = PickPhase::DataTicket;
                    if let Some(job) =
                        chart.begin_pick_preparation(step.at, step.max_distance_px, true)?
                    {
                        step.wait = PickWait::Compile(FiggyPreparation::new(job, None));
                        return Ok(());
                    }
                }
                PickPhase::DataTicket => {
                    chart.prepare_chart_picking()?;
                    let ticket = chart.data_pick_ticket(step.at, step.max_distance_px)?;
                    step.wait = PickWait::Data(Some(ticket), None);
                    return Ok(());
                }
                PickPhase::PointTicket => {
                    chart.prepare_chart_picking()?;
                    let ticket = chart.point_pick_ticket(step.at, step.max_distance_px)?;
                    step.wait = PickWait::Point(Some(ticket), None);
                    return Ok(());
                }
            }
        }
    }
}

#[wasm_bindgen]
impl FiggyPage {
    /// Begin a pick of chart `chart` at canvas pixel `(x, y)`: the point
    /// pick, or with `data` the typed data pick. JS: `pickPoint` and
    /// `pickData` on the page wrapper run the steps.
    #[wasm_bindgen(js_name = _beginPick)]
    pub fn begin_pick(
        &mut self,
        chart: String,
        x: f32,
        y: f32,
        max_distance_px: f32,
        data: bool,
    ) -> Result<FiggyPickStep, JsValue> {
        let stream = self.chart(&chart)?.shows_stream();
        let mut step = FiggyPickStep {
            chart,
            at: [x, y],
            max_distance_px,
            data,
            stream,
            phase: PickPhase::PreparePoint,
            wait: PickWait::Nothing,
            done: None,
        };
        if !stream {
            self.pick_steps(&mut step)?;
        }
        Ok(step)
    }

    /// Take the pick's next step once `step.wait()` resolved.
    #[wasm_bindgen(js_name = _continuePick)]
    pub fn continue_pick(&mut self, step: &mut FiggyPickStep) -> Result<(), JsValue> {
        if step.done.is_some() || step.stream {
            return Err(step_error("the pick has no step left"));
        }
        self.pick_steps(step)
    }

    /// A pick of a streamed chart (rule 8): the page wrapper runs it alone.
    #[wasm_bindgen(js_name = _pickStream)]
    pub async fn pick_stream(
        &mut self,
        chart: String,
        x: f32,
        y: f32,
        max_distance_px: f32,
        data: bool,
    ) -> Result<JsValue, JsValue> {
        let mut chart = self.chart(&chart)?;
        if data {
            chart.pick_stream_data(x, y, max_distance_px).await
        } else {
            chart.pick_stream_point(x, y, max_distance_px).await
        }
    }

    /// Begin compiling pipeline `group`: `"all"` (every preparation group;
    /// `prewarmAll` and `prewarmAllWithProgress`), `"extent"` (the extent
    /// engine; `ensureExtentEngine`), `"picking"` (the picker, then
    /// chart `chart`'s pick cache; `prewarmGpuPicking`) or `"radial"` (the
    /// radial chart's pipelines; `addRadialChart`). Only `"picking"` takes a
    /// chart. Each stage is reported to `onProgress`. JS: the page wrapper
    /// runs the steps.
    #[wasm_bindgen(js_name = _beginPrewarm)]
    pub fn begin_prewarm(
        &mut self,
        chart: Option<String>,
        group: &str,
        on_progress: Option<js_sys::Function>,
    ) -> Result<FiggyPrewarm, JsValue> {
        use renderer::PreparationFeature as F;
        let features: &'static [F] = match group {
            "all" => F::ALL,
            "extent" => &[F::Basic],
            "picking" => &[F::Picking],
            #[cfg(feature = "radial")]
            "radial" => &[F::Radial],
            _ => {
                return Err(web_error(
                    "invalid_argument",
                    format!("no prewarm group '{group}'"),
                ));
            }
        };
        // Only the picking group prepares a chart: its pick cache.
        let chart = match (group, chart) {
            ("picking", Some(chart)) => {
                self.chart(&chart)?;
                Some(chart)
            }
            ("picking", None) => {
                return Err(web_error(
                    "invalid_argument",
                    "the picking prewarm needs the chart whose picks it prepares",
                ));
            }
            _ => None,
        };
        let mut step = FiggyPrewarm {
            chart,
            features,
            next: 0,
            current: None,
            on_progress,
            done: false,
        };
        self.prewarm_steps(&mut step)?;
        Ok(step)
    }

    /// Take the prewarm's next step once `step.wait()` resolved.
    #[wasm_bindgen(js_name = _continuePrewarm)]
    pub fn continue_prewarm(&mut self, step: &mut FiggyPrewarm) -> Result<(), JsValue> {
        if step.done {
            return Err(step_error("the prewarm has no step left"));
        }
        self.prewarm_steps(step)
    }

    /// Install the compiled group, then begin the next group that is not
    /// prepared yet, or finish.
    fn prewarm_steps(&mut self, step: &mut FiggyPrewarm) -> Result<(), JsValue> {
        if let Some(mut compiled) = step.current.take() {
            install(self, &mut compiled)?;
        }
        while let Some(&feature) = step.features.get(step.next) {
            step.next += 1;
            if let Some(job) = self.renderer.begin_preparation(feature) {
                step.current = Some(FiggyPreparation::new(job, step.on_progress.clone()));
                return Ok(());
            }
        }
        if let Some(chart) = step.chart.as_deref() {
            self.chart(chart)?.prepare_chart_picking()?;
        }
        step.done = true;
        Ok(())
    }
}

/// A prewarm between its steps (#722): each preparation group's compile
/// is awaited by `wait()` without the page, and
/// `page._continuePrewarm(step)` installs it and begins the next, until
/// `isDone()`.
#[wasm_bindgen]
pub struct FiggyPrewarm {
    /// The chart whose pick cache a picking prewarm prepares at its end.
    chart: Option<String>,
    features: &'static [renderer::PreparationFeature],
    next: usize,
    current: Option<FiggyPreparation>,
    on_progress: Option<js_sys::Function>,
    done: bool,
}

#[wasm_bindgen]
impl FiggyPrewarm {
    /// Compile the current group. Borrows only this step.
    pub async fn wait(&mut self) -> Result<(), JsValue> {
        match self.current.as_mut() {
            Some(current) => current.run().await,
            None => Ok(()),
        }
    }

    /// Whether every group is installed.
    #[wasm_bindgen(js_name = isDone)]
    pub fn is_done(&self) -> bool {
        self.done
    }
}

/// What an `autoFitAll` step waits for.
enum FitWait {
    Nothing,
    Engine(FiggyPreparation),
    Ticket(
        Option<renderer::AutoFitAllTicket>,
        Option<Result<renderer::ResolvedAutoFitAll, renderer::GpuExtentError>>,
    ),
}

/// An `autoFitAll` between its steps (#722): the extent engine's
/// preparation on the first fit that needs a reduction, then the
/// reduction's readback, each awaited by `wait()` without the page;
/// `page._continueAutoFitAll(step)` takes the next step until `isDone()`.
#[wasm_bindgen]
pub struct FiggyAutoFit {
    chart: String,
    padding: f64,
    wait: FitWait,
    done: bool,
}

#[wasm_bindgen]
impl FiggyAutoFit {
    /// Await what the step waits for. Borrows only this step.
    pub async fn wait(&mut self) -> Result<(), JsValue> {
        match &mut self.wait {
            FitWait::Nothing => {}
            FitWait::Engine(preparation) => preparation.run().await?,
            FitWait::Ticket(ticket, resolved) => {
                if let Some(ticket) = ticket.take() {
                    *resolved = Some(ticket.resolve().await);
                }
            }
        }
        Ok(())
    }

    #[wasm_bindgen(js_name = isDone)]
    pub fn is_done(&self) -> bool {
        self.done
    }
}

impl FiggyPage {
    fn auto_fit_steps(&mut self, step: &mut FiggyAutoFit) -> Result<(), JsValue> {
        match std::mem::replace(&mut step.wait, FitWait::Nothing) {
            FitWait::Nothing => {}
            FitWait::Engine(mut preparation) => install(self, &mut preparation)?,
            FitWait::Ticket(_, Some(resolved)) => {
                let resolved =
                    resolved.map_err(|error| js_err(renderer::FiggyError::from(error)))?;
                self.chart(&step.chart)?.commit_auto_fit_all(resolved)?;
                step.done = true;
                return Ok(());
            }
            FitWait::Ticket(..) => return Err(step_error("wait for the fit before continuing it")),
        }
        let begun = self.chart(&step.chart)?.begin_auto_fit_all(step.padding)?;
        match begun {
            crate::web::decorations::AutoFitBegin::Done => step.done = true,
            crate::web::decorations::AutoFitBegin::Ticket(ticket) => {
                step.wait = FitWait::Ticket(Some(ticket), None);
            }
            crate::web::decorations::AutoFitBegin::NeedsEngine => {
                // The engine is part of the basic group; a group already
                // prepared yet without the engine would loop, so refuse it.
                let job = self
                    .renderer
                    .begin_preparation(renderer::PreparationFeature::Basic)
                    .ok_or_else(|| web_error("internal", "the extent engine is not prepared"))?;
                step.wait = FitWait::Engine(FiggyPreparation::new(job, None));
            }
        }
        Ok(())
    }
}

#[wasm_bindgen]
impl FiggyPage {
    /// Begin chart `chart`'s `autoFitAll(padding)`. JS: `autoFitAll` on the
    /// page wrapper runs the steps.
    #[wasm_bindgen(js_name = _beginAutoFitAll)]
    pub fn begin_auto_fit_all(
        &mut self,
        chart: String,
        padding: f64,
    ) -> Result<FiggyAutoFit, JsValue> {
        let mut step = FiggyAutoFit {
            chart,
            padding,
            wait: FitWait::Nothing,
            done: false,
        };
        self.auto_fit_steps(&mut step)?;
        Ok(step)
    }

    /// Take the fit's next step once `step.wait()` resolved.
    #[wasm_bindgen(js_name = _continueAutoFitAll)]
    pub fn continue_auto_fit_all(&mut self, step: &mut FiggyAutoFit) -> Result<(), JsValue> {
        if step.done {
            return Err(step_error("the fit has no step left"));
        }
        self.auto_fit_steps(step)
    }
}

/// What a region selection step waits for (#684).
#[cfg(feature = "region_select")]
enum RegionWait {
    Nothing,
    Compile(FiggyPreparation),
    Ticket(
        Option<renderer::RegionSelectTicket>,
        Option<Result<renderer::RowSelection, renderer::GpuPickError>>,
    ),
}

/// A `selectRegion` between its steps (#684): the pick preparation it
/// compiles, then the selection's ticket, each awaited by `wait()` without
/// the page; `page._continueSelectRegion(step)` takes the next step until
/// `isDone()`. The lasso path is copied from JS once (8 bytes per vertex,
/// the step's one list); the selection's mask belongs to the step until it
/// is written out as the result.
#[cfg(feature = "region_select")]
#[wasm_bindgen]
pub struct FiggyRegionStep {
    chart: String,
    series: String,
    path: Vec<[f32; 2]>,
    mode: renderer::SelectionMode,
    base: Option<js_sys::Uint32Array>,
    row_set: Option<String>,
    prepared: bool,
    wait: RegionWait,
    done: Option<JsValue>,
}

#[cfg(feature = "region_select")]
#[wasm_bindgen]
impl FiggyRegionStep {
    /// Await what the step waits for. Borrows only this step.
    pub async fn wait(&mut self) -> Result<(), JsValue> {
        match &mut self.wait {
            RegionWait::Nothing => {}
            RegionWait::Compile(preparation) => preparation.run().await?,
            RegionWait::Ticket(ticket, result) => {
                if let Some(ticket) = ticket.take() {
                    *result = Some(ticket.resolve().await);
                }
            }
        }
        Ok(())
    }

    #[wasm_bindgen(js_name = isDone)]
    pub fn is_done(&self) -> bool {
        self.done.is_some()
    }

    /// The selected rows in ascending order (a `Uint32Array`), once done.
    pub fn result(&self) -> JsValue {
        self.done.clone().unwrap_or(JsValue::UNDEFINED)
    }
}

#[cfg(feature = "region_select")]
impl FiggyPage {
    /// Take the selection's next steps until one waits or it is done.
    fn region_steps(&mut self, step: &mut FiggyRegionStep) -> Result<(), JsValue> {
        loop {
            match std::mem::replace(&mut step.wait, RegionWait::Nothing) {
                RegionWait::Nothing => {}
                RegionWait::Compile(mut preparation) => install(self, &mut preparation)?,
                RegionWait::Ticket(_, Some(result)) => {
                    let mut selection = result.map_err(js_err)?;
                    if let Some(base) = step.base.take()
                        && step.mode != renderer::SelectionMode::Replace
                    {
                        let mut combined = renderer::RowSelection::from_rows(
                            selection.series_len(),
                            crate::borrowed_column::js_u32s(&base, 0, base.length() as usize),
                        )
                        .map_err(js_err)?;
                        combined.combine(&selection, step.mode).map_err(js_err)?;
                        selection = combined;
                    }
                    if let Some(id) = step.row_set.as_deref() {
                        let source = renderer::RowSetSource { rows: &selection };
                        self.renderer.upsert_row_set(id, &source).map_err(js_err)?;
                    }
                    let rows = js_sys::Uint32Array::new_with_length(selection.len());
                    let mut writer = crate::borrowed_column::js_u32_writer(&rows);
                    selection.rows().for_each(|row| writer.push(row));
                    writer.finish();
                    step.done = Some(rows.into());
                    return Ok(());
                }
                RegionWait::Ticket(..) => {
                    return Err(step_error("wait for the selection before continuing it"));
                }
            }
            let mut chart = self.chart(&step.chart)?;
            if !step.prepared {
                step.prepared = true;
                let at = step.path.first().copied().unwrap_or_default();
                if let Some(job) = chart.begin_pick_preparation(at, 0.0, false)? {
                    step.wait = RegionWait::Compile(FiggyPreparation::new(job, None));
                    return Ok(());
                }
            }
            chart.prepare_chart_picking()?;
            let region = if step.path.len() == 2 {
                let [[x0, y0], [x1, y1]] = [step.path[0], step.path[1]];
                renderer::SelectionRegion::Box([x0, y0, x1, y1])
            } else {
                renderer::SelectionRegion::Lasso(&step.path)
            };
            let ticket = chart.region_ticket(&step.series, region)?;
            step.wait = RegionWait::Ticket(Some(ticket), None);
            return Ok(());
        }
    }
}

#[cfg(feature = "region_select")]
#[wasm_bindgen]
impl FiggyPage {
    /// Begin a region selection in series `series` of chart `chart` (#684):
    /// `points` holds canvas pixels as `x0, y0, x1, y1, ...`: two points are
    /// a box's corners, three or more a lasso (a closed polygon, even-odd
    /// rule). `mode` (`"replace"`, `"add"`, `"subtract"` or `"intersect"`)
    /// joins the found rows into `base`, the rows selected before (a
    /// `Uint32Array`, such as an earlier result); `rowSet`, when given,
    /// receives the result as a row set column (`upsertRowSet`), which
    /// series highlight by naming it in `highlight_rows`. JS:
    /// `selectRegion` on the page wrapper runs the steps and answers the
    /// selected rows, ascending.
    #[wasm_bindgen(js_name = _beginSelectRegion)]
    pub fn begin_select_region(
        &mut self,
        chart: String,
        series: String,
        points: &[f32],
        mode: &str,
        base: Option<js_sys::Uint32Array>,
        row_set: Option<String>,
    ) -> Result<FiggyRegionStep, JsValue> {
        let mode = match mode {
            "replace" => renderer::SelectionMode::Replace,
            "add" => renderer::SelectionMode::Add,
            "subtract" => renderer::SelectionMode::Subtract,
            "intersect" => renderer::SelectionMode::Intersect,
            _ => {
                return Err(web_error(
                    "invalid_argument",
                    format!(
                        "unknown selection mode '{mode}': expected replace, add, subtract or intersect"
                    ),
                ));
            }
        };
        if points.len() % 2 != 0 {
            return Err(web_error(
                "invalid_argument",
                "a region's points are x, y pairs",
            ));
        }
        let mut path = Vec::new();
        path.try_reserve_exact(points.len() / 2)
            .map_err(|_| web_error("allocation_failed", "the selection path"))?;
        path.extend(points.chunks_exact(2).map(|pair| [pair[0], pair[1]]));
        if self.chart(&chart)?.shows_stream() {
            return Err(web_error(
                "column_not_resident",
                "a streamed chart is not region-selectable",
            ));
        }
        let mut step = FiggyRegionStep {
            chart,
            series,
            path,
            mode,
            base,
            row_set,
            prepared: false,
            wait: RegionWait::Nothing,
            done: None,
        };
        self.region_steps(&mut step)?;
        Ok(step)
    }

    /// Take the selection's next step once `step.wait()` resolved.
    #[wasm_bindgen(js_name = _continueSelectRegion)]
    pub fn continue_select_region(&mut self, step: &mut FiggyRegionStep) -> Result<(), JsValue> {
        if step.done.is_some() {
            return Err(step_error("the selection has no step left"));
        }
        self.region_steps(step)
    }
}

/// The size on paper (#904) of an SVG or PDF export: `width` by `height`
/// in `unit` (`"pt"` or `"mm"`), the height following the chart's aspect
/// when `height` is NaN, or none for unit `""`. Any other unit is
/// `invalid_argument`; a side that is not finite or not above zero fails
/// the export with `invalid_paper_size`.
fn paper_size(width: f64, height: f64, unit: &str) -> Result<Option<renderer::PaperSize>, JsValue> {
    let (width, height) = (width as f32, (!height.is_nan()).then_some(height as f32));
    Ok(Some(match (unit, height) {
        ("", _) => return Ok(None),
        ("pt", Some(height)) => renderer::PaperSize::points(width, height),
        ("pt", None) => renderer::PaperSize::width_points(width),
        ("mm", Some(height)) => renderer::PaperSize::millimetres(width, height),
        ("mm", None) => renderer::PaperSize::width_millimetres(width),
        (other, _) => {
            return Err(web_error(
                "invalid_argument",
                format!("unknown paper unit '{other}': expected pt or mm"),
            ));
        }
    }))
}

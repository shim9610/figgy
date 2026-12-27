//! PNG export of resident and streamed charts, and the SVG and PDF export
//! of resident charts.

use super::*;

impl ChartCtx<'_> {
    /// Begin an export of the shown chart (#722): drawn and submitted now,
    /// read back by the step without the page.
    pub(crate) fn begin_export(
        &mut self,
        format: ExportFormat,
        scale: f32,
        vector_data: renderer::VectorData,
        text: renderer::VectorText,
        paper: Option<renderer::PaperSize>,
    ) -> Result<ExportState, JsValue> {
        let source = self.export_source();
        let mut options = renderer::ExportOptions::document(scale)
            .with_clear(self.c.clear_color)
            .with_vector_data(vector_data)
            .with_text(text);
        options.paper = paper;
        ExportState::begin(self.renderer, format, source, options)
    }

    /// Begin preparing the shown chart's export at `scale ×` (#795): the
    /// export target's pipelines, compiled and kept by the renderer for the
    /// export that follows. `NotReady` while the browser still compiles
    /// what it waits for; `Spent` once prepared.
    pub(crate) fn begin_prepare_export(&mut self, scale: f32) -> Result<ExportState, JsValue> {
        let source = self.export_source();
        let options = renderer::ExportOptions::document(scale).with_clear(self.c.clear_color);
        match self
            .renderer
            .begin_prepare_export(source, options)
            .map_err(js_err)?
        {
            Some(readiness) => Ok(ExportState::NotReady(readiness)),
            None => Ok(ExportState::Spent),
        }
    }

    pub(crate) fn begin_stream_export(
        &mut self,
        scale: f32,
        max_primitives_per_chunk: f64,
    ) -> Result<StreamingOperationHandle, JsValue> {
        self.refuse_streaming()?;
        let max_chunk = js_safe_u64(max_primitives_per_chunk, "max_primitives_per_chunk")?;
        let operation = self
            .renderer
            .begin_stream_export(self.c.chart_id, scale, self.c.clear_color, max_chunk)
            .map_err(js_err)?;
        Ok(StreamingOperationHandle {
            operation,
            revision: self
                .renderer
                .stream_status(self.c.chart_id)
                .map_err(js_err)?
                .revision
                .to_string(),
            counts: Cell::new((0.0, 0.0)),
        })
    }
}

impl ChartCtx<'_> {
    /// The shown chart as an export source at the screen's mapping: a
    /// monotonic chart with no sources lent (#271).
    fn export_source(&self) -> renderer::ExportSource<'static> {
        match self.c.monotonic {
            #[cfg(feature = "monotonic")]
            Some(chart) => renderer::ExportSource::Monotonic {
                chart,
                monotonic: &[],
            },
            _ => renderer::ExportSource::Registered(self.c.chart_id),
        }
    }
}

/// The page-level calls of this file (#722): they read and write the
/// renderer only, never a chart's state.
pub(in crate::web) trait ExportPage {
    async fn web_finish_stream_export(
        &mut self,
        handle: &StreamingOperationHandle,
    ) -> Result<js_sys::Uint8Array, JsValue>;
}

impl ExportPage for WindowedRenderer<'static> {
    async fn web_finish_stream_export(
        &mut self,
        handle: &StreamingOperationHandle,
    ) -> Result<js_sys::Uint8Array, JsValue> {
        let image = self
            .finish_stream_export(handle.operation)
            .await
            .map_err(js_err)?;
        let bytes = renderer::encode_png(&image).map_err(js_err)?;
        Ok(js_sys::Uint8Array::from(bytes.as_slice()))
    }
}

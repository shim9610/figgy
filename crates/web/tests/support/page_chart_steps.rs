//! The `PageChart` calls the generated forwarders do not cover: making the
//! page and its chart, and the long calls the JS `FiggyPage` runs in steps
//! (#722), run here the same way.
#![allow(dead_code)]

use super::page_chart::PageChart;
use figgy::*;
use wasm_bindgen::JsValue;

/// The id of the one chart on a test page.
pub const CHART: &str = "chart";

impl PageChart {
    /// A page with one chart drawn into `canvas`.
    pub async fn create(canvas: web_sys::HtmlCanvasElement) -> Result<PageChart, JsValue> {
        Self::create_with_options(canvas, JsValue::UNDEFINED).await
    }

    /// [`Self::create`] with the page's `options` (`shaders`, `onProgress`).
    pub async fn create_with_options(
        canvas: web_sys::HtmlCanvasElement,
        options: JsValue,
    ) -> Result<PageChart, JsValue> {
        let mut page = FiggyPage::create(options).await?;
        page.add_chart(CHART.into(), canvas)?;
        Ok(PageChart {
            page,
            id: CHART.into(),
        })
    }

    /// [`Self::create`], reporting each init stage to `on_event`.
    pub async fn create_with_progress(
        canvas: web_sys::HtmlCanvasElement,
        on_event: js_sys::Function,
    ) -> Result<PageChart, JsValue> {
        let options = js_sys::Object::new();
        js_sys::Reflect::set(&options, &"onProgress".into(), &on_event)?;
        Self::create_with_options(canvas, options.into()).await
    }

    pub async fn export_png(&mut self, scale: f32) -> Result<js_sys::Uint8Array, JsValue> {
        let document = run_export(&mut self.page, &self.id, "png", scale, None).await?;
        Ok(document.into())
    }

    pub async fn export_svg(&mut self, scale: f32) -> Result<String, JsValue> {
        let document = run_export(&mut self.page, &self.id, "svg", scale, None).await?;
        document
            .as_string()
            .ok_or_else(|| JsValue::from_str("an SVG export is text"))
    }

    pub async fn export_pdf(&mut self, scale: f32) -> Result<js_sys::Uint8Array, JsValue> {
        let document = run_export(&mut self.page, &self.id, "pdf", scale, None).await?;
        Ok(document.into())
    }

    pub async fn export_png_monotonic(
        &mut self,
        scale: f32,
        sources: js_sys::Array,
    ) -> Result<js_sys::Uint8Array, JsValue> {
        let document = run_export(&mut self.page, &self.id, "png", scale, Some(&sources)).await?;
        Ok(document.into())
    }

    pub async fn export_svg_monotonic(
        &mut self,
        scale: f32,
        sources: js_sys::Array,
    ) -> Result<String, JsValue> {
        let document = run_export(&mut self.page, &self.id, "svg", scale, Some(&sources)).await?;
        document
            .as_string()
            .ok_or_else(|| JsValue::from_str("an SVG export is text"))
    }

    pub async fn export_pdf_monotonic(
        &mut self,
        scale: f32,
        sources: js_sys::Array,
    ) -> Result<js_sys::Uint8Array, JsValue> {
        let document = run_export(&mut self.page, &self.id, "pdf", scale, Some(&sources)).await?;
        Ok(document.into())
    }

    pub async fn prepare_export(&mut self, scale: f32) -> Result<(), JsValue> {
        prepare_export(&mut self.page, &self.id, scale).await
    }

    pub async fn release_unused_gpu_memory(&mut self) -> Result<JsValue, JsValue> {
        release_unused_gpu_memory(&mut self.page).await
    }

    pub async fn first_frame_ready(&mut self) -> Result<(), JsValue> {
        draw_until_complete(&mut self.page, &self.id).await?;
        wasm_bindgen_futures::JsFuture::from(self.page.submitted_work()).await?;
        Ok(())
    }

    /// `selectionDetails`, run in its read steps as the JS page does.
    pub async fn selection_details(&mut self) -> Result<JsValue, JsValue> {
        let mut step = self.page.begin_selection_details(self.id.clone())?;
        while !step.is_done() {
            step.wait().await?;
            self.page.continue_selection_details(&mut step)?;
        }
        Ok(step.details())
    }

    pub async fn series_ready(&mut self) -> Result<(), JsValue> {
        draw_until_complete(&mut self.page, &self.id).await?;
        let readiness = self.page.readiness();
        wasm_bindgen_futures::JsFuture::from(readiness.series_ready()).await?;
        Ok(())
    }

    pub async fn pipelines_ready(&mut self) -> Result<(), JsValue> {
        wasm_bindgen_futures::JsFuture::from(self.page.pipelines_ready()).await?;
        Ok(())
    }
}

/// The steps of `page.exportPng` / `exportSvg` / `exportPdf` in
/// `figgy-chart.js`: begin (again while the pipelines compile), await each
/// step, hand a vector export's images back, and take the result.
pub async fn run_export(
    page: &mut FiggyPage,
    chart: &str,
    format: &str,
    scale: f32,
    sources: Option<&js_sys::Array>,
) -> Result<JsValue, JsValue> {
    let begin = |page: &mut FiggyPage| match sources {
        #[cfg(feature = "monotonic")]
        Some(sources) => page.begin_export_monotonic(chart, format, scale, sources.clone()),
        #[cfg(not(feature = "monotonic"))]
        Some(_) => Err(JsValue::from_str(
            "monotonic exports need the monotonic feature",
        )),
        None => page.begin_export(chart, format, scale),
    };
    run_export_steps(page, begin).await
}

/// The steps of `page.prepareExport` in `figgy-chart.js` (#795): begin
/// again while the browser compiles what the export waits for.
pub async fn prepare_export(page: &mut FiggyPage, chart: &str, scale: f32) -> Result<(), JsValue> {
    loop {
        let mut step = page.begin_prepare_export(chart, scale)?;
        if step.next() != "wait" {
            return Ok(());
        }
        step.wait().await?;
    }
}

/// The steps of `page.exportSvg` / `exportPdf(chart, scale, { vectorData:
/// "marks" })` (#752).
pub async fn run_export_marks(
    page: &mut FiggyPage,
    chart: &str,
    format: &str,
    scale: f32,
) -> Result<JsValue, JsValue> {
    run_export_steps(page, |page: &mut FiggyPage| {
        page.begin_export_marks(chart, format, scale)
    })
    .await
}

/// The steps of `page.exportSvg` / `exportPdf(chart, scale, options)`
/// with `marks` and `text` as `_beginExportVector` takes them (#793).
pub async fn run_export_vector(
    page: &mut FiggyPage,
    chart: &str,
    format: &str,
    scale: f32,
    marks: bool,
    text: &str,
) -> Result<JsValue, JsValue> {
    run_export_steps(page, |page: &mut FiggyPage| {
        page.begin_export_vector(chart, format, scale, marks, text, f64::NAN, f64::NAN, "")
    })
    .await
}

/// [`run_export_vector`] on paper (#904): `paper` is `(width, height,
/// unit)` as `_beginExportVector` takes them.
pub async fn run_export_paper(
    page: &mut FiggyPage,
    chart: &str,
    format: &str,
    scale: f32,
    paper: (f64, f64, &str),
) -> Result<JsValue, JsValue> {
    run_export_steps(page, |page: &mut FiggyPage| {
        page.begin_export_vector(
            chart, format, scale, false, "outlines", paper.0, paper.1, paper.2,
        )
    })
    .await
}

/// An export's steps after `begin`, which begins it (again while the
/// pipelines compile).
async fn run_export_steps(
    page: &mut FiggyPage,
    begin: impl Fn(&mut FiggyPage) -> Result<figgy::FiggyExportStep, JsValue>,
) -> Result<JsValue, JsValue> {
    let mut step = begin(page)?;
    loop {
        match step.next().as_str() {
            "wait" => {
                if let Err(error) = step.wait().await {
                    page.cancel_export(&mut step);
                    return Err(error);
                }
            }
            "begin_again" => step = begin(page)?,
            "continue" => {
                if let Err(error) = page.continue_export(&mut step) {
                    page.cancel_export(&mut step);
                    return Err(error);
                }
            }
            "png" => return Ok(step.take_png()?.into()),
            "document" => return step.take_document(),
            other => {
                return Err(JsValue::from_str(&format!(
                    "unexpected export step {other}"
                )));
            }
        }
    }
}

/// The steps of `page.releaseUnusedGpuMemory`.
pub async fn release_unused_gpu_memory(page: &mut FiggyPage) -> Result<JsValue, JsValue> {
    let mut step = page.begin_release_unused_gpu_memory()?;
    loop {
        step.wait().await;
        let status = page.continue_release_unused_gpu_memory(&mut step)?;
        if step.done() {
            return Ok(status);
        }
    }
}

/// The draw steps of `page.firstFrameReady` / `seriesReady`.
pub async fn draw_until_complete(page: &mut FiggyPage, chart: &str) -> Result<(), JsValue> {
    let mut again = false;
    while !page.draw_step(chart, again)? {
        let readiness = page.readiness();
        // A failed compile is reported by the draw that needs it.
        let _ = wasm_bindgen_futures::JsFuture::from(readiness.series_ready()).await;
        again = true;
    }
    Ok(())
}

/// A prewarm of `group` in steps, as the JS page runs it.
pub async fn prewarm(
    page: &mut FiggyPage,
    chart: &str,
    group: &str,
    on_progress: Option<js_sys::Function>,
) -> Result<(), JsValue> {
    let mut step = page.begin_prewarm(Some(chart.into()), group, on_progress)?;
    while !step.is_done() {
        step.wait().await?;
        page.continue_prewarm(&mut step)?;
    }
    Ok(())
}

/// A pick in steps, as the JS page's `pick` runs it.
pub async fn pick(
    page: &mut FiggyPage,
    chart: &str,
    x: f32,
    y: f32,
    max_distance_px: f32,
    data: bool,
) -> Result<JsValue, JsValue> {
    let mut step = page.begin_pick(chart.into(), x, y, max_distance_px, data)?;
    if step.needs_stream() {
        return page
            .pick_stream(chart.into(), x, y, max_distance_px, data)
            .await;
    }
    while !step.is_done() {
        step.wait().await?;
        page.continue_pick(&mut step)?;
    }
    Ok(step.result())
}

/// `autoFitAll` in steps.
pub async fn auto_fit_all(page: &mut FiggyPage, chart: &str, padding: f64) -> Result<(), JsValue> {
    let mut step = page.begin_auto_fit_all(chart.into(), padding)?;
    while !step.is_done() {
        step.wait().await?;
        page.continue_auto_fit_all(&mut step)?;
    }
    Ok(())
}

impl PageChart {
    /// `selectRegion` (#684) the way `figgy-chart.js` runs it: begin, then
    /// await each step and continue until the rows are known.
    pub async fn select_region(
        &mut self,
        series: &str,
        points: &[f32],
        mode: &str,
        base: Option<&[u32]>,
        row_set: Option<&str>,
    ) -> Result<Vec<u32>, JsValue> {
        let base = base.map(js_sys::Uint32Array::from);
        let mut step = self.page.begin_select_region(
            self.id.clone(),
            series.into(),
            points,
            mode,
            base,
            row_set.map(str::to_owned),
        )?;
        while !step.is_done() {
            step.wait().await?;
            self.page.continue_select_region(&mut step)?;
        }
        Ok(js_sys::Uint32Array::from(step.result()).to_vec())
    }
}

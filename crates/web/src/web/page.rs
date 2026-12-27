//! `FiggyPage` (#722): one page object owns the device, the one renderer,
//! the column pool and every chart on the page. Charts are addressed by
//! the id the host gives them; columns belong to the page, so a column
//! several charts draw is uploaded and stored once. Each chart draws into
//! its own canvas through its own surface ([`CanvasSurface`]).

use super::*;

mod api;
#[cfg(feature = "bio")]
mod bio;
#[cfg(feature = "map")]
mod map;
#[cfg(feature = "radial")]
mod radial;
mod steps;
mod surface;

pub(crate) use steps::{ExportFormat, ExportState};
pub use steps::{
    FiggyAutoFit, FiggyExportStep, FiggyPickStep, FiggyPoolRelease, FiggyPrewarm,
    FiggySelectionRead,
};

#[cfg(feature = "map")]
pub use map::{FiggyMapHit, FiggyMapLink};
#[cfg(feature = "radial")]
pub use radial::FiggyRadialHit;
pub(crate) use surface::CanvasSurface;

/// The web page: the renderer and the charts on it.
#[wasm_bindgen]
pub struct FiggyPage {
    /// The one renderer, made for a 1x1 `OffscreenCanvas` it never draws
    /// to: `for_window` picks the browser's MSAA sample count and starts
    /// the background compile queue. Every chart's canvas has its own
    /// surface at this renderer's format and sample count.
    pub(super) renderer: WindowedRenderer<'static>,
    /// The charts in the order the host added them: the one `Vec` the
    /// plan names (#722). Ids are unique; no count limit (rule 10).
    pub(super) charts: Vec<PageChart>,
    /// The `onProgress` callback the page was made with: `addChart`
    /// reports each chart's `chart resources` and `first frame` stages to
    /// it, as each chart's own creation did before (#722).
    pub(super) on_progress: Option<js_sys::Function>,
    /// The map archives on the page (#699): each one byte-range reader
    /// and the renderer archive its map charts share tiles on. No count
    /// limit (rule 10).
    #[cfg(feature = "map")]
    pub(super) archives: Vec<map::PageArchive>,
}

/// One chart on the page: its id, its canvas surface and its state.
pub(super) struct PageChart {
    pub(super) id: String,
    pub(super) surface: CanvasSurface,
    pub(super) kind: PageKind,
}

/// What a chart on the page is: a chart of the renderer's chart table
/// (Cartesian, polar, 3D, monotonic, streamed), or a radial chart.
pub(super) enum PageKind {
    Chart(ChartState),
    #[cfg(feature = "radial")]
    Radial(radial::RadialState),
    #[cfg(feature = "map")]
    Map(map::MapState),
}

impl PageChart {
    /// The chart's state, unless it is a radial chart.
    pub(super) fn state(&self) -> Option<&ChartState> {
        match &self.kind {
            PageKind::Chart(state) => Some(state),
            #[cfg(feature = "radial")]
            PageKind::Radial(_) => None,
            #[cfg(feature = "map")]
            PageKind::Map(_) => None,
        }
    }
}

/// A chart's calls run on this: the page's renderer, lent to the call, and
/// the chart's own surface and state. It lives for one call.
pub(crate) struct ChartCtx<'a> {
    pub(crate) renderer: &'a mut WindowedRenderer<'static>,
    pub(crate) surface: &'a mut CanvasSurface,
    pub(crate) c: &'a mut ChartState,
}

impl FiggyPage {
    /// The chart `id`, with the renderer lent to its call.
    pub(super) fn chart(&mut self, id: &str) -> Result<ChartCtx<'_>, JsValue> {
        let index = self
            .charts
            .iter()
            .position(|chart| chart.id == id)
            .ok_or_else(|| web_error("unknown_chart", format!("no chart '{id}' on this page")))?;
        self.chart_at(index).ok_or_else(|| {
            web_error(
                "wrong_kind",
                format!("chart '{id}' is a radial or map chart"),
            )
        })
    }

    /// The chart whose renderer chart is `chart_id`, if it is still on the
    /// page: what a column transaction finds its chart by.
    pub(super) fn chart_by_id(&mut self, chart_id: ChartId) -> Option<ChartCtx<'_>> {
        let index = self.charts.iter().position(|chart| {
            chart
                .state()
                .is_some_and(|state| state.chart_id == chart_id)
        })?;
        self.chart_at(index)
    }

    /// The chart at `index`, unless it is a radial chart.
    pub(super) fn chart_at(&mut self, index: usize) -> Option<ChartCtx<'_>> {
        let entry = self.charts.get_mut(index)?;
        match &mut entry.kind {
            PageKind::Chart(state) => Some(ChartCtx {
                renderer: &mut self.renderer,
                surface: &mut entry.surface,
                c: state,
            }),
            #[cfg(feature = "radial")]
            PageKind::Radial(_) => None,
            #[cfg(feature = "map")]
            PageKind::Map(_) => None,
        }
    }
}

/// The scale a surface of `pixels` shows a chart of logical `size` at: a
/// map chart's, as a radial chart's.
#[cfg(feature = "map")]
pub(super) fn radial_scale(pixels: (u32, u32), size: (u32, u32)) -> f32 {
    (pixels.0 as f32 / size.0.max(1) as f32)
        .min(pixels.1 as f32 / size.1.max(1) as f32)
        .clamp(0.5, 4.)
}

#[wasm_bindgen]
impl FiggyPage {
    /// Make the page: the device and the one renderer every chart on it
    /// shares. `options` (all optional): `shaders` (`"basic"`, the default,
    /// or `"full"`) and `onProgress` (`{ scope, stage, phase }` per init
    /// stage), as before on each chart.
    ///
    /// JS: `const page = await FiggyPage.create({ shaders: "full" });`
    pub async fn create(
        #[wasm_bindgen(unchecked_optional_param_type = "FiggyCreateOptions")] options: JsValue,
    ) -> Result<FiggyPage, JsValue> {
        console_error_panic_hook::set_once();
        let (shader_set, on_event) = create_options(&options)?;
        let on_event_ref = on_event.as_ref();
        let mut failed = None;
        let mut observer = |event| observe_init_progress(on_event_ref, event, &mut failed);
        let anchor = web_sys::OffscreenCanvas::new(1, 1)?;
        // No pipeline compile is awaited (#299): the renderer schedules its
        // shader set's render pipelines on its compile queue, which the
        // browser works through in the background.
        let renderer = Renderer::for_window(
            wgpu::SurfaceTarget::OffscreenCanvas(anchor),
            (1, 1),
            renderer::WindowOptions::new()
                .with_column_pool_bytes(POOL_CAPACITY)
                .with_shader_set(shader_set)
                .with_first_frame(renderer::FirstFrame::Immediately)
                .with_observer(&mut observer),
        )
        .await
        .map_err(js_err);
        if let Some(error) = failed {
            return Err(error);
        }
        let mut renderer = renderer?;
        renderer.set_defrag_policy(DefragPolicy::OnAllocFailure);
        Ok(FiggyPage {
            renderer,
            charts: Vec::new(),
            on_progress: on_event,
            #[cfg(feature = "map")]
            archives: Vec::new(),
        })
    }

    /// Add a chart drawn into `canvas` under `id`, at the canvas's current
    /// pixel size, and draw its first frame. An id already on the page is
    /// refused. A canvas whose surface cannot take the page's format is
    /// refused with `surface_format`.
    ///
    /// JS: `page.addChart("a", canvas);`
    #[wasm_bindgen(js_name = addChart)]
    pub fn add_chart(&mut self, id: String, canvas: HtmlCanvasElement) -> Result<(), JsValue> {
        if self.charts.iter().any(|chart| chart.id == id) {
            return Err(web_error(
                "duplicate_id",
                format!("chart '{id}' is already on this page"),
            ));
        }
        let progress = self.on_progress.clone();
        let report = |stage, phase| {
            emit_init_progress(
                progress.as_ref(),
                InitEvent::new("web.create", stage, phase),
            )
        };
        report("chart resources", InitPhase::Started)?;
        let (w, h) = (canvas.width().max(1), canvas.height().max(1));
        let surface = CanvasSurface::new(&self.renderer, canvas, (w, h)).map_err(js_err)?;
        let state = new_chart_state(&mut self.renderer, (w, h))?;
        self.charts.push(PageChart {
            id: id.clone(),
            surface,
            kind: PageKind::Chart(state),
        });
        report("chart resources", InitPhase::Finished)?;
        // The chart's first frame, drawn with what is compiled so far; the
        // host waits for every series with `firstFrameReady`.
        report("first frame", InitPhase::Started)?;
        self.chart(&id)?.frame()?;
        report("first frame", InitPhase::Finished)
    }

    /// Remove chart `id` and everything it alone holds (its renderer
    /// chart, view and surface). The page's columns stay: another chart may
    /// draw them, and the host removes them with `removeColumn`. Returns
    /// whether the chart was on the page.
    #[wasm_bindgen(js_name = removeChart)]
    pub fn remove_chart(&mut self, id: &str) -> Result<bool, JsValue> {
        let Some(index) = self.charts.iter().position(|chart| chart.id == id) else {
            return Ok(false);
        };
        let chart = self.charts.remove(index);
        match chart.kind {
            PageKind::Chart(state) => remove_chart_state(&mut self.renderer, state)?,
            #[cfg(feature = "radial")]
            PageKind::Radial(state) => radial::remove_radial_state(&mut self.renderer, state)?,
            #[cfg(feature = "map")]
            PageKind::Map(state) => map::remove_map_state(&mut self.renderer, state)?,
        }
        Ok(true)
    }

    /// The ids of the charts on the page, in the order they were added.
    #[wasm_bindgen(js_name = chartIds)]
    pub fn chart_ids(&self) -> Vec<String> {
        self.charts.iter().map(|chart| chart.id.clone()).collect()
    }
}

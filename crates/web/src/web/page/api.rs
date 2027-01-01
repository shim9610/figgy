//! The page's calls for each chart and for the page itself (#722),
//! generated from the chart kernel's former `FiggyChart` methods: a chart
//! call takes the chart's id first and runs on that chart; a page call
//! reads and writes the page's renderer only.

use super::*;
use crate::web::columns::ColumnTransaction;

#[wasm_bindgen]
impl FiggyPage {
    /// The full chart option SSoT as an object (`FiggyConfig`, #499).
    /// JS: `const cfg = chart.getConfig();`
    ///
    /// Positions and sizes in it (`chart_area`, margins, decoration offsets)
    /// are document logical pixels, not canvas pixels. `getConfigJson` is
    /// the same document as JSON text, for a host that stores it.
    #[wasm_bindgen(js_name = getConfig, unchecked_return_type = "FiggyConfig")]
    pub fn get_config(&mut self, chart: &str) -> Result<JsValue, JsValue> {
        self.chart(chart)?.get_config()
    }

    /// [`Self::get_config`] as JSON text: the document's saved form, with
    /// its top-level `version` (#499), for a host that writes it to a file
    /// or a store. `setConfigJson` reads it back.
    #[wasm_bindgen(js_name = getConfigJson)]
    pub fn get_config_json(&mut self, chart: &str) -> Result<String, JsValue> {
        self.chart(chart)?.get_config_json()
    }

    /// Replace the whole option SSoT from a config object (`FiggyConfig`).
    /// Marks everything dirty — the next `frame()` re-rasters the chrome and
    /// refreshes the transform, exactly like any other config edit.
    /// Use `getConfig`, edit only the desired fields, then submit the
    /// complete config here for selective control. For example, writing
    /// only axis `min` / `max` preserves tick and label settings, whereas
    /// the auto-fit helpers derive those settings along with the range.
    /// This call does not auto-fit ranges or fit the title band.
    /// JS: `chart.setConfig(cfg);`
    #[wasm_bindgen(js_name = setConfig)]
    pub fn set_config(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyConfig")] config: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?.set_config(config)
    }

    /// [`Self::set_config`] from JSON text, the form `getConfigJson`
    /// writes: a document read from a file or a store. A document without
    /// `version` reads as the current version (#499).
    #[wasm_bindgen(js_name = setConfigJson)]
    pub fn set_config_json(&mut self, chart: &str, text: &str) -> Result<(), JsValue> {
        self.chart(chart)?.set_config_json(text)
    }

    /// The series declarations (columns, render type, styles) as an array
    /// of objects (`FiggySeriesConfig[]`).
    #[wasm_bindgen(js_name = getSeries, unchecked_return_type = "FiggySeriesConfig[]")]
    pub fn get_series(&mut self, chart: &str) -> Result<JsValue, JsValue> {
        self.chart(chart)?.get_series()
    }

    /// [`Self::get_series`] as JSON text, the saved form `setSeriesJson`
    /// reads back.
    #[wasm_bindgen(js_name = getSeriesJson)]
    pub fn get_series_json(&mut self, chart: &str) -> Result<String, JsValue> {
        self.chart(chart)?.get_series_json()
    }

    /// Replace the series declarations from an array of series objects.
    /// Column references must already be registered; GPU styles are
    /// rebuilt, legend labels are kept for series ids that survive.
    ///
    /// `Contour` and `HeatmapContour` accept `contour.levels` lists with
    /// 0 through 1024 entries. A list with 1025 or more entries rejects the
    /// call with a JavaScript exception; the previously committed
    /// chart config, series declarations, and GPU styles remain active.
    /// The WASM facade neither adds a smaller limit nor truncates levels.
    /// Contour labels use the same 1024 capacity for automatic and explicit
    /// placement. `spacing_px` must be finite and positive even for hidden
    /// labels or explicit anchors; rejection preserves the prior state.
    #[wasm_bindgen(js_name = setSeries)]
    pub fn set_series(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggySeriesConfig[]")] series: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?.set_series(series)
    }

    /// [`Self::set_series`] from JSON text, the form `getSeriesJson`
    /// writes.
    #[wasm_bindgen(js_name = setSeriesJson)]
    pub fn set_series_json(&mut self, chart: &str, text: &str) -> Result<(), JsValue> {
        self.chart(chart)?.set_series_json(text)
    }

    /// Open a legacy categorical bar chart document (`CategoricalChart` JSON,
    /// what `FiggyBoundedChart` took as the `"categorical"` family) as this
    /// Cartesian chart.
    ///
    /// `Config::from_categorical` turns the document into a config with a
    /// categorical axis and `bar_groups`, one `CategoryBars` series per
    /// document series and the columns those read: the category positions
    /// (`categorical.positions`) and one value column per series
    /// (`categorical.values.<series id>`), registered as one batch. The
    /// value axis is fitted to the bars from the columns' statistics and
    /// rounded to nice ticks. The chart keeps its chart area, and an explicit
    /// `decorations.data_area` (logical pixels, edges rounded to whole
    /// pixels) is the data area in it (`Config::fit_legacy_data_area`, #334)
    /// unless the layout cannot hold it, which keeps the automatic layout; the series,
    /// columns and config of a categorical document opened before
    /// are replaced, every other column stays. From here on the chart is
    /// edited through the Cartesian API (`getConfig` / `setConfig`,
    /// `getSeries` / `setSeries`, the column registry).
    ///
    /// The replace is atomic (#311): see "Document replace" on
    /// [`Self::set_radar_document`]. The ids are the documented ones for
    /// every document opened.
    ///
    /// Returns the conversion report and takes the loss policy described
    /// in "Review and apply" on [`Self::set_radar_document`] (#334).
    ///
    /// JS: `const report = chart.setCategoricalDocument(doc, { refuse: "any" });`
    #[wasm_bindgen(js_name = setCategoricalDocument, unchecked_return_type = "FiggyConversionReport")]
    pub fn set_categorical_document(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "object")] document: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "FiggyDocumentOptions")] options: Option<
            JsValue,
        >,
    ) -> Result<JsValue, JsValue> {
        self.chart(chart)?
            .set_categorical_document(document, options)
    }

    /// Open a legacy box plot document (`BoxPlotChart` JSON, what
    /// `FiggyBoundedChart` took as the `"boxplot"` family) as this Cartesian
    /// chart.
    ///
    /// `Config::from_boxplot` turns the document into a config with a
    /// categorical axis and a grouped `bar_groups`, one `BoxPlot` series per
    /// document series and what those read: the category positions
    /// (`boxplot.positions`, a registry column), and per series its record
    /// of box statistics (`boxplot.record.<series id>`, as `registerRecord`
    /// registers one) and, when it has outliers, its ragged outlier column
    /// (`boxplot.outliers.<series id>`, as `registerRagged`). The summaries
    /// upload through borrowed adapters; nothing is copied. Without a
    /// document `value_range` the value axis is fitted to the records' and
    /// outliers' statistics with a tenth of the span as padding and rounded
    /// to nice ticks. The chart keeps its chart area, and an explicit
    /// `decorations.data_area` (logical pixels, edges rounded to whole
    /// pixels) is the data area in it (`Config::fit_legacy_data_area`, #334)
    /// unless the layout cannot hold it, which keeps the automatic layout; the series, columns,
    /// records and config of a box plot document opened before are
    /// replaced, every other column stays. From here on the chart is edited
    /// through the Cartesian API.
    ///
    /// The replace is atomic (#311): see "Document replace" on
    /// [`Self::set_radar_document`]. The ids are the documented ones for
    /// every document opened.
    ///
    /// Returns the conversion report and takes the loss policy described
    /// in "Review and apply" on [`Self::set_radar_document`] (#334).
    ///
    /// JS: `const report = chart.setBoxplotDocument(doc, { refuse: "any" });`
    #[wasm_bindgen(js_name = setBoxplotDocument, unchecked_return_type = "FiggyConversionReport")]
    pub fn set_boxplot_document(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "object")] document: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "FiggyDocumentOptions")] options: Option<
            JsValue,
        >,
    ) -> Result<JsValue, JsValue> {
        self.chart(chart)?.set_boxplot_document(document, options)
    }

    /// Open a legacy radar document (`RadarChart` JSON, what
    /// `FiggyBoundedChart` took as the `"radar"` family) as this polar chart.
    ///
    /// `Config::from_radar` turns the document into a polar config whose
    /// angle axis holds the document's categories, one `Radar` series per
    /// document series and the columns those read: the category indices
    /// (`radar.positions`) and one value column per series
    /// (`radar.values.<series id>`). The values upload through borrowed
    /// adapters; nothing is copied. Without a document `value_range` the
    /// radius axis is fitted to the value columns' statistics, from zero
    /// when no value is negative (as the former chart fitted it), and
    /// rounded to nice ticks; a document `ring_spacing` is the ring spacing
    /// either way. The chart keeps its chart area, and an explicit
    /// `decorations.data_area` (logical pixels, edges rounded to whole
    /// pixels) is the data area in it (`Config::fit_legacy_data_area`, #334)
    /// unless the layout cannot hold it, which keeps the automatic layout; the series, columns and
    /// config of a radar document opened before are replaced, every other
    /// column stays. From here on the chart is edited through the Cartesian
    /// API (`getConfig` / `setConfig`, `getSeries` / `setSeries`, the
    /// column registry), and its vertices pick, select and step as points.
    ///
    /// # Review and apply
    ///
    /// The three document calls convert the document once, on this chart's
    /// chart area (`Config::from_*_with_report_in`, #334), and install that
    /// conversion. They return its report as JSON, `{config, series,
    /// uploads, columns, notes}`, which is what `convert_*_document` returns
    /// with `{"chart_area": [x, y, width, height]}` set to this chart's
    /// chart area. The report's `config` is the converted one; the
    /// installed config also has its value axis fitted (`getConfig`).
    /// `options` is an optional JSON object `{"refuse"?: ["path", ...] |
    /// "any"}`: when a note's path is a listed path or lies under one
    /// (followed by `.` or `[`), or with `"any"` when there is any note,
    /// the call rejects at `"validate"` with `code` `"conversion_loss"` and
    /// the refused notes as `notes`, before anything is installed. Other
    /// option fields, or another `refuse`, reject at `"validate"` with
    /// `code` `"invalid_options"`.
    ///
    /// # Document replace
    ///
    /// The three document calls replace the chart atomically (#311), in
    /// one renderer transaction. They prepare the candidate config, series
    /// and uploads, check them (styles; each documented id is free or holds
    /// what the document uploads under it: a column, a record or a ragged
    /// column, and is not streamed), then upload every column, record and
    /// ragged column under its documented id (`radar.positions`,
    /// `boxplot.record.<series id>`, ...), fit the axes from the candidate
    /// columns, and commit the columns, the removal of the previous
    /// document's columns and the chart's config and series in one step.
    /// The previous document's columns are each id under `categorical.`,
    /// `boxplot.` or `radar.` that the replaced series read, of whichever
    /// family, that the new document does not upload again; an id it does
    /// upload again is replaced in place. The ids are therefore the
    /// documented ones for every document opened.
    /// On a chart that shows a monotonic document
    /// (`setMonotonicDocument`), the document replaces the general chart
    /// behind it and the monotonic chart ends with the commit, as
    /// `clearMonotonicDocument` ends it; a failure leaves the monotonic
    /// document shown.
    ///
    /// A failure rejects with an `Error` whose `stage` is `"validate"`
    /// (parse, validation, styles, ids), `"upload"` (a column that the GPU or the memory budget cannot hold, with the `code` and byte fields of
    /// `registerColumnF32`), `"fit"` or `"commit"` (the series checks
    /// against the candidate columns, the chart's revisions, the picker)
    /// and whose message names the stage and the cause. The chart's
    /// config, series, columns, element and data selections, picks and
    /// image are then exactly as they were: nothing reaches the chart
    /// before the commit, which cannot fail. Only a broken internal
    /// invariant after the commit (the monotonic chart or the chart itself
    /// gone) rejects then, with an error that names it as internal and no
    /// `stage`; the new document is shown in that case.
    ///
    /// Memory: the transaction builds a complete candidate column pool, so
    /// at the peak the GPU holds the live pool slab, the new document's
    /// staging (half of it for single-lane columns, plus their transient
    /// expansion buffer) and a candidate slab of the pool's capacity — or a
    /// grown one, twice the capacity or what the surviving columns and the
    /// new document need, when they do not fit. The previous document's
    /// columns take no room in the candidate. After the commit the former
    /// slab stays as the pool's backup when the capacity did not change.
    /// A memory budget that cannot hold the peak refuses the call at the
    /// upload stage with `code` `"budget_exceeded"`.
    ///
    /// JS: `const report = chart.setRadarDocument(doc, { refuse: "any" });`
    #[wasm_bindgen(js_name = setRadarDocument, unchecked_return_type = "FiggyConversionReport")]
    pub fn set_radar_document(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "object")] document: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "FiggyDocumentOptions")] options: Option<
            JsValue,
        >,
    ) -> Result<JsValue, JsValue> {
        self.chart(chart)?.set_radar_document(document, options)
    }

    /// Wait until previously submitted GPU work has finished. Does not
    /// draw. Used to separate an earlier compute submit from the next
    /// render submit when measuring startup. A diagnostic: built with the
    /// `debug-api` feature only (#499).
    #[wasm_bindgen(js_name = waitSubmittedWork, unchecked_return_type = "Promise<void>")]
    #[cfg(feature = "debug-api")]
    pub fn wait_submitted_work(&self) -> js_sys::Promise {
        self.renderer.web_submitted_work()
    }

    /// Resolves once the GPU has finished the work submitted so far, on
    /// every chart of the page. Does not borrow the page (#722): what the
    /// JS `FiggyPage.firstFrameReady` awaits after its draw steps.
    #[wasm_bindgen(js_name = _submittedWork, unchecked_return_type = "Promise<void>")]
    pub fn submitted_work(&self) -> js_sys::Promise {
        self.renderer.web_submitted_work()
    }

    /// One draw step of `firstFrameReady` and `seriesReady` (#722): draw
    /// chart `chart` (again, when `again`, though nothing changed) and
    /// report whether the frame drew every series. While a series'
    /// pipelines still compile in the background its frame leaves it out
    /// (#299); the JS `FiggyPage` awaits `readiness().seriesReady()` between
    /// steps, so no wait holds the page. Throws `internal` when a series is
    /// left out with nothing compiling.
    #[wasm_bindgen(js_name = _drawStep)]
    pub fn draw_step(&mut self, chart: &str, again: bool) -> Result<bool, JsValue> {
        self.chart(chart)?.draw_step(again)
    }

    /// Resolves once every background compile scheduled so far has ended
    /// (#299). It rejects like [`Self::series_ready`] with the first that
    /// failed. It draws nothing.
    ///
    /// JS: `await chart.pipelinesReady();`
    #[wasm_bindgen(js_name = pipelinesReady, unchecked_return_type = "Promise<void>")]
    pub fn pipelines_ready(&self) -> js_sys::Promise {
        self.renderer.web_pipelines_ready()
    }

    /// Whether the last frame drew every series of the chart (#299): false
    /// while a series waits for its pipelines' background compile, which
    /// the frames that follow draw as they resolve.
    #[wasm_bindgen(js_name = frameComplete)]
    pub fn frame_complete(&mut self) -> bool {
        self.renderer.web_frame_complete()
    }

    /// The chart's background pipeline compiles (#299) as an object:
    /// `{ screen: { total, ready, compiling, failed }, all: { … },
    /// frame_complete }`. `screen` counts what the last frame needed, so a
    /// progress bar over it never goes back; `all` grows when a chart first
    /// needs a module compiled on demand. `compiling` counts the waiting
    /// compiles too.
    ///
    /// JS: `const { screen, all, frame_complete } = chart.pipelineStatus();`
    #[wasm_bindgen(js_name = pipelineStatus, unchecked_return_type = "FiggyPipelineStatus")]
    pub fn pipeline_status(&mut self) -> Result<JsValue, JsValue> {
        self.renderer.web_pipeline_status()
    }

    /// Every background compile that failed (#299), in order, as
    /// `[{ label, kind, message }]`. `kind` is `"validation"` or
    /// `"internal"` (the browser's `GPUPipelineError` reason), `"rejected"`
    /// (any other rejection), `"device_lost"` or `"cancelled"`.
    ///
    /// JS: `for (const { label, kind } of chart.pipelineFailures()) …`
    ///
    /// Returns an array of plain objects, not a JSON string.
    #[wasm_bindgen(js_name = pipelineFailures, unchecked_return_type = "FiggyPipelineFailure[]")]
    pub fn pipeline_failures(&mut self) -> Result<js_sys::Array, JsValue> {
        self.renderer.web_pipeline_failures()
    }

    /// A handle on the chart's background pipeline compiles that does not
    /// borrow the chart (#315): see [`FiggyReadiness`]. Its waits leave the
    /// chart free for `pipelineStatus()`, `frame()`, `resize()` and
    /// `free()`; once the chart is freed they reject with a
    /// `"chart disposed"` `Error`. `seriesReady()`, `pipelinesReady()` and
    /// `firstFrameReady()` on the chart keep working as before.
    ///
    /// JS: `const readiness = chart.readiness(); await readiness.pipelinesReady();`

    pub fn readiness(&mut self) -> FiggyReadiness {
        self.renderer.web_readiness()
    }

    /// Process pending pool maintenance and draw only when visual state is
    /// dirty. A clean rAF tick returns before touching the pool or surface.

    pub fn frame(&mut self, chart: &str) -> Result<(), JsValue> {
        self.chart(chart)?.frame()
    }

    /// Set the WebGPU surface clear color used behind the chart panel:
    /// `{ r, g, b, a }` (#499), the colour object `setBackground` takes.
    /// Components are linear 0..1 RGBA floats, each clamped to 0..1; a
    /// non-finite component (NaN, ±Infinity) is read as 0. This is
    /// host/app state: it does not change the chart config. Anything but
    /// a colour object throws `code` `"clear_color"`.
    #[wasm_bindgen(js_name = setClearColor)]
    pub fn set_clear_color(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyColor")] color: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?.set_clear_color(color)
    }

    /// Fits the chart's layout to its labels and titles and applies it
    /// (`Renderer::fit_layout`, #271). It can move the plot's edges, so on
    /// a chart with monotonic series it takes the sources of the chart's
    /// monotonic groups as `resizeMonotonic` does. A chart without
    /// monotonic series takes no argument: `chart.fitLayout()`; its range
    /// links without an exit then get the ones the layout chooses (#357),
    /// written by the frame that finds their GPU gather complete. Without
    /// the `monotonic` feature (#620) `sources` is not read.
    #[wasm_bindgen(js_name = fitLayout)]
    pub fn fit_layout(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_optional_param_type = "FiggyMonotonicSource[]")] sources: Option<
            js_sys::Array,
        >,
    ) -> Result<(), JsValue> {
        self.chart(chart)?.fit_layout(sources)
    }

    /// Resize the swap chain viewport. The chart Config keeps its
    /// document/export `chart_area`; live rendering scales that logical
    /// document into this surface.

    pub fn resize(&mut self, chart: &str, width: u32, height: u32) -> Result<(), JsValue> {
        self.chart(chart)?.resize(width, height)
    }

    /// The shader set this chart compiles (#299): `"basic"` or `"full"`.
    ///
    /// Returns a plain string, not JSON.
    #[wasm_bindgen(js_name = shaderSet, unchecked_return_type = "\"basic\" | \"full\"")]
    pub fn shader_set(&mut self) -> String {
        self.renderer.web_shader_set()
    }

    /// Move this chart to at least the shader set `shaders` (`"basic"` or
    /// `"full"`, #299), as its first chart with an axis break, a
    /// probability axis or polar coordinates would. A chart never goes
    /// back, so `"basic"` and a repeated `"full"` do nothing. Any other
    /// value throws an `Error` that names it.
    #[wasm_bindgen(js_name = requireShaderSet)]
    pub fn require_shader_set(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "\"basic\" | \"full\"")] shaders: JsValue,
    ) -> Result<(), JsValue> {
        self.renderer.web_require_shader_set(shaders)
    }

    /// Register a font (TTF/OTF/TTC bytes) for SSoT `font` family names.
    /// Returns the family names the file declares — use them verbatim in
    /// `content.font` / label styles. Registered fonts win over native
    /// system fonts. A character the chosen face cannot draw falls back
    /// per character to registered fonts (in registration order), then
    /// the bundled Liberation Sans, then, on desktop only, installed
    /// system fonts. Resolution through registered and bundled faces is
    /// therefore identical on web and desktop; installed system fonts
    /// are a desktop-only fallback. Already-drawn text re-rasterizes on
    /// the next `frame()`.
    ///
    /// JS: `chart.registerFont(new Uint8Array(await (await fetch(url)).arrayBuffer()))`
    #[wasm_bindgen(js_name = registerFont)]
    pub fn register_font(&mut self, bytes: &[u8]) -> Result<Vec<String>, JsValue> {
        self.renderer.web_register_font(bytes)
    }

    /// Pool growth on an otherwise out-of-space upload, on by default.
    /// Growth remains bounded by the device storage-binding limit and
    /// the configured renderer memory budget; `false` keeps the pool's
    /// current capacity.
    #[wasm_bindgen(js_name = setPoolAutoGrowth)]
    pub fn set_pool_auto_growth(&mut self, enabled: bool) {
        self.renderer.web_set_pool_auto_growth(enabled)
    }

    /// Read-only accounting. These are requested GPU allocations, not a
    /// driver VRAM measurement; retired bytes remain charged until the
    /// queue completion callback fires.
    ///
    /// Sizes are in bytes.
    #[wasm_bindgen(js_name = gpuMemoryStatus, unchecked_return_type = "FiggyGpuMemoryStatus")]
    pub fn gpu_memory_status(&mut self) -> Result<JsValue, JsValue> {
        self.renderer.web_gpu_memory_status()
    }
    /// Set / change / remove a series' legend label. `'\n'` breaks lines;
    /// unicode sub/superscripts (`₀`, `⁻`, …) map to styled segments;
    /// `$…$` spans are TeX and `\$` is a dollar sign.
    /// Empty string removes the legend row. Returns `true` when the
    /// series exists.
    #[wasm_bindgen(js_name = setSeriesLabel)]
    pub fn set_series_label(
        &mut self,
        chart: &str,
        #[wasm_bindgen(js_name = seriesId)] series_id: &str,
        label: &str,
    ) -> Result<bool, JsValue> {
        self.chart(chart)?.set_series_label(series_id, label)
    }

    /// Unregister a series. Columns stay registered. Auto-managed legends
    /// remove its row; freely edited legends preserve their text and only
    /// synchronize recognized series symbols.
    /// Returns `true` when the series existed.
    #[wasm_bindgen(js_name = removeSeries)]
    pub fn remove_series(
        &mut self,
        chart: &str,
        #[wasm_bindgen(js_name = seriesId)] series_id: &str,
    ) -> Result<bool, JsValue> {
        self.chart(chart)?.remove_series(series_id)
    }

    /// Replace one contour series' levels with axis-native nice levels.
    /// The resulting explicit values remain the series SSoT.
    #[wasm_bindgen(js_name = setContourNiceLevels)]
    pub fn set_contour_nice_levels(
        &mut self,
        chart: &str,
        #[wasm_bindgen(js_name = seriesId)] series_id: &str,
        #[wasm_bindgen(js_name = targetCount)] target_count: usize,
        #[wasm_bindgen(js_name = useColormapColors)] use_colormap_colors: bool,
    ) -> Result<u32, JsValue> {
        self.chart(chart)?
            .set_contour_nice_levels(series_id, target_count, use_colormap_colors)
    }

    /// Report the effective primitive/grid extent currently drawn.
    ///
    /// `{ drawn_count, cols, rows, truncated }`: counts, not pixels.
    #[wasm_bindgen(js_name = seriesDrawInfo, unchecked_return_type = "FiggySeriesDrawInfo")]
    pub fn series_draw_info(
        &mut self,
        chart: &str,
        #[wasm_bindgen(js_name = seriesId)] series_id: &str,
    ) -> Result<JsValue, JsValue> {
        self.chart(chart)?.series_draw_info(series_id)
    }

    /// Begin a chunked upload of a resident column (#499: one object
    /// `{ id, length, encoding, sourceRevision?, maxChunkBytes }`): `length`
    /// values of column `id`, `encoding` `"f32"` (chunks are
    /// `Float32Array`s) or `"f64"` (`Float64Array`s, kept as GPU `(hi, lo)`
    /// pairs). The returned handle takes the chunks (`push`) and installs
    /// the column (`commit(chart)`).
    ///
    /// `sourceRevision` is the revision of the column the upload replaces,
    /// as `columnRevision(id)` reports it, or `null` / absent for an id
    /// that is not registered; anything else throws with `code` `"stale"`,
    /// and so does a commit after the column changed. `maxChunkBytes`
    /// bounds the bytes of each pushed chunk.
    ///
    /// One GPU staging buffer of the column's size (8 bytes per value) is
    /// created here and held until the commit or the cancel; it counts
    /// against the memory budget, and a budget or device that cannot hold
    /// it throws with the codes of `registerColumnF32`. A streamed id or a
    /// reserved id is refused.
    ///
    /// JS: `const up = chart.beginColumnUpload({ id: "x", length: n, encoding: "f64", sourceRevision: chart.columnRevision("x"), maxChunkBytes: 1 << 20 });`
    #[wasm_bindgen(js_name = beginColumnUpload)]
    pub fn begin_column_upload(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "FiggyColumnUpload")] column: JsValue,
    ) -> Result<ColumnUploadHandle, JsValue> {
        self.renderer.web_begin_column_upload(column)
    }

    /// The revision of column `id`: what `beginColumnUpload` takes as
    /// `source_revision`. Every upload of a resident column renews it.
    /// `undefined` for an id that is not registered.
    #[wasm_bindgen(js_name = columnRevision)]
    pub fn column_revision(&mut self, id: &str) -> Option<f64> {
        self.renderer.web_column_revision(id)
    }

    /// Register a new `Float32Array` column. Existing ids are rejected.
    #[wasm_bindgen(js_name = registerColumnF32)]
    pub fn register_column_f32(
        &mut self,
        id: &str,
        data: js_sys::Float32Array,
    ) -> Result<(), JsValue> {
        self.renderer.web_register_column_f32(id, data)
    }

    /// Register a new `Float64Array` column as GPU `(hi, lo)` pairs.
    /// Existing ids are rejected.
    #[wasm_bindgen(js_name = registerColumnF64)]
    pub fn register_column_f64(
        &mut self,
        id: &str,
        data: js_sys::Float64Array,
    ) -> Result<(), JsValue> {
        self.renderer.web_register_column_f64(id, data)
    }

    /// Register many new columns from **one** flat `Float32Array`.
    ///
    /// `data` holds `ids.len()` columns of `values_per_column` values each, in
    /// id order — the memory layout a matrix already has. This is the wasm
    /// counterpart of `Renderer::add_columns`: one staging buffer and one
    /// submit for the whole batch, so a 5000-column grid costs one upload
    /// rather than 5000 (design B.8).
    ///
    /// Nothing is copied: each column is a borrowed slice of `data` written
    /// straight into the staging buffer.
    ///
    /// All-or-nothing. A rejected batch registers no ids and uploads nothing.
    /// Ragged batches are not supported — a matrix is rectangular by
    /// definition, and unequal lengths still work through
    /// `registerColumnF32` one at a time.
    #[wasm_bindgen(js_name = registerColumnsF32)]
    pub fn register_columns_f32(
        &mut self,
        ids: Vec<String>,
        data: js_sys::Float32Array,
        #[wasm_bindgen(js_name = valuesPerColumn)] values_per_column: usize,
    ) -> Result<(), JsValue> {
        self.renderer
            .web_register_columns_f32(ids, data, values_per_column)
    }

    /// Register many new columns from **one** flat `Float64Array`.
    ///
    /// The f64 counterpart of [`Self::register_columns_f32`], and it keeps the
    /// same precision the single-column `registerColumnF64` does: values are
    /// uploaded as the `(hi, lo)` f32 pair, not cast to f32.
    #[wasm_bindgen(js_name = registerColumnsF64)]
    pub fn register_columns_f64(
        &mut self,
        ids: Vec<String>,
        data: js_sys::Float64Array,
        #[wasm_bindgen(js_name = valuesPerColumn)] values_per_column: usize,
    ) -> Result<(), JsValue> {
        self.renderer
            .web_register_columns_f64(ids, data, values_per_column)
    }

    /// Atomically replace an existing column from a `Float32Array`.
    /// Missing ids are rejected; every accepted call performs an upload.
    #[wasm_bindgen(js_name = updateRegisterColumnF32)]
    pub fn update_register_column_f32(
        &mut self,
        id: &str,
        data: js_sys::Float32Array,
    ) -> Result<(), JsValue> {
        self.renderer.web_update_register_column_f32(id, data)
    }

    /// Atomically replace an existing column from a `Float64Array` as
    /// GPU `(hi, lo)` pairs. Every accepted call performs an upload.
    #[wasm_bindgen(js_name = updateRegisterColumnF64)]
    pub fn update_register_column_f64(
        &mut self,
        id: &str,
        data: js_sys::Float64Array,
    ) -> Result<(), JsValue> {
        self.renderer.web_update_register_column_f64(id, data)
    }

    /// Register or replace the box plot record `id` (the schema
    /// `renderer::BOX_PLOT_RECORD`).
    ///
    /// `fields` is an object whose keys are field names and whose values are
    /// `Float32Array`s or `Float64Array`s of one length, one row per box:
    /// `median`, `q1`, `q3`, `whisker_low` and `whisker_high` are required;
    /// `mean`, `sample_count`, `ci_low` and `ci_high` are optional and read as
    /// NaN when absent. A missing box is a row of NaN. The arrays are read in
    /// place and written straight into one batch upload; nothing is copied.
    /// An unknown field, a missing required field or unequal lengths are
    /// errors, and nothing is registered. Records are resident only: a
    /// streamed id, or an id that is a column or a ragged column, is
    /// rejected.
    #[wasm_bindgen(js_name = registerRecord)]
    pub fn register_record(
        &mut self,
        id: &str,
        #[wasm_bindgen(unchecked_param_type = "Record<string, ArrayLike<number>>")] fields: JsValue,
    ) -> Result<(), JsValue> {
        self.renderer.web_register_record(id, fields)
    }

    /// Register or replace the ragged column `id`: `offsets.len() - 1`
    /// groups, group `g` being `values[offsets[g]..offsets[g + 1]]`.
    ///
    /// `offsets` starts at 0, never decreases, holds integers and ends at
    /// `values.len()`; anything else is an error and nothing is registered.
    /// Both arrays upload as `(hi, lo)` pairs in one batch, through the same
    /// borrowed adapters as `registerColumnsF64`. Resident only, as
    /// `registerRecord`.
    #[wasm_bindgen(js_name = registerRagged)]
    pub fn register_ragged(
        &mut self,
        id: &str,
        values: js_sys::Float64Array,
        offsets: js_sys::Float64Array,
    ) -> Result<(), JsValue> {
        self.renderer.web_register_ragged(id, values, offsets)
    }

    /// Register or replace the triangle index column `id` (#210): three
    /// vertex indices per triangle, triangle `t` being the vertices
    /// `indices[3t]`, `indices[3t + 1]` and `indices[3t + 2]`.
    ///
    /// `indices` is a `Uint32Array` whose length is a non-zero multiple of 3;
    /// anything else is an error and nothing is registered. wasm-bindgen
    /// copies the JS array into wasm memory for the call; that call-scoped
    /// copy is uploaded and dropped when the call returns, and every index up
    /// to `u32::MAX` reaches the GPU exactly. Resident only, as
    /// `registerRecord`.
    #[wasm_bindgen(js_name = registerTriangles)]
    pub fn register_triangles(
        &mut self,
        id: &str,
        indices: js_sys::Uint32Array,
    ) -> Result<(), JsValue> {
        self.renderer.web_register_triangles(id, indices)
    }

    /// Unregister the triangle index column `id` and free its GPU memory.
    /// Returns `true` when it existed.
    #[wasm_bindgen(js_name = removeTriangles)]
    pub fn remove_triangles(&mut self, id: &str) -> Result<bool, JsValue> {
        self.renderer.web_remove_triangles(id)
    }

    /// Register or replace the tree column `id` (#646): one row per node,
    /// in pre-order (every node before its children, a subtree's rows
    /// contiguous), each the row of its parent or `0xFFFFFFFF` (`u32::MAX`)
    /// for a root. A tree series names this column in its leaf-axis slot.
    ///
    /// Parents out of pre-order, an empty array or a first row that is not
    /// a root are errors and nothing is registered. wasm-bindgen copies the
    /// JS array into wasm memory for the call; the renderer reads it once
    /// while it lays the tree out and drops it when the call returns.
    /// Resident only, as `registerRecord`.
    #[wasm_bindgen(js_name = registerTree)]
    pub fn register_tree(&mut self, id: &str, parents: js_sys::Uint32Array) -> Result<(), JsValue> {
        self.renderer.web_register_tree(id, parents)
    }

    /// Unregister the tree column `id` and free its GPU memory. Returns
    /// `true` when it existed.
    #[wasm_bindgen(js_name = removeTree)]
    pub fn remove_tree(&mut self, id: &str) -> Result<bool, JsValue> {
        self.renderer.web_remove_tree(id)
    }

    /// Register or replace the flow column `id` (#678, #677): one row per
    /// link, its source node `from[i]`, its target node `to[i]` and its
    /// `weight[i]` (finite, not negative). A Sankey or chord diagram's
    /// node and link series name this column in their `flow`.
    ///
    /// Arrays of different lengths, an empty array or a bad weight are
    /// errors and nothing is registered. wasm-bindgen copies the JS arrays
    /// into wasm memory for the call; the renderer reads them once while
    /// it lays the links out and drops them when the call returns.
    /// Resident only, as `registerRecord`.
    #[wasm_bindgen(js_name = registerFlow)]
    pub fn register_flow(
        &mut self,
        id: &str,
        from: js_sys::Uint32Array,
        to: js_sys::Uint32Array,
        weight: js_sys::Float64Array,
    ) -> Result<(), JsValue> {
        self.renderer.web_register_flow(id, from, to, weight)
    }

    /// Unregister the flow column `id` and free its GPU memory. Returns
    /// `true` when it existed.
    #[wasm_bindgen(js_name = removeFlow)]
    pub fn remove_flow(&mut self, id: &str) -> Result<bool, JsValue> {
        self.renderer.web_remove_flow(id)
    }

    /// Register or replace the fish column `id` (#674): one row per clone,
    /// in pre-order (every clone before its descendants), each row
    /// `times + 1` values: the row of its parent or `0xFFFFFFFF`
    /// (`u32::MAX`) for a root, then the clone's fraction (its descendants
    /// included) at each time. A fish series names this column as its
    /// `y_column` and a column of the `times` times as its `x_column`.
    ///
    /// Rows out of pre-order, a fraction that is not finite and
    /// non-negative, children that sum to more than their parent, fewer
    /// than two times or a length that is not a multiple of `times + 1` are
    /// errors and nothing is registered. The renderer reads the array once
    /// while it lays the clones out; the GPU record is its only copy.
    /// Resident only, as `registerRecord`.
    #[wasm_bindgen(js_name = registerFish)]
    pub fn register_fish(
        &mut self,
        id: &str,
        rows: js_sys::Float64Array,
        times: u32,
    ) -> Result<(), JsValue> {
        self.renderer.web_register_fish(id, rows, times)
    }

    /// Unregister the fish column `id` and free its GPU memory. Returns
    /// `true` when it existed.
    #[wasm_bindgen(js_name = removeFish)]
    pub fn remove_fish(&mut self, id: &str) -> Result<bool, JsValue> {
        self.renderer.web_remove_fish(id)
    }

    /// Register or replace the row set `id` (#651): the rows a series
    /// highlights when its `highlight_rows` names `id`, in any order,
    /// duplicates allowed. The `Uint32Array` is read in place, value by
    /// value, into the upload; nothing is copied into wasm memory. Every
    /// chart whose series reads `id` redraws. A row set is a page column:
    /// the id must not name another column.
    #[wasm_bindgen(js_name = upsertRowSet)]
    pub fn upsert_row_set(&mut self, id: &str, rows: js_sys::Uint32Array) -> Result<(), JsValue> {
        self.renderer.web_upsert_row_set(id, rows)
    }

    /// Unregister the row set `id` and free its GPU memory; a series that
    /// names it draws no highlight. Returns `true` when it existed.
    #[wasm_bindgen(js_name = removeRowSet)]
    pub fn remove_row_set(&mut self, id: &str) -> Result<bool, JsValue> {
        self.renderer.web_remove_row_set(id)
    }

    /// Unregister a page column (#722). Every series of every chart that
    /// reads it is removed too, so no chart can point at freed data.
    /// Auto-managed legends remove the corresponding rows; freely edited
    /// legends preserve their text and only synchronize recognized series
    /// symbols. A shown monotonic chart's document is edited through its
    /// editor (#468); a hidden general chart's legend follows its own
    /// cascade. Nothing changes when the removal fails.
    /// Returns `true` when the column existed.
    #[wasm_bindgen(js_name = removeColumn)]
    pub fn remove_column(&mut self, id: &str) -> Result<bool, JsValue> {
        self.remove_page_column(id)
    }

    /// Unregister several page columns in one step (#794), with
    /// `removeColumn`'s cascade and legend edits: the renderer plans the
    /// pool once and visits each chart once, where one `removeColumn` per
    /// id repeats that work for every id. An id twice, a record member or a
    /// streamed source refuses the whole call and nothing changes; an id
    /// that is not registered is skipped. Returns how many were removed.
    #[wasm_bindgen(js_name = removeColumns)]
    pub fn remove_columns(&mut self, ids: Vec<String>) -> Result<u32, JsValue> {
        let mut refs: Vec<&str> = Vec::new();
        refs.try_reserve_exact(ids.len()).map_err(js_err)?;
        refs.extend(ids.iter().map(String::as_str));
        let removed = self.remove_page_columns(&refs)?;
        u32::try_from(removed).map_err(js_err)
    }

    /// Load the bundled demo (sine + RC charge curves) — lets a frontend
    /// see a real chart without wiring data first. Repeated calls replace
    /// the demo registrations and keep the same series declarations. A
    /// diagnostic: built with the `debug-api` feature only (#499).
    #[wasm_bindgen(js_name = loadDemo)]
    #[cfg(feature = "debug-api")]
    pub fn load_demo(&mut self, chart: &str) -> Result<(), JsValue> {
        self.chart(chart)?.load_demo()
    }

    /// Begin a column transaction (#334): several columns uploaded in
    /// chunks and, optionally, the chart's next Config and Series, installed
    /// together by one `commit(chart)` or not at all. `max_chunk_bytes`
    /// bounds the bytes of each pushed chunk. Nothing is allocated until a
    /// column is staged. See `ColumnTransaction`.
    ///
    /// JS:
    /// ```js
    /// const tx = chart.beginColumnsTransaction(1 << 20);
    /// tx.stage(chart, { id: "x", length: n, encoding: "f64", sourceRevision: chart.columnRevision("x") });
    /// tx.stage(chart, { id: "y", length: n, encoding: "f64", sourceRevision: chart.columnRevision("y") });
    /// tx.push("x", 0, xs);
    /// tx.push("y", 0, ys);
    /// tx.setState(config, series);
    /// tx.commit(chart);
    /// ```
    #[wasm_bindgen(js_name = beginColumnsTransaction)]
    pub fn begin_columns_transaction(
        &mut self,
        chart: &str,
        #[wasm_bindgen(js_name = maxChunkBytes)] max_chunk_bytes: f64,
    ) -> Result<ColumnTransaction, JsValue> {
        self.chart(chart)?
            .begin_columns_transaction(max_chunk_bytes)
    }

    /// Fit the x axis to a column's range with proportional padding.
    #[wasm_bindgen(js_name = autoFitX)]
    pub fn auto_fit_x(&mut self, chart: &str, column: &str, padding: f64) -> Result<(), JsValue> {
        self.chart(chart)?.auto_fit_x(column, padding)
    }

    #[wasm_bindgen(js_name = autoFitY)]
    pub fn auto_fit_y(&mut self, chart: &str, column: &str, padding: f64) -> Result<(), JsValue> {
        self.chart(chart)?.auto_fit_y(column, padding)
    }

    /// Fit overlay layer `layer`'s Y axis to a column's cached statistics
    /// with proportional padding, the overlay counterpart of `autoFitY`.
    /// With the overlay's `link_y` on it fits the chart's Y axes it
    /// follows. A layer index past the overlay list is an error.
    /// JS: `chart.autoFitOverlayY(0, "pressure", 0.05)`
    #[wasm_bindgen(js_name = autoFitOverlayY)]
    pub fn auto_fit_overlay_y(
        &mut self,
        chart: &str,
        layer: usize,
        column: &str,
        padding: f64,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .auto_fit_overlay_y(layer, column, padding)
    }

    /// Fit overlay layer `layer`'s own X axis (`OverlayLayer::x_axis`) to a
    /// column's cached statistics with proportional padding, the X
    /// counterpart of `autoFitOverlayY`. With the overlay's `link_x` on
    /// it fits the chart's X axes it follows. A layer index past the
    /// overlay list is an error.
    /// JS: `chart.autoFitOverlayX(0, "time_b", 0.05)`
    #[wasm_bindgen(js_name = autoFitOverlayX)]
    pub fn auto_fit_overlay_x(
        &mut self,
        chart: &str,
        layer: usize,
        column: &str,
        padding: f64,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .auto_fit_overlay_x(layer, column, padding)
    }

    /// Fit subplot `index`'s X (`axis = "x"`) or Y (`axis = "y"`) axis to
    /// the union of the given columns' cached statistics with
    /// proportional padding. A linked axis moves its whole link group.
    /// An index past the subplot list or another axis name is an error.
    /// JS: `chart.autoFitSubplot(0, "y", ["flow"], 0.05)`
    #[wasm_bindgen(js_name = autoFitSubplot)]
    pub fn auto_fit_subplot(
        &mut self,
        chart: &str,
        index: usize,
        axis: &str,
        columns: Vec<String>,
        padding: f64,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .auto_fit_subplot(index, axis, columns, padding)
    }

    /// Fit every axis the chart's series use to their registered columns,
    /// in one call (`Renderer::fit_ranges`, #297): the x and y axes of the
    /// base chart, of each overlay and of each subplot and its overlays,
    /// and the z axis of a 3D chart, from the columns' cached statistics
    /// with 5% padding. A chart starts at a `0..1` placeholder range; this
    /// is the call for a first plot. Synchronous, and independent of the
    /// active layer. A layer without series keeps its ranges. A fitted
    /// linear axis keeps an explicit label format such as `Percent` with
    /// its digits; `Decimal` and `Power` become `Auto` (#417). Then the
    /// scale of every auto-scaled vector series is fitted to the spacing
    /// of its arrows and its `auto_scale` flag consumed (#357), so the
    /// stored series say how long the arrows draw. Then each range link
    /// without an exit gets the one the layout chooses (#357), written by
    /// the frame that finds its GPU gather complete. A streamed source and a
    /// monotonic chart are refused, and a refusal changes nothing. A
    /// browser cannot wait for a readback here, so a stacked category-bar
    /// group keeps the bound of its columns' statistics (the sum of each
    /// series' extremes); `autoFitAll` fits it to the actual stacks
    /// (#466). Error bars take their statistics bound the same way (the
    /// values' span widened by the largest error on each side, #1039).
    /// `autoFitAll(padding)` instead measures the active layer's drawn
    /// extents (error bar ends included) on the GPU.
    /// JS: `chart.fitRanges()`
    #[wasm_bindgen(js_name = fitRanges)]
    pub fn fit_ranges(&mut self, chart: &str) -> Result<(), JsValue> {
        self.chart(chart)?.fit_ranges()
    }

    /// Fit a candidate config without installing it (#312): `config`
    /// is a whole `Config` (what `getConfig` returns, edited); the result
    /// is that config object with the ranges of every layer, link and
    /// subplot fitted from the resident columns' statistics by the same
    /// code as `fitRanges` (`Renderer::fit_config`), with `padding` (the
    /// fraction of the data span left on each side, finite and at least 0)
    /// instead of the fixed 5%. The fit uses this chart's registered
    /// series. The installed chart, its view and its columns are
    /// untouched; install the result with `setConfig`.
    ///
    /// Refused (an exception, nothing changes): a value that is not a
    /// `Config`, a negative or non-finite padding, a candidate whose
    /// overlays, subplots or line offsets name a series this chart has not
    /// registered (`LayerSeriesUnknown`) or break their rules, a series
    /// whose column is not registered or is streamed (rule 8), and a
    /// monotonic chart. The call is synchronous, so the columns and series
    /// it reads cannot change while it runs.
    /// JS: `const fitted = chart.fitConfig(cfg, 0.05);`
    #[wasm_bindgen(js_name = fitConfig, unchecked_return_type = "FiggyConfig")]
    pub fn fit_config(
        &mut self,
        chart: &str,
        #[wasm_bindgen(js_name = config, unchecked_param_type = "FiggyConfig")]
        config_json: JsValue,
        padding: f64,
    ) -> Result<JsValue, JsValue> {
        self.chart(chart)?.fit_config(config_json, padding)
    }

    /// `fitConfig` that moves only Y axes (#312): every X axis of the
    /// candidate (`bottom_x`, `top_x`, each overlay's `x_axis`, the same in
    /// each subplot) comes back exactly as given, ticks and label format
    /// included; the Y axes (`left_y`, `right_y` — the z axis of a 3D
    /// chart —, overlay `y_axis` and parallel axes) are fitted. An axis no
    /// fit moves (categorical, ternary) keeps its range. The config has no
    /// "manual range" flag: a host that holds a Y range by hand restores it
    /// in the result. Same refusals as `fitConfig`.
    /// JS: `chart.fitYAxesConfig(cfg, 0.05)`
    #[wasm_bindgen(js_name = fitYAxesConfig, unchecked_return_type = "FiggyConfig")]
    pub fn fit_y_axes_config(
        &mut self,
        chart: &str,
        #[wasm_bindgen(js_name = config, unchecked_param_type = "FiggyConfig")]
        config_json: JsValue,
        padding: f64,
    ) -> Result<JsValue, JsValue> {
        self.chart(chart)?.fit_y_axes_config(config_json, padding)
    }

    /// `fitConfig` for one layer's chosen axes (#334,
    /// `Renderer::fit_config_scoped`): the candidate comes back with only
    /// the axes `scope` selects fitted, every other axis exactly as
    /// given. `scope` is `{ "layer": <layer>, "axes": ["x", "y",
    /// "z"], "linked": "group" | "target", "keep": [{ "layer": <layer>,
    /// "axis": "x" | "y" | "z" }] }`, a layer written as for
    /// `setActiveLayer` (`"Base"`, `{"Overlay":0}`, `{"Subplot":1}`,
    /// `{"SubplotOverlay":[1,0]}`). `"z"` is a 3D chart's z axis (its
    /// `right_y`); on a parallel chart the parallel axes are `"y"`. A
    /// moved axis that is linked moves its link group. `linked` (default
    /// `"group"`) reads every series drawn against a linked axis' group,
    /// or with `"target"` only those drawn in the target's panel (the
    /// parent chart or one subplot, its overlays included; the group still
    /// shares the range). `keep` (default none) names axes that hold their
    /// range, and every axis linked to one holds too. Statistics only:
    /// error bars take their statistics bound, as in `fitRanges` (#1039);
    /// heatmap cell half-widths and arrow tips are not included
    /// (`autoFitAll` measures drawn extents). The installed
    /// chart is untouched.
    ///
    /// Refused (an exception, nothing changes): the refusals of
    /// `fitConfig`, a scope that is not this JSON (an unknown field, axis
    /// name or `linked` value), and a `layer` or `keep` layer naming an
    /// overlay or subplot the candidate does not have (code
    /// `FitScopeLayer`).
    /// JS: `chart.fitConfigScoped(cfg, { layer: "Base", axes: ["x"], linked: "target" }, 0.05)`
    #[wasm_bindgen(js_name = fitConfigScoped, unchecked_return_type = "FiggyConfig")]
    pub fn fit_config_scoped(
        &mut self,
        chart: &str,
        #[wasm_bindgen(js_name = config, unchecked_param_type = "FiggyConfig")]
        config_json: JsValue,
        #[wasm_bindgen(js_name = scope, unchecked_param_type = "FiggyFitScope")]
        scope_json: JsValue,
        padding: f64,
    ) -> Result<JsValue, JsValue> {
        self.chart(chart)?
            .fit_config_scoped(config_json, scope_json, padding)
    }

    /// Fit series `series_id`'s point size map domain to its size column's
    /// native extent, from the column's cached statistics
    /// (`PointSizeMap::fit_domain`, #312): only that series' `domain_min`
    /// and `domain_max` change, and no column is read back. Refused
    /// (an exception, the style unchanged): an unknown series, a series
    /// without `point_size_map`, a streamed or unregistered size column,
    /// and an extent that is empty, non-finite or a single value.
    /// JS: `chart.fitPointSizeDomain("bubbles")`
    #[wasm_bindgen(js_name = fitPointSizeDomain)]
    pub fn fit_point_size_domain(
        &mut self,
        chart: &str,
        #[wasm_bindgen(js_name = seriesId)] series_id: &str,
    ) -> Result<(), JsValue> {
        self.chart(chart)?.fit_point_size_domain(series_id)
    }

    /// Fit vector series `series_id`'s scale so the longest vector its U/V
    /// columns' extents allow draws `target` long
    /// (`VectorStyle::fit_scale`, #312): logical pixels for a `Pixels`
    /// scale, data units for a `Data` scale. Point and grid components
    /// both fit (a grid from the union of its columns' statistics), and a
    /// point field drawn in 3D fits its `w` column too
    /// (`fit_scale_3d`). Only that series' scale value changes, and no
    /// column is read back. Refused (an exception, the style unchanged):
    /// an unknown or non-vector series, a `target` that is not finite and
    /// positive, a streamed or unregistered component column, and
    /// components whose extent is empty, non-finite or all zero.
    /// JS: `chart.fitVectorScale("wind", 24)`
    #[wasm_bindgen(js_name = fitVectorScale)]
    pub fn fit_vector_scale(
        &mut self,
        chart: &str,
        #[wasm_bindgen(js_name = seriesId)] series_id: &str,
        target: f64,
    ) -> Result<(), JsValue> {
        self.chart(chart)?.fit_vector_scale(series_id, target)
    }

    /// Fit the shared z axis to every column the colourbar maps: matrix
    /// value columns, scatter `point_color_map` columns, vector colour
    /// maps and streamline colour columns. A chart without a colourbar is left unchanged.
    #[wasm_bindgen(js_name = autoFitColorbar)]
    pub fn auto_fit_colorbar(&mut self, chart: &str, padding: f64) -> Result<(), JsValue> {
        self.chart(chart)?.auto_fit_colorbar(padding)
    }

    /// Set the title text and grow its band if needed. Like every text
    /// setter (`setXTitle`, `setYTitle`, `setColorbarTitle`, and the
    /// labels of `add_line_series` and `setSeriesLabel`), it reads the
    /// text as matplotlib reads a label: `$…$`, `\(…\)` and `$$…$$` spans
    /// are TeX, `\$` is a dollar sign, and text whose TeX does not parse is
    /// shown as written. For a text-only edit that keeps the exact margin,
    /// use `getConfig` / `setConfig` and change only `chart_title.text`.
    #[wasm_bindgen(js_name = setTitle)]
    pub fn set_title(&mut self, chart: &str, text: &str) -> Result<(), JsValue> {
        self.chart(chart)?.set_title(text)
    }

    /// Set the bottom x axis title, a label with `$…$` spans as TeX.
    #[wasm_bindgen(js_name = setXTitle)]
    pub fn set_x_title(&mut self, chart: &str, text: &str) -> Result<(), JsValue> {
        self.chart(chart)?.set_x_title(text)
    }

    /// Set the left y axis title, a label with `$…$` spans as TeX.
    #[wasm_bindgen(js_name = setYTitle)]
    pub fn set_y_title(&mut self, chart: &str, text: &str) -> Result<(), JsValue> {
        self.chart(chart)?.set_y_title(text)
    }

    /// Set the colourbar title text, a label with `$…$` spans as TeX, and
    /// make it visible. An empty string
    /// hides it. The full rich-text/title offsets remain available through
    /// `setColorbarAxis` or the chart Config SSoT.
    #[wasm_bindgen(js_name = setColorbarTitle)]
    pub fn set_colorbar_title(&mut self, chart: &str, text: &str) -> Result<(), JsValue> {
        self.chart(chart)?.set_colorbar_title(text)
    }

    /// Replace the colourbar's z-axis options as one SSoT value. This is
    /// the focused edit boundary for tick direction/style/length, value
    /// direction, tick-label style/offsets, and title options.
    #[wasm_bindgen(js_name = setColorbarAxis)]
    pub fn set_colorbar_axis(
        &mut self,
        chart: &str,
        #[wasm_bindgen(js_name = axis, unchecked_param_type = "FiggyAxisOptions")] json: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?.set_colorbar_axis(json)
    }

    /// Apply an axis frame preset to all four axes and every overlay's own
    /// axes (decoration-only).
    #[wasm_bindgen(js_name = applyAxisPreset)]
    pub fn apply_axis_preset(&mut self, chart: &str, preset: AxisPreset) -> Result<(), JsValue> {
        self.chart(chart)?.apply_axis_preset(preset)
    }

    /// Switch the series color rotation: applies the palette to the chart
    /// (`Config::apply_palette`, #357), so series `i` takes the cycle's
    /// colour `i` in every palette-coloured part (a field, an image, an
    /// energy-level or a Feynman diagram keeps its colours), rebuilds the
    /// GPU styles, and redraws the legend symbols of the base chart, its
    /// overlays and its subplots. Later `add_*_series` calls continue the
    /// cycle.
    #[wasm_bindgen(js_name = applyColorCycle)]
    pub fn apply_color_cycle(&mut self, chart: &str, cycle: ColorCycle) -> Result<(), JsValue> {
        self.chart(chart)?.apply_color_cycle(cycle)
    }

    /// The publication look of a 3D chart (#564,
    /// `Config::apply_publication_3d`): the depth cue, outlines and ambient
    /// occlusion at their defaults on the chart and each 3D subplot, and a
    /// matte material at gloss 0.15 on every surface, molecule and cartoon
    /// series, their other style fields kept. Rebuilds the GPU styles.
    /// Returns whether a 3D view was lit; a flat chart's view is left as it
    /// is.
    #[wasm_bindgen(js_name = applyPublication3d)]
    pub fn apply_publication_3d(&mut self, chart: &str) -> Result<bool, JsValue> {
        self.chart(chart)?.apply_publication_3d()
    }

    /// Explicitly rebuild the auto legend from `SeriesConfig.label`: every
    /// auto legend row from the series' label; a series without one gets no
    /// row.
    #[wasm_bindgen(js_name = resetLegendFromSeriesLabels)]
    pub fn reset_legend_from_series_labels(&mut self, chart: &str) -> Result<(), JsValue> {
        self.chart(chart)?.reset_legend_from_series_labels()
    }

    /// The drawn annotations of the current frame as JSON: `index`, `id`,
    /// `kind`, the selection box `rect` and its `handles` in physical
    /// canvas pixels, and `selected`. Items the raster skipped are
    /// absent here and listed by `annotationWarnings`.
    ///
    #[wasm_bindgen(unchecked_return_type = "FiggyDrawnAnnotation[]")]
    pub fn annotations(&mut self, chart: &str) -> Result<JsValue, JsValue> {
        self.chart(chart)?.annotations()
    }

    /// The id of the topmost drawn annotation under a point (#499), or
    /// `undefined`. An item the document gives no id is reported as `""`,
    /// which the id methods refuse: give it an id through `setConfig`.
    ///
    /// `x`, `y` are physical canvas pixels (the canvas's `width`/`height`
    /// space, not CSS pixels).
    #[wasm_bindgen(js_name = hitAnnotation)]
    pub fn hit_annotation(
        &mut self,
        chart: &str,
        x: f32,
        y: f32,
    ) -> Result<Option<String>, JsValue> {
        self.chart(chart)?.hit_annotation(x, y)
    }

    /// Select the annotation `id` names (its box and handles are drawn on
    /// the overlay), or none with `undefined` / `null`. Selecting an
    /// annotation clears the decoration selection; selecting a decoration
    /// with `onPress` clears this. An id that names no annotation throws
    /// `code` `"not_found"` and changes nothing.
    #[wasm_bindgen(js_name = selectAnnotation)]
    pub fn select_annotation(&mut self, chart: &str, id: Option<String>) -> Result<(), JsValue> {
        self.chart(chart)?.select_annotation(id)
    }

    /// The id of the selected annotation, or `undefined`.
    #[wasm_bindgen(js_name = selectedAnnotation)]
    pub fn selected_annotation(&mut self, chart: &str) -> Result<Option<String>, JsValue> {
        self.chart(chart)?.selected_annotation()
    }

    /// The `id` of every annotation, in drawing order, as an array of
    /// strings: `""` for an item without one (#315). An id is the host's
    /// label (`Annotation.id`), kept by every edit and by serialization,
    /// so it survives reordering and removal of other items. Every
    /// annotation method takes it (#499).
    ///
    /// JS: `const ids = chart.annotationIds(); // ["peak", "", "note-1"]`
    #[wasm_bindgen(js_name = annotationIds, unchecked_return_type = "string[]")]
    pub fn annotation_ids(&mut self, chart: &str) -> Result<js_sys::Array, JsValue> {
        self.chart(chart)?.annotation_ids()
    }

    /// The compass name (`"W"`, `"E"`, ...) of annotation `id`'s handle
    /// under a point, or none. Only the handles `annotations` lists are
    /// live: a span's two edges, a line's two value handles, an arrow's
    /// two endpoints.
    ///
    /// `x`, `y` are physical canvas pixels. Returns a plain string, not JSON.
    #[wasm_bindgen(js_name = annotationHandle)]
    pub fn annotation_handle(
        &mut self,
        chart: &str,
        id: &str,
        x: f32,
        y: f32,
    ) -> Result<Option<String>, JsValue> {
        self.chart(chart)?.annotation_handle(id, x, y)
    }

    /// The vertex handle (`"v<i>"`) of polygon annotation `id` under a
    /// point, or none: a polygon's handles are its vertices.
    ///
    /// `x`, `y` are physical canvas pixels. Returns a plain string, not JSON.
    #[wasm_bindgen(js_name = annotationVertex)]
    pub fn annotation_vertex(
        &mut self,
        chart: &str,
        id: &str,
        x: f32,
        y: f32,
    ) -> Result<Option<String>, JsValue> {
        self.chart(chart)?.annotation_vertex(id, x, y)
    }

    /// Move annotation `id`, or one of its handles, by a pointer delta in
    /// physical canvas pixels. The delta is converted back into the
    /// item's anchors through the frame's anchor space and written to
    /// the config; a move that would leave the plot or panel is rejected
    /// and returns `false`. A handle is a compass name (`"W"`, `"NE"`, ...)
    /// or a polygon vertex (`"v3"`).
    #[wasm_bindgen(js_name = dragAnnotation)]
    pub fn drag_annotation(
        &mut self,
        chart: &str,
        id: &str,
        dx: f32,
        dy: f32,
        handle: Option<String>,
    ) -> Result<bool, JsValue> {
        self.chart(chart)?.drag_annotation(id, dx, dy, handle)
    }

    /// Append an `Annotation` (an object, the shape `getConfig` holds) and
    /// return its id (#499). An item without an `id` takes the first free
    /// `"annotation-<n>"`; an id another annotation has throws `code`
    /// `"duplicate_id"` and changes nothing.
    #[wasm_bindgen(js_name = addAnnotation)]
    pub fn add_annotation(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyAnnotation")] item: JsValue,
    ) -> Result<String, JsValue> {
        self.chart(chart)?.add_annotation(item)
    }

    /// Append a text note at the plot's `corner` (a `NoteAlign` name:
    /// `"TopLeft"`, `"Top"`, ..., `"BottomRight"`), its block inside the
    /// plot, and return its id (#258, #499: the first free
    /// `"annotation-<n>"`). `text` is a `RichText` object, the shape
    /// `getConfig` holds; the note owns it, such as the unit of the
    /// chart's values. It is an ordinary text annotation: move, hide or
    /// edit it as one.
    /// JS: `const id = chart.addCornerNote(text, "BottomRight");`
    #[wasm_bindgen(js_name = addCornerNote)]
    pub fn add_corner_note(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyRichText")] text: JsValue,
        #[wasm_bindgen(unchecked_param_type = "FiggyNoteAlign")] corner: &str,
    ) -> Result<String, JsValue> {
        self.chart(chart)?.add_corner_note(text, corner)
    }

    /// Replace annotation `id` with an `Annotation` object (#499). The
    /// item keeps `id` when it has none; an id another annotation has
    /// throws `code` `"duplicate_id"`. An unknown `id` throws
    /// `"not_found"`. Nothing changes on a refusal.
    #[wasm_bindgen(js_name = setAnnotation)]
    pub fn set_annotation(
        &mut self,
        chart: &str,
        id: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyAnnotation")] item: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?.set_annotation(id, item)
    }

    /// Remove annotation `id`; the selection follows or clears. An unknown
    /// `id` throws `code` `"not_found"`.
    #[wasm_bindgen(js_name = removeAnnotation)]
    pub fn remove_annotation(&mut self, chart: &str, id: &str) -> Result<(), JsValue> {
        self.chart(chart)?.remove_annotation(id)
    }

    /// Show or hide the whole annotation layer. Hiding skips the two
    /// composite draws and re-rasterizes nothing.
    #[wasm_bindgen(js_name = setAnnotationsVisible)]
    pub fn set_annotations_visible(&mut self, chart: &str, visible: bool) -> Result<(), JsValue> {
        self.chart(chart)?.set_annotations_visible(visible)
    }

    /// The anchor (`Anchor` JSON) at a point in physical canvas pixels,
    /// as `"Data"` or `"Ratio"`, for placing a new text box or arrow
    /// where the user clicked. `null` when the point has no data
    /// position (outside a log axis, or the chart has no value axes).
    ///
    #[wasm_bindgen(js_name = pointerToAnchor, unchecked_return_type = "FiggyAnchor | null")]
    pub fn pointer_to_anchor(
        &mut self,
        chart: &str,
        x: f32,
        y: f32,
        kind: &str,
    ) -> Result<JsValue, JsValue> {
        self.chart(chart)?.pointer_to_anchor(x, y, kind)
    }

    /// Annotations the current raster skipped, as `[{id, index, reason}]`
    /// with `reason` one of `NonFinite`, `NoValueAxis`, `OutOfRange`,
    /// `EmptyText`.
    ///
    #[wasm_bindgen(js_name = annotationWarnings, unchecked_return_type = "FiggyAnnotationWarning[]")]
    pub fn annotation_warnings(&mut self, chart: &str) -> Result<JsValue, JsValue> {
        self.chart(chart)?.annotation_warnings()
    }

    /// Renderer-measured decoration bounds in physical canvas pixels.
    /// An `"annotation_<n>"` id that `hitTest` reports resolves to the
    /// drawn item's selection box.
    ///
    /// `{ rect: [x, y, width, height], handles: [[x, y, width, height], …] }`.
    #[wasm_bindgen(js_name = decorationBounds, unchecked_return_type = "FiggyDecorationBounds")]
    pub fn decoration_bounds(&mut self, chart: &str, target: &str) -> Result<JsValue, JsValue> {
        self.chart(chart)?.decoration_bounds(target)
    }

    /// Place subplot `index`'s frame at `(x, y)` with `width` x `height`, in
    /// document pixels (the coordinates of `getConfig`'s `chart_area`s):
    /// anywhere, inside the parent chart (an inset), over another panel or
    /// beside every one. The subplot's plot must fit in the frame; an error
    /// leaves the document unchanged. A pointer drag on the frame does the
    /// same on the base layer. The insets nested in this subplot's plot
    /// move with it, and an inset follows later moves and resizes of the
    /// plot it is nested in from where it was put (#392).
    /// `area` is `{ x, y, width, height }` (#499), whole document pixels,
    /// the shape `subplotArea` returns.
    /// JS: `chart.setSubplotArea(0, { x: 120, y: 80, width: 320, height: 240 });`
    #[wasm_bindgen(js_name = setSubplotArea)]
    pub fn set_subplot_area(
        &mut self,
        chart: &str,
        index: usize,
        #[wasm_bindgen(unchecked_param_type = "FiggyRect")] area: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?.set_subplot_area(index, area)
    }

    /// Subplot `index`'s frame as `{ x, y, width, height }` in document
    /// pixels, the shape `setSubplotArea` takes.
    #[wasm_bindgen(js_name = subplotArea, unchecked_return_type = "FiggyRect")]
    pub fn subplot_area(&mut self, chart: &str, index: usize) -> Result<JsValue, JsValue> {
        self.chart(chart)?.subplot_area(index)
    }

    /// Fill the chart area with a colour under everything the chart draws
    /// (`{ r, g, b, a }`, components `0..=1`), or leave it transparent
    /// (`null`) so the page or the export's clear colour shows through
    /// (#265). `setClearColor` takes the same colour object for the
    /// surface behind the document.
    #[wasm_bindgen(js_name = setBackground)]
    pub fn set_background(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyColor | null")] color: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?.set_background(color)
    }

    /// Apply the theme family `name` (#291, #295, #527, #530: `gallery`,
    /// `cool-slate`, `midnight`, `warm-paper`, `dashboard` or
    /// `dashboard-dark`, as
    /// [`Self::theme_names`] lists them) to
    /// the whole document: the chart, its overlays, every subplot and the
    /// series drawn there, then fit the layout to the theme's text sizes,
    /// as Rust's `Chart::apply_theme` does. The chart and every subplot
    /// take the family's member for their own kind, so subplots of other
    /// kinds take it too (`Theme::apply_named`). Ranges, text, annotations,
    /// the layer structure and the selection stay. A name that is not a
    /// family (`code` `"theme_unknown_name"`, with the family `names`)
    /// changes nothing and errors. A chart with monotonic series keeps its
    /// layout (#271): `fitLayout`, which takes the groups' sources, fits
    /// it. [`Self::apply_theme_to`] chooses the subplots.
    #[wasm_bindgen(js_name = applyTheme)]
    pub fn apply_theme(&mut self, chart: &str, name: &str) -> Result<(), JsValue> {
        self.chart(chart)?.apply_theme(name)
    }

    /// [`Self::apply_theme`] to the charts `scope` names, as Rust's
    /// `Chart::apply_theme_to` takes a `ThemeScope`: `"all"` (the base chart
    /// and every subplot, also when `scope` is omitted), `"base"` (the base
    /// chart alone), an array of indices (those subplots alone, `[0, 2]`)
    /// or an array holding `"base"` (the base chart and those subplots,
    /// `["base", 0]`). A
    /// scope of another form (`code` `"subplot_scope"`, with the `accepted`
    /// forms) or an index past the subplots (`code` `"subplot_index"`)
    /// changes nothing and errors.
    #[wasm_bindgen(js_name = applyThemeTo)]
    pub fn apply_theme_to(
        &mut self,
        chart: &str,
        name: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyThemeScope")] scope: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?.apply_theme_to(name, scope)
    }

    /// The member of the family `name` the chart takes (#295), as a plain
    /// object (`Theme`'s fields, colours as `{r, g, b, a}`). Edit it and
    /// pass it to [`Self::apply_custom_theme`]. A name that is not a family
    /// throws an `Error` with `code` `"theme_unknown_name"` and the family
    /// `names`.
    ///
    /// Returns a plain object, not a JSON string.
    #[wasm_bindgen(unchecked_return_type = "FiggyTheme")]
    pub fn theme(&mut self, chart: &str, name: &str) -> Result<JsValue, JsValue> {
        self.chart(chart)?.theme(name)
    }

    /// [`Self::theme`] with its series palette replaced by the preset
    /// `cycle` (#357): the family's chrome and parts with, say, the
    /// Okabe–Ito or ColorBrewer Set2 colours. Pass it to
    /// [`Self::apply_custom_theme`]. Refused as [`Self::theme`] refuses the
    /// name.
    ///
    /// Returns a plain object, not a JSON string.
    #[wasm_bindgen(js_name = themeWithPalette, unchecked_return_type = "FiggyTheme")]
    pub fn theme_with_palette(
        &mut self,
        chart: &str,
        name: &str,
        cycle: ColorCycle,
    ) -> Result<JsValue, JsValue> {
        self.chart(chart)?.theme_with_palette(name, cycle)
    }

    /// The member of the family `name` subplot `index` takes (#295), as
    /// [`Self::apply_theme`] gives it there, as a plain object to edit and
    /// pass to [`Self::apply_custom_theme`]. Refused as [`Self::theme`]
    /// refuses the name, and with `code` `"subplot_index"` for an index
    /// past the subplots.
    ///
    /// Returns a plain object, not a JSON string.
    #[wasm_bindgen(js_name = subplotTheme, unchecked_return_type = "FiggyTheme")]
    pub fn subplot_theme(
        &mut self,
        chart: &str,
        index: usize,
        name: &str,
    ) -> Result<JsValue, JsValue> {
        self.chart(chart)?.subplot_theme(index, name)
    }

    /// Apply `theme`, an object [`Self::theme`] handed out and the host
    /// edited, to the charts of its kind (#295): the chart and every
    /// subplot of the theme's kind, or that draws no series yet; charts of
    /// another kind are left as they are. Then fit the layout as
    /// [`Self::apply_theme`] does. An object that is not a theme throws
    /// `code` `"theme_invalid"`; no chart of its kind `"theme_wrong_kind"`;
    /// a draw style that cannot draw a series it themes
    /// `"theme_draw_style"`. A refusal changes nothing.
    #[wasm_bindgen(js_name = applyCustomTheme)]
    pub fn apply_custom_theme(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyTheme")] theme: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?.apply_custom_theme(theme)
    }

    /// [`Self::apply_custom_theme`] to the charts `scope` names (the forms
    /// [`Self::apply_theme_to`] takes): `[0]` themes subplot 0 alone,
    /// whatever the base chart's kind. A chart in scope of another kind
    /// than the theme throws `"theme_wrong_kind"`, an index past the
    /// subplots `"subplot_index"`.
    #[wasm_bindgen(js_name = applyCustomThemeTo)]
    pub fn apply_custom_theme_to(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyTheme")] theme: JsValue,
        #[wasm_bindgen(unchecked_param_type = "FiggyThemeScope")] scope: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?.apply_custom_theme_to(theme, scope)
    }

    /// The theme names (#291, #295, #527, #530), as an array of strings:
    /// the six families, `gallery`, `cool-slate`, `midnight`, `warm-paper`,
    /// `dashboard` and `dashboard-dark`.
    ///
    /// Returns an array of strings, not a JSON string.
    #[wasm_bindgen(js_name = themeNames, unchecked_return_type = "string[]")]
    pub fn theme_names(&mut self) -> js_sys::Array {
        self.renderer.web_theme_names()
    }

    /// Dock subplot `index` to a side of another panel's plot as a track
    /// (#647): an annotation strip, a bar track or a dendrogram beside a
    /// heatmap. `dock` is `{ parent, side, gap?, thickness }`: `parent`
    /// `"Parent"` or `{ Subplot: j }` with `j < index`, `side` `"Left"`,
    /// `"Right"`, `"Top"` or `"Bottom"` (or, for a polar parent and track,
    /// `"Outer"` or `"Inner"`: a ring round its ring or inside its hole,
    /// #666), `gap` and `thickness` logical pixels. The track's frame then follows that plot on every move and
    /// resize, tracks on one side stack outward in subplot order, and the
    /// parent's axis on that side is drawn past them. The shared axis is
    /// linked to the parent (`link_y` on the left and right, `link_x` on
    /// the top and bottom). `null` undocks it, keeping its links and frame.
    /// JS: `chart.setSubplotDock(1, { parent: "Parent", side: "Top", thickness: 12 });`
    #[wasm_bindgen(js_name = setSubplotDock)]
    pub fn set_subplot_dock(
        &mut self,
        chart: &str,
        index: usize,
        #[wasm_bindgen(unchecked_param_type = "FiggyTrackDock | null")] dock: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?.set_subplot_dock(index, dock)
    }

    /// Subplot `index`'s dock, the shape `setSubplotDock` takes, or `null`
    /// for a subplot placed by its frame or anchor.
    #[wasm_bindgen(js_name = subplotDock, unchecked_return_type = "FiggyTrackDock | null")]
    pub fn subplot_dock(&mut self, chart: &str, index: usize) -> Result<JsValue, JsValue> {
        self.chart(chart)?.subplot_dock(index)
    }

    /// Fill subplot `index`'s plot with a colour (`{ r, g, b, a }`) or leave
    /// it transparent (`null`): an inset usually covers the parent's data
    /// under it.
    #[wasm_bindgen(js_name = setSubplotBackground)]
    pub fn set_subplot_background(
        &mut self,
        chart: &str,
        index: usize,
        #[wasm_bindgen(unchecked_param_type = "FiggyColor | null")] color: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?.set_subplot_background(index, color)
    }

    /// How subplot `index`'s text follows its cell (#292): `"Auto"` (the
    /// default) draws its titles, tick labels, legend and colourbar text at
    /// the stored sizes times `subplotTextFactor(index)`; `"Fixed"` draws
    /// the stored sizes. The stored sizes are never changed;
    /// [`Self::subplot_text_scale`] reads the mode back.
    /// JS: `chart.setSubplotTextScale(0, "Fixed");`
    #[wasm_bindgen(js_name = setSubplotTextScale)]
    pub fn set_subplot_text_scale(
        &mut self,
        chart: &str,
        index: usize,
        mode: &str,
    ) -> Result<(), JsValue> {
        self.chart(chart)?.set_subplot_text_scale(index, mode)
    }

    /// Subplot `index`'s text mode (#292, #295), as its setter
    /// [`Self::set_subplot_text_scale`] takes it: `"Auto"` or `"Fixed"`.
    ///
    /// Returns a plain string, not JSON.
    #[wasm_bindgen(js_name = subplotTextScale, unchecked_return_type = "\"Auto\" | \"Fixed\"")]
    pub fn subplot_text_scale(&mut self, chart: &str, index: usize) -> Result<String, JsValue> {
        self.chart(chart)?.subplot_text_scale(index)
    }

    /// The factor subplot `index` draws its text with now (#292,
    /// `Config::subplot_text_factor`): 1 for a `"Fixed"` subplot or a cell
    /// as large as the parent chart, down to 0.5 for a small cell. It
    /// follows `setSubplotArea`, a frame drag and a resize of the parent
    /// chart.
    #[wasm_bindgen(js_name = subplotTextFactor)]
    pub fn subplot_text_factor(&mut self, chart: &str, index: usize) -> Result<f32, JsValue> {
        self.chart(chart)?.subplot_text_factor(index)
    }

    /// The subplots that are insets now (nested in another panel's plot),
    /// bottom to top, as an array of indices.
    #[wasm_bindgen(unchecked_return_type = "number[]")]
    pub fn insets(&mut self, chart: &str) -> Result<js_sys::Array, JsValue> {
        self.chart(chart)?.insets()
    }

    /// Where an annotation that is not part of the document yet would be
    /// drawn (#312), placed by the annotation layer's own placement code
    /// from the document as the canvas shows it: the document, the
    /// selection, the undo state and the raster stay as they are. `item` is
    /// an `Annotation`, the shape `addAnnotation` takes.
    ///
    /// Returns `{ kind, visible, drawn, canvas, document }`. `canvas`
    /// is the shape in physical canvas pixels and `document` in document
    /// pixels, each `{ shape, points | rect, bounds }`: `shape` is `"line"`
    /// (a reference line's two ends), `"span"` or `"text"` (`rect`
    /// `[x, y, w, h]`), `"arrow"` (`from`, `to`) or `"polygon"` (a shape's
    /// outline clipped to the plot), and `bounds` is everything the raster
    /// paints for it, labels included. A span or a reference line on a
    /// broken axis is reported whole, before its gaps are cut out. An item
    /// the raster would skip has `drawn: false` and the `reason`
    /// `annotationWarnings` would give (`NonFinite`, `NoValueAxis`,
    /// `OutOfRange`, `EmptyText`). `visible: false` (a hidden item) is
    /// placed as it is drawn once shown.
    /// JS: `const p = chart.annotationPreview(item);`
    #[wasm_bindgen(js_name = annotationPreview, unchecked_return_type = "FiggyAnnotationPreview")]
    pub fn annotation_preview(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyAnnotation")] item: JsValue,
    ) -> Result<JsValue, JsValue> {
        self.chart(chart)?.annotation_preview(item)
    }

    /// `item`, an `Annotation`, with every anchor converted to
    /// `anchor_kind` (`"Data"` or `"Ratio"`) at the position it is drawn
    /// at now (#312): a text box's anchor, an arrow's and a box shape's
    /// two ends, a polygon's vertices. A reference line or a span has no
    /// anchor and comes back unchanged. Nothing is installed; pass the
    /// result to `addAnnotation` or `setAnnotation`. An anchor with no
    /// position (a data anchor on a chart without value axes, a
    /// non-positive value on a logarithmic axis, a non-finite coordinate)
    /// is refused with code `anchor_unplaceable`. A ratio anchor is an
    /// `f32` fraction of the plot, so a round trip keeps the drawn pixel.
    /// JS: `chart.setAnnotation(id, chart.convertAnnotationAnchor(item, "Ratio"));`
    #[wasm_bindgen(js_name = convertAnnotationAnchor, unchecked_return_type = "FiggyAnnotation")]
    pub fn convert_annotation_anchor(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyAnnotation")] item: JsValue,
        #[wasm_bindgen(js_name = anchorKind, unchecked_param_type = "\"Data\" | \"Ratio\"")]
        anchor_kind: &str,
    ) -> Result<JsValue, JsValue> {
        self.chart(chart)?
            .convert_annotation_anchor(item, anchor_kind)
    }

    /// The displayed geometry of a document and its panels, read-only
    /// (#312). Without a config it is the installed document as the canvas
    /// shows it; with a config object it is that candidate, placed on this
    /// canvas the way `setConfig` would place it, and nothing is
    /// installed. A candidate whose overlays, subplots or line offsets
    /// cannot be laid out is refused with code `layout`.
    ///
    /// `surface_width` and `surface_height` (#334), physical pixels, lay
    /// the document (or the candidate) out as a canvas of that size would
    /// show it, the way the chart reports it after `resize(width,
    /// height)`; the canvas and its surface are not resized. Give both or
    /// neither: one alone, or a dimension that is not a whole number of
    /// pixels from 1, is refused with code `invalid_size`. Without them the
    /// call reads the canvas as before.
    ///
    /// Returns `{ scale, surface, document_area, active_layer, panels }`:
    /// `scale` is canvas pixels per document pixel, `surface` the canvas
    /// size, and every rect a `{ document, canvas }` pair of
    /// `[x, y, w, h]`, in document and physical canvas pixels. `panels`
    /// lists every panel in the order the renderer draws them (base,
    /// overlays, line offset members, then each subplot's panels), each
    /// `{ index, layer, subplot, member, frame, data_area }`: `layer` as
    /// `setActiveLayer` takes it, `member` the line offset series a
    /// member panel draws, `frame` its chart's `chart_area` and
    /// `data_area` its exact data area (`null` without one). An overlay
    /// and a member share their chart's frame and data area.
    /// JS: `const layout = chart.inspectDocumentLayout();`
    #[wasm_bindgen(js_name = inspectDocumentLayout, unchecked_return_type = "FiggyDocumentLayout")]
    pub fn inspect_document_layout(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_optional_param_type = "FiggyConfig")] config: Option<JsValue>,
        #[wasm_bindgen(js_name = surfaceWidth, unchecked_optional_param_type = "number")]
        surface_width: Option<f64>,
        #[wasm_bindgen(js_name = surfaceHeight, unchecked_optional_param_type = "number")]
        surface_height: Option<f64>,
    ) -> Result<JsValue, JsValue> {
        self.chart(chart)?
            .inspect_document_layout(config, surface_width, surface_height)
    }

    /// The panel on top at physical canvas point `(x, y)` (#312), as
    /// `{ layer, panel, subplot, active, in_data_area, document }`, or
    /// `null` off every frame. Subplot frames win over the parent chart:
    /// the one drawn on top (insets in paint order, then subplots of their
    /// own, later over earlier), the same rule a base-layer press uses.
    /// Where the active layer is an overlay of the chart found, the
    /// overlay is reported, since it is drawn over its chart's frame; the
    /// annotation layer, while active and shown, is reported on the parent
    /// frame outside every subplot. `panel` indexes
    /// `inspectDocumentLayout`'s `panels`, `active` says whether `layer`
    /// is the active layer, `in_data_area` whether the point is inside that
    /// chart's exact data area, and `document` is the point in document
    /// pixels.
    /// JS: `const hit = chart.panelAt(x, y);`
    #[wasm_bindgen(js_name = panelAt, unchecked_return_type = "FiggyPanelHit | null")]
    pub fn panel_at(&mut self, chart: &str, x: f32, y: f32) -> Result<JsValue, JsValue> {
        self.chart(chart)?.panel_at(x, y)
    }

    /// The active layer's exact data area (#312), as `{ layer, panel,
    /// document, canvas }` with `[x, y, w, h]` rects in document and
    /// physical canvas pixels: the rectangle the data is drawn in, not the
    /// padded box `decorationBounds("data_area")` selects. The annotation
    /// layer reads the parent chart's. Refused with code `data_area` for a
    /// chart without one.
    /// JS: `const [x, y, w, h] = chart.dataAreaRect().canvas;`
    #[wasm_bindgen(js_name = dataAreaRect, unchecked_return_type = "FiggyDataAreaRect")]
    pub fn data_area_rect(&mut self, chart: &str) -> Result<JsValue, JsValue> {
        self.chart(chart)?.data_area_rect()
    }

    /// One legend row for series `series_id` as the auto legend writes it
    /// (#312): its symbol, drawn from the series' style and the chart's
    /// colourbar map and naming the series, a space, the `"\t"` column
    /// separator and the series' label. Returns the row's `RichSegment`s as
    /// an array; append them to `legend.content.segments` (after a
    /// `"\n"` segment when the legend has rows) with `setConfig`, and the
    /// rest of the legend keeps its text. A series without a label gets an
    /// empty label. An unknown series is refused with code `series`.
    /// JS: `const row = chart.legendEntry("fit");`
    #[wasm_bindgen(js_name = legendEntry, unchecked_return_type = "FiggyRichSegment[]")]
    pub fn legend_entry(
        &mut self,
        chart: &str,
        #[wasm_bindgen(js_name = seriesId)] series_id: &str,
    ) -> Result<JsValue, JsValue> {
        self.chart(chart)?.legend_entry(series_id)
    }

    /// Every warning of the last drawn frame (#312), as an array: tick
    /// settings the axis raster drew differently from how they were
    /// written, on any axis of any panel, and annotations the raster
    /// skipped. Each is `{ kind, ..., message }`: `MajorSpacingReplaced`
    /// and `LogDecadeStepAdjusted` (`axis`, `requested`, `used`; a
    /// replaced spacing also has `reason` and, for `TooManyTicks`,
    /// `limit`), `MinorCountClamped` (`axis`, `requested`, `used`) and
    /// `AnnotationSkipped` (`index`, `reason`) and `LegendSymbolMismatch`
    /// (#483: `legend`, the legend's `Config` path such as `"legend"` or
    /// `"overlays[0].legend"`; `entry`; `series_id`; `reason`, one of
    /// `UnknownSeries`, `ColorDiffers` and `MarkDiffers`), a legend
    /// symbol that names a series but does not draw its mark, and
    /// `HexagonalCoordinatesNotUniform` (#692: `series_id`, `role` `"x"` or
    /// `"y"`, `column`), a hexagonal grid the GPU check found not uniform,
    /// which draws nothing. `axis` is the `Config`
    /// field path (`"bottom_x"`, `"overlays[0].y_axis"`,
    /// `"subplots[1].config.left_y"`), a non-finite number is `null`, and
    /// `message` is one line naming the setting and both values. A later
    /// kind has `kind: "Other"`. The list is the one `frame` last
    /// rasterized; `annotationWarnings` is its annotation part.
    /// JS: `for (const w of chart.renderWarnings()) console.warn(w.message);`
    #[wasm_bindgen(js_name = renderWarnings, unchecked_return_type = "FiggyRenderWarning[]")]
    pub fn render_warnings(&mut self, chart: &str) -> Result<JsValue, JsValue> {
        self.chart(chart)?.render_warnings()
    }
    /// Begin an independent replay of the completed stream. The facade
    /// supplies only renderer-requested ranges between these calls.
    #[wasm_bindgen(js_name = _beginStreamExport)]
    pub fn begin_stream_export(
        &mut self,
        chart: &str,
        scale: f32,
        #[wasm_bindgen(js_name = maxPrimitivesPerChunk)] max_primitives_per_chunk: f64,
    ) -> Result<StreamingOperationHandle, JsValue> {
        self.chart(chart)?
            .begin_stream_export(scale, max_primitives_per_chunk)
    }

    #[wasm_bindgen(js_name = _finishStreamExport)]
    pub async fn finish_stream_export(
        &mut self,
        handle: &StreamingOperationHandle,
    ) -> Result<js_sys::Uint8Array, JsValue> {
        self.renderer.web_finish_stream_export(handle).await
    }

    /// The full call of a monotonic group (#271). `source` is one entry of
    /// the `sources` `resizeMonotonic` takes (#499):
    /// `{ group, start, interval, data, stride?, columns? }`. Every series
    /// of the chart that names `group` is reduced in full from `data`, its
    /// samples at `x = start + i × interval`. `data` is an `Array` of typed
    /// arrays, one per channel (leave `stride` and `columns` undefined), or
    /// one interleaved typed array with `stride` values per frame, its
    /// channels the frame `columns` (every column by default). Any of
    /// `Float64Array`, `Float32Array`, `Int32Array`, `Int16Array`,
    /// `Uint16Array` and `Uint8Array`. `range` sets the x range of the
    /// group's axes, the only call that does: `[x_min, x_max]`, or
    /// `"autoscale"` to fit the x range to the samples' span and each y axis
    /// the group draws on to the values every monotonic series on that axis
    /// keeps, this group's and any other's (the general auto-fit refuses the
    /// chart), or `{ trailing: span }` for the last `span` x units, after
    /// which every append slides the window until a full call with another
    /// range (#587). Returns `{ len, truncated, dropped, x_range, pixel_offset }`.
    /// JS: `chart.setMonotonic({ group: "daq", start: 0, interval: 1e-3, data: [ch0, ch1] }, "autoscale")`
    #[wasm_bindgen(js_name = setMonotonic, unchecked_return_type = "FiggyMonotonicUpdate")]
    #[cfg(feature = "monotonic")]
    pub fn set_monotonic(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyMonotonicSource")] source: JsValue,
        #[wasm_bindgen(unchecked_param_type = "FiggyMonotonicRange")] range: JsValue,
    ) -> Result<JsValue, JsValue> {
        self.chart(chart)?.set_monotonic(source, range)
    }

    /// The append call of a monotonic group (#271). `samples` is
    /// `{ group, data, stride?, columns? }` (#499): `data` holds only the
    /// new samples of every channel, in either layout of `setMonotonic`;
    /// the samples continue the grid of the full call, so they carry no
    /// `start` or `interval`. `options` is `{ sliding? }`: with `sliding`,
    /// the window keeps its length and the chart's x range moves by
    /// exactly the new samples' span; the host may drop every sample
    /// before the window. Returns the update.
    /// JS: `chart.appendMonotonic({ group: "daq", data: [new0, new1] }, { sliding: true })`
    #[wasm_bindgen(js_name = appendMonotonic, unchecked_return_type = "FiggyMonotonicUpdate")]
    #[cfg(feature = "monotonic")]
    pub fn append_monotonic(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyMonotonicSamples")] samples: JsValue,
        #[wasm_bindgen(unchecked_param_type = "FiggyAppendOptions")] options: JsValue,
    ) -> Result<JsValue, JsValue> {
        self.chart(chart)?.append_monotonic(samples, options)
    }

    /// The full call of several monotonic groups at once (#618), for
    /// groups that share an x axis (series sampled at other rates or
    /// starts): `sources` holds one `setMonotonic` source per group, and
    /// every group is reduced in one atomic call. `range` is as
    /// `setMonotonic` takes it; `"autoscale"` fits x to the union of the
    /// sources' spans. A group on a moved axis left out of `sources` refuses
    /// the call and nothing changes; a group named twice is refused
    /// (`MonotonicGroupRepeated`). Returns each group's update, in
    /// `sources`' order.
    /// JS: `chart.setMonotonicGroups([fast, slow], [0, 10])`
    #[wasm_bindgen(js_name = setMonotonicGroups, unchecked_return_type = "FiggyMonotonicUpdate[]")]
    #[cfg(feature = "monotonic")]
    pub fn set_monotonic_groups(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyMonotonicSource[]")] sources: js_sys::Array,
        #[wasm_bindgen(unchecked_param_type = "FiggyMonotonicRange")] range: JsValue,
    ) -> Result<JsValue, JsValue> {
        self.chart(chart)?.set_monotonic_groups(sources, range)
    }

    /// The append call of several monotonic groups at once (#618):
    /// `samples` holds one `appendMonotonic` samples object per group (an
    /// entry may hold no sample). With `{ sliding: true }` every group
    /// moves by the same distance, the largest span (new samples ×
    /// interval) among the entries, so groups of other rates appended for
    /// the same time slide together. A group on a moved axis left out
    /// refuses the call and nothing changes. Returns each group's update.
    /// JS: `chart.appendMonotonicGroups([{ group: "fast", data: [a] }, { group: "slow", data: [b] }], { sliding: true })`
    #[wasm_bindgen(js_name = appendMonotonicGroups, unchecked_return_type = "FiggyMonotonicUpdate[]")]
    #[cfg(feature = "monotonic")]
    pub fn append_monotonic_groups(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyMonotonicSamples[]")] samples: js_sys::Array,
        #[wasm_bindgen(unchecked_param_type = "FiggyAppendOptions")] options: JsValue,
    ) -> Result<JsValue, JsValue> {
        self.chart(chart)?.append_monotonic_groups(samples, options)
    }

    /// Shows a monotonic chart (#271): `config` and `series`, a
    /// document and series as `setConfig` and `setSeries` take them,
    /// registered as a monotonic chart, which alone may hold monotonic line
    /// series. Its x range and plot are written only by `setMonotonic`,
    /// `appendMonotonic`, `resizeMonotonic` and `fitLayout`; every other
    /// setter edits its document as on any chart and refuses a document
    /// that would move them. Its monotonic series draw nothing until their
    /// group's first `setMonotonic`. A previous monotonic chart is
    /// replaced; `clearMonotonicDocument` shows the general chart again.
    /// The document keeps the general chart's `chart_area`: the surface owns
    /// it, and `resizeMonotonic` alone changes it. A Feynman series is
    /// refused (`MonotonicFeynman`), here and by `setSeries` while the
    /// chart is shown. Streamed calls and `loadDemo` refuse the chart
    /// while it is shown (#468).
    #[wasm_bindgen(js_name = setMonotonicDocument)]
    #[cfg(feature = "monotonic")]
    pub fn set_monotonic_document(
        &mut self,
        chart: &str,
        #[wasm_bindgen(js_name = config, unchecked_param_type = "FiggyConfig")]
        config_json: JsValue,
        #[wasm_bindgen(js_name = series, unchecked_param_type = "FiggySeriesConfig[]")] series_json: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_monotonic_document(config_json, series_json)
    }

    /// Removes the monotonic chart and shows the general one again (#271).
    #[wasm_bindgen(js_name = clearMonotonicDocument)]
    #[cfg(feature = "monotonic")]
    pub fn clear_monotonic_document(&mut self, chart: &str) -> Result<(), JsValue> {
        self.chart(chart)?.clear_monotonic_document()
    }

    /// Resizes the canvas surface to `width` × `height` device pixels on a
    /// chart with monotonic series (#271), and the plot to `plot_area`
    /// (`{ x, y, width, height }` in document pixels, as
    /// `takePlotResizeRequest` proposes it; `undefined` keeps the
    /// margins): the resize call that takes the groups' sources,
    /// `[{ group, start, interval, data, stride?, columns? }]`, `data` as
    /// `setMonotonic` takes it. Each group whose series the resize maps to
    /// other device pixels is reduced again in this call. Atomic: without a
    /// source a moved group needs, the call is refused with
    /// `MonotonicSourceRequired` and changes nothing; `resize` refuses such
    /// a chart the same way.
    #[wasm_bindgen(js_name = resizeMonotonic)]
    #[cfg(feature = "monotonic")]
    pub fn resize_monotonic(
        &mut self,
        chart: &str,
        width: u32,
        height: u32,
        #[wasm_bindgen(unchecked_param_type = "FiggyMonotonicSource[]")] sources: js_sys::Array,
        #[wasm_bindgen(js_name = plotArea, unchecked_param_type = "FiggyRect | undefined")]
        plot_area: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .resize_monotonic(width, height, sources, plot_area)
    }

    /// The plot rect the last plot-area resize gesture on a chart with
    /// monotonic series proposed, as JSON `{ x, y, width, height }` in
    /// document pixels, or `undefined` (#271). Read once: the element emits
    /// it as `figgy-plot-resize`, and the host applies it with
    /// `resizeMonotonic(width, height, sources, plotArea)`.
    ///
    #[wasm_bindgen(js_name = takePlotResizeRequest, unchecked_return_type = "FiggyRect | undefined")]
    #[cfg(feature = "monotonic")]
    pub fn take_plot_resize_request(&mut self, chart: &str) -> Result<Option<JsValue>, JsValue> {
        self.chart(chart)?.take_plot_resize_request()
    }

    /// The chart's monotonic groups, each once, as a JSON array of names
    /// (#271): the groups whose sources `resizeMonotonic`, `fitLayout`
    /// and the monotonic exports take. Empty for a chart without them.
    ///
    #[wasm_bindgen(js_name = monotonicGroups, unchecked_return_type = "string[]")]
    #[cfg(feature = "monotonic")]
    pub fn monotonic_groups(&mut self, chart: &str) -> Result<JsValue, JsValue> {
        self.chart(chart)?.monotonic_groups()
    }

    /// The monotonic series that need their group's source before they
    /// can be drawn, as JSON `[{ series_id, group, change }]` (#271):
    /// series whose group was never supplied, which draw nothing until
    /// `setMonotonic` supplies it. A call that moves the mapping takes the
    /// source or is refused, so no other series is listed.
    ///
    #[wasm_bindgen(js_name = needsSource, unchecked_return_type = "FiggyMonotonicNeed[]")]
    #[cfg(feature = "monotonic")]
    pub fn needs_source(&mut self, chart: &str) -> Result<JsValue, JsValue> {
        self.chart(chart)?.needs_source()
    }
    /// Set the layer that receives pointer interaction: `"Base"`,
    /// `{ "Overlay": index }`, `"Annotations"`, `{ "Subplot": index }` or
    /// `{ "SubplotOverlay": [subplot, overlay] }`. The hit map is
    /// rebuilt for that layer (`HitMap::for_active_layer`) and the
    /// element selection is cleared when the layer changes. An overlay
    /// index past the overlay list is stored as `"Base"`; the stored
    /// layer is returned. Drawn pixels never depend on it.
    /// JS: `chart.setActiveLayer({ Overlay: 0 })`
    #[wasm_bindgen(js_name = setActiveLayer, unchecked_return_type = "FiggyLayerRef")]
    pub fn set_active_layer(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyLayerRef")] layer: JsValue,
    ) -> Result<JsValue, JsValue> {
        self.chart(chart)?.set_active_layer(layer)
    }

    /// The layer that receives pointer interaction, with the out-of-range
    /// fallback applied.
    /// JS: `chart.activeLayer()`
    #[wasm_bindgen(js_name = activeLayer, unchecked_return_type = "FiggyLayerRef")]
    pub fn active_layer(&mut self, chart: &str) -> Result<JsValue, JsValue> {
        self.chart(chart)?.active_layer()
    }

    /// Hit-test the chart chrome at canvas pixel `(x, y)` — returns the
    /// stable id of the element under the point (where padded hit regions
    /// overlap, the one the pointer is visually on, #272) (`"data_area"`, `"axis_bottom"`,
    /// `"tick_labels_left"`, `"axis_title_left"`, `"colorbar"`,
    /// `"colorbar_axis"`, `"colorbar_tick_labels"`,
    /// `"colorbar_title"`, …) or `null`. Pure geometry, no selection state
    /// change: the renderer's own layout answers, so hosts don't have to
    /// re-derive box positions for hover cursors / context UI. The set of
    /// registered elements follows the active layer: while an overlay is
    /// active its own Y axis answers as `"overlay_<n>:axis_right"`,
    /// `"overlay_<n>:tick_labels_right"` and `"overlay_<n>:axis_title_right"`
    /// (with `link_y` on, the parent's left axis, labels and title answer
    /// instead), its own X axis, while `link_x` is off, as
    /// `"overlay_<n>:axis_top"`, `"overlay_<n>:tick_labels_top"` and
    /// `"overlay_<n>:axis_title_top"` in place of the parent's top axis, and
    /// its legend as `"overlay_<n>:legend"`.
    /// While the annotation layer is active (and shown) its drawn items
    /// sit on top and answer as `"annotation_<n>"`; on every other layer
    /// they are not registered and clicks pass through them.
    ///
    /// `x`, `y` are physical canvas pixels (the canvas's `width`/`height`
    /// space, not CSS pixels). Returns the plain id string, not JSON.
    #[wasm_bindgen(js_name = hitTest)]
    pub fn hit_test(&mut self, chart: &str, x: f32, y: f32) -> Result<Option<String>, JsValue> {
        self.chart(chart)?.hit_test(x, y)
    }

    /// The selected rows of series `series` of chart `chart` (#651), for a
    /// page that links charts: the row of every data selection that names
    /// the series, in selection order (`ChartRef::selected_rows`). Feed
    /// them to another chart with `upsertRowSet` and that chart's series'
    /// `highlight_rows`. A monotonic line's rows are logical sample
    /// indices.
    #[wasm_bindgen(js_name = selectedRows)]
    pub fn selected_rows(
        &mut self,
        chart: &str,
        series: &str,
    ) -> Result<js_sys::Uint32Array, JsValue> {
        self.chart(chart)?.selected_rows(series)
    }

    /// Move the resident typed data selection using source indices
    /// (`ChartMut::step_selection`): `Config::step_selection` over
    /// the chart's series and the registered column lengths, and a
    /// monotonic series' point over the points its envelope keeps (#271).
    #[wasm_bindgen(js_name = stepSelection)]
    pub fn step_selection(&mut self, chart: &str, dx: i32, dy: i32) -> Result<bool, JsValue> {
        self.chart(chart)?.step_selection(dx, dy)
    }

    /// Zoom a 3D chart's camera (`Config.view_3d`): the eye distance is
    /// divided by `factor` and clamped (`Config::zoom_view`). Returns whether
    /// the view changed; a flat chart never does.
    #[wasm_bindgen(js_name = zoomView)]
    pub fn zoom_view(&mut self, chart: &str, factor: f64) -> Result<bool, JsValue> {
        self.chart(chart)?.zoom_view(factor)
    }

    /// Press on a value label: the label a `pickPoint` or `pickData` hit
    /// names under the pointer, by its `label_id`
    /// (`"series:<series_id>:label:<index>"`). The label becomes the typed
    /// data selection (`picked_data`, outlined by its frame), any element
    /// or annotation selection is cleared, and the drag starts: `onMove`
    /// moves the label (writing the series' `labels.offsets`) and
    /// `onRelease` ends it. Returns `false` and changes nothing for an id
    /// that names no value label of the chart's series.
    /// JS: `const hit = await chart.pickPoint(x, y, 8);`
    /// `if (hit?.label_id) chart.pressValueLabel(hit.label_id);`
    #[wasm_bindgen(js_name = pressValueLabel)]
    pub fn press_value_label(
        &mut self,
        chart: &str,
        #[wasm_bindgen(js_name = labelId)] label_id: &str,
    ) -> Result<bool, JsValue> {
        self.chart(chart)?.press_value_label(label_id)
    }

    /// Press on a dependency link (#357): link `index` of the range link
    /// series `series_id`, as a `pickData` hit names it (a histogram bin of
    /// that series). The link becomes the data selection and the drag
    /// starts: `onMove` moves its exit along the predecessor's edge
    /// (`drag_link_exit`, moving a shared trunk as one and snapping back to
    /// unset within 3 px of `inset`) and `onRelease` ends it. `extent_px`
    /// is the hit's `extent_px`, the link's predecessor's drawn length in
    /// canvas pixels: the exit is stored as a fraction of it (#357), between
    /// the bar's start and end, so the drag needs it; without it the drag
    /// moves nothing. Returns `false`
    /// and changes nothing for an id or index that names no link.
    /// JS: `const hit = await chart.pickData(x, y, 6);`
    /// `if (hit?.kind === "histogram_bin") chart.pressRangeLink(hit.series_id, hit.bin_index, hit.extent_px);`
    #[wasm_bindgen(js_name = pressRangeLink)]
    pub fn press_range_link(
        &mut self,
        chart: &str,
        #[wasm_bindgen(js_name = seriesId)] series_id: &str,
        index: usize,
        #[wasm_bindgen(js_name = extentPx)] extent_px: Option<f32>,
    ) -> Result<bool, JsValue> {
        self.chart(chart)?
            .press_range_link(series_id, index, extent_px)
    }

    /// Set the exit of link `index` of the range link series `series_id`
    /// (#357), a fraction `0..=1` of its predecessor's drawn length from
    /// the start; `undefined` or a non-finite value clears it, so the next
    /// layout chooses. Returns `false` and changes nothing for an unknown
    /// series, an index past its links or a fraction outside `0..=1`.
    #[wasm_bindgen(js_name = setLinkExitOffset)]
    pub fn set_link_exit_offset(
        &mut self,
        chart: &str,
        #[wasm_bindgen(js_name = seriesId)] series_id: &str,
        index: usize,
        offset: Option<f32>,
    ) -> Result<bool, JsValue> {
        self.chart(chart)?
            .set_link_exit_offset(series_id, index, offset)
    }

    /// Press on a part of a Feynman series (#234), as a `pickPoint` hit
    /// names it: `kind` is `"feynman_vertex"`, `"feynman_propagator"` or
    /// `"feynman_label"` (with `part` `"vertex"`, `"propagator"` or
    /// `"momentum"`), `index` its row. The part becomes the typed selection
    /// and the drag starts: `onMove` moves a vertex (the first drag commits
    /// the layout) or bends a propagator through `ChartMut::drag_feynman`,
    /// and moves a label through the value-label drag, as
    /// `pressValueLabel` does. Returns `false` and changes nothing for a
    /// row that does not exist.
    /// JS: `if (hit?.kind?.startsWith("feynman_")) chart.pressFeynman(hit.series_id, hit.kind, hit.index, hit.part);`
    #[wasm_bindgen(js_name = pressFeynman)]
    pub fn press_feynman(
        &mut self,
        chart: &str,
        #[wasm_bindgen(js_name = seriesId)] series_id: &str,
        kind: &str,
        index: usize,
        part: Option<String>,
    ) -> Result<bool, JsValue> {
        self.chart(chart)?
            .press_feynman(series_id, kind, index, part)
    }

    /// Commit the automatic layout of the Feynman series `series_id`
    /// (#234): every unplaced vertex gets the place it is drawn at.
    /// Returns whether anything was written. The wrapper commits it on
    /// registration already; a host that edits the series in place calls
    /// this to fix the new vertices.
    #[wasm_bindgen(js_name = placeFeynmanVertices)]
    pub fn place_feynman_vertices(
        &mut self,
        chart: &str,
        #[wasm_bindgen(js_name = seriesId)] series_id: &str,
    ) -> Result<bool, JsValue> {
        self.chart(chart)?.place_feynman_vertices(series_id)
    }

    /// Press on an energy-level label (#203): row `index` of the list `part`
    /// (`"level"`, `"transition"`, `"limit"` or `"band"`) of series `series_id`, as a
    /// `pickPoint` hit names it. The label becomes the typed selection and
    /// the drag starts, as `pressValueLabel` does; `onMove` writes the
    /// row's `label_offset`. Returns `false` and changes nothing for a row
    /// without a label.
    /// JS: `if (hit?.kind === "value_label" && hit.part) chart.pressEnergyLabel(hit.series_id, hit.part, hit.category_index);`
    #[wasm_bindgen(js_name = pressEnergyLabel)]
    pub fn press_energy_label(
        &mut self,
        chart: &str,
        #[wasm_bindgen(js_name = seriesId)] series_id: &str,
        part: &str,
        index: usize,
    ) -> Result<bool, JsValue> {
        self.chart(chart)?
            .press_energy_label(series_id, part, index)
    }

    /// Move among source rows represented in the completed packed view.
    /// Returns only the original source index; no source or GPU readback.
    ///
    /// Returns a number, or `undefined`.
    #[wasm_bindgen(js_name = nextViewPointIndex, unchecked_return_type = "number | undefined")]
    pub fn next_view_point_index(
        &mut self,
        chart: &str,
        #[wasm_bindgen(js_name = sourceId)] source_id: Option<String>,
        #[wasm_bindgen(js_name = seriesId)] series_id: String,
        current: f64,
        forward: bool,
    ) -> Result<JsValue, JsValue> {
        self.chart(chart)?
            .next_view_point_index(source_id, series_id, current, forward)
    }

    /// Replace the chart's selection (`picked_data`). Passing `null` clears
    /// it.
    #[wasm_bindgen(js_name = setPickedData)]
    pub fn set_picked_data(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyDataSelectionsConfig | null")] picked: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?.set_picked_data(picked)
    }

    /// Pointer press. Returns `true` while something is selected.
    /// The host can mirror that state in its own UI.
    ///
    /// The press follows the active layer's route: while the annotation
    /// layer is active (and shown), the selected annotation's handles win
    /// first, then a drawn item under the point is selected (clearing
    /// the element selection) and dragged by `onMove`; a press that
    /// misses every item falls through to the shared elements below and
    /// clears the annotation selection. On every other layer the items
    /// are not part of the route.
    #[wasm_bindgen(js_name = onPress)]
    pub fn on_press(&mut self, chart: &str, x: f32, y: f32) -> Result<bool, JsValue> {
        self.chart(chart)?.on_press(x, y)
    }

    /// Pointer move with frame delta — drags or resizes the selection.
    /// After a press on an annotation the delta moves that item (or the
    /// pressed handle) through the frame's anchor space.
    #[wasm_bindgen(js_name = onMove)]
    pub fn on_move(&mut self, chart: &str, dx: f32, dy: f32) -> Result<(), JsValue> {
        self.chart(chart)?.on_move(dx, dy)
    }

    /// Hold or release the snap modifier (Alt / Option, #440): while it is
    /// held, a decoration or annotation drag follows the pointer exactly
    /// and shows no guide; released, the drag snaps again. A host calls
    /// it from its key or pointer events (`event.altKey`).
    ///
    /// JS: `chart.setSnapModifier(event.altKey);`
    #[wasm_bindgen(js_name = setSnapModifier)]
    pub fn set_snap_modifier(&mut self, chart: &str, held: bool) -> Result<(), JsValue> {
        self.chart(chart)?.set_snap_modifier(held)
    }

    /// Pointer release: ends the drag or handle drag, and releases a held
    /// display placement so a document a subplot drag grew fits the canvas
    /// again (#205).
    #[wasm_bindgen(js_name = onRelease)]
    pub fn on_release(&mut self, chart: &str) -> Result<(), JsValue> {
        self.chart(chart)?.on_release()
    }

    /// End every element selection and pointer gesture (#311): the
    /// decoration selection (`HitId`), the annotation selection, a value
    /// label or Feynman part drag, an element drag or handle resize, a
    /// pending plot-area resize proposal and a held subplot display
    /// placement. The chart redraws. The active layer, the config, the
    /// series and the columns stay as they are, and so does the data
    /// highlight (`picked_data`, a value label's typed selection included):
    /// clear that with `setPickedData("null")`.
    ///
    /// JS: `chart.clearSelection();`
    #[wasm_bindgen(js_name = clearSelection)]
    pub fn clear_selection(&mut self, chart: &str) -> Result<(), JsValue> {
        self.chart(chart)?.clear_selection()
    }

    /// `true` while a chart element or an annotation is selected.
    #[wasm_bindgen(js_name = hasSelection)]
    pub fn has_selection(&mut self, chart: &str) -> Result<bool, JsValue> {
        self.chart(chart)?.has_selection()
    }

    /// Install the renderer's bounded streaming resources once. Streaming is
    /// experimental: a streamed line keeps its pieces' own blending (#1028),
    /// so dense lines look thicker and translucent lines darker where they
    /// overlap than the same data uploaded as columns. `limits`
    /// is `{ maxActiveCharts, maxInFlightChunks, maxColumnsPerChunk,
    /// maxChunkInputBytes, maxInFlightGpuBytes }` (#499), every field
    /// required. Byte limits are JavaScript safe integers; no source
    /// payload is retained. Limits that are not this object throw `code`
    /// `"invalid_argument"`.
    #[wasm_bindgen(js_name = configureStreaming)]
    pub fn configure_streaming(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "FiggyStreamingLimits")] limits: JsValue,
    ) -> Result<(), JsValue> {
        self.renderer.web_configure_streaming(limits)
    }

    /// Configure the total GPU budget and chart-local packed-view limit.
    /// Automatic streaming keeps original sources nonresident, then caches
    /// only source rows whose geometry reaches the current view when the
    /// completed packed view fits both limits.
    #[wasm_bindgen(js_name = configureAutoResidency)]
    pub fn configure_auto_residency(
        &mut self,
        #[wasm_bindgen(js_name = memoryBudgetBytes)] memory_budget_bytes: f64,
        #[wasm_bindgen(js_name = workingSetLimitBytes)] working_set_limit_bytes: f64,
    ) -> Result<(), JsValue> {
        self.renderer
            .web_configure_auto_residency(memory_budget_bytes, working_set_limit_bytes)
    }

    /// Ask the renderer to draw the latest chart state. Decoration-only
    /// changes reuse the active accumulation; data, series, view, target,
    /// and chunk-budget changes replace it after successful preflight.
    #[wasm_bindgen(js_name = _requestAutoStreamingChart)]
    pub fn request_auto_streaming_chart(
        &mut self,
        chart: &str,
        #[wasm_bindgen(js_name = maxPrimitivesPerChunk)] max_primitives_per_chunk: f64,
    ) -> Result<AutoStreamingRequestResult, JsValue> {
        self.chart(chart)?
            .request_auto_streaming_chart(max_primitives_per_chunk)
    }

    /// Advance at most one renderer-selected automatic chunk. The typed
    /// arrays are borrowed only for this call.
    #[wasm_bindgen(js_name = _autoStreamChartStep)]
    pub fn auto_stream_chart_step(
        &mut self,
        chart: &str,
        ids: Vec<String>,
        revisions: Vec<f64>,
        sources: js_sys::Array,
    ) -> Result<StreamingStepResult, JsValue> {
        self.chart(chart)?
            .auto_stream_chart_step(ids, revisions, sources)
    }

    /// Register replayable stream metadata without requiring a complete
    /// typed array at the wasm boundary. Payload ranges are supplied only
    /// after the renderer requests them.
    #[wasm_bindgen(js_name = registerStreamingColumnSources)]
    pub fn register_streaming_column_sources(
        &mut self,
        chart: &str,
        ids: Vec<String>,
        revisions: Vec<f64>,
        lengths: Vec<f64>,
        encodings: Vec<String>,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .register_streaming_column_sources(ids, revisions, lengths, encodings)
    }

    /// Replace existing stream metadata. The new revision becomes live
    /// only after the renderer accepts the whole batch.
    #[wasm_bindgen(js_name = replaceStreamingColumnSources)]
    pub fn replace_streaming_column_sources(
        &mut self,
        chart: &str,
        ids: Vec<String>,
        revisions: Vec<f64>,
        lengths: Vec<f64>,
        encodings: Vec<String>,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .replace_streaming_column_sources(ids, revisions, lengths, encodings)
    }

    /// Start a two-phase resident or mixed closure replacement. Existing
    /// authority remains live until the range cursor completes.
    #[wasm_bindgen(js_name = _requestResidentStreamHandoff)]
    pub fn request_resident_stream_handoff(
        &mut self,
        chart: &str,
        ids: Vec<String>,
        revisions: Vec<f64>,
        lengths: Vec<f64>,
        encodings: Vec<String>,
        #[wasm_bindgen(js_name = maxPrimitivesPerChunk)] max_primitives_per_chunk: f64,
    ) -> Result<AutoStreamingRequestResult, JsValue> {
        self.chart(chart)?.request_resident_stream_handoff(
            ids,
            revisions,
            lengths,
            encodings,
            max_primitives_per_chunk,
        )
    }

    /// Reserve or inspect the next exact range request. Repeated calls
    /// return the same ranges until `_autoStreamChartSubmitRanges`.
    #[wasm_bindgen(js_name = _autoStreamChartRequestRanges)]
    pub fn auto_stream_chart_request_ranges(
        &mut self,
        chart: &str,
    ) -> Result<AutoStreamingRangeRequestResult, JsValue> {
        self.chart(chart)?.auto_stream_chart_request_ranges()
    }

    /// Independent selected-row request; it never advances the data cursor.
    #[wasm_bindgen(js_name = _streamSelectionRequestRanges)]
    pub fn stream_selection_request_ranges(
        &mut self,
        chart: &str,
    ) -> Result<AutoStreamingRangeRequestResult, JsValue> {
        self.chart(chart)?.stream_selection_request_ranges()
    }

    #[wasm_bindgen(js_name = _streamSelectionSubmitRanges)]
    pub fn stream_selection_submit_ranges(
        &mut self,
        chart: &str,
        request: &AutoStreamingRangeRequestResult,
        ids: Vec<String>,
        revisions: Vec<f64>,
        #[wasm_bindgen(js_name = sourceLengths)] source_lengths: Vec<f64>,
        offsets: Vec<f64>,
        sources: js_sys::Array,
    ) -> Result<(), JsValue> {
        self.chart(chart)?.stream_selection_submit_ranges(
            request,
            ids,
            revisions,
            source_lengths,
            offsets,
            sources,
        )
    }

    #[wasm_bindgen(js_name = _discardStreamSelectionRequest)]
    pub fn discard_stream_selection_request(
        &mut self,
        request: &AutoStreamingRangeRequestResult,
    ) -> Result<(), JsValue> {
        self.renderer.web_discard_stream_selection_request(request)
    }

    #[wasm_bindgen(js_name = _suspendStreamSelection)]
    pub fn suspend_stream_selection(&mut self, chart: &str) -> Result<(), JsValue> {
        self.chart(chart)?.suspend_stream_selection()
    }

    /// Submit exactly the typed-array chunks named by the pending range
    /// request. The arrays are borrowed for this call only.
    #[wasm_bindgen(js_name = _autoStreamChartSubmitRanges)]
    pub fn auto_stream_chart_submit_ranges(
        &mut self,
        chart: &str,
        ids: Vec<String>,
        revisions: Vec<f64>,
        #[wasm_bindgen(js_name = sourceLengths)] source_lengths: Vec<f64>,
        offsets: Vec<f64>,
        sources: js_sys::Array,
    ) -> Result<StreamingStepResult, JsValue> {
        self.chart(chart)?.auto_stream_chart_submit_ranges(
            ids,
            revisions,
            source_lengths,
            offsets,
            sources,
        )
    }

    /// Queue cancellation only when an automatic stream is active.
    ///
    /// Returns a plain string, not JSON.
    #[wasm_bindgen(js_name = interruptRender, unchecked_return_type = "\"stream_cancel_queued\" | \"resident\"")]
    pub fn interrupt_render(&mut self, chart: &str) -> Result<String, JsValue> {
        self.chart(chart)?.interrupt_render()
    }

    /// Register N replayable typed-array columns without uploading or
    /// retaining their contents. Each source must be a `Float32Array` or
    /// `Float64Array`; the latter uses the renderer's hi/lo encoding.
    #[wasm_bindgen(js_name = registerStreamingColumns)]
    pub fn register_streaming_columns(
        &mut self,
        chart: &str,
        ids: Vec<String>,
        revisions: Vec<f64>,
        sources: js_sys::Array,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .register_streaming_columns(ids, revisions, sources)
    }

    /// Atomically publish newer revisions for existing streamed columns.
    /// The renderer still retains no JavaScript typed-array reference.
    #[wasm_bindgen(js_name = replaceStreamingColumns)]
    pub fn replace_streaming_columns(
        &mut self,
        chart: &str,
        ids: Vec<String>,
        revisions: Vec<f64>,
        sources: js_sys::Array,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .replace_streaming_columns(ids, revisions, sources)
    }

    /// Normalize a complete referenced-column closure from resident or
    /// mixed authority to exact streamed metadata. The typed arrays are
    /// borrowed only for the atomic transition and are not retained by
    /// Rust; the high-level JS executor keeps the replayable references.
    #[wasm_bindgen(js_name = demoteAutoResidentColumns)]
    pub fn demote_auto_resident_columns(
        &mut self,
        chart: &str,
        ids: Vec<String>,
        revisions: Vec<f64>,
        sources: js_sys::Array,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .demote_auto_resident_columns(ids, revisions, sources)
    }

    /// Start or restart this chart's exact streaming surface and renderer-
    /// owned CPU cursor. No LOD or downsampling is performed.
    #[wasm_bindgen(js_name = _beginStreaming)]
    pub fn begin_streaming(
        &mut self,
        chart: &str,
        #[wasm_bindgen(js_name = maxPrimitivesPerChunk)] max_primitives_per_chunk: f64,
    ) -> Result<(), JsValue> {
        self.chart(chart)?.begin_streaming(max_primitives_per_chunk)
    }

    /// Advance at most one renderer-selected chunk. `sources` contains the
    /// original replayable typed arrays; only the requested range is read
    /// directly into mapped staging, and no owned CPU data mirror is made.
    #[wasm_bindgen(js_name = _streamStep)]
    pub fn stream_step(
        &mut self,
        chart: &str,
        ids: Vec<String>,
        revisions: Vec<f64>,
        sources: js_sys::Array,
    ) -> Result<StreamingStepResult, JsValue> {
        self.chart(chart)?.stream_step(ids, revisions, sources)
    }

    #[wasm_bindgen(js_name = _cancelStreaming)]
    pub fn cancel_streaming(&mut self, chart: &str) -> Result<(), JsValue> {
        self.chart(chart)?.cancel_streaming()
    }

    /// Cancel this chart and resolve only after its submitted work and
    /// retired renderer-owned surfaces have crossed the completion fence.
    #[wasm_bindgen(js_name = _cancelStreamingAndWait)]
    pub async fn cancel_streaming_and_wait(&mut self, chart: String) -> Result<(), JsValue> {
        self.chart(&chart)?.cancel_streaming_and_wait().await
    }

    #[wasm_bindgen(js_name = _setStreamChunkBudget)]
    pub fn set_stream_chunk_budget(&mut self, chart: &str, primitives: f64) -> Result<(), JsValue> {
        self.chart(chart)?.set_stream_chunk_budget(primitives)
    }

    /// Wake after work already submitted to this queue completes. The
    /// returned promise owns only its completion receiver, not a chart or
    /// renderer borrow. Resolving does not service receipts or draw a frame.
    ///
    #[wasm_bindgen(
        js_name = _streamingGpuReady,
        unchecked_return_type = "Promise<void>"
    )]
    pub fn streaming_gpu_ready(&mut self) -> js_sys::Promise {
        self.renderer.web_streaming_gpu_ready()
    }

    /// Pure metadata inspection; does not poll, reserve a range, or draw.
    ///
    #[wasm_bindgen(js_name = streamStatus, unchecked_return_type = "FiggyJson")]
    pub fn stream_status(&mut self, chart: &str) -> Result<String, JsValue> {
        self.chart(chart)?.stream_status()
    }

    /// Metadata-only admission for incoming columns; no payload is read,
    /// registered, uploaded, or reserved. Chart-derived buffers are excluded.
    ///
    /// Sizes are in bytes.
    #[wasm_bindgen(js_name = inspectColumnAdmission, unchecked_return_type = "FiggyJson")]
    pub fn inspect_column_admission(&mut self, lengths: Vec<f64>) -> Result<String, JsValue> {
        self.renderer.web_inspect_column_admission(lengths)
    }

    #[wasm_bindgen(js_name = streamingCapabilities, unchecked_return_type = "FiggyJson")]
    pub fn streaming_capabilities(&mut self, chart: &str) -> Result<String, JsValue> {
        Ok(self.chart(chart)?.streaming_capabilities())
    }

    /// Whether a candidate document could stream (#311), checked with the
    /// renderer's own streaming rules (`Renderer::inspect_streaming_candidate`,
    /// the rules `streamingCapabilities` applies to the current chart)
    /// without changing anything: no state is read but the two JSON
    /// strings, and the candidate need not be valid for this chart's columns.
    /// Returns `{ "supported": true, "reason": null }` or
    /// `{ "supported": false, "reason": "<the first rule it breaks>" }`.
    /// JSON that does not parse as a `Config` or a series list throws.
    ///
    /// JS: `const { supported, reason } = JSON.parse(chart.inspectStreamingCapabilities(cfg, series));`
    #[wasm_bindgen(js_name = inspectStreamingCapabilities)]
    pub fn inspect_streaming_capabilities(
        &mut self,
        #[wasm_bindgen(js_name = configJson)] config_json: &str,
        #[wasm_bindgen(js_name = seriesJson)] series_json: &str,
    ) -> Result<String, JsValue> {
        self.renderer
            .web_inspect_streaming_capabilities(config_json, series_json)
    }

    /// Synchronous fit request routing, allowing the facade to wait for
    /// renderer progress without holding a wasm mutable borrow.
    #[wasm_bindgen(js_name = _requestStreamAutoFit)]
    pub fn request_stream_auto_fit(&mut self, chart: &str, padding: f64) -> Result<bool, JsValue> {
        self.chart(chart)?.request_stream_auto_fit(padding)
    }

    #[wasm_bindgen(js_name = streamingUsage)]
    pub fn streaming_usage(&mut self) -> StreamingUsageResult {
        self.renderer.web_streaming_usage()
    }

    #[wasm_bindgen(js_name = _streamOperationRequestRanges)]
    pub fn stream_operation_request_ranges(
        &mut self,
        chart: &str,
        handle: &StreamingOperationHandle,
    ) -> Result<AutoStreamingRangeRequestResult, JsValue> {
        self.chart(chart)?.stream_operation_request_ranges(handle)
    }

    #[wasm_bindgen(js_name = _setStreamOperationChunkBudget)]
    pub fn set_stream_operation_chunk_budget(
        &mut self,
        chart: &str,
        handle: &StreamingOperationHandle,
        #[wasm_bindgen(js_name = maxPrimitives)] max_primitives: f64,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_stream_operation_chunk_budget(handle, max_primitives)
    }

    #[wasm_bindgen(js_name = _streamOperationSubmitRanges)]
    pub fn stream_operation_submit_ranges(
        &mut self,
        chart: &str,
        handle: &StreamingOperationHandle,
        ids: Vec<String>,
        revisions: Vec<f64>,
        #[wasm_bindgen(js_name = sourceLengths)] source_lengths: Vec<f64>,
        offsets: Vec<f64>,
        sources: js_sys::Array,
    ) -> Result<StreamingStepResult, JsValue> {
        self.chart(chart)?.stream_operation_submit_ranges(
            handle,
            ids,
            revisions,
            source_lengths,
            offsets,
            sources,
        )
    }

    #[wasm_bindgen(js_name = _cancelStreamOperationAndWait)]
    pub async fn cancel_stream_operation_and_wait(
        &mut self,
        handle: &StreamingOperationHandle,
    ) -> Result<(), JsValue> {
        self.renderer
            .web_cancel_stream_operation_and_wait(handle)
            .await
    }
}

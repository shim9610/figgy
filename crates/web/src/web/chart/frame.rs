//! `FiggyChart`'s frame loop, readiness waits, resize and prewarm.

use super::*;

#[cfg(feature = "debug-api")]
#[wasm_bindgen]
impl FiggyChart {
    /// Wait until previously submitted GPU work has finished. Does not
    /// draw. Used to separate an earlier compute submit from the next
    /// render submit when measuring startup. A diagnostic: built with the
    /// `debug-api` feature only (#499).
    #[wasm_bindgen(js_name = waitSubmittedWork)]
    pub async fn wait_submitted_work(&self) -> Result<(), JsValue> {
        self.renderer.wait_submitted_work().await.map_err(js_err)
    }
}

#[wasm_bindgen]
impl FiggyChart {
    // ---- frame / resize / export ----

    /// Compile the drawable-series fit-bound engine without drawing, and
    /// the stacked category-bar reduction when the chart draws a stacked
    /// group (#466). On wasm this uses `createComputePipelineAsync`. Series
    /// registration and drawing do not do this; `autoFitAll` does.
    #[wasm_bindgen(js_name = ensureExtentEngine)]
    pub async fn ensure_extent_engine(&mut self) -> Result<(), JsValue> {
        self.renderer
            .ensure_errorbar_extent_engine()
            .await
            .map_err(js_err)
    }

    /// Submit the current chart if it is dirty, then wait until that GPU
    /// work has finished. Hosts should keep a loading overlay up until
    /// this resolves. The wait does not remove a main-thread Dawn/driver
    /// freeze; it only reports first-submit completion. While a series'
    /// pipelines still compile in the background its frame leaves it out
    /// (#299); this draws again as they resolve and settles with the frame
    /// that holds every series.
    ///
    /// JS: `await chart.firstFrameReady();`
    #[wasm_bindgen(js_name = firstFrameReady)]
    pub async fn first_frame_ready(&mut self) -> Result<(), JsValue> {
        self.draw_until_complete().await?;
        renderer::wait_browser_submitted_work(self.renderer.queue())
            .await
            .map_err(|error| web_error("gpu_wait", error))?;
        Ok(())
    }

    /// Draw until a frame draws every series (#299). A frame that left a
    /// series out while its pipelines compile waits for a compile to change
    /// state, then draws again. A frame leaves a series out only while one
    /// of its compiles is waiting or compiling, and every compile ends
    /// (ready, rejected, device lost, superseded or cancelled), so this ends.
    async fn draw_until_complete(&mut self) -> Result<(), JsValue> {
        self.frame()?;
        while !self.renderer.frame_complete() {
            if self.renderer.compiles_pending() {
                self.renderer.compile_progress().await;
            }
            self.redraw_pending = true;
            self.frame()?;
            if !self.renderer.frame_complete() && !self.renderer.compiles_pending() {
                // Nothing is compiling, yet a series was left out: no
                // compile will ever wake this wait.
                return Err(web_error(
                    "internal",
                    "a series waits for a pipeline that no compile is pending for",
                ));
            }
        }
        Ok(())
    }

    /// Resolves once a frame draws every series of the chart (#299),
    /// drawing again as the pipelines it waits for compile. It rejects with
    /// an `Error` carrying `label`, `kind` and `message` when one of those
    /// compiles failed (see [`Self::pipeline_failures`]); the chart still
    /// draws that series, and the draw reports the error as usual.
    ///
    /// JS: `await chart.seriesReady();`
    #[wasm_bindgen(js_name = seriesReady)]
    pub async fn series_ready(&mut self) -> Result<(), JsValue> {
        self.draw_until_complete().await?;
        self.renderer.series_ready().await.map_err(readiness_error)
    }

    /// Resolves once every background compile scheduled so far has ended
    /// (#299). It rejects like [`Self::series_ready`] with the first that
    /// failed. It draws nothing.
    ///
    /// JS: `await chart.pipelinesReady();`
    #[wasm_bindgen(js_name = pipelinesReady)]
    pub async fn pipelines_ready(&mut self) -> Result<(), JsValue> {
        self.renderer
            .pipelines_ready()
            .await
            .map_err(readiness_error)
    }

    /// Whether the last frame drew every series of the chart (#299): false
    /// while a series waits for its pipelines' background compile, which
    /// the frames that follow draw as they resolve.
    #[wasm_bindgen(js_name = frameComplete)]
    pub fn frame_complete(&self) -> bool {
        self.renderer.frame_complete()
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
    pub fn pipeline_status(&self) -> Result<JsValue, JsValue> {
        let status = self.renderer.pipeline_status();
        let object = js_sys::Object::new();
        js_sys::Reflect::set(&object, &"screen".into(), &counts_object(status.screen)?)?;
        js_sys::Reflect::set(&object, &"all".into(), &counts_object(status.all)?)?;
        js_sys::Reflect::set(
            &object,
            &"frame_complete".into(),
            &status.frame_complete.into(),
        )?;
        Ok(object.into())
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
    pub fn pipeline_failures(&self) -> Result<js_sys::Array, JsValue> {
        let array = js_sys::Array::new();
        for failure in self.renderer.pipeline_failures() {
            array.push(&failure_object(&failure)?);
        }
        Ok(array)
    }

    /// A handle on the chart's background pipeline compiles that does not
    /// borrow the chart (#315): see [`FiggyReadiness`]. Its waits leave the
    /// chart free for `pipelineStatus()`, `frame()`, `resize()` and
    /// `free()`; once the chart is freed they reject with a
    /// `"chart disposed"` `Error`. `seriesReady()`, `pipelinesReady()` and
    /// `firstFrameReady()` on the chart keep working as before.
    ///
    /// JS: `const readiness = chart.readiness(); await readiness.pipelinesReady();`
    pub fn readiness(&self) -> FiggyReadiness {
        FiggyReadiness {
            readiness: self.renderer.pipeline_readiness(),
        }
    }

    /// Prepare the resident Cartesian pipeline groups while reporting the
    /// current stage as `{ scope, stage, phase }` objects. Separate bounded
    /// renderers, nonresident matrix/tile pipelines and future chart-specific
    /// allocations are outside this scope. The chart is mutably
    /// borrowed until the Promise settles; hosts must keep their normal
    /// async busy gate active and queue chart work rather than calling the
    /// kernel from the callback. An exception the callback throws rejects
    /// the returned promise with it once the prewarm returns; later stages
    /// are not reported.
    #[wasm_bindgen(js_name = prewarmAllWithProgress)]
    pub async fn prewarm_all_with_progress(
        &mut self,
        #[wasm_bindgen(js_name = onEvent, unchecked_param_type = "FiggyInitProgressCallback")]
        on_event: js_sys::Function,
    ) -> Result<(), JsValue> {
        let mut failed = None;
        let mut observer = |event| observe_init_progress(Some(&on_event), event, &mut failed);
        let prewarmed = self
            .renderer
            .prewarm_all(renderer::PrewarmOptions::new().with_observer(&mut observer))
            .await
            .map_err(js_err);
        if let Some(error) = failed {
            return Err(error);
        }
        prewarmed?;
        self.request_host_redraw();
        Ok(())
    }

    /// Prepare the same resident Cartesian groups as prewarm_all_with_progress,
    /// without a progress callback. The host must prevent other calls on this
    /// kernel until the Promise settles; wasm-bindgen does not queue them.
    #[wasm_bindgen(js_name = prewarmAll)]
    pub async fn prewarm_all(&mut self) -> Result<(), JsValue> {
        self.renderer
            .prewarm_all(renderer::PrewarmOptions::new())
            .await
            .map_err(js_err)?;
        self.request_host_redraw();
        Ok(())
    }

    /// Process pending pool maintenance and draw only when visual state is
    /// dirty. A clean rAF tick returns before touching the pool or surface.
    pub fn frame(&mut self) -> Result<(), JsValue> {
        self.renderer
            .sync_external_invalidations()
            .map_err(js_err)?;
        // A range link exit fit whose gather has completed writes its
        // exits (#357): the series edit makes this frame draw them.
        self.renderer.service_link_exit_fits().map_err(js_err)?;
        // A radius label fit whose gather has completed writes the ray
        // (#417): the config edit makes this frame draw it.
        self.renderer.service_radial_label_fits().map_err(js_err)?;
        let current_stamp = self.render_stamp()?;
        let renderer_dirty = current_stamp.needs_draw_since(self.last_presented_stamp.as_ref());
        let raster_dirty = current_stamp.needs_raster_since(self.last_presented_stamp.as_ref());
        // The annotation layer has its own raster revision: an item edit
        // or a changed annotation selection redraws the two annotation
        // textures only; `refresh_axis` redoes them with the axis raster.
        let annotation_dirty = current_stamp
            .needs_annotation_raster_since(self.last_presented_stamp.as_ref())
            || self.annotation_selection_dirty;
        // A pipeline a left-out series waited for has compiled: draw again,
        // so the chart fills in without a host call (#299).
        let decision = frame_decision(
            renderer_dirty,
            raster_dirty,
            self.view_dirty,
            self.redraw_pending || self.renderer.compile_redraw_due(),
            self.renderer.has_pending_maintenance(),
        );
        let refresh_raster = match decision {
            FrameDecision::Clean => return Ok(()),
            FrameDecision::MaintenanceOnly => {
                let _ = self
                    .renderer
                    .process_pending_maintenance()
                    .map_err(js_err)?;
                return Ok(());
            }
            FrameDecision::Draw { refresh_raster } => refresh_raster,
        };

        let _ = self
            .renderer
            .process_pending_maintenance()
            .map_err(js_err)?;
        let current_stamp = self.render_stamp()?;

        // Browser resize is preview zoom, not a document mutation. The
        // stored chart remains the export SSoT; the live canvas renders a
        // scaled/letterboxed display chart derived from it.
        // `draw_registered` redraws the text and axis raster itself when the
        // chart, its selection or its display placement changed (#265).
        if (annotation_dirty && !refresh_raster)
            || self.view.annotation_selected() != self.selected_annotation
            || self.view.annotation_snap_guides() != self.annotation_guides
        {
            // The display chart is built only for the annotation layer it
            // redraws, not on every drawn frame (#442).
            let (display_config, panel_rect, _) = self.display_config()?;
            let display_chart = Chart::new(display_config.into_owned());
            self.renderer
                .refresh_annotations(
                    &mut self.view,
                    &display_chart,
                    panel_rect,
                    renderer::AnnotationRefresh::new()
                        .with_selected(self.selected_annotation)
                        .with_guides(self.annotation_guides),
                )
                .map_err(js_err)?;
        }

        // The renderer draws the chart at the display placement set by
        // `ChartMut::set_display`, skipping a series whose source is not
        // resident (#160).
        match self.monotonic {
            #[cfg(feature = "monotonic")]
            Some(chart) => self.renderer.draw_monotonic(
                self.clear_color,
                &mut [renderer::MonotonicChartDrawItem {
                    chart,
                    view: &mut self.view,
                }],
            ),
            _ => self.renderer.draw_registered(
                self.clear_color,
                &mut [RegisteredChartDrawItem {
                    chart_id: self.chart_id,
                    view: &mut self.view,
                }],
            ),
        }
        .map_err(js_err)?;

        // Only a successfully submitted/presented draw advances the
        // renderer-issued onscreen stamp. Any earlier failure leaves the
        // frame dirty so the next persistent rAF retries it.
        consume_successful_frame(&mut self.view_dirty, &mut self.redraw_pending);
        self.annotation_selection_dirty = false;
        self.last_presented_stamp = Some(current_stamp);
        Ok(())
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
        #[wasm_bindgen(unchecked_param_type = "FiggyColor")] color: JsValue,
    ) -> Result<(), JsValue> {
        // Read as numbers, not through JSON, so a non-finite component
        // reaches the clamp below instead of failing as `null`.
        let refused = || {
            web_error(
                "clear_color",
                "the clear colour must be an { r, g, b, a } object of numbers",
            )
        };
        if !color.is_object() {
            return Err(refused());
        }
        let component = |name: &str| -> Result<f32, JsValue> {
            js_sys::Reflect::get(&color, &JsValue::from_str(name))
                .ok()
                .and_then(|value| value.as_f64())
                .map(|value| value as f32)
                .ok_or_else(refused)
        };
        let (r, g, b, a) = (
            component("r")?,
            component("g")?,
            component("b")?,
            component("a")?,
        );
        let unit = |c: f32| {
            if c.is_finite() {
                c.clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        self.clear_color = Color::from_rgba(unit(r), unit(g), unit(b), unit(a));
        self.request_host_redraw();
        Ok(())
    }

    /// Refuses a surface the device cannot hold: a side past
    /// `max_texture_dimension_2d` (a negative JavaScript number arrives as
    /// a huge `u32`). The browser reports such a configuration only later,
    /// through the uncaptured-error handler, so it is checked first.
    pub(in crate::web) fn check_surface_size(&self, w: u32, h: u32) -> Result<(), JsValue> {
        let max = self.renderer.device().limits().max_texture_dimension_2d;
        if w > max || h > max {
            return Err(web_error(
                "invalid_chart_area",
                format!("a {w} x {h} surface exceeds the device's {max} px texture limit"),
            ));
        }
        Ok(())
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
        #[wasm_bindgen(unchecked_optional_param_type = "FiggyMonotonicSource[]")] sources: Option<
            js_sys::Array,
        >,
    ) -> Result<(), JsValue> {
        #[cfg(feature = "monotonic")]
        if self.fit_monotonic_layout(sources)? {
            return self.sync_hitmap();
        }
        #[cfg(not(feature = "monotonic"))]
        let _ = sources;
        let config = self.chart_config()?;
        let measure = renderer::CpuTextMeasure::for_style(&config.draw_style);
        let laid_out = renderer::layout::auto_layout(config, &measure);
        self.renderer
            .chart_mut(self.chart_id)
            .and_then(|mut chart| chart.set_config(laid_out))
            .map_err(js_err)?;
        // The links' exits in the new layout (#357): written by the frame
        // that finds their GPU gather complete.
        self.renderer
            .chart_mut(self.chart_id)
            .and_then(|mut chart| chart.fit_link_exits())
            .map_err(js_err)?;
        self.request_host_redraw();
        self.sync_hitmap()
    }

    /// Resize the swap chain viewport. The chart Config keeps its
    /// document/export `chart_area`; live rendering scales that logical
    /// document into this surface.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), JsValue> {
        let (w, h) = (width.max(1), height.max(1));
        // A monotonic chart resizes through its resize call (#271): with no
        // sources it is refused when a group's mapping would move
        // (`resize_monotonic` takes them).
        #[cfg(feature = "monotonic")]
        if self.monotonic.is_some() {
            return self.resize_monotonic(w, h, js_sys::Array::new(), JsValue::UNDEFINED);
        }
        self.check_surface_size(w, h)?;
        self.renderer
            .chart_mut(self.chart_id)
            .and_then(|mut chart| chart.set_display(Some((w, h))))
            .map_err(js_err)?;
        if let Err(error) = self.renderer.resize(w, h) {
            // Atomic: the display goes back to the surface it still has.
            self.renderer
                .chart_mut(self.chart_id)
                .and_then(|mut chart| chart.set_display(Some(self.surface_size)))
                .map_err(js_err)?;
            return Err(js_err(error));
        }
        self.surface_size = (w, h);
        self.view_dirty = true;
        Ok(())
    }
}

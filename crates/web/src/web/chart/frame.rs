//! `FiggyChart`'s frame loop, readiness waits, resize and prewarm.

use super::*;

#[cfg(feature = "debug-api")]
impl ChartCtx<'_> {}

impl ChartCtx<'_> {
    // ---- frame / resize / export ----

    /// One step of a wait for a frame that draws every series (#299,
    /// #722): draw (again, when `again`, though nothing changed), and
    /// report whether the frame drew every series. A frame leaves a series
    /// out only while one of its compiles is waiting or compiling, and
    /// every compile ends (ready, rejected, device lost, superseded or
    /// cancelled), so a host that awaits the page's readiness between steps
    /// reaches a complete frame. The JS `FiggyPage.firstFrameReady` and
    /// `seriesReady` run the steps without holding the page.
    pub(crate) fn draw_step(&mut self, again: bool) -> Result<bool, JsValue> {
        if again {
            self.c.redraw_pending = true;
        }
        self.frame()?;
        if self.renderer.frame_complete() {
            return Ok(true);
        }
        if !self.renderer.compiles_pending() {
            // Nothing is compiling, yet a series was left out: no compile
            // will ever wake the wait.
            return Err(web_error(
                "internal",
                "a series waits for a pipeline that no compile is pending for",
            ));
        }
        Ok(false)
    }

    pub(crate) async fn prewarm_all_with_progress(
        &mut self,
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

    pub(crate) async fn prewarm_all(&mut self) -> Result<(), JsValue> {
        self.renderer
            .prewarm_all(renderer::PrewarmOptions::new())
            .await
            .map_err(js_err)?;
        self.request_host_redraw();
        Ok(())
    }

    pub(crate) fn frame(&mut self) -> Result<(), JsValue> {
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
        let renderer_dirty = current_stamp.needs_draw_since(self.c.last_presented_stamp.as_ref());
        let raster_dirty = current_stamp.needs_raster_since(self.c.last_presented_stamp.as_ref());
        // The annotation layer has its own raster revision: an item edit
        // or a changed annotation selection redraws the two annotation
        // textures only; `refresh_axis` redoes them with the axis raster.
        let annotation_dirty = current_stamp
            .needs_annotation_raster_since(self.c.last_presented_stamp.as_ref())
            || self.c.annotation_selection_dirty;
        // A pipeline a left-out series waited for has compiled: draw again,
        // so the chart fills in without a host call (#299).
        let decision = frame_decision(
            renderer_dirty,
            raster_dirty,
            self.c.view_dirty,
            self.c.redraw_pending || self.renderer.compile_redraw_due(),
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
            || self.c.view.annotation_selected() != self.c.selected_annotation
            || self.c.view.annotation_snap_guides() != self.c.annotation_guides
        {
            // The display chart is built only for the annotation layer it
            // redraws, not on every drawn frame (#442).
            let (display_config, panel_rect, _) = self.display_config()?;
            let display_chart = Chart::new(display_config.into_owned());
            self.renderer
                .refresh_annotations(
                    &mut self.c.view,
                    &display_chart,
                    panel_rect,
                    renderer::AnnotationRefresh::new()
                        .with_selected(self.c.selected_annotation)
                        .with_guides(self.c.annotation_guides),
                )
                .map_err(js_err)?;
        }

        // The renderer draws the chart at the display placement set by
        // `ChartMut::set_display`, skipping a series whose source is not
        // resident (#160).
        match self.c.monotonic {
            #[cfg(feature = "monotonic")]
            Some(chart) => self.surface.draw_monotonic(
                self.renderer,
                self.c.clear_color,
                &mut [renderer::MonotonicChartDrawItem {
                    chart,
                    view: &mut self.c.view,
                }],
            ),
            _ => self.surface.draw_registered(
                self.renderer,
                self.c.clear_color,
                &mut [RegisteredChartDrawItem {
                    chart_id: self.c.chart_id,
                    view: &mut self.c.view,
                }],
            ),
        }
        .map_err(js_err)?;

        // Only a successfully submitted/presented draw advances the
        // renderer-issued onscreen stamp. Any earlier failure leaves the
        // frame dirty so the next persistent rAF retries it.
        consume_successful_frame(&mut self.c.view_dirty, &mut self.c.redraw_pending);
        self.c.annotation_selection_dirty = false;
        self.c.last_presented_stamp = Some(current_stamp);
        Ok(())
    }

    pub(crate) fn set_clear_color(&mut self, color: JsValue) -> Result<(), JsValue> {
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
        self.c.clear_color = Color::from_rgba(unit(r), unit(g), unit(b), unit(a));
        self.request_host_redraw();
        Ok(())
    }

    pub(crate) fn fit_layout(&mut self, sources: Option<js_sys::Array>) -> Result<(), JsValue> {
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
            .chart_mut(self.c.chart_id)
            .and_then(|mut chart| chart.set_config(laid_out))
            .map_err(js_err)?;
        // The links' exits in the new layout (#357): written by the frame
        // that finds their GPU gather complete.
        self.renderer
            .chart_mut(self.c.chart_id)
            .and_then(|mut chart| chart.fit_link_exits())
            .map_err(js_err)?;
        self.request_host_redraw();
        self.sync_hitmap()
    }

    pub(crate) fn resize(&mut self, width: u32, height: u32) -> Result<(), JsValue> {
        let (w, h) = (width.max(1), height.max(1));
        // A monotonic chart resizes through its resize call (#271): with no
        // sources it is refused when a group's mapping would move
        // (`resize_monotonic` takes them).
        #[cfg(feature = "monotonic")]
        if self.c.monotonic.is_some() {
            return self.resize_monotonic(w, h, js_sys::Array::new(), JsValue::UNDEFINED);
        }
        self.renderer.web_check_surface_size(w, h)?;
        self.renderer
            .chart_mut(self.c.chart_id)
            .and_then(|mut chart| chart.set_display(Some((w, h))))
            .map_err(js_err)?;
        if let Err(error) = self.surface.resize(self.renderer, w, h) {
            // Atomic: the display goes back to the surface it still has.
            self.renderer
                .chart_mut(self.c.chart_id)
                .and_then(|mut chart| chart.set_display(Some(self.c.surface_size)))
                .map_err(js_err)?;
            return Err(js_err(error));
        }
        self.c.surface_size = (w, h);
        self.c.view_dirty = true;
        Ok(())
    }
}

/// The page-level calls of this file (#722): they read and write the
/// renderer only, never a chart's state.
pub(in crate::web) trait FramePage {
    fn web_submitted_work(&self) -> js_sys::Promise;
    async fn web_ensure_extent_engine(&mut self) -> Result<(), JsValue>;
    fn web_pipelines_ready(&self) -> js_sys::Promise;
    fn web_frame_complete(&self) -> bool;
    fn web_pipeline_status(&self) -> Result<JsValue, JsValue>;
    fn web_pipeline_failures(&self) -> Result<js_sys::Array, JsValue>;
    fn web_readiness(&self) -> FiggyReadiness;
    fn web_check_surface_size(&self, w: u32, h: u32) -> Result<(), JsValue>;
}

impl FramePage for WindowedRenderer<'static> {
    fn web_submitted_work(&self) -> js_sys::Promise {
        let queue = self.queue().clone();
        wasm_bindgen_futures::future_to_promise(async move {
            renderer::wait_browser_submitted_work(&queue)
                .await
                .map_err(|error| web_error("gpu_wait", error))?;
            Ok(JsValue::UNDEFINED)
        })
    }

    async fn web_ensure_extent_engine(&mut self) -> Result<(), JsValue> {
        self.ensure_errorbar_extent_engine().await.map_err(js_err)
    }

    fn web_pipelines_ready(&self) -> js_sys::Promise {
        self.web_readiness().pipelines_ready()
    }

    fn web_frame_complete(&self) -> bool {
        self.frame_complete()
    }

    fn web_pipeline_status(&self) -> Result<JsValue, JsValue> {
        let status = self.pipeline_status();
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

    fn web_pipeline_failures(&self) -> Result<js_sys::Array, JsValue> {
        let array = js_sys::Array::new();
        for failure in self.pipeline_failures() {
            array.push(&failure_object(&failure)?);
        }
        Ok(array)
    }

    fn web_readiness(&self) -> FiggyReadiness {
        FiggyReadiness {
            readiness: self.pipeline_readiness(),
        }
    }

    fn web_check_surface_size(&self, w: u32, h: u32) -> Result<(), JsValue> {
        let max = self.device().limits().max_texture_dimension_2d;
        if w > max || h > max {
            return Err(web_error(
                "invalid_chart_area",
                format!("a {w} x {h} surface exceeds the device's {max} px texture limit"),
            ));
        }
        Ok(())
    }
}

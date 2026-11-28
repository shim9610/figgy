//! A renderer bound to a window surface: WindowedRenderer and the
//! for_window constructors.

use super::*;

/// Returned by `Renderer::for_window`. The caller never touches the surface,
/// surface config, encoder, or render pass — just calls `draw` per frame.
///
/// This type owns what the surface needs: its size and format (`resize`),
/// its replacement after a loss (`replace_surface`),
/// the frame draws (`draw`, `draw_registered`, `draw_prepared`,
/// `first_frame_ready`) and the picks placed in the surface
/// (`pick_chart_at`, `pick_chart_data_at`). Everything else is the
/// [`Renderer`]'s, reached through `Deref` and `DerefMut`; every `Renderer`
/// call reports its own GPU error, so nothing is forwarded by hand (#160).
/// [`Renderer::ensure_target_format`] changes the pipelines' format, not
/// the surface's; `resize` sets them back to the surface's format.
pub struct WindowedRenderer<'w> {
    pub(super) inner: Renderer,
    pub(super) surface: wgpu::Surface<'w>,
    pub(super) surface_config: wgpu::SurfaceConfiguration,
    pub(super) msaa_target: Option<MsaaTarget>,
    /// Instance and adapter must outlive the surface; keep them pinned here.
    pub(super) _instance: wgpu::Instance,
    pub(super) _adapter: wgpu::Adapter,
}

impl<'w> WindowedRenderer<'w> {
    /// The instance this window's surface was created from: another
    /// surface drawn with [`Renderer::renderer_device`] (another canvas,
    /// #313) is created from it.
    pub fn instance(&self) -> &wgpu::Instance {
        &self._instance
    }

    /// The adapter this window's device was requested from: another
    /// surface drawn with [`Renderer::renderer_device`] is configured for it.
    pub fn adapter(&self) -> &wgpu::Adapter {
        &self._adapter
    }

    pub fn surface_size(&self) -> (u32, u32) {
        (self.surface_config.width, self.surface_config.height)
    }

    pub fn surface_format(&self) -> wgpu::TextureFormat {
        self.surface_config.format
    }

    /// Pick chart `id` at a surface pixel, through the placement the
    /// window's draws give it (#469): the display set with
    /// [`Renderer::set_chart_display`] (fitted to its surface, or held with
    /// [`Renderer::hold_chart_display`]), or the stored document at scale 1
    /// when no display is set. The surface's own size plays no part, so a
    /// pick lands on the ink [`Self::draw_registered`] drew under the cursor.
    pub fn pick_chart_at(
        &mut self,
        id: ChartId,
        canvas_position_px: [f32; 2],
        max_distance_px: f32,
    ) -> crate::Result<crate::gpu_pick::GpuPickTicket> {
        let (display_scale, display_panel_px) = self
            .inner
            .window_pick_placement(id)
            .ok_or(crate::gpu_pick::GpuPickError::UnknownChart(id))?;
        self.inner.pick_chart(
            id,
            GpuPickRequest {
                canvas_position_px,
                display_panel_px,
                display_scale,
                max_distance_px,
            },
        )
    }

    /// Compile, through the browser's async API, the pick pipelines a pick
    /// of chart `id` needs (the nearest-datum kernel, and its 3D projection
    /// on a 3D chart), before [`Self::pick_chart_at`] or
    /// [`Self::pick_chart_data_at`] submits it (#299, #381): see
    /// [`Renderer::compile_pick_pipelines_async`]. One pipeline serves
    /// every cursor, so `canvas_position_px` and `max_distance_px` only
    /// complete the request.
    #[cfg(target_arch = "wasm32")]
    pub async fn compile_pick_pipelines_at(
        &mut self,
        id: ChartId,
        canvas_position_px: [f32; 2],
        max_distance_px: f32,
    ) -> crate::Result<()> {
        let (display_scale, display_panel_px) = self
            .inner
            .window_pick_placement(id)
            .ok_or(crate::gpu_pick::GpuPickError::UnknownChart(id))?;
        let request = GpuPickRequest {
            canvas_position_px,
            display_panel_px,
            display_scale,
            max_distance_px,
        };
        self.inner.compile_pick_pipelines_async(id, request).await
    }

    /// Compile, through the browser's async API, the typed data pick
    /// kernels a [`Self::pick_chart_data_at`] of chart `id` at
    /// `canvas_position_px` dispatches, before it submits (#327): see
    /// [`Renderer::compile_data_pick_pipelines_async`].
    #[cfg(target_arch = "wasm32")]
    pub async fn compile_data_pick_pipelines_at(
        &mut self,
        id: ChartId,
        canvas_position_px: [f32; 2],
        max_distance_px: f32,
    ) -> crate::Result<()> {
        let (display_scale, display_panel_px) = self
            .inner
            .window_pick_placement(id)
            .ok_or(crate::gpu_pick::GpuPickError::UnknownChart(id))?;
        let request = GpuPickRequest {
            canvas_position_px,
            display_panel_px,
            display_scale,
            max_distance_px,
        };
        self.inner
            .compile_data_pick_pipelines_async(id, request)
            .await
    }

    /// Typed data pick of chart `id` at a surface pixel, through the
    /// placement the window's draws give it, as [`Self::pick_chart_at`].
    pub fn pick_chart_data_at(
        &mut self,
        id: ChartId,
        canvas_position_px: [f32; 2],
        max_distance_px: f32,
    ) -> Result<crate::GpuDataPickTicket> {
        let (display_scale, display_panel_px) = self
            .inner
            .window_pick_placement(id)
            .ok_or(FiggyError::UnknownChart { id })?;
        self.inner.pick_chart_data(
            id,
            GpuPickRequest {
                canvas_position_px,
                display_panel_px,
                display_scale,
                max_distance_px,
            },
        )
    }

    /// Reconfigure the swap chain after a window resize. The caller is then
    /// responsible for updating each chart's `chart_area` — figgy doesn't
    /// know your panel layout policy.
    pub fn resize(&mut self, w: u32, h: u32) -> Result<()> {
        self.inner.health.check()?;
        data_render::reconfigure_surface(
            &self.surface,
            &self._adapter,
            self.inner.device(),
            &mut self.surface_config,
            w.max(1),
            h.max(1),
        )?;
        self.msaa_target = self.inner.frame_target(&self.surface_config)?;
        // An error the reconfiguration sent to the uncaptured-error handler.
        self.inner.health.check()
    }

    /// Replace a lost surface (#474) with one created from `target` on this
    /// renderer's [`Self::instance`], configured at `size` for this
    /// renderer's device, without rebuilding the device, the column pool or
    /// any chart. Columns, charts, views and caches are kept.
    ///
    /// Call it when a draw returns [`FiggyError::SurfaceAcquireFailed`] with
    /// [`SurfaceAcquireKind::Lost`]. The new surface is configured as
    /// [`Self::resize`] configures one, so the MSAA target and the
    /// pipelines' target follow its format; a format other than the old
    /// surface's rebuilds the pipelines for it.
    ///
    /// It fails with [`FiggyError::DeviceLost`] on a lost device (the host
    /// rebuilds the renderer then), with [`FiggyError::SurfaceCreationFailed`]
    /// when the surface cannot be created or this renderer's adapter cannot
    /// present to it, and with [`FiggyError::SurfaceConfigurationFailed`]
    /// when it cannot be configured. On any of these the renderer is left as
    /// it was, the old surface in place. The old surface is dropped only once
    /// the new one is configured.
    pub fn replace_surface(
        &mut self,
        target: impl Into<wgpu::SurfaceTarget<'w>>,
        size: (u32, u32),
    ) -> Result<()> {
        self.inner.health.check()?;
        let surface = create_window_surface(&self._instance, target)?;
        if !self._adapter.is_surface_supported(&surface) {
            return Err(unpresentable_surface());
        }
        let surface_config = data_render::try_configure_surface(
            &surface,
            &self._adapter,
            self.inner.device(),
            size.0.max(1),
            size.1.max(1),
        )?;
        let msaa_target = self.inner.frame_target(&surface_config)?;
        self.surface = surface;
        self.surface_config = surface_config;
        self.msaa_target = msaa_target;
        // An error the configuration sent to the uncaptured-error handler.
        self.inner.health.check()
    }

    /// Draw one frame.
    ///
    /// Runs the mutable prepare phase (`prepare(items)`), then acquires the
    /// current swap-chain texture, builds an encoder + render pass, records
    /// via `paint_prepared`, and submits and presents. The caller is only responsible for processing per-panel
    /// dirty flags (`chart.consume_*_dirty()` → `refresh_axis`).
    pub fn draw(
        &mut self,
        clear: crate::color::Color,
        items: &mut [ChartDrawItem<'_>],
    ) -> Result<()> {
        let prepared = self.inner.prepare(items)?;
        self.draw_prepared(clear, &prepared)
    }

    /// Draw renderer-owned charts, selecting resident data or an active exact
    /// streaming display independently for each chart.
    pub fn draw_registered(
        &mut self,
        clear: crate::color::Color,
        items: &mut [RegisteredChartDrawItem<'_>],
    ) -> Result<()> {
        let prepared = self.inner.prepare_registered(items)?;
        self.draw_prepared(clear, &prepared)
    }

    /// [`Self::draw_registered`] for monotonic charts (#271).
    pub fn draw_monotonic(
        &mut self,
        clear: crate::color::Color,
        items: &mut [crate::renderer::MonotonicChartDrawItem<'_>],
    ) -> Result<()> {
        let prepared = self.inner.prepare_monotonic(items)?;
        self.draw_prepared(clear, &prepared)
    }

    /// Draw one frame using a prepared data token owned by the host.
    ///
    /// This still records the surface composition pass (grid, annotation
    /// underlay, data, decorations, annotation overlay),
    /// but it does not rerun `prepare`: no transform uniform write, styled
    /// pipeline ensure, or arc-prefix compute unless the host prepared a new
    /// token first.
    pub fn draw_prepared(
        &mut self,
        clear: crate::color::Color,
        prepared: &PreparedFrame,
    ) -> Result<()> {
        self.inner.health.check()?;
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t)
            | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            // The surface changed under its configuration: configure it
            // again at its current size, through `resize` so the MSAA
            // target and the pipelines follow whatever the new
            // configuration chose, and acquire once more (#469).
            wgpu::CurrentSurfaceTexture::Outdated => {
                let (width, height) = self.surface_size();
                self.resize(width, height)?;
                match self.surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(t)
                    | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
                    other => return Err(self.surface_acquire_error(other)),
                }
            }
            other => return Err(self.surface_acquire_error(other)),
        };
        let target = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let (color_view, resolve_target, store) = match self.msaa_target.as_ref() {
            Some(msaa) => (&msaa.view, Some(&target), wgpu::StoreOp::Discard),
            None => (&target, None, wgpu::StoreOp::Store),
        };

        let mut encoder =
            self.inner
                .device()
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("figgy frame encoder"),
                });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("figgy frame pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color_view,
                    depth_slice: None,
                    resolve_target,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: clear.r as f64,
                            g: clear.g as f64,
                            b: clear.b as f64,
                            a: clear.a as f64,
                        }),
                        store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            self.inner.paint_prepared(
                &mut pass,
                (self.surface_config.width, self.surface_config.height),
                prepared,
            )?;
        }
        self.inner.queue().submit(std::iter::once(encoder.finish()));
        self.inner.end_gpu_frame();
        self.inner.queue().present(frame);
        // An error this frame's work sent to the uncaptured-error handler.
        self.inner.health.check()
    }

    /// A surface texture that could not be acquired, as the typed error a
    /// host branches on (#469). A validation error wgpu reported through
    /// the device is returned as that error.
    fn surface_acquire_error(&self, status: wgpu::CurrentSurfaceTexture) -> FiggyError {
        if matches!(status, wgpu::CurrentSurfaceTexture::Validation)
            && let Err(error) = self.inner.health.check()
        {
            return error;
        }
        let (kind, reason) = surface_status(&status);
        FiggyError::SurfaceAcquireFailed {
            kind,
            reason: reason.into(),
        }
    }

    /// Submit one frame and wait until that GPU work has finished executing.
    ///
    /// Dawn / native drivers often compile the used pipelines on this first
    /// real submit rather than at `createRenderPipeline`. Hosts should keep
    /// a loading state up until this future resolves. It does not remove a
    /// main-thread freeze; it only makes that freeze observable as "not
    /// ready yet" instead of a black canvas.
    pub async fn first_frame_ready(
        &mut self,
        clear: crate::color::Color,
        items: &mut [ChartDrawItem<'_>],
    ) -> Result<()> {
        self.draw(clear, items)?;
        #[cfg(target_arch = "wasm32")]
        crate::init::wait_browser_submitted_work(self.inner.queue())
            .await
            .map_err(|reason| FiggyError::GpuResourceAllocationFailed {
                resource: "figgy first frame completion",
                reason,
            })?;
        #[cfg(not(target_arch = "wasm32"))]
        self.inner.wait_submitted_work().await?;
        self.inner.health.check()
    }

    /// [`Self::first_frame_ready`], polling the device on this thread until
    /// the frame's work completes.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn first_frame_ready_blocking(
        &mut self,
        clear: crate::color::Color,
        items: &mut [ChartDrawItem<'_>],
    ) -> Result<()> {
        self.draw(clear, items)?;
        self.inner.wait_submitted_work_blocking()?;
        self.inner.health.check()
    }
}

impl Drop for WindowedRenderer<'_> {
    fn drop(&mut self) {
        // Drop has no caller to return an error to, so no path may reach it
        // with an unreported error: every call that records GPU work checks
        // the device health at its end and returns its own GPU error (#158).
        // What can still be seen here is a device lost after the last call (a
        // driver reset, a removed GPU), and on the web a WebGPU error the
        // browser delivered after the last call; a host that needs the latter
        // awaits `wait_submitted_work` before dropping. A lost device has no
        // work left to finish, and polling it would only fail, so the wait is
        // skipped then.
        if self.inner.health.is_lost() {
            return;
        }
        if self.inner.health.check().is_err() {
            // See above: only an error delivered after the last call; it must
            // not stop the wait below.
        }
        if self.inner.wait_idle().is_err() {
            // The device was lost during the wait (`gpu_poll` never panics):
            // nothing is left to wait for.
        }
    }
}

impl Renderer {
    /// The display scale and where chart `id`'s whole document lands on the
    /// surface, as [`Self::prepare_registered`] draws it
    /// ([`Self::chart_display_config`]): the window picks' placement
    /// (#469). `None` for an unknown chart.
    pub(super) fn window_pick_placement(&self, id: ChartId) -> Option<(f32, Rect)> {
        let (placed, _, scale) = self.chart_display_config(id).ok()?;
        Some((scale, placed.document_area()))
    }

    /// The frame's MSAA target for a surface configured as `config`, with
    /// the pipelines' target set to its format and sample count: the step
    /// [`WindowedRenderer::resize`] and [`WindowedRenderer::replace_surface`]
    /// share (#474). The preferred sample count falls back to one when its
    /// target cannot be created. On an error the pipelines' target is left as
    /// it was; a lost device fails with [`FiggyError::DeviceLost`] before
    /// anything is created.
    pub(super) fn frame_target(
        &mut self,
        config: &wgpu::SurfaceConfiguration,
    ) -> Result<Option<MsaaTarget>> {
        self.health.check()?;
        let preferred_sample_count = preferred_msaa_sample_count(self.caps, config.format);
        let (target_sample_count, msaa_target) = match create_msaa_target(
            self.device(),
            self.gpu_ledger(),
            self.caps,
            "figgy frame msaa target",
            config.width,
            config.height,
            config.format,
            preferred_sample_count,
        ) {
            Ok(target) => (preferred_sample_count, target),
            Err(_) if preferred_sample_count > 1 => (1, None),
            Err(e) => return Err(e),
        };
        self.ensure_target(config.format, target_sample_count)?;
        Ok(msaa_target)
    }

    /// `result`, or the GPU error the call that produced it raised: an `Ok`
    /// value is returned only when no GPU error is pending (#158). An `Err`
    /// is returned as it is; a GPU error pending beside it stays counted for
    /// the next check.
    pub(crate) fn reported<T>(&self, result: Result<T>) -> Result<T> {
        self.reported_as(result, std::convert::identity)
    }

    /// [`Self::reported`] for a call with its own error type.
    pub(crate) fn reported_as<T, E>(
        &self,
        result: std::result::Result<T, E>,
        convert: fn(FiggyError) -> E,
    ) -> std::result::Result<T, E> {
        let value = result?;
        self.health.check().map_err(convert)?;
        Ok(value)
    }

    /// Build base Cartesian resources and a surface from a window handle.
    /// The returned [`WindowedRenderer`] retains the instance, adapter and GPU
    /// handles, manages the surface and
    /// expects `draw` to be called once per frame.
    ///
    /// `target` can be anything convertible to `wgpu::SurfaceTarget`
    /// (`Arc<winit::Window>`, a raw-handle wrapper, a web canvas, …). The
    /// figgy crate does not depend on winit types itself. On wasm, drive this
    /// from the host event loop (e.g. `wasm_bindgen_futures::spawn_local`).
    ///
    /// In a browser this also awaits temporary JS render-pipeline warmup of
    /// every resident render pipeline (use
    /// [`Self::for_window_with_shader_set_async_observed`] to present a first frame
    /// without that wait); those pipelines are discarded and do not populate the renderer's optional
    /// caches. Native construction has no JS warmup. Both leave resident optional
    /// caches lazy; use [`Self::prewarm_all`] or detached preparation explicitly.
    pub async fn for_window_async<'w>(
        target: impl Into<wgpu::SurfaceTarget<'w>>,
        size: (u32, u32),
        pool_capacity_bytes: u64,
    ) -> Result<WindowedRenderer<'w>> {
        let mut observer = |_| {};
        Self::for_window_async_observed(target, size, pool_capacity_bytes, &mut observer).await
    }

    /// Build a standalone renderer as in [`Self::for_window_async`], reporting
    /// timestamp-free startup stage boundaries to `observer`.
    // Keep the Arc-based RendererDevice API identical across targets. wgpu's
    // WebGPU handles are intentionally !Send/!Sync on the wasm main thread.
    pub async fn for_window_async_observed<'w>(
        target: impl Into<wgpu::SurfaceTarget<'w>>,
        size: (u32, u32),
        pool_capacity_bytes: u64,
        observer: &mut dyn FnMut(InitEvent),
    ) -> Result<WindowedRenderer<'w>> {
        Self::for_window_prepared_async(
            target,
            size,
            pool_capacity_bytes,
            false,
            ShaderSet::Basic,
            observer,
        )
        .await
    }

    /// Return as soon as a first frame can be drawn (#299), starting on
    /// `set`. In a browser this awaits no pipeline compile: the fullscreen
    /// textured pipeline, which
    /// every frame's decorations draw through, is created directly, and the
    /// asynchronous compile of every resident render pipeline is started
    /// without waiting for it. The calls are issued together and run while
    /// the host already presents frames.
    ///
    /// Native initialization is the same as [`Self::for_window_async_observed`].
    /// No preparation group is installed. Frame preparation creates the
    /// pipelines a chart needs when it first draws them; a host that wants
    /// them retained beforehand uses [`Self::begin_preparation`] or
    /// [`Self::prewarm_all`].
    ///
    /// With [`ShaderSet::Full`] the renderer creates and warms the full
    /// modules only: a host whose charts use an axis break, a probability
    /// axis or polar coordinates does not compile the basic set first and
    /// discard it. A renderer built from a host device takes the set from
    /// its bundle instead ([`RendererDevice::with_shader_set`]).
    pub async fn for_window_with_shader_set_async_observed<'w>(
        target: impl Into<wgpu::SurfaceTarget<'w>>,
        size: (u32, u32),
        pool_capacity_bytes: u64,
        set: ShaderSet,
        observer: &mut dyn FnMut(InitEvent),
    ) -> Result<WindowedRenderer<'w>> {
        Self::for_window_prepared_async(target, size, pool_capacity_bytes, true, set, observer)
            .await
    }

    pub(super) async fn for_window_prepared_async<'w>(
        target: impl Into<wgpu::SurfaceTarget<'w>>,
        size: (u32, u32),
        pool_capacity_bytes: u64,
        minimal: bool,
        set: ShaderSet,
        observer: &mut dyn FnMut(InitEvent),
    ) -> Result<WindowedRenderer<'w>> {
        let (instance, surface) = window_surface(target, observer)?;
        started(observer, "window", "adapter");
        let adapter = data_render::request_adapter_for_surface_async(&instance, &surface)
            .await
            .map_err(|_| FiggyError::AdapterUnavailable)?;
        finished(observer, "window", "adapter");
        started(observer, "window", "device");
        // figgy requested this device, so the bundle records it as figgy's
        // own (#322).
        let gpu = RendererDevice::request_async(&adapter).await?;
        finished(observer, "window", "device");
        let target = window_target(&surface, &adapter, gpu, size, observer)?;
        #[cfg_attr(not(target_arch = "wasm32"), allow(unused_mut))]
        let mut inner = Renderer::try_new_with_sample_count_observed_async(
            target.gpu.with_shader_set(set),
            target.surface_config.format,
            pool_capacity_bytes,
            target.sample_count,
            minimal,
            observer,
        )
        .await?;
        #[cfg(target_arch = "wasm32")]
        if minimal {
            inner.start_browser_compiles(set);
        }
        Ok(WindowedRenderer {
            inner,
            surface,
            surface_config: target.surface_config,
            msaa_target: target.msaa_target,
            _instance: instance,
            _adapter: adapter,
        })
    }

    /// Start the browser's asynchronous compile of every render pipeline of
    /// `set` and return without waiting for any of them (#299). The compiles
    /// go through the renderer's queue, at most as many at once as the
    /// browser reports cores, what a frame asks for first; a frame leaves out
    /// a series whose pipelines have not resolved, and the draw that first
    /// needs a resolved one creates it from the device's compilation cache.
    /// Without a queue (a target the contract has no descriptors for) the
    /// renderer creates each pipeline when it first draws it, as before.
    #[cfg(target_arch = "wasm32")]
    pub(in crate::renderer) fn start_browser_compiles(&mut self, set: ShaderSet) {
        let sources = data_render::browser_render_sources(set);
        let queue = crate::browser_compile::CompileQueue::new(
            &self.device,
            self.surface_format,
            self.target_sample_count,
        )
        .and_then(|queue| queue.schedule(set, &sources).map(|()| queue));
        // A queue that cannot be built leaves the renderer creating its
        // pipelines when it draws them, which reports any failure.
        self.compile_queue = queue.ok();
    }

    /// [`Self::for_window_async`] on native, without an executor: wgpu
    /// completes the adapter and device requests when they are made, and a
    /// native device compiles each pipeline when it is created.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn for_window_blocking<'w>(
        target: impl Into<wgpu::SurfaceTarget<'w>>,
        size: (u32, u32),
        pool_capacity_bytes: u64,
    ) -> Result<WindowedRenderer<'w>> {
        let mut observer = |_| {};
        Self::for_window_blocking_observed(target, size, pool_capacity_bytes, &mut observer)
    }

    /// [`Self::for_window_async_observed`] on native, without an executor.
    /// The browser-only minimal warmup has no native counterpart, so
    /// [`Self::for_window_with_shader_set_async_observed`] builds the same renderer.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn for_window_blocking_observed<'w>(
        target: impl Into<wgpu::SurfaceTarget<'w>>,
        size: (u32, u32),
        pool_capacity_bytes: u64,
        observer: &mut dyn FnMut(InitEvent),
    ) -> Result<WindowedRenderer<'w>> {
        let (instance, surface) = window_surface(target, observer)?;
        started(observer, "window", "adapter");
        let adapter = data_render::request_adapter_for_surface_blocking(&instance, &surface)?;
        finished(observer, "window", "adapter");
        started(observer, "window", "device");
        let (device, queue) = data_render::request_device_blocking(&adapter)?;
        let gpu = RendererDevice::requested(device, queue)?;
        finished(observer, "window", "device");
        let target = window_target(&surface, &adapter, gpu, size, observer)?;
        let inner = Renderer::try_new_with_sample_count_observed(
            target.gpu,
            target.surface_config.format,
            pool_capacity_bytes,
            target.sample_count,
            observer,
        )?;
        Ok(WindowedRenderer {
            inner,
            surface,
            surface_config: target.surface_config,
            msaa_target: target.msaa_target,
            _instance: instance,
            _adapter: adapter,
        })
    }
}

/// What a host does after a surface status that carries no texture, and
/// the status's name (#469). A status that does carry one never reaches
/// it; it is classed as a skip so the function stays total.
pub(super) fn surface_status(
    status: &wgpu::CurrentSurfaceTexture,
) -> (SurfaceAcquireKind, &'static str) {
    match status {
        wgpu::CurrentSurfaceTexture::Success(_) => (SurfaceAcquireKind::Skip, "success"),
        wgpu::CurrentSurfaceTexture::Suboptimal(_) => (SurfaceAcquireKind::Skip, "suboptimal"),
        wgpu::CurrentSurfaceTexture::Timeout => (SurfaceAcquireKind::Skip, "timeout"),
        wgpu::CurrentSurfaceTexture::Occluded => (SurfaceAcquireKind::Skip, "occluded"),
        wgpu::CurrentSurfaceTexture::Validation => (SurfaceAcquireKind::Skip, "validation"),
        wgpu::CurrentSurfaceTexture::Outdated => (SurfaceAcquireKind::Reconfigure, "outdated"),
        wgpu::CurrentSurfaceTexture::Lost => (SurfaceAcquireKind::Lost, "lost"),
    }
}

/// A window's instance and surface: the first step of every windowed
/// constructor.
fn window_surface<'w>(
    target: impl Into<wgpu::SurfaceTarget<'w>>,
    observer: &mut dyn FnMut(InitEvent),
) -> Result<(wgpu::Instance, wgpu::Surface<'w>)> {
    let instance = observe_value(observer, "window", "instance", data_render::create_instance);
    // wgpu reports surface failures as `CreateSurfaceError`; there is no
    // device yet whose error scopes could capture anything else.
    let surface = observe_result(observer, "window", "surface", || {
        create_window_surface(&instance, target)
    })?;
    Ok((instance, surface))
}

/// A surface for `target` on `instance`, for a new windowed renderer or a
/// replacement surface (#474).
fn create_window_surface<'w>(
    instance: &wgpu::Instance,
    target: impl Into<wgpu::SurfaceTarget<'w>>,
) -> Result<wgpu::Surface<'w>> {
    data_render::create_surface_for_window(instance, target).map_err(|e| {
        FiggyError::SurfaceCreationFailed {
            reason: format!("{e}"),
        }
    })
}

/// A replacement surface the renderer's adapter cannot present to (#474):
/// the device was requested from that adapter, so the host rebuilds the
/// renderer for the window instead.
pub(super) fn unpresentable_surface() -> FiggyError {
    FiggyError::SurfaceCreationFailed {
        reason: "the renderer's adapter cannot present to the new surface".into(),
    }
}

/// What a windowed renderer is built on once its device exists: the device
/// bundle, the configured surface and the frame's sample count and MSAA
/// target.
struct WindowTarget {
    gpu: RendererDevice,
    surface_config: wgpu::SurfaceConfiguration,
    sample_count: u32,
    msaa_target: Option<MsaaTarget>,
}

/// Configure the surface for the bundle's device and probe the frame's MSAA.
fn window_target(
    surface: &wgpu::Surface<'_>,
    adapter: &wgpu::Adapter,
    gpu: RendererDevice,
    size: (u32, u32),
    observer: &mut dyn FnMut(InitEvent),
) -> Result<WindowTarget> {
    // The bundle, built right after the device request, registered the
    // device's lost callback and error handler before figgy uses the
    // device, once for this device.
    let device = gpu.device().clone();
    let surface_config = observe_result(observer, "window", "configure", || {
        data_render::try_configure_surface(surface, adapter, &device, size.0.max(1), size.1.max(1))
    })?;

    let caps = RendererDeviceCaps::from_device(&device);
    // Probing MSAA decides the sample count the renderer's pipelines are
    // compiled against, so it has to happen before the renderer exists.
    // The target is charged to the bundle's ledger, which the renderer
    // shares: one ledger per device bundle, this target included.
    let gpu_ledger = Arc::clone(gpu.ledger());
    let preferred_sample_count = preferred_msaa_sample_count(caps, surface_config.format);
    let (target_sample_count, msaa_target) = observe_result(
        observer,
        "window",
        "figgy frame msaa target",
        || match create_msaa_target(
            &device,
            &gpu_ledger,
            caps,
            "figgy frame msaa target",
            surface_config.width,
            surface_config.height,
            surface_config.format,
            preferred_sample_count,
        ) {
            Ok(target) => Ok((preferred_sample_count, target)),
            Err(_) if preferred_sample_count > 1 => Ok((1, None)),
            Err(e) => Err(e),
        },
    )?;

    Ok(WindowTarget {
        gpu,
        surface_config,
        sample_count: target_sample_count,
        msaa_target,
    })
}

/// The renderer's column statistics, for the fits of [`crate::Chart`]
/// (#497), as for a [`Renderer`].
impl AsRef<ColumnPool> for WindowedRenderer<'_> {
    fn as_ref(&self) -> &ColumnPool {
        self.inner.as_ref()
    }
}

impl<'w> std::ops::Deref for WindowedRenderer<'w> {
    type Target = Renderer;
    fn deref(&self) -> &Renderer {
        &self.inner
    }
}

impl<'w> std::ops::DerefMut for WindowedRenderer<'w> {
    fn deref_mut(&mut self) -> &mut Renderer {
        &mut self.inner
    }
}

#[cfg(test)]
#[path = "window_tests.rs"]
mod window_tests;

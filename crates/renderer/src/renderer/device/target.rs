//! The renderer's target format and sample count, device accessors, and waits.

use super::*;

/// Whether a [`FrameGuard`] holds a frame open, and how many of its
/// prepares found retired resources waiting
/// ([`Renderer::frame_held_prepares`]).
#[derive(Debug, Default, Clone, Copy)]
pub(in crate::renderer) struct FrameState {
    pub(in crate::renderer) open: bool,
    pub(in crate::renderer) held_prepares: u32,
}

/// A frame opened by [`Renderer::begin_frame`]. It derefs to the renderer for
/// `prepare*` and `paint_prepared`, and ends the frame
/// ([`Renderer::end_gpu_frame`]) when dropped, so drop it after the frame's
/// command buffers are submitted.
#[must_use = "dropping the guard ends the frame at once; keep it until the frame is submitted"]
pub struct FrameGuard<'r> {
    renderer: &'r mut Renderer,
    /// False for a guard opened inside an open frame: the outer guard ends it.
    opened: bool,
}

/// The renderer's column statistics, for the fits of [`crate::Chart`]
/// (#497), as for a [`Renderer`].
impl AsRef<ColumnPool> for FrameGuard<'_> {
    fn as_ref(&self) -> &ColumnPool {
        self.renderer.as_ref()
    }
}

impl std::ops::Deref for FrameGuard<'_> {
    type Target = Renderer;
    fn deref(&self) -> &Renderer {
        self.renderer
    }
}

impl std::ops::DerefMut for FrameGuard<'_> {
    fn deref_mut(&mut self) -> &mut Renderer {
        self.renderer
    }
}

impl Drop for FrameGuard<'_> {
    fn drop(&mut self) {
        if self.opened {
            self.renderer.end_gpu_frame();
        }
    }
}

pub(in crate::renderer) struct MsaaTarget {
    /// Charged to the ledger for as long as this target lives; the sample
    /// count multiplies the bytes, which is why it is worth its own row.
    pub(in crate::renderer) _texture: TrackedTexture,
    pub(in crate::renderer) view: wgpu::TextureView,
}

/// The descriptor of a multisampled target of `sample_count` samples:
/// what [`create_msaa_target`] creates, and what a browser export fits
/// before it draws (#862).
pub(in crate::renderer) fn msaa_target_descriptor(
    label: &'static str,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
    sample_count: u32,
) -> wgpu::TextureDescriptor<'static> {
    wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    }
}

#[allow(clippy::too_many_arguments)]
pub(in crate::renderer) fn create_msaa_target(
    device: &wgpu::Device,
    ledger: &Arc<GpuLedger>,
    caps: RendererDeviceCaps,
    label: &'static str,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
    sample_count: u32,
) -> Result<Option<MsaaTarget>> {
    if sample_count <= 1 {
        return Ok(None);
    }
    validate_target_sample_count(caps, format, sample_count)?;
    validate_texture_extent(caps, label, width, height)?;
    let desc = msaa_target_descriptor(label, width, height, format, sample_count);
    let texture = TrackedTexture::new(
        ledger,
        GpuResourceKind::MsaaTarget,
        create_texture_checked(device, &desc, label)?,
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    Ok(Some(MsaaTarget {
        _texture: texture,
        view,
    }))
}

impl Renderer {
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    pub fn pool(&self) -> &ColumnPool {
        &self.pool
    }

    /// The device bundle this renderer was built from (#313): the same
    /// device and queue, the same device-lost and error record and the same
    /// GPU ledger and memory budget, starting on this renderer's shader set.
    /// Another [`Renderer`] built from it (for another target format, say)
    /// shares the device, its loss, the one budget and the open frame with
    /// this renderer; radial charts need none, they register on this one
    /// ([`Self::register_radial_chart`], #512). Dropping the renderer built from it, or the bundle, never
    /// destroys the device while another holder of it remains: the device
    /// lives while any holder of it does. In the browser, the last renderer
    /// dropped on a device figgy requested itself (a windowed or headless
    /// renderer's) destroys it after its submitted work (#322).
    pub fn renderer_device(&self) -> RendererDevice {
        RendererDevice {
            device: self.device.clone(),
            queue: self.queue.clone(),
            health: self.health.clone(),
            ledger: Arc::clone(&self.gpu_ledger),
            shader_set: self.pipelines.shaders.set,
            pipeline_cache: self.pipeline_cache.clone(),
            dxil_pack: self.dxil_pack.clone(),
        }
    }

    /// Requested bytes of tracked GPU allocations, one row per [`GpuResourceKind`],
    /// for the whole device bundle: every renderer built from this renderer's
    /// `RendererDevice` charges the same ledger, column pools included (#160).
    /// Final-owner drops move bytes to *retired*. A submission boundary
    /// captures retired resources; their bytes remain charged until GPU completion,
    /// when the handles are destroyed and their credits returned.
    ///
    /// This excludes lazy Milkyway/Constellation style textures, host-owned GPU
    /// resources, renderers built from another `RendererDevice`, CPU/output
    /// buffers and shader/pipeline/driver
    /// internals. It is not a measurement of physical VRAM residency. Streaming
    /// export admission separately checks known style-texture payload sizes.
    /// See [`Self::set_memory_budget`] for the allocation policy's scope.
    pub fn gpu_memory_usage(&self) -> GpuMemoryUsage {
        self.gpu_ledger.snapshot()
    }

    /// The device bundle's memory budget, if any; see
    /// [`Self::set_memory_budget`] for scope.
    pub fn memory_budget(&self) -> Option<u64> {
        self.gpu_ledger.budget()
    }

    /// Set the device bundle's budget used by checked allocation and admission
    /// paths: one budget for every renderer built from this renderer's
    /// `RendererDevice` (#160).
    ///
    /// **What it governs.** Checks at participating allocation paths, including
    /// pool growth. This is not a universal device allocator or a hard VRAM
    /// ceiling; see [`Self::gpu_memory_usage`] for accounting exclusions.
    /// Setting a budget never shrinks or evicts what is held, and it does *not*
    /// retroactively bound the pool's initial capacity: that slab is created
    /// during construction from the `pool_capacity_bytes` the host itself
    /// passed, before any budget exists. A pool growth that would cross the
    /// ceiling is refused as `AllocError::ResourceLimit`, the same failure the
    /// pool reports for a device ceiling.
    ///
    /// **Returns** the current tracked total when the new ceiling is below it,
    /// `None` when the total fits or the budget is disabled. The budget is
    /// applied either way, so a host can lower it before releasing
    /// resources; the returned total tells it at the call, rather than at a
    /// later failed growth, that the ceiling is already exceeded.
    #[must_use = "a returned total means the new ceiling is already exceeded"]
    pub fn set_memory_budget(&mut self, budget: Option<u64>) -> Option<u64> {
        self.gpu_ledger.set_budget(budget);
        let ceiling = budget?;
        let current = self.gpu_memory_usage().total_bytes();
        (current > ceiling).then_some(current)
    }

    /// Set the policy cap used only by renderer-selected residency changes.
    /// Native callers that never set this remain on the existing explicit
    /// promote/demote API. Returning the previous cap makes temporary host
    /// policy changes reversible without another getter.
    pub fn set_auto_resident_working_set_limit(&mut self, limit: Option<u64>) -> Option<u64> {
        let previous = std::mem::replace(&mut self.auto_resident_working_set_limit, limit);
        self.enforce_source_cache_policy();
        previous
    }

    /// Submission boundary: the host has submitted or discarded every command
    /// buffer recorded before retired owners were released. Snapshot those
    /// bytes now, but keep counting them until the queue reports completion.
    ///
    /// Closes this renderer's frame opened by [`Self::begin_frame`];
    /// dropping the [`FrameGuard`] calls this. It is no longer required to
    /// avoid a leak: a `prepare*` outside a frame retires what an earlier
    /// frame left (#494). Calling it from inside a frame, before the host
    /// submitted the commands recorded in it, would be too early.
    /// Idempotent: a second call with nothing retired since registers
    /// nothing.
    ///
    /// The frame state belongs to the device bundle (#512): while another
    /// renderer built from the same [`RendererDevice`] holds a frame open,
    /// this closes only this renderer's frame and retires nothing; the
    /// batch waits for the last open frame on the bundle to end.
    pub fn end_gpu_frame(&mut self) {
        if self.frame.open {
            self.gpu_ledger.close_frame();
        }
        self.frame = FrameState::default();
        // The host has submitted or discarded what it recorded: the
        // offscreen textures of frames it dropped may be drawn into again
        // (#986). A prepare outside a frame is no such statement.
        self.release_offscreen_textures();
        self.retire_frame_batch();
    }

    /// The submission boundary the renderer's own calls report after they
    /// submitted and finished their work (an export, a pool relayout, a
    /// streaming step): retire what is waiting, unless a frame is open on
    /// the bundle. Inside a frame the host may still hold commands it
    /// recorded from an earlier prepare and has not submitted, so the batch
    /// waits for the frame's end (#494, #512), and the frame stays open.
    pub(crate) fn retire_outside_frame(&mut self) {
        self.retire_frame_batch();
    }

    /// Open a frame: the [`FrameGuard`] it returns derefs to the renderer for
    /// `prepare*` and `paint_prepared`, and ends the frame
    /// ([`Self::end_gpu_frame`]) when dropped.
    ///
    /// Opening the frame retires what earlier frames left: the host submits
    /// or discards a frame's commands before it opens the next. Inside the
    /// frame, `prepare*` retires nothing, so commands the host recorded from
    /// one panel's token stay valid while it prepares the next. Drop the guard
    /// after the frame's command buffers are submitted (or discarded):
    ///
    /// ```ignore
    /// let mut frame = renderer.begin_frame();
    /// let prepared = frame.prepare(&mut items)?;
    /// // record `frame.paint_prepared(&mut pass, size, &prepared)`, then
    /// queue.submit([encoder.finish()]);
    /// drop(frame); // or let it go out of scope
    /// ```
    ///
    /// A guard dropped without a submit is harmless: the work submitted
    /// before the boundary completes, the retired resources are destroyed
    /// after it, and no recorded command refers to them once the host
    /// discarded its commands. A guard opened inside an open frame (through
    /// the outer guard) ends nothing; the outer guard ends the frame.
    ///
    /// An open frame holds retirement for the whole device bundle (#512):
    /// no renderer built from the same [`RendererDevice`] retires anything
    /// until the last open frame on the bundle ends, since the retired
    /// resources may belong to commands this frame recorded. A guard that is
    /// never dropped (`mem::forget`) holds every renderer's retired memory
    /// on the bundle until [`Self::end_gpu_frame`] is called on this
    /// renderer or it is dropped; [`Self::frame_held_prepares`] reports it.
    pub fn begin_frame(&mut self) -> FrameGuard<'_> {
        let opened = !self.frame.open;
        if opened {
            self.release_offscreen_textures();
            self.retire_frame_batch();
            self.gpu_ledger.open_frame();
            self.frame = FrameState {
                open: true,
                held_prepares: 0,
            };
        }
        FrameGuard {
            renderer: self,
            opened,
        }
    }

    /// The frame step every public `prepare*` takes first (#494). With no
    /// frame open on the bundle each call starts one: it retires the batch
    /// earlier frames left, before this call retires anything, so a host
    /// that never ends a frame keeps at most one frame of retired resources.
    /// While a frame is open on the bundle, this renderer's or another's
    /// (#512), it retires nothing and counts the prepares that find retired
    /// resources waiting ([`Self::frame_held_prepares`]).
    pub(in crate::renderer) fn frame_prepare(&mut self) {
        if !self.gpu_ledger.frame_open() {
            self.frame.held_prepares = 0;
            self.retire_frame_batch();
            return;
        }
        if self.gpu_ledger.has_pending_retirement() {
            self.frame.held_prepares = self.frame.held_prepares.saturating_add(1);
        }
    }

    /// How many of this renderer's prepares found retired resources still
    /// waiting for a boundary because a frame was open on the device bundle;
    /// 0 when no frame is open on it (#494, #512).
    ///
    /// A frame retires nothing until it ends, so a host that keeps a
    /// [`FrameGuard`] open across frames sees this grow with every redraw,
    /// and its retired bytes with it. One frame that prepares each panel on
    /// its own reaches at most its panel count. A frame held open on
    /// another renderer of the bundle, such as a forgotten guard, makes this
    /// renderer's prepares count too. Every boundary of this renderer
    /// resets it: opening a frame, dropping its guard, [`Self::end_gpu_frame`],
    /// and a prepare that retires. It is a report, not a limit; nothing is
    /// refused or stopped at any count.
    pub fn frame_held_prepares(&self) -> u32 {
        self.frame.held_prepares
    }

    /// The renderer's one retirement step, through the bundle's one
    /// retirement path ([`retire_on_completion`]), which retires nothing
    /// while a frame is open on the bundle (#512).
    fn retire_frame_batch(&mut self) {
        // Cached bodies whose view and tokens are gone retire with this
        // frame's batch instead of waiting for the next prepare.
        self.resident_displays
            .retain(|display| display.view.strong_count() > 0);
        retire_on_completion(&self.gpu_ledger, &self.queue);
    }

    /// Service submitted GPU work and retirement callbacks without waiting.
    ///
    /// This does not submit work or report a submission boundary: call
    /// [`Self::end_gpu_frame`] after submitting or discarding recorded commands
    /// first. Native hosts must keep servicing completions even while idle if
    /// they need retired memory to become available without another submission.
    /// On WebGPU the browser delivers completion callbacks asynchronously.
    /// Polling errors are returned to the host rather than treated as completion.
    pub fn service_gpu_completions(&self) -> Result<GpuCompletions> {
        let status = gpu_poll(&self.health, &self.device, wgpu::PollType::Poll)?;
        Ok(if status.is_queue_empty() {
            GpuCompletions::Idle
        } else {
            GpuCompletions::Pending
        })
    }

    /// Handle onto the ledger, for resources this renderer creates but does
    /// not own (the windowed MSAA target).
    pub(crate) fn gpu_ledger(&self) -> &Arc<GpuLedger> {
        &self.gpu_ledger
    }

    pub fn surface_format(&self) -> wgpu::TextureFormat {
        self.surface_format
    }

    /// The MSAA sample count of the host's pass, beside
    /// [`Self::surface_format`] (#722). A host that draws into its own
    /// surfaces through [`Self::paint_prepared_to`] makes each colour
    /// target, or its multisampled twin, at this count. A renderer made
    /// for a 1-sample pass still antialiases its charts: it draws them
    /// offscreen at the device's preferred count and blits them (#986).
    pub fn target_sample_count(&self) -> u32 {
        self.host_sample_count
    }

    /// Rebuild render-target pipelines if the host swap-chain format changed.
    ///
    /// Column data, chart views, textures, bind groups, styles, and buffers do
    /// not depend on the final color attachment format, so embedders can call
    /// this instead of tearing down the whole renderer state.
    pub fn ensure_target_format(&mut self, surface_format: wgpu::TextureFormat) -> Result<bool> {
        self.check_device_and_pool()?;
        self.ensure_target(surface_format, self.host_sample_count)
    }

    /// Make the target the host's pass `surface_format` at
    /// `host_sample_count` samples, with the pipelines at
    /// [`pipeline_sample_count`] of it (#986). A renderer with the
    /// streaming runtime keeps its pipelines at the host's count: the
    /// runtime draws into the host's targets with them, and streaming is
    /// not extended (rule 8).
    pub(in crate::renderer) fn ensure_target(
        &mut self,
        surface_format: wgpu::TextureFormat,
        host_sample_count: u32,
    ) -> Result<bool> {
        let target_sample_count = if self.stream_runtime.is_some() {
            host_sample_count
        } else {
            pipeline_sample_count(self.caps, surface_format, host_sample_count)
        };
        self.ensure_target_at(surface_format, host_sample_count, target_sample_count)
    }

    /// A 1-sample renderer with its pipelines at the host's count, as a
    /// device that cannot multisample or a streaming runtime has them
    /// (#986): charts are drawn directly into the host's pass at 1 sample,
    /// as before #986. Test support, for the tests of that path (the
    /// compile coverage, the one-pixel floor of #765, the prepare's own
    /// allocations); a later target change takes the preferred count again.
    #[cfg(any(test, feature = "test-internals"))]
    pub fn draw_at_host_sample_count(&mut self) -> Result<bool> {
        let host = self.host_sample_count;
        self.ensure_target_at(self.surface_format, host, host)
    }

    /// The renderer made for a host pass of `host` samples, as
    /// [`Self::for_window`] makes one for a multisampled window: pipelines
    /// at that count, charts drawn directly into the host's pass. Test
    /// support, for comparing a 1-sample host with a window.
    #[cfg(any(test, feature = "test-internals"))]
    pub fn use_host_sample_count(&mut self, host: u32) -> Result<bool> {
        self.ensure_target(self.surface_format, host)
    }

    /// [`Self::ensure_target`] with the pipelines' count given.
    fn ensure_target_at(
        &mut self,
        surface_format: wgpu::TextureFormat,
        host_sample_count: u32,
        target_sample_count: u32,
    ) -> Result<bool> {
        if self.surface_format == surface_format
            && self.target_sample_count == target_sample_count
            && self.host_sample_count == host_sample_count
        {
            return Ok(false);
        }
        validate_target_sample_count(self.caps, surface_format, host_sample_count)?;
        validate_target_sample_count(self.caps, surface_format, target_sample_count)?;
        let target_pipeline_generation =
            self.target_pipeline_generation
                .checked_add(1)
                .ok_or(FiggyError::CounterExhausted {
                    counter: "target pipeline generation",
                })?;
        // Fresh set with an empty styled cache — any styled / lazy precise
        // variants the next frame needs are recompiled by its prepare phase.
        // Recreate only the lazy variants that were already live so a format
        // change does not re-eager unused data/mapped/ring pipelines.
        let had_precise = self.pipelines.precise.each_ref().map(Option::is_some);
        let had_ternary = self.pipelines.ternary.each_ref().map(Option::is_some);
        let had_genomic = self.pipelines.genomic.each_ref().map(Option::is_some);
        let had_highlight = self.pipelines.highlight.each_ref().map(Option::is_some);
        let had_ribbon = self.pipelines.ribbon.each_ref().map(Option::is_some);
        let had_view3d = self.pipelines.view3d.each_ref().map(Option::is_some);
        // The new set keeps the old one's shader set (#299).
        let set = self.pipelines.shaders.set;
        let line_shapes_off = self.pipelines.line_shapes_off;
        self.pipelines = create_target_pipelines(
            &self.device,
            self.pipeline_cache.as_ref(),
            &self.texture_bgl,
            &self.transform_bgl,
            &self.style_bgl,
            &self.per_point_style_map_bgl,
            surface_format,
            target_sample_count,
            set,
        );
        // The lines' choice survives a new set (#1028).
        self.pipelines.line_shapes_off = line_shapes_off;
        let layouts = PreciseLayouts {
            device: &self.device,
            cache: self.pipeline_cache.as_ref(),
            transform_bgl: &self.transform_bgl,
            style_bgl: &self.style_bgl,
            per_point_style_map_bgl: &self.per_point_style_map_bgl,
            point_value_map_bgl: &self.point_value_map_bgl,
            data_selection_bgl: &self.data_selection_bgl,
            field_bgl: &self.field_bgl,
            vector_bgl: &self.vector_bgl,
            category_bar_data_bgl: &self.category_bar_data_bgl,
            parallel_bgl: &self.parallel_bgl,
            star_data_bgl: &self.star_data_bgl,
            label_pipelines: self.contour_label_pipelines.as_ref(),
            surface_format,
        };
        for kind in PrecisePipeline::ALL {
            if had_precise[kind as usize] && kind.rebuilt_with_target() {
                self.pipelines.ensure_precise(kind, &layouts);
            }
        }
        for kind in TernaryPipeline::ALL {
            if had_ternary[kind as usize] {
                self.pipelines.ensure_ternary(kind, &layouts);
            }
        }
        for kind in GenomicPipeline::ALL {
            if had_genomic[kind as usize] {
                self.pipelines.ensure_genomic(kind, &layouts);
            }
        }
        for kind in HighlightPipeline::ALL {
            if had_highlight[kind as usize] {
                self.pipelines.ensure_highlight(
                    kind,
                    &self.device,
                    self.pipeline_cache.as_ref(),
                    [
                        &self.transform_bgl,
                        &self.per_point_style_map_bgl,
                        &self.point_value_map_bgl,
                        &self.surface_bgl,
                        &self.view3d_value_map_bgl,
                    ],
                    surface_format,
                );
            }
        }
        for kind in RibbonPipeline::ALL {
            if had_ribbon[kind as usize] {
                self.pipelines.ensure_ribbon(kind, &layouts);
            }
        }
        for kind in View3dPipeline::ALL {
            if had_view3d[kind as usize] {
                self.pipelines.ensure_view3d_pass(
                    &self.device,
                    self.pipeline_cache.as_ref(),
                    [
                        &self.transform_bgl,
                        &self.style_bgl,
                        &self.per_point_style_map_bgl,
                        &self.surface_bgl,
                        &self.view3d_value_map_bgl,
                        &self.vector_bgl,
                    ],
                    surface_format,
                    kind,
                );
            }
        }
        // The new set has no radial pipelines: the next radial call creates
        // them for this target, and a format the radial chart cannot draw
        // into is refused there, not here (#512, #572).
        self.surface_format = surface_format;
        self.target_sample_count = target_sample_count;
        self.host_sample_count = host_sample_count;
        self.target_pipeline_generation = target_pipeline_generation;
        Ok(true)
    }

    /// Which shader set this renderer's data shaders are assembled as (#299):
    /// [`ShaderSet::Basic`] until it is first handed a chart with an axis
    /// break, a probability or Web Mercator axis or polar coordinates,
    /// [`ShaderSet::Full`] from then on.
    pub fn shader_set(&self) -> ShaderSet {
        self.pipelines.shaders.set.public()
    }

    /// Move this renderer to at least `set` (#299). Asking for
    /// [`ShaderSet::Full`] makes it compile the full modules from now on,
    /// with every feature, as the first chart with an axis break, a
    /// probability or Web Mercator axis or polar coordinates would; a host
    /// that knows such a chart is coming calls it early, so the pipelines
    /// are warm when the chart arrives. Asking for [`ShaderSet::Basic`], or
    /// for the set the renderer is already on, does nothing: a renderer
    /// never goes back. A renderer that moved to the full set by itself
    /// for a chart without a Web Mercator axis compiles the full modules
    /// without the Mercator placement; asking for [`ShaderSet::Full`] then
    /// compiles them once more with it. To start on the full set without
    /// creating the basic modules at all, build the renderer with it
    /// ([`RendererDevice::with_shader_set`],
    /// [`Self::for_window`] with [`WindowOptions::with_shader_set`]).
    pub fn require_shader_set(&mut self, set: ShaderSet) {
        self.admit_shaders(AssemblySet::from(set));
    }

    /// Move this renderer to the shader set `config` needs (#299, #311),
    /// as `set_chart_state` does when it stores a config: the full set for
    /// an axis break, a probability or Web Mercator axis or polar
    /// coordinates on any layer, nothing otherwise. A host that installs a
    /// chart through [`ChartMut::begin_replace_sources`] calls it with the
    /// candidate config first, so the pipelines are compiled for it from
    /// the start.
    pub fn require_shaders_for(&mut self, config: &Config) {
        self.admit_shaders(config_shader_set(config));
    }

    /// Compile every data shader from at least the set `needed` from now
    /// on (#299): the set a chart that has arrived needs
    /// ([`config_shader_set`]).
    ///
    /// A new renderer assembles its data modules with the basic twins of
    /// the fragments that hold an axis break, a probability scale, the Web
    /// Mercator placement and polar coordinates
    /// (`shader_assembly::SET_FRAGMENTS`), so a chart that uses none of
    /// them does not compile them; the full set holds all but the Web
    /// Mercator placement, which is inlined at every call site of an axis
    /// position, and the Mercator set holds all of them
    /// (`shader_assembly::AssemblySet`). The first chart that needs a
    /// higher set replaces every pipeline cache that holds a module of the
    /// lower one: the target's pipeline set (emptied, so each pipeline is
    /// compiled again by the draw that needs it), the contour label and
    /// arc scan pipelines, and the picker's bundles and active registry.
    /// The renderer never goes back: with no cut, no probability or
    /// Mercator code and no polar flag in a transform the higher modules
    /// compute what the lower ones do, so a chart draws the same through
    /// any set at or above the one it needs.
    ///
    /// Nothing a caller holds is invalidated. A [`PreparedFrame`] prepared
    /// before the switch owns its pipelines and was prepared for charts
    /// that the lower set draws; the target generation is unchanged. A
    /// detached preparation begun before it is refused at installation.
    ///
    /// Called by every entry that is handed a chart: registration,
    /// `set_chart_config` and `set_chart_state`, frame preparation, export
    /// and picking.
    /// Drawing and picking also refuse a chart on a set below the one it
    /// needs, so a missed entry fails instead of drawing it without the
    /// feature.
    pub(in crate::renderer) fn admit_shaders(&mut self, needed: AssemblySet) {
        let current = self.pipelines.shaders.set;
        if needed <= current {
            return;
        }
        let line_shapes_off = self.pipelines.line_shapes_off;
        self.pipelines = create_target_pipelines(
            &self.device,
            self.pipeline_cache.as_ref(),
            &self.texture_bgl,
            &self.transform_bgl,
            &self.style_bgl,
            &self.per_point_style_map_bgl,
            self.surface_format,
            self.target_sample_count,
            needed,
        );
        // The lines' choice survives a new set (#1028).
        self.pipelines.line_shapes_off = line_shapes_off;
        self.contour_label_pipelines = None;
        self.arc_pipelines = None;
        // A renderer that compiles its lower set's pipelines in the
        // background does the same for the higher ones, dropping the
        // lower set's compiles not issued yet, so a pipeline first drawn
        // later is not compiled cold.
        #[cfg(target_arch = "wasm32")]
        if let Some(queue) = &self.compile_queue {
            let sources = data_render::browser_render_sources(needed);
            if queue.switch_to(current, needed, &sources).is_err() {
                // The draw creates each pipeline when it needs it, which
                // reports any failure.
                self.compile_queue = None;
            }
        }
        // The picker's bundles are built from the set's modules and its own
        // of the same set. A picker that was ready is ready again; its
        // registry is rebuilt by the next pick's preparation. A browser
        // renderer that compiles in the background does not compile the new
        // set's gate and reduce pipelines on the page's thread here: the
        // next frame's pick warm-up schedules them on its queue and enables
        // the picker once they have compiled, and an enable before that
        // waits for them (#363).
        let was_ready = matches!(
            self.picker.pipeline_state,
            PickerPipelineState::Ready { .. }
        );
        if was_ready {
            self.picker = RendererPicker::disabled();
            #[cfg(target_arch = "wasm32")]
            if self.compile_queue.is_some() {
                return;
            }
            if self.enable_gpu_picking_unreported().is_err() {
                // The failure is recorded in the picker's state, and every
                // later pick reports it.
            }
        }
    }

    /// [`Self::admit_shaders`] for the registered chart `id`; an unknown
    /// id admits nothing, and the caller reports it.
    pub(in crate::renderer) fn admit_chart_shaders(&mut self, id: ChartId) {
        let needed = self
            .chart_states
            .get(&id)
            .map_or(AssemblySet::Basic, |state| config_shader_set(&state.config));
        self.admit_shaders(needed);
    }

    /// Block until submitted work on this device has completed.
    ///
    /// This is useful during shutdown in embedder examples, where dropping
    /// callback-owned GPU resources after the host surface/window has started
    /// tearing down can expose backend or driver lifetime bugs.
    ///
    /// No-op on wasm: the browser drives the device, blocking waits don't
    /// exist there, and the shutdown races this guards against are native
    /// driver concerns.
    ///
    /// Returns the poll's failure, such as [`FiggyError::DeviceLost`].
    pub fn wait_idle(&self) -> Result<()> {
        #[cfg(not(target_arch = "wasm32"))]
        gpu_poll(
            &self.health,
            &self.device,
            wgpu::PollType::Wait {
                submission_index: None,
                timeout: None,
            },
        )?;
        Ok(())
    }

    /// Wait until previously submitted GPU work has finished executing.
    ///
    /// This does not submit a frame. Hosts that have not drawn yet should call
    /// [`WindowedRenderer::first_frame_ready`] or draw first. On native the
    /// bundle's poll thread completes the wait (see [`RendererDevice::new`]);
    /// on wasm the browser delivers `onSubmittedWorkDone`. A lost device, a
    /// failed poll or a completion callback that never runs is returned as an
    /// error (#152).
    pub async fn wait_submitted_work(&self) -> Result<()> {
        self.check_device()?;
        let mut done = self.submitted_work_done();
        let waited = done.wait(&self.health).await;
        self.submitted_work_waited(waited)
    }

    /// [`Self::wait_submitted_work`], polling the device on this thread
    /// until the work completes.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn wait_submitted_work_blocking(&self) -> Result<()> {
        self.check_device()?;
        let mut done = self.submitted_work_done();
        let waited = done.wait_blocking(&self.health, &self.device, None);
        self.submitted_work_waited(waited)
    }

    /// The completion of the work submitted so far.
    pub(in crate::renderer) fn submitted_work_done(&self) -> crate::gpu_readback::Completion<()> {
        let (callback, done) = crate::gpu_readback::completion(&self.health);
        self.queue.on_submitted_work_done(move || callback(()));
        done
    }

    pub(in crate::renderer) fn submitted_work_waited(
        &self,
        waited: std::result::Result<(), crate::gpu_readback::ReadbackError>,
    ) -> Result<()> {
        match waited {
            Ok(()) => {}
            Err(crate::gpu_readback::ReadbackError::Poll(error)) => return Err(error),
            Err(_) => {
                // wgpu drops the callback without running it when the device
                // is lost; anything else is a broken completion contract.
                self.check_device()?;
                return Err(FiggyError::internal(
                    "the submitted-work callback was dropped without running",
                ));
            }
        }
        self.check_device()
    }
}

/// The lowest shader set an axis can be drawn with (#299): the Mercator
/// set for a Web Mercator scale (#699), the full set when its breaks cut it
/// (the axes whose transform holds a break table,
/// `data_render::break_constants`) or it has a probability scale
/// (`data_render::probability_code`), the basic set otherwise.
fn axis_shader_set(axis: &AxisOptions) -> AssemblySet {
    match axis.scale {
        crate::config::AxisScale::WebMercator => AssemblySet::Mercator,
        crate::config::AxisScale::Probability(_) => AssemblySet::Full,
        _ if axis
            .breaks
            .as_ref()
            .is_some_and(|breaks| !breaks.ranges.is_empty()) =>
        {
            AssemblySet::Full
        }
        _ => AssemblySet::Basic,
    }
}

/// The lowest shader set every layer of `config` can be drawn with (#299):
/// the highest that an axis break, a probability or Web Mercator axis or
/// polar coordinates needs, on the chart itself, an overlay, a subplot or a
/// subplot's overlay. Such a chart is drawn and picked with that set or a
/// higher one only ([`Renderer::admit_shaders`]). An expanded panel of
/// such a layer needs the same, since its own two data axes and
/// coordinates carry the layer's. It never answers a lower set than a
/// transform of the config
/// [`needs`](data_render::ScatterTransform::shader_set_needed).
pub(in crate::renderer) fn config_shader_set(config: &Config) -> AssemblySet {
    let polar = if config.polar().is_some() {
        AssemblySet::Full
    } else {
        AssemblySet::Basic
    };
    [
        &config.bottom_x,
        &config.left_y,
        &config.top_x,
        &config.right_y,
    ]
    .into_iter()
    .chain(
        config
            .overlays
            .iter()
            .flat_map(|overlay| [&overlay.x_axis, &overlay.y_axis]),
    )
    .map(axis_shader_set)
    .chain(
        config
            .subplots
            .iter()
            .map(|subplot| config_shader_set(&subplot.config)),
    )
    .fold(polar, AssemblySet::max)
}

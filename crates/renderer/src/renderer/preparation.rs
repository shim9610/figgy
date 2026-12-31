//! Owned preparation jobs. No chart, column, view, or mutable renderer borrow
//! survives the begin call. Publication only merges caches for the original target.
use super::*;

/// Independently prepared groups for the Cartesian renderer's resident pipelines.
/// Nonresident matrix/tile streaming has separate runtime pipelines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PreparationFeature {
    Basic,
    Bars,
    Fields,
    Sketch,
    Milkyway,
    Constellation,
    Picking,
    /// The 3D surface, triangle surface, 3D scatter and line, and ternary
    /// region pipelines, and the ink mask a chart's first pick runs: what
    /// `prewarm_all` creates besides the other groups (#722).
    Meshes,
    /// The radial chart's pipelines (#722): what a page compiles before it
    /// adds its first radial chart. Not in [`Self::ALL`]: a renderer with
    /// no radial chart never needs them.
    #[cfg(feature = "radial")]
    Radial,
}
impl PreparationFeature {
    pub const ALL: &'static [Self] = &[
        Self::Basic,
        Self::Bars,
        Self::Fields,
        Self::Sketch,
        Self::Milkyway,
        Self::Constellation,
        Self::Picking,
        Self::Meshes,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Basic => "basic",
            Self::Bars => "bars",
            Self::Fields => "fields",
            Self::Sketch => "sketch",
            Self::Milkyway => "milkyway",
            Self::Constellation => "constellation",
            Self::Picking => "picking",
            Self::Meshes => "meshes",
            #[cfg(feature = "radial")]
            Self::Radial => "radial",
        }
    }
    pub fn from_name(name: &str) -> Option<Self> {
        #[cfg(feature = "radial")]
        if name == Self::Radial.name() {
            return Some(Self::Radial);
        }
        Self::ALL.iter().copied().find(|f| f.name() == name)
    }
    pub(super) fn style_key(self) -> Option<StyleKey> {
        match self {
            Self::Sketch => Some(StyleKey::Sketch),
            Self::Milkyway => Some(StyleKey::Milkyway),
            Self::Constellation => Some(StyleKey::Constellation),
            _ => None,
        }
    }
    pub(super) fn includes_field(self, field: &str) -> bool {
        match self {
            Self::Basic => matches!(
                field,
                "line"
                    | "line_mapped"
                    | "line_parallel"
                    | "line_parallel_selection"
                    | "area"
                    | "scatter"
                    | "scatter_mapped"
                    | "pick_ring"
                    | "pick_ring_mapped"
                    | "ternary"
                    | "parallel"
                    | "errorbar"
                    | "errorbar_mapped"
                    | "errorbar_stem"
                    | "monotonic_stroke"
                    | "line_coverage"
                    | "line_coverage_composite"
            ),
            Self::Bars => field.starts_with("bar"),
            Self::Fields => {
                field.starts_with("field")
                    || field.starts_with("contour")
                    || field.starts_with("vector")
            }
            _ => false,
        }
    }
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn includes_label(self, label: &str) -> bool {
        let group = if label.contains("milkyway") {
            Self::Milkyway
        } else if label.contains("constellation") {
            Self::Constellation
        } else if label.contains("styled") {
            Self::Sketch
        } else if label.contains("histogram")
            || label.contains(" bar columnar")
            || label.contains("box p")
            || label.contains("violin")
            || label.contains("value label")
        {
            // Every pipeline of the bar module (#299): a label the group
            // does not claim is compiled on the main thread by the
            // group's own prewarm instead of by the browser's compiler.
            Self::Bars
        } else if label.contains("field")
            || label.contains("contour")
            || label.contains("triangle mesh")
        {
            Self::Fields
        } else {
            Self::Basic
        };
        self == group
    }
    /// Requirements come from renderer declarations, not host shader-name lists.
    pub fn for_chart(config: &Config, series: &[SeriesConfig]) -> Vec<Self> {
        let mut result = vec![Self::Basic];
        if let Some(style) = style_variant(&config.draw_style) {
            result.push(match style.key {
                StyleKey::Sketch => Self::Sketch,
                StyleKey::Milkyway => Self::Milkyway,
                StyleKey::Constellation => Self::Constellation,
            });
        }
        for item in series {
            let group = match item.render_type {
                DataRenderType::Histogram(_)
                | DataRenderType::CategoryBars(_)
                | DataRenderType::BoxPlot(_)
                | DataRenderType::RangeBars(_)
                | DataRenderType::RangeLinks(_) => Self::Bars,
                // Vectors prepare with the fields: both read the pool as
                // storage and share the colourbar.
                DataRenderType::Field(_)
                | DataRenderType::RgbImage(_)
                | DataRenderType::ChannelImage(_)
                | DataRenderType::Vector(_)
                // Streamline lines draw through the line pipelines (always
                // prepared) and their arrowheads through a vector pipeline.
                | DataRenderType::Streamlines(_)
                // A triangle mesh reads the field's group 2 (#210).
                | DataRenderType::TriMesh(_) => Self::Fields,
                DataRenderType::Xy(_)
                // A radar series draws through the line and scatter pipelines.
                | DataRenderType::Radar(_)
                // So does a ternary series, through its ternary entries, and
                // a parallel series through the line module's parallel
                // entries.
                | DataRenderType::Ternary(_)
                | DataRenderType::Parallel(_)
                // A monotonic envelope draws through the line pipeline
                // (#271), a solid one's stroke through the monotonic stroke
                // (#999), which the basic group prepares too.
                | DataRenderType::MonotonicLine(_) => Self::Basic,
                // Drawn on the CPU and composited (#203, #234): no GPU
                // pipeline.
                DataRenderType::EnergyLevels(_) | DataRenderType::Feynman(_) => continue,
                _ => continue,
            };
            if !result.contains(&group) {
                result.push(group);
            }
        }
        result
    }
}

/// Consuming this job does not borrow its originating renderer. Hosts deduplicate
/// jobs per renderer/feature and may drop uninstalled results after cancellation.
pub struct PipelinePreparation {
    feature: PreparationFeature,
    identity: u64,
    generation: u64,
    device: wgpu::Device,
    queue: wgpu::Queue,
    ledger: Arc<GpuLedger>,
    health: DeviceHealth,
    /// The renderer's pipeline cache (#478), which the preparation compiles
    /// through and hands back with the installed pipelines.
    pipeline_cache: Option<wgpu::PipelineCache>,
    format: wgpu::TextureFormat,
    pipelines: TargetPipelines,
    /// The host's pass count, which the radial frames are drawn at (#986).
    host_sample_count: u32,
    transform: wgpu::BindGroupLayout,
    style: wgpu::BindGroupLayout,
    mapped: wgpu::BindGroupLayout,
    value_map: wgpu::BindGroupLayout,
    selection: wgpu::BindGroupLayout,
    field: wgpu::BindGroupLayout,
    star: wgpu::BindGroupLayout,
    vector: wgpu::BindGroupLayout,
    category_bar: wgpu::BindGroupLayout,
    parallel: wgpu::BindGroupLayout,
    surface: wgpu::BindGroupLayout,
    view3d_value_map: wgpu::BindGroupLayout,
    region: wgpu::BindGroupLayout,
    polygon: wgpu::BindGroupLayout,
    /// Whether a picking job enables the picker: false when the renderer's
    /// picker is enabled already and the job only adds pick kernels.
    enable_picker: bool,
    /// The pick kernels a [`Renderer::begin_pick_preparation`] job warms
    /// and installs (#722).
    pick: Option<PickKernels>,
    /// Whether a basic job creates the stacked category-bar reduction: a
    /// chart's fit needs it and it is missing (#466), as
    /// `ensure_errorbar_extent_engine` creates it.
    stack_fit: bool,
    /// The renderer's background compiles, which a browser preparation
    /// waits on instead of issuing its own (#299).
    #[cfg(target_arch = "wasm32")]
    compile_queue: Option<crate::browser_compile::CompileQueue>,
}
/// Opaque actual GPU objects. Installation neither replays data nor changes Config.
pub struct PreparedPipelines {
    job: PipelinePreparation,
    contour: Option<crate::gpu_contour::ContourLabelPipelines>,
    arc: Option<data_render::line_arc::ArcScanPipelines>,
    extent: Option<crate::gpu_extent::GpuErrorbarExtentEngine>,
    picker: RendererPicker,
    ink_mask: Option<InkMaskPipeline>,
}

/// The kernels one chart's pick needs that the picker has not created:
/// the nearest-datum kernels of a point pick, or the typed data pick
/// kernels of a data pick.
#[derive(Clone, Copy)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
struct PickKernels {
    chart: ChartId,
    data: bool,
    /// Which of `NEAREST_PICK_COMPILES` a point pick still needs.
    nearest: [bool; 2],
    kernels: crate::gpu_data_pick::DataPickKernelSet,
}

fn failure(reason: impl std::fmt::Display) -> FiggyError {
    FiggyError::GpuResourceAllocationFailed {
        resource: "pipeline preparation",
        reason: reason.to_string(),
    }
}
/// The picker's shaders, borrowed from a preparation's pipelines.
macro_rules! picker_shaders {
    ($job:expr) => {
        $job.pipelines.shaders.data_pick()
    };
}

/// A preparation's [`PrewarmLayouts`], borrowed field by field so that
/// `pipelines` stays free for the prewarm's `&mut`.
macro_rules! preparation_layouts {
    ($job:expr, $contour:expr) => {
        PrewarmLayouts {
            precise: PreciseLayouts {
                device: &$job.device,
                cache: $job.pipeline_cache.as_ref(),
                transform_bgl: &$job.transform,
                style_bgl: &$job.style,
                per_point_style_map_bgl: &$job.mapped,
                point_value_map_bgl: &$job.value_map,
                data_selection_bgl: &$job.selection,
                field_bgl: &$job.field,
                vector_bgl: &$job.vector,
                category_bar_data_bgl: &$job.category_bar,
                parallel_bgl: &$job.parallel,
                star_data_bgl: &$job.star,
                label_pipelines: $contour,
                surface_format: $job.format,
            },
            queue: &$job.queue,
            feature: Some($job.feature),
        }
    };
}

impl PipelinePreparation {
    pub fn feature(&self) -> PreparationFeature {
        self.feature
    }
    /// Compile the feature's pipelines. In the browser this awaits
    /// WebGPU's asynchronous compiler and yields between pipelines; on
    /// native nothing waits, and `Self::compile_blocking` does the same
    /// work without an executor.
    pub async fn compile(
        mut self,
        observer: &mut dyn FnMut(InitEvent),
    ) -> Result<PreparedPipelines> {
        let mut parts = CompiledParts::new();
        #[cfg(feature = "radial")]
        if self.feature == PreparationFeature::Radial {
            #[cfg(target_arch = "wasm32")]
            crate::radial::RadialPipelines::compile_async(
                &self.device,
                self.format,
                self.host_sample_count,
            )
            .await?;
            self.create_radial()?;
            return Ok(self.prepared(parts));
        }
        if self.feature == PreparationFeature::Meshes {
            for stage in PrewarmMeshStage::ALL {
                self.prewarm_mesh_stage(stage, observer);
                crate::init::yield_init_frame().await;
            }
            parts.ink_mask = Some(self.ink_mask());
        } else if self.feature == PreparationFeature::Picking && !self.enable_picker {
            #[cfg(target_arch = "wasm32")]
            self.warm_pick_kernels().await;
        } else if self.feature == PreparationFeature::Picking {
            // The gate and reduce compiles a chart's warm-up scheduled
            // (#395) are waited for, issued first if they still wait, as
            // `enable_gpu_picking` does: when every one compiled, the picker
            // is created from the browser's cache, with no second compile.
            #[cfg(target_arch = "wasm32")]
            let warmed = match self.compile_queue.clone() {
                Some(queue) => {
                    let mut warmed = true;
                    for label in crate::gpu_pick::GATE_PIPELINE_LABELS {
                        warmed &= queue.wait_pick(self.pipelines.shaders.set, label).await;
                    }
                    warmed
                }
                None => false,
            };
            #[cfg(not(target_arch = "wasm32"))]
            let warmed = false;
            if warmed {
                parts
                    .picker
                    .enable_observed(
                        self.device.clone(),
                        self.queue.clone(),
                        self.ledger.clone(),
                        self.health.clone(),
                        self.pipeline_cache.clone(),
                        picker_shaders!(self),
                        &self.transform,
                        &self.field,
                        &self.mapped,
                        &self.vector,
                        &self.category_bar,
                        &self.parallel,
                        &self.polygon,
                        observer,
                    )
                    .map_err(failure)?;
            } else {
                parts
                    .picker
                    .enable_observed_async(
                        self.device.clone(),
                        self.queue.clone(),
                        self.ledger.clone(),
                        self.health.clone(),
                        self.pipeline_cache.clone(),
                        picker_shaders!(self),
                        &self.transform,
                        &self.field,
                        &self.mapped,
                        &self.vector,
                        &self.category_bar,
                        &self.parallel,
                        &self.polygon,
                        observer,
                    )
                    .await
                    .map_err(failure)?;
            }
            #[cfg(target_arch = "wasm32")]
            self.warm_pick_kernels().await;
        } else {
            #[cfg(target_arch = "wasm32")]
            data_render::prewarm_browser_render_feature(
                &self.device,
                self.format,
                self.pipelines.sample_count,
                Some(self.feature),
                self.pipelines.shaders.set,
                self.compile_queue.as_ref(),
                observer,
            )
            .await
            .map_err(failure)?;
            // Without `field` no contour is labelled (#620).
            if cfg!(feature = "field") && self.feature == PreparationFeature::Fields {
                #[cfg(target_arch = "wasm32")]
                crate::init::prewarm_compute_entries_js(
                    &self.device,
                    "contour.label.async",
                    &crate::gpu_contour::CONTOUR_ANCHOR_SHADER_BY_SET
                        .of(self.pipelines.shaders.set)
                        .source(),
                    &[
                        ("anchor_project", "anchor_seed"),
                        ("anchor_project", "anchor_step"),
                        ("anchor_project", "anchor_project"),
                        ("anchor_select", "anchor_select"),
                    ],
                    observer,
                )
                .await
                .map_err(failure)?;
                parts.contour = Some(self.contour_pipelines());
            }
            let layouts = preparation_layouts!(self, parts.contour.as_ref());
            self.pipelines
                .prewarm_all_observed(&layouts, observer)
                .await;
            if self.feature == PreparationFeature::Basic {
                parts.arc = Some(
                    data_render::line_arc::create_arc_scan_pipelines_by_set_async(
                        &self.device,
                        self.pipeline_cache.as_ref(),
                        self.pipelines.shaders.set,
                        observer,
                    )
                    .await
                    .map_err(failure)?,
                );
                crate::gpu_extent::GpuErrorbarExtentEngine::warm_device_async(&self.device)
                    .await
                    .map_err(failure)?;
                parts.extent = Some(self.extent_engine());
                if self.stack_fit {
                    #[cfg(target_arch = "wasm32")]
                    crate::init::prewarm_compute_entries_js(
                        &self.device,
                        "renderer.category_stack",
                        &data_render::BAR_SHADER_BY_SET
                            .of(self.pipelines.shaders.set)
                            .source(),
                        &[(
                            data_render::CATEGORY_STACK_FIT_LABEL,
                            data_render::CategoryStackFit::ENTRY,
                        )],
                        observer,
                    )
                    .await
                    .map_err(failure)?;
                    self.pipelines
                        .ensure_category_stack_fit(&self.device, self.pipeline_cache.as_ref());
                }
            }
        }
        Ok(self.prepared(parts))
    }

    /// [`Self::compile`] on native, without an executor: a native device
    /// compiles each pipeline when it is created, so nothing waits.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn compile_blocking(
        mut self,
        observer: &mut dyn FnMut(InitEvent),
    ) -> Result<PreparedPipelines> {
        let mut parts = CompiledParts::new();
        #[cfg(feature = "radial")]
        if self.feature == PreparationFeature::Radial {
            self.create_radial()?;
            return Ok(self.prepared(parts));
        }
        if self.feature == PreparationFeature::Meshes {
            for stage in PrewarmMeshStage::ALL {
                self.prewarm_mesh_stage(stage, observer);
            }
            parts.ink_mask = Some(self.ink_mask());
        } else if self.feature == PreparationFeature::Picking && !self.enable_picker {
            // A native device compiles each kernel when it is created.
        } else if self.feature == PreparationFeature::Picking {
            parts
                .picker
                .enable_observed(
                    self.device.clone(),
                    self.queue.clone(),
                    self.ledger.clone(),
                    self.health.clone(),
                    self.pipeline_cache.clone(),
                    picker_shaders!(self),
                    &self.transform,
                    &self.field,
                    &self.mapped,
                    &self.vector,
                    &self.category_bar,
                    &self.parallel,
                    &self.polygon,
                    observer,
                )
                .map_err(failure)?;
        } else {
            // Only a field's contours are labelled: without the `field`
            // feature the contour label modules are left out (#620).
            if cfg!(feature = "field") && self.feature == PreparationFeature::Fields {
                parts.contour = Some(self.contour_pipelines());
            }
            let layouts = preparation_layouts!(self, parts.contour.as_ref());
            self.pipelines
                .prewarm_all_observed_blocking(&layouts, observer);
            if self.feature == PreparationFeature::Basic {
                parts.arc = Some(data_render::line_arc::create_arc_scan_pipelines_by_set(
                    &self.device,
                    self.pipeline_cache.as_ref(),
                    self.pipelines.shaders.set,
                    observer,
                ));
                parts.extent = Some(self.extent_engine());
                if self.stack_fit {
                    self.pipelines
                        .ensure_category_stack_fit(&self.device, self.pipeline_cache.as_ref());
                }
            }
        }
        Ok(self.prepared(parts))
    }

    fn contour_pipelines(&self) -> crate::gpu_contour::ContourLabelPipelines {
        crate::gpu_contour::ContourLabelPipelines::new_by_set(
            &self.device,
            self.pipeline_cache.as_ref(),
            &self.field,
            self.pipelines.shaders.set,
        )
    }

    fn ink_mask(&self) -> InkMaskPipeline {
        InkMaskPipeline::new(&self.device, self.pipeline_cache.as_ref())
    }

    /// One mesh prewarm stage, into the job's own pipelines.
    fn prewarm_mesh_stage(&mut self, stage: PrewarmMeshStage, observer: &mut dyn FnMut(InitEvent)) {
        let layouts = MeshLayouts {
            device: &self.device,
            cache: self.pipeline_cache.as_ref(),
            format: self.format,
            transform: &self.transform,
            style: &self.style,
            field: &self.field,
            surface: &self.surface,
            mapped: &self.mapped,
            view3d_value_map: &self.view3d_value_map,
            vector: &self.vector,
            region: &self.region,
        };
        prewarm_mesh_stage_into(&mut self.pipelines, &layouts, stage, observer);
    }

    /// Compile, through the browser's async API, the pick kernels the job
    /// carries, or wait for the compile the queue scheduled for one (#381),
    /// so their creation at install hits the device's compilation cache.
    /// A failed compile is reported by that creation, as before.
    #[cfg(target_arch = "wasm32")]
    async fn warm_pick_kernels(&self) {
        let Some(pick) = self.pick else {
            return;
        };
        let set = self.pipelines.shaders.set;
        let queue = self.compile_queue.clone();
        if pick.data {
            for kernel in pick.kernels.iter() {
                if let Some(queue) = &queue
                    && queue.wait_pick(set, kernel.label()).await
                {
                    continue;
                }
                let compiled = crate::browser_compile::compute_with_constants(
                    &self.device,
                    kernel.label(),
                    &kernel.source(set),
                    kernel.entry(),
                    &[],
                )
                .await;
                if compiled.is_err() {
                    // The pick creates it synchronously and reports the same
                    // failure through the device's error scope.
                }
            }
            return;
        }
        for (needed, (tracked, (label, module))) in pick
            .nearest
            .into_iter()
            .zip(crate::gpu_pick::NEAREST_PICK_COMPILES)
        {
            if !needed {
                continue;
            }
            if let Some(queue) = &queue
                && queue.wait_pick(set, tracked).await
            {
                continue;
            }
            let compiled = crate::browser_compile::compute_with_constants(
                &self.device,
                label,
                &module.of(set).source(),
                "pick_nearest_points",
                &[],
            )
            .await;
            if compiled.is_err() {
                // The pick creates it synchronously and reports the same
                // failure through the device's error scope.
            }
        }
    }

    fn extent_engine(&self) -> crate::gpu_extent::GpuErrorbarExtentEngine {
        crate::gpu_extent::GpuErrorbarExtentEngine::new_tracked(
            &self.device,
            self.pipeline_cache.as_ref(),
            self.ledger.clone(),
        )
        .with_health(self.health.clone())
    }

    /// Create the radial pipelines into the job's set, for its target's
    /// format and sample count: in the browser after `compile_async`
    /// compiled them, so creating them waits for nothing.
    #[cfg(feature = "radial")]
    fn create_radial(&mut self) -> Result<()> {
        self.pipelines.radial = Some(crate::radial::RadialPipelines::create(
            &self.device,
            self.pipeline_cache.as_ref(),
            self.format,
            self.host_sample_count,
        )?);
        Ok(())
    }

    fn prepared(self, parts: CompiledParts) -> PreparedPipelines {
        PreparedPipelines {
            job: self,
            contour: parts.contour,
            arc: parts.arc,
            extent: parts.extent,
            picker: parts.picker,
            ink_mask: parts.ink_mask,
        }
    }
}

/// What a compile builds besides the job's own pipelines.
struct CompiledParts {
    contour: Option<crate::gpu_contour::ContourLabelPipelines>,
    arc: Option<data_render::line_arc::ArcScanPipelines>,
    extent: Option<crate::gpu_extent::GpuErrorbarExtentEngine>,
    picker: RendererPicker,
    ink_mask: Option<InkMaskPipeline>,
}

impl CompiledParts {
    fn new() -> Self {
        Self {
            contour: None,
            arc: None,
            extent: None,
            picker: RendererPicker::disabled(),
            ink_mask: None,
        }
    }
}

impl Renderer {
    pub fn preparation_ready(&self, feature: PreparationFeature) -> bool {
        let p = &self.pipelines;
        match feature {
            PreparationFeature::Basic | PreparationFeature::Bars | PreparationFeature::Fields => {
                // Every precise kind the feature prewarms but the line fill
                // and the stem, which this check has never waited for.
                let precise = PrecisePipeline::ALL.into_iter().all(|kind| {
                    !feature.includes_field(kind.field())
                        || !kind.compiled()
                        || matches!(kind, PrecisePipeline::Area | PrecisePipeline::ErrorbarStem)
                        || p.precise(kind).is_some()
                });
                precise
                    && match feature {
                        PreparationFeature::Basic => {
                            // Without `ternary` its entries are never
                            // created (#620, #644).
                            (p.ternary.iter().all(Option::is_some)
                                || cfg!(not(feature = "ternary")))
                                && self.arc_pipelines.is_some()
                                // A solid monotonic line's stroke (#999).
                                && (p.highlight[HighlightPipeline::MonotonicStroke as usize]
                                    .is_some()
                                    || cfg!(not(feature = "monotonic")))
                                && self.errorbar_extent_engine.is_some()
                                && !self.category_stack_fit_missing()
                        }
                        PreparationFeature::Bars => {
                            p.bar_envelope.is_some() || cfg!(not(feature = "bar"))
                        }
                        // Without `field` no contour is labelled (#620).
                        _ => self.contour_label_pipelines.is_some() || cfg!(not(feature = "field")),
                    }
            }
            PreparationFeature::Picking => matches!(
                self.picker.pipeline_state,
                PickerPipelineState::Ready { .. }
            ),
            PreparationFeature::Sketch => p.styled.contains_key(&StyleKey::Sketch),
            PreparationFeature::Milkyway => p.styled.contains_key(&StyleKey::Milkyway),
            PreparationFeature::Constellation => p.styled.contains_key(&StyleKey::Constellation),
            #[cfg(feature = "radial")]
            PreparationFeature::Radial => p.radial.is_some(),
            PreparationFeature::Meshes => {
                // A build leaves out the kinds of features it lacks (#620):
                // the surfaces and 3D views need `three_d`, the grid floor
                // contours `field`, the ternary regions `ternary`.
                self.ink_mask_pipeline.is_some()
                    && data_render::surface_mesh::SurfacePass::ALL
                        .into_iter()
                        .all(|pass| {
                            p.surface[pass as usize].is_some()
                                || cfg!(not(feature = "three_d"))
                                || (pass.on_floor() && cfg!(not(feature = "field")))
                        })
                    && (p.tri_surface.iter().all(Option::is_some) || cfg!(not(feature = "three_d")))
                    && View3dPipeline::ALL
                        .into_iter()
                        .all(|kind| !kind.compiled() || p.view3d[kind as usize].is_some())
                    && ((p.ternary_region.iter().all(Option::is_some)
                        && p.ternary_region_scan.is_some())
                        || cfg!(not(feature = "ternary")))
            }
        }
    }
    pub fn begin_preparation(&self, feature: PreparationFeature) -> Option<PipelinePreparation> {
        if self.preparation_ready(feature) {
            return None;
        }
        Some(self.preparation_job(feature))
    }

    /// A picking job for the pick of chart `id` at `request` (#722): it
    /// enables the picker when it is not enabled, and compiles the kernels
    /// the pick dispatches that the picker has not created, the nearest-datum
    /// kernels of the chart's projection for a point pick, or, with `data`,
    /// the typed data pick kernels of a [`ChartMut::pick_data`]. In a
    /// browser its compile waits for a kernel the compile queue scheduled
    /// instead of compiling it again (#381). [`Self::install_preparation`]
    /// creates them, so the pick that follows compiles nothing on the
    /// page's thread. `None` when the pick needs nothing more.
    pub fn begin_pick_preparation(
        &mut self,
        id: ChartId,
        request: GpuPickRequest,
        data: bool,
    ) -> Result<Option<PipelinePreparation>> {
        let result = self.pick_kernels_needed(id, request, data);
        let pick = self.reported(result)?;
        let enable_picker = !self.preparation_ready(PreparationFeature::Picking);
        if !enable_picker && pick.is_none() {
            return Ok(None);
        }
        let mut job = self.preparation_job(PreparationFeature::Picking);
        job.enable_picker = enable_picker;
        job.pick = pick;
        Ok(Some(job))
    }

    /// The kernels chart `id`'s pick at `request` needs that the picker
    /// has not created, if any.
    fn pick_kernels_needed(
        &mut self,
        id: ChartId,
        request: GpuPickRequest,
        data: bool,
    ) -> Result<Option<PickKernels>> {
        self.check_device_and_pool()?;
        let view3d = self
            .chart_states
            .get(&id)
            .ok_or(FiggyError::from(
                crate::gpu_pick::GpuPickError::UnknownChart(id),
            ))?
            .config
            .view_3d()
            .is_some();
        // A native pick creates its kernels on the calling thread, where
        // nothing compiles in the background: there is nothing to prepare.
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (view3d, request, data);
            Ok(None)
        }
        #[cfg(target_arch = "wasm32")]
        {
            let set = self.pipelines.shaders.set;
            let mut pick = PickKernels {
                chart: id,
                data,
                nearest: [false; 2],
                kernels: crate::gpu_data_pick::DataPickKernelSet::EMPTY,
            };
            if data {
                let needed = self.data_pick_kernels_for(id, request)?;
                for kernel in needed.iter() {
                    if self.picker.data_kernels.get(kernel).is_none() {
                        pick.kernels = pick
                            .kernels
                            .union(crate::gpu_data_pick::DataPickKernelSet::EMPTY.with(kernel));
                    }
                }
                if pick.kernels == crate::gpu_data_pick::DataPickKernelSet::EMPTY {
                    return Ok(None);
                }
            } else {
                let (flat, flat_3d) = match &self.picker.nearest {
                    Some(pipelines) if pipelines.set() == set => {
                        (pipelines.has_flat(), pipelines.has_3d() || !view3d)
                    }
                    _ => (false, !view3d),
                };
                pick.nearest = [!flat, !flat_3d];
                if pick.nearest == [false; 2] {
                    return Ok(None);
                }
            }
            Ok(Some(pick))
        }
    }

    fn preparation_job(&self, feature: PreparationFeature) -> PipelinePreparation {
        PipelinePreparation {
            feature,
            identity: self.renderer_identity,
            generation: self.target_pipeline_generation,
            device: self.device.clone(),
            queue: self.queue.clone(),
            ledger: self.gpu_ledger.clone(),
            health: self.health.clone(),
            pipeline_cache: self.pipeline_cache.clone(),
            format: self.surface_format,
            pipelines: TargetPipelines::empty_for_preparation(&self.pipelines),
            host_sample_count: self.host_sample_count,
            transform: self.transform_bgl.clone(),
            style: self.style_bgl.clone(),
            mapped: self.per_point_style_map_bgl.clone(),
            value_map: self.point_value_map_bgl.clone(),
            selection: self.data_selection_bgl.clone(),
            field: self.field_bgl.clone(),
            star: self.star_data_bgl.clone(),
            vector: self.vector_bgl.clone(),
            category_bar: self.category_bar_data_bgl.clone(),
            parallel: self.parallel_bgl.clone(),
            surface: self.surface_bgl.clone(),
            view3d_value_map: self.view3d_value_map_bgl.clone(),
            region: self.region_bgl.clone(),
            polygon: self.polygon_bgl.clone(),
            enable_picker: true,
            pick: None,
            stack_fit: feature == PreparationFeature::Basic && self.category_stack_fit_missing(),
            #[cfg(target_arch = "wasm32")]
            compile_queue: self.compile_queue.clone(),
        }
    }
    pub fn install_preparation(&mut self, prepared: PreparedPipelines) -> Result<()> {
        let result = self.install_preparation_unreported(prepared);
        self.reported(result)
    }

    fn install_preparation_unreported(&mut self, prepared: PreparedPipelines) -> Result<()> {
        let PreparedPipelines {
            job,
            contour,
            arc,
            extent,
            picker,
            ink_mask,
        } = prepared;
        if self.renderer_identity != job.identity
            || self.target_pipeline_generation != job.generation
            || self.device != job.device
            || self.surface_format != job.format
            || self.target_sample_count != job.pipelines.sample_count
            || self.host_sample_count != job.host_sample_count
            // Begun before the renderer moved to the full shaders
            // (#299): its pipelines are the basic ones.
            || self.pipelines.shaders.set != job.pipelines.shaders.set
        {
            return Err(FiggyError::StaleStateToken {
                reason: "preparation belongs to a different renderer or target generation".into(),
            });
        }
        self.pipelines.merge_preparation(job.pipelines);
        if self.contour_label_pipelines.is_none() {
            self.contour_label_pipelines = contour;
        }
        if self.arc_pipelines.is_none() {
            self.arc_pipelines = arc;
        }
        if self.errorbar_extent_engine.is_none() {
            self.errorbar_extent_engine = extent;
        }
        if self.ink_mask_pipeline.is_none() {
            self.ink_mask_pipeline = ink_mask;
        }
        if !matches!(
            self.picker.pipeline_state,
            PickerPipelineState::Ready { .. }
        ) && matches!(picker.pipeline_state, PickerPipelineState::Ready { .. })
        {
            self.picker.pipeline_state = picker.pipeline_state;
        }
        if let Some(pick) = job.pick {
            self.install_pick_kernels(pick).map_err(FiggyError::from)?;
        }
        Ok(())
    }

    /// Create the pick kernels a pick preparation compiled, from the
    /// device's compilation cache. Only a browser job carries any.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    fn install_pick_kernels(
        &mut self,
        pick: PickKernels,
    ) -> std::result::Result<(), crate::gpu_pick::GpuPickError> {
        if pick.data {
            let bundle = self.picker.ready_data_bundle()?;
            for kernel in pick.kernels.iter() {
                self.picker.data_kernels.ensure(&bundle, kernel)?;
            }
            return Ok(());
        }
        let view3d = self
            .chart_states
            .get(&pick.chart)
            .ok_or(crate::gpu_pick::GpuPickError::UnknownChart(pick.chart))?
            .config
            .view_3d()
            .is_some();
        let bundle = self.picker.ready_bundle()?;
        let set = bundle.set;
        let pipelines = match &mut self.picker.nearest {
            Some(pipelines) if pipelines.set() == set => pipelines,
            slot => slot.insert(crate::gpu_pick::NearestPickPipelines::new(set)),
        };
        pipelines.ensure(&bundle);
        if view3d {
            pipelines.ensure_3d(&bundle);
        }
        Ok(())
    }
}

impl TargetPipelines {
    fn empty_for_preparation(source: &Self) -> Self {
        Self {
            shaders: source.shaders.clone(),
            axis: source.axis.clone(),
            sample_count: source.sample_count,
            styled: HashMap::new(),
            coverage_missed: std::sync::atomic::AtomicU8::new(0),
            #[cfg(test)]
            line_shapes_off: false,
            precise: std::array::from_fn(|_| None),
            precise_lanes: std::array::from_fn(|_| data_render::LaneVariants::default()),
            ternary_lanes: std::array::from_fn(|_| data_render::LaneVariants::default()),
            genomic_lanes: std::array::from_fn(|_| data_render::LaneVariants::default()),
            genomic: Default::default(),
            highlight: Default::default(),
            ribbon: Default::default(),
            view3d_lanes: std::array::from_fn(|_| data_render::LaneVariants::default()),
            ternary: Default::default(),
            view3d: Default::default(),
            surface_shader: source.surface_shader.clone(),
            surface: Default::default(),
            tri_mesh_shader: source.tri_mesh_shader.clone(),
            tri_mesh: Default::default(),
            tri_surface_shader: source.tri_surface_shader.clone(),
            tri_surface: Default::default(),
            molecule_shader: source.molecule_shader.clone(),
            molecule: Default::default(),
            cartoon_shader: source.cartoon_shader.clone(),
            cartoon: Default::default(),
            cartoon_indices: source.cartoon_indices.clone(),
            // Compiled for the target on the first panel that turns it on.
            lighting: None,
            marks: None,
            ternary_region_shader: source.ternary_region_shader.clone(),
            ternary_region: Default::default(),
            // Compute pipelines: the target's format does not enter them.
            ternary_region_scan: source.ternary_region_scan.clone(),
            polygon_shader: source.polygon_shader.clone(),
            fish_shader: source.fish_shader.clone(),
            polygon: Default::default(),
            // Compute pipelines: the target's format does not enter them.
            polygon_index: source.polygon_index.clone(),
            bar_envelope: None,
            // A compute pipeline: the target's format does not enter it.
            category_stack_fit: source.category_stack_fit.clone(),
            // Built for this same target; a prepare never creates it.
            #[cfg(feature = "radial")]
            radial: source.radial.clone(),
            #[cfg(feature = "map")]
            map: source.map.clone(),
        }
    }
    fn merge_preparation(&mut self, other: Self) {
        #[cfg(feature = "radial")]
        if self.radial.is_none() {
            self.radial = other.radial;
        }
        #[cfg(feature = "map")]
        if self.map.is_none() {
            self.map = other.map;
        }
        if self.ternary_region_scan.is_none() {
            self.ternary_region_scan = other.ternary_region_scan;
        }
        for (slot, other) in self.precise.iter_mut().zip(other.precise) {
            if slot.is_none() {
                *slot = other;
            }
        }
        for (slot, other) in self.ternary.iter_mut().zip(other.ternary) {
            if slot.is_none() {
                *slot = other;
            }
        }
        for (slot, other) in self.view3d.iter_mut().zip(other.view3d) {
            if slot.is_none() {
                *slot = other;
            }
        }
        for (slot, other) in self.genomic.iter_mut().zip(other.genomic) {
            if slot.is_none() {
                *slot = other;
            }
        }
        for (slot, other) in self.highlight.iter_mut().zip(other.highlight) {
            if slot.is_none() {
                *slot = other;
            }
        }
        for (slot, other) in self.ribbon.iter_mut().zip(other.ribbon) {
            if slot.is_none() {
                *slot = other;
            }
        }
        if self.surface_shader.is_none() {
            self.surface_shader = other.surface_shader;
        }
        for (slot, other) in self.surface.iter_mut().zip(other.surface) {
            if slot.is_none() {
                *slot = other;
            }
        }
        if self.tri_mesh_shader.is_none() {
            self.tri_mesh_shader = other.tri_mesh_shader;
        }
        for (slot, other) in self.tri_mesh.iter_mut().zip(other.tri_mesh) {
            if slot.is_none() {
                *slot = other;
            }
        }
        if self.tri_surface_shader.is_none() {
            self.tri_surface_shader = other.tri_surface_shader;
        }
        if self.polygon_shader.is_none() {
            self.polygon_shader = other.polygon_shader;
        }
        if self.fish_shader.is_none() {
            self.fish_shader = other.fish_shader;
        }
        if self.polygon_index.is_none() {
            self.polygon_index = other.polygon_index;
        }
        for (slot, other) in self.polygon.iter_mut().zip(other.polygon) {
            if slot.is_none() {
                *slot = other;
            }
        }
        for (slot, other) in self.ternary_region.iter_mut().zip(other.ternary_region) {
            if slot.is_none() {
                *slot = other;
            }
        }
        for (slot, other) in self.tri_surface.iter_mut().zip(other.tri_surface) {
            if slot.is_none() {
                *slot = other;
            }
        }
        if self.molecule_shader.is_none() {
            self.molecule_shader = other.molecule_shader;
        }
        for (slot, other) in self.molecule.iter_mut().zip(other.molecule) {
            if slot.is_none() {
                *slot = other;
            }
        }
        if self.cartoon_shader.is_none() {
            self.cartoon_shader = other.cartoon_shader;
        }
        if self.cartoon_indices.is_none() {
            self.cartoon_indices = other.cartoon_indices;
        }
        if self.lighting.is_none() {
            self.lighting = other.lighting;
        }
        if self.marks.is_none() {
            self.marks = other.marks;
        }
        for (slot, other) in self.cartoon.iter_mut().zip(other.cartoon) {
            if slot.is_none() {
                *slot = other;
            }
        }
        if self.bar_envelope.is_none() {
            self.bar_envelope = other.bar_envelope;
        }
        if self.category_stack_fit.is_none() {
            self.category_stack_fit = other.category_stack_fit;
        }
        for (key, value) in other.styled {
            self.styled.entry(key).or_insert(value);
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    fn renderer() -> Renderer {
        let (device, queue) = crate::test_gpu::device();
        Renderer::try_new(
            RendererDevice::new(device, queue).expect("figgy poll thread"),
            wgpu::TextureFormat::Rgba8Unorm,
            4096,
        )
        .unwrap()
    }
    #[test]
    fn detached_preparation_preserves_edits_and_caches_each_group() {
        let mut r = renderer();
        let id = r
            .register_chart(crate::default::default_config(), vec![])
            .unwrap();
        for &feature in PreparationFeature::ALL {
            let job = r.begin_preparation(feature).unwrap();
            let mut config = r.chart_config(id).unwrap().clone();
            config.bottom_x.max += 1.0;
            r.set_chart_config(id, config.clone()).unwrap();
            // A job owns no renderer borrow; mutations remain available even
            // after its compile future has been created.
            let mut observer = |_| {};
            let future = job.compile(&mut observer);
            r.set_chart_config(id, config.clone()).unwrap();
            let prepared = crate::test_gpu::block_on(future).unwrap();
            r.install_preparation(prepared).unwrap();
            assert_eq!(r.chart_config(id).unwrap(), &config);
            assert!(r.preparation_ready(feature));
            assert!(r.begin_preparation(feature).is_none());
        }
    }
    /// A pick preparation (#722) enables the picker through an owned job;
    /// once installed, a pick needs nothing more, natively, where the pick
    /// creates its kernels on the calling thread.
    /// A radial preparation (#722) installs the radial pipelines, so a
    /// radial chart then registers without compiling them.
    #[cfg(feature = "radial")]
    #[test]
    fn a_radial_preparation_installs_the_radial_pipelines() {
        let mut r = renderer();
        assert!(!r.preparation_ready(PreparationFeature::Radial));
        assert_eq!(
            PreparationFeature::from_name("radial"),
            Some(PreparationFeature::Radial)
        );
        assert!(!PreparationFeature::ALL.contains(&PreparationFeature::Radial));
        let job = r
            .begin_preparation(PreparationFeature::Radial)
            .expect("a fresh renderer has no radial pipelines");
        let prepared = crate::test_gpu::block_on(job.compile(&mut |_| {})).unwrap();
        r.install_preparation(prepared).unwrap();
        assert!(r.preparation_ready(PreparationFeature::Radial));
        assert!(r.begin_preparation(PreparationFeature::Radial).is_none());
        let held = r.pipelines.radial.as_ref().map(|p| p.sample_count);
        assert_eq!(held, Some(r.host_sample_count));
    }

    #[test]
    fn a_pick_preparation_enables_the_picker_through_a_job() {
        let mut r = renderer();
        let id = r
            .register_chart(crate::default::default_config(), vec![])
            .unwrap();
        let request = GpuPickRequest::new(
            [10.0, 10.0],
            Rect {
                x: 0,
                y: 0,
                width: 320,
                height: 240,
            },
            1.0,
            8.0,
        );
        for data in [false, true] {
            let mut r = renderer();
            let id = r
                .register_chart(crate::default::default_config(), vec![])
                .unwrap();
            let job = r
                .begin_pick_preparation(id, request, data)
                .unwrap()
                .expect("a fresh renderer has no picker");
            let prepared = crate::test_gpu::block_on(job.compile(&mut |_| {})).unwrap();
            r.install_preparation(prepared).unwrap();
            assert!(r.preparation_ready(PreparationFeature::Picking));
            assert!(
                r.begin_pick_preparation(id, request, data)
                    .unwrap()
                    .is_none()
            );
        }
        // A chart that is gone is refused.
        r.remove_chart(id).unwrap();
        assert!(r.begin_pick_preparation(id, request, false).is_err());
    }

    #[test]
    fn detached_preparation_rejects_replaced_target_and_other_renderer() {
        let mut r = renderer();
        let prepared = crate::test_gpu::block_on(
            r.begin_preparation(PreparationFeature::Sketch)
                .unwrap()
                .compile(&mut |_| {}),
        )
        .unwrap();
        r.target_pipeline_generation += 1;
        assert!(matches!(
            r.install_preparation(prepared),
            Err(FiggyError::StaleStateToken { .. })
        ));
        assert!(!r.preparation_ready(PreparationFeature::Sketch));
        let job = r.begin_preparation(PreparationFeature::Sketch).unwrap();
        drop(r);
        let prepared = crate::test_gpu::block_on(job.compile(&mut |_| {})).unwrap();
        let mut replacement = renderer();
        assert!(matches!(
            replacement.install_preparation(prepared),
            Err(FiggyError::StaleStateToken { .. })
        ));
    }
}

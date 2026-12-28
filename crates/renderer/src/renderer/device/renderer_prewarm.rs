//! The renderer's prewarm entry points and their stages.

use super::*;

/// A renderer's [`PrewarmLayouts`], borrowed field by field so that
/// `pipelines` stays free for the prewarm's `&mut`.
macro_rules! renderer_prewarm_layouts {
    ($renderer:expr) => {
        PrewarmLayouts {
            precise: PreciseLayouts {
                device: &$renderer.device,
                cache: $renderer.pipeline_cache.as_ref(),
                transform_bgl: &$renderer.transform_bgl,
                style_bgl: &$renderer.style_bgl,
                per_point_style_map_bgl: &$renderer.per_point_style_map_bgl,
                point_value_map_bgl: &$renderer.point_value_map_bgl,
                data_selection_bgl: &$renderer.data_selection_bgl,
                field_bgl: &$renderer.field_bgl,
                vector_bgl: &$renderer.vector_bgl,
                category_bar_data_bgl: &$renderer.category_bar_data_bgl,
                parallel_bgl: &$renderer.parallel_bgl,
                star_data_bgl: &$renderer.star_data_bgl,
                label_pipelines: $renderer.contour_label_pipelines.as_ref(),
                surface_format: $renderer.surface_format,
            },
            queue: &$renderer.queue,
            feature: None,
        }
    };
}
/// A renderer prewarm's mesh stages, in order.
#[derive(Clone, Copy)]
pub(in crate::renderer) enum PrewarmMeshStage {
    Surface,
    TriSurface,
    View3d,
    TernaryRegion,
}

impl PrewarmMeshStage {
    pub(in crate::renderer) const ALL: [Self; 4] = [
        Self::Surface,
        Self::TriSurface,
        Self::View3d,
        Self::TernaryRegion,
    ];
}

pub(super) fn prewarm_extent_failure(error: FiggyError) -> FiggyError {
    let reason = match error {
        FiggyError::GpuExtent(error) => error.to_string(),
        other => other.to_string(),
    };
    FiggyError::GpuResourceAllocationFailed {
        resource: "fit extent compute pipelines",
        reason,
    }
}

pub(super) fn prewarm_picking_failure(error: FiggyError) -> FiggyError {
    let reason = match error {
        FiggyError::GpuPick(error) => error.to_string(),
        other => other.to_string(),
    };
    FiggyError::GpuResourceAllocationFailed {
        resource: "point picking compute pipelines",
        reason,
    }
}

impl Renderer {
    /// Compile and retain the resident Cartesian pipeline groups before first use.
    ///
    /// Covers data/style rendering, contour-label compute, arc scans, fit reduction
    /// and GPU picking. The radial pipelines are outside this scope: the
    /// renderer creates them with its first `register_radial_chart` (or
    /// `register_radial_chart_async`). The nonresident matrix/tile
    /// streaming pipelines are outside it too. Chart-specific data, views,
    /// styles, atlases and result buffers can still require allocation afterwards.
    ///
    /// The observer in `options` receives a started/finished pair around
    /// each independently scheduled stage. On wasm every finished stage yields to the browser so
    /// host UI and file parsing remain live while the renderer is preparing.
    /// Repeated calls reuse installed caches while their target generation remains
    /// valid. A target-format or sample-count change can require new pipelines.
    /// This does not guarantee zero driver compilation cost on the first draw.
    /// Native hosts without an executor call `prewarm_all_blocking`.
    pub async fn prewarm_all(&mut self, mut options: PrewarmOptions<'_>) -> Result<()> {
        let mut noop = |_| {};
        let observer = options.observer_or(&mut noop);
        let result = self.prewarm_all_observed_unreported(observer).await;
        self.reported(result)
    }

    pub(super) async fn prewarm_all_observed_unreported(
        &mut self,
        observer: &mut dyn FnMut(InitEvent),
    ) -> Result<()> {
        self.check_device_and_pool()?;
        // Only a field's contours are labelled: without the `field`
        // feature the contour label modules are left out (#620).
        if cfg!(feature = "field") && self.contour_label_pipelines.is_none() {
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
            .map_err(|reason| FiggyError::GpuResourceAllocationFailed {
                resource: "contour label compute pipelines",
                reason,
            })?;
            self.prewarm_contour_labels(observer);
            crate::init::yield_init_frame().await;
        }
        // The browser's asynchronous compiler first, for every group that
        // is not installed yet: a renderer built minimally has warmed only
        // its fullscreen pipeline, and the creations below would otherwise
        // compile on the main thread (#299).
        #[cfg(target_arch = "wasm32")]
        for &feature in PreparationFeature::ALL {
            if matches!(
                feature,
                PreparationFeature::Picking | PreparationFeature::Meshes
            ) || self.preparation_ready(feature)
            {
                continue;
            }
            data_render::prewarm_browser_render_feature(
                &self.device,
                self.surface_format,
                self.target_sample_count,
                Some(feature),
                self.pipelines.shaders.set,
                self.compile_queue.as_ref(),
                observer,
            )
            .await
            .map_err(|reason| FiggyError::GpuResourceAllocationFailed {
                resource: "browser render pipeline prewarm",
                reason,
            })?;
        }
        let layouts = renderer_prewarm_layouts!(self);
        self.pipelines
            .prewarm_all_observed(&layouts, observer)
            .await;
        for stage in PrewarmMeshStage::ALL {
            self.prewarm_mesh_stage(stage, observer);
            crate::init::yield_init_frame().await;
        }
        if self.arc_pipelines.is_none() {
            self.arc_pipelines = Some(
                data_render::line_arc::create_arc_scan_pipelines_by_set_async(
                    &self.device,
                    self.pipeline_cache.as_ref(),
                    self.pipelines.shaders.set,
                    observer,
                )
                .await
                .map_err(|reason| FiggyError::GpuResourceAllocationFailed {
                    resource: "line arc compute pipelines",
                    reason,
                })?,
            );
        }
        if self.errorbar_extent_engine.is_none() {
            started(observer, "renderer.prewarm", "fit extent compute");
            self.ensure_errorbar_extent_engine()
                .await
                .map_err(prewarm_extent_failure)?;
            finished(observer, "renderer.prewarm", "fit extent compute");
            crate::init::yield_init_frame().await;
        }
        // The ink mask pass a chart's first pick runs (#381, #569).
        if self.ink_mask_pipeline.is_none() {
            self.ink_mask_pipeline = Some(InkMaskPipeline::new(
                &self.device,
                self.pipeline_cache.as_ref(),
            ));
        }
        started(observer, "renderer.prewarm", "point picking compute");
        let result = self
            .enable_gpu_picking_observed_async_unreported(observer)
            .await;
        self.reported_as(result.map_err(FiggyError::from), std::convert::identity)
            .map_err(prewarm_picking_failure)?;
        finished(observer, "renderer.prewarm", "point picking compute");
        crate::init::yield_init_frame().await;
        Ok(())
    }

    /// [`Self::prewarm_all`], creating every pipeline on this thread
    /// without waiting: on native nothing in a prewarm waits but the
    /// browser's yields, which this one has none of.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn prewarm_all_blocking(&mut self, mut options: PrewarmOptions<'_>) -> Result<()> {
        let mut noop = |_| {};
        let observer = options.observer_or(&mut noop);
        let result = self.prewarm_all_observed_blocking_unreported(observer);
        self.reported(result)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn prewarm_all_observed_blocking_unreported(
        &mut self,
        observer: &mut dyn FnMut(InitEvent),
    ) -> Result<()> {
        self.check_device_and_pool()?;
        // Without the `field` feature no contour is labelled (#620).
        if cfg!(feature = "field") && self.contour_label_pipelines.is_none() {
            self.prewarm_contour_labels(observer);
        }
        let layouts = renderer_prewarm_layouts!(self);
        self.pipelines
            .prewarm_all_observed_blocking(&layouts, observer);
        for stage in PrewarmMeshStage::ALL {
            self.prewarm_mesh_stage(stage, observer);
        }
        if self.arc_pipelines.is_none() {
            self.arc_pipelines = Some(data_render::line_arc::create_arc_scan_pipelines_by_set(
                &self.device,
                self.pipeline_cache.as_ref(),
                self.pipelines.shaders.set,
                observer,
            ));
        }
        if self.errorbar_extent_engine.is_none() {
            started(observer, "renderer.prewarm", "fit extent compute");
            self.ensure_errorbar_extent_engine_blocking()
                .map_err(prewarm_extent_failure)?;
            finished(observer, "renderer.prewarm", "fit extent compute");
        }
        // The ink mask pass a chart's first pick runs (#381, #569).
        if self.ink_mask_pipeline.is_none() {
            self.ink_mask_pipeline = Some(InkMaskPipeline::new(
                &self.device,
                self.pipeline_cache.as_ref(),
            ));
        }
        started(observer, "renderer.prewarm", "point picking compute");
        self.enable_gpu_picking_observed(observer)
            .map_err(prewarm_picking_failure)?;
        finished(observer, "renderer.prewarm", "point picking compute");
        Ok(())
    }

    pub(super) fn prewarm_contour_labels(&mut self, observer: &mut dyn FnMut(InitEvent)) {
        let pipelines = crate::init::observe_value(
            observer,
            "renderer.prewarm",
            "contour label engine",
            || {
                crate::gpu_contour::ContourLabelPipelines::new_by_set(
                    &self.device,
                    self.pipeline_cache.as_ref(),
                    &self.field_bgl,
                    self.pipelines.shaders.set,
                )
            },
        );
        self.contour_label_pipelines = Some(pipelines);
    }

    /// One of a prewarm's mesh stages: the 3D surface and its floor
    /// contours, a triangle mesh's surface and floor contours, the 3D
    /// scatter and line entries, or the ternary region.
    pub(super) fn prewarm_mesh_stage(
        &mut self,
        stage: PrewarmMeshStage,
        observer: &mut dyn FnMut(InitEvent),
    ) {
        let layouts = MeshLayouts {
            device: &self.device,
            cache: self.pipeline_cache.as_ref(),
            format: self.surface_format,
            transform: &self.transform_bgl,
            style: &self.style_bgl,
            field: &self.field_bgl,
            surface: &self.surface_bgl,
            mapped: &self.per_point_style_map_bgl,
            view3d_value_map: &self.view3d_value_map_bgl,
            vector: &self.vector_bgl,
            region: &self.region_bgl,
        };
        prewarm_mesh_stage_into(&mut self.pipelines, &layouts, stage, observer);
    }
}

/// The layouts and target the mesh prewarm stages create their pipelines
/// with: the renderer's own, or a preparation job's (#722).
pub(in crate::renderer) struct MeshLayouts<'a> {
    pub(in crate::renderer) device: &'a wgpu::Device,
    pub(in crate::renderer) cache: Option<&'a wgpu::PipelineCache>,
    pub(in crate::renderer) format: wgpu::TextureFormat,
    pub(in crate::renderer) transform: &'a wgpu::BindGroupLayout,
    pub(in crate::renderer) style: &'a wgpu::BindGroupLayout,
    pub(in crate::renderer) field: &'a wgpu::BindGroupLayout,
    pub(in crate::renderer) surface: &'a wgpu::BindGroupLayout,
    pub(in crate::renderer) mapped: &'a wgpu::BindGroupLayout,
    pub(in crate::renderer) view3d_value_map: &'a wgpu::BindGroupLayout,
    pub(in crate::renderer) vector: &'a wgpu::BindGroupLayout,
    pub(in crate::renderer) region: &'a wgpu::BindGroupLayout,
}

pub(in crate::renderer) fn prewarm_mesh_stage_into(
    pipelines: &mut TargetPipelines,
    l: &MeshLayouts<'_>,
    stage: PrewarmMeshStage,
    observer: &mut dyn FnMut(InitEvent),
) {
    // A build without `three_d` draws no 3D chart and leaves its modules
    // out (#620).
    if !cfg!(feature = "three_d")
        && matches!(
            stage,
            PrewarmMeshStage::Surface | PrewarmMeshStage::TriSurface | PrewarmMeshStage::View3d
        )
    {
        return;
    }
    // Nor without `ternary` a ternary region.
    if !cfg!(feature = "ternary") && matches!(stage, PrewarmMeshStage::TernaryRegion) {
        return;
    }
    match stage {
        PrewarmMeshStage::Surface => {
            // The 3D surface and its floor contours (`Config.view_3d`).
            started(observer, "renderer.prewarm", "surface");
            for pass in data_render::surface_mesh::SurfacePass::ALL {
                // The floor contours are a field's, drawn by the field
                // module, which a build without `field` leaves out (#620).
                if pass.on_floor() && !cfg!(feature = "field") {
                    continue;
                }
                pipelines.ensure_surface_pass(
                    l.device,
                    l.cache,
                    [l.transform, l.style, l.field, l.surface],
                    l.format,
                    pass,
                );
            }
            finished(observer, "renderer.prewarm", "surface");
        }
        PrewarmMeshStage::TriSurface => {
            // A triangle mesh on a 3D chart: its surface and its floor
            // contours (#210).
            started(observer, "renderer.prewarm", "triangle surface");
            for pass in data_render::surface_mesh::SurfacePass::ALL {
                pipelines.ensure_tri_surface_pass(
                    l.device,
                    l.cache,
                    [l.transform, l.style, l.field, l.surface],
                    l.format,
                    pass,
                );
            }
            finished(observer, "renderer.prewarm", "triangle surface");
        }
        PrewarmMeshStage::View3d => {
            // The 3D scatter and line entries (#132).
            for kind in View3dPipeline::ALL {
                if kind.compiled() && pipelines.view3d[kind as usize].is_none() {
                    started(observer, "renderer.prewarm", kind.stage());
                    pipelines.ensure_view3d_pass(
                        l.device,
                        l.cache,
                        [
                            l.transform,
                            l.style,
                            l.mapped,
                            l.surface,
                            l.view3d_value_map,
                            l.vector,
                        ],
                        l.format,
                        kind,
                    );
                    finished(observer, "renderer.prewarm", kind.stage());
                }
            }
        }
        PrewarmMeshStage::TernaryRegion => {
            // A ternary series' region fill (`TernaryRegionStyle`).
            started(observer, "renderer.prewarm", "ternary region");
            for pass in data_render::ternary_region::TernaryRegionPass::ALL {
                pipelines.ensure_ternary_region_pass(
                    l.device,
                    l.cache,
                    l.transform,
                    l.region,
                    l.format,
                    pass,
                );
            }
            // The ring-start scan the region draw and pick read (#49).
            pipelines.ensure_ternary_region_scan(l.device, l.cache);
            finished(observer, "renderer.prewarm", "ternary region");
        }
    }
}

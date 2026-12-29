//! The radial pipelines, a radial chart's caches, and the budget check.

use super::*;

/// The radial chart's pipelines for one render target (#512, #572), shared
/// by every radial chart of a [`crate::Renderer`]: held in the renderer's
/// target pipeline set, created with its first radial chart, and again when
/// the target's format or sample count changes.
#[derive(Clone, Debug)]
pub(crate) struct RadialPipelines {
    pub(crate) format: wgpu::TextureFormat,
    /// The sample count of the host's target, which [`Self::target`] draws
    /// into.
    pub(crate) sample_count: u32,
    pub(crate) layout: wgpu::BindGroupLayout,
    /// The single-sample pipeline: exports and vector exports render into
    /// single-sample targets, and a single-sample host target draws with it.
    pub(crate) pipeline: wgpu::RenderPipeline,
    /// The pipeline for a multisampled host target (#572), from the same
    /// module and layout; `None` at sample count 1, where
    /// [`Self::pipeline`] draws the host's target too.
    pub(crate) target: Option<wgpu::RenderPipeline>,
    pub(crate) pick_layout: wgpu::BindGroupLayout,
    pub(crate) pick_pipeline: wgpu::ComputePipeline,
}

impl RadialPipelines {
    /// Whether a radial chart draws into `format`: RGBA8/BGRA8, linear or
    /// sRGB.
    pub(crate) fn supports(format: wgpu::TextureFormat) -> bool {
        matches!(
            format,
            wgpu::TextureFormat::Rgba8Unorm
                | wgpu::TextureFormat::Rgba8UnormSrgb
                | wgpu::TextureFormat::Bgra8Unorm
                | wgpu::TextureFormat::Bgra8UnormSrgb
        )
    }

    /// Compile the radial modules through WebGPU's asynchronous compiler,
    /// with the checked production pipeline descriptors, before
    /// [`Self::create`] publishes the wgpu-owned pipelines: the browser's
    /// compile path. Native hosts create them synchronously.
    #[cfg(target_arch = "wasm32")]
    pub(crate) async fn compile_async(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> crate::Result<()> {
        // The single-sample pipeline always, the target's when it differs.
        for samples in std::iter::once(1).chain((sample_count > 1).then_some(sample_count)) {
            crate::browser_compile::render(
                device,
                &[(
                    RADIAL_SHADER.source().into(),
                    &[("radial surfaces", "radial surfaces")],
                )],
                format,
                samples,
                None,
                &mut |_| {},
            )
            .await
            .map_err(RadialError::Gpu)?;
        }
        crate::browser_compile::compute(
            device,
            "renderer.radial_pick",
            &RADIAL_PICK_SHADER.source(),
            &[("radial pick", "pick")],
            &mut |_| {},
        )
        .await
        .map_err(|error| RadialError::Gpu(error).into())
    }

    /// The pipelines for a target of `format` and `sample_count`, through
    /// the bundle's pipeline cache (#478). Supports RGBA8/BGRA8, linear or
    /// sRGB targets.
    pub(crate) fn create(
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> crate::Result<Self> {
        if !Self::supports(format) {
            return Err(RadialError::Invalid(crate::RuleKind::RadialTargetFormat).into());
        }
        let layout = crate::gpu_compile::bind_group_layout(
            device,
            &wgpu::BindGroupLayoutDescriptor {
                label: Some("radial chart"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: wgpu::BufferSize::new(112),
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Storage { read_only: true },
                            has_dynamic_offset: false,
                            min_binding_size: wgpu::BufferSize::new(
                                std::mem::size_of::<Sector>() as u64
                            ),
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: false },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                ],
            },
        );
        let pl = crate::gpu_compile::pipeline_layout(
            device,
            &wgpu::PipelineLayoutDescriptor {
                label: Some("radial chart"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            },
        );
        let shader = crate::gpu_compile::shader_module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some("radial surfaces"),
                source: wgpu::ShaderSource::Wgsl(RADIAL_SHADER.source().into()),
            },
        );
        let surfaces = |count: u32| {
            crate::gpu_compile::render_pipeline(
                device,
                cache,
                &wgpu::RenderPipelineDescriptor {
                    label: Some("radial surfaces"),
                    layout: Some(&pl),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some("vs"),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    primitive: Default::default(),
                    depth_stencil: None,
                    multisample: wgpu::MultisampleState {
                        count,
                        ..Default::default()
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some("fs"),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format,
                            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    multiview_mask: None,
                    cache: None,
                },
            )
        };
        let pipeline = surfaces(1);
        let target = (sample_count > 1).then(|| surfaces(sample_count));
        // The pick module's own bindings: its query, the frame's sectors and
        // its result.
        let pick_layout = crate::gpu_compile::bind_group_layout(
            device,
            &wgpu::BindGroupLayoutDescriptor {
                label: Some("radial pick"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::COMPUTE,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: wgpu::BufferSize::new(std::mem::size_of::<
                                RadialPickQueryGpu,
                            >()
                                as u64),
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::COMPUTE,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Storage { read_only: true },
                            has_dynamic_offset: false,
                            min_binding_size: wgpu::BufferSize::new(
                                std::mem::size_of::<Sector>() as u64
                            ),
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::COMPUTE,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Storage { read_only: false },
                            has_dynamic_offset: false,
                            min_binding_size: wgpu::BufferSize::new(RADIAL_PICK_RESULT_BYTES),
                        },
                        count: None,
                    },
                ],
            },
        );
        let pick_pipeline_layout = crate::gpu_compile::pipeline_layout(
            device,
            &wgpu::PipelineLayoutDescriptor {
                label: Some("radial pick"),
                bind_group_layouts: &[Some(&pick_layout)],
                immediate_size: 0,
            },
        );
        let pick_shader = crate::gpu_compile::shader_module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some("radial pick"),
                source: wgpu::ShaderSource::Wgsl(RADIAL_PICK_SHADER.source().into()),
            },
        );
        let pick_pipeline = crate::gpu_compile::compute_pipeline(
            device,
            cache,
            &wgpu::ComputePipelineDescriptor {
                label: Some("radial pick"),
                layout: Some(&pick_pipeline_layout),
                module: &pick_shader,
                entry_point: Some("pick"),
                compilation_options: Default::default(),
                cache: None,
            },
        );
        Ok(Self {
            format,
            sample_count,
            layout,
            pipeline,
            target,
            pick_layout,
            pick_pipeline,
        })
    }
}

impl RadialCache {
    /// The caches of a radial chart registered on a renderer of `gpu`,
    /// drawing with `pipelines`.
    pub(crate) fn new(gpu: RendererDevice, pipelines: &RadialPipelines) -> Self {
        Self {
            gpu,
            pipelines: pipelines.clone(),
            cached: None,
            annotations_cached: None,
            annotation_layer: crate::annotation::RadialAnnotationCache::new(
                pipelines.format,
                pipelines.sample_count,
            ),
            offscreen: None,
        }
    }

    /// The pipelines this chart draws with, `pipelines` once the renderer's
    /// target format or sample count changed: the caches, built for the old
    /// target, go.
    pub(crate) fn use_pipelines(&mut self, pipelines: &RadialPipelines) {
        if self.pipelines.format != pipelines.format
            || self.pipelines.sample_count != pipelines.sample_count
        {
            self.pipelines = pipelines.clone();
            self.annotation_layer = crate::annotation::RadialAnnotationCache::new(
                pipelines.format,
                pipelines.sample_count,
            );
            self.cached = None;
            self.annotations_cached = None;
        }
    }
}

impl RadialCache {
    pub(super) fn admit(&self, extra: u64) -> crate::Result<()> {
        let ledger = self.gpu.ledger();
        let needed = ledger.total_bytes().saturating_add(extra);
        let limit = ledger.budget_limit();
        if needed > limit {
            Err(RadialError::Budget { needed, limit }.into())
        } else {
            Ok(())
        }
    }
}

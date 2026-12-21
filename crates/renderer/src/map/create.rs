//! The map pipelines: one module, six pipelines per sample count (fill
//! with the background, opaque line, translucent line, point, and the
//! selected feature's line and point highlight), for the host's target and
//! for exports, and three pick pipelines.

use super::MAP_SHADER;

/// The sample count of a map export: fills have no other antialiasing.
pub(crate) const EXPORT_SAMPLES: u32 = 4;

/// The map pipelines for one sample count, in draw-kind order.
#[derive(Clone, Debug)]
pub(crate) struct MapPipelineSet {
    pub(crate) fill: wgpu::RenderPipeline,
    pub(crate) line: wgpu::RenderPipeline,
    pub(crate) line_joined: wgpu::RenderPipeline,
    pub(crate) point: wgpu::RenderPipeline,
    pub(crate) line_highlight: wgpu::RenderPipeline,
    pub(crate) point_highlight: wgpu::RenderPipeline,
}

/// The pick pipelines: the draws into a single-sampled [`PICK_FORMAT`]
/// target of feature ids.
#[derive(Clone, Debug)]
pub(crate) struct MapPickSet {
    pub(crate) fill: wgpu::RenderPipeline,
    pub(crate) line: wgpu::RenderPipeline,
    pub(crate) point: wgpu::RenderPipeline,
}

/// A pick's target: the layer plus one and the feature id.
pub(crate) const PICK_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg32Uint;

impl MapPickSet {
    /// The pick pipeline of a draw of `kind`; highlights take no picks.
    pub(crate) fn get(&self, kind: super::frame::DrawKind) -> Option<&wgpu::RenderPipeline> {
        use super::frame::DrawKind;
        match kind {
            DrawKind::Fill => Some(&self.fill),
            DrawKind::Line | DrawKind::LineJoined => Some(&self.line),
            DrawKind::Point => Some(&self.point),
            DrawKind::LineHighlight | DrawKind::PointHighlight => None,
        }
    }
}

impl MapPipelineSet {
    pub(crate) fn get(&self, kind: super::frame::DrawKind) -> &wgpu::RenderPipeline {
        match kind {
            super::frame::DrawKind::Fill => &self.fill,
            super::frame::DrawKind::Line => &self.line,
            super::frame::DrawKind::LineJoined => &self.line_joined,
            super::frame::DrawKind::Point => &self.point,
            super::frame::DrawKind::LineHighlight => &self.line_highlight,
            super::frame::DrawKind::PointHighlight => &self.point_highlight,
        }
    }
}

/// The map chart's pipelines for one render target (#699), shared by every
/// map chart of a renderer: held in the target pipeline set, created with
/// its first map chart and again when the target's format or sample count
/// changes.
#[derive(Clone, Debug)]
pub(crate) struct MapPipelines {
    pub(crate) format: wgpu::TextureFormat,
    pub(crate) sample_count: u32,
    pub(crate) layout: wgpu::BindGroupLayout,
    /// For the host's target, at its sample count.
    pub(crate) target: MapPipelineSet,
    /// For exports, at [`EXPORT_SAMPLES`]; `None` when the target's sample
    /// count is that already.
    pub(crate) export: Option<MapPipelineSet>,
    /// For picks.
    pub(crate) pick: MapPickSet,
}

impl MapPipelines {
    /// Whether a map chart draws into `format`: RGBA8/BGRA8, linear or sRGB.
    pub(crate) fn supports(format: wgpu::TextureFormat) -> bool {
        matches!(
            format,
            wgpu::TextureFormat::Rgba8Unorm
                | wgpu::TextureFormat::Rgba8UnormSrgb
                | wgpu::TextureFormat::Bgra8Unorm
                | wgpu::TextureFormat::Bgra8UnormSrgb
        )
    }

    /// The pipelines an export draws with.
    pub(crate) fn export_set(&self) -> &MapPipelineSet {
        self.export.as_ref().unwrap_or(&self.target)
    }

    /// The pipelines for a target of `format` and `sample_count`, through
    /// the bundle's pipeline cache.
    pub(crate) fn create(
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> crate::Result<Self> {
        if !Self::supports(format) {
            return Err(super::MapError::TargetFormat.into());
        }
        let storage = |binding: u32, min: u64| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(min),
            },
            count: None,
        };
        let layout = crate::gpu_compile::bind_group_layout(
            device,
            &wgpu::BindGroupLayoutDescriptor {
                label: Some("map chart"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: wgpu::BufferSize::new(std::mem::size_of::<
                                super::frame::GlobalsGpu,
                            >()
                                as u64),
                        },
                        count: None,
                    },
                    storage(1, 4),
                    storage(2, std::mem::size_of::<super::frame::DrawGpu>() as u64),
                    storage(3, std::mem::size_of::<super::frame::StyleGpu>() as u64),
                ],
            },
        );
        let pipeline_layout = crate::gpu_compile::pipeline_layout(
            device,
            &wgpu::PipelineLayoutDescriptor {
                label: Some("map chart"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            },
        );
        let shader = crate::gpu_compile::shader_module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some("map"),
                source: wgpu::ShaderSource::Wgsl(MAP_SHADER.source().into()),
            },
        );
        let raw = |label: &'static str,
                   vs: &'static str,
                   fs: &'static str,
                   count: u32,
                   target: wgpu::ColorTargetState| {
            crate::gpu_compile::render_pipeline(
                device,
                cache,
                &wgpu::RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(&pipeline_layout),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some(vs),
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
                        entry_point: Some(fs),
                        compilation_options: Default::default(),
                        targets: &[Some(target)],
                    }),
                    multiview_mask: None,
                    cache: None,
                },
            )
        };
        let pipeline = |label: &'static str,
                        vs: &'static str,
                        fs: (&'static str, &'static str),
                        count: u32| {
            // A multisampled target tests each pixel against its draw's
            // clip (the `_clipped` fragment entries); a single-sampled one
            // relies on the scissor.
            let fs = if count > 1 { fs.1 } else { fs.0 };
            raw(
                label,
                vs,
                fs,
                count,
                wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                },
            )
        };
        let pick = |label: &'static str, vs: &'static str, fs: &'static str| {
            raw(
                label,
                vs,
                fs,
                1,
                wgpu::ColorTargetState {
                    format: PICK_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                },
            )
        };
        let set = |count: u32| MapPipelineSet {
            fill: pipeline("map fill", "vs_fill", ("fs_fill", "fs_fill_clipped"), count),
            line: pipeline("map line", "vs_line", ("fs_line", "fs_line_clipped"), count),
            line_joined: pipeline(
                "map line joined",
                "vs_line_joined",
                ("fs_line_joined", "fs_line_joined_clipped"),
                count,
            ),
            point: pipeline(
                "map point",
                "vs_point",
                ("fs_point", "fs_point_clipped"),
                count,
            ),
            line_highlight: pipeline(
                "map line highlight",
                "vs_line_highlight",
                ("fs_line", "fs_line_clipped"),
                count,
            ),
            point_highlight: pipeline(
                "map point highlight",
                "vs_point_highlight",
                ("fs_point", "fs_point_clipped"),
                count,
            ),
        };
        let target = set(sample_count);
        let export = (sample_count != EXPORT_SAMPLES).then(|| set(EXPORT_SAMPLES));
        let pick = MapPickSet {
            fill: pick("map fill pick", "vs_fill_pick", "fs_fill_pick"),
            line: pick("map line pick", "vs_line_pick", "fs_line_pick"),
            point: pick("map point pick", "vs_point_pick", "fs_point_pick"),
        };
        Ok(Self {
            format,
            sample_count,
            layout,
            target,
            export,
            pick,
        })
    }
}

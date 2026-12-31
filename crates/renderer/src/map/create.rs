//! The map pipelines: one module, six pipelines per sample count (fill
//! with the background, opaque line, translucent line, point, and the
//! selected feature's line and point highlight), for the host's target and
//! for exports, and three pick pipelines. The labels (#699 phase 5) have
//! their own pipelines, created by the first frame that places labels
//! ([`LabelPipelines`]), so a map without labels compiles none of them.

use super::{
    MAP_LABEL_PLACE_SHADER, MAP_LABEL_SHADER, MAP_LABEL_VALUES_SHADER, MAP_SHADER,
    MAP_VALUES_SHADER,
};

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

/// A pick's target: the layer plus one, the feature id and the part
/// (`MAP_PICK_GEOMETRY` or `MAP_PICK_LABEL`, `map_tile.wgsl`).
pub(crate) const PICK_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Uint;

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
    /// Whether these are the value pipelines (#1041), from the value module
    /// (`MAP_VALUES_SHADER`) that colours and sizes features by their
    /// columns. A frame without value mappings draws with the plain set,
    /// whose module holds none of that code.
    pub(crate) values: bool,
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
        Ok(Self::build(device, cache, format, sample_count, None))
    }

    /// The value pipelines beside these plain ones (#1041), sharing their
    /// group 0 layout: created by the first frame of a chart whose styles
    /// map a value, from the value modules (`MAP_VALUES_SHADER`,
    /// `MAP_LABEL_VALUES_SHADER`) assembled beside the plain ones.
    pub(crate) fn with_values(
        &self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        Self::build(
            device,
            cache,
            self.format,
            self.sample_count,
            Some(&self.layout),
        )
    }

    /// The pipelines, plain when `shared` is `None` (a new layout) and the
    /// value variant over the plain set's layout otherwise.
    fn build(
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        format: wgpu::TextureFormat,
        sample_count: u32,
        shared: Option<&wgpu::BindGroupLayout>,
    ) -> Self {
        let values = shared.is_some();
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
        let layout = shared.cloned().unwrap_or_else(|| {
            crate::gpu_compile::bind_group_layout(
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
                                >(
                                )
                                    as u64),
                            },
                            count: None,
                        },
                        storage(1, 4),
                        storage(2, std::mem::size_of::<super::frame::DrawGpu>() as u64),
                        storage(3, std::mem::size_of::<super::frame::StyleGpu>() as u64),
                        // The column pool, the value mappings and their colours
                        // (#1041).
                        storage(4, 4),
                        storage(5, std::mem::size_of::<super::frame::ValueStyleGpu>() as u64),
                        storage(6, 16),
                    ],
                },
            )
        });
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
                label: Some(if values { "map values" } else { "map" }),
                source: wgpu::ShaderSource::Wgsl(
                    if values {
                        MAP_VALUES_SHADER
                    } else {
                        MAP_SHADER
                    }
                    .source()
                    .into(),
                ),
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
        // The value variants carry their own labels, so captures and the
        // prewarm contract tell them apart.
        let name = |plain: &'static str, valued: &'static str| if values { valued } else { plain };
        let set = |count: u32| MapPipelineSet {
            fill: pipeline(
                name("map fill", "map fill values"),
                "vs_fill",
                ("fs_fill", "fs_fill_clipped"),
                count,
            ),
            line: pipeline(
                name("map line", "map line values"),
                "vs_line",
                ("fs_line", "fs_line_clipped"),
                count,
            ),
            line_joined: pipeline(
                name("map line joined", "map line joined values"),
                "vs_line_joined",
                ("fs_line_joined", "fs_line_joined_clipped"),
                count,
            ),
            point: pipeline(
                name("map point", "map point values"),
                "vs_point",
                ("fs_point", "fs_point_clipped"),
                count,
            ),
            line_highlight: pipeline(
                name("map line highlight", "map line highlight values"),
                "vs_line_highlight",
                ("fs_line", "fs_line_clipped"),
                count,
            ),
            point_highlight: pipeline(
                name("map point highlight", "map point highlight values"),
                "vs_point_highlight",
                ("fs_point", "fs_point_clipped"),
                count,
            ),
        };
        let target = set(sample_count);
        let export = (sample_count != EXPORT_SAMPLES).then(|| set(EXPORT_SAMPLES));
        let pick = MapPickSet {
            fill: pick(
                name("map fill pick", "map fill pick values"),
                "vs_fill_pick",
                "fs_fill_pick",
            ),
            line: pick(
                name("map line pick", "map line pick values"),
                "vs_line_pick",
                "fs_line_pick",
            ),
            point: pick(
                name("map point pick", "map point pick values"),
                "vs_point_pick",
                "fs_point_pick",
            ),
        };
        Self {
            format,
            sample_count,
            values,
            layout,
            target,
            export,
            pick,
        }
    }
}

/// The label pipelines (#699 phase 5) for one render target: the
/// placement's three compute pipelines (gather, sort, place) and their bind
/// group layouts, and the label draw for the target's sample count, for
/// exports and for picks. Held by the tile arena, which creates them with
/// the first frame that places labels and again when the target's format
/// or sample count changes.
#[derive(Clone, Debug)]
pub(crate) struct LabelPipelines {
    pub(crate) format: wgpu::TextureFormat,
    pub(crate) sample_count: u32,
    /// Group 0 of the placement: the map globals, the arena and the draw
    /// records.
    pub(crate) place_map: wgpu::BindGroupLayout,
    /// Group 1 of the placement (`map_label_place.wgsl`).
    pub(crate) place: wgpu::BindGroupLayout,
    /// Group 2 of the placement: one sort step, at a dynamic offset.
    pub(crate) step: wgpu::BindGroupLayout,
    /// Group 1 of the label draw (`map_label.wgsl`).
    pub(crate) draw: wgpu::BindGroupLayout,
    pub(crate) gather: wgpu::ComputePipeline,
    pub(crate) sort: wgpu::ComputePipeline,
    pub(crate) keep: wgpu::ComputePipeline,
    pub(crate) sampler: wgpu::Sampler,
    /// The kept labels for the host's target, at its sample count.
    pub(crate) target: wgpu::RenderPipeline,
    /// For exports, at [`EXPORT_SAMPLES`]; `None` when the target's sample
    /// count is that already.
    pub(crate) export: Option<wgpu::RenderPipeline>,
    pub(crate) pick: wgpu::RenderPipeline,
    /// Whether the label marker maps values (#1041), as the map set it was
    /// made beside.
    pub(crate) values: bool,
}

impl LabelPipelines {
    /// The label pipelines beside `map` (whose group 0 layout the label
    /// draw shares), through the bundle's pipeline cache.
    pub(crate) fn create(
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        map: &MapPipelines,
    ) -> Self {
        let buffer = |binding: u32,
                      visibility: wgpu::ShaderStages,
                      ty: wgpu::BufferBindingType,
                      min: u64| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(min),
            },
            count: None,
        };
        let read = wgpu::BufferBindingType::Storage { read_only: true };
        let write = wgpu::BufferBindingType::Storage { read_only: false };
        let uniform = wgpu::BufferBindingType::Uniform;
        let globals_size = std::mem::size_of::<super::frame::GlobalsGpu>() as u64;
        let draw_size = std::mem::size_of::<super::frame::DrawGpu>() as u64;
        let label_globals = std::mem::size_of::<super::labels::LabelGlobalsGpu>() as u64;
        let cell_size = std::mem::size_of::<super::labels::CellGpu>() as u64;
        let candidate = super::labels::CANDIDATE_BYTES;
        let compute = wgpu::ShaderStages::COMPUTE;
        let vertex = wgpu::ShaderStages::VERTEX;
        let both = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let layout = |label: &'static str, entries: &[wgpu::BindGroupLayoutEntry]| {
            crate::gpu_compile::bind_group_layout(
                device,
                &wgpu::BindGroupLayoutDescriptor {
                    label: Some(label),
                    entries,
                },
            )
        };
        let place_map = layout(
            "map label placement map",
            &[
                buffer(0, compute, uniform, globals_size),
                buffer(1, compute, read, 4),
                buffer(2, compute, read, draw_size),
            ],
        );
        let place = layout(
            "map label placement",
            &[
                buffer(0, compute, uniform, label_globals),
                buffer(1, compute, read, cell_size),
                buffer(2, compute, read, 16),
                buffer(3, compute, write, candidate),
                buffer(4, compute, write, 16),
                buffer(5, compute, write, 4),
                buffer(6, compute, write, 16 + candidate),
            ],
        );
        let step = layout(
            "map label sort step",
            &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: compute,
                ty: wgpu::BindingType::Buffer {
                    ty: uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(16),
                },
                count: None,
            }],
        );
        let draw = layout(
            "map label draw",
            &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: both,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                buffer(2, vertex, read, cell_size),
                buffer(3, vertex, read, 16),
                buffer(4, vertex, read, 16 + candidate),
                buffer(5, both, uniform, label_globals),
            ],
        );
        let draw_layout = crate::gpu_compile::pipeline_layout(
            device,
            &wgpu::PipelineLayoutDescriptor {
                label: Some("map label draw"),
                bind_group_layouts: &[Some(&map.layout), Some(&draw)],
                immediate_size: 0,
            },
        );
        let shader = crate::gpu_compile::shader_module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some(if map.values {
                    "map label values"
                } else {
                    "map label"
                }),
                source: wgpu::ShaderSource::Wgsl(
                    if map.values {
                        MAP_LABEL_VALUES_SHADER
                    } else {
                        MAP_LABEL_SHADER
                    }
                    .source()
                    .into(),
                ),
            },
        );
        let render = |label: &'static str,
                      vs: &'static str,
                      fs: &'static str,
                      count: u32,
                      target: wgpu::ColorTargetState| {
            crate::gpu_compile::render_pipeline(
                device,
                cache,
                &wgpu::RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(&draw_layout),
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
        // Labels lie inside the data area, so the area's scissor is the
        // only clip they need at any sample count.
        let blended = |count: u32| {
            render(
                if map.values {
                    "map label values"
                } else {
                    "map label"
                },
                "vs_label",
                "fs_label",
                count,
                wgpu::ColorTargetState {
                    format: map.format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                },
            )
        };
        let target = blended(map.sample_count);
        let export = (map.sample_count != EXPORT_SAMPLES).then(|| blended(EXPORT_SAMPLES));
        let pick = render(
            if map.values {
                "map label pick values"
            } else {
                "map label pick"
            },
            "vs_label_pick",
            "fs_label_pick",
            1,
            wgpu::ColorTargetState {
                format: PICK_FORMAT,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            },
        );
        let place_layout = crate::gpu_compile::pipeline_layout(
            device,
            &wgpu::PipelineLayoutDescriptor {
                label: Some("map label placement"),
                bind_group_layouts: &[Some(&place_map), Some(&place), Some(&step)],
                immediate_size: 0,
            },
        );
        let place_shader = crate::gpu_compile::shader_module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some("map label placement"),
                source: wgpu::ShaderSource::Wgsl(MAP_LABEL_PLACE_SHADER.source().into()),
            },
        );
        let pass = |label: &'static str, entry: &'static str| {
            crate::gpu_compile::compute_pipeline(
                device,
                cache,
                &wgpu::ComputePipelineDescriptor {
                    label: Some(label),
                    layout: Some(&place_layout),
                    module: &place_shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    cache: None,
                },
            )
        };
        Self {
            format: map.format,
            sample_count: map.sample_count,
            gather: pass("map label gather", "cs_label_gather"),
            sort: pass("map label sort", "cs_label_sort"),
            keep: pass("map label place", "cs_label_place"),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("map label atlas"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            place_map,
            place,
            step,
            draw,
            target,
            export,
            pick,
            values: map.values,
        }
    }

    /// The label draw for an export.
    pub(crate) fn export_pipeline(&self) -> &wgpu::RenderPipeline {
        self.export.as_ref().unwrap_or(&self.target)
    }
}

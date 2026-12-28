//! Polygon series (#650): many filled polygons read from columns, drawn by
//! analytic area coverage (`polygon.wgsl`, SHADER_COMMON.md §5.35).
//!
//! A series' vertices are a ragged column (its values every vertex's x, one
//! group per polygon) and a plain y column index-aligned with the ragged
//! values. Nothing is triangulated, tessellated or stored: one instance per
//! polygon draws a quad over the polygon's box, and the fragment stage walks
//! the polygon's edges to find the even-odd coverage of its pixel and its
//! distance to the outline. The only buffers a series adds are its
//! [`PolygonParamsGpu`] uniform and, under a value or category colouring,
//! the colour map's uniform and colours (`value_map.rs`), and the edge index
//! each draw and pick builds on the GPU before it reads it and drops after
//! ([`PolygonIndexEntryGpu`], 32 B per 32 vertices, per 1,024 and per
//! 32,768: about one byte per vertex).
//!
//! Group 2 of every polygon entry: the pool as storage (0), the params (1),
//! the colour map's params (2) and colours (3), and the edge index (4). The
//! fill binds no group 1; the selection binds the data selection uniform as
//! group 1, and the pick its query (`gpu_data_pick.rs`). The index build
//! binds its own group 2: the pool, the params and the index to write (5).
//!
//! A fish series (#674) draws over the same group 2 from a module of its
//! own (`fish.wgsl`, §5.36), [`PolygonPass::FishFill`] and
//! [`PolygonPass::FishSelection`], so a chart that draws polygons compiles
//! none of the fish code. A fish series builds no edge index: its group 2
//! holds the one-entry index no walk reads.

/// The assembled polygon module.
pub(crate) const POLYGON_SHADER_BY_SET: crate::shader_assembly::AssembledBySet =
    // Left out without `polygon` (#620).
    if cfg!(feature = "polygon") {
            crate::shader_assembly::assembled_by_set!(
                "data_render/common/transform.wgsl",
                set,
                "data_render/common/projection.wgsl",
                "data_render/common/sample_validity.wgsl",
                "data_render/common/column_lanes.wgsl",
                "data_render/common/ramp.wgsl",
                "data_render/common/data_pick.wgsl",
                "data_render/common/area_coverage.wgsl",
                "data_render/common/polygon_params.wgsl",
                "data_render/common/polygon_pick.wgsl",
                "data_render/polygon.wgsl",
            )
        } else {
            crate::shader_assembly::AssembledBySet::COMPILED_OUT
        };
/// The full assembly of [`POLYGON_SHADER_BY_SET`]: the module a chart with
/// an axis break, a probability axis or polar coordinates compiles.
#[cfg(any(test, all(feature = "test-internals", feature = "polygon")))]
pub(crate) const POLYGON_SHADER: crate::shader_assembly::Assembled = POLYGON_SHADER_BY_SET.mercator;

/// The assembled fish module (#674, SHADER_COMMON.md §5.36): a fish
/// series' bands over the polygon group 2, a module of its own so a chart
/// that draws polygons compiles none of it.
#[cfg(feature = "hierarchy")]
pub(crate) const FISH_SHADER_BY_SET: crate::shader_assembly::AssembledBySet = crate::shader_assembly::assembled_by_set!(
    "data_render/common/transform.wgsl",
    set,
    "data_render/common/projection.wgsl",
    "data_render/common/sample_validity.wgsl",
    "data_render/common/column_lanes.wgsl",
    "data_render/common/ramp.wgsl",
    "data_render/common/data_pick.wgsl",
    "data_render/common/polygon_params.wgsl",
    "data_render/common/polygon_pick.wgsl",
    "data_render/fish.wgsl",
);

/// Vertices per polygon instance: two triangles over its box.
pub const POLYGON_VERTICES: u32 = 6;

/// `PolygonParamsGpu::look[3]` of a fish series (#674): children centred in
/// their parent (`fish.wgsl::FISH_LAYOUT_CENTERED`).
pub(crate) const FISH_LAYOUT_CENTERED: f32 = 0.0;
/// `PolygonParamsGpu::look[3]` of a fish series: children stacked from the
/// parent's lower edge (`fish.wgsl::FISH_LAYOUT_STACKED`).
pub(crate) const FISH_LAYOUT_STACKED: f32 = 1.0;

/// `PolygonParamsGpu::color[1]`: every polygon in the series colour.
pub(crate) const POLYGON_COLOR_SINGLE: u32 = 0;
/// `PolygonParamsGpu::color[1]`: each polygon's value through the colourbar.
pub(crate) const POLYGON_COLOR_VALUE: u32 = 1;
/// `PolygonParamsGpu::color[1]`: each polygon's category's colour.
pub(crate) const POLYGON_COLOR_CATEGORY: u32 = 2;

/// GPU twin: `polygon.wgsl::PolygonParams`.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct PolygonParamsGpu {
    /// The series colour, premultiplied.
    pub series_premul: [f32; 4],
    /// The outline colour, straight; a negative alpha strokes each polygon
    /// in its own colour.
    pub outline_color: [f32; 4],
    /// The f32 lane bases of the ragged x values, the y column and the
    /// ragged offsets, and the polygon count.
    pub bases: [u32; 4],
    /// The colour column's lane base, the colouring, the vertices both
    /// columns hold, the colour column's rows.
    pub color: [u32; 4],
    /// Fill opacity, outline half width in render pixels, outline opacity,
    /// and a fish series' layout (`FISH_LAYOUT_*`, #674; 0 for polygons).
    /// Under the fish module `bases` is the layout record's lane base, the
    /// time column's, the times and the bands, and `color[2]` the clones.
    pub look: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<PolygonParamsGpu>() == 80);

/// GPU twin: `polygon.wgsl::PolygonIndexEntry`, one per run of vertices.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct PolygonIndexEntryGpu {
    /// The pixel box of the run's placed vertices and the vertex after it.
    pub bounds: [f32; 4],
    /// One past the run's last vertex that cannot be placed, its first
    /// ring end, its placed vertices, unused.
    pub links: [u32; 4],
}

const _: () = assert!(std::mem::size_of::<PolygonIndexEntryGpu>() == 32);

/// Vertices per chunk of the edge index: `POLYGON_CHUNK` in the shader.
pub const POLYGON_INDEX_CHUNK: u32 = 32;
/// Vertices per block of the edge index: `POLYGON_BLOCK` in the shader.
pub const POLYGON_INDEX_BLOCK: u32 = 1024;
/// Vertices per span of the edge index: `POLYGON_SPAN` in the shader.
pub const POLYGON_INDEX_SPAN: u32 = 32768;
/// Invocations per workgroup of the index build entries.
const POLYGON_INDEX_WORKGROUP: u32 = 64;

/// The chunks, the blocks and the spans of the edge index over `vertices`.
fn polygon_index_runs(vertices: u32) -> [u32; 3] {
    [
        vertices.div_ceil(POLYGON_INDEX_CHUNK),
        vertices.div_ceil(POLYGON_INDEX_BLOCK),
        vertices.div_ceil(POLYGON_INDEX_SPAN),
    ]
}

/// The bytes of the edge index over `vertices`: one entry per chunk, per
/// block and per span, at least one entry.
pub fn polygon_index_bytes(vertices: u32) -> u64 {
    let entries: u64 = polygon_index_runs(vertices)
        .iter()
        .map(|&n| u64::from(n))
        .sum();
    entries.max(1) * std::mem::size_of::<PolygonIndexEntryGpu>() as u64
}

/// Which polygon pipeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum PolygonPass {
    /// The fill and the outline (`vs_polygon` / `fs_polygon`).
    Fill,
    /// The picked polygon's highlight (`vs_polygon_selection` /
    /// `fs_polygon_selection`), with the data selection uniform as group 1.
    Selection,
    /// A fish series' bands (#674), from the fish module (`vs_fish` /
    /// `fs_fish`).
    FishFill,
    /// A picked clone's highlight (`vs_fish_selection` /
    /// `fs_fish_selection`), with the data selection uniform as group 1.
    FishSelection,
}

// `TargetPipelines::polygon` has `SLOTS` slots, indexed by
// [`PolygonPass::slot`]: the polygon passes plain and indexed, then the fish
// passes, which have no indexed pipeline.
const _: () = assert!(PolygonPass::FishSelection.slot(false) + 1 == PolygonPass::SLOTS);

impl PolygonPass {
    /// The pipeline slots, whether or not the build draws the fish passes:
    /// the polygon passes plain and indexed, the fish passes plain.
    pub const SLOTS: usize = 6;

    /// The passes this build draws: the fish passes only with the
    /// `hierarchy` feature (#674).
    #[cfg(feature = "hierarchy")]
    pub const ALL: [PolygonPass; 4] = [
        PolygonPass::Fill,
        PolygonPass::Selection,
        PolygonPass::FishFill,
        PolygonPass::FishSelection,
    ];
    /// The passes this build draws: the fish passes only with the
    /// `hierarchy` feature (#674).
    #[cfg(not(feature = "hierarchy"))]
    pub const ALL: [PolygonPass; 2] = [PolygonPass::Fill, PolygonPass::Selection];

    /// Whether the pass is the fish module's.
    pub const fn is_fish(self) -> bool {
        matches!(self, PolygonPass::FishFill | PolygonPass::FishSelection)
    }

    /// Whether the pass highlights the selection (group 1 holds the data
    /// selection uniform).
    pub const fn is_selection(self) -> bool {
        matches!(self, PolygonPass::Selection | PolygonPass::FishSelection)
    }

    /// The slot of the pass's plain or `indexed` pipeline. A fish pass has
    /// one pipeline, whatever `indexed` says.
    pub(crate) const fn slot(self, indexed: bool) -> usize {
        match self {
            PolygonPass::Fill => indexed as usize,
            PolygonPass::Selection => 2 + indexed as usize,
            PolygonPass::FishFill => 4,
            PolygonPass::FishSelection => 5,
        }
    }

    /// The entries of the plain pipeline, which walks every edge, or of the
    /// `indexed` one, which walks through the edge index (a series with a
    /// polygon that can hold a run). A fish pass has one pair.
    fn entries(self, indexed: bool) -> (&'static str, &'static str) {
        match (self, indexed) {
            (PolygonPass::Fill, false) => ("vs_polygon", "fs_polygon"),
            (PolygonPass::Fill, true) => ("vs_polygon_indexed", "fs_polygon_indexed"),
            (PolygonPass::Selection, false) => ("vs_polygon_selection", "fs_polygon_selection"),
            (PolygonPass::Selection, true) => (
                "vs_polygon_selection_indexed",
                "fs_polygon_selection_indexed",
            ),
            (PolygonPass::FishFill, _) => ("vs_fish", "fs_fish"),
            (PolygonPass::FishSelection, _) => ("vs_fish_selection", "fs_fish_selection"),
        }
    }

    /// The label of the plain or `indexed` pipeline.
    pub(crate) const fn variant_label(self, indexed: bool) -> &'static str {
        match (self, indexed) {
            (PolygonPass::Fill, true) => "figgy indexed polygon pipeline",
            (PolygonPass::Selection, true) => "figgy selected indexed polygon pipeline",
            _ => self.label(),
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            PolygonPass::Fill => "figgy polygon pipeline",
            PolygonPass::Selection => "figgy selected polygon pipeline",
            PolygonPass::FishFill => "figgy fish pipeline",
            PolygonPass::FishSelection => "figgy selected fish pipeline",
        }
    }
}

/// The polygon module, assembled for `set` (#299).
pub(crate) fn shader_module(
    device: &wgpu::Device,
    set: crate::shader_assembly::AssemblySet,
) -> wgpu::ShaderModule {
    crate::gpu_compile::shader_module(
        device,
        wgpu::ShaderModuleDescriptor {
            label: Some("figgy polygon shader"),
            source: wgpu::ShaderSource::Wgsl(POLYGON_SHADER_BY_SET.of(set).source().into()),
        },
    )
}

/// The fish module (#674), assembled for `set`.
#[cfg(feature = "hierarchy")]
pub(crate) fn fish_shader_module(
    device: &wgpu::Device,
    set: crate::shader_assembly::AssemblySet,
) -> wgpu::ShaderModule {
    crate::gpu_compile::shader_module(
        device,
        wgpu::ShaderModuleDescriptor {
            label: Some("figgy fish shader"),
            source: wgpu::ShaderSource::Wgsl(FISH_SHADER_BY_SET.of(set).source().into()),
        },
    )
}

/// Group 2 of the polygon entries: the pool, the params, the colour map's
/// params and its colours, visible to the draw and the pick.
pub fn create_polygon_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry = |binding: u32, ty: wgpu::BufferBindingType| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT | wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    let storage = wgpu::BufferBindingType::Storage { read_only: true };
    crate::gpu_compile::bind_group_layout(
        &device,
        &wgpu::BindGroupLayoutDescriptor {
            label: Some("figgy polygon bgl"),
            entries: &[
                entry(0, storage),
                entry(1, wgpu::BufferBindingType::Uniform),
                entry(2, wgpu::BufferBindingType::Uniform),
                entry(3, storage),
                entry(4, storage),
            ],
        },
    )
}

/// The index build's pipeline (`polygon_index_build`, one per level
/// dispatch). The handle is reference counted by wgpu, so a clone shares
/// it.
#[derive(Clone)]
pub struct PolygonIndexPipelines {
    pub build: wgpu::ComputePipeline,
}

/// Group 2 of the index build: the pool, the params and the index to write.
pub fn create_polygon_index_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    crate::gpu_compile::bind_group_layout(
        &device,
        &wgpu::BindGroupLayoutDescriptor {
            label: Some("figgy polygon index bgl"),
            entries: &[
                crate::gpu_compile::storage_entry(0, true),
                crate::gpu_compile::uniform_entry(1),
                crate::gpu_compile::storage_entry(5, false),
            ],
        },
    )
}

/// The index build's pipeline from the polygon module: the transform as
/// group 0, no group 1, the build's own layout as group 2.
pub(crate) fn create_polygon_index_pipelines(
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    shader: &wgpu::ShaderModule,
    transform_bgl: &wgpu::BindGroupLayout,
) -> PolygonIndexPipelines {
    let index_bgl = create_polygon_index_bind_group_layout(device);
    let layout = crate::gpu_compile::pipeline_layout(
        &device,
        &wgpu::PipelineLayoutDescriptor {
            label: Some("figgy polygon index layout"),
            bind_group_layouts: &[Some(transform_bgl), None, Some(&index_bgl)],
            immediate_size: 0,
        },
    );
    let build = crate::gpu_compile::compute_pipeline(
        &device,
        cache,
        &wgpu::ComputePipelineDescriptor {
            label: Some(POLYGON_INDEX_LABEL),
            layout: Some(&layout),
            module: shader,
            entry_point: Some("polygon_index_build"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        },
    );
    PolygonIndexPipelines { build }
}

/// The label of the index build's pipeline.
pub const POLYGON_INDEX_LABEL: &str = "figgy polygon index pipeline";

/// The workgroup grid covering `entries` invocations, two-dimensional when
/// one dimension's limit is too small; `None` when the grid cannot.
fn polygon_index_grid(entries: u32, max_per_dimension: u32) -> Option<(u32, u32)> {
    let groups = entries.div_ceil(POLYGON_INDEX_WORKGROUP).max(1);
    let x = groups.min(max_per_dimension.max(1));
    let y = groups.div_ceil(x);
    (y <= max_per_dimension).then_some((x, y))
}

/// Record the index build of a series over `vertices` into `pass`: the
/// chunks, then the blocks, then the spans, each over `transform_bg` and
/// `build_bg`. `false` when the dispatch grid cannot cover the chunks.
pub(crate) fn record_polygon_index(
    pass: &mut wgpu::ComputePass<'_>,
    pipelines: &PolygonIndexPipelines,
    transform_bg: &wgpu::BindGroup,
    build_bg: &wgpu::BindGroup,
    vertices: u32,
    max_workgroups_per_dimension: u32,
) -> bool {
    let runs = polygon_index_runs(vertices);
    if runs[0] == 0 {
        return true;
    }
    // The chunks' grid is the largest: when it fits, every level's does.
    if polygon_index_grid(runs[0], max_workgroups_per_dimension).is_none() {
        return false;
    }
    pass.set_pipeline(&pipelines.build);
    pass.set_bind_group(0, transform_bg, &[]);
    pass.set_bind_group(2, build_bg, &[]);
    // The dispatch's depth names the level: level `k` dispatches `k + 1`
    // layers and only the last one works (`polygon_index_build`).
    for (depth, entries) in (1..).zip(runs) {
        if let Some((x, y)) = polygon_index_grid(entries, max_workgroups_per_dimension) {
            pass.dispatch_workgroups(x, y, depth);
        }
    }
    true
}

/// One polygon or fish pipeline: the transform, the data selection uniform
/// for a selection pass (no group 1 for a fill) and the polygon
/// group, premultiplied blending into `target_format` at `sample_count`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn create_polygon_pipeline(
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    shader: &wgpu::ShaderModule,
    transform_bgl: &wgpu::BindGroupLayout,
    selection_bgl: &wgpu::BindGroupLayout,
    polygon_bgl: &wgpu::BindGroupLayout,
    target_format: wgpu::TextureFormat,
    sample_count: u32,
    pass: PolygonPass,
    indexed: bool,
) -> wgpu::RenderPipeline {
    let group1 = pass.is_selection().then_some(selection_bgl);
    let layout = super::RenderPipelineSpec::layout(
        device,
        "figgy polygon layout",
        &[Some(transform_bgl), group1, Some(polygon_bgl)],
    );
    super::RenderPipelineSpec {
        label: pass.variant_label(indexed),
        layout: &layout,
        shader,
        entries: pass.entries(indexed),
        buffers: &[],
        topology: wgpu::PrimitiveTopology::TriangleList,
        depth_stencil: None,
        multisample: super::multisample_state(sample_count),
        target: wgpu::ColorTargetState {
            format: target_format,
            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            write_mask: wgpu::ColorWrites::ALL,
        },
    }
    .create(device, cache)
}

/// The polygon groups of one series: the draw's and the pick's group 2
/// (`bind_group`) and the index build's (`build_bind_group`), which share
/// the params and the edge index; both are charged to `charge`.
pub(crate) struct PolygonBindGroups {
    pub bind_group: wgpu::BindGroup,
    pub build_bind_group: wgpu::BindGroup,
    pub charge: crate::gpu_memory::SharedCharge,
}

/// The polygon groups of one series: the pool, its params and its edge
/// index (charged), and the colour map's buffers, which the caller keeps
/// alive. The index is written by [`record_polygon_index`] over
/// `build_bind_group` before a draw or a pick reads it; unless `indexed`
/// (some polygon can hold a run), no walk reads it and it is one entry.
#[allow(clippy::too_many_arguments)]
pub(crate) fn create_polygon_bind_group(
    ledger: &std::sync::Arc<crate::gpu_memory::GpuLedger>,
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    index_layout: &wgpu::BindGroupLayout,
    pool_buffer: &wgpu::Buffer,
    params: &PolygonParamsGpu,
    color_map: &super::PointValueMapBuffers,
    indexed: bool,
) -> crate::Result<PolygonBindGroups> {
    let tally = crate::gpu_memory::ChargeTally::new();
    let index = crate::gpu_memory::charged_buffer(
        &tally,
        device,
        &wgpu::BufferDescriptor {
            label: Some("figgy polygon index"),
            size: if indexed {
                polygon_index_bytes(params.color[2])
            } else {
                polygon_index_bytes(0)
            },
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        },
    )?;
    let params_buf = crate::gpu_memory::charged_buffer_init(
        &tally,
        device,
        &wgpu::util::BufferInitDescriptor {
            label: Some("figgy polygon params"),
            contents: bytemuck::bytes_of(params),
            usage: wgpu::BufferUsages::UNIFORM,
        },
    )?;
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("figgy polygon bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: pool_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: params_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: color_map.params.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: color_map.stops.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: index.as_entire_binding(),
            },
        ],
    });
    let build_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("figgy polygon index bg"),
        layout: index_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: pool_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: params_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: index.as_entire_binding(),
            },
        ],
    });
    let charge = crate::gpu_memory::shared_charge(
        tally,
        ledger,
        crate::gpu_memory::GpuResourceKind::Uniform,
    );
    Ok(PolygonBindGroups {
        bind_group,
        build_bind_group,
        charge,
    })
}

/// One polygon series' draw: its pipeline, the panel transform, its group 2
/// and the polygons to instance.
pub struct ColumnPolygonLayer<'a> {
    pub pipeline: &'a wgpu::RenderPipeline,
    pub transform_bg: &'a wgpu::BindGroup,
    pub polygon_bg: wgpu::BindGroup,
    /// Keeps the params uniform's charge alive.
    pub charge: std::borrow::Cow<'a, crate::gpu_memory::SharedCharge>,
    /// The polygons to instance; 0 skips the draw.
    pub polygons: u32,
}

/// Draw `layer` into the current pass: one instance per polygon, in
/// polygon order, so a later polygon paints over an earlier one. The cost
/// is the sum over the drawn polygons of their box's pixels times the edges
/// each pixel walks (those of the runs that meet its rows, through the
/// edge index); nothing caps it (rule 10).
pub fn issue_polygon_layer(pass: &mut wgpu::RenderPass<'_>, layer: &ColumnPolygonLayer<'_>) {
    if layer.polygons == 0 {
        return;
    }
    pass.set_pipeline(layer.pipeline);
    pass.set_bind_group(0, layer.transform_bg, &[]);
    pass.set_bind_group(2, &layer.polygon_bg, &[]);
    pass.draw(0..POLYGON_VERTICES, 0..layer.polygons);
}

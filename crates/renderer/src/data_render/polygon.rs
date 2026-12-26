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
//! the colour map's uniform and colours (`value_map.rs`).
//!
//! Group 2 of every polygon entry: the pool as storage (0), the params (1),
//! the colour map's params (2) and colours (3). The fill binds no group 1;
//! the selection binds the data selection uniform as group 1, and the pick
//! its query (`gpu_data_pick.rs`).
//!
//! A fish series (#674) draws over the same group 2 from a module of its
//! own (`fish.wgsl`, §5.36), [`PolygonPass::FishFill`] and
//! [`PolygonPass::FishSelection`], so a chart that draws polygons compiles
//! none of the fish code.

/// The assembled polygon module.
pub(crate) const POLYGON_SHADER_BY_SET: crate::shader_assembly::AssembledBySet = crate::shader_assembly::assembled_by_set!(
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
);
/// The full assembly of [`POLYGON_SHADER_BY_SET`]: the module a chart with
/// an axis break, a probability axis or polar coordinates compiles.
#[cfg(any(test, feature = "test-internals"))]
pub(crate) const POLYGON_SHADER: crate::shader_assembly::Assembled = POLYGON_SHADER_BY_SET.full;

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

// `TargetPipelines::polygon` has `SLOTS` slots indexed by `pass as usize`:
// the last discriminant is the last slot.
const _: () = assert!(PolygonPass::FishSelection as usize + 1 == PolygonPass::SLOTS);

impl PolygonPass {
    /// The pipeline slots, one per pass whether or not the build draws it.
    pub const SLOTS: usize = 4;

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

    fn entries(self) -> (&'static str, &'static str) {
        match self {
            PolygonPass::Fill => ("vs_polygon", "fs_polygon"),
            PolygonPass::Selection => ("vs_polygon_selection", "fs_polygon_selection"),
            PolygonPass::FishFill => ("vs_fish", "fs_fish"),
            PolygonPass::FishSelection => ("vs_fish_selection", "fs_fish_selection"),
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
    set: crate::shader_assembly::ShaderSet,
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
    set: crate::shader_assembly::ShaderSet,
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
            ],
        },
    )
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
) -> wgpu::RenderPipeline {
    let group1 = pass.is_selection().then_some(selection_bgl);
    let layout = super::RenderPipelineSpec::layout(
        device,
        "figgy polygon layout",
        &[Some(transform_bgl), group1, Some(polygon_bgl)],
    );
    super::RenderPipelineSpec {
        label: pass.label(),
        layout: &layout,
        shader,
        entries: pass.entries(),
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

/// The polygon group of one series: the pool, its params (charged) and the
/// colour map's buffers, which the caller keeps alive.
pub(crate) fn create_polygon_bind_group(
    ledger: &std::sync::Arc<crate::gpu_memory::GpuLedger>,
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    pool_buffer: &wgpu::Buffer,
    params: &PolygonParamsGpu,
    color_map: &super::PointValueMapBuffers,
) -> crate::Result<(wgpu::BindGroup, crate::gpu_memory::SharedCharge)> {
    let tally = crate::gpu_memory::ChargeTally::new();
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
        ],
    });
    let charge = crate::gpu_memory::shared_charge(
        tally,
        ledger,
        crate::gpu_memory::GpuResourceKind::Uniform,
    );
    Ok((bind_group, charge))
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
/// is the sum over the drawn polygons of their box's pixels times their
/// edges; nothing caps it (rule 10).
pub fn issue_polygon_layer(pass: &mut wgpu::RenderPass<'_>, layer: &ColumnPolygonLayer<'_>) {
    if layer.polygons == 0 {
        return;
    }
    pass.set_pipeline(layer.pipeline);
    pass.set_bind_group(0, layer.transform_bg, &[]);
    pass.set_bind_group(2, &layer.polygon_bg, &[]);
    pass.draw(0..POLYGON_VERTICES, 0..layer.polygons);
}

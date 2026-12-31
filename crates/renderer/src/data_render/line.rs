//! Line and area series: pipelines, vertex counts and the line layers.

use super::*;

/// The assembled line module.
pub(crate) const LINE_SHADER_BY_SET: crate::shader_assembly::AssembledBySet = crate::shader_assembly::assembled_by_set!(
    "data_render/common/transform.wgsl",
    "data_render/common/style.wgsl",
    set,
    "data_render/common/projection.wgsl",
    "data_render/common/sample_validity.wgsl",
    "data_render/common/project_3d.wgsl",
    "data_render/common/view_depth.wgsl",
    "data_render/common/depth_cue.wgsl",
    "data_render/common/ramp.wgsl",
    "data_render/common/sketch_noise.wgsl",
    "data_render/common/arc_pair.wgsl",
    "data_render/common/dash_pattern.wgsl",
    "data_render/common/line_stroke.wgsl",
    "data_render/common/line_step.wgsl",
    "data_render/common/area_piece.wgsl",
    "data_render/common/column_lanes.wgsl",
    "data_render/common/arc_walk.wgsl",
    "data_render/common/data_pick.wgsl",
    "data_render/common/fill_pattern.wgsl",
    "data_render/common/solid_clip.wgsl",
    "data_render/line_columnar.wgsl",
    "data_render/line_entry.wgsl",
    "data_render/parallel_columnar.wgsl",
);
/// The genomic line module (#645): the line module's functions without
/// its draw entries (`line_entry.wgsl`) and the parallel coordinates it
/// also holds, and the genomic stroke and fill entries
/// (`line_genomic_entry.wgsl`) over the start table (`common/genomic.wgsl`).
/// Its own module, so a renderer that draws no genomic line never compiles
/// it.
#[cfg(feature = "genomic")]
pub(crate) const LINE_GENOMIC_SHADER_BY_SET: crate::shader_assembly::AssembledBySet = crate::shader_assembly::assembled_by_set!(
    "data_render/common/transform.wgsl",
    "data_render/common/style.wgsl",
    set,
    "data_render/common/projection.wgsl",
    "data_render/common/sample_validity.wgsl",
    "data_render/common/project_3d.wgsl",
    "data_render/common/view_depth.wgsl",
    "data_render/common/depth_cue.wgsl",
    "data_render/common/ramp.wgsl",
    "data_render/common/sketch_noise.wgsl",
    "data_render/common/arc_pair.wgsl",
    "data_render/common/dash_pattern.wgsl",
    "data_render/common/line_stroke.wgsl",
    "data_render/common/line_step.wgsl",
    "data_render/common/area_piece.wgsl",
    "data_render/common/column_lanes.wgsl",
    "data_render/common/arc_walk.wgsl",
    "data_render/common/data_pick.wgsl",
    "data_render/common/fill_pattern.wgsl",
    "data_render/common/solid_clip.wgsl",
    "data_render/line_columnar.wgsl",
    "data_render/common/genomic.wgsl",
    "data_render/common/genomic_draw_binding.wgsl",
    "data_render/line_genomic_entry.wgsl",
);
/// The vector export's line module (#752): the line module's functions
/// without its draw entries (`line_entry.wgsl`) and the parallel
/// coordinates it also holds, and the emit entries (`line_emit.wgsl`), so
/// the export places each stroke and fill piece with the draw's own
/// functions.
pub(crate) const LINE_EMIT_SHADER_BY_SET: crate::shader_assembly::AssembledBySet = crate::shader_assembly::assembled_by_set!(
    "data_render/common/transform.wgsl",
    "data_render/common/style.wgsl",
    set,
    "data_render/common/projection.wgsl",
    "data_render/common/sample_validity.wgsl",
    "data_render/common/project_3d.wgsl",
    "data_render/common/view_depth.wgsl",
    "data_render/common/depth_cue.wgsl",
    "data_render/common/ramp.wgsl",
    "data_render/common/sketch_noise.wgsl",
    "data_render/common/arc_pair.wgsl",
    "data_render/common/dash_pattern.wgsl",
    "data_render/common/line_stroke.wgsl",
    "data_render/common/line_step.wgsl",
    "data_render/common/area_piece.wgsl",
    "data_render/common/column_lanes.wgsl",
    "data_render/common/arc_walk.wgsl",
    "data_render/common/data_pick.wgsl",
    "data_render/common/fill_pattern.wgsl",
    "data_render/common/solid_clip.wgsl",
    "data_render/line_columnar.wgsl",
    "data_render/common/vector_emit.wgsl",
    "data_render/line_emit.wgsl",
);
/// The full assembly of [`LINE_SHADER_BY_SET`]: the module a chart with an axis
/// break, a probability axis or polar coordinates compiles.
#[cfg(any(test, feature = "test-internals"))]
pub(crate) const LINE_SHADER: crate::shader_assembly::Assembled = LINE_SHADER_BY_SET.mercator;

/// Strip vertices per instance (one straight segment) for the precise
/// `vs_main` line entry and the `vs_area` fill entry: one quad.
pub const LINE_PRECISE_VERTICES_PER_INSTANCE: u32 = 4;

/// Strip vertex count per instance for the sketch line pipeline:
/// `2 * (S + 1)` with the subdivision constant `S = 8` — must match
/// `SKETCH_SUBDIV` in `line_columnar.wgsl`.
pub const LINE_SKETCH_VERTICES_PER_INSTANCE: u32 = 18;

/// The area-fill pipeline: `vs_area` / `fs_area` of the line shader, one
/// trapezoid per segment (per step piece) between the line and its baseline
/// or a second y column. Slots 0-3 are the line's; slots 4/5 carry the second
/// y column as `(hi, lo)` pairs with the same one-value shift (the y column
/// itself as inert filler for a baseline fill).
pub(crate) fn create_line_area_pipeline_with_sample_count(
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    shader: &wgpu::ShaderModule,
    transform_bgl: &wgpu::BindGroupLayout,
    style_bgl: &wgpu::BindGroupLayout,
    target_format: wgpu::TextureFormat,
    sample_count: u32,
    lanes: SlotLanes,
) -> wgpu::RenderPipeline {
    create_area_pipeline(
        device,
        cache,
        shader,
        [transform_bgl, style_bgl],
        AREA_SLOTS,
        target_format,
        sample_count,
        ("vs_area", "fs_area", "figgy line area pipeline"),
        lanes,
        &[],
    )
}

/// Vertex slots of the area fill: x, y and the base at A and B.
const AREA_SLOTS: usize = 6;

/// The area fill's slots, each a column at `(hi, lo)` pairs: the fill's
/// six, then a genomic fill's segment column at A and B (#645).
const AREA_ATTRIBUTES: [[wgpu::VertexAttribute; 1]; LINE_MAPPED_SLOTS] = {
    let mut attrs = [[wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x2,
        offset: 0,
        shader_location: 0,
    }]; LINE_MAPPED_SLOTS];
    let mut i = 0;
    while i < LINE_MAPPED_SLOTS {
        attrs[i][0].shader_location = i as u32;
        i += 1;
    }
    attrs
};
const AREA_SINGLE_ATTRIBUTES: [[wgpu::VertexAttribute; 1]; LINE_MAPPED_SLOTS] =
    single_lane_attributes(AREA_ATTRIBUTES);

/// An area pipeline over the first `slots` of [`AREA_ATTRIBUTES`] and
/// `[transform, style]`, with `(vertex entry, fragment entry, label)`.
#[allow(clippy::too_many_arguments)]
fn create_area_pipeline(
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    shader: &wgpu::ShaderModule,
    [transform_bgl, style_bgl]: [&wgpu::BindGroupLayout; 2],
    slots: usize,
    target_format: wgpu::TextureFormat,
    sample_count: u32,
    (vs_entry, fs_entry, label): (&str, &str, &str),
    lanes: SlotLanes,
    constants: &[(&str, f64)],
) -> wgpu::RenderPipeline {
    let layout = RenderPipelineSpec::layout(
        device,
        "figgy line area layout",
        &[Some(transform_bgl), Some(style_bgl)],
    );
    let buffers: [Option<wgpu::VertexBufferLayout<'_>>; LINE_MAPPED_SLOTS] =
        std::array::from_fn(|slot| {
            Some(wgpu::VertexBufferLayout {
                array_stride: lanes.stride(slot),
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: if lanes.single(slot) {
                    &AREA_SINGLE_ATTRIBUTES[slot]
                } else {
                    &AREA_ATTRIBUTES[slot]
                },
            })
        });
    RenderPipelineSpec {
        label,
        layout: &layout,
        shader,
        entries: (vs_entry, fs_entry),
        buffers: &buffers[..slots],
        topology: wgpu::PrimitiveTopology::TriangleStrip,
        depth_stencil: None,
        multisample: multisample_state(sample_count),
        target: blended_target(
            target_format,
            wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
        ),
    }
    .create_with(device, cache, constants)
}

/// The genomic area fill (#645): `vs_area_genomic_x` or `_y` over the
/// fill's slots and the segment column at 6 and 7, with group 0 the
/// genomic transform.
#[cfg(feature = "genomic")]
#[allow(clippy::too_many_arguments)]
pub(crate) fn create_line_area_genomic_pipeline(
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    shader: &wgpu::ShaderModule,
    layouts: [&wgpu::BindGroupLayout; 2],
    target_format: wgpu::TextureFormat,
    sample_count: u32,
    entries: (&str, &str, &str),
    lanes: SlotLanes,
    constants: &[(&str, f64)],
) -> wgpu::RenderPipeline {
    create_area_pipeline(
        device,
        cache,
        shader,
        layouts,
        LINE_MAPPED_SLOTS,
        target_format,
        sample_count,
        entries,
        lanes,
        constants,
    )
}

/// Vertex slots of the line entries: x_a, y_a, x_b, y_b and the arc prefix
/// at A and B.
pub(crate) const LINE_SLOTS: usize = 6;
/// Vertex slots of the colour-mapped stroke: the line's and the colour
/// value at A and B; the ternary stroke's are the same with the third
/// component at A and B.
pub(crate) const LINE_MAPPED_SLOTS: usize = 8;
// `create_line_pipeline` takes the first `slots` of its `LINE_MAPPED_SLOTS`
// vertex buffers, and the line entries pass `LINE_SLOTS` (#152).
const _: () = assert!(LINE_SLOTS <= LINE_MAPPED_SLOTS);

/// The attribute of each per-instance vertex slot the line entries read, in
/// slot order: the X / Y columns bound twice (the second pair starts one
/// logical value later, so instance i sees points [i] and [i+1] together),
/// the arc prefix bound twice with the same one-value shift (arc pairs,
/// `(low, high)` words of a fixed-point arc, SHADER_COMMON.md §5.6), and for
/// the colour-mapped stroke the value column bound twice like X / Y. Every
/// slot is 8 bytes per value.
const LINE_SLOT_ATTRIBUTES: [[wgpu::VertexAttribute; 1]; LINE_MAPPED_SLOTS] = {
    let mut attrs = [[wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x2,
        offset: 0,
        shader_location: 0,
    }]; LINE_MAPPED_SLOTS];
    let mut i = 0;
    while i < LINE_MAPPED_SLOTS {
        attrs[i][0].shader_location = i as u32;
        if i == 4 || i == 5 {
            attrs[i][0].format = wgpu::VertexFormat::Uint32x2;
        }
        i += 1;
    }
    attrs
};

/// [`LINE_SLOT_ATTRIBUTES`] as single lanes (#630).
const LINE_SLOT_SINGLE_ATTRIBUTES: [[wgpu::VertexAttribute; 1]; LINE_MAPPED_SLOTS] =
    single_lane_attributes(LINE_SLOT_ATTRIBUTES);

/// The arc prefix slots of the line entries, at A and B.
pub(crate) const LINE_ARC_SLOTS: (usize, usize) = (4, 5);

/// A line pipeline over the first `slots` vertex slots of
/// [`LINE_SLOT_ATTRIBUTES`] and the bind group `layouts`, with `(vertex
/// entry, fragment entry, label)`.
///
/// The precise stroke is `vs_main` / `fs_main` over [`LINE_SLOTS`]. Styled
/// variants share its slots and differ in entry points, blend state
/// (constellation is additive), topology (star quads are a TriangleList) and
/// an optional third group (style textures). The colour-mapped stroke of a
/// streamline series (`vs_main_mapped` / `fs_main_mapped`) adds the value
/// column at slots 6/7 ([`LINE_MAPPED_SLOTS`], the WebGPU default limit) and
/// the point value map (SHADER_COMMON.md §5.2) as group 3; it reads no
/// group 2, which holds the value map's layout too, bound to the neutral
/// value map. A ternary stroke (`vs_ternary`) reads the third component at
/// slots 6/7; a 3D stroke (`vs_3d`, `vs_3d_pick`, #132) the height there and
/// the camera group as group 3, with `three_d` its pass. The rows of a
/// parallel coordinates series (`vs_parallel`, `vs_parallel_selected` /
/// `fs_parallel`, #141) read no slots and their data as group 3.
#[allow(clippy::too_many_arguments)]
pub(crate) fn create_line_pipeline(
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    shader: &wgpu::ShaderModule,
    layouts: &[Option<&wgpu::BindGroupLayout>],
    slots: usize,
    target_format: wgpu::TextureFormat,
    sample_count: u32,
    entries: (&str, &str, &str),
    blend: wgpu::BlendState,
    topology: wgpu::PrimitiveTopology,
    three_d: Option<super::View3dPass>,
    lanes: SlotLanes,
) -> wgpu::RenderPipeline {
    create_line_pipeline_with(
        device,
        cache,
        shader,
        layouts,
        slots,
        target_format,
        sample_count,
        entries,
        blend,
        topology,
        three_d,
        lanes,
        &[],
    )
}

/// [`create_line_pipeline`] with the module's override `constants` (a
/// compressed genomic axis' stroke, #670).
#[allow(clippy::too_many_arguments)]
pub(crate) fn create_line_pipeline_with(
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    shader: &wgpu::ShaderModule,
    layouts: &[Option<&wgpu::BindGroupLayout>],
    slots: usize,
    target_format: wgpu::TextureFormat,
    sample_count: u32,
    (vs_entry, fs_entry, label): (&str, &str, &str),
    blend: wgpu::BlendState,
    topology: wgpu::PrimitiveTopology,
    three_d: Option<super::View3dPass>,
    lanes: SlotLanes,
    constants: &[(&str, f64)],
) -> wgpu::RenderPipeline {
    let layout = RenderPipelineSpec::layout(device, "figgy line columnar layout", layouts);
    const _: () = assert!(
        crate::data_render::line_arc::ARC_PAIR_BYTES == crate::data::COLUMN_VALUE_BYTES as u64
    );
    let buffers: [Option<wgpu::VertexBufferLayout<'_>>; LINE_MAPPED_SLOTS] =
        std::array::from_fn(|slot| {
            let arc = slot == LINE_ARC_SLOTS.0 || slot == LINE_ARC_SLOTS.1;
            Some(wgpu::VertexBufferLayout {
                // A column slot is 8 bytes per value as `(hi, lo)` pairs, 4
                // as a single lane (#630). The arc prefix's 4/5 are arc
                // pairs; their bits set mean the solid line's filler, read
                // at stride 0 so that one value of any column fills them.
                array_stride: match (arc, lanes.single(slot)) {
                    (true, true) => 0,
                    (true, false) => crate::data_render::line_arc::ARC_PAIR_BYTES,
                    (false, _) => lanes.stride(slot),
                },
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: if !arc && lanes.single(slot) {
                    &LINE_SLOT_SINGLE_ATTRIBUTES[slot]
                } else {
                    &LINE_SLOT_ATTRIBUTES[slot]
                },
            })
        });
    RenderPipelineSpec {
        label,
        layout: &layout,
        shader,
        entries: (vs_entry, fs_entry),
        buffers: &buffers[..slots],
        // Strip per instance for the line entries (4 vertices for
        // `vs_main`, 2·(S+1) for `vs_sketch`/`vs_ribbon`), TriangleList for
        // `vs_stars` quads — the caller picks.
        topology,
        depth_stencil: three_d.and_then(super::View3dPass::depth_stencil),
        multisample: three_d.map_or_else(
            || multisample_state(sample_count),
            |pass| pass.multisample(sample_count),
        ),
        target: match three_d {
            Some(pass) => pass.color_target(target_format),
            None => blended_target(target_format, blend),
        },
    }
    .create_with(device, cache, constants)
}

/// The coverage target a dense or translucent line writes its stroke's
/// coverage into (#1028): one channel per line, four lines per coverage
/// pass, blended with `max`. A float format,
/// so the composite multiplies the colour by the coverage `fs_main` would
/// have, not by an 8-bit rounding of it.
pub(crate) const LINE_COVERAGE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// The coverage pass's blend (#1028): a sample keeps the largest coverage
/// any piece gives it, the coverage of the union of the pieces.
pub(crate) const LINE_COVERAGE_BLEND: wgpu::BlendState = {
    let max = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Max,
    };
    wgpu::BlendState {
        color: max,
        alpha: max,
    }
};

/// The group 2 the coverage composite reads (#1028): the coverage target,
/// at binding 8 when multisampled (`line_coverage_ms`), 9 otherwise
/// (`line_coverage_one`).
pub(crate) fn create_line_coverage_bind_group_layout(
    device: &wgpu::Device,
    multisampled: bool,
) -> wgpu::BindGroupLayout {
    crate::gpu_compile::bind_group_layout(
        device,
        &wgpu::BindGroupLayoutDescriptor {
            label: Some("figgy line coverage layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: if multisampled { 8 } else { 9 },
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled,
                },
                count: None,
            }],
        },
    )
}

/// The bind group of [`create_line_coverage_bind_group_layout`] over the
/// coverage target `view`.
pub(crate) fn create_line_coverage_bind_group(
    device: &wgpu::Device,
    view: &wgpu::TextureView,
    multisampled: bool,
) -> wgpu::BindGroup {
    let layout = create_line_coverage_bind_group_layout(device, multisampled);
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("figgy line coverage"),
        layout: &layout,
        entries: &[wgpu::BindGroupEntry {
            binding: if multisampled { 8 } else { 9 },
            resource: wgpu::BindingResource::TextureView(view),
        }],
    })
}

/// The coverage composite (#1028): one triangle over the viewport that
/// blends the series' colour (group 1) by the coverage target (group 2)
/// over the panel, per sample of a multisampled target. Group 0 is the
/// line layout's transform, which the entries do not read.
pub(crate) fn create_line_coverage_composite_pipeline(
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    shader: &wgpu::ShaderModule,
    [transform_bgl, style_bgl]: [&wgpu::BindGroupLayout; 2],
    target_format: wgpu::TextureFormat,
    sample_count: u32,
    label: &str,
) -> wgpu::RenderPipeline {
    let multisampled = sample_count > 1;
    let coverage_bgl = create_line_coverage_bind_group_layout(device, multisampled);
    let layout = RenderPipelineSpec::layout(
        device,
        "figgy line coverage composite layout",
        &[Some(transform_bgl), Some(style_bgl), Some(&coverage_bgl)],
    );
    RenderPipelineSpec {
        label,
        layout: &layout,
        shader,
        entries: (
            "vs_coverage_composite",
            if multisampled {
                "fs_coverage_composite_ms"
            } else {
                "fs_coverage_composite_one"
            },
        ),
        buffers: &[],
        topology: wgpu::PrimitiveTopology::TriangleList,
        depth_stencil: None,
        multisample: multisample_state(sample_count),
        target: blended_target(
            target_format,
            wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
        ),
    }
    .create_with(device, cache, &[])
}

/// Bundle of handles for drawing one columnar line series. `pool_buffer` is
/// passed in separately so it can be shared across series.
pub struct ColumnLineLayer<'a> {
    pub pipeline: &'a wgpu::RenderPipeline,
    pub transform_bg: &'a wgpu::BindGroup,
    pub style_bg: &'a wgpu::BindGroup,
    pub pool_buffer: &'a wgpu::Buffer,
    pub x: ColumnHandle,
    pub y: ColumnHandle,
    /// Cumulative arc-length prefix (px) for dash phase — `(buffer, length
    /// in bytes)`. `None` for solid lines: the X column is bound as inert
    /// filler instead. `Arc` because the buffer lives in the renderer's
    /// per-series cache while the layer is a per-frame view.
    pub arc: Option<(wgpu::Buffer, u64)>,
    /// Strip vertices per instance — must match `pipeline`'s vertex entry:
    /// 4 for the precise `vs_main`, [`LINE_SKETCH_VERTICES_PER_INSTANCE`]
    /// for the sketch `vs_sketch`, [`MILKYWAY_RIBBON_VERTICES`] for
    /// the milkyway ribbon — each per step piece, joined per
    /// `line_step::strip_vertex_count`.
    pub verts_per_instance: u32,
    /// Style textures (group 2) when `pipeline`'s layout includes them —
    /// the milkyway/constellation PSF/LUT bind group. `None` for precise/sketch.
    pub texture_bg: Option<&'a wgpu::BindGroup>,
    /// Whether the line is a closed polygon (a radar series): one more
    /// segment, from the last point back to the first, drawn with the same
    /// pipeline (`draw_line_layer`).
    pub closed: bool,
    /// A colour-mapped stroke (a streamline series with a colour column):
    /// `pipeline` is the mapped line pipeline, the value column is bound as
    /// slots 6/7 and the [`LineValueMap`] groups as 2 and 3. `None` for every
    /// other line.
    pub value_map: Option<LineValueMap<'a>>,
    /// A ternary series' third component, or a 3D series' height (#132):
    /// `pipeline` is the ternary (`vs_ternary`) or 3D (`vs_3d`) line
    /// pipeline, the column bound as slots 6/7 like the X / Y columns.
    /// `None` for every other line.
    pub third: Option<ColumnHandle>,
    /// A 3D series' camera group, bound as group 3 (#132): `pipeline` is the
    /// 3D line pipeline, drawn into the panel composite with the depth test
    /// by `issue_series_surfaces`. `None` for every other line.
    pub view3d: Option<super::surface_mesh::View3dBinding>,
    /// A series on a genomic axis (#645): `third` is its segment column,
    /// `pipeline` a genomic stroke and `transform_bg` the panel's genomic
    /// group 0. `false` for every other line.
    pub genomic: bool,
    /// A monotonic line's stroke (#999): `pipeline` is the monotonic
    /// stroke, drawn one instance per envelope slot with the envelope read
    /// from the pool. `None` for every other line.
    pub monotonic: Option<MonotonicStroke>,
    /// A dense or translucent line drawn as one shape (#1028): a panel
    /// composite draws its pieces into the coverage target with `max`, then
    /// blends its colour by that coverage once. `None` draws the pieces
    /// with `pipeline`, each blended on its own, as every line did before;
    /// a draw that has no coverage target (a direct paint) does so too.
    pub coverage: Option<LineCoverage<'a>>,
}

/// The pipelines a line drawn as one shape takes (#1028): its pieces into
/// one channel of the coverage target (`fs_coverage_r` .. `_a`, the lane
/// variant of its stroke's vertex entry), by channel, and the composite of
/// its colour by that channel's coverage. The first channel's stroke is
/// always there; the others only once a chart has had as many shape lines
/// in a panel (`TargetPipelines::want_line_coverage`), and a panel groups
/// as many lines per coverage pass as its lines all have strokes for.
#[derive(Clone, Copy)]
pub struct LineCoverage<'a> {
    pub strokes: [Option<&'a wgpu::RenderPipeline>; LINE_COVERAGE_CHANNELS],
    pub composite: &'a wgpu::RenderPipeline,
    /// Whether the strokes are the ternary ones.
    pub ternary: bool,
}

impl LineCoverage<'_> {
    /// The channels this line has a coverage stroke for, from the first.
    pub(crate) fn channels(&self) -> usize {
        self.strokes.iter().take_while(|s| s.is_some()).count()
    }
}

/// The channels of the coverage target (#1028): the shape lines one
/// coverage pass gathers, one each.
pub(crate) const LINE_COVERAGE_CHANNELS: usize = 4;

/// What a monotonic line's column stroke binds (#999): its group 1 (the
/// line's style, the pool and the envelope's parameters, the highlight
/// layout), the unit quad, and the envelope's slots, one instance each.
/// The group holds handles only, so a frame and an export may keep a copy
/// of the layer. Made by the prepare that builds the layer.
#[derive(Clone, Debug)]
pub struct MonotonicStroke {
    pub bind_group: wgpu::BindGroup,
    pub quad_vb: wgpu::Buffer,
    pub slots: u32,
}

/// The lanes of a stroke's slots (#630); see [`ColumnLineLayer::lanes`].
pub(crate) fn line_lanes(
    x: &ColumnHandle,
    y: &ColumnHandle,
    arc: bool,
    third: Option<&ColumnHandle>,
) -> super::SlotLanes {
    let mut lanes = super::SlotLanes::PAIRS
        .with_column(0, x)
        .with_column(2, x)
        .with_column(1, y)
        .with_column(3, y);
    if !arc {
        lanes = lanes.with_column(4, x).with_column(5, x);
    }
    if let Some(column) = third {
        lanes = lanes.with_column(6, column).with_column(7, column);
    }
    lanes
}

impl ColumnLineLayer<'_> {
    /// The lanes of each vertex slot `draw_line_layer` binds (#630): x at
    /// 0 and 2, y at 1 and 3, the inert filler at 4 and 5 (the x column,
    /// read at stride 0 when single, for a solid line; the arc pairs
    /// otherwise), the third or value column at 6 and 7.
    pub(crate) fn lanes(&self) -> super::SlotLanes {
        line_lanes(
            &self.x,
            &self.y,
            self.arc.is_some(),
            self.value_map.map(|map| map.column).or(self.third).as_ref(),
        )
    }
}

/// The colour value of a colour-mapped stroke (`vs_main_mapped`): the value
/// column, index-aligned with x and y, and the bind groups of the mapped
/// line pipeline's groups 2 (the renderer's neutral value map, which the
/// shader does not read) and 3 (the series' point value map).
#[derive(Clone, Copy)]
pub struct LineValueMap<'a> {
    pub column: ColumnHandle,
    pub neutral_bg: &'a wgpu::BindGroup,
    pub value_map_bg: &'a wgpu::BindGroup,
}

/// The area fill of one columnar line series: under the line to a baseline,
/// or between the line and a second series' y column (`base`), index-aligned
/// over the same x column. Drawn by `issue_series_fill` before every series
/// body, so no fill can cover another series' line.
pub struct ColumnAreaLayer<'a> {
    pub pipeline: &'a wgpu::RenderPipeline,
    pub transform_bg: &'a wgpu::BindGroup,
    pub style_bg: &'a wgpu::BindGroup,
    pub pool_buffer: &'a wgpu::Buffer,
    pub x: ColumnHandle,
    pub y: ColumnHandle,
    /// Second y column for a fill between two lines; the y column itself for
    /// a baseline fill, bound as inert filler.
    pub base: ColumnHandle,
    /// Strip vertices per instance: [`LINE_PRECISE_VERTICES_PER_INSTANCE`] per
    /// step piece through `line_step::strip_vertex_count`.
    pub verts_per_instance: u32,
    /// Whether the fill closes its polygon (a radar series on a full
    /// circle): one more trapezoid under the segment from the last point
    /// back to the first.
    pub closed: bool,
    /// A fill on a genomic axis (#645): its segment column, bound at
    /// slots 6 and 7; `pipeline` is a genomic fill and `transform_bg` the
    /// panel's genomic group 0. `None` for every other fill.
    pub segment: Option<ColumnHandle>,
}

impl ColumnAreaLayer<'_> {
    /// The lanes of each vertex slot the fill binds (#630): x at 0 and 2,
    /// y at 1 and 3, the base at 4 and 5, a genomic fill's segment column
    /// at 6 and 7.
    pub(crate) fn lanes(&self) -> super::SlotLanes {
        let lanes = super::SlotLanes::PAIRS
            .with_column(0, &self.x)
            .with_column(2, &self.x)
            .with_column(1, &self.y)
            .with_column(3, &self.y)
            .with_column(4, &self.base)
            .with_column(5, &self.base);
        match &self.segment {
            Some(segment) => lanes.with_column(6, segment).with_column(7, segment),
            None => lanes,
        }
    }
}

/// Issue one line-slot draw (the shared 6-slot binding scheme). Used for the
/// main line layer and the constellation star pass.
pub(crate) fn draw_line_layer(pass: &mut wgpu::RenderPass<'_>, l: &ColumnLineLayer<'_>) {
    draw_line_layer_range(pass, l, 0..line_segment_count(l));
}

/// The points a line layer draws: a colour column is index-aligned with the
/// coordinates and bounds the segments too.
fn line_point_count(l: &ColumnLineLayer<'_>) -> u32 {
    l.value_map
        .map_or(usize::MAX, |map| map.column.len_values)
        .min(l.third.map_or(usize::MAX, |c| c.len_values))
        .min(l.x.len_values)
        .min(l.y.len_values) as u32
}

/// The segment instances a line layer draws (#978): one fewer than its
/// points, none below two points. A closed line's closing segment goes
/// with the last one.
pub(crate) fn line_segment_count(l: &ColumnLineLayer<'_>) -> u32 {
    if let Some(stroke) = &l.monotonic {
        // A monotonic stroke's instances are its envelope slots.
        return stroke.slots;
    }
    line_point_count(l).saturating_sub(1)
}

/// [`draw_line_layer`] for the segment instances `segments` only (#978): a
/// split pass draws a stroke's segments in order across several passes.
/// The closing segment of a closed line is drawn with the last segment.
pub(crate) fn draw_line_layer_range(
    pass: &mut wgpu::RenderPass<'_>,
    l: &ColumnLineLayer<'_>,
    segments: std::ops::Range<u32>,
) {
    if let Some(stroke) = &l.monotonic {
        // One quad per envelope slot (`monotonic_stroke_entry.wgsl`): the
        // envelope comes from the pool through group 1.
        let slots = segments.start..segments.end.min(stroke.slots);
        if slots.start >= slots.end {
            return;
        }
        pass.set_pipeline(l.pipeline);
        pass.set_bind_group(0, l.transform_bg, &[]);
        pass.set_bind_group(1, &stroke.bind_group, &[]);
        pass.set_vertex_buffer(0, stroke.quad_vb.slice(..));
        pass.draw(0..4, slots);
        return;
    }
    draw_line_pieces(pass, l, l.pipeline, segments);
}

/// The coverage pass of a line drawn as one shape (#1028): its segment
/// instances `segments` through the coverage stroke of `channel`, into that
/// channel of the coverage target, which keeps each sample's largest
/// coverage.
pub(crate) fn draw_line_coverage_range(
    pass: &mut wgpu::RenderPass<'_>,
    l: &ColumnLineLayer<'_>,
    coverage: &LineCoverage<'_>,
    channel: usize,
    segments: std::ops::Range<u32>,
) {
    // The panel groups only as many lines as every line has strokes for,
    // so the channel's stroke is there.
    if let Some(stroke) = coverage.strokes[channel % LINE_COVERAGE_CHANNELS] {
        draw_line_pieces(pass, l, stroke, segments);
    }
}

/// The composite of a line drawn as one shape (#1028): the series' colour
/// blended by the coverage its coverage pass wrote into `channel`
/// (`coverage_bg`, the target as group 2, the channel as the draw's
/// instance), over the viewport within the pass's scissor.
pub(crate) fn draw_line_coverage_composite(
    pass: &mut wgpu::RenderPass<'_>,
    l: &ColumnLineLayer<'_>,
    coverage: &LineCoverage<'_>,
    coverage_bg: &wgpu::BindGroup,
    channel: u32,
) {
    pass.set_pipeline(coverage.composite);
    pass.set_bind_group(0, l.transform_bg, &[]);
    pass.set_bind_group(1, l.style_bg, &[]);
    pass.set_bind_group(2, coverage_bg, &[]);
    pass.draw(0..3, channel..channel + 1);
}

/// A line layer's segment instances `segments`, each a strip of its
/// pieces, through `pipeline`: its own stroke or its coverage stroke.
fn draw_line_pieces(
    pass: &mut wgpu::RenderPass<'_>,
    l: &ColumnLineLayer<'_>,
    pipeline: &wgpu::RenderPipeline,
    segments: std::ops::Range<u32>,
) {
    let count = line_point_count(l);
    if count < 2 || segments.start >= segments.end {
        return;
    }
    let segments = segments.start..segments.end.min(count - 1);
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, l.transform_bg, &[]);
    pass.set_bind_group(1, l.style_bg, &[]);
    if let Some(tex) = l.texture_bg {
        pass.set_bind_group(2, tex, &[]);
    }
    if let Some(map) = l.value_map {
        pass.set_bind_group(2, map.neutral_bg, &[]);
        pass.set_bind_group(3, map.value_map_bg, &[]);
        let value = map.column.byte_range();
        let value_next = (value.start + map.column.value_bytes())..value.end;
        pass.set_vertex_buffer(6, l.pool_buffer.slice(value));
        pass.set_vertex_buffer(7, l.pool_buffer.slice(value_next));
    }
    if let Some(third) = l.third {
        let c = third.byte_range();
        let c_next = (c.start + third.value_bytes())..c.end;
        pass.set_vertex_buffer(6, l.pool_buffer.slice(c));
        pass.set_vertex_buffer(7, l.pool_buffer.slice(c_next));
    }
    if let Some(view3d) = &l.view3d {
        pass.set_bind_group(3, &view3d.bind_group, &[]);
    }
    let x_full = l.x.byte_range();
    let y_full = l.y.byte_range();
    let x_next = (x_full.start + l.x.value_bytes())..x_full.end;
    let y_next = (y_full.start + l.y.value_bytes())..y_full.end;
    pass.set_vertex_buffer(0, l.pool_buffer.slice(x_full.clone()));
    pass.set_vertex_buffer(1, l.pool_buffer.slice(y_full.clone()));
    pass.set_vertex_buffer(2, l.pool_buffer.slice(x_next.clone()));
    pass.set_vertex_buffer(3, l.pool_buffer.slice(y_next));
    // Arc-length prefix (dash phase / constellation arc); solid precise lines
    // reuse the X column as filler (read by the VS, ignored by the FS).
    match l.arc.as_ref() {
        Some((buf, len_bytes)) => {
            let pair = crate::data_render::line_arc::ARC_PAIR_BYTES;
            pass.set_vertex_buffer(4, buf.slice(0..*len_bytes));
            pass.set_vertex_buffer(5, buf.slice(pair..*len_bytes));
        }
        // A single-lane X is too short for the arc slots' 8-byte stride:
        // its pipeline reads them at stride 0 (`SlotLanes`, #630), so its
        // first value fills them.
        None => {
            pass.set_vertex_buffer(4, l.pool_buffer.slice(x_full.clone()));
            pass.set_vertex_buffer(5, l.pool_buffer.slice(x_next));
        }
    }
    // Per-instance vertex count decided where the pipeline variant was
    // picked: 4 (precise) / 18 (sketch, constellation ribbon) per step piece,
    // through `line_step::strip_vertex_count`.
    pass.draw(0..l.verts_per_instance, segments.clone());
    if l.closed && segments.end == count - 1 {
        // The closing segment: the same instance with A at the last point
        // and B at the first. A closed line is solid (a radar outline), so
        // its arc slots hold the inert filler; a bound prefix gives the
        // segment the last point's arc at both ends.
        let last = u64::from(count - 1);
        pass.set_vertex_buffer(
            0,
            l.pool_buffer
                .slice((x_full.start + last * l.x.value_bytes())..x_full.end),
        );
        pass.set_vertex_buffer(
            1,
            l.pool_buffer
                .slice((y_full.start + last * l.y.value_bytes())..y_full.end),
        );
        pass.set_vertex_buffer(2, l.pool_buffer.slice(x_full.clone()));
        pass.set_vertex_buffer(3, l.pool_buffer.slice(y_full.clone()));
        if let Some((buf, len_bytes)) = l.arc.as_ref() {
            let at = last * crate::data_render::line_arc::ARC_PAIR_BYTES;
            pass.set_vertex_buffer(4, buf.slice(at..*len_bytes));
            pass.set_vertex_buffer(5, buf.slice(at..*len_bytes));
        }
        pass.draw(0..l.verts_per_instance, 0..1);
    }
}

/// Issue the closing trapezoid of a closed area fill: the area instance with
/// A at the last point and B at the first (`issue_series_fill` draws the
/// others). `count` is the drawn point count.
pub(super) fn draw_area_closing(
    pass: &mut wgpu::RenderPass<'_>,
    a: &ColumnAreaLayer<'_>,
    count: u32,
) {
    let last = u64::from(count.saturating_sub(1));
    let at_last = |column: &ColumnHandle| {
        let range = column.byte_range();
        (range.start + last * column.value_bytes())..range.end
    };
    let (x, y, base) = (a.x.byte_range(), a.y.byte_range(), a.base.byte_range());
    pass.set_vertex_buffer(0, a.pool_buffer.slice(at_last(&a.x)));
    pass.set_vertex_buffer(1, a.pool_buffer.slice(at_last(&a.y)));
    pass.set_vertex_buffer(2, a.pool_buffer.slice(x));
    pass.set_vertex_buffer(3, a.pool_buffer.slice(y));
    pass.set_vertex_buffer(4, a.pool_buffer.slice(at_last(&a.base)));
    pass.set_vertex_buffer(5, a.pool_buffer.slice(base));
    if let Some(segment) = &a.segment {
        pass.set_vertex_buffer(6, a.pool_buffer.slice(at_last(segment)));
        pass.set_vertex_buffer(7, a.pool_buffer.slice(segment.byte_range()));
    }
    pass.draw(0..a.verts_per_instance, 0..1);
}

// ───────────── parallel coordinates (#141) ─────────────

/// What a parallel coordinates series draws with beside `Transform` and
/// `Style`: its row and axis counts and its colour column's lane. The axis
/// lanes and ranges are the group's tables, sized by the axis count, so any
/// number of axes fits.
///
/// GPU twin: `parallel_columnar.wgsl::ParallelParams`, 16 B.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ParallelParamsGpu {
    /// Rows drawn: the shortest axis column (and colour column).
    pub rows: u32,
    /// Axes: the lane table's entries. At least two.
    pub axes: u32,
    /// The colour column's f32 lane base when [`PARALLEL_COLOR`] is set.
    pub color_lane: u32,
    pub flags: u32,
}

const _: () = assert!(std::mem::size_of::<ParallelParamsGpu>() == 16);

/// `ParallelParamsGpu::flags`: a row's colour is its colour column's value
/// through the colourbar ramp.
pub const PARALLEL_COLOR: u32 = 1;

/// One parallel axis's range as the shader places a value on it: `lo` is
/// the axis minimum (`log10` of it on a logarithmic axis) as a `(hi, lo)`
/// pair, `span_inv` the reciprocal of the span in the same space, `mode`
/// the [`PARALLEL_AXIS_INVERTED`] and [`PARALLEL_AXIS_LOG`] bits.
///
/// GPU twin: `parallel_columnar.wgsl::ParallelAxis`, 16 B.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ParallelAxisGpu {
    pub lo: [f32; 2],
    pub span_inv: f32,
    pub mode: u32,
}

const _: () = assert!(std::mem::size_of::<ParallelAxisGpu>() == 16);

/// `ParallelAxisGpu::mode`: values grow downward.
pub const PARALLEL_AXIS_INVERTED: u32 = 1;
/// `ParallelAxisGpu::mode`: values are placed in `log10`.
pub const PARALLEL_AXIS_LOG: u32 = 2;

impl ParallelAxisGpu {
    /// The GPU range of a model axis (`ParallelAxis`), which validated its
    /// range as finite with a smaller minimum (positive when logarithmic).
    pub fn from_axis(axis: &crate::ParallelAxis) -> Self {
        let log = axis.scale == crate::config::AxisScale::Logarithmic;
        let (min, max) = if log {
            (axis.min.log10(), axis.max.log10())
        } else {
            (axis.min, axis.max)
        };
        let (hi, lo) = crate::data::split_f64_to_f32_pair(min);
        let span = max - min;
        Self {
            lo: [hi, lo],
            span_inv: if span.is_finite() && span != 0.0 {
                (1.0 / span) as f32
            } else {
                0.0
            },
            mode: (if axis.inverted {
                PARALLEL_AXIS_INVERTED
            } else {
                0
            }) | (if log { PARALLEL_AXIS_LOG } else { 0 }),
        }
    }
}

/// Bind group layout of a parallel coordinates series' own data (group 3
/// of the line module's parallel entries): the point value map the row
/// colours read (bindings 0 and 1, the line module's `line_value_map` /
/// `line_value_stops`), the column pool as read-only storage (binding 2),
/// its params (binding 3), its axis lane table (binding 4, `array<u32>`)
/// and its axis range table (binding 5, `array<ParallelAxis>`). The pick
/// (`pick_parallel`) binds the same group.
pub fn create_parallel_data_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let visibility = wgpu::ShaderStages::VERTEX_FRAGMENT | wgpu::ShaderStages::COMPUTE;
    let uniform = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    let storage = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    crate::gpu_compile::bind_group_layout(
        device,
        &wgpu::BindGroupLayoutDescriptor {
            label: Some("figgy parallel data bgl"),
            entries: &[
                uniform(0),
                storage(1),
                storage(2),
                uniform(3),
                storage(4),
                storage(5),
            ],
        },
    )
}

/// What a parallel coordinates series draws with besides its style: its
/// group 3, the charge of its params and tables, and the counts the draw
/// and the pick walk.
#[derive(Clone)]
pub struct ParallelData {
    pub bind_group: wgpu::BindGroup,
    pub charge: crate::gpu_memory::SharedCharge,
    /// Rows drawn (`ParallelParamsGpu::rows`).
    pub rows: u32,
    /// Axes (`ParallelParamsGpu::axes`).
    pub axes: u32,
}

impl ParallelData {
    /// Segments one row draws.
    pub fn segments(&self) -> u32 {
        self.axes.max(2) - 1
    }

    /// Instances the draw issues: every row's segments.
    pub fn instances(&self) -> u32 {
        self.rows.saturating_mul(self.segments())
    }
}

/// Bind the value map, the pool, `params` and the series' axis tables into
/// the parallel data layout.
///
/// `write` pushes one `(lane, range)` per axis in order; they go straight
/// into the mappings of the two tables at creation, so nothing is staged on
/// the CPU and the tables are sized by the axis count. Pushes past
/// `params.axes` are dropped; an axis `write` does not push reads as lane 0
/// over an empty range. An error from `write` is returned as is. The
/// buffers are owned by the bind group and charged as a uniform.
#[allow(clippy::too_many_arguments)]
pub fn create_parallel_data_bind_group(
    device: &wgpu::Device,
    ledger: &std::sync::Arc<crate::gpu_memory::GpuLedger>,
    layout: &wgpu::BindGroupLayout,
    pool_buffer: &wgpu::Buffer,
    value_map: &PointValueMapBuffers,
    params: &ParallelParamsGpu,
    write: impl FnOnce(&mut dyn FnMut(u32, ParallelAxisGpu)) -> crate::Result<()>,
) -> crate::Result<ParallelData> {
    use crate::gpu_memory::{ChargeTally, charged_buffer, charged_buffer_init};
    const LANE: usize = std::mem::size_of::<u32>();
    const RANGE: usize = std::mem::size_of::<ParallelAxisGpu>();
    let axes = params.axes as usize;
    let tally = ChargeTally::new();
    let params_buf = charged_buffer_init(
        &tally,
        device,
        &wgpu::util::BufferInitDescriptor {
            label: Some("figgy parallel params"),
            contents: bytemuck::bytes_of(params),
            usage: wgpu::BufferUsages::UNIFORM,
        },
    )?;
    let table = |label, entry: usize| -> crate::Result<wgpu::Buffer> {
        let bytes = (axes.max(1) as u64).checked_mul(entry as u64).ok_or(
            crate::FiggyError::GpuResourceLimit {
                resource: "parallel axis table",
                requested: axes as u64,
                limit: u64::MAX / entry as u64,
            },
        )?;
        charged_buffer(
            &tally,
            device,
            &wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes,
                usage: wgpu::BufferUsages::STORAGE,
                mapped_at_creation: true,
            },
        )
    };
    let lane_buf = table("figgy parallel lane table", LANE)?;
    let range_buf = table("figgy parallel axis range table", RANGE)?;
    let written = {
        let mapping_error = |error: wgpu::MapRangeError| crate::FiggyError::GpuValidation {
            resource: "parallel axis tables",
            reason: error.to_string(),
        };
        let mut lanes = lane_buf
            .slice(..)
            .get_mapped_range_mut()
            .map_err(mapping_error)?;
        let mut ranges = range_buf
            .slice(..)
            .get_mapped_range_mut()
            .map_err(mapping_error)?;
        let mut written = 0usize;
        let result = write(&mut |lane, range| {
            if written < axes {
                lanes
                    .slice(written * LANE..(written + 1) * LANE)
                    .copy_from_slice(bytemuck::bytes_of(&lane));
                ranges
                    .slice(written * RANGE..(written + 1) * RANGE)
                    .copy_from_slice(bytemuck::bytes_of(&range));
                written += 1;
            }
        });
        result.map(|()| written)
    };
    lane_buf.unmap();
    range_buf.unmap();
    written?;
    let charge = crate::gpu_memory::shared_charge(
        tally,
        ledger,
        crate::gpu_memory::GpuResourceKind::Uniform,
    );
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("figgy parallel data bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: value_map.params.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: value_map.stops.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: pool_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: params_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: lane_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: range_buf.as_entire_binding(),
            },
        ],
    });
    Ok(ParallelData {
        bind_group,
        charge,
        rows: params.rows,
        axes: params.axes,
    })
}

/// The picked row of a parallel coordinates series, redrawn over every
/// series body in the selection's colour and width. In
/// [`ColumnParallelLayer::highlighted`], `row` is the length of the row set
/// the style marks (`SELECTION_ROWS_SHAPE`, #651).
pub struct ParallelSelection<'a> {
    pub pipeline: &'a wgpu::RenderPipeline,
    pub style_bg: wgpu::BindGroup,
    pub row: u32,
}

/// Bundle of handles for drawing one parallel coordinates series.
pub struct ColumnParallelLayer<'a> {
    pub pipeline: &'a wgpu::RenderPipeline,
    pub transform_bg: &'a wgpu::BindGroup,
    pub style_bg: &'a wgpu::BindGroup,
    pub data: ParallelData,
    pub selected: Option<ParallelSelection<'a>>,
    /// The rows of the row set the series highlights (#651), drawn under
    /// the picked row.
    pub highlighted: Option<ParallelSelection<'a>>,
}

/// Issue the rows of one parallel coordinates series: one quad per
/// segment instance over the series' group 3.
pub(crate) fn draw_parallel_layer(pass: &mut wgpu::RenderPass<'_>, l: &ColumnParallelLayer<'_>) {
    let instances = l.data.instances();
    if instances == 0 {
        return;
    }
    pass.set_pipeline(l.pipeline);
    pass.set_bind_group(0, l.transform_bg, &[]);
    pass.set_bind_group(1, l.style_bg, &[]);
    pass.set_bind_group(3, &l.data.bind_group, &[]);
    pass.draw(0..LINE_PRECISE_VERTICES_PER_INSTANCE, 0..instances);
}

/// Issue the picked row's segments of one parallel coordinates series in
/// the selection's style: the row's instances only.
pub(crate) fn draw_parallel_selection(
    pass: &mut wgpu::RenderPass<'_>,
    l: &ColumnParallelLayer<'_>,
) {
    if let Some(highlighted) = &l.highlighted {
        let instances = u64::from(highlighted.row) * u64::from(l.data.segments());
        // Prepare refuses a set whose segments pass a draw's instance range.
        if let Ok(instances) = u32::try_from(instances) {
            pass.set_pipeline(highlighted.pipeline);
            pass.set_bind_group(0, l.transform_bg, &[]);
            pass.set_bind_group(1, &highlighted.style_bg, &[]);
            pass.set_bind_group(3, &l.data.bind_group, &[]);
            pass.draw(0..LINE_PRECISE_VERTICES_PER_INSTANCE, 0..instances);
        }
    }
    let Some(selected) = &l.selected else {
        return;
    };
    if selected.row >= l.data.rows {
        return;
    }
    let segments = l.data.segments();
    let first = selected.row * segments;
    pass.set_pipeline(selected.pipeline);
    pass.set_bind_group(0, l.transform_bg, &[]);
    pass.set_bind_group(1, &selected.style_bg, &[]);
    pass.set_bind_group(3, &l.data.bind_group, &[]);
    pass.draw(
        0..LINE_PRECISE_VERTICES_PER_INSTANCE,
        first..first + segments,
    );
}

#[cfg(test)]
mod arc_walk_tests {
    /// The star pass's slot search moved, unchanged, into the shared
    /// `common/arc_walk.wgsl`: the line module splices it once, before the
    /// line shader and its entries (`line_entry.wgsl`, #752), and neither
    /// declares a group-3 binding or a search of its own; the star entry
    /// calls the shared walk.
    #[test]
    fn star_pass_walks_the_shared_arc_slots() {
        let walk = include_str!("common/arc_walk.wgsl");
        let line = include_str!("line_columnar.wgsl");
        let entries = include_str!("line_entry.wgsl");
        let module = super::LINE_SHADER;
        assert_eq!(module.source().matches(walk).count(), 1);
        let at = |name: &str| module.fragments.iter().position(|f| f.ends_with(name));
        assert!(at("common/arc_walk.wgsl") < at("line_columnar.wgsl"));
        assert!(at("line_columnar.wgsl") < at("line_entry.wgsl"));
        assert!(walk.contains("fn arc_walk_segment(n: u32, arc_here: vec2<u32>) -> u32"));
        assert!(entries.contains("let lo = arc_walk_segment(n, arc_here);"));
        for source in [line, entries] {
            assert!(!source.contains("var<storage, read> star_arc"));
            assert!(!source.contains("loop {\n        if (hi - lo <= 1u)"));
        }
    }
}

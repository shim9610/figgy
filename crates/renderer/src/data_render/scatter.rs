//! Scatter series: pipelines and the scatter and pick-ring layers.

use super::*;

/// Pixels the marker quad extends past the drawn shape, for anti-aliasing
/// and the outline.
pub(crate) const MARKER_QUAD_MARGIN_PX: f32 = 2.0;
/// `STROKE_HALF_PX`: half-width of the outline stroke.
pub(crate) const MARKER_STROKE_HALF_PX: f32 = 0.75;
/// Twin of `base_shape_id`.
pub(crate) fn marker_base_shape_id(shape_id: u32) -> u32 {
    match shape_id {
        5 => 0,
        6 => 1,
        7 => 2,
        8 => 3,
        9 | 17 => 5,
        10 | 18 => 6,
        11 | 19 => 7,
        12 | 20 => 8,
        13 | 22 => 9,
        14 | 23 => 10,
        15 | 24 => 11,
        16 | 25 => 12,
        21 => 4,
        other => other,
    }
}

/// The factor `visual_shape_radius` applies to the reference radius.
pub(crate) fn marker_visual_scale(base: u32) -> f32 {
    match base {
        1 => 0.886_226_95,
        2 | 5 | 6 | 7 => 1.555_120_3,
        3 => 1.253_314_1,
        9 => 1.149_139_9,
        10 => 1.099_636_1,
        11 => 1.053_907_4,
        12 => 1.462_850_3,
        _ => 1.0,
    }
}
/// The assembled scatter module.
pub(crate) const SCATTER_SHADER_BY_SET: crate::shader_assembly::AssembledBySet = crate::shader_assembly::assembled_by_set!(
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
    "data_render/common/marker.wgsl",
    "data_render/common/size_map.wgsl",
    "data_render/scatter_columnar.wgsl",
    "data_render/scatter_entry.wgsl",
);
/// The genomic scatter module (#645): the scatter module and the genomic
/// entries (`scatter_genomic_entry.wgsl`) over the start table
/// (`common/genomic.wgsl`). Its own module, so a renderer that draws no
/// genomic chart never compiles it.
#[cfg(feature = "genomic")]
pub(crate) const SCATTER_GENOMIC_SHADER_BY_SET: crate::shader_assembly::AssembledBySet = crate::shader_assembly::assembled_by_set!(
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
    "data_render/common/marker.wgsl",
    "data_render/common/size_map.wgsl",
    "data_render/scatter_columnar.wgsl",
    "data_render/common/genomic.wgsl",
    "data_render/common/genomic_draw_binding.wgsl",
    "data_render/scatter_genomic_entry.wgsl",
);
/// The highlight ring module (#651): the scatter module's functions without
/// its draw entries, the column lanes, the highlighted rows' bindings
/// (`common/highlight_rows.wgsl`) and the highlight entries
/// (`scatter_highlight_entry.wgsl`). Its own module, so a renderer that
/// highlights no rows never compiles it.
pub(crate) const SCATTER_HIGHLIGHT_SHADER_BY_SET: crate::shader_assembly::AssembledBySet = crate::shader_assembly::assembled_by_set!(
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
    "data_render/common/marker.wgsl",
    "data_render/common/size_map.wgsl",
    "data_render/scatter_columnar.wgsl",
    "data_render/common/column_lanes.wgsl",
    "data_render/common/highlight_rows.wgsl",
    "data_render/scatter_highlight_input.wgsl",
    "data_render/scatter_highlight_entry.wgsl",
);
/// The monotonic module (#651, #271, #999): a highlighted sample's pixel
/// column over its envelope span (`monotonic_highlight_entry.wgsl`) and the
/// monotonic stroke, one quad per pixel column
/// (`monotonic_stroke_entry.wgsl`). Its own small module, compiled only
/// once a monotonic series is drawn.
#[cfg(feature = "monotonic")]
pub(crate) const MONOTONIC_HIGHLIGHT_SHADER_BY_SET: crate::shader_assembly::AssembledBySet = crate::shader_assembly::assembled_by_set!(
    "data_render/common/transform.wgsl",
    "data_render/common/style.wgsl",
    set,
    "data_render/common/projection.wgsl",
    "data_render/common/sample_validity.wgsl",
    "data_render/common/grid_pair.wgsl",
    "data_render/common/column_lanes.wgsl",
    "data_render/common/highlight_rows.wgsl",
    "data_render/common/solid_clip.wgsl",
    "data_render/monotonic_highlight_entry.wgsl",
    "data_render/monotonic_stroke_entry.wgsl",
);
/// The genomic highlight ring module (#651, #645): the highlight input
/// with the genomic start table and the genomic highlight entries.
#[cfg(feature = "genomic")]
pub(crate) const SCATTER_GENOMIC_HIGHLIGHT_SHADER_BY_SET: crate::shader_assembly::AssembledBySet = crate::shader_assembly::assembled_by_set!(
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
    "data_render/common/marker.wgsl",
    "data_render/common/size_map.wgsl",
    "data_render/scatter_columnar.wgsl",
    "data_render/common/column_lanes.wgsl",
    "data_render/common/highlight_rows.wgsl",
    "data_render/scatter_highlight_input.wgsl",
    "data_render/common/genomic.wgsl",
    "data_render/common/genomic_draw_binding.wgsl",
    "data_render/scatter_genomic_highlight_entry.wgsl",
);
/// The vector export's marker module (#752): the scatter module's
/// functions without its draw entries (`scatter_entry.wgsl`), and the emit
/// entry (`scatter_emit.wgsl`), so the export places and styles each marker
/// with the draw's own functions.
pub(crate) const SCATTER_EMIT_SHADER_BY_SET: crate::shader_assembly::AssembledBySet = crate::shader_assembly::assembled_by_set!(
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
    "data_render/common/marker.wgsl",
    "data_render/common/size_map.wgsl",
    "data_render/scatter_columnar.wgsl",
    "data_render/common/column_lanes.wgsl",
    "data_render/common/vector_emit.wgsl",
    "data_render/common/marker_emit.wgsl",
    "data_render/scatter_emit.wgsl",
);
/// The full assembly of [`SCATTER_SHADER_BY_SET`]: the module a chart with an axis
/// break, a probability axis or polar coordinates compiles.
#[cfg(any(test, feature = "test-internals"))]
pub(crate) const SCATTER_SHADER: crate::shader_assembly::Assembled = SCATTER_SHADER_BY_SET.mercator;

/// The mapped scatter pipeline over `[transform, style, style map, value
/// map]` with `(vertex entry, fragment entry, label)`: the precise draw
/// (`vs_mapped` / `fs_mapped`) and the picked ring's, which resolve per-point
/// style slots through separate entry points and a fourth per-instance f32
/// vertex slot for `point_style_index_column` when present (sparse-only
/// mappings bind the X column into that slot as inert filler), plus the
/// value-map group (3) and the two value-column vertex slots (4, 5). With
/// `third`, the third component of a ternary chart's entries
/// (`vs_ternary_mapped`, `vs_pick_ring_ternary_mapped`) or a 3D chart's
/// height at slot 6; with `three_d`, the pass's depth state and target for
/// a 3D chart's entries (`vs_3d_mapped`, `vs_3d_mapped_pick`,
/// `vs_pick_ring_3d_mapped`), whose group 3 is the combined value map and
/// camera layout (`surface_mesh::create_view3d_value_map_bind_group_layout`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn create_scatter_mapped_pipeline(
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    shader: &wgpu::ShaderModule,
    [transform_bgl, style_bgl, style_map_bgl, value_map_bgl]: [&wgpu::BindGroupLayout; 4],
    target_format: wgpu::TextureFormat,
    sample_count: u32,
    (vs_entry, fs_entry, label): (&str, &str, &str),
    third: bool,
    three_d: Option<View3dPass>,
    lanes: SlotLanes,
) -> wgpu::RenderPipeline {
    let layout = RenderPipelineSpec::layout(
        device,
        label,
        &[
            Some(transform_bgl),
            Some(style_bgl),
            Some(style_map_bgl),
            Some(value_map_bgl),
        ],
    );
    // Slot 3 is the f32 style index; slot 6 a ternary chart's third
    // component or a 3D chart's height.
    let buffers: [Option<wgpu::VertexBufferLayout<'_>>; 7] = std::array::from_fn(|slot| {
        Some(wgpu::VertexBufferLayout {
            array_stride: if slot == 0 {
                QUAD_VERTEX_STRIDE
            } else {
                lanes.stride(slot)
            },
            step_mode: if slot == 0 {
                wgpu::VertexStepMode::Vertex
            } else {
                wgpu::VertexStepMode::Instance
            },
            attributes: if slot != 0 && lanes.single(slot) {
                &MAPPED_SCATTER_SINGLE_ATTRIBUTES[slot]
            } else {
                &MAPPED_SCATTER_ATTRIBUTES[slot]
            },
        })
    });
    point_spec(
        label,
        &layout,
        shader,
        (vs_entry, fs_entry),
        &buffers[..if third { 7 } else { 6 }],
        target_format,
        sample_count,
        three_d,
    )
    .create(device, cache)
}

/// Bytes per vertex of the unit quad at slot 0.
const QUAD_VERTEX_STRIDE: wgpu::BufferAddress =
    (std::mem::size_of::<f32>() * 2) as wgpu::BufferAddress;

/// The attribute of each vertex slot a scatter pipeline reads, in slot
/// order: the unit quad, X, Y, then the ternary third component (or 3D
/// height) for the precise entries.
const SCATTER_ATTRIBUTES: [[wgpu::VertexAttribute; 1]; 4] = slot_attributes(None);

/// The mapped entries' slots: the precise three, the f32 style index at 3,
/// the two value columns and the third component at 6.
const MAPPED_SCATTER_ATTRIBUTES: [[wgpu::VertexAttribute; 1]; 7] = slot_attributes(Some(3));

/// [`SCATTER_ATTRIBUTES`] and [`MAPPED_SCATTER_ATTRIBUTES`] as single
/// lanes (#630).
const SCATTER_SINGLE_ATTRIBUTES: [[wgpu::VertexAttribute; 1]; 4] =
    single_lane_attributes(SCATTER_ATTRIBUTES);
const MAPPED_SCATTER_SINGLE_ATTRIBUTES: [[wgpu::VertexAttribute; 1]; 7] =
    single_lane_attributes(MAPPED_SCATTER_ATTRIBUTES);

/// One `Float32x2` attribute per slot at its own location, but `f32_slot`
/// a `Float32`.
const fn slot_attributes<const N: usize>(
    f32_slot: Option<usize>,
) -> [[wgpu::VertexAttribute; 1]; N] {
    let mut attrs = [[wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x2,
        offset: 0,
        shader_location: 0,
    }]; N];
    let mut i = 0;
    while i < N {
        attrs[i][0].shader_location = i as u32;
        if let Some(slot) = f32_slot
            && slot == i
        {
            attrs[i][0].format = wgpu::VertexFormat::Float32;
        }
        i += 1;
    }
    attrs
}

/// The spec of a point pipeline: premultiplied blending into the target
/// without depth, or a 3D pass's depth state, multisampling and target.
#[allow(clippy::too_many_arguments)]
fn point_spec<'a>(
    label: &'a str,
    layout: &'a wgpu::PipelineLayout,
    shader: &'a wgpu::ShaderModule,
    entries: (&'a str, &'a str),
    buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    target_format: wgpu::TextureFormat,
    sample_count: u32,
    three_d: Option<View3dPass>,
) -> RenderPipelineSpec<'a> {
    RenderPipelineSpec {
        label,
        layout,
        shader,
        entries,
        buffers,
        topology: wgpu::PrimitiveTopology::TriangleStrip,
        depth_stencil: three_d.and_then(View3dPass::depth_stencil),
        multisample: three_d.map_or_else(
            || multisample_state(sample_count),
            |pass| pass.multisample(sample_count),
        ),
        target: match three_d {
            Some(pass) => pass.color_target(target_format),
            None => blended_target(
                target_format,
                wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            ),
        },
    }
}

/// The precise scatter pipeline over `[transform, style]` with `(vertex
/// entry, fragment entry, label)`: slot 0 the unit quad (per vertex), slots
/// 1 and 2 the X and Y columns (per instance). The precise draw is `vs_main`
/// / `fs_main`; the picked ring and the styled variants share its slots,
/// and the constellation and planet variants bind the style textures
/// (`texture_bgl`) as group 2. With `third`, the third component of a
/// ternary chart's entries (`vs_ternary`, `vs_pick_ring_ternary`) or a 3D
/// chart's height at slot 3; with `three_d`, a 3D chart's entries
/// (`vs_3d`, `vs_3d_pick`, `vs_pick_ring_3d`) with the camera group
/// (`surface_mesh::create_surface_data_bind_group_layout`) as group 3 and
/// the pass's depth state and target.
#[allow(clippy::too_many_arguments)]
pub(crate) fn create_scatter_pipeline(
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    shader: &wgpu::ShaderModule,
    [transform_bgl, style_bgl]: [&wgpu::BindGroupLayout; 2],
    target_format: wgpu::TextureFormat,
    sample_count: u32,
    (vs_entry, fs_entry, label): (&str, &str, &str),
    texture_bgl: Option<&wgpu::BindGroupLayout>,
    third: bool,
    three_d: Option<(&wgpu::BindGroupLayout, View3dPass)>,
    lanes: SlotLanes,
) -> wgpu::RenderPipeline {
    // The camera is group 3 whether or not the textures fill group 2.
    let bgls = [
        Some(transform_bgl),
        Some(style_bgl),
        texture_bgl,
        three_d.map(|(camera_bgl, _)| camera_bgl),
    ];
    let groups = match (texture_bgl, three_d) {
        (_, Some(_)) => 4,
        (Some(_), None) => 3,
        (None, None) => 2,
    };
    let layout =
        RenderPipelineSpec::layout(device, "figgy scatter columnar layout", &bgls[..groups]);
    let buffers: [Option<wgpu::VertexBufferLayout<'_>>; 4] = std::array::from_fn(|slot| {
        Some(wgpu::VertexBufferLayout {
            array_stride: if slot == 0 {
                QUAD_VERTEX_STRIDE
            } else {
                lanes.stride(slot)
            },
            step_mode: if slot == 0 {
                wgpu::VertexStepMode::Vertex
            } else {
                wgpu::VertexStepMode::Instance
            },
            attributes: if slot != 0 && lanes.single(slot) {
                &SCATTER_SINGLE_ATTRIBUTES[slot]
            } else {
                &SCATTER_ATTRIBUTES[slot]
            },
        })
    });
    point_spec(
        label,
        &layout,
        shader,
        (vs_entry, fs_entry),
        &buffers[..if third { 4 } else { 3 }],
        target_format,
        sample_count,
        three_d.map(|(_, pass)| pass),
    )
    .create(device, cache)
}

/// The genomic scatter pipeline (#645) over `[genomic transform, style]`,
/// or with `mapped` over `[genomic transform, style, style map, value
/// map]`, with `(vertex entry, fragment entry, label)`: the plain or mapped
/// slots, then the x and y segment columns (3 and 4 plain, 6 and 7 mapped;
/// an axis that is not genomic binds the x column as inert filler).
#[cfg(feature = "genomic")]
#[allow(clippy::too_many_arguments)]
pub(crate) fn create_scatter_genomic_pipeline(
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    shader: &wgpu::ShaderModule,
    bgls: &[&wgpu::BindGroupLayout],
    mapped: bool,
    target_format: wgpu::TextureFormat,
    sample_count: u32,
    (vs_entry, fs_entry, label): (&str, &str, &str),
    lanes: SlotLanes,
    constants: &[(&str, f64)],
) -> wgpu::RenderPipeline {
    let groups: [Option<&wgpu::BindGroupLayout>; 4] = std::array::from_fn(|i| bgls.get(i).copied());
    let layout = RenderPipelineSpec::layout(device, label, &groups[..bgls.len().min(4)]);
    let attributes: &[[wgpu::VertexAttribute; 1]] = if mapped {
        &MAPPED_GENOMIC_ATTRIBUTES
    } else {
        &GENOMIC_ATTRIBUTES
    };
    let single: &[[wgpu::VertexAttribute; 1]] = if mapped {
        &MAPPED_GENOMIC_SINGLE_ATTRIBUTES
    } else {
        &GENOMIC_SINGLE_ATTRIBUTES
    };
    let buffers: [Option<wgpu::VertexBufferLayout<'_>>; 8] = std::array::from_fn(|slot| {
        Some(wgpu::VertexBufferLayout {
            array_stride: if slot == 0 {
                QUAD_VERTEX_STRIDE
            } else {
                lanes.stride(slot)
            },
            step_mode: if slot == 0 {
                wgpu::VertexStepMode::Vertex
            } else {
                wgpu::VertexStepMode::Instance
            },
            attributes: if slot != 0 && lanes.single(slot) {
                single.get(slot).map_or(&[], |a| a.as_slice())
            } else {
                attributes.get(slot).map_or(&[], |a| a.as_slice())
            },
        })
    });
    point_spec(
        label,
        &layout,
        shader,
        (vs_entry, fs_entry),
        &buffers[..attributes.len()],
        target_format,
        sample_count,
        None,
    )
    .create_with(device, cache, constants)
}

/// The genomic entries' slots (#645): the quad, x, y, then the x and y
/// segment columns.
#[cfg(feature = "genomic")]
const GENOMIC_ATTRIBUTES: [[wgpu::VertexAttribute; 1]; 5] = slot_attributes(None);
/// The mapped genomic entries' slots: the mapped seven's first six, then
/// the x and y segment columns at 6 and 7.
#[cfg(feature = "genomic")]
const MAPPED_GENOMIC_ATTRIBUTES: [[wgpu::VertexAttribute; 1]; 8] = slot_attributes(Some(3));
#[cfg(feature = "genomic")]
const GENOMIC_SINGLE_ATTRIBUTES: [[wgpu::VertexAttribute; 1]; 5] =
    single_lane_attributes(GENOMIC_ATTRIBUTES);
#[cfg(feature = "genomic")]
const MAPPED_GENOMIC_SINGLE_ATTRIBUTES: [[wgpu::VertexAttribute; 1]; 8] =
    single_lane_attributes(MAPPED_GENOMIC_ATTRIBUTES);

/// Which target a 3D chart's point pipeline draws into (#132): the panel
/// composite with the depth test (`Draw`), the 1×1 ID pick target with the
/// depth test (`Pick`), or the frame's live highlight slot without depth
/// (`Live`, the picked ring).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum View3dPass {
    Draw,
    Pick,
    Live,
}

impl View3dPass {
    pub(crate) fn depth_stencil(self) -> Option<wgpu::DepthStencilState> {
        match self {
            View3dPass::Draw | View3dPass::Pick => Some(super::surface_mesh::point_depth_stencil()),
            View3dPass::Live => None,
        }
    }

    /// The multisample state: the draw converts its coverage to sample
    /// coverage (alpha to coverage) on a multisampled target, so a mark's
    /// antialiased fringe writes depth only on the samples it covers and a
    /// dense trajectory stays solid instead of fading where an earlier
    /// fringe's depth hid the later marks; the pick (one sample) and the
    /// live ring (no depth) blend as every data draw.
    pub(crate) fn multisample(self, sample_count: u32) -> wgpu::MultisampleState {
        wgpu::MultisampleState {
            alpha_to_coverage_enabled: self == View3dPass::Draw && sample_count > 1,
            ..multisample_state(sample_count)
        }
    }

    /// The colour target: the integer ID target for the pick, else the
    /// given format blended as every data draw.
    pub(crate) fn color_target(self, target_format: wgpu::TextureFormat) -> wgpu::ColorTargetState {
        match self {
            View3dPass::Pick => wgpu::ColorTargetState {
                format: super::surface_mesh::SURFACE_PICK_FORMAT,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            },
            View3dPass::Draw | View3dPass::Live => wgpu::ColorTargetState {
                format: target_format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            },
        }
    }
}

pub struct ColumnScatterLayer<'a> {
    pub pipeline: &'a wgpu::RenderPipeline,
    pub transform_bg: &'a wgpu::BindGroup,
    pub style_bg: &'a wgpu::BindGroup,
    pub style_map_bg: Option<&'a wgpu::BindGroup>,
    /// Group 3 of the mapped pipeline: the series' value maps, or the
    /// renderer's neutral params when it has none. Required whenever
    /// `style_map_bg` is bound; ignored by the plain pipeline.
    pub value_map_bg: Option<&'a wgpu::BindGroup>,
    /// The buffers of `value_map_bg`, which the vector export's marker
    /// emit binds again beside its output (#752). `None` for a plain
    /// series and wherever no vector export reads the layer.
    pub value_map: Option<&'a PointValueMapBuffers>,
    pub quad_vb: &'a wgpu::Buffer,
    pub pool_buffer: &'a wgpu::Buffer,
    pub x: ColumnHandle,
    pub y: ColumnHandle,
    pub style_index: Option<ColumnHandle>,
    /// Value columns of `point_color_map` / `point_size_map`, bound as
    /// vertex slots 4 and 5 of the mapped pipeline (X as filler when absent).
    pub color_value: Option<ColumnHandle>,
    pub size_value: Option<ColumnHandle>,
    /// Style textures (group 2) when `pipeline`'s layout includes them —
    /// the constellation planet atlas/ring bind group. `None` otherwise.
    pub texture_bg: Option<&'a wgpu::BindGroup>,
    /// A ternary series' third component, or a 3D series' height (#132):
    /// `pipeline` is a ternary or 3D pipeline, the column bound at slot 3
    /// (precise) or 6 (mapped). `None` for every other series.
    pub third: Option<ColumnHandle>,
    /// A 3D series' camera group, bound as group 3 (#132): `pipeline` is a
    /// 3D pipeline, drawn into the panel composite with the depth test by
    /// `issue_series_surfaces`. `None` for every other series.
    pub view3d: Option<super::surface_mesh::View3dBinding>,
    /// A series on a genomic axis (#645): its x and y segment columns, the
    /// x column as filler for an axis that is not genomic. `pipeline` is a
    /// genomic pipeline and `transform_bg` the panel's genomic group 0;
    /// the columns are bound at slots 3 and 4 (precise) or 6 and 7
    /// (mapped). `None` for every other series.
    pub segments: Option<[ColumnHandle; 2]>,
    /// A draw order (#1040, `SeriesConfig::draw_order`): the highlight
    /// group (the series' marker style, the pool and the order's
    /// parameters, `create_highlight_bind_group`) bound as group 1 in place
    /// of `style_bg`, and the order's length. `pipeline` is then a draw
    /// order entry (`vs_rows_marker*`), which reads every column from the
    /// pool: the draw binds only the quad, instance `i` drawing row
    /// `order[i]`. `None` draws the rows in their own order.
    pub order: Option<(wgpu::BindGroup, u32)>,
}
impl ColumnScatterLayer<'_> {
    /// The lanes of each vertex slot the scatter draw binds (#630): slot 0 is the
    /// quad, x at 1, y at 2; the third column at 3, or, mapped, the style
    /// index, colour and size values at 3, 4 and 5 (x as filler) and the
    /// third at 6.
    pub(crate) fn lanes(&self) -> super::SlotLanes {
        scatter_lanes(
            [&self.x, &self.y],
            self.style_map_bg.is_some(),
            [self.style_index, self.color_value, self.size_value],
            self.third,
        )
        .with_segments(self.style_map_bg.is_some(), self.segments)
    }
}

impl super::SlotLanes {
    /// These lanes with a genomic series' segment columns at their slots
    /// (#645): 3 and 4, or 6 and 7 mapped.
    pub(crate) fn with_segments(self, mapped: bool, segments: Option<[ColumnHandle; 2]>) -> Self {
        let Some([x, y]) = segments else {
            return self;
        };
        let first = if mapped { 6 } else { 3 };
        self.with_column(first, &x).with_column(first + 1, &y)
    }
}

/// The lanes of a scatter or pick ring draw's slots (#630).
pub(crate) fn scatter_lanes(
    [x, y]: [&ColumnHandle; 2],
    mapped: bool,
    maps: [Option<ColumnHandle>; 3],
    third: Option<ColumnHandle>,
) -> super::SlotLanes {
    let mut lanes = super::SlotLanes::PAIRS.with_column(1, x).with_column(2, y);
    if mapped {
        for (slot, column) in (3..).zip(maps) {
            lanes = lanes.with_column(slot, column.as_ref().unwrap_or(x));
        }
    }
    if let Some(third) = third {
        lanes = lanes.with_column(if mapped { 6 } else { 3 }, &third);
    }
    lanes
}

pub struct ColumnPickRingLayer<'a> {
    pub pipeline: &'a wgpu::RenderPipeline,
    pub transform_bg: &'a wgpu::BindGroup,
    pub style_bg: wgpu::BindGroup,
    pub style_map_bg: Option<&'a wgpu::BindGroup>,
    /// See [`ColumnScatterLayer::value_map_bg`].
    pub value_map_bg: Option<&'a wgpu::BindGroup>,
    /// See [`ColumnScatterLayer::value_map`].
    pub value_map: Option<&'a PointValueMapBuffers>,
    pub quad_vb: &'a wgpu::Buffer,
    pub pool_buffer: &'a wgpu::Buffer,
    pub x: ColumnHandle,
    pub y: ColumnHandle,
    pub style_index: Option<ColumnHandle>,
    pub color_value: Option<ColumnHandle>,
    pub size_value: Option<ColumnHandle>,
    pub instance: u32,
    /// See [`ColumnScatterLayer::third`].
    pub third: Option<ColumnHandle>,
    /// See [`ColumnScatterLayer::view3d`]: the ring of a 3D series, in the
    /// live slot through `vs_pick_ring_3d`.
    pub view3d: Option<super::surface_mesh::View3dBinding>,
    /// See [`ColumnScatterLayer::segments`]: the ring of a genomic series.
    pub segments: Option<[ColumnHandle; 2]>,
    /// The rings of the rows a series highlights (#651), with this many
    /// rows: `pipeline` is a highlight entry, `style_bg` its group 1
    /// (`create_highlight_bind_group`), and the draw binds only the quad,
    /// one instance per row. `None` for one picked point's ring.
    pub highlight: Option<u32>,
    /// A highlight's rows for the vector export (#651, #752); `None` for a
    /// picked ring and for a highlight the emit does not write.
    pub emit_rows: Option<HighlightEmit>,
}
impl ColumnPickRingLayer<'_> {
    /// The lanes of each vertex slot the pick ring binds (#630): slot 0 is the
    /// quad, x at 1, y at 2; the third column at 3, or, mapped, the style
    /// index, colour and size values at 3, 4 and 5 (x as filler) and the
    /// third at 6.
    pub(crate) fn lanes(&self) -> super::SlotLanes {
        scatter_lanes(
            [&self.x, &self.y],
            self.style_map_bg.is_some(),
            [self.style_index, self.color_value, self.size_value],
            self.third,
        )
        .with_segments(self.style_map_bg.is_some(), self.segments)
    }
}

/// The parameters of a highlight draw (#651): `HighlightRows` in
/// `common/highlight_rows.wgsl`, 64 bytes. Lane bases by the shader's
/// `HIGHLIGHT_BASE_*`; a column the series does not read takes the x
/// column's base.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct HighlightRowsGpu {
    pub bases: [u32; 12],
    /// `[rows in the set, rows the series draws, 0, 0]`.
    pub counts: [u32; 4],
}

const _: () = assert!(std::mem::size_of::<HighlightRowsGpu>() == 64);

/// What the vector export's emit (#752) reads to write a highlighted row
/// set (#651), beside the highlight's draw: the ring's or outline's style
/// as a plain style group (the draw's group 1 is the highlight layout),
/// the row set's `u32` lane base in the pool and the rows the series draws
/// (`EMIT_ROWS` in `common/vector_emit.wgsl`). A handle to the draw's own
/// style buffer and two scalars: nothing per row.
#[derive(Clone)]
pub struct HighlightEmit {
    pub style_bg: wgpu::BindGroup,
    pub rows: u32,
    pub drawn: u32,
}

/// The lane base index of each column a highlight entry reads.
pub(crate) const HIGHLIGHT_BASE_ROWS: usize = 0;
pub(crate) const HIGHLIGHT_BASE_X: usize = 1;
pub(crate) const HIGHLIGHT_BASE_Y: usize = 2;
pub(crate) const HIGHLIGHT_BASE_THIRD: usize = 3;
pub(crate) const HIGHLIGHT_BASE_STYLE_INDEX: usize = 4;
pub(crate) const HIGHLIGHT_BASE_COLOR: usize = 5;
pub(crate) const HIGHLIGHT_BASE_SIZE: usize = 6;
pub(crate) const HIGHLIGHT_BASE_X_SEGMENT: usize = 7;
pub(crate) const HIGHLIGHT_BASE_Y_SEGMENT: usize = 8;

/// The group 1 layout of a highlight entry (#651): the style at binding 0,
/// as the style layout has it, the pool at 1 and the
/// [`HighlightRowsGpu`] at 2. wgpu keeps one layout per set of entries, so
/// every call returns a layout the highlight bind groups are compatible
/// with.
pub(crate) fn create_highlight_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let uniform = |binding: u32, visibility: wgpu::ShaderStages| wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    crate::gpu_compile::bind_group_layout(
        device,
        &wgpu::BindGroupLayoutDescriptor {
            label: Some("figgy highlighted rows bgl"),
            entries: &[
                uniform(
                    0,
                    wgpu::ShaderStages::VERTEX_FRAGMENT | wgpu::ShaderStages::COMPUTE,
                ),
                // The monotonic stroke (#999) reads the envelope in its
                // fragment entry too.
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                uniform(2, wgpu::ShaderStages::VERTEX_FRAGMENT),
            ],
        },
    )
}

/// The uniform buffer of one highlight draw's [`HighlightRowsGpu`].
pub(crate) fn create_highlight_params_buffer(
    device: &wgpu::Device,
    params: &HighlightRowsGpu,
) -> wgpu::Buffer {
    // gpu-alloc: caller
    // As the ring's style uniform, one small buffer per highlighted series.
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("figgy highlighted rows uniform"),
        contents: bytemuck::bytes_of(params),
        usage: wgpu::BufferUsages::UNIFORM,
    })
}

/// A highlight draw's group 1: `style` (a style uniform buffer), the pool
/// and `params` (a [`HighlightRowsGpu`] uniform buffer).
pub(crate) fn create_highlight_bind_group(
    device: &wgpu::Device,
    style: &wgpu::Buffer,
    pool: &wgpu::Buffer,
    params: &wgpu::Buffer,
) -> wgpu::BindGroup {
    let layout = create_highlight_bind_group_layout(device);
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("figgy highlighted rows bg"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: style.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: pool.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: params.as_entire_binding(),
            },
        ],
    })
}

/// A highlight ring pipeline (#651) over `bgls` (group 1 the highlight
/// layout) with `(vertex entry, fragment entry, label)`: slot 0 the unit
/// quad, nothing else, since every column is read from the pool. With
/// `three_d`, a 3D chart's live slot, as the 3D picked ring.
pub(crate) fn create_highlight_ring_pipeline(
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    shader: &wgpu::ShaderModule,
    bgls: &[Option<&wgpu::BindGroupLayout>],
    target_format: wgpu::TextureFormat,
    sample_count: u32,
    (vs_entry, fs_entry, label): (&str, &str, &str),
    three_d: Option<View3dPass>,
) -> wgpu::RenderPipeline {
    let layout = RenderPipelineSpec::layout(device, label, bgls);
    let buffers = [Some(wgpu::VertexBufferLayout {
        array_stride: QUAD_VERTEX_STRIDE,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &SCATTER_ATTRIBUTES[0],
    })];
    point_spec(
        label,
        &layout,
        shader,
        (vs_entry, fs_entry),
        &buffers,
        target_format,
        sample_count,
        three_d,
    )
    .create(device, cache)
}

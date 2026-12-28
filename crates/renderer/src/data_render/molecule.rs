//! Molecules on a 3D chart (#560): atoms as sphere impostors and bonds as
//! cylinder impostors, ray-cast in the fragment stage, with the depth of
//! the hit written so they cut through each other and every other 3D
//! series exactly.
//!
//! One small module, assembled from the shared fragments (`assembled!`):
//! the transform, style, the basic or full axis fragments, the projection
//! the 3D placement calls, the colour ramp, the material and the 3D
//! projection, then `molecule/molecule_input.wgsl` and
//! `molecule/molecule_entry.wgsl`. No field, contour, polar, probability or
//! axis-break code is reachable from the basic set; there are no arrays and
//! no compute work. One draw issues a series' atoms and bonds (the instance
//! range picks the impostor), and representation, colour mode and scales
//! are uniform data ([`MoleculeParamsGpu`]), so there is one pipeline per
//! pass whatever the style: two in all ([`MoleculePass`]), created only
//! when a 3D panel draws a molecule.
//!
//! No vertex buffers: group 2 binds the whole column pool, the colour stops
//! and the params, which carry the lane bases. Nothing per atom or bond is
//! stored.

use super::RenderPipelineSpec;

/// The molecule module: sphere and cylinder impostors.
pub const MOLECULE_SHADER_BY_SET: crate::shader_assembly::AssembledBySet =
    // Left out without `molecule` (#620).
    if cfg!(feature = "molecule") {
            crate::shader_assembly::assembled_by_set!(
                "data_render/common/transform.wgsl",
                "data_render/common/style.wgsl",
                set,
                "data_render/common/projection.wgsl",
                "data_render/common/sample_validity.wgsl",
                "data_render/common/ramp.wgsl",
                "data_render/common/material.wgsl",
                "data_render/common/project_3d.wgsl",
                "data_render/common/view_depth.wgsl",
                "data_render/common/depth_cue.wgsl",
                "data_render/molecule/molecule_element.wgsl",
                "data_render/molecule/molecule_shared.wgsl",
                "data_render/common/column_lanes.wgsl",
                "data_render/molecule/molecule_input.wgsl",
                "data_render/molecule/molecule_entry.wgsl",
            )
        } else {
            crate::shader_assembly::AssembledBySet::COMPILED_OUT
        };

/// The full assembly of [`MOLECULE_SHADER_BY_SET`].
#[cfg(any(test, feature = "test-internals"))]
pub const MOLECULE_SHADER: crate::shader_assembly::Assembled = MOLECULE_SHADER_BY_SET.mercator;

/// Vertices per quad, an atom's or a bond slot's: two triangles.
pub const MOLECULE_QUAD_VERTICES: u32 = 6;

/// Quads per draw: the quads of a draw are not instanced (a software
/// rasterizer pays a fixed cost per instance, #560); quad `q` is vertex
/// `6 (q % MOLECULE_DRAW_QUADS)` of the draw whose instance index is
/// `q / MOLECULE_DRAW_QUADS`, so a vertex index stays below 2^32 and every
/// quad of a longer range is drawn by the next draw. Twin:
/// `molecule_entry.wgsl::MOLECULE_DRAW_QUADS`.
pub const MOLECULE_DRAW_QUADS: u32 = 1 << 28;

/// The draws of quads `quads`: each one's vertex range and instance (the
/// chunk of [`MOLECULE_DRAW_QUADS`] quads it lies in).
pub fn molecule_draws(
    quads: std::ops::Range<u32>,
) -> impl Iterator<Item = (std::ops::Range<u32>, u32)> {
    chunked_draws(quads, MOLECULE_DRAW_QUADS, MOLECULE_QUAD_VERTICES)
}

/// The draws of items `items` (a molecule's quads, a cartoon's residues,
/// #562), each item `item_vertices` synthetic vertices and each draw at
/// most `per_draw` items: each draw's vertex range and instance index (the
/// chunk of `per_draw` items it lies in). Item `q` is vertex
/// `item_vertices (q % per_draw)` of the draw whose instance index is
/// `q / per_draw`, so a vertex index stays below 2^32 when
/// `per_draw * item_vertices` does, and every item of a longer range is
/// drawn by a later draw: no count limit (rule 10).
pub fn chunked_draws(
    items: std::ops::Range<u32>,
    per_draw: u32,
    item_vertices: u32,
) -> impl Iterator<Item = (std::ops::Range<u32>, u32)> {
    let chunk = u64::from(per_draw.max(1));
    let (start, end) = (u64::from(items.start), u64::from(items.end));
    (start / chunk..end.div_ceil(chunk)).filter_map(move |k| {
        let first = start.max(k * chunk) - k * chunk;
        let last = end.min((k + 1) * chunk) - k * chunk;
        let vertices = |q: u64| u32::try_from(q * u64::from(item_vertices)).ok();
        Some((vertices(first)?..vertices(last)?, u32::try_from(k).ok()?))
            .filter(|(range, _)| !range.is_empty())
    })
}

/// Bond slots per bond with an order column: a bond of order `k` draws
/// its first `k`.
pub const MOLECULE_ORDER_SLOTS: u32 = 3;

/// `MoleculeParamsGpu::flags` bits, twins of `molecule_input.wgsl`.
pub const MOLECULE_FLAG_RADIUS: u32 = 1;
pub const MOLECULE_FLAG_CHAIN: u32 = 2;
pub const MOLECULE_FLAG_RESIDUE: u32 = 4;
pub const MOLECULE_FLAG_VALUE: u32 = 8;
pub const MOLECULE_FLAG_ORDER: u32 = 16;
pub const MOLECULE_FLAG_LOG_Z: u32 = 32;

/// `MoleculeParamsGpu::color_mode`, twins of `molecule_input.wgsl`.
pub const MOLECULE_COLOR_ELEMENT: u32 = 0;
pub const MOLECULE_COLOR_CHAIN: u32 = 1;
pub const MOLECULE_COLOR_RESIDUE: u32 = 2;
pub const MOLECULE_COLOR_VALUE: u32 = 3;
pub const MOLECULE_COLOR_UNIFORM: u32 = 4;

/// The representation code in `MoleculeParamsGpu::look.x`.
pub const MOLECULE_BALL_AND_STICK: f32 = 0.0;
pub const MOLECULE_SPACEFILL: f32 = 1.0;
pub const MOLECULE_LICORICE: f32 = 2.0;

/// GPU twin: `molecule/molecule_input.wgsl::MoleculeParams`.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct MoleculeParamsGpu {
    pub x_base: u32,
    pub y_base: u32,
    pub z_base: u32,
    pub element_base: u32,
    pub radius_base: u32,
    pub chain_base: u32,
    pub residue_base: u32,
    pub value_base: u32,
    pub from_base: u32,
    pub to_base: u32,
    pub order_base: u32,
    pub atom_count: u32,
    pub bond_count: u32,
    pub flags: u32,
    pub color_mode: u32,
    pub stop_count: u32,
    pub atom_scale: f32,
    pub bond_radius: f32,
    pub radius_to_box: f32,
    pub bond_slots: u32,
    pub z_min: [f32; 2],
    pub z_max: [f32; 2],
    pub uniform_color: [f32; 4],
    pub nan_color: [f32; 4],
    pub eye_pos: [f32; 4],
    pub right: [f32; 4],
    pub up: [f32; 4],
    /// (representation, emphasis brightness, 0, 0).
    pub look: [f32; 4],
    pub material: [f32; 8],
}

const _: () = assert!(std::mem::size_of::<MoleculeParamsGpu>() == 224);

/// Box-space units per data unit on `bottom_x` of a 3D panel: the box's x
/// extent over the axis' span (molecule axes are linear,
/// `MoleculeAxisScale`); 0 for a degenerate axis.
pub fn molecule_radius_to_box(config: &crate::Config) -> f32 {
    let Some(view) = config.view_3d() else {
        return 0.0;
    };
    let (lo, hi) = config.bottom_x.data_range();
    let span = (hi - lo).abs();
    if span > 0.0 && span.is_finite() {
        (2.0 * view.half_extents()[0] / span) as f32
    } else {
        0.0
    }
}

/// The eye in box space and the screen's right and up directions, the
/// camera of `view` (`View3d::camera`): an orthographic eye is a
/// direction (`w` 0), a perspective one a point `distance` along it.
pub fn molecule_camera(view: &model::view3d::View3d) -> ([f32; 4], [f32; 4], [f32; 4]) {
    let d = view.eye_direction();
    let a = view.azimuth_degrees.to_radians();
    let r = [-a.sin(), a.cos(), 0.0];
    // u = r × (−d), as `View3d::screen_axes`.
    let u = [
        -(r[1] * d[2] - r[2] * d[1]),
        -(r[2] * d[0] - r[0] * d[2]),
        -(r[0] * d[1] - r[1] * d[0]),
    ];
    let perspective = view.projection == model::view3d::Projection3d::Perspective;
    let eye = if perspective {
        [
            (d[0] * view.distance) as f32,
            (d[1] * view.distance) as f32,
            (d[2] * view.distance) as f32,
            1.0,
        ]
    } else {
        [d[0] as f32, d[1] as f32, d[2] as f32, 0.0]
    };
    (
        eye,
        [r[0] as f32, r[1] as f32, r[2] as f32, 0.0],
        [u[0] as f32, u[1] as f32, u[2] as f32, 0.0],
    )
}

/// Which molecule pipeline: the series' atoms and bonds in the panel
/// composite (depth tested, the hit's depth written), and the picked atom
/// or bond in the frame's live highlight slot (no depth).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum MoleculePass {
    Draw,
    Picked,
}

// `TargetPipelines::molecule` has `ALL.len()` slots indexed by
// `pass as usize`: the last discriminant is the last slot.
const _: () = assert!(MoleculePass::Picked as usize + 1 == MoleculePass::ALL.len());

impl MoleculePass {
    pub const ALL: [Self; 2] = [Self::Draw, Self::Picked];

    /// Whether the pass draws into the live highlight slot.
    pub fn live(self) -> bool {
        self == Self::Picked
    }

    /// The vertex and fragment entry points.
    pub fn entries(self) -> (&'static str, &'static str) {
        match self {
            Self::Draw => ("vs_molecule", "fs_molecule"),
            Self::Picked => ("vs_molecule_live", "fs_molecule_live"),
        }
    }

    /// The pipeline label, which the browser's compile queue tracks.
    pub fn label(self) -> &'static str {
        match self {
            Self::Draw => "figgy molecule pipeline",
            Self::Picked => "figgy molecule picked pipeline",
        }
    }

    /// The module label.
    pub fn module_label(self) -> &'static str {
        "figgy molecule shader"
    }

    /// The module source for `set`.
    pub fn source(self, set: crate::shader_assembly::AssemblySet) -> String {
        MOLECULE_SHADER_BY_SET.of(set).source()
    }
}

/// Group 2 of the molecule module and of the cartoon module (#562): the
/// column pool, the colour stops and the params.
pub fn create_molecule_data_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let visibility = wgpu::ShaderStages::VERTEX_FRAGMENT;
    let buffer = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    let storage = wgpu::BufferBindingType::Storage { read_only: true };
    crate::gpu_compile::bind_group_layout(
        device,
        &wgpu::BindGroupLayoutDescriptor {
            label: Some("figgy molecule data bgl"),
            entries: &[
                buffer(0, storage),
                buffer(1, storage),
                buffer(2, wgpu::BufferBindingType::Uniform),
            ],
        },
    )
}

/// One molecule pipeline over the transform (0), style (1), molecule data
/// (2) and camera (3, `create_surface_data_bind_group_layout`) groups.
#[allow(clippy::too_many_arguments)]
pub(crate) fn create_molecule_pipeline(
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    shader: &wgpu::ShaderModule,
    bgls: [&wgpu::BindGroupLayout; 4],
    target_format: wgpu::TextureFormat,
    sample_count: u32,
    pass: MoleculePass,
) -> wgpu::RenderPipeline {
    let view_pass = if pass.live() {
        super::View3dPass::Live
    } else {
        super::View3dPass::Draw
    };
    let [transform, style, data, camera] = bgls;
    let layout = RenderPipelineSpec::layout(
        device,
        "figgy molecule layout",
        &[Some(transform), Some(style), Some(data), Some(camera)],
    );
    RenderPipelineSpec {
        label: pass.label(),
        layout: &layout,
        shader,
        entries: pass.entries(),
        buffers: &[],
        topology: wgpu::PrimitiveTopology::TriangleList,
        depth_stencil: view_pass.depth_stencil(),
        multisample: view_pass.multisample(sample_count),
        target: view_pass.color_target(target_format),
    }
    .create(device, cache)
}

/// One molecule series' group 2 and the charge of its buffers.
pub struct MoleculeDataBindGroup {
    pub bind_group: wgpu::BindGroup,
    pub charge: crate::gpu_memory::SharedCharge,
}

/// Bind the pool, the colour stops (non-empty) and the params: a
/// [`MoleculeParamsGpu`], or a cartoon's `CartoonParamsGpu` (#562), which
/// shares this layout.
pub fn create_molecule_data_bind_group(
    device: &wgpu::Device,
    ledger: &std::sync::Arc<crate::gpu_memory::GpuLedger>,
    layout: &wgpu::BindGroupLayout,
    pool_buffer: &wgpu::Buffer,
    stops: &[[f32; 4]],
    params: &[u8],
) -> crate::Result<MoleculeDataBindGroup> {
    use crate::gpu_memory::{ChargeTally, charged_buffer_init};
    let tally = ChargeTally::new();
    let stop_buf = charged_buffer_init(
        &tally,
        device,
        &wgpu::util::BufferInitDescriptor {
            label: Some("figgy molecule colourmap stops"),
            contents: bytemuck::cast_slice(stops),
            usage: wgpu::BufferUsages::STORAGE,
        },
    )?;
    let param_buf = charged_buffer_init(
        &tally,
        device,
        &wgpu::util::BufferInitDescriptor {
            label: Some("figgy molecule params"),
            contents: params,
            usage: wgpu::BufferUsages::UNIFORM,
        },
    )?;
    let charge = crate::gpu_memory::shared_charge(
        tally,
        ledger,
        crate::gpu_memory::GpuResourceKind::FieldTable,
    );
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("figgy molecule data bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: pool_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: stop_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: param_buf.as_entire_binding(),
            },
        ],
    });
    Ok(MoleculeDataBindGroup { bind_group, charge })
}

/// One molecule series' draw in the panel composite: its atoms and, unless
/// spacefill, its bond slots, one quad each ([`molecule_draws`]), with
/// group 2 the series' data and group 3 the panel's camera. Owned clones (wgpu handles
/// are shared), so a frame token holds the layer as it is.
#[derive(Clone)]
pub struct ColumnMoleculeLayer {
    pub pipeline: wgpu::RenderPipeline,
    pub transform_bg: wgpu::BindGroup,
    pub style_bg: wgpu::BindGroup,
    pub data_bg: wgpu::BindGroup,
    /// Keeps the group-2 buffers' charge alive while the layer can draw.
    #[allow(dead_code)]
    pub charge: crate::gpu_memory::SharedCharge,
    /// The quads: the atoms, then the bond slots.
    pub quads: u32,
    pub view3d: super::surface_mesh::View3dBinding,
}

/// The picked atom or bond of a molecule series in the frame's live
/// highlight slot: the quad of the picked atom, or the slots of the picked
/// bond, through the live pipeline.
#[derive(Clone)]
pub struct ColumnMoleculePickedLayer {
    pub pipeline: wgpu::RenderPipeline,
    pub transform_bg: wgpu::BindGroup,
    pub style_bg: wgpu::BindGroup,
    pub data_bg: wgpu::BindGroup,
    /// Keeps the group-2 buffers' charge alive while the layer can draw.
    #[allow(dead_code)]
    pub charge: crate::gpu_memory::SharedCharge,
    pub quads: std::ops::Range<u32>,
    pub view3d: super::surface_mesh::View3dBinding,
}

/// Issue a molecule layer, or a picked atom or bond in the live highlight
/// slot: the draws of quads `quads` through `pipeline`.
fn issue(
    pass: &mut wgpu::RenderPass<'_>,
    pipeline: &wgpu::RenderPipeline,
    groups: [&wgpu::BindGroup; 4],
    quads: std::ops::Range<u32>,
) {
    issue_chunked(pass, pipeline, groups, molecule_draws(quads));
}

/// Issue the draws `draws` (from [`chunked_draws`]) through `pipeline` with
/// the four groups `groups`: the molecule's and the cartoon's (#562).
pub(crate) fn issue_chunked(
    pass: &mut wgpu::RenderPass<'_>,
    pipeline: &wgpu::RenderPipeline,
    groups: [&wgpu::BindGroup; 4],
    draws: impl Iterator<Item = (std::ops::Range<u32>, u32)>,
) {
    let mut draws = draws.peekable();
    if draws.peek().is_none() {
        return;
    }
    pass.set_pipeline(pipeline);
    for (index, group) in groups.into_iter().enumerate() {
        pass.set_bind_group(index as u32, group, &[]);
    }
    for (vertices, chunk) in draws {
        pass.draw(vertices, chunk..chunk + 1);
    }
}

/// Issue a molecule layer: its atoms and bonds.
pub(crate) fn issue_molecule_layer(pass: &mut wgpu::RenderPass<'_>, layer: &ColumnMoleculeLayer) {
    issue(
        pass,
        &layer.pipeline,
        [
            &layer.transform_bg,
            &layer.style_bg,
            &layer.data_bg,
            &layer.view3d.bind_group,
        ],
        0..layer.quads,
    );
}

/// Issue a picked atom or bond in the live highlight slot.
pub(crate) fn issue_molecule_picked(
    pass: &mut wgpu::RenderPass<'_>,
    layer: &ColumnMoleculePickedLayer,
) {
    issue(
        pass,
        &layer.pipeline,
        [
            &layer.transform_bg,
            &layer.style_bg,
            &layer.data_bg,
            &layer.view3d.bind_group,
        ],
        layer.quads.clone(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only the fragments the issue allows, in the vector modules' order,
    /// and no field, contour, polar or probability code in the basic set.
    #[test]
    fn the_impostor_module_reaches_only_its_fragments() {
        use crate::shader_assembly::AssemblySet;
        for module in [MOLECULE_SHADER_BY_SET] {
            let basic = module.of(AssemblySet::Basic);
            for fragment in basic.fragments {
                assert!(
                    !fragment.contains("field")
                        && !fragment.contains("contour")
                        && !fragment.ends_with("/polar.wgsl")
                        && !fragment.ends_with("/probability.wgsl")
                        && !fragment.ends_with("/mercator.wgsl")
                        && !fragment.ends_with("/axis_cuts.wgsl"),
                    "{fragment}"
                );
            }
            assert!(!basic.source().contains("array<f32, "), "no private arrays");
            assert!(!basic.source().contains("@compute"), "no compute work");
        }
    }

    /// The browser's on-demand table names the passes by their labels.
    #[test]
    fn the_pass_labels_are_distinct() {
        let mut labels: Vec<&str> = MoleculePass::ALL.iter().map(|p| p.label()).collect();
        labels.sort_unstable();
        labels.dedup();
        assert_eq!(labels.len(), MoleculePass::ALL.len());
    }

    #[test]
    fn the_passes_name_their_entries() {
        // Reads modules that a build without every series kind leaves
        // out (#620).
        if !crate::shader_assembly::EVERY_MODULE_COMPILED {
            return;
        }
        let source = MOLECULE_SHADER.source();
        for pass in MoleculePass::ALL {
            let (vs, fs) = pass.entries();
            assert!(source.contains(&format!("fn {vs}(")), "{vs}");
            assert!(source.contains(&format!("fn {fs}(")), "{fs}");
        }
    }

    /// Every quad of a range is drawn once, in draws whose vertex indices
    /// stay below 2^32: no count limit (CLAUDE.md rule 10).
    #[test]
    fn the_draws_cover_every_quad_once() {
        let check = |quads: std::ops::Range<u32>| {
            let mut next = u64::from(quads.start);
            for (vertices, chunk) in molecule_draws(quads.clone()) {
                assert_eq!(vertices.start % MOLECULE_QUAD_VERTICES, 0);
                assert_eq!(vertices.end % MOLECULE_QUAD_VERTICES, 0);
                let first = u64::from(chunk) * u64::from(MOLECULE_DRAW_QUADS)
                    + u64::from(vertices.start / MOLECULE_QUAD_VERTICES);
                assert_eq!(first, next, "{quads:?}");
                next = u64::from(chunk) * u64::from(MOLECULE_DRAW_QUADS)
                    + u64::from(vertices.end / MOLECULE_QUAD_VERTICES);
            }
            assert_eq!(next, u64::from(quads.end), "{quads:?}");
        };
        let k = MOLECULE_DRAW_QUADS;
        for quads in [
            0..0,
            0..1,
            5..6,
            0..k,
            0..k + 1,
            k - 1..k + 2,
            3..3 * k + 7,
            0..u32::MAX,
            u32::MAX - 1..u32::MAX,
        ] {
            check(quads);
        }
        assert_eq!(molecule_draws(0..0).count(), 0);
        assert_eq!(molecule_draws(0..u32::MAX).count(), 16);
    }

    /// The camera's eye and screen axes are those `View3d::view_matrix`
    /// projects with: the right axis runs along +x on screen and the eye
    /// direction projects to the box centre.
    #[test]
    fn the_camera_axes_match_the_view() {
        let view = model::view3d::View3d::default();
        let (eye, right, up) = molecule_camera(&view);
        let dot = |a: [f32; 4], b: [f32; 4]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        assert!(dot(eye, right).abs() < 1e-5);
        assert!(dot(eye, up).abs() < 1e-5);
        assert!(dot(right, up).abs() < 1e-5);
        assert!(up[2] > 0.0, "up leans up: {up:?}");
    }
}

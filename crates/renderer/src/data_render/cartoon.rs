//! Cartoons on a 3D chart (#562): the residue trace of proteins and
//! nucleic acids drawn as a coil tube, helix ribbons or cylinders, strand
//! arrows and a nucleic-acid tube, built in the vertex shader from the
//! trace in the column pool on every draw.
//!
//! One small module, assembled from the shared fragments (`assembled!`):
//! the transform, style, the basic or full axis fragments, the projection
//! the 3D placement calls, the colour ramp, the material and the 3D
//! projection, then `molecule/molecule_shared.wgsl` (shared with the
//! molecule module), `cartoon/cartoon_input.wgsl` and
//! `cartoon/cartoon_entry.wgsl`. No field, contour, polar, probability or
//! axis-break code is reachable from the basic set; there are no arrays and
//! no compute work. The cross-section is a branch on each residue's code,
//! and style and colour mode are uniform data ([`CartoonParamsGpu`]), so
//! there is one pipeline per pass whatever the style: two in all
//! ([`CartoonPass`]), created only when a 3D panel draws a cartoon.
//!
//! No vertex buffer and no instancing: [`CARTOON_RESIDUE_VERTICES`]
//! synthetic vertices per residue, drawn through a fixed index buffer
//! ([`create_cartoon_index_buffer`]: the topology of the cross-section grid
//! of [`CARTOON_DRAW_RESIDUES`] residues, the same for every trace, so each
//! vertex is shaded once) in draws of that many residues ([`cartoon_draws`];
//! no count limit). Group 2 is the molecule's data layout (the whole column
//! pool, the colour stops and the params). Nothing per residue or vertex is
//! stored.

use super::RenderPipelineSpec;

/// The cartoon module.
pub const CARTOON_SHADER_BY_SET: crate::shader_assembly::AssembledBySet =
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
                "data_render/molecule/molecule_shared.wgsl",
                "data_render/common/column_lanes.wgsl",
                "data_render/cartoon/cartoon_input.wgsl",
                "data_render/cartoon/cartoon_entry.wgsl",
            )
        } else {
            crate::shader_assembly::AssembledBySet::COMPILED_OUT
        };

/// The full assembly of [`CARTOON_SHADER_BY_SET`].
#[cfg(any(test, feature = "test-internals"))]
pub const CARTOON_SHADER: crate::shader_assembly::Assembled = CARTOON_SHADER_BY_SET.mercator;

/// Vertices around a cross-section. Twin: `cartoon_entry.wgsl`.
pub const CARTOON_RING: u32 = 12;
/// A residue's own segments along the trace (`CARTOON_SEGMENTS + 1` own
/// rings from `t = -1/2` to `+1/2`). Twin: `cartoon_entry.wgsl`.
pub const CARTOON_SEGMENTS: u32 = 8;
/// Bands of quads per residue: the joining band, its own segments and the
/// closing band. Twin: `cartoon_entry.wgsl`.
pub const CARTOON_BANDS: u32 = CARTOON_SEGMENTS + 2;
/// Ring slots per residue: the previous residue's last ring, its own rings
/// (the first and the last twice: once in the joining or closing band, once
/// in its own bands) and the end ring.
pub const CARTOON_SLOTS: u32 = CARTOON_SEGMENTS + 5;
/// Synthetic vertices per residue: its ring slots times the ring. Twin:
/// `cartoon_entry.wgsl`.
pub const CARTOON_RESIDUE_VERTICES: u32 = CARTOON_SLOTS * CARTOON_RING;
/// Indices per residue: its bands of quads around, two triangles each.
pub const CARTOON_RESIDUE_INDICES: u32 = CARTOON_BANDS * CARTOON_RING * 6;
/// Residues per draw: as many as 16-bit vertex indices reach. Twin:
/// `cartoon_entry.wgsl`.
pub const CARTOON_DRAW_RESIDUES: u32 = (u16::MAX as u32 + 1) / CARTOON_RESIDUE_VERTICES;

const _: () = assert!(CARTOON_DRAW_RESIDUES * CARTOON_RESIDUE_VERTICES <= u16::MAX as u32 + 1);

/// The draws of residues `residues`: each one's index range and instance
/// (the chunk of [`CARTOON_DRAW_RESIDUES`] residues it lies in), in the
/// index buffer's first part, or its second at the thin level.
pub fn cartoon_draws(
    residues: std::ops::Range<u32>,
    thin: bool,
) -> impl Iterator<Item = (std::ops::Range<u32>, u32)> {
    let (per, base) = if thin {
        (
            CARTOON_THIN_INDICES,
            CARTOON_DRAW_RESIDUES * CARTOON_RESIDUE_INDICES,
        )
    } else {
        (CARTOON_RESIDUE_INDICES, 0)
    };
    super::molecule::chunked_draws(residues, CARTOON_DRAW_RESIDUES, per)
        .map(move |(range, chunk)| (range.start + base..range.end + base, chunk))
}

/// The vertex index of index `k` of the thin level's grid: residue
/// `k / 12`, then its quad (the first own ring to the middle one, or the
/// middle one to the last) and corner, as
/// [`cartoon_index`]'s quads with two vertices around.
pub fn cartoon_thin_index(k: u32) -> u32 {
    let residue = k / CARTOON_THIN_INDICES;
    let w = k % CARTOON_THIN_INDICES;
    let quad = w / 6;
    let corner = w % 6;
    let next_sample = u32::from(matches!(corner, 1 | 2 | 4));
    let side = u32::from(matches!(corner, 2 | 4 | 5));
    residue * CARTOON_RESIDUE_VERTICES + 2 * (quad + next_sample) + side
}

/// The vertex index of index `k` of the grid: residue
/// `k / CARTOON_RESIDUE_INDICES`, then its band, its quad around and its
/// corner. A band joins two ring slots (band 0 slots 0 and 1, own band `b`
/// slots `b + 1` and `b + 2`, the closing band slots `S + 3` and `S + 4`); a quad's two triangles are (0,0) (1,0) (1,1) and (0,0) (1,1)
/// (0,1) as (next slot, next around).
pub fn cartoon_index(k: u32) -> u32 {
    let residue = k / CARTOON_RESIDUE_INDICES;
    let w = k % CARTOON_RESIDUE_INDICES;
    let band = w / (CARTOON_RING * 6);
    let quad = (w / 6) % CARTOON_RING;
    let corner = w % 6;
    let next_slot = matches!(corner, 1 | 2 | 4);
    let next_around = matches!(corner, 2 | 4 | 5);
    let first = match band {
        0 => 0,
        b if b == CARTOON_BANDS - 1 => CARTOON_SEGMENTS + 3,
        own => own + 1,
    };
    let slot = first + u32::from(next_slot);
    let around = (quad + u32::from(next_around)) % CARTOON_RING;
    residue * CARTOON_RESIDUE_VERTICES + slot * CARTOON_RING + around
}

/// The index buffer of one draw's grid, [`CARTOON_DRAW_RESIDUES`] residues
/// of [`CARTOON_RESIDUE_INDICES`] 16-bit indices, then as many of the thin
/// level's [`CARTOON_THIN_INDICES`] (about 0.6 MB in all), written
/// straight into mapped memory. Created with the cartoon pipelines; the
/// same for every trace. `None` when the mapping fails (a lost device),
/// which the layer reports.
pub fn create_cartoon_index_buffer(device: &wgpu::Device) -> Option<wgpu::Buffer> {
    let full = CARTOON_DRAW_RESIDUES * CARTOON_RESIDUE_INDICES;
    let count = full + CARTOON_DRAW_RESIDUES * CARTOON_THIN_INDICES;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("figgy cartoon grid indices"),
        size: u64::from(count) * 2,
        usage: wgpu::BufferUsages::INDEX,
        mapped_at_creation: true,
    });
    {
        let mut view = buffer.slice(..).get_mapped_range_mut().ok()?;
        let mut bytes = view.slice(..);
        for k in 0..count {
            let at = 2 * k as usize;
            // Below 2^16 by `CARTOON_DRAW_RESIDUES`.
            let index = if k < full {
                cartoon_index(k)
            } else {
                cartoon_thin_index(k - full)
            } as u16;
            bytes
                .slice(at..at + 2)
                .copy_from_slice(&index.to_le_bytes());
        }
    }
    buffer.unmap();
    Some(buffer)
}

/// `CartoonParamsGpu::flags` bits, twins of `cartoon_input.wgsl`.
pub const CARTOON_FLAG_CHAIN: u32 = 1;
pub const CARTOON_FLAG_RESIDUE: u32 = 2;
pub const CARTOON_FLAG_VALUE: u32 = 4;
pub const CARTOON_FLAG_LOG_Z: u32 = 8;
/// The thin level of detail: each residue two quads of a band across the
/// view (`cartoon_entry.wgsl`), set when [`cartoon_is_thin`].
pub const CARTOON_FLAG_THIN: u32 = 16;

/// Below this many output pixels for the widest section, a cartoon is
/// drawn at the thin level: its full sections would cover no more pixels
/// than the band does, at sixteen times the triangles (#562).
pub const CARTOON_THIN_PX: f64 = 2.0;

/// Indices and vertices per residue at the thin level: two quads through
/// its first, middle and last own rings, two vertices each (the first 6
/// of the residue's
/// [`CARTOON_RESIDUE_VERTICES`]).
pub const CARTOON_THIN_INDICES: u32 = 12;
pub const CARTOON_THIN_VERTICES: u32 = 6;

const _: () = assert!(CARTOON_THIN_VERTICES <= CARTOON_RESIDUE_VERTICES);

/// Whether `config`'s cartoon of widest section `widest` (data units on
/// `bottom_x`) is drawn at the thin level: the section spans fewer than
/// [`CARTOON_THIN_PX`] output pixels at `scale` (the display scale), by the
/// camera's pixels per box half-diagonal, as `view3d_gpu` measures it. A
/// display parameter (rule 1): it chooses how the given trace looks.
pub fn cartoon_is_thin(config: &crate::Config, widest: f64, scale: f64) -> bool {
    let box_per_unit = f64::from(super::molecule::molecule_radius_to_box(config));
    let (Some(c), Some(k)) = (
        config.project_3d([0.5, 0.5, 0.5]),
        config.project_3d([1.0, 1.0, 1.0]),
    ) else {
        return false;
    };
    let pixels = (k[0] - c[0]).hypot(k[1] - c[1]).max(1.0) * scale;
    widest * box_per_unit * pixels < CARTOON_THIN_PX
}

/// `CartoonParamsGpu::color_mode`, twins of `cartoon_input.wgsl`.
pub const CARTOON_COLOR_STRUCTURE: u32 = 0;
pub const CARTOON_COLOR_CHAIN: u32 = 1;
pub const CARTOON_COLOR_RESIDUE: u32 = 2;
pub const CARTOON_COLOR_VALUE: u32 = 3;
pub const CARTOON_COLOR_UNIFORM: u32 = 4;

/// `CartoonParamsGpu::helix`, twins of `cartoon_input.wgsl`.
pub const CARTOON_HELIX_RIBBON: u32 = 0;
pub const CARTOON_HELIX_CYLINDER: u32 = 1;

/// GPU twin: `cartoon/cartoon_input.wgsl::CartoonParams`.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CartoonParamsGpu {
    pub x_base: u32,
    pub y_base: u32,
    pub z_base: u32,
    pub structure_base: u32,
    pub chain_base: u32,
    pub residue_base: u32,
    pub value_base: u32,
    pub residue_count: u32,
    pub flags: u32,
    pub color_mode: u32,
    pub stop_count: u32,
    pub helix: u32,
    pub radius_to_box: f32,
    pub pad: [f32; 3],
    pub z_min: [f32; 2],
    pub z_max: [f32; 2],
    pub uniform_color: [f32; 4],
    pub nan_color: [f32; 4],
    pub eye_pos: [f32; 4],
    /// (tube radius, ribbon half width, ribbon half thickness, arrowhead
    /// half width), data units.
    pub sizes: [f32; 4],
    /// (helix cylinder radius, nucleic tube radius, emphasis brightness, 0).
    pub sizes2: [f32; 4],
    pub material: [f32; 8],
}

const _: () = assert!(std::mem::size_of::<CartoonParamsGpu>() == 192);

/// Which cartoon pipeline: the series' residues in the panel composite
/// (depth tested), and the picked residue in the frame's live highlight
/// slot (no depth).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum CartoonPass {
    Draw,
    Picked,
}

// `TargetPipelines::cartoon` has `ALL.len()` slots indexed by
// `pass as usize`: the last discriminant is the last slot.
const _: () = assert!(CartoonPass::Picked as usize + 1 == CartoonPass::ALL.len());

impl CartoonPass {
    pub const ALL: [Self; 2] = [Self::Draw, Self::Picked];

    /// Whether the pass draws into the live highlight slot.
    pub fn live(self) -> bool {
        self == Self::Picked
    }

    /// The vertex and fragment entry points.
    pub fn entries(self) -> (&'static str, &'static str) {
        match self {
            Self::Draw => ("vs_cartoon", "fs_cartoon"),
            Self::Picked => ("vs_cartoon_live", "fs_cartoon_live"),
        }
    }

    /// The pipeline label, which the browser's compile queue tracks.
    pub fn label(self) -> &'static str {
        match self {
            Self::Draw => "figgy cartoon pipeline",
            Self::Picked => "figgy cartoon picked pipeline",
        }
    }

    /// The module label.
    pub fn module_label(self) -> &'static str {
        "figgy cartoon shader"
    }

    /// The module source for `set`.
    pub fn source(self, set: crate::shader_assembly::AssemblySet) -> String {
        CARTOON_SHADER_BY_SET.of(set).source()
    }
}

/// One cartoon pipeline over the transform (0), style (1), the molecule
/// data layout (2, `create_molecule_data_bind_group_layout`) and camera
/// (3, `create_surface_data_bind_group_layout`) groups.
#[allow(clippy::too_many_arguments)]
pub(crate) fn create_cartoon_pipeline(
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    shader: &wgpu::ShaderModule,
    bgls: [&wgpu::BindGroupLayout; 4],
    target_format: wgpu::TextureFormat,
    sample_count: u32,
    pass: CartoonPass,
) -> wgpu::RenderPipeline {
    let view_pass = if pass.live() {
        super::View3dPass::Live
    } else {
        super::View3dPass::Draw
    };
    let [transform, style, data, camera] = bgls;
    let layout = RenderPipelineSpec::layout(
        device,
        "figgy cartoon layout",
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

/// One cartoon series' draw in the panel composite: its residues
/// ([`cartoon_draws`]), with group 2 the series' data and group 3 the
/// panel's camera. Owned clones (wgpu handles are shared), so a frame token
/// holds the layer as it is.
#[derive(Clone)]
pub struct ColumnCartoonLayer {
    pub pipeline: wgpu::RenderPipeline,
    pub transform_bg: wgpu::BindGroup,
    pub style_bg: wgpu::BindGroup,
    pub data_bg: wgpu::BindGroup,
    /// Keeps the group-2 buffers' charge alive while the layer can draw.
    #[allow(dead_code)]
    pub charge: crate::gpu_memory::SharedCharge,
    /// The residues drawn: every residue, or the picked one.
    pub residues: std::ops::Range<u32>,
    pub view3d: super::surface_mesh::View3dBinding,
    /// The grid's index buffer ([`create_cartoon_index_buffer`]).
    pub indices: wgpu::Buffer,
    /// Whether the series is drawn at the thin level
    /// ([`CARTOON_FLAG_THIN`]).
    pub thin: bool,
}

/// Issue a cartoon layer: the composite's residues, or a picked residue in
/// the live highlight slot.
pub(crate) fn issue_cartoon_layer(pass: &mut wgpu::RenderPass<'_>, layer: &ColumnCartoonLayer) {
    let mut draws = cartoon_draws(layer.residues.clone(), layer.thin).peekable();
    if draws.peek().is_none() {
        return;
    }
    pass.set_pipeline(&layer.pipeline);
    for (index, group) in [
        &layer.transform_bg,
        &layer.style_bg,
        &layer.data_bg,
        &layer.view3d.bind_group,
    ]
    .into_iter()
    .enumerate()
    {
        pass.set_bind_group(index as u32, group, &[]);
    }
    pass.set_index_buffer(layer.indices.slice(..), wgpu::IndexFormat::Uint16);
    for (indices, chunk) in draws {
        pass.draw_indexed(indices, 0, chunk..chunk + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only the allowed fragments, and no field, contour, polar or
    /// probability code, private array or compute work in the basic set.
    #[test]
    fn the_cartoon_module_reaches_only_its_fragments() {
        use crate::shader_assembly::AssemblySet;
        let basic = CARTOON_SHADER_BY_SET.of(AssemblySet::Basic);
        for fragment in basic.fragments {
            assert!(
                !fragment.contains("field")
                    && !fragment.contains("contour")
                    && !fragment.ends_with("/polar.wgsl")
                    && !fragment.ends_with("/probability.wgsl")
                    && !fragment.ends_with("/mercator.wgsl")
                    && !fragment.ends_with("/axis_cuts.wgsl")
                    && !fragment.ends_with("molecule_element.wgsl")
                    && !fragment.ends_with("molecule_input.wgsl"),
                "{fragment}"
            );
        }
        assert!(!basic.source().contains("array<f32, "), "no private arrays");
        // No sized array of any kind in the cartoon's own fragments (the
        // pool and the stops are runtime-sized storage).
        for own in [
            include_str!("cartoon/cartoon_input.wgsl"),
            include_str!("cartoon/cartoon_entry.wgsl"),
        ] {
            for (at, _) in own.match_indices("array<") {
                let tail = &own[at..];
                let close = tail.find('>').unwrap_or(tail.len());
                let inner = &tail[..close];
                assert!(!inner.contains(','), "{inner}");
            }
        }
        assert!(!basic.source().contains("@compute"), "no compute work");
        assert!(
            !basic.source().contains("frag_depth"),
            "early depth stays on"
        );
    }

    #[test]
    fn the_passes_name_their_entries_and_labels() {
        // Reads modules that a build without every series kind leaves
        // out (#620).
        if !crate::shader_assembly::EVERY_MODULE_COMPILED {
            return;
        }
        let source = CARTOON_SHADER.source();
        for pass in CartoonPass::ALL {
            let (vs, fs) = pass.entries();
            assert!(source.contains(&format!("fn {vs}(")), "{vs}");
            assert!(source.contains(&format!("fn {fs}(")), "{fs}");
        }
        assert_ne!(CartoonPass::Draw.label(), CartoonPass::Picked.label());
    }

    /// The level of detail follows the widest section's size on screen.
    #[test]
    fn the_thin_level_starts_under_two_pixels() {
        let mut config = crate::default::default_config();
        config.set_view_3d(Some(crate::View3d::default()));
        for axis in [
            &mut config.bottom_x,
            &mut config.left_y,
            &mut config.right_y,
        ] {
            axis.min = 0.0;
            axis.max = 50.0;
        }
        assert!(!cartoon_is_thin(&config, 2.6, 1.0), "a 50 Å box");
        for axis in [
            &mut config.bottom_x,
            &mut config.left_y,
            &mut config.right_y,
        ] {
            axis.max = 5000.0;
        }
        assert!(cartoon_is_thin(&config, 2.6, 1.0), "a 5,000 Å box");
        let mut flat = config.clone();
        flat.set_view_3d(None);
        assert!(!cartoon_is_thin(&flat, 2.6, 1.0), "no camera: full");
    }

    /// The Rust twins of the shader's layout constants agree with it.
    #[test]
    fn the_layout_constants_match_the_shader() {
        // Reads modules that a build without every series kind leaves
        // out (#620).
        if !crate::shader_assembly::EVERY_MODULE_COMPILED {
            return;
        }
        let source = CARTOON_SHADER.source();
        for (name, value) in [
            ("CARTOON_RING", CARTOON_RING),
            ("CARTOON_SEGMENTS", CARTOON_SEGMENTS),
            ("CARTOON_BANDS", CARTOON_BANDS),
            ("CARTOON_RESIDUE_VERTICES", CARTOON_RESIDUE_VERTICES),
            ("CARTOON_DRAW_RESIDUES", CARTOON_DRAW_RESIDUES),
            ("CARTOON_FLAG_CHAIN", CARTOON_FLAG_CHAIN),
            ("CARTOON_FLAG_LOG_Z", CARTOON_FLAG_LOG_Z),
            ("CARTOON_FLAG_THIN", CARTOON_FLAG_THIN),
            ("CARTOON_COLOR_UNIFORM", CARTOON_COLOR_UNIFORM),
            ("CARTOON_HELIX_CYLINDER", CARTOON_HELIX_CYLINDER),
        ] {
            assert!(
                source.contains(&format!("const {name}: u32 = {value}u;")),
                "{name}"
            );
        }
    }

    /// Every residue of a range is drawn once, in draws within the index
    /// buffer: no count limit (CLAUDE.md rule 10).
    #[test]
    fn the_draws_cover_every_residue_once() {
        let k = CARTOON_DRAW_RESIDUES;
        let per = CARTOON_RESIDUE_INDICES;
        for residues in [0..0, 0..1, 7..8, 0..k, 0..k + 1, k - 1..k + 2, 0..u32::MAX] {
            let mut next = u64::from(residues.start);
            for (indices, chunk) in cartoon_draws(residues.clone(), false) {
                assert_eq!(indices.start % per, 0);
                assert_eq!(indices.end % per, 0);
                assert!(indices.end <= k * per, "within the index buffer");
                let first = u64::from(chunk) * u64::from(k) + u64::from(indices.start / per);
                assert_eq!(first, next, "{residues:?}");
                next = u64::from(chunk) * u64::from(k) + u64::from(indices.end / per);
            }
            assert_eq!(next, u64::from(residues.end), "{residues:?}");
        }
        let thin = CARTOON_DRAW_RESIDUES * per;
        for (indices, _) in cartoon_draws(0..2 * k + 5, true) {
            assert!(indices.start >= thin, "the thin level's part");
            assert!(indices.end <= thin + k * CARTOON_THIN_INDICES);
        }
        assert_eq!(
            cartoon_draws(0..u32::MAX, false).count() as u64,
            u64::from(u32::MAX).div_ceil(u64::from(k))
        );
    }

    /// The grid: each residue's indices name its own vertices, every
    /// vertex of a residue is used, each band joins two consecutive ring
    /// slots, and the last residue of a draw stays within 16 bits.
    #[test]
    fn the_grid_indexes_each_residue_s_own_vertices() {
        let mut used = [0u32; CARTOON_RESIDUE_VERTICES as usize];
        for k in 0..CARTOON_RESIDUE_INDICES {
            let v = cartoon_index(k);
            assert!(v < CARTOON_RESIDUE_VERTICES, "{k}: {v}");
            used[v as usize] += 1;
        }
        assert!(used.iter().all(|n| *n > 0), "{used:?}");
        let last = cartoon_index(CARTOON_DRAW_RESIDUES * CARTOON_RESIDUE_INDICES - 1);
        assert!(last <= u32::from(u16::MAX));
        assert_eq!(
            cartoon_index(CARTOON_RESIDUE_INDICES),
            CARTOON_RESIDUE_VERTICES
        );
        // The thin level: the residue's first six vertices, each used.
        let mut thin = [0u32; CARTOON_THIN_VERTICES as usize];
        for k in 0..CARTOON_THIN_INDICES {
            thin[cartoon_thin_index(k) as usize] += 1;
        }
        assert!(thin.iter().all(|n| *n > 0), "{thin:?}");
        assert_eq!(
            cartoon_thin_index(CARTOON_THIN_INDICES),
            CARTOON_RESIDUE_VERTICES
        );
    }
}

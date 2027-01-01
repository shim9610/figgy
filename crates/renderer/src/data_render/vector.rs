//! Vector field (quiver) series: a layered shader assembled in Rust.
//!
//! The arrow drawing is split into WGSL fragments with fixed interfaces, so
//! the glyph does not depend on the projection:
//!
//! - the shared fragments under `data_render/common/`: `transform`, `style`,
//!   `projection` and `sample_validity` (as in every Cartesian data shader),
//!   `ramp` (the colourbar ramp), `arrow` (the arrow geometry and its
//!   analytic coverage) and, for the grid form, `grid_pair` and `data_pick`;
//! - `vector/project_cartesian2d.wgsl`: `project_arrow`, which maps a
//!   `VectorSample` to a tail and a tip in chart-area pixels under either
//!   scale mode;
//! - `vector/vector_input_common.wgsl`: the group-2 bindings (the column pool
//!   as storage, the grid table, the colourmap stops, `VectorParams`);
//! - `vector/vector_input_points.wgsl` / `vector/vector_input_grid.wgsl` /
//!   `vector/vector_input_path.wgsl`: `vector_sample`, one `VectorSample`
//!   per instance index from index-aligned columns, from a grid
//!   declaration, or from an arc slot along a streamline series' drawn path
//!   (with `common/arc_walk.wgsl`'s group 3 and `common/path_arrow.wgsl`);
//! - `vector/vector_entry.wgsl`: `vs_main` / `fs_main`;
//! - on a 3D chart (#211), `common/project_3d.wgsl` with
//!   `vector/project_box3d.wgsl` in place of the flat projection, and
//!   `vector/vector_entry_3d.wgsl`'s ID pick entries.
//!
//! [`VECTOR_POINTS_SHADER`], [`VECTOR_GRID_SHADER`] and
//! [`VECTOR_PATH_SHADER`] splice the fragments
//! in that order at compile time (`assembled!`); the list is the module's
//! identity and there is no runtime templating. Every assembled combination
//! is listed in [`VectorInput::ALL`], compiled by the shader compilation
//! test, recorded in the pipeline contract and warmed in the browser like
//! any other shader.

use super::{GridColumnGpu, RenderPipelineSpec, blended_target, multisample_state};

/// Which input fragment an assembled vector module carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VectorInput {
    /// `VectorComponents::Points`: index-aligned `u` / `v` columns.
    Points,
    /// `VectorComponents::Grid`: `u` / `v` grids over the coordinate columns.
    Grid,
    /// `DataRenderType::Streamlines` arrowheads: one head per arc slot along
    /// the drawn path, group 3 the arc slot data (`common/arc_walk.wgsl`),
    /// drawn indirect.
    Path,
    /// `VectorComponents::Points` on a 3D chart (#211): the points input
    /// with its height and `w` columns, projected through the camera
    /// (`vector/project_box3d.wgsl`), group 3 the camera.
    Points3d,
    /// `DataRenderType::Edges` (#669): node-link edges between rows of a
    /// node series, the arrow glyph cut at each node's marker
    /// (`vector/vector_input_edges.wgsl`), with its own entry and pick
    /// (`vector/edge_entry.wgsl`).
    #[cfg(feature = "network")]
    Edges,
}

impl VectorInput {
    /// Every assembled combination, so coverage can enumerate them.
    #[cfg(all(any(test, feature = "test-internals"), not(feature = "network")))]
    pub const ALL: [VectorInput; 4] = [
        VectorInput::Points,
        VectorInput::Grid,
        VectorInput::Path,
        VectorInput::Points3d,
    ];
    /// Every assembled combination, so coverage can enumerate them.
    #[cfg(all(any(test, feature = "test-internals"), feature = "network"))]
    pub const ALL: [VectorInput; 5] = [
        VectorInput::Points,
        VectorInput::Grid,
        VectorInput::Path,
        VectorInput::Points3d,
        VectorInput::Edges,
    ];

    /// The shader module label, as the compile contract records it.
    pub fn label(self) -> &'static str {
        match self {
            VectorInput::Points => "figgy vector points shader",
            VectorInput::Grid => "figgy vector grid shader",
            VectorInput::Path => "figgy vector path shader",
            VectorInput::Points3d => "figgy vector points 3D shader",
            #[cfg(feature = "network")]
            VectorInput::Edges => "figgy vector edges shader",
        }
    }
}

/// The assembled vector module for [`VectorInput::Points`].
pub const VECTOR_POINTS_SHADER_BY_SET: crate::shader_assembly::AssembledBySet =
    // Left out without `vector` (#620).
    if cfg!(feature = "vector") {
            crate::shader_assembly::assembled_by_set!(
                "data_render/common/transform.wgsl",
                "data_render/common/style.wgsl",
                set,
                "data_render/common/projection.wgsl",
                "data_render/common/sample_validity.wgsl",
                "data_render/common/ramp.wgsl",
                "data_render/common/grid_pair.wgsl",
                "data_render/common/arrow.wgsl",
                "data_render/vector/project_cartesian2d.wgsl",
                "data_render/common/column_lanes.wgsl",
                "data_render/vector/vector_input_common.wgsl",
                "data_render/vector/vector_input_points.wgsl",
                "data_render/vector/vector_entry.wgsl",
            )
        } else {
            crate::shader_assembly::AssembledBySet::COMPILED_OUT
        };
/// The full assembly of [`VECTOR_POINTS_SHADER_BY_SET`]: the module a chart with an axis
/// break, a probability axis or polar coordinates compiles.
#[cfg(any(test, feature = "test-internals"))]
pub const VECTOR_POINTS_SHADER: crate::shader_assembly::Assembled =
    VECTOR_POINTS_SHADER_BY_SET.mercator;

/// The assembled vector module for [`VectorInput::Grid`].
pub const VECTOR_GRID_SHADER_BY_SET: crate::shader_assembly::AssembledBySet =
    // Left out without `vector` (#620).
    if cfg!(feature = "vector") {
            crate::shader_assembly::assembled_by_set!(
                "data_render/common/transform.wgsl",
                "data_render/common/style.wgsl",
                set,
                "data_render/common/projection.wgsl",
                "data_render/common/sample_validity.wgsl",
                "data_render/common/grid_pair.wgsl",
                "data_render/common/ramp.wgsl",
                "data_render/common/arrow.wgsl",
                "data_render/common/data_pick.wgsl",
                "data_render/vector/project_cartesian2d.wgsl",
                "data_render/common/column_lanes.wgsl",
                "data_render/vector/vector_input_common.wgsl",
                "data_render/vector/vector_input_grid.wgsl",
                "data_render/vector/vector_entry.wgsl",
            )
        } else {
            crate::shader_assembly::AssembledBySet::COMPILED_OUT
        };
/// The full assembly of [`VECTOR_GRID_SHADER_BY_SET`]: the module a chart with an axis
/// break, a probability axis or polar coordinates compiles.
#[cfg(any(test, feature = "test-internals"))]
pub const VECTOR_GRID_SHADER: crate::shader_assembly::Assembled =
    VECTOR_GRID_SHADER_BY_SET.mercator;

/// The assembled vector module for [`VectorInput::Path`]: the streamline
/// arrowheads. The glyph and projection fragments are the point form's.
pub const VECTOR_PATH_SHADER_BY_SET: crate::shader_assembly::AssembledBySet =
    // Left out without `vector` (#620).
    if cfg!(feature = "vector") {
            crate::shader_assembly::assembled_by_set!(
                "data_render/common/transform.wgsl",
                "data_render/common/style.wgsl",
                set,
                "data_render/common/projection.wgsl",
                "data_render/common/sample_validity.wgsl",
                "data_render/common/ramp.wgsl",
                "data_render/common/grid_pair.wgsl",
                "data_render/common/arrow.wgsl",
                "data_render/common/arc_pair.wgsl",
                "data_render/common/column_lanes.wgsl",
                "data_render/common/arc_walk.wgsl",
                "data_render/common/path_arrow.wgsl",
                "data_render/vector/project_cartesian2d.wgsl",
                "data_render/vector/vector_input_common.wgsl",
                "data_render/vector/vector_input_path.wgsl",
                "data_render/vector/vector_entry.wgsl",
            )
        } else {
            crate::shader_assembly::AssembledBySet::COMPILED_OUT
        };
/// The full assembly of [`VECTOR_PATH_SHADER_BY_SET`]: the module a chart with an axis
/// break, a probability axis or polar coordinates compiles.
#[cfg(any(test, feature = "test-internals"))]
pub const VECTOR_PATH_SHADER: crate::shader_assembly::Assembled =
    VECTOR_PATH_SHADER_BY_SET.mercator;

/// The assembled vector module for [`VectorInput::Points3d`]: the point
/// form with the flat projection replaced by the camera
/// (`common/project_3d.wgsl`, `vector/project_box3d.wgsl`) and the 3D ID
/// pick entries after the entry. The glyph, the input and the entry are the
/// point form's.
pub const VECTOR_POINTS_3D_SHADER_BY_SET: crate::shader_assembly::AssembledBySet =
    // Left out without `vector` or `three_d` (#620).
    if cfg!(all(feature = "vector", feature = "three_d")) {
            crate::shader_assembly::assembled_by_set!(
                "data_render/common/transform.wgsl",
                "data_render/common/style.wgsl",
                set,
                "data_render/common/projection.wgsl",
                "data_render/common/sample_validity.wgsl",
                "data_render/common/ramp.wgsl",
                "data_render/common/grid_pair.wgsl",
                "data_render/common/arrow.wgsl",
                "data_render/common/project_3d.wgsl",
                "data_render/common/view_depth.wgsl",
                "data_render/common/depth_cue.wgsl",
                "data_render/vector/project_box3d.wgsl",
                "data_render/common/column_lanes.wgsl",
                "data_render/vector/vector_input_common.wgsl",
                "data_render/vector/vector_input_points.wgsl",
                "data_render/vector/vector_entry.wgsl",
                "data_render/vector/vector_entry_3d.wgsl",
            )
        } else {
            crate::shader_assembly::AssembledBySet::COMPILED_OUT
        };
/// The full assembly of [`VECTOR_POINTS_3D_SHADER_BY_SET`]: the module a chart with an axis
/// break, a probability axis or polar coordinates compiles.
#[cfg(any(test, feature = "test-internals"))]
pub const VECTOR_POINTS_3D_SHADER: crate::shader_assembly::Assembled =
    VECTOR_POINTS_3D_SHADER_BY_SET.mercator;

/// The assembled vector module for [`VectorInput::Edges`] (#669): the
/// glyph, projection and input bindings of the other forms, the marker
/// fragment for the node series' size map (`size_map_radius`, with the
/// sketch noise it reads), the edge input, and the edge entry with its pick
/// in place of `vector_entry.wgsl`.
#[cfg(feature = "network")]
pub const VECTOR_EDGES_SHADER_BY_SET: crate::shader_assembly::AssembledBySet = crate::shader_assembly::assembled_by_set!(
    "data_render/common/transform.wgsl",
    "data_render/common/style.wgsl",
    set,
    "data_render/common/projection.wgsl",
    "data_render/common/sample_validity.wgsl",
    "data_render/common/ramp.wgsl",
    "data_render/common/sketch_noise.wgsl",
    "data_render/common/marker.wgsl",
    "data_render/common/size_map.wgsl",
    "data_render/common/grid_pair.wgsl",
    "data_render/common/arrow.wgsl",
    "data_render/common/data_pick.wgsl",
    "data_render/vector/project_cartesian2d.wgsl",
    "data_render/common/column_lanes.wgsl",
    "data_render/vector/vector_input_common.wgsl",
    "data_render/vector/vector_input_edges.wgsl",
    "data_render/vector/edge_entry.wgsl",
);
/// The full assembly of [`VECTOR_EDGES_SHADER_BY_SET`].
#[cfg(all(feature = "network", any(test, feature = "test-internals")))]
pub const VECTOR_EDGES_SHADER: crate::shader_assembly::Assembled =
    VECTOR_EDGES_SHADER_BY_SET.mercator;

/// The full assembled WGSL source of one input form, spliced at compile
/// time. `shader_assembly`'s
/// `every_module_is_its_fragments_concatenated` holds it to its fragment
/// list.
#[cfg(any(test, feature = "test-internals"))]
pub fn assemble(input: VectorInput) -> String {
    assemble_by_set(input, crate::shader_assembly::AssemblySet::Full)
}

/// [`assemble`] for either shader set (#299).
pub fn assemble_by_set(input: VectorInput, set: crate::shader_assembly::AssemblySet) -> String {
    match input {
        VectorInput::Points => VECTOR_POINTS_SHADER_BY_SET.of(set).source(),
        VectorInput::Grid => VECTOR_GRID_SHADER_BY_SET.of(set).source(),
        VectorInput::Path => VECTOR_PATH_SHADER_BY_SET.of(set).source(),
        VectorInput::Points3d => VECTOR_POINTS_3D_SHADER_BY_SET.of(set).source(),
        #[cfg(feature = "network")]
        VectorInput::Edges => VECTOR_EDGES_SHADER_BY_SET.of(set).source(),
    }
}

pub(crate) fn shader_module(
    device: &wgpu::Device,
    input: VectorInput,
    set: crate::shader_assembly::AssemblySet,
) -> wgpu::ShaderModule {
    crate::gpu_compile::shader_module(
        device,
        wgpu::ShaderModuleDescriptor {
            label: Some(input.label()),
            source: wgpu::ShaderSource::Wgsl(assemble_by_set(input, set).into()),
        },
    )
}

/// The pick radius of a vector series' anchor, in logical pixels: half the
/// head width, or half the shaft width when the shaft is wider. The GPU
/// picker and the selection ring use the same number.
pub(crate) fn vector_anchor_radius_px(style: &crate::data_config::VectorStyle) -> f32 {
    (style.head_width_px.max(style.width_px) * 0.5).max(0.0)
}

/// Vertices per arrow: one oriented quad (`common/arrow.wgsl::ARROW_VERTICES`).
pub const ARROW_VERTICES: u32 = 6;

/// `VectorParamsGpu::flags`: the components are grids, not point columns.
pub const VECTOR_FLAG_GRID: u32 = 1;
/// `VectorParamsGpu::flags`: grid columns run along Y (`MatrixOrientation`).
pub const VECTOR_FLAG_COLUMNS_ARE_Y: u32 = 2;
/// `VectorParamsGpu::flags`: grid coordinates are cell centres, not edges.
pub const VECTOR_FLAG_CENTERS: u32 = 4;
/// `VectorParamsGpu::flags`: `scale` is pixels per unit, not a data factor.
pub const VECTOR_FLAG_SCALE_PIXELS: u32 = 8;
/// `VectorParamsGpu::flags`: the colourbar is logarithmic; `z_min` / `z_max`
/// are log-transformed.
pub const VECTOR_FLAG_LOG_Z: u32 = 16;
/// `VectorParamsGpu::flags`: arrows are coloured through the colourbar.
pub const VECTOR_FLAG_COLOR_MAP: u32 = 32;
/// `VectorParamsGpu::flags`: a 3D arrow (#211): the points input reads the
/// anchor height and the z component.
pub const VECTOR_FLAG_THREE_D: u32 = 64;

/// `VectorParamsGpu::pivot`: the tail sits on the anchor.
pub const VECTOR_PIVOT_TAIL: u32 = 0;
/// `VectorParamsGpu::pivot`: the arrow is centred on the anchor.
pub const VECTOR_PIVOT_MIDDLE: u32 = 1;
/// `VectorParamsGpu::pivot`: the tip sits on the anchor.
pub const VECTOR_PIVOT_TIP: u32 = 2;

/// The edge form's table (#669): words in the grid table (binding 1), two
/// per `GridColumnGpu` (`vector_input_edges.wgsl::EDGE_TABLE_WORDS`).
#[cfg(any(test, feature = "network"))]
pub const EDGE_TABLE_WORDS: usize = 20;
/// Edge table word 3: the node series maps its marker size.
#[cfg(any(test, feature = "network"))]
pub const EDGE_FLAG_SIZE_MAP: u32 = 1;
/// Edge table word 3: the node size map scales by area.
#[cfg(any(test, feature = "network"))]
pub const EDGE_FLAG_SIZE_AREA: u32 = 2;
/// Edge table word 3: the edge width is mapped from a column.
#[cfg(any(test, feature = "network"))]
pub const EDGE_FLAG_WIDTH_MAP: u32 = 4;
/// Edge table word 3: the width map scales by area.
#[cfg(any(test, feature = "network"))]
pub const EDGE_FLAG_WIDTH_AREA: u32 = 8;
/// Edge table word 3: edges end in an arrowhead.
#[cfg(any(test, feature = "network"))]
pub const EDGE_FLAG_HEAD_ARROW: u32 = 16;
/// Edge table word 3: edges end in a bar (inhibition).
#[cfg(any(test, feature = "network"))]
pub const EDGE_FLAG_HEAD_BAR: u32 = 32;
/// Instances of a bent edge: shaft pieces along the curve, the last one
/// its head (`vector_input_edges.wgsl::EDGE_BEND_PIECES`).
#[cfg(any(test, feature = "network"))]
pub const EDGE_BEND_PIECES: u32 = 16;

/// Everything the vector shader needs beyond `Transform` and `Style`.
///
/// GPU twin: `vector_input_common.wgsl::VectorParams`, 144 B. Points form:
/// `*_base` are f32 lane indices into the pool, `*_len` logical lengths and
/// `count` the shortest of them. Grid form: `u_base` / `v_base` / `c_base`
/// index the grid table (one entry per constituent column), `cols` / `rows`
/// are the effective extent in constituent-column order and `count` is
/// `cols * rows`. `z_min` / `z_max` are the colourbar's bounds as `(hi, lo)`
/// pairs, already log-transformed under [`VECTOR_FLAG_LOG_Z`].
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct VectorParamsGpu {
    /// Pool lane of the x anchor column.
    pub x_base: u32,
    /// Pool lane of the y anchor column.
    pub y_base: u32,
    /// Logical length of the x anchor column.
    pub x_len: u32,
    /// Logical length of the y anchor column.
    pub y_len: u32,
    /// Pool lane of the u column, or the u grid's first table entry.
    pub u_base: u32,
    /// Logical length of the u column (points form).
    pub u_len: u32,
    /// Pool lane of the v column, or the v grid's first table entry.
    pub v_base: u32,
    /// Logical length of the v column (points form).
    pub v_len: u32,
    /// Pool lane of the colour column, or the colour grid's first entry.
    pub c_base: u32,
    /// Logical length of the colour column (points form).
    pub c_len: u32,
    /// Grid columns in constituent-column order (grid form).
    pub cols: u32,
    /// Grid rows in constituent-column order (grid form).
    pub rows: u32,
    /// The `VECTOR_FLAG_*` bits.
    pub flags: u32,
    /// Arrows to draw.
    pub count: u32,
    /// Colour stops in the group-2 stop table.
    pub stop_count: u32,
    /// One of the `VECTOR_PIVOT_*` values.
    pub pivot: u32,
    /// `factor` or `px_per_unit`, by [`VECTOR_FLAG_SCALE_PIXELS`].
    pub scale: f32,
    /// Shaft width in render pixels (logical pixels times the render scale).
    pub width_px: f32,
    /// Head length along the shaft, in render pixels.
    pub head_length_px: f32,
    /// Full head width, in render pixels.
    pub head_width_px: f32,
    /// Arrows shorter than this are not drawn, in render pixels.
    pub min_length_px: f32,
    /// Anti-aliasing width: one logical pixel times the render scale.
    pub aa_px: f32,
    /// Path form: the arc length between two arrowheads along the drawn
    /// path, in render pixels; zero for the other forms.
    pub spacing_px: f32,
    /// Alignment padding.
    pub pad1: f32,
    /// Pool lane of the anchor height column ([`VECTOR_FLAG_THREE_D`]).
    pub height_base: u32,
    /// Logical length of the anchor height column.
    pub height_len: u32,
    /// Pool lane of the z component column ([`VECTOR_FLAG_THREE_D`]).
    pub w_base: u32,
    /// Logical length of the z component column.
    pub w_len: u32,
    /// The colourbar's minimum as a `(hi, lo)` pair.
    pub z_min: [f32; 2],
    /// The colourbar's maximum as a `(hi, lo)` pair.
    pub z_max: [f32; 2],
    /// Premultiplied colour for values the ramp cannot place.
    pub nan_color_premul: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<VectorParamsGpu>() == 144);

/// Bind group layout for the vector series' own data (group 2): the column
/// pool as read-only storage, the grid table, the colourmap stops and the
/// params uniform. The pool is bound whole, as the field shader binds it;
/// the params carry the lane bases.
pub fn create_vector_data_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    // The grid form's arrow pick (`pick_vector_cell`) binds the same group.
    let visibility = wgpu::ShaderStages::VERTEX_FRAGMENT | wgpu::ShaderStages::COMPUTE;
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
            label: Some("figgy vector data bgl"),
            entries: &[
                storage(0), // column pool
                storage(1), // per-constituent-column (base, len), grid form
                storage(2), // colourmap control points
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        },
    )
}

/// The group-2 table contents of one vector series. Each slice must be
/// non-empty (a zero-sized storage binding is invalid); the real counts live
/// in `params`.
pub struct VectorTables<'a> {
    /// The grid table: one entry per constituent column of each grid.
    pub grid: &'a [GridColumnGpu],
    /// The colourbar's colour stops, premultiplied.
    pub stops: &'a [[f32; 4]],
    /// The series' parameters.
    pub params: &'a VectorParamsGpu,
}

/// One vector series' group 2: the bind group, the grid table buffer it
/// binds (a grid vector's selected-cell outline binds the same buffer as a
/// field's grid, so the table is uploaded once; its arrow pick binds this
/// group itself) and the charge for all three buffers.
pub struct VectorDataBindGroup {
    /// Group 2 of the vector pipeline.
    pub bind_group: wgpu::BindGroup,
    /// The grid table buffer the bind group binds.
    pub grid: wgpu::Buffer,
    /// The charge for the three group-2 buffers.
    pub charge: crate::gpu_memory::SharedCharge,
}

/// Bind the pool, the tables and the params into the layout above. The three
/// buffers are owned by the returned bind group and charged as one lump
/// against the field-table row, which the returned charge credits back when
/// the last clone dies, as `create_field_data_bind_group` does.
pub fn create_vector_data_bind_group(
    device: &wgpu::Device,
    ledger: &std::sync::Arc<crate::gpu_memory::GpuLedger>,
    layout: &wgpu::BindGroupLayout,
    pool_buffer: &wgpu::Buffer,
    tables: VectorTables<'_>,
) -> crate::Result<VectorDataBindGroup> {
    use crate::gpu_memory::{ChargeTally, charged_buffer_init};
    let tally = ChargeTally::new();
    let grid_buf = charged_buffer_init(
        &tally,
        device,
        &wgpu::util::BufferInitDescriptor {
            label: Some("figgy vector grid table"),
            contents: bytemuck::cast_slice(tables.grid),
            usage: wgpu::BufferUsages::STORAGE,
        },
    )?;
    let stop_buf = charged_buffer_init(
        &tally,
        device,
        &wgpu::util::BufferInitDescriptor {
            label: Some("figgy vector colourmap stops"),
            contents: bytemuck::cast_slice(tables.stops),
            usage: wgpu::BufferUsages::STORAGE,
        },
    )?;
    let param_buf = charged_buffer_init(
        &tally,
        device,
        &wgpu::util::BufferInitDescriptor {
            label: Some("figgy vector params"),
            contents: bytemuck::bytes_of(tables.params),
            usage: wgpu::BufferUsages::UNIFORM,
        },
    )?;
    let charge = crate::gpu_memory::shared_charge(
        tally,
        ledger,
        crate::gpu_memory::GpuResourceKind::FieldTable,
    );
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("figgy vector data bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: pool_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: grid_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: stop_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: param_buf.as_entire_binding(),
            },
        ],
    });
    Ok(VectorDataBindGroup {
        bind_group,
        grid: grid_buf,
        charge,
    })
}

/// The vector pipeline for one input form. No vertex buffers: the quad is
/// emitted from `vertex_index` and every data read goes through group 2
/// (and, for [`VectorInput::Path`], the arc slot data of group 3, whose
/// layout `stylized.rs::create_star_data_bind_group_layout` describes).
#[allow(clippy::too_many_arguments)]
pub(crate) fn create_vector_pipeline_with_sample_count(
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    shader: &wgpu::ShaderModule,
    transform_bgl: &wgpu::BindGroupLayout,
    style_bgl: &wgpu::BindGroupLayout,
    vector_bgl: &wgpu::BindGroupLayout,
    star_data_bgl: &wgpu::BindGroupLayout,
    target_format: wgpu::TextureFormat,
    sample_count: u32,
    input: VectorInput,
) -> wgpu::RenderPipeline {
    create_vector_pipeline_entry(
        device,
        cache,
        shader,
        [transform_bgl, style_bgl, vector_bgl, star_data_bgl],
        target_format,
        sample_count,
        input,
        "vs_main",
    )
}

/// The edge form's picked edge redraw (#669): the edge pipeline through
/// `vs_edge_selected`, which takes group 1's colour and widens the shaft
/// by its line width.
#[cfg(feature = "network")]
pub(crate) fn create_edge_selection_pipeline(
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    shader: &wgpu::ShaderModule,
    [transform_bgl, style_bgl, vector_bgl, star_data_bgl]: [&wgpu::BindGroupLayout; 4],
    target_format: wgpu::TextureFormat,
    sample_count: u32,
) -> wgpu::RenderPipeline {
    create_vector_pipeline_entry(
        device,
        cache,
        shader,
        [transform_bgl, style_bgl, vector_bgl, star_data_bgl],
        target_format,
        sample_count,
        VectorInput::Edges,
        "vs_edge_selected",
    )
}

#[allow(clippy::too_many_arguments)]
fn create_vector_pipeline_entry(
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    shader: &wgpu::ShaderModule,
    [transform_bgl, style_bgl, vector_bgl, star_data_bgl]: [&wgpu::BindGroupLayout; 4],
    target_format: wgpu::TextureFormat,
    sample_count: u32,
    input: VectorInput,
    vs_entry: &'static str,
) -> wgpu::RenderPipeline {
    let layouts = [
        Some(transform_bgl),
        Some(style_bgl),
        Some(vector_bgl),
        Some(star_data_bgl),
    ];
    // Only the path form reads group 3, the arc slots.
    let groups = if input == VectorInput::Path { 4 } else { 3 };
    let layout = RenderPipelineSpec::layout(device, "figgy vector layout", &layouts[..groups]);
    let label = match input {
        VectorInput::Points => "figgy vector points pipeline",
        VectorInput::Grid => "figgy vector grid pipeline",
        VectorInput::Path => "figgy vector path pipeline",
        VectorInput::Points3d => "figgy vector points 3D flat pipeline",
        #[cfg(feature = "network")]
        VectorInput::Edges if vs_entry == "vs_edge_selected" => {
            "figgy vector edges selection pipeline"
        }
        #[cfg(feature = "network")]
        VectorInput::Edges => "figgy vector edges pipeline",
    };
    RenderPipelineSpec {
        label,
        layout: &layout,
        shader,
        // The picked and highlighted edges draw at full opacity over a
        // dimmed series' edges (#1040): `fs_edge_lit` never fades.
        entries: (
            vs_entry,
            if vs_entry == "vs_edge_selected" {
                "fs_edge_lit"
            } else {
                "fs_main"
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
    .create(device, cache)
}

/// The 3D vector pipeline (#211) of [`VectorInput::Points3d`]: groups 0–2
/// as the flat point form, group 3 the camera
/// (`surface_mesh::create_surface_data_bind_group_layout`, binding 4), the
/// depth test of a 3D point (`point_depth_stencil`). `pass` picks the draw
/// (`vs_main` / `fs_main`, alpha to coverage on a multisampled target) or
/// the 1×1 ID pick (`vs_3d_pick` / `fs_3d_pick`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn create_vector_view3d_pipeline(
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    shader: &wgpu::ShaderModule,
    transform_bgl: &wgpu::BindGroupLayout,
    style_bgl: &wgpu::BindGroupLayout,
    vector_bgl: &wgpu::BindGroupLayout,
    camera_bgl: &wgpu::BindGroupLayout,
    target_format: wgpu::TextureFormat,
    sample_count: u32,
    pass: super::View3dPass,
) -> wgpu::RenderPipeline {
    let (vs, fs, label) = match pass {
        super::View3dPass::Pick => ("vs_3d_pick", "fs_3d_pick", "figgy vector 3D pick pipeline"),
        _ => ("vs_main", "fs_main", "figgy vector 3D pipeline"),
    };
    let layout = RenderPipelineSpec::layout(
        device,
        "figgy vector 3D layout",
        &[
            Some(transform_bgl),
            Some(style_bgl),
            Some(vector_bgl),
            Some(camera_bgl),
        ],
    );
    RenderPipelineSpec {
        label,
        layout: &layout,
        shader,
        entries: (vs, fs),
        buffers: &[],
        topology: wgpu::PrimitiveTopology::TriangleList,
        depth_stencil: pass.depth_stencil(),
        multisample: pass.multisample(sample_count),
        target: pass.color_target(target_format),
    }
    .create(device, cache)
}

/// One vector series' draw: `draw(0..ARROW_VERTICES, 0..count)` with group 2
/// bound to the whole column pool, the series' tables and its params (which
/// carry the lane bases). The streamline arrowheads draw indirect instead:
/// one instance per arc slot, the count the arc scan wrote.
pub struct ColumnVectorLayer<'a> {
    /// The assembled pipeline for the series' input form.
    pub pipeline: &'a wgpu::RenderPipeline,
    /// The chart's transform bind group (group 0).
    pub transform_bg: &'a wgpu::BindGroup,
    /// Owned: built where the series is resolved, like the field's.
    pub style_bg: wgpu::BindGroup,
    /// The series' group 2: the whole column pool, the series' tables and its
    /// params.
    pub vector_bg: wgpu::BindGroup,
    /// Keeps the group-2 buffers' lump charge alive while anything can draw.
    pub charge: std::borrow::Cow<'a, crate::gpu_memory::SharedCharge>,
    /// Arrows to issue; zero skips the draw. Unread with `indirect`.
    pub count: u32,
    /// [`VectorInput::Path`]: the `DrawIndirect` arguments the arc scan's
    /// `star_indirect` kernel wrote (`(ARROW_VERTICES, slots, 0, 0)`), and
    /// group 3, the arc slot data the path input walks (the arc prefix, the
    /// pool and `StarVsParams`). `None` for the other forms.
    pub indirect: Option<(&'a wgpu::Buffer, &'a wgpu::BindGroup)>,
    /// [`VectorInput::Points3d`] (#211): group 3, the panel's camera, bound
    /// when the arrows draw with the surfaces. `None` for a flat chart.
    pub view3d: Option<super::surface_mesh::View3dBinding>,
    /// [`VectorInput::Edges`] (#669): the picked edge's redraw, its
    /// pipeline (`vs_edge_selected`), the selection's style as group 1, and
    /// the edge's instances.
    pub selected: Option<(
        &'a wgpu::RenderPipeline,
        wgpu::BindGroup,
        std::ops::Range<u32>,
    )>,
    /// [`VectorInput::Edges`]: the edges a row set highlights (#651),
    /// through the same entry with its style marked
    /// (`SELECTION_ROWS_SHAPE`), drawn under the picked edge: the set's
    /// rows times the pieces per edge.
    pub highlighted: Option<(
        &'a wgpu::RenderPipeline,
        wgpu::BindGroup,
        std::ops::Range<u32>,
    )>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fragment list of one input form (the text is held to it by
    /// `shader_assembly`'s `every_module_is_its_fragments_concatenated`).
    fn fragments(input: VectorInput) -> &'static [&'static str] {
        match input {
            VectorInput::Points => VECTOR_POINTS_SHADER.fragments,
            VectorInput::Grid => VECTOR_GRID_SHADER.fragments,
            VectorInput::Path => VECTOR_PATH_SHADER.fragments,
            VectorInput::Points3d => VECTOR_POINTS_3D_SHADER.fragments,
            #[cfg(feature = "network")]
            VectorInput::Edges => VECTOR_EDGES_SHADER.fragments,
        }
    }

    #[test]
    fn assembled_vector_shaders_end_in_the_entry_and_differ_by_input() {
        // Reads modules that a build without every series kind leaves
        // out (#620).
        if !crate::shader_assembly::EVERY_MODULE_COMPILED {
            return;
        }
        for input in VectorInput::ALL {
            // The entry is last: the interfaces the other layers declare are
            // in place before the entry calls them. The 3D form's pick
            // entries follow it, since they call its `vector_vertex`.
            let entry_fragment = match input {
                #[cfg(feature = "network")]
                VectorInput::Edges => "data_render/vector/edge_entry.wgsl",
                _ => "data_render/vector/vector_entry.wgsl",
            };
            let entry = fragments(input).iter().rposition(|f| *f == entry_fragment);
            let after: &[&str] = match input {
                VectorInput::Points3d => &["data_render/vector/vector_entry_3d.wgsl"],
                _ => &[],
            };
            assert_eq!(
                entry.map(|i| &fragments(input)[i + 1..]),
                Some(after),
                "{input:?}"
            );
        }
        assert_ne!(assemble(VectorInput::Points), assemble(VectorInput::Grid));
        assert_ne!(assemble(VectorInput::Points), assemble(VectorInput::Path));
    }

    /// The path form reuses the point form's glyph, projection and entry
    /// unchanged (rule 9): it differs only by its input layer and the arc
    /// slot fragments the input reads.
    #[test]
    fn the_path_form_reuses_the_glyph_projection_and_entry() {
        // Reads modules that a build without every series kind leaves
        // out (#620).
        if !crate::shader_assembly::EVERY_MODULE_COMPILED {
            return;
        }
        let path = fragments(VectorInput::Path);
        let points = fragments(VectorInput::Points);
        for fragment in points {
            if *fragment != "data_render/vector/vector_input_points.wgsl" {
                assert!(path.contains(fragment), "{fragment}");
            }
        }
        let extra: Vec<_> = path.iter().filter(|f| !points.contains(f)).collect();
        assert_eq!(
            extra,
            [
                &"data_render/common/arc_pair.wgsl",
                &"data_render/common/arc_walk.wgsl",
                &"data_render/common/path_arrow.wgsl",
                &"data_render/vector/vector_input_path.wgsl",
            ]
        );
    }

    /// The 3D point form (#211) is the point form with the projection layer
    /// replaced and the 3D pick entries added (rule 9): the glyph, the input
    /// and the entry are the same fragments.
    #[test]
    fn the_3d_form_replaces_only_the_projection() {
        // Reads modules that a build without every series kind leaves
        // out (#620).
        if !crate::shader_assembly::EVERY_MODULE_COMPILED {
            return;
        }
        let three_d = fragments(VectorInput::Points3d);
        let points = fragments(VectorInput::Points);
        let missing: Vec<_> = points.iter().filter(|f| !three_d.contains(f)).collect();
        assert_eq!(missing, [&"data_render/vector/project_cartesian2d.wgsl"]);
        let extra: Vec<_> = three_d.iter().filter(|f| !points.contains(f)).collect();
        assert_eq!(
            extra,
            [
                &"data_render/common/project_3d.wgsl",
                &"data_render/common/view_depth.wgsl",
                &"data_render/common/depth_cue.wgsl",
                &"data_render/vector/project_box3d.wgsl",
                &"data_render/vector/vector_entry_3d.wgsl",
            ]
        );
    }

    /// The edge form (#669) reuses the point form's glyph, projection and
    /// input bindings (rule 9): it swaps the point input and the arrow
    /// entry for its own, and adds the marker fragment (with the sketch
    /// noise it reads) for the node size map and the pick's structs.
    #[cfg(feature = "network")]
    #[test]
    fn the_edge_form_reuses_the_glyph_projection_and_bindings() {
        let edges = fragments(VectorInput::Edges);
        let points = fragments(VectorInput::Points);
        let missing: Vec<_> = points.iter().filter(|f| !edges.contains(f)).collect();
        assert_eq!(
            missing,
            [
                &"data_render/vector/vector_input_points.wgsl",
                &"data_render/vector/vector_entry.wgsl",
            ]
        );
        let extra: Vec<_> = edges.iter().filter(|f| !points.contains(f)).collect();
        assert_eq!(
            extra,
            [
                &"data_render/common/sketch_noise.wgsl",
                &"data_render/common/marker.wgsl",
                &"data_render/common/size_map.wgsl",
                &"data_render/common/data_pick.wgsl",
                &"data_render/vector/vector_input_edges.wgsl",
                &"data_render/vector/edge_entry.wgsl",
            ]
        );
    }

    /// The Rust twins of the edge table's constants.
    #[cfg(feature = "network")]
    #[test]
    fn edge_constants_match_the_shader() {
        let source = assemble(VectorInput::Edges);
        for (name, value) in [
            ("EDGE_TABLE_WORDS", EDGE_TABLE_WORDS as u32),
            ("EDGE_FLAG_SIZE_MAP", EDGE_FLAG_SIZE_MAP),
            ("EDGE_FLAG_SIZE_AREA", EDGE_FLAG_SIZE_AREA),
            ("EDGE_FLAG_WIDTH_MAP", EDGE_FLAG_WIDTH_MAP),
            ("EDGE_FLAG_WIDTH_AREA", EDGE_FLAG_WIDTH_AREA),
            ("EDGE_FLAG_HEAD_ARROW", EDGE_FLAG_HEAD_ARROW),
            ("EDGE_FLAG_HEAD_BAR", EDGE_FLAG_HEAD_BAR),
            ("EDGE_BEND_PIECES", EDGE_BEND_PIECES),
        ] {
            let line = format!("const {name}: u32 = {value}u;");
            assert!(source.contains(&line), "{line}");
        }
        assert!(source.contains(&format!(
            "const DATA_PICK_KIND_EDGE: u32 = {}u;",
            crate::gpu_data_pick::DATA_PICK_KIND_EDGE
        )));
    }

    #[test]
    fn assembled_vector_shaders_parse() {
        for input in VectorInput::ALL {
            let source = assemble(input);
            if let Err(error) = wgpu::naga::front::wgsl::parse_str(&source) {
                panic!("{input:?}: {}", error.emit_to_string(&source));
            }
        }
    }
}

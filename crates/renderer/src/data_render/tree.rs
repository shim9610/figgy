//! Tree and dendrogram series (#646): the tree module, its data group and
//! the draws.
//!
//! A tree series draws from its tree column's layout record and, when it
//! names one, its distance column, both read from the column pool by the
//! tree module (`tree_columnar.wgsl`, group 3). The group holds the pool,
//! the series' params and its table: the rows of `TreeSeries::collapsed`
//! followed by the colours of `TreeSeries::node_colors` (#664), the SSOT
//! configuration copies, written into the table's mapped memory when the
//! layer is built (CLAUDE.md rule 2). Nothing per node is stored: every
//! edge, marker and wedge is placed and coloured from the record and the
//! node colour column on every draw.

/// The tree module: the line module's functions (the stroke, the polar
/// arc pieces, the lane reads) without its entries, and the tree entries.
/// Its own module, so a renderer that draws no tree never compiles it.
#[cfg(feature = "hierarchy")]
pub(crate) const TREE_SHADER_BY_SET: crate::shader_assembly::AssembledBySet = crate::shader_assembly::assembled_by_set!(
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
    "data_render/tree_columnar.wgsl",
);

/// What a tree series draws with besides `Transform` and `Style`.
///
/// GPU twin: `tree_columnar.wgsl::TreeParams`, 96 B.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct TreeParamsGpu {
    /// Nodes drawn.
    pub nodes: u32,
    /// The f32 lane base of the layout record member.
    pub record_base: u32,
    /// The f32 lane base of the distance column with [`TREE_DISTANCE`].
    pub distance_base: u32,
    pub flags: u32,
    /// Entries in the collapsed table.
    pub collapsed: u32,
    /// The picked node's row, `u32::MAX` for none.
    pub selected: u32,
    /// The deepest edge count of any node.
    pub max_depth: u32,
    /// A marker's radius in pixels, 0 without markers.
    pub node_radius_px: f32,
    /// The depth `align_tips` extends every leaf to, as a `(hi, lo)` pair.
    pub tip_depth: [f32; 2],
    /// The f32 lane base of the node colour column with
    /// [`TREE_NODE_COLORS`].
    pub color_base: u32,
    /// Colours in the table after the collapsed rows (four words each).
    pub colors: u32,
    /// Premultiplied marker colour.
    pub node_color: [f32; 4],
    /// Premultiplied wedge colour; with [`TREE_WEDGE_BY_NODE`] the factor
    /// each component of the collapsed node's colour is multiplied by.
    pub wedge_color: [f32; 4],
    /// Rows of the node colour column: a node past them keeps the series'
    /// colours.
    pub color_rows: u32,
    pub _pad: [u32; 3],
}

const _: () = assert!(std::mem::size_of::<TreeParamsGpu>() == 96);

/// `TreeParamsGpu::flags`: depths are the distance column's values.
pub const TREE_DISTANCE: u32 = 1;
/// `TreeParamsGpu::flags`: one straight edge from parent to child.
pub const TREE_SLANTED: u32 = 2;
/// `TreeParamsGpu::flags`: the depth runs along y.
pub const TREE_DEPTH_ON_Y: u32 = 4;
/// `TreeParamsGpu::flags`: every leaf extends to `tip_depth`.
pub const TREE_ALIGN_TIPS: u32 = 8;
/// `TreeParamsGpu::flags`: leaves draw a marker.
pub const TREE_NODES_LEAVES: u32 = 16;
/// `TreeParamsGpu::flags`: internal nodes draw a marker.
pub const TREE_NODES_INTERNAL: u32 = 32;
/// `TreeParamsGpu::flags`: edges take their node's colour from the table
/// (#664).
pub const TREE_NODE_COLORS: u32 = 64;
/// `TreeParamsGpu::flags`: markers take their node's colour too.
pub const TREE_DOTS_BY_NODE: u32 = 128;
/// `TreeParamsGpu::flags`: a wedge is its node's colour times
/// `wedge_color`.
pub const TREE_WEDGE_BY_NODE: u32 = 256;
/// `TreeParamsGpu::flags`: the leaves' extensions are tip leaders, drawn by
/// `vs_tree_leader` and skipped by the edge entries (#664).
pub const TREE_LEADERS: u32 = 512;

/// Instances per node of the edge draw: the riser, the depth leg and the
/// aligned tip's extension.
pub const TREE_PIECES_PER_NODE: u32 = 3;

/// Bind group layout of a tree series' data (group 3 of the tree entries
/// and of `pick_tree`): the column pool (binding 2), the params (binding 3)
/// and the table (binding 4, `array<u32>`: the collapsed rows, then four
/// premultiplied colour words per node colour). Bindings 0 and 1 are
/// the line module's value map, which no tree entry reads.
pub fn create_tree_data_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let visibility = wgpu::ShaderStages::VERTEX_FRAGMENT | wgpu::ShaderStages::COMPUTE;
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
            label: Some("figgy tree data bgl"),
            entries: &[
                buffer(2, storage),
                buffer(3, wgpu::BufferBindingType::Uniform),
                buffer(4, storage),
            ],
        },
    )
}

/// A tree series' group 3 and the counts its draws walk.
#[derive(Clone)]
pub struct TreeData {
    pub bind_group: wgpu::BindGroup,
    pub charge: crate::gpu_memory::SharedCharge,
    /// Nodes (`TreeParamsGpu::nodes`).
    pub nodes: u32,
    /// Collapsed entries (`TreeParamsGpu::collapsed`).
    pub collapsed: u32,
    /// Whether markers are drawn.
    pub dots: bool,
}

impl TreeData {
    /// Instances the edge draw issues.
    pub fn instances(&self) -> u32 {
        self.nodes.saturating_mul(TREE_PIECES_PER_NODE)
    }
}

/// Bind the pool, `params`, the collapsed rows and the node colours into
/// the tree data layout. `collapsed` and `colors` (premultiplied) go
/// straight into the table's mapping, so nothing is staged on the CPU; the
/// table is sized by its entries (one word when empty, which the shader
/// never reads). The buffers are owned by the bind group and charged as a
/// uniform.
pub fn create_tree_data_bind_group(
    device: &wgpu::Device,
    ledger: &std::sync::Arc<crate::gpu_memory::GpuLedger>,
    layout: &wgpu::BindGroupLayout,
    pool_buffer: &wgpu::Buffer,
    params: &TreeParamsGpu,
    collapsed: &[u32],
    colors: impl ExactSizeIterator<Item = [f32; 4]>,
) -> crate::Result<TreeData> {
    use crate::gpu_memory::{ChargeTally, charged_buffer, charged_buffer_init};
    const WORD: u64 = std::mem::size_of::<u32>() as u64;
    let tally = ChargeTally::new();
    let params_buf = charged_buffer_init(
        &tally,
        device,
        &wgpu::util::BufferInitDescriptor {
            label: Some("figgy tree params"),
            contents: bytemuck::bytes_of(params),
            usage: wgpu::BufferUsages::UNIFORM,
        },
    )?;
    let entries = (collapsed.len() as u64)
        .checked_add((colors.len() as u64).saturating_mul(4))
        .ok_or(crate::FiggyError::GpuResourceLimit {
            resource: "tree collapsed table",
            requested: u64::MAX,
            limit: u64::MAX / WORD,
        })?
        .max(1);
    let table = charged_buffer(
        &tally,
        device,
        &wgpu::BufferDescriptor {
            label: Some("figgy tree collapsed table"),
            size: entries
                .checked_mul(WORD)
                .ok_or(crate::FiggyError::GpuResourceLimit {
                    resource: "tree collapsed table",
                    requested: entries,
                    limit: u64::MAX / WORD,
                })?,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: true,
        },
    )?;
    {
        let mut mapped = table.slice(..).get_mapped_range_mut().map_err(|error| {
            crate::FiggyError::GpuValidation {
                resource: "tree collapsed table",
                reason: error.to_string(),
            }
        })?;
        // Mapped memory is written, never read: the rows, then each colour
        // in its four words.
        let rows = std::mem::size_of_val(collapsed);
        if rows != 0 {
            mapped
                .slice(..rows)
                .copy_from_slice(bytemuck::cast_slice(collapsed));
        }
        const COLOR: usize = std::mem::size_of::<[f32; 4]>();
        for (i, premul) in colors.enumerate() {
            let at = rows + i * COLOR;
            mapped
                .slice(at..at + COLOR)
                .copy_from_slice(bytemuck::cast_slice(&premul));
        }
    }
    table.unmap();
    let charge = crate::gpu_memory::shared_charge(
        tally,
        ledger,
        crate::gpu_memory::GpuResourceKind::Uniform,
    );
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("figgy tree data bg"),
        layout,
        entries: &[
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
                resource: table.as_entire_binding(),
            },
        ],
    });
    Ok(TreeData {
        bind_group,
        charge,
        nodes: params.nodes,
        collapsed: params.collapsed,
        dots: params.flags & (TREE_NODES_LEAVES | TREE_NODES_INTERNAL) != 0,
    })
}

/// The tree pipelines a tree layer draws with.
pub struct TreePipelines<'a> {
    pub edges: &'a wgpu::RenderPipeline,
    pub dots: &'a wgpu::RenderPipeline,
    pub wedges: &'a wgpu::RenderPipeline,
}

/// The picked node's subtree, redrawn over every series body in the
/// selection's colour and width.
pub struct TreeSelection<'a> {
    pub pipeline: &'a wgpu::RenderPipeline,
    pub style_bg: wgpu::BindGroup,
}

/// The tip leaders (#664): every leaf's extension, drawn under the edges in
/// the leader's style, one instance per node.
pub struct TreeLeaders<'a> {
    pub pipeline: &'a wgpu::RenderPipeline,
    pub style_bg: wgpu::BindGroup,
}

/// Bundle of handles for drawing one tree series.
pub struct ColumnTreeLayer<'a> {
    pub pipelines: TreePipelines<'a>,
    pub transform_bg: &'a wgpu::BindGroup,
    pub style_bg: &'a wgpu::BindGroup,
    pub data: TreeData,
    /// Strip vertices per edge instance: one stroke per polar arc piece.
    pub vertices: u32,
    /// Triangle vertices per wedge: one triangle per polar arc piece.
    pub wedge_vertices: u32,
    pub selected: Option<TreeSelection<'a>>,
    /// The nodes of the row set the series highlights (#651) and the set's
    /// length: each node's own pieces through the picked subtree's entry,
    /// its style marked (`SELECTION_ROWS_SHAPE`).
    pub highlighted: Option<(TreeSelection<'a>, u32)>,
    pub leaders: Option<TreeLeaders<'a>>,
}

/// Issue one tree series: its wedges, its edges, then its markers.
pub(crate) fn draw_tree_layer(pass: &mut wgpu::RenderPass<'_>, l: &ColumnTreeLayer<'_>) {
    if l.data.nodes == 0 {
        return;
    }
    pass.set_bind_group(0, l.transform_bg, &[]);
    pass.set_bind_group(1, l.style_bg, &[]);
    pass.set_bind_group(3, &l.data.bind_group, &[]);
    if l.data.collapsed > 0 {
        pass.set_pipeline(l.pipelines.wedges);
        pass.draw(0..l.wedge_vertices, 0..l.data.collapsed);
    }
    if let Some(leaders) = &l.leaders {
        pass.set_pipeline(leaders.pipeline);
        pass.set_bind_group(1, &leaders.style_bg, &[]);
        pass.draw(0..l.vertices, 0..l.data.nodes);
        pass.set_bind_group(1, l.style_bg, &[]);
    }
    pass.set_pipeline(l.pipelines.edges);
    pass.draw(0..l.vertices, 0..l.data.instances());
    if l.data.dots {
        pass.set_pipeline(l.pipelines.dots);
        pass.draw(0..4, 0..l.data.nodes);
    }
}

/// Issue the highlighted nodes' pieces (#651), then the picked node's
/// subtree in the selection's style: every edge instance, the ones outside
/// the subtree masked by the shader (the CPU does not know where the
/// subtree ends).
pub(crate) fn draw_tree_selection(pass: &mut wgpu::RenderPass<'_>, l: &ColumnTreeLayer<'_>) {
    if l.data.nodes == 0 {
        return;
    }
    if let Some((highlighted, rows)) = &l.highlighted {
        // Three piece instances per highlighted node; prepare refuses a set
        // whose pieces pass a draw's instance range.
        if let Some(instances) = rows.checked_mul(3) {
            pass.set_pipeline(highlighted.pipeline);
            pass.set_bind_group(0, l.transform_bg, &[]);
            pass.set_bind_group(1, &highlighted.style_bg, &[]);
            pass.set_bind_group(3, &l.data.bind_group, &[]);
            pass.draw(0..l.vertices, 0..instances);
        }
    }
    let Some(selected) = &l.selected else {
        return;
    };
    pass.set_pipeline(selected.pipeline);
    pass.set_bind_group(0, l.transform_bg, &[]);
    pass.set_bind_group(1, &selected.style_bg, &[]);
    pass.set_bind_group(3, &l.data.bind_group, &[]);
    pass.draw(0..l.vertices, 0..l.data.instances());
}

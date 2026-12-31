//! The data selection uniform: which bin, cell or level is picked.

use super::*;

pub(crate) const DATA_SELECTION_KIND_MATRIX_CELL: u32 = 2;

pub(crate) const DATA_SELECTION_KIND_CONTOUR_LEVEL: u32 = 3;

/// A triangle mesh's picked triangle (#210): `indices.y` is the triangle.
pub(crate) const DATA_SELECTION_KIND_MESH_TRIANGLE: u32 = 5;

/// A polygon series' picked polygon (#650): `indices.y` is the polygon.
pub(crate) const DATA_SELECTION_KIND_POLYGON: u32 = 6;
/// A highlighted row set's cells (#651): `indices.y` is the set's lane base
/// in the pool, `indices.z` the cells per matrix row. One instance per row.
pub(crate) const DATA_SELECTION_KIND_CELL_ROWS: u32 = 7;

/// A highlighted row set's triangles (#651): `indices.y` is the set's lane
/// base in the pool. One instance per row.
pub(crate) const DATA_SELECTION_KIND_TRIANGLE_ROWS: u32 = 8;

/// A highlighted row set's polygons (#651): `indices.y` is the set's lane
/// base in the pool. One instance per row.
pub(crate) const DATA_SELECTION_KIND_POLYGON_ROWS: u32 = 9;

/// A dimmed heat map's highlighted cells (#1040): the cells of
/// [`DATA_SELECTION_KIND_CELL_ROWS`] painted as the body paints them;
/// `color_premul` is the body's missing colour, `metrics[0]` unbounded.
pub(crate) const DATA_SELECTION_KIND_CELL_ROWS_LIT: u32 = 10;

/// A dimmed mesh's highlighted triangles (#1040): the triangles of
/// [`DATA_SELECTION_KIND_TRIANGLE_ROWS`] filled as the body fills them;
/// `color_premul` is the body's missing colour.
pub(crate) const DATA_SELECTION_KIND_TRIANGLE_ROWS_LIT: u32 = 11;

/// Small typed-selection uniform of the field overlay entries (a selected
/// cell or contour level). A selected histogram bin uses its bar `Style`
/// instead (`bar_columnar.wgsl`).
///
/// GPU twin: `common/data_pick.wgsl::DataSelection` (the bar and field
/// modules splice it; only the field module binds it), 48 bytes. It contains provenance
/// indices plus visual scalars, never reconstructed data coordinates.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct DataSelectionGpu {
    pub color_premul: [f32; 4],
    pub metrics: [f32; 4],
    pub indices: [u32; 4],
}

const _: () = assert!(std::mem::size_of::<DataSelectionGpu>() == 48);

impl DataSelectionGpu {
    pub(crate) fn from_color(color: Color) -> Self {
        let alpha = color.a.clamp(0.0, 1.0);
        Self {
            color_premul: [color.r * alpha, color.g * alpha, color.b * alpha, alpha],
            metrics: [0.0; 4],
            indices: [0; 4],
        }
    }
}

pub(crate) fn create_data_selection_bind_group_layout(
    device: &wgpu::Device,
) -> wgpu::BindGroupLayout {
    crate::gpu_compile::bind_group_layout(
        &device,
        &wgpu::BindGroupLayoutDescriptor {
            label: Some("figgy typed data selection bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 4,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        },
    )
}

pub(crate) fn create_data_selection_bind_group(
    ledger: &std::sync::Arc<crate::gpu_memory::GpuLedger>,
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    selection: &DataSelectionGpu,
) -> crate::Result<(wgpu::BindGroup, crate::gpu_memory::SharedCharge)> {
    let tally = crate::gpu_memory::ChargeTally::new();
    let buffer = crate::gpu_memory::charged_buffer_init(
        &tally,
        device,
        &wgpu::util::BufferInitDescriptor {
            label: Some("figgy typed data selection uniform"),
            contents: bytemuck::bytes_of(selection),
            usage: wgpu::BufferUsages::UNIFORM,
        },
    )?;
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("figgy typed data selection bg"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 4,
            resource: buffer.as_entire_binding(),
        }],
    });
    let charge = crate::gpu_memory::shared_charge(
        tally,
        ledger,
        crate::gpu_memory::GpuResourceKind::Uniform,
    );
    Ok((bind_group, charge))
}

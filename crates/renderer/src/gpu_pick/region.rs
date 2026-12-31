//! The region selection (#684): every row of one series drawn inside a
//! lasso or a box on the canvas, tested on the GPU and handed to the host as
//! a [`RowSelection`], a bit mask with one bit per row.
//!
//! The kernel (`gpu_pick/region_entry.wgsl`) splices the nearest-datum
//! pick's 2D placement (`nearest_project_2d.wgsl`), so a datum is tested
//! where the draw places it, and runs in the series' point picker registry
//! slot on the exact pass's layout: no new bind group or pipeline layout.
//! Group 0 binds the pool and a mask buffer made for the selection, group 1
//! the slot's query uniform, group 2 the region's vertices where the arc
//! pairs sit. One pipeline per shader set, created on the first selection.
//!
//! The renderer keeps no selection: the ticket owns the mask and its
//! readback, and the resolved [`RowSelection`] belongs to the host. As a
//! [`ColumnSource`](crate::data::ColumnSource) it uploads as a row set
//! column (`Renderer::upsert_row_set`), which a series highlights by
//! naming it in `SeriesConfig::highlight_rows` (#651).

#[cfg(feature = "genomic")]
use super::engine::pick_gpu_error;
use super::engine::{
    GPU_PICK_GATE_WORD_POINTS, create_bind_group_checked, create_buffer_checked,
    gate_dispatch_layout, lane_base, query_params,
};
use super::*;
use crate::shader_assembly::{AssembledBySet, AssemblySet, assembled_by_set};

/// The region selection module: the nearest-datum pick's flat placement
/// and the region entry.
pub(crate) const REGION_SELECT_MODULE: (&str, AssembledBySet) = (
    "figgy GPU region selection shader",
    assembled_by_set!(
        "gpu_pick/core.wgsl",
        "data_render/common/column_lanes.wgsl",
        set,
        "data_render/common/projection.wgsl",
        "data_render/common/sample_validity.wgsl",
        "data_render/common/sketch_noise.wgsl",
        "data_render/common/category_jitter.wgsl",
        "gpu_pick/category_place.wgsl",
        "gpu_pick/nearest_project_2d.wgsl",
        "gpu_pick/region_entry.wgsl",
    ),
);

/// The region selection of a series on a genomic axis (#645, #684): the
/// genomic nearest pick's placement (`nearest_project_genomic.wgsl`) with
/// the same entry, so a row is inside exactly where the genomic draw puts
/// it. Its group 2 holds the region (binding 0) beside the start table and
/// the segment columns (bindings 5 and 6). Created on the first selection
/// of a genomic series only.
#[cfg(feature = "genomic")]
pub(crate) const REGION_SELECT_GENOMIC_MODULE: (&str, AssembledBySet) = (
    "figgy GPU region selection genomic shader",
    assembled_by_set!(
        "gpu_pick/core.wgsl",
        "data_render/common/column_lanes.wgsl",
        set,
        "data_render/common/projection.wgsl",
        "data_render/common/sample_validity.wgsl",
        "data_render/common/genomic.wgsl",
        "gpu_pick/nearest_project_genomic.wgsl",
        "gpu_pick/region_entry.wgsl",
    ),
);

/// Group 2 of the genomic region kernel: the region, the start table and
/// the segment columns. Two storage buffers, as the arc group it takes the
/// place of, so a stage binds no more than the exact layout does.
#[cfg(feature = "genomic")]
const GENOMIC_REGION_ENTRIES: [wgpu::BindGroupLayoutEntry; 3] = [
    wgpu::BindGroupLayoutEntry {
        binding: 0,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    },
    wgpu::BindGroupLayoutEntry {
        binding: 5,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    },
    wgpu::BindGroupLayoutEntry {
        binding: 6,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    },
];

/// Rows per mask word the kernel writes: one `vec2<u32>`.
const REGION_WORD_ROWS: u32 = 64;

/// A region of the canvas to select data in (#684), in canvas pixels, the
/// frame [`crate::GpuPickRequest::canvas_position_px`] uses.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum SelectionRegion<'a> {
    /// A closed polygon, its last vertex joined back to the first. A row
    /// is inside by the even-odd rule, so a path that crosses itself
    /// leaves out what it encloses twice. Any vertex count: the cost of a
    /// selection grows with rows times vertices (no cap, rule 10); a host
    /// that wants a faster lasso simplifies its path. Fewer than three
    /// vertices select nothing.
    Lasso(&'a [[f32; 2]]),
    /// The box between two corners `[x0, y0, x1, y1]`, in either order.
    Box([f32; 4]),
}

/// One region selection: series `series_id` of a chart, tested against
/// `region` on the document displayed at `display_panel_px` and
/// `display_scale` (the placement a [`crate::GpuPickRequest`] carries).
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct RegionSelectRequest<'a> {
    pub series_id: &'a str,
    pub region: SelectionRegion<'a>,
    pub display_panel_px: crate::layout::Rect,
    pub display_scale: f32,
}

impl<'a> RegionSelectRequest<'a> {
    /// A selection in series `series_id` of the rows inside `region` on the
    /// document displayed at `display_panel_px` and `display_scale`.
    pub const fn new(
        series_id: &'a str,
        region: SelectionRegion<'a>,
        display_panel_px: crate::layout::Rect,
        display_scale: f32,
    ) -> Self {
        Self {
            series_id,
            region,
            display_panel_px,
            display_scale,
        }
    }
}

/// How [`RowSelection::combine`] joins another selection into one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SelectionMode {
    /// The other selection replaces this one.
    #[default]
    Replace,
    /// Rows in either (a shift-drag in common tools).
    Add,
    /// Rows in this one and not the other (an alt-drag).
    Subtract,
    /// Rows in both.
    Intersect,
}

/// The rows of one series a region selection found inside its region
/// (#684): a bit mask, one bit per row of the series as it stood when the
/// selection was submitted, owned by the host. It holds no values, only
/// which rows are selected: `ceil(n / 32)` words for `n` rows (1M rows are
/// 125 KB).
///
/// As a [`ColumnSource`](crate::data::ColumnSource) it writes its rows in
/// ascending order, so `renderer.upsert_row_set(id, &RowSetSource { rows:
/// &selection })` uploads it as a row set column that series highlight by
/// naming it in `SeriesConfig::highlight_rows` (#651).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowSelection {
    words: Vec<u32>,
    rows: u32,
    count: u32,
}

impl RowSelection {
    /// An empty selection of a series of `series_len` rows.
    pub fn empty(series_len: u32) -> Result<Self, GpuPickError> {
        let words = series_len.div_ceil(32) as usize;
        let mut mask = Vec::new();
        mask.try_reserve_exact(words)
            .map_err(|_| GpuPickError::AllocationFailed {
                resource: "region selection mask",
            })?;
        mask.resize(words, 0);
        Ok(Self {
            words: mask,
            rows: series_len,
            count: 0,
        })
    }

    /// The selection of `rows` in a series of `series_len` rows: how a
    /// host turns rows it holds (a row set it wrote, another chart's
    /// `selected_rows`) into a selection to combine with. Rows past the
    /// series' length are left out, as a row set draws nothing for them;
    /// duplicates count once.
    pub fn from_rows(
        series_len: u32,
        rows: impl IntoIterator<Item = u32>,
    ) -> Result<Self, GpuPickError> {
        let mut selection = Self::empty(series_len)?;
        for row in rows {
            if row < series_len {
                let word = &mut selection.words[(row / 32) as usize];
                let bit = 1 << (row % 32);
                selection.count += u32::from(*word & bit == 0);
                *word |= bit;
            }
        }
        Ok(selection)
    }

    /// The number of rows selected.
    pub fn len(&self) -> u32 {
        self.count
    }

    /// Whether no row is selected.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The number of rows of the series the selection was made in.
    pub fn series_len(&self) -> u32 {
        self.rows
    }

    /// Whether row `row` is selected.
    pub fn contains(&self, row: u32) -> bool {
        row < self.rows && self.words[(row / 32) as usize] & (1 << (row % 32)) != 0
    }

    /// The selected rows in ascending order; nothing is allocated.
    pub fn rows(&self) -> impl Iterator<Item = u32> + '_ {
        self.words.iter().enumerate().flat_map(|(index, &word)| {
            let base = index as u32 * 32;
            let mut bits = word;
            std::iter::from_fn(move || {
                if bits == 0 {
                    return None;
                }
                let bit = bits.trailing_zeros();
                bits &= bits - 1;
                Some(base + bit)
            })
        })
    }

    /// The selected row `steps` selected rows after `from` (before it for a
    /// negative `steps`), in data order: how a host steps through a region
    /// selection with the keyboard. `from` need not be selected; `None`
    /// starts before the first row (`steps > 0`) or after the last
    /// (`steps < 0`). `None` when no selected row lies that far.
    pub fn step(&self, from: Option<u32>, steps: i32) -> Option<u32> {
        if steps == 0 {
            return from.filter(|&row| self.contains(row));
        }
        let mut at = from;
        for _ in 0..steps.unsigned_abs() {
            at = Some(if steps > 0 {
                self.next_after(at)?
            } else {
                self.previous_before(at)?
            });
        }
        at
    }

    fn next_after(&self, from: Option<u32>) -> Option<u32> {
        let start = match from {
            Some(row) => row.checked_add(1)?,
            None => 0,
        };
        if start >= self.rows {
            return None;
        }
        let mut index = (start / 32) as usize;
        let mut word = self.words[index] & (u32::MAX << (start % 32));
        loop {
            if word != 0 {
                return Some(index as u32 * 32 + word.trailing_zeros());
            }
            index += 1;
            word = *self.words.get(index)?;
        }
    }

    fn previous_before(&self, from: Option<u32>) -> Option<u32> {
        let end = match from {
            Some(row) => row.min(self.rows),
            None => self.rows,
        };
        let last = end.checked_sub(1)?;
        let mut index = (last / 32) as usize;
        let shift = 31 - last % 32;
        let mut word = self.words[index] & (u32::MAX >> shift);
        loop {
            if word != 0 {
                return Some(index as u32 * 32 + 31 - word.leading_zeros());
            }
            index = index.checked_sub(1)?;
            word = self.words[index];
        }
    }

    /// Joins `other`, a selection in the same series, into this one by
    /// `mode`. Selections of series of different lengths are refused with
    /// [`GpuPickError::RegionNotSupported`].
    pub fn combine(
        &mut self,
        other: &RowSelection,
        mode: SelectionMode,
    ) -> Result<(), GpuPickError> {
        if other.rows != self.rows {
            return Err(GpuPickError::RegionNotSupported {
                series_id: String::new(),
                reason: "selections of series of different lengths cannot be combined",
            });
        }
        let mut count = 0u32;
        for (word, &theirs) in self.words.iter_mut().zip(&other.words) {
            *word = match mode {
                SelectionMode::Replace => theirs,
                SelectionMode::Add => *word | theirs,
                SelectionMode::Subtract => *word & !theirs,
                SelectionMode::Intersect => *word & theirs,
            };
            count += word.count_ones();
        }
        self.count = count;
        Ok(())
    }

    /// The selection read back from the kernel's mask (`mapped`: one
    /// `vec2<u32>` per 64 rows) for a series of `rows` rows.
    fn from_mask(mapped: &[u8], rows: u32) -> Result<Self, GpuPickError> {
        let mut selection = Self::empty(rows)?;
        let words: &[u32] =
            bytemuck::try_cast_slice(mapped).map_err(|_| GpuPickError::InvalidGpuResult)?;
        if words.len() < selection.words.len() {
            return Err(GpuPickError::InvalidGpuResult);
        }
        let mut count = 0u32;
        for (word, &read) in selection.words.iter_mut().zip(words) {
            *word = read;
            count += read.count_ones();
        }
        // Bits past the last row are never written; clear them anyway.
        if rows % 32 != 0
            && let Some(last) = selection.words.last_mut()
        {
            let keep = *last & ((1u32 << (rows % 32)) - 1);
            count -= (*last ^ keep).count_ones();
            *last = keep;
        }
        selection.count = count;
        Ok(selection)
    }
}

impl crate::data::ColumnSource for RowSelection {
    fn len(&self) -> usize {
        self.count as usize
    }

    fn write_pairs(&self, dst: &mut crate::data::ColumnPairWriter<'_>) {
        for (index, row) in self.rows().enumerate() {
            dst.write_value(index, f64::from(row));
        }
    }
}

/// A pending region selection: the mask, read back.
pub struct RegionSelectTicket {
    readback: Option<GpuReadback>,
    rows: u32,
    _charge: Option<GpuByteCharge>,
}

impl RegionSelectTicket {
    /// A selection that found nothing without GPU work (a region of fewer
    /// than three vertices, or an empty series).
    pub(crate) fn nothing(rows: u32) -> Self {
        Self {
            readback: None,
            rows,
            _charge: None,
        }
    }

    /// Wait for the selection, then decode it.
    pub async fn resolve(mut self) -> Result<RowSelection, GpuPickError> {
        if let Some(readback) = self.readback.as_mut() {
            readback.wait().await?;
        }
        self.finish()
    }

    /// [`Self::resolve`], polling the device on this thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn resolve_blocking(mut self) -> Result<RowSelection, GpuPickError> {
        if let Some(readback) = self.readback.as_mut() {
            readback.wait_blocking()?;
        }
        self.finish()
    }

    /// The selection if it has completed, or the ticket back, without
    /// blocking.
    pub fn try_resolve(mut self) -> Result<crate::TryResolve<RowSelection, Self>, GpuPickError> {
        if let Some(readback) = self.readback.as_mut()
            && !readback.poll_ready()?
        {
            return Ok(crate::TryResolve::Pending(self));
        }
        Ok(crate::TryResolve::Ready(self.finish()?))
    }

    fn finish(&mut self) -> Result<RowSelection, GpuPickError> {
        let rows = self.rows;
        match self.readback.as_mut() {
            None => RowSelection::empty(rows),
            Some(readback) => {
                readback.finish_checked(|mapped| RowSelection::from_mask(mapped, rows))?
            }
        }
    }
}

/// The region selection pipeline of one shader set, created on the first
/// selection.
pub(crate) struct RegionSelectPipeline {
    set: AssemblySet,
    pipeline: Option<wgpu::ComputePipeline>,
    /// The genomic kernel and its group 2 layout, on the first selection
    /// of a genomic series.
    #[cfg(feature = "genomic")]
    genomic: Option<(wgpu::ComputePipeline, wgpu::BindGroupLayout)>,
}

impl RegionSelectPipeline {
    pub(crate) fn new(set: AssemblySet) -> Self {
        Self {
            set,
            pipeline: None,
            #[cfg(feature = "genomic")]
            genomic: None,
        }
    }

    /// The shader set the pipeline is built from.
    pub(crate) fn set(&self) -> AssemblySet {
        self.set
    }

    /// Creates the pipeline, for the compile capture's coverage.
    #[cfg(test)]
    pub(crate) fn ensure_for_capture(&mut self, bundle: &PickPipelineBundle) {
        self.ensure(bundle);
        #[cfg(feature = "genomic")]
        self.ensure_genomic(bundle);
    }

    /// The genomic kernel and its group 2 layout.
    #[cfg(feature = "genomic")]
    fn ensure_genomic(
        &mut self,
        bundle: &PickPipelineBundle,
    ) -> &(wgpu::ComputePipeline, wgpu::BindGroupLayout) {
        let set = self.set;
        self.genomic.get_or_insert_with(|| {
            let bgl = crate::gpu_compile::bind_group_layout(
                &bundle.device,
                &wgpu::BindGroupLayoutDescriptor {
                    label: Some("figgy GPU region selection genomic bgl"),
                    entries: &GENOMIC_REGION_ENTRIES,
                },
            );
            let layout = crate::gpu_compile::pipeline_layout(
                &bundle.device,
                &wgpu::PipelineLayoutDescriptor {
                    label: Some("figgy GPU region selection genomic layout"),
                    bind_group_layouts: &[
                        Some(&bundle.query_data_bgl),
                        Some(&bundle.query_work_bgl),
                        Some(&bgl),
                    ],
                    immediate_size: 0,
                },
            );
            let pipeline = Self::create(
                bundle,
                set,
                REGION_SELECT_GENOMIC_MODULE,
                "figgy GPU region selection genomic pipeline",
                &layout,
            );
            (pipeline, bgl)
        })
    }

    fn ensure(&mut self, bundle: &PickPipelineBundle) -> &wgpu::ComputePipeline {
        let set = self.set;
        self.pipeline.get_or_insert_with(|| {
            Self::create(
                bundle,
                set,
                REGION_SELECT_MODULE,
                "figgy GPU region selection pipeline",
                &bundle.exact_layout,
            )
        })
    }

    /// The kernel of `module` for `set` on `layout`, named `label`.
    fn create(
        bundle: &PickPipelineBundle,
        set: AssemblySet,
        module: (&str, AssembledBySet),
        label: &str,
        layout: &wgpu::PipelineLayout,
    ) -> wgpu::ComputePipeline {
        let device = &bundle.device;
        let shader = crate::gpu_compile::shader_module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some(module.0),
                source: wgpu::ShaderSource::Wgsl(module.1.of(set).source().into()),
            },
        );
        crate::gpu_compile::compute_pipeline(
            device,
            bundle.pipeline_cache.as_ref(),
            &wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                module: &shader,
                entry_point: Some("pick_select_region"),
                // On DX12 the entry zeroes its workgroup memory itself
                // (`figgy_zero_workgroup`), as the nearest kernel does.
                compilation_options: crate::gpu_compile::workgroup_options(device),
                cache: None,
            },
        )
    }
}

/// The region's vertices in canvas pixels, checked: every coordinate
/// finite. `None` for fewer than three vertices (nothing is inside).
fn region_vertices<'a>(
    region: &'a SelectionRegion<'a>,
    corners: &'a mut [[f32; 2]; 4],
) -> Result<Option<&'a [[f32; 2]]>, GpuPickError> {
    let vertices: &[[f32; 2]] = match *region {
        SelectionRegion::Lasso(path) => path,
        SelectionRegion::Box([x0, y0, x1, y1]) => {
            *corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
            &corners[..]
        }
    };
    if vertices.iter().flatten().any(|c| !c.is_finite()) {
        return Err(GpuPickError::InvalidRegion(
            "a region vertex is not a finite canvas position",
        ));
    }
    Ok((vertices.len() >= 3).then_some(vertices))
}

impl GpuPickEngine {
    /// Submits a region selection in the registered slot of series
    /// `series_id`, placed by `slot` (a flat slot of the nearest-datum
    /// pick's plan, the one at the same registry position).
    pub(crate) fn select_region(
        &self,
        pipeline: &mut RegionSelectPipeline,
        pool: &ColumnPool,
        display_scale: f32,
        slots: &[NearestSlot],
        series_id: &str,
        region: &SelectionRegion<'_>,
    ) -> Result<RegionSelectTicket, GpuPickError> {
        let unsupported = |reason| GpuPickError::RegionNotSupported {
            series_id: series_id.to_owned(),
            reason,
        };
        if let Some(expected) = self.registry.pool_identity.as_ref()
            && !expected.same_instance(&pool.identity())
        {
            return Err(GpuPickError::ForeignColumnPool);
        }
        if slots.len() != self.registry.slots.len() {
            return Err(GpuPickError::Internal(
                "a region selection is placed by the nearest-datum plan",
            ));
        }
        let Some(index) = self
            .registry
            .slots
            .iter()
            .position(|slot| slot.identity.series_id == series_id)
        else {
            return Err(unsupported(
                "the series draws no points on the panel under the region",
            ));
        };
        let (registered, slot) = (&self.registry.slots[index], &slots[index]);
        if slot.view3d.is_some() || slot.bonds.is_some() {
            return Err(unsupported("a 3D series is not region-selectable"));
        }
        // The selection's mask is one bit per row, written a word at a
        // time; a draw order (#1040) paints its rows in another order and
        // may leave rows out.
        if self.registry.slots[index].gpu.row_order.is_some() {
            return Err(unsupported(
                "a series drawn in a draw order (draw_order) is not region-selectable",
            ));
        }
        #[cfg(not(feature = "genomic"))]
        if slot.genomic.is_some() {
            return Err(unsupported(
                "a series on a genomic axis is not region-selectable without the genomic feature",
            ));
        }
        if self.registry.pool_layout_generation != pool.layout_generation() {
            return Err(GpuPickError::StaleColumn {
                series_id: series_id.to_owned(),
                column_id: registered.gpu.x_column.clone(),
            });
        }
        Self::validate_series_columns(pool, registered)?;
        let series = &registered.gpu;
        let rows = series.point_count;
        let mut corners = [[0.0; 2]; 4];
        let Some(vertices) = region_vertices(region, &mut corners)? else {
            return Ok(RegionSelectTicket::nothing(rows));
        };
        let [_, _, width, height] = slot.query.chart_rect_px;
        if rows == 0
            || !display_scale.is_finite()
            || display_scale <= 0.0
            || !(width > 0.0 && height > 0.0)
        {
            return Ok(RegionSelectTicket::nothing(rows));
        }
        let device = &self.bundle.device;
        let limits = device.limits();
        let (words, _, dispatch_x, dispatch_y) = gate_dispatch_layout(
            rows.div_ceil(REGION_WORD_ROWS / GPU_PICK_GATE_WORD_POINTS),
            limits.max_compute_workgroups_per_dimension,
        )?;
        let mask_bytes = u64::from(words) * 8;
        // Two pairs of bounds, then the vertices.
        let region_bytes = (vertices.len() as u64 + 2) * 8;
        for (resource, requested) in [
            ("region selection mask", mask_bytes),
            ("region selection vertices", region_bytes),
        ] {
            let limit = limits
                .max_storage_buffer_binding_size
                .min(limits.max_buffer_size);
            if requested > limit {
                return Err(GpuPickError::DeviceLimit {
                    resource,
                    requested,
                    limit,
                });
            }
        }
        let tally = ChargeTally::new();
        let mask = create_buffer_checked(
            &tally,
            device,
            &wgpu::BufferDescriptor {
                label: Some("figgy GPU region selection mask"),
                size: mask_bytes,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            },
            "region selection mask",
        )?;
        let polygon = create_buffer_checked(
            &tally,
            device,
            &wgpu::BufferDescriptor {
                label: Some("figgy GPU region selection vertices"),
                size: region_bytes,
                usage: wgpu::BufferUsages::STORAGE,
                mapped_at_creation: true,
            },
            "region selection vertices",
        )?;
        {
            // Written straight into the mapped buffer (rule 3): the bounds,
            // then each vertex.
            let mut mapped = polygon
                .slice(..)
                .get_mapped_range_mut()
                .map_err(|_| GpuPickError::Gpu("the region vertices could not be mapped".into()))?;
            let (mut lo, mut hi) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
            for vertex in vertices {
                for axis in 0..2 {
                    lo[axis] = lo[axis].min(vertex[axis]);
                    hi[axis] = hi[axis].max(vertex[axis]);
                }
            }
            // The draw clips the series to its panel's data area: the
            // bounds the kernel tests first are the region's within it.
            if let Some([x, y, width, height]) = slot.clip_px {
                lo = [lo[0].max(x), lo[1].max(y)];
                hi = [hi[0].min(x + width), hi[1].min(y + height)];
            }
            for (index, point) in [&lo, &hi].into_iter().chain(vertices).enumerate() {
                mapped
                    .slice(index * 8..index * 8 + 8)
                    .copy_from_slice(bytemuck::bytes_of(point));
            }
        }
        polygon.unmap();
        let readback = create_buffer_checked(
            &tally,
            device,
            &wgpu::BufferDescriptor {
                label: Some("figgy GPU region selection readback"),
                size: mask_bytes,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            },
            "region selection readback",
        )?;
        let data_bg = create_bind_group_checked(
            device,
            &wgpu::BindGroupDescriptor {
                label: Some("figgy GPU region selection data bg"),
                layout: &self.bundle.query_data_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: pool.buffer().as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: mask.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: series.workgroup_candidates.as_entire_binding(),
                    },
                ],
            },
            "region selection data bind group",
        )?;
        // Group 2: the region, beside the genomic placement's start table
        // and segment columns for a series on a genomic axis (#645).
        let (kernel, region_bg) = match &slot.genomic {
            #[cfg(feature = "genomic")]
            Some(genomic) => {
                let (kernel, bgl) = pipeline.ensure_genomic(&self.bundle);
                let [(x_base, x_len), (y_base, y_len)] = genomic.segments;
                let segments = charged_buffer_init(
                    &tally,
                    device,
                    &wgpu::util::BufferInitDescriptor {
                        label: Some("figgy GPU region selection genomic segments"),
                        contents: bytemuck::cast_slice(&[x_base, y_base, x_len, y_len]),
                        usage: wgpu::BufferUsages::UNIFORM,
                    },
                )
                .map_err(|error| pick_gpu_error("region selection genomic segments", error))?;
                let region_bg = create_bind_group_checked(
                    device,
                    &wgpu::BindGroupDescriptor {
                        label: Some("figgy GPU region selection genomic bg"),
                        layout: bgl,
                        entries: &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: polygon.as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 5,
                                resource: genomic.starts.buffer().as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 6,
                                resource: segments.as_entire_binding(),
                            },
                        ],
                    },
                    "region selection genomic bind group",
                )?;
                (kernel, region_bg)
            }
            _ => {
                let region_bg = create_bind_group_checked(
                    device,
                    &wgpu::BindGroupDescriptor {
                        label: Some("figgy GPU region selection vertices bg"),
                        layout: &self.bundle.arc_bgl,
                        entries: &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: polygon.as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: self.bundle.arc_placeholder_buffer.as_entire_binding(),
                            },
                        ],
                    },
                    "region selection vertices bind group",
                )?;
                (pipeline.ensure(&self.bundle), region_bg)
            }
        };
        let mut params = query_params(
            series,
            series_id,
            &slot.query,
            display_scale,
            index as u32,
            [
                rows,
                lane_base(series.x_handle, series_id)?,
                lane_base(series.y_handle, series_id)?,
                series.style_index_base,
            ],
            [0, rows, rows, 0],
            false,
        );
        params.series[0] = words;
        params.series[3] = dispatch_x;
        self.bundle
            .queue
            .write_buffer(&series.query_params, 0, bytemuck::bytes_of(&params));
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("figgy GPU region selection encoder"),
        });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("figgy GPU region selection"),
                timestamp_writes: None,
            });
            pass.set_pipeline(kernel);
            pass.set_bind_group(0, &data_bg, &[]);
            pass.set_bind_group(1, &series.query_work_bg, &[]);
            pass.set_bind_group(2, &region_bg, &[]);
            pass.dispatch_workgroups(dispatch_x, dispatch_y, 1);
        }
        encoder.copy_buffer_to_buffer(&mask, 0, &readback, 0, mask_bytes);
        self.bundle.queue.submit(std::iter::once(encoder.finish()));
        Ok(RegionSelectTicket {
            readback: Some(GpuReadback::map(
                device,
                &self.bundle.health,
                &readback,
                None,
            )),
            rows,
            _charge: Some(tally.into_charge(&self.bundle.ledger, GpuResourceKind::Readback)),
        })
    }
}

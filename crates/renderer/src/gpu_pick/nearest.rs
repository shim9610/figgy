//! The nearest-datum pick (#381): each series' datum nearest to the
//! cursor, with no pick reach, and the panel's nearest among them.
//!
//! One compute kernel per column kind (`gpu_pick/nearest_entry.wgsl`, the
//! xy kind: markers, lines, error bars and stems by their anchors, point
//! vectors, streamlines, radar, ternary and monotonic envelopes), assembled
//! with one placement fragment per projection: `nearest_project_2d.wgsl`
//! (the draw's `pick_data_px` and `pick_ternary_px`),
//! `nearest_project_3d.wgsl` (the shared `common/project_3d.wgsl`) and
//! `nearest_project_genomic.wgsl` (#645, the draw's start table). The
//! kernel reads no style: there is one pipeline per projection and shader
//! set, whatever the series' styles.
//!
//! The kernel runs in the point picker's registry slots: their dispatch,
//! their per-workgroup candidates and the per-series reduction
//! (`pick_reduce_candidates`), into each slot's result buffer. Results are
//! storage buffers, so no render target is involved. The registry may hold
//! the series of several layers (the base layer and its overlays, or a
//! subplot and its overlays); each slot carries its own transform, chart
//! rectangle and, on a 3D chart, camera ([`NearestSlot`]).
//!
//! The panel's nearest datum is chosen on the CPU from the per-series
//! results (one per series, never per datum): the nearest wins whatever
//! its layer; an exact tie goes to the active layer, then to the series
//! drawn later (on top). Whether the cursor hits is not this pick's to
//! decide; the hit rule reads the drawn pixel (#381).

use super::engine::{create_bind_group_checked, create_buffer_checked, pick_gpu_error};
use super::*;
use crate::shader_assembly::{AssembledBySet, AssemblySet, assembled_by_set};

/// The xy column kind's nearest-datum module on a flat chart.
pub(crate) const NEAREST_PICK_MODULE: (&str, AssembledBySet) = (
    "figgy GPU pick nearest-datum shader",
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
        "gpu_pick/nearest_entry.wgsl",
    ),
);

/// The same kernel on a 3D chart: the column kind's second projection.
pub(crate) const NEAREST_PICK_3D_MODULE: (&str, AssembledBySet) = (
    "figgy GPU pick nearest-datum 3D shader",
    // Left out without `three_d` (#620).
    if cfg!(feature = "three_d") {
        assembled_by_set!(
            "gpu_pick/core.wgsl",
            "data_render/common/column_lanes.wgsl",
            set,
            "data_render/common/projection.wgsl",
            "data_render/common/sample_validity.wgsl",
            "data_render/common/project_3d.wgsl",
            "gpu_pick/nearest_project_3d.wgsl",
            "gpu_pick/nearest_entry.wgsl",
        )
    } else {
        AssembledBySet::COMPILED_OUT
    },
);

/// A molecule's bonds on a 3D chart (#560): the same kernel with the bond
/// placement, the segment between the two atoms each bond names. Created
/// on the first pick of a molecule series only.
pub(crate) const NEAREST_PICK_BOND_3D_MODULE: (&str, AssembledBySet) = (
    "figgy GPU pick nearest-datum bond 3D shader",
    // Left out without `molecule` (#620).
    if cfg!(feature = "molecule") {
        assembled_by_set!(
            "gpu_pick/core.wgsl",
            "data_render/common/column_lanes.wgsl",
            set,
            "data_render/common/projection.wgsl",
            "data_render/common/sample_validity.wgsl",
            "data_render/common/project_3d.wgsl",
            "data_render/molecule/molecule_element.wgsl",
            "gpu_pick/nearest_project_bond_3d.wgsl",
            "gpu_pick/nearest_entry.wgsl",
        )
    } else {
        AssembledBySet::COMPILED_OUT
    },
);

/// A series on a genomic axis (#645): the flat kernel with the genomic
/// placement, its segment columns and the panel's start table in group 2
/// (in place of the arc group, which the kernel does not read).
/// Created on the first pick of a genomic series only.
#[cfg(any(test, feature = "genomic"))]
pub(crate) const NEAREST_PICK_GENOMIC_MODULE: (&str, AssembledBySet) = (
    "figgy GPU pick nearest-datum genomic shader",
    assembled_by_set!(
        "gpu_pick/core.wgsl",
        "data_render/common/column_lanes.wgsl",
        set,
        "data_render/common/projection.wgsl",
        "data_render/common/sample_validity.wgsl",
        "data_render/common/genomic.wgsl",
        "gpu_pick/nearest_project_genomic.wgsl",
        "gpu_pick/nearest_entry.wgsl",
    ),
);

/// Group 2 of the genomic kernel: the start table and the segment columns
/// (`nearest_project_genomic.wgsl`, bindings 5 and 6).
#[cfg(feature = "genomic")]
const GENOMIC_ENTRIES: [wgpu::BindGroupLayoutEntry; 2] = [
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

/// The nearest-datum pipelines a browser renderer compiles ahead of a
/// chart's first pick (#381): the flat and the 3D projection, each with
/// the label its compile queue tracks it by (both pipelines carry the same
/// pipeline label), its module's label and its module.
#[cfg(target_arch = "wasm32")]
pub(crate) const NEAREST_PICK_COMPILES: [(&str, (&str, AssembledBySet)); 2] = [
    ("figgy GPU pick nearest-datum pipeline", NEAREST_PICK_MODULE),
    (
        "figgy GPU pick nearest-datum 3D pipeline",
        NEAREST_PICK_3D_MODULE,
    ),
];

/// Group 3 of the 3D kernel: the camera (`project_3d.wgsl`, binding 4).
const VIEW3D_ENTRIES: [wgpu::BindGroupLayoutEntry; 1] = [wgpu::BindGroupLayoutEntry {
    binding: 4,
    visibility: wgpu::ShaderStages::COMPUTE,
    ty: wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Uniform,
        has_dynamic_offset: false,
        min_binding_size: None,
    },
    count: None,
}];

/// The nearest-datum pipelines of one shader set, each created on first
/// use: the flat and the 3D projection of the xy column kind.
pub(crate) struct NearestPickPipelines {
    set: AssemblySet,
    flat: Option<wgpu::ComputePipeline>,
    view3d: Option<(wgpu::ComputePipeline, wgpu::BindGroupLayout)>,
    /// A molecule's bonds (#560), on the 3D layout.
    bonds_3d: Option<wgpu::ComputePipeline>,
    /// A genomic series (#645) and its group 3 layout.
    #[cfg(feature = "genomic")]
    genomic: Option<(wgpu::ComputePipeline, wgpu::BindGroupLayout)>,
    /// The same kernel on a compressed axis (#670), over that layout:
    /// created only by a pick of a series on one.
    #[cfg(feature = "genomic")]
    genomic_compressed: Option<wgpu::ComputePipeline>,
}

impl NearestPickPipelines {
    pub(crate) fn new(set: AssemblySet) -> Self {
        Self {
            set,
            flat: None,
            view3d: None,
            bonds_3d: None,
            #[cfg(feature = "genomic")]
            genomic: None,
            #[cfg(feature = "genomic")]
            genomic_compressed: None,
        }
    }

    /// The shader set the pipelines are built from.
    pub(crate) fn set(&self) -> AssemblySet {
        self.set
    }

    fn create(
        bundle: &PickPipelineBundle,
        set: AssemblySet,
        module: (&str, AssembledBySet),
        layout: &wgpu::PipelineLayout,
    ) -> wgpu::ComputePipeline {
        Self::create_with(bundle, set, module, layout, false)
    }

    /// [`Self::create`] with `GENOMIC_COMPRESSED` on when `compressed`
    /// (#670), for the genomic module.
    fn create_with(
        bundle: &PickPipelineBundle,
        set: AssemblySet,
        module: (&str, AssembledBySet),
        layout: &wgpu::PipelineLayout,
        compressed: bool,
    ) -> wgpu::ComputePipeline {
        let device = &bundle.device;
        let shader = crate::gpu_compile::shader_module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some(module.0),
                source: wgpu::ShaderSource::Wgsl(module.1.of(set).source().into()),
            },
        );
        let base = crate::gpu_compile::genomic_workgroup_options(device, compressed);
        crate::gpu_compile::compute_pipeline(
            device,
            bundle.pipeline_cache.as_ref(),
            &wgpu::ComputePipelineDescriptor {
                label: Some("figgy GPU pick nearest-datum pipeline"),
                layout: Some(layout),
                module: &shader,
                entry_point: Some("pick_nearest_points"),
                // On DX12 the entry zeroes its workgroup memory itself
                // (`figgy_zero_workgroup`), switched on by the override the
                // base options carry; dropping it left the memory unset.
                compilation_options: base,
                cache: None,
            },
        )
    }

    /// Whether the flat chart's pipeline has been created.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn has_flat(&self) -> bool {
        self.flat.is_some()
    }

    /// Whether the 3D chart's pipeline has been created.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn has_3d(&self) -> bool {
        self.view3d.is_some()
    }

    /// The flat chart's pipeline.
    pub(crate) fn ensure(&mut self, bundle: &PickPipelineBundle) -> &wgpu::ComputePipeline {
        let set = self.set;
        self.flat.get_or_insert_with(|| {
            Self::create(bundle, set, NEAREST_PICK_MODULE, &bundle.exact_layout)
        })
    }

    /// The bond pipeline of a molecule (#560), on the 3D chart's layout.
    pub(crate) fn ensure_bonds_3d(
        &mut self,
        bundle: &PickPipelineBundle,
    ) -> &wgpu::ComputePipeline {
        // The camera group layout is the atoms' 3D kernel's: a molecule's
        // pick runs both.
        let view_bgl = self.ensure_3d(bundle).1.clone();
        let set = self.set;
        self.bonds_3d.get_or_insert_with(|| {
            Self::create(
                bundle,
                set,
                NEAREST_PICK_BOND_3D_MODULE,
                &Self::layout_3d(bundle, &view_bgl),
            )
        })
    }

    /// The genomic kernel and its group 3 layout (#645).
    #[cfg(feature = "genomic")]
    pub(crate) fn ensure_genomic(
        &mut self,
        bundle: &PickPipelineBundle,
    ) -> &(wgpu::ComputePipeline, wgpu::BindGroupLayout) {
        let set = self.set;
        self.genomic.get_or_insert_with(|| {
            let bgl = crate::gpu_compile::bind_group_layout(
                &bundle.device,
                &wgpu::BindGroupLayoutDescriptor {
                    label: Some("figgy GPU pick nearest-datum genomic bgl"),
                    entries: &GENOMIC_ENTRIES,
                },
            );
            let layout = crate::gpu_compile::pipeline_layout(
                &bundle.device,
                &wgpu::PipelineLayoutDescriptor {
                    label: Some("figgy GPU pick nearest-datum genomic layout"),
                    bind_group_layouts: &[
                        Some(&bundle.query_data_bgl),
                        Some(&bundle.query_work_bgl),
                        Some(&bgl),
                    ],
                    immediate_size: 0,
                },
            );
            (
                Self::create(bundle, set, NEAREST_PICK_GENOMIC_MODULE, &layout),
                bgl,
            )
        })
    }

    /// The genomic kernel on a compressed axis (#670), over the genomic
    /// kernel's layout, created on the first pick of a series on one.
    #[cfg(feature = "genomic")]
    pub(crate) fn ensure_genomic_compressed(
        &mut self,
        bundle: &PickPipelineBundle,
    ) -> &wgpu::ComputePipeline {
        let set = self.set;
        let bgl = self.ensure_genomic(bundle).1.clone();
        self.genomic_compressed.get_or_insert_with(|| {
            let layout = crate::gpu_compile::pipeline_layout(
                &bundle.device,
                &wgpu::PipelineLayoutDescriptor {
                    label: Some("figgy GPU pick nearest-datum genomic layout"),
                    bind_group_layouts: &[
                        Some(&bundle.query_data_bgl),
                        Some(&bundle.query_work_bgl),
                        Some(&bgl),
                    ],
                    immediate_size: 0,
                },
            );
            Self::create_with(bundle, set, NEAREST_PICK_GENOMIC_MODULE, &layout, true)
        })
    }

    /// The 3D kernels' layout over the camera group `view_bgl`.
    fn layout_3d(
        bundle: &PickPipelineBundle,
        view_bgl: &wgpu::BindGroupLayout,
    ) -> wgpu::PipelineLayout {
        crate::gpu_compile::pipeline_layout(
            &bundle.device,
            &wgpu::PipelineLayoutDescriptor {
                label: Some("figgy GPU pick nearest-datum 3D layout"),
                bind_group_layouts: &[
                    Some(&bundle.query_data_bgl),
                    Some(&bundle.query_work_bgl),
                    Some(&bundle.arc_bgl),
                    Some(view_bgl),
                ],
                immediate_size: 0,
            },
        )
    }

    /// The 3D chart's pipeline and its camera group layout.
    pub(crate) fn ensure_3d(
        &mut self,
        bundle: &PickPipelineBundle,
    ) -> &(wgpu::ComputePipeline, wgpu::BindGroupLayout) {
        let set = self.set;
        self.view3d.get_or_insert_with(|| {
            let device = &bundle.device;
            let view_bgl = crate::gpu_compile::bind_group_layout(
                device,
                &wgpu::BindGroupLayoutDescriptor {
                    label: Some("figgy GPU pick nearest-datum camera bgl"),
                    entries: &VIEW3D_ENTRIES,
                },
            );
            let layout = Self::layout_3d(bundle, &view_bgl);
            (
                Self::create(bundle, set, NEAREST_PICK_3D_MODULE, &layout),
                view_bgl,
            )
        })
    }
}

/// How one registry slot is placed: the query of the panel that draws the
/// series (its transform and chart rectangle, the cursor), the layer it is
/// drawn on, and on a 3D chart the panel's camera mapped onto the cursor's
/// pixel with the slot's height column as (f32-lane base, length).
#[derive(Clone)]
pub(crate) struct NearestSlot {
    pub(crate) query: GpuPickQuery,
    pub(crate) layer: crate::LayerRef,
    pub(crate) view3d: Option<(crate::data_render::surface_mesh::View3dGpu, (u32, u32))>,
    /// A molecule's bond slot (#560): its registry columns are the bond
    /// endpoint columns, and this names the atoms' x and y lane bases and
    /// the atom count (the heights are `view3d`'s). Placed by the bond
    /// kernel; its datum is a bond.
    pub(crate) bonds: Option<NearestBonds>,
    /// A series on a genomic axis (#645): placed by the genomic kernel.
    pub(crate) genomic: Option<NearestGenomic>,
    /// The panel's data area in canvas pixels `(x, y, width, height)`,
    /// where the draw clips the series: a region selection (#684) selects
    /// nothing outside it. The pick itself does not read it.
    #[cfg_attr(not(feature = "region_select"), allow(dead_code))]
    pub(crate) clip_px: Option<[f32; 4]>,
}

/// What a genomic series' slot reads (#645): its x and y segment columns
/// as (lane base, length), a length of 0 for an axis that is not genomic,
/// and the panel's start table, borrowed from a view that holds it or
/// written for the pick ([`crate::data_render::GenomicStarts`]).
#[derive(Clone)]
#[cfg_attr(not(feature = "genomic"), allow(dead_code))]
pub(crate) struct NearestGenomic {
    pub(crate) segments: [(u32, u32); 2],
    pub(crate) starts: NearestStarts,
}

/// The start table a genomic slot binds (#645): a view's, or one written
/// for the pick, charged while the slot holds it.
#[derive(Clone)]
#[cfg_attr(not(feature = "genomic"), allow(dead_code))]
pub(crate) struct NearestStarts {
    buffer: wgpu::Buffer,
    _charge: Option<crate::gpu_memory::SharedCharge>,
    /// Whether an axis of the table compresses (#670): its kernels are the
    /// compressed ones.
    compressed: bool,
}

#[cfg_attr(not(feature = "genomic"), allow(dead_code))]
impl NearestStarts {
    /// A table a view holds and charges.
    pub(crate) fn held(buffer: &wgpu::Buffer, compressed: bool) -> Self {
        Self {
            buffer: buffer.clone(),
            _charge: None,
            compressed,
        }
    }

    /// A table written for this pick.
    pub(crate) fn written(table: crate::gpu_memory::TrackedBuffer, compressed: bool) -> Self {
        Self {
            buffer: (*table).clone(),
            _charge: Some(table.shared_charge()),
            compressed,
        }
    }

    /// Whether an axis of the table compresses (#670).
    pub(crate) fn compressed(&self) -> bool {
        self.compressed
    }

    /// The table's buffer, for a range bar pick's group 0.
    #[cfg_attr(not(feature = "bar"), allow(dead_code))]
    pub(crate) fn buffer(&self) -> &wgpu::Buffer {
        &self.buffer
    }
}

/// The atoms a molecule's bond slot reads (#560), or the residues of a
/// cartoon's trace slot (#562, [`Self::trace`]): their x and y lane
/// bases, their count, and what their drawn radii are made of (the element
/// column, the radius column's lane base plus one or 0 for none, the
/// representation's scale or fixed radius, and box units per data unit), so
/// the bond is measured outside the balls at its ends.
#[derive(Clone, Copy, Debug)]
pub(crate) struct NearestBonds {
    pub(crate) x_base: u32,
    pub(crate) y_base: u32,
    pub(crate) atoms: u32,
    pub(crate) element_base: u32,
    pub(crate) radius_base_plus_one: u32,
    pub(crate) atom_scale: f32,
    pub(crate) fixed_radius: f32,
    pub(crate) radius_to_box: f32,
    /// A cartoon's trace slot (#562): `x_base`, `y_base` and `atoms` are
    /// its residues', `element_base` is its chain column's lane base plus
    /// one (0 for none), and the radii are unused. Its datum is a residue
    /// (a point), not a bond.
    pub(crate) trace: bool,
}

/// One series' datum nearest to the cursor.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct NearestDatum {
    /// The layer the series is drawn on.
    pub layer: crate::LayerRef,
    pub source_id: Option<String>,
    pub series_id: String,
    /// The datum's logical index (a monotonic series' sample index).
    pub point_index: usize,
    /// Its screen distance to the cursor in canvas pixels.
    pub distance_px: f32,
    /// Whether the datum is a molecule's bond (#560): `point_index` is then
    /// the bond's row. A point hit never answers a bond; the typed pick
    /// does (`PickedData::MoleculeBond`).
    pub bond: bool,
}

impl NearestDatum {
    /// The datum `point_index` of series `series_id` (read from source
    /// `source_id`) on `layer`, `distance_px` canvas pixels from the cursor.
    pub fn new(
        layer: crate::LayerRef,
        source_id: Option<String>,
        series_id: String,
        point_index: usize,
        distance_px: f32,
    ) -> Self {
        Self {
            layer,
            source_id,
            series_id,
            point_index,
            distance_px,
            bond: false,
        }
    }
}

/// A resolved nearest-datum pick: every series' nearest datum, in drawing
/// order, and the nearest of them (an exact tie to the active layer, then
/// to the series drawn later). A series the draw places nothing of has no
/// entry.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct NearestPick {
    pub nearest: Option<NearestDatum>,
    pub per_series: Vec<NearestDatum>,
}

/// A pending nearest-datum pick: each series' result, read back.
pub struct NearestPickTicket {
    readback: Option<GpuReadback>,
    identities: Arc<[PickIdentity]>,
    /// Each slot's layer, by registry position.
    layers: Vec<crate::LayerRef>,
    /// Whether each slot holds a molecule's bonds (#560), by registry
    /// position.
    bonds: Vec<bool>,
    active: crate::LayerRef,
    pub(crate) monotonic: Vec<crate::renderer::MonotonicPickRows>,
    _charge: Option<GpuByteCharge>,
}

impl NearestPickTicket {
    fn none() -> Self {
        Self {
            readback: None,
            identities: Arc::from([]),
            layers: Vec::new(),
            bonds: Vec::new(),
            active: crate::LayerRef::Base,
            monotonic: Vec::new(),
            _charge: None,
        }
    }

    /// Wait for the pick, then decode it.
    pub async fn resolve(mut self) -> Result<NearestPick, GpuPickError> {
        if let Some(readback) = self.readback.as_mut() {
            readback.wait().await?;
        }
        self.finish()
    }

    /// [`Self::resolve`], polling the device on this thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn resolve_blocking(mut self) -> Result<NearestPick, GpuPickError> {
        if let Some(readback) = self.readback.as_mut() {
            readback.wait_blocking()?;
        }
        self.finish()
    }

    /// The pick if it has completed, or the ticket back, without blocking.
    pub fn try_resolve(mut self) -> Result<crate::TryResolve<NearestPick, Self>, GpuPickError> {
        if let Some(readback) = self.readback.as_mut()
            && !readback.poll_ready()?
        {
            return Ok(crate::TryResolve::Pending(self));
        }
        Ok(crate::TryResolve::Ready(self.finish()?))
    }

    pub(crate) async fn wait(&mut self) -> Result<(), GpuPickError> {
        if let Some(readback) = self.readback.as_mut() {
            readback.wait().await?;
        }
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn wait_blocking(&mut self) -> Result<(), GpuPickError> {
        if let Some(readback) = self.readback.as_mut() {
            readback.wait_blocking()?;
        }
        Ok(())
    }

    pub(crate) fn poll_ready(&mut self) -> Result<bool, GpuPickError> {
        match self.readback.as_mut() {
            Some(readback) => Ok(readback.poll_ready()?),
            None => Ok(true),
        }
    }

    /// The series order (registry identity position) of `datum`.
    pub(crate) fn series_order(&self, datum: &NearestDatum) -> u32 {
        self.identities
            .iter()
            .position(|identity| {
                identity.series_id == datum.series_id && identity.source_id == datum.source_id
            })
            .map_or(0, |order| order as u32)
    }

    pub(crate) fn decode(&mut self) -> Result<NearestPick, GpuPickError> {
        self.finish()
    }

    fn finish(&mut self) -> Result<NearestPick, GpuPickError> {
        let series = self.layers.len();
        let Some(readback) = self.readback.as_mut() else {
            return Ok(NearestPick::default());
        };
        let mut per_series = Vec::new();
        per_series
            .try_reserve_exact(series)
            .map_err(|_| GpuPickError::AllocationFailed {
                resource: "nearest pick result",
            })?;
        let identities = &self.identities;
        let layers = &self.layers;
        let bonds = &self.bonds;
        let monotonic = &self.monotonic;
        let size = CANDIDATE_BYTES as usize;
        readback.finish_checked(|mapped| -> Result<(), GpuPickError> {
            for (slot, layer) in layers.iter().enumerate() {
                let candidate =
                    *bytemuck::from_bytes::<PickCandidateGpu>(&mapped[slot * size..][..size]);
                if candidate.valid != 1 {
                    continue;
                }
                if !candidate.distance_px.is_finite() {
                    return Err(GpuPickError::InvalidGpuResult);
                }
                let identity = identities
                    .get(candidate.series_order as usize)
                    .ok_or(GpuPickError::InvalidGpuResult)?;
                // A monotonic series' row maps back to the logical index of
                // the kept point it was uploaded from (#271).
                let point_index = match monotonic
                    .iter()
                    .find(|rows| rows.series_id == identity.series_id)
                {
                    Some(rows) => match rows.logical(candidate.point_index as usize) {
                        Some(index) => index,
                        None => continue,
                    },
                    None => candidate.point_index as usize,
                };
                per_series.push(NearestDatum {
                    layer: *layer,
                    source_id: identity.source_id.clone(),
                    series_id: identity.series_id.clone(),
                    point_index,
                    distance_px: candidate.distance_px,
                    bond: bonds.get(slot).copied().unwrap_or(false),
                });
            }
            Ok(())
        })??;
        let active = self.active;
        let nearest = per_series
            .iter()
            .fold(None::<&NearestDatum>, |best, datum| match best {
                None => Some(datum),
                Some(best) if datum.distance_px != best.distance_px => {
                    Some(if datum.distance_px < best.distance_px {
                        datum
                    } else {
                        best
                    })
                }
                // An exact tie: the active layer, then the later series.
                Some(best) if best.layer == active && datum.layer != active => Some(best),
                Some(_) => Some(datum),
            })
            .cloned();
        Ok(NearestPick {
            nearest,
            per_series,
        })
    }
}

/// A series an ink mask slot names (#381): the identity of the series that
/// inked the texel, as its panel draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InkSeries {
    pub(crate) source_id: Option<String>,
    pub(crate) series_id: String,
}

/// The series that owns the drawn ink nearest to a pick's cursor (#381):
/// the topmost series drawn at that texel, with the layer it is drawn on.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct InkOwner {
    pub layer: crate::LayerRef,
    pub source_id: Option<String>,
    pub series_id: String,
}

/// One ink mask a pick reads (#381).
pub(crate) struct InkMaskRead<'a> {
    pub(crate) texture: &'a wgpu::Texture,
    /// The canvas pixel of the mask's texel 0.
    pub(crate) origin: [i64; 2],
    /// The layer the mask's panel draws.
    pub(crate) layer: crate::LayerRef,
    /// Which of two masks wins an exact distance tie: the higher (the
    /// active layer first, then the panel drawn later).
    pub(crate) rank: u64,
    /// The series its slots name ([`crate::renderer`]'s `InkMask::owners`).
    pub(crate) owners: &'a Arc<[InkSeries]>,
}

/// One mask's part of an ink read: the texels of the window that fall on
/// the panel, copied at `offset` of the readback, `bytes_per_row` apart.
pub(crate) struct InkWindow {
    /// The canvas pixel of the copy's first texel.
    pub(crate) origin: [i64; 2],
    pub(crate) size: [u32; 2],
    pub(crate) offset: u64,
    pub(crate) bytes_per_row: u32,
    pub(crate) layer: crate::LayerRef,
    pub(crate) rank: u64,
    pub(crate) owners: Arc<[InkSeries]>,
}

/// The bytes of one ink mask texel (`R32Uint`).
const INK_TEXEL_BYTES: u32 = 4;

/// The ink around the cursor (#381): every pickable panel's ink mask
/// texels within the pick's reach, read back. The cursor hits when any
/// texel with ink lies within `reach` canvas pixels of it (the distance
/// from the cursor to the texel's square; a reach of 0 is the texel under
/// the cursor), and the owner of the nearest such texel decides the hit.
pub(crate) struct InkRead {
    readback: GpuReadback,
    windows: Vec<InkWindow>,
    cursor: [f32; 2],
    reach: f32,
    _charge: GpuByteCharge,
}

impl InkRead {
    /// The texel window of a pick at `cursor` with `reach`, as canvas pixel
    /// bounds `[x0, y0, x1, y1)`.
    pub(crate) fn bounds(cursor: [f32; 2], reach: f32) -> [i64; 4] {
        let [x, y] = cursor.map(f64::from);
        let r = f64::from(reach);
        [
            (x - r).floor() as i64,
            (y - r).floor() as i64,
            (x + r).floor() as i64 + 1,
            (y + r).floor() as i64 + 1,
        ]
    }

    /// Copy each mask's texel window that meets the pick's bounds, and
    /// request the read.
    pub(crate) fn submit(
        bundle: &PickEngineHandles<'_>,
        masks: &[InkMaskRead<'_>],
        cursor: [f32; 2],
        reach: f32,
    ) -> Result<Option<Self>, GpuPickError> {
        let [bx0, by0, bx1, by1] = Self::bounds(cursor, reach);
        let mut windows = Vec::new();
        windows
            .try_reserve_exact(masks.len())
            .map_err(|_| GpuPickError::AllocationFailed {
                resource: "ink read windows",
            })?;
        let mut size = 0u64;
        let mut copies = Vec::new();
        copies
            .try_reserve_exact(masks.len())
            .map_err(|_| GpuPickError::AllocationFailed {
                resource: "ink read windows",
            })?;
        for (index, mask) in masks.iter().enumerate() {
            let origin = mask.origin;
            let x0 = bx0.max(origin[0]);
            let y0 = by0.max(origin[1]);
            let x1 = bx1.min(origin[0] + i64::from(mask.texture.width()));
            let y1 = by1.min(origin[1] + i64::from(mask.texture.height()));
            if x0 >= x1 || y0 >= y1 {
                continue;
            }
            let width = (x1 - x0) as u32;
            let height = (y1 - y0) as u32;
            let bytes_per_row = (width * INK_TEXEL_BYTES)
                .div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
                * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
            windows.push(InkWindow {
                origin: [x0, y0],
                size: [width, height],
                offset: size,
                bytes_per_row,
                layer: mask.layer,
                rank: mask.rank,
                owners: Arc::clone(mask.owners),
            });
            copies.push(index);
            size += u64::from(bytes_per_row) * u64::from(height);
        }
        if windows.is_empty() {
            return Ok(None);
        }
        let tally = ChargeTally::new();
        let buffer = create_buffer_checked(
            &tally,
            bundle.device,
            &wgpu::BufferDescriptor {
                label: Some("figgy GPU pick ink readback"),
                size,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            },
            "ink readback",
        )?;
        let mut encoder = bundle
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("figgy GPU pick ink read"),
            });
        for (window, &index) in windows.iter().zip(&copies) {
            let mask = &masks[index];
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: mask.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: (window.origin[0] - mask.origin[0]) as u32,
                        y: (window.origin[1] - mask.origin[1]) as u32,
                        z: 0,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: window.offset,
                        bytes_per_row: Some(window.bytes_per_row),
                        rows_per_image: Some(window.size[1]),
                    },
                },
                wgpu::Extent3d {
                    width: window.size[0],
                    height: window.size[1],
                    depth_or_array_layers: 1,
                },
            );
        }
        bundle.queue.submit(std::iter::once(encoder.finish()));
        Ok(Some(Self {
            readback: GpuReadback::map(bundle.device, bundle.health, &buffer, None),
            windows,
            cursor,
            reach,
            _charge: tally.into_charge(bundle.ledger, GpuResourceKind::Readback),
        }))
    }

    pub(crate) async fn wait(&mut self) -> Result<(), GpuPickError> {
        Ok(self.readback.wait().await?)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn wait_blocking(&mut self) -> Result<(), GpuPickError> {
        Ok(self.readback.wait_blocking()?)
    }

    pub(crate) fn poll_ready(&mut self) -> Result<bool, GpuPickError> {
        Ok(self.readback.poll_ready()?)
    }

    /// After a wait: the owner of the inked texel nearest to the cursor
    /// within the reach, or `None` when no texel in reach has ink. An exact
    /// distance tie goes to the mask of higher rank (the active layer, then
    /// the panel drawn later), then to the higher slot (the series drawn
    /// later).
    pub(crate) fn owner(&mut self) -> Result<Option<InkOwner>, GpuPickError> {
        let windows = &self.windows;
        let [cx, cy] = self.cursor;
        let reach2 = self.reach * self.reach;
        let best = self.readback.finish_checked(|mapped| {
            // (distance², rank, slot, window)
            let mut best: Option<(f32, u64, u32, usize)> = None;
            for (at, window) in windows.iter().enumerate() {
                for row in 0..window.size[1] {
                    let start =
                        window.offset as usize + row as usize * window.bytes_per_row as usize;
                    let texels =
                        &mapped[start..start + window.size[0] as usize * INK_TEXEL_BYTES as usize];
                    let y = (window.origin[1] + i64::from(row)) as f32;
                    for (column, texel) in texels.chunks_exact(INK_TEXEL_BYTES as usize).enumerate()
                    {
                        let slot = u32::from_le_bytes([texel[0], texel[1], texel[2], texel[3]]);
                        if slot == 0 {
                            continue;
                        }
                        let x = (window.origin[0] + column as i64) as f32;
                        let dx = (x - cx).max(cx - (x + 1.0)).max(0.0);
                        let dy = (y - cy).max(cy - (y + 1.0)).max(0.0);
                        let d2 = dx * dx + dy * dy;
                        if d2 > reach2 {
                            continue;
                        }
                        let better = best.is_none_or(|(bd2, brank, bslot, _)| {
                            d2 < bd2 || (d2 == bd2 && (window.rank, slot) > (brank, bslot))
                        });
                        if better {
                            best = Some((d2, window.rank, slot, at));
                        }
                    }
                }
            }
            best
        })?;
        Ok(best.and_then(|(_, _, slot, at)| {
            let window = &windows[at];
            let series = window.owners.get(slot as usize - 1)?;
            Some(InkOwner {
                layer: window.layer,
                source_id: series.source_id.clone(),
                series_id: series.series_id.clone(),
            })
        }))
    }
}

/// What an ink read borrows from the picker's device bundle.
pub(crate) struct PickEngineHandles<'a> {
    pub(crate) device: &'a wgpu::Device,
    pub(crate) queue: &'a wgpu::Queue,
    pub(crate) health: &'a crate::renderer::DeviceHealth,
    pub(crate) ledger: &'a Arc<GpuLedger>,
}

impl GpuPickEngine {
    /// The device handles an ink read submits with.
    pub(crate) fn handles(&self) -> PickEngineHandles<'_> {
        PickEngineHandles {
            device: &self.bundle.device,
            queue: &self.bundle.queue,
            health: &self.bundle.health,
            ledger: &self.bundle.ledger,
        }
    }
}

impl GpuPickEngine {
    /// The nearest-datum pick of the registered series, each placed by its
    /// [`NearestSlot`] (one per registry slot, in registry order), with no
    /// reach: every datum the draw places is a candidate. `active` is the
    /// layer an exact tie between layers goes to.
    pub(crate) fn pick_nearest(
        &self,
        pipelines: &mut NearestPickPipelines,
        pool: &ColumnPool,
        display_scale: f32,
        slots: &[NearestSlot],
        active: crate::LayerRef,
    ) -> Result<NearestPickTicket, GpuPickError> {
        if !display_scale.is_finite() || display_scale <= 0.0 {
            return Ok(NearestPickTicket::none());
        }
        if let Some(expected) = self.registry.pool_identity.as_ref()
            && !expected.same_instance(&pool.identity())
        {
            return Err(GpuPickError::ForeignColumnPool);
        }
        if self.registry.slots.is_empty() {
            return Ok(NearestPickTicket::none());
        }
        if slots.len() != self.registry.slots.len() {
            return Err(GpuPickError::Internal(
                "a nearest-datum pick places every registered slot",
            ));
        }
        if self.registry.pool_layout_generation != pool.layout_generation() {
            let first = &self.registry.slots[0];
            return Err(GpuPickError::StaleColumn {
                series_id: first.identity.series_id.clone(),
                column_id: first.gpu.x_column.clone(),
            });
        }
        for slot in slots {
            let [x, y] = slot.query.canvas_position_px;
            let [_, _, width, height] = slot.query.chart_rect_px;
            if !x.is_finite() || !y.is_finite() || !(width > 0.0 && height > 0.0) {
                return Ok(NearestPickTicket::none());
            }
        }
        let device = &self.bundle.device;
        let tally = ChargeTally::new();
        // Each 3D slot's camera group: the camera is per panel, so per
        // slot; flat slots bind none.
        let mut cameras = Vec::new();
        cameras
            .try_reserve_exact(slots.len())
            .map_err(|_| GpuPickError::AllocationFailed {
                resource: "nearest pick cameras",
            })?;
        for slot in slots {
            #[cfg(feature = "genomic")]
            if let Some(genomic) = &slot.genomic {
                let bgl = pipelines.ensure_genomic(&self.bundle).1.clone();
                let [(x_base, x_len), (y_base, y_len)] = genomic.segments;
                let buffer = charged_buffer_init(
                    &tally,
                    device,
                    &wgpu::util::BufferInitDescriptor {
                        label: Some("figgy GPU pick nearest-datum genomic segments"),
                        contents: bytemuck::cast_slice(&[x_base, y_base, x_len, y_len]),
                        usage: wgpu::BufferUsages::UNIFORM,
                    },
                )
                .map_err(|error| pick_gpu_error("nearest pick genomic segments", error))?;
                cameras.push(Some(create_bind_group_checked(
                    device,
                    &wgpu::BindGroupDescriptor {
                        label: Some("figgy GPU pick nearest-datum genomic bg"),
                        layout: &bgl,
                        entries: &[
                            wgpu::BindGroupEntry {
                                binding: 5,
                                resource: genomic.starts.buffer.as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 6,
                                resource: buffer.as_entire_binding(),
                            },
                        ],
                    },
                    "nearest pick genomic bind group",
                )?));
                continue;
            }
            let camera = match &slot.view3d {
                None => None,
                Some((view, _)) => {
                    let view_bgl = pipelines.ensure_3d(&self.bundle).1.clone();
                    let buffer = charged_buffer_init(
                        &tally,
                        device,
                        &wgpu::util::BufferInitDescriptor {
                            label: Some("figgy GPU pick nearest-datum camera"),
                            contents: bytemuck::bytes_of(view),
                            usage: wgpu::BufferUsages::UNIFORM,
                        },
                    )
                    .map_err(|error| pick_gpu_error("nearest pick camera", error))?;
                    Some(create_bind_group_checked(
                        device,
                        &wgpu::BindGroupDescriptor {
                            label: Some("figgy GPU pick nearest-datum camera bg"),
                            layout: &view_bgl,
                            entries: &[wgpu::BindGroupEntry {
                                binding: 4,
                                resource: buffer.as_entire_binding(),
                            }],
                        },
                        "nearest pick camera bind group",
                    )?)
                }
            };
            cameras.push(camera);
        }
        let flat = slots
            .iter()
            .any(|slot| slot.view3d.is_none() && slot.genomic.is_none())
            .then(|| pipelines.ensure(&self.bundle).clone());
        // A slot on a compressed axis takes the compressed kernel (#670),
        // created only when one is picked.
        let on_genomic = |compressed: bool| {
            slots.iter().any(|slot| {
                slot.genomic
                    .as_ref()
                    .is_some_and(|genomic| genomic.starts.compressed() == compressed)
            })
        };
        #[cfg(feature = "genomic")]
        let genomic = on_genomic(false).then(|| pipelines.ensure_genomic(&self.bundle).0.clone());
        #[cfg(feature = "genomic")]
        let genomic_compressed =
            on_genomic(true).then(|| pipelines.ensure_genomic_compressed(&self.bundle).clone());
        #[cfg(not(feature = "genomic"))]
        let (genomic, genomic_compressed): (
            Option<wgpu::ComputePipeline>,
            Option<wgpu::ComputePipeline>,
        ) = {
            let _ = on_genomic;
            (None, None)
        };
        let view3d = slots
            .iter()
            .any(|slot| slot.view3d.is_some() && slot.bonds.is_none())
            .then(|| pipelines.ensure_3d(&self.bundle).0.clone());
        // A molecule's bonds (#560): created on the first pick that has one.
        let bonds_3d = slots
            .iter()
            .any(|slot| slot.bonds.is_some())
            .then(|| pipelines.ensure_bonds_3d(&self.bundle).clone());
        let mut layers = Vec::new();
        layers
            .try_reserve_exact(slots.len())
            .map_err(|_| GpuPickError::AllocationFailed {
                resource: "nearest pick layers",
            })?;
        for ((series_order, registered), slot) in self.registry.slots.iter().enumerate().zip(slots)
        {
            Self::validate_series_columns(pool, registered)?;
            let series = &registered.gpu;
            let mut params = query_params(
                series,
                &registered.identity.series_id,
                &slot.query,
                display_scale,
                series_order as u32,
                [
                    series.point_count,
                    lane_base(series.x_handle, &registered.identity.series_id)?,
                    lane_base(series.y_handle, &registered.identity.series_id)?,
                    series.style_index_base,
                ],
                [0, series.point_count, series.point_count, 0],
                false,
            );
            // A 3D slot's heights, where a flat ternary series reads its
            // third component (a 3D chart is never ternary).
            if let Some((_, (base, len))) = slot.view3d {
                params.size_map[2] = base;
                params.size_map[3] = len;
            }
            // A molecule's bond slot reads its atoms where a point vector
            // reads its components (a bond slot has none).
            if let Some(bonds) = slot.bonds {
                params.vector = [bonds.x_base, bonds.y_base, bonds.atoms, bonds.element_base];
                params.vector_px = [
                    bonds.atom_scale,
                    bonds.fixed_radius,
                    bonds.radius_to_box,
                    if bonds.trace { 1.0 } else { 0.0 },
                ];
                // The line's reserved lane (a bond slot draws no line).
                params.line[3] = bonds.radius_base_plus_one;
            }
            self.bundle
                .queue
                .write_buffer(&series.query_params, 0, bytemuck::bytes_of(&params));
            layers.push(slot.layer);
        }
        let mut bonds = Vec::new();
        bonds
            .try_reserve_exact(slots.len())
            .map_err(|_| GpuPickError::AllocationFailed {
                resource: "nearest pick bond slots",
            })?;
        // A cartoon's trace slot (#562) answers residues, as points.
        bonds.extend(
            slots
                .iter()
                .map(|slot| slot.bonds.is_some_and(|bonds| !bonds.trace)),
        );
        let readback = create_buffer_checked(
            &tally,
            device,
            &wgpu::BufferDescriptor {
                label: Some("figgy GPU pick nearest-datum readback"),
                size: CANDIDATE_BYTES * slots.len() as u64,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            },
            "nearest pick readback",
        )?;
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("figgy GPU pick nearest-datum encoder"),
        });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("figgy GPU pick nearest-datum scan"),
                timestamp_writes: None,
            });
            for ((registered, slot), camera) in self.registry.slots.iter().zip(slots).zip(&cameras)
            {
                let series = &registered.gpu;
                let pipeline = match (&slot.view3d, slot.bonds, &flat, &view3d, &bonds_3d) {
                    _ if let Some(on) = &slot.genomic => if on.starts.compressed() {
                        &genomic_compressed
                    } else {
                        &genomic
                    }
                    .as_ref()
                    .ok_or(GpuPickError::InvalidGpuResult)?,
                    (Some(_), Some(_), _, _, Some(bonds)) => bonds,
                    (None, None, Some(flat), _, _) => flat,
                    (Some(_), None, _, Some(view3d), _) => view3d,
                    _ => return Err(GpuPickError::InvalidGpuResult),
                };
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &series.query_data_bg, &[]);
                pass.set_bind_group(1, &series.query_work_bg, &[]);
                // A genomic slot's group takes the arc group's place.
                if slot.genomic.is_some() {
                    if let Some(group) = camera {
                        pass.set_bind_group(2, group, &[]);
                    }
                } else {
                    pass.set_bind_group(2, &self.bundle.arc_placeholder, &[]);
                    if let Some(camera) = camera {
                        pass.set_bind_group(3, camera, &[]);
                    }
                }
                pass.dispatch_workgroups(series.dispatch_x, series.dispatch_y, 1);
            }
        }
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("figgy GPU pick nearest-datum per-series reduction"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.bundle.reduce);
            for registered in &self.registry.slots {
                pass.set_bind_group(0, &registered.gpu.reduce_bg, &[]);
                pass.dispatch_workgroups(1, 1, 1);
            }
        }
        for (index, registered) in self.registry.slots.iter().enumerate() {
            encoder.copy_buffer_to_buffer(
                &registered.gpu.result,
                0,
                &readback,
                index as u64 * CANDIDATE_BYTES,
                CANDIDATE_BYTES,
            );
        }
        self.bundle.queue.submit(std::iter::once(encoder.finish()));
        Ok(NearestPickTicket {
            readback: Some(GpuReadback::map(
                device,
                &self.bundle.health,
                &readback,
                None,
            )),
            identities: Arc::clone(&self.registry.identities),
            layers,
            bonds,
            active,
            monotonic: Vec::new(),
            _charge: Some(tally.into_charge(&self.bundle.ledger, GpuResourceKind::Readback)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn transform(max: f32) -> ScatterTransform {
        ScatterTransform {
            data_min: [0.0, 0.0],
            data_max: [max, max],
            data_min_lo: [0.0; 2],
            data_max_lo: [0.0; 2],
            scale_log: [0.0; 2],
            pixel_to_ndc: [0.02; 2],
            data_to_panel_scale: [1.0; 2],
            data_to_panel_offset: [0.0; 2],
            style_params: [[0.0; 4]; 3],
            polar_angle: [0.0; 4],
            polar_extent: [0.0; 4],
            ternary_lt: [0.0; 4],
            ternary_r: [0.0; 4],
            breaks: crate::data_render::NO_BREAKS,
            break_info: crate::data_render::NO_BREAK_INFO,
            scale_prob: crate::data_render::NO_PROBABILITY,
            marker_window: crate::data_render::NO_MARKER_WINDOW,
            fade: crate::data_render::NO_FADE,
        }
    }

    fn slot(transform: ScatterTransform, cursor: [f32; 2]) -> NearestSlot {
        NearestSlot {
            query: GpuPickQuery {
                transform,
                chart_rect_px: [0.0, 0.0, 100.0, 100.0],
                data_area_px: None,
                canvas_position_px: cursor,
                max_distance_px: 0.0,
                draw_style: GpuPickDrawStyle::PRECISE,
            },
            layer: crate::LayerRef::Base,
            view3d: None,
            bonds: None,
            genomic: None,
            clip_px: None,
        }
    }

    fn markers(id: &str, x: &str, y: &str) -> GpuPickSeriesDescriptor<'static> {
        GpuPickSeriesDescriptor {
            source_id: None,
            series_id: id.to_owned(),
            x_column: x.into(),
            y_column: y.into(),
            scatter: Some(GpuPickScatter {
                base_radius_px: 3.0,
                base_shape_id: 5,
                outline_half_px: crate::data_render::MARKER_STROKE_HALF_PX,
                outlined: false,
                style_map: None,
                size_map: None,
            }),
            line_width_px: None,
            line_closed: false,
            pixel_offset: [0.0, 0.0],
            path_arrows: None,
            line_interpolation: crate::data_config::LineInterpolation::Linear,
            line_style: crate::line::LineStylePreset::Solid,
            vector: None,
            errorbar: None,
            area: None,
            category_jitter: None,
            ternary_c: None,
            ternary_region: false,
            draw_order: None,
            stem: None,
        }
    }

    fn pool_with(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        ledger: &Arc<GpuLedger>,
        columns: &[(&str, Vec<f32>)],
    ) -> ColumnPool {
        let ctx = || crate::data_render::GpuAllocCtx::new(device, queue, ledger);
        let bytes: usize = columns.iter().map(|(_, v)| v.len() * 8 + 1024).sum();
        let mut pool = ColumnPool::new(ctx(), bytes as u64).unwrap();
        for (id, values) in columns {
            pool.add_column((*id).into(), &values.clone(), ctx())
                .unwrap();
        }
        pool
    }

    fn pick(engine: &GpuPickEngine, pool: &ColumnPool, slots: &[NearestSlot]) -> NearestPick {
        let mut pipelines = NearestPickPipelines::new(AssemblySet::Full);
        engine
            .pick_nearest(&mut pipelines, pool, 1.0, slots, crate::LayerRef::Base)
            .unwrap()
            .resolve_blocking()
            .unwrap()
    }

    /// Rule 10: a series past the size the exact pass scans directly
    /// (`GPU_PICK_DIRECT_SCAN_POINTS`), dispatched over two dimensions,
    /// answers its nearest datum by its original index; nothing caps it.
    #[test]
    fn a_series_past_the_direct_scan_size_answers_its_original_index() {
        let Some((device, queue)) = crate::data_render::shared_device() else {
            return;
        };
        let ledger = Arc::new(GpuLedger::new());
        let count = GPU_PICK_DIRECT_SCAN_POINTS as usize * 3 + 17;
        let xs: Vec<f32> = (0..count).map(|i| ((i * 2_053) % count) as f32).collect();
        let ys: Vec<f32> = (0..count).map(|i| ((i * 12_337) % count) as f32).collect();
        let target = count / 3;
        let max = (count - 1) as f32;
        let cursor = [xs[target] / max * 100.0, (1.0 - ys[target] / max) * 100.0];
        let pool = pool_with(&device, &queue, &ledger, &[("bx", xs), ("by", ys)]);
        let mut engine = GpuPickEngine::new(device, queue).unwrap();
        engine
            .add_series(&pool, markers("big", "bx", "by"))
            .unwrap();
        // Over two dimensions, as a device with a small per-dimension limit
        // dispatches it.
        let groups = engine.registry.slots[0]
            .gpu
            .gate_word_count
            .div_ceil(GPU_PICK_WORKGROUP_SIZE);
        engine.registry.slots[0].gpu.dispatch_x = 1;
        engine.registry.slots[0].gpu.dispatch_y = groups;
        let picked = pick(&engine, &pool, &[slot(transform(max), cursor)]);
        let nearest = picked.nearest.expect("an answer");
        assert_eq!(nearest.point_index, target);
        // The datum's centre, up to f32 rounding of the projection.
        assert!(nearest.distance_px < 1.0e-3, "{nearest:?}");
    }

    /// A datum the draw does not place (non-finite, or non-positive on a
    /// logarithmic axis) is never the answer, however near; within a
    /// series an exact tie goes to the later index (drawn on top); and
    /// every series answers, nearest first across them.
    #[test]
    fn unplaced_data_never_answer_and_ties_go_on_top() {
        let Some((device, queue)) = crate::data_render::shared_device() else {
            return;
        };
        let ledger = Arc::new(GpuLedger::new());
        let pool = pool_with(
            &device,
            &queue,
            &ledger,
            &[
                ("ax", vec![50.0, f32::NAN, 20.0, 20.0]),
                ("ay", vec![50.0, 50.0, 80.0, 80.0]),
                ("bx", vec![10.0, 90.0]),
                ("by", vec![10.0, 90.0]),
            ],
        );
        let mut engine = GpuPickEngine::new(device.clone(), queue.clone()).unwrap();
        engine.add_series(&pool, markers("a", "ax", "ay")).unwrap();
        engine.add_series(&pool, markers("b", "bx", "by")).unwrap();
        let t = transform(100.0);
        // On the NaN's would-be place, (x=?, y=50): index 0 at x=50 is
        // the nearest placed datum of `a`.
        let picked = pick(
            &engine,
            &pool,
            &[slot(t, [49.0, 50.0]), slot(t, [49.0, 50.0])],
        );
        let a = &picked.per_series[0];
        assert_eq!((a.series_id.as_str(), a.point_index), ("a", 0));
        assert_eq!(picked.per_series.len(), 2);
        // On the twin points (20, 80): the later index.
        let picked = pick(
            &engine,
            &pool,
            &[slot(t, [20.0, 20.0]), slot(t, [20.0, 20.0])],
        );
        let nearest = picked.nearest.expect("an answer");
        assert_eq!((nearest.series_id.as_str(), nearest.point_index), ("a", 3));
        // A logarithmic axis does not place a non-positive value.
        let mut log = transform(2.0);
        log.data_min = [0.0, -1.0];
        log.scale_log = [0.0, 1.0];
        let pool_log = pool_with(
            &device,
            &queue,
            &ledger,
            &[("lx", vec![1.0, 1.0]), ("ly", vec![-5.0, 10.0])],
        );
        let mut engine_log = GpuPickEngine::new(device.clone(), queue.clone()).unwrap();
        engine_log
            .add_series(&pool_log, markers("log", "lx", "ly"))
            .unwrap();
        let picked = pick(&engine_log, &pool_log, &[slot(log, [50.0, 100.0])]);
        assert_eq!(picked.nearest.map(|d| d.point_index), Some(1));
    }
}

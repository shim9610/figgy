//! Byte accounting for tracked GPU allocations.
//!
//! The column pool reports its own slab/backup bytes. This ledger tracks
//! participating allocations outside it, such as panel/MSAA/export targets,
//! readbacks, arc/pick scratch and style buffers; the renderer adds the pool
//! row when reporting. It does not intercept every device allocation. Lazy
//! Milkyway/Constellation style textures, host-owned resources and driver
//! internals are excluded. See [`crate::Renderer::gpu_memory_usage`] and
//! [`crate::Renderer::set_memory_budget`] for report and budget scope.
//!
//! Why a ledger instead of walking the live objects: buffers deliberately
//! disappear into bind groups (`line_arc::ArcScratch` names only the two
//! buffers `dispatch` writes — wgpu keeps the rest alive through the bind
//! group), so a walk over named fields would under-report exactly where the
//! per-series scratch lives. Charging at the allocation and crediting at the
//! owner's `Drop` retires those bytes; nothing has to expose a handle it does not
//! otherwise need.
//!
//! Accounting rules for tracked resources:
//!
//! 1. **Released is not free yet.** A dropped handle moves its bytes from
//!    `live` to `retired` rather than out of the report, because wgpu defers
//!    the device-side release until the queue drains. A submission boundary
//!    snapshots retired bytes and tracked handles; only that submission's
//!    completion destroys those resources and credits them.
//! 2. **Read counters at the decision.** [`GpuLedger::snapshot`] rereads atomic
//!    counters rather than a cached estimate. These independent relaxed loads
//!    are not a transaction across concurrent retirement/completion, and a
//!    snapshot does not reserve bytes for a future allocation.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

/// Number of rows in a [`GpuMemoryUsage`] report.
pub const GPU_RESOURCE_KIND_COUNT: usize = 16;

/// Complete byte inputs for a side-effect-free resident admission check.
///
/// `column_value_counts` names only columns that still have to enter the pool.
/// A viewport subset is valid only when the caller has already proved that all
/// required halo and global context is included. The check counts every value
/// as one `(hi, lo)` pair after its column's 16-byte header: the widest
/// storage, which streamed promotion always uses. A single-lane column takes
/// at most that much.
#[derive(Clone, Copy, Debug)]
pub struct ResidentAdmissionRequest<'a> {
    pub column_value_counts: &'a [u64],
    /// Bytes in the requested working set that are already resident and
    /// therefore count against its policy cap but not as a new allocation.
    pub already_resident_working_set_bytes: u64,
    /// Persistent non-column buffers that the resident representation still
    /// has to allocate (arc/field/errorbar or other derived state). Keeping the
    /// constituent sizes lets the renderer enforce the device ceiling itself;
    /// the admission check also sums them for working-set and budget accounting.
    pub derived_buffer_sizes: &'a [u64],
    /// Temporary bytes, other than the upload staging and pool relayout that
    /// figgy calculates itself, which coexist during the atomic transition.
    pub transition_headroom_bytes: u64,
    /// Policy cap for the resident working set. This is deliberately distinct
    /// from the renderer-wide memory budget.
    pub working_set_limit_bytes: u64,
}

/// The budget of a promotion of streamed columns into the resident pool
/// (#498), for [`crate::Renderer::resident_admission_for_streamed_columns`]
/// and [`crate::Renderer::promote_streamed_columns_to_resident`]: a
/// [`ResidentAdmissionRequest`] whose column lengths the bindings give.
/// [`Self::new`] sets the working-set cap; every other field starts at zero
/// or empty.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct StreamedAdmission<'a> {
    /// Bytes in the requested working set that are already resident and
    /// therefore count against its policy cap but not as a new allocation.
    pub already_resident_working_set_bytes: u64,
    /// Persistent non-column buffers that the resident representation
    /// still has to allocate.
    pub derived_buffer_sizes: &'a [u64],
    /// Temporary bytes, other than the upload staging and pool relayout
    /// that figgy calculates itself, which coexist during the transition.
    pub transition_headroom_bytes: u64,
    /// Policy cap for the resident working set.
    pub working_set_limit_bytes: u64,
}

impl<'a> StreamedAdmission<'a> {
    /// A promotion capped at `working_set_limit_bytes`.
    pub fn new(working_set_limit_bytes: u64) -> Self {
        Self {
            already_resident_working_set_bytes: 0,
            derived_buffer_sizes: &[],
            transition_headroom_bytes: 0,
            working_set_limit_bytes,
        }
    }

    /// The bytes of the working set already resident.
    pub fn with_already_resident_working_set_bytes(self, bytes: u64) -> Self {
        Self {
            already_resident_working_set_bytes: bytes,
            ..self
        }
    }

    /// The derived buffers the resident form allocates.
    pub fn with_derived_buffer_sizes(self, sizes: &'a [u64]) -> Self {
        Self {
            derived_buffer_sizes: sizes,
            ..self
        }
    }

    /// The temporary bytes of the transition.
    pub fn with_transition_headroom_bytes(self, bytes: u64) -> Self {
        Self {
            transition_headroom_bytes: bytes,
            ..self
        }
    }
}

/// Why a resident resource request is or is not statically admissible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ResidentAdmissionStatus {
    /// Every declared cap admits the request. GPU allocation remains fallible.
    Admissible,
    /// No renderer-wide budget was declared, so WebGPU device limits alone
    /// cannot prove that enough physical memory is available.
    MemoryBudgetUnset,
    /// A logical column cannot be addressed by the renderer's global index.
    ColumnLengthLimitExceeded { column: usize, length: u64 },
    /// One derived buffer crosses the device's legal buffer/storage ceiling.
    DerivedBufferLimitExceeded { buffer: usize, bytes: u64 },
    /// A checked byte calculation overflowed.
    ArithmeticOverflow,
    /// Resident columns plus persistent derived resources cross the explicit
    /// working-set policy cap.
    WorkingSetLimitExceeded,
    /// A column or the resulting pool would cross the device's legal buffer
    /// and storage-binding ceiling.
    DeviceBufferLimitExceeded,
    /// The current pool layout cannot serve the request and its configured
    /// defragmentation/growth policies do not permit making room.
    PoolCapacityUnavailable,
    /// The full transition peak crosses the renderer-wide host budget.
    MemoryBudgetExceeded,
}

/// Auditable result of [`crate::Renderer::resident_admission`].
///
/// This is a static admission result, not a reservation: another allocation
/// can consume budget after the call, and the eventual WebGPU allocation can
/// still fail. The committing transition must repeat the same checks at its
/// allocation boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ResidentAdmission {
    pub status: ResidentAdmissionStatus,
    /// ALIGN-padded bytes occupied by the requested columns in ColumnPool.
    pub resident_column_bytes: u64,
    /// Newly admitted column/derived bytes plus already-resident working-set
    /// bytes.
    pub resident_working_set_bytes: u64,
    /// Sum of the declared persistent derived buffers.
    pub derived_resident_bytes: u64,
    /// Upload staging that coexists with the pool and source streaming state.
    /// Bounded range promotion includes both staging and work upload slots.
    pub upload_staging_bytes: u64,
    pub pool_capacity_before: u64,
    pub pool_capacity_after: u64,
    /// A new relayout/growth buffer that must coexist at transition peak.
    pub pool_transition_bytes: u64,
    pub pool_free_bytes: u64,
    pub pool_largest_free_bytes: u64,
    /// Live plus retired bytes at the instant of the check.
    pub current_gpu_bytes: u64,
    /// Current bytes plus every candidate, staging, derived, and caller-declared
    /// transition allocation that must coexist before atomic publication.
    pub transition_peak_bytes: u64,
    pub working_set_limit_bytes: u64,
    pub memory_budget_bytes: Option<u64>,
    pub device_buffer_limit_bytes: u64,
}

impl ResidentAdmission {
    pub fn is_admissible(&self) -> bool {
        self.status == ResidentAdmissionStatus::Admissible
    }
}

/// Accounting categories for tracked GPU allocations.
///
/// One row per kind in the report, so a memory regression names the
/// subsystem that caused it instead of a single opaque total.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[non_exhaustive]
pub enum GpuResourceKind {
    /// The column pool's slab and defragmentation backup, its growth
    /// candidates and its upload staging, charged to the ledger as the pool
    /// creates them (#160).
    ColumnPool,
    /// Per-panel grid and decoration textures.
    PanelTexture,
    /// Multisampled render attachment for the window or an export.
    MsaaTarget,
    /// Offscreen colour target for `render_to_*`.
    ExportTarget,
    /// `MAP_READ` buffers for export readback, pick results, and GPU extents.
    Readback,
    /// Per-series arc-scan prefix, carry, chunk sums, and star-pass state.
    ArcScan,
    /// GPU errorbar/extent reduction scratch.
    ErrorbarScratch,
    /// GPU pick candidate, gate-mask, and style buffers.
    PickScratch,
    /// Transform / style / params uniforms and small style-row storage.
    Uniform,
    /// Baked lookup textures (PSF, blackbody, colormap) and the annotation
    /// marks' 1×1 empty atlas, which lives as long as the renderer.
    Lut,
    /// A field's grid `(base, len)` table, contour levels, colourmap stops,
    /// per-level colours and per-block contour lookup metadata.
    /// Proportional to the grid's **column count**, so it is a real term in the
    /// scaling curve rather than a constant — which is why it has its own row
    /// instead of sharing `Uniform`.
    FieldTable,
    /// Contour label candidates, selected anchors, indirect args, params and
    /// the CPU-baked label atlas.
    ContourScratch,
    /// Bounded streaming chunk staging and work buffers, outside the resident pool.
    StreamingUpload,
    /// Chart-local packed source rows for an exact current-view resident cache.
    ViewResident,
    /// The map tile arena (#699): resident tile payloads, as the importer
    /// wrote them.
    MapTiles,
    /// The map label atlas (#699 phase 5): each baked label's distance
    /// field and its cell table, shared by a renderer's map charts.
    MapLabels,
}

impl GpuResourceKind {
    /// Every kind, in report order.
    pub const ALL: &'static [GpuResourceKind] = &[
        GpuResourceKind::ColumnPool,
        GpuResourceKind::PanelTexture,
        GpuResourceKind::MsaaTarget,
        GpuResourceKind::ExportTarget,
        GpuResourceKind::Readback,
        GpuResourceKind::ArcScan,
        GpuResourceKind::ErrorbarScratch,
        GpuResourceKind::PickScratch,
        GpuResourceKind::Uniform,
        GpuResourceKind::Lut,
        GpuResourceKind::FieldTable,
        GpuResourceKind::ContourScratch,
        GpuResourceKind::StreamingUpload,
        GpuResourceKind::ViewResident,
        GpuResourceKind::MapTiles,
        GpuResourceKind::MapLabels,
    ];

    /// Row index in a [`GpuMemoryUsage`] report.
    pub const fn index(self) -> usize {
        match self {
            GpuResourceKind::ColumnPool => 0,
            GpuResourceKind::PanelTexture => 1,
            GpuResourceKind::MsaaTarget => 2,
            GpuResourceKind::ExportTarget => 3,
            GpuResourceKind::Readback => 4,
            GpuResourceKind::ArcScan => 5,
            GpuResourceKind::ErrorbarScratch => 6,
            GpuResourceKind::PickScratch => 7,
            GpuResourceKind::Uniform => 8,
            GpuResourceKind::Lut => 9,
            GpuResourceKind::FieldTable => 10,
            GpuResourceKind::ContourScratch => 11,
            GpuResourceKind::StreamingUpload => 12,
            GpuResourceKind::ViewResident => 13,
            GpuResourceKind::MapTiles => 14,
            GpuResourceKind::MapLabels => 15,
        }
    }

    /// Stable name for reports and test failure messages.
    pub const fn label(self) -> &'static str {
        match self {
            GpuResourceKind::ColumnPool => "column pool",
            GpuResourceKind::PanelTexture => "panel texture",
            GpuResourceKind::MsaaTarget => "msaa target",
            GpuResourceKind::ExportTarget => "export target",
            GpuResourceKind::Readback => "readback",
            GpuResourceKind::ArcScan => "arc scan",
            GpuResourceKind::ErrorbarScratch => "errorbar scratch",
            GpuResourceKind::PickScratch => "pick scratch",
            GpuResourceKind::Uniform => "uniform",
            GpuResourceKind::Lut => "lut",
            GpuResourceKind::FieldTable => "field table",
            GpuResourceKind::ContourScratch => "contour scratch",
            GpuResourceKind::StreamingUpload => "streaming upload",
            GpuResourceKind::ViewResident => "view resident",
            GpuResourceKind::MapTiles => "map tiles",
            GpuResourceKind::MapLabels => "map labels",
        }
    }
}

// Every `[_; GPU_RESOURCE_KIND_COUNT]` row table is indexed by
// `GpuResourceKind::index`, and the report walks `ALL` by position: the
// index of `ALL[i]` is `i`, so `index` maps the listed kinds one to one onto
// the rows (#152).
const _: () = assert!(kinds_are_listed_in_row_order());

/// Whether `ALL` has one entry per row and `GpuResourceKind::ALL[i].index() == i`
/// for every `i`.
const fn kinds_are_listed_in_row_order() -> bool {
    if GpuResourceKind::ALL.len() != GPU_RESOURCE_KIND_COUNT {
        return false;
    }
    let mut i = 0;
    while i < GpuResourceKind::ALL.len() {
        if GpuResourceKind::ALL[i].index() != i {
            return false;
        }
        i += 1;
    }
    true
}

/// Exact byte cost of a live texture, samples and mip levels included.
pub fn texture_bytes(texture: &wgpu::Texture) -> u64 {
    texture_extent_bytes(
        texture.width(),
        texture.height(),
        texture.depth_or_array_layers(),
        texture.format(),
        texture.sample_count(),
        texture.mip_level_count(),
    )
}

/// Exact byte cost of a texture described but not yet created.
///
/// Used where the charge has to be computed before the resource exists (a
/// pre-allocation budget check) and where the descriptor is the only thing at
/// hand. Test support: the renderer charges created textures.
#[cfg(test)]
pub(crate) fn texture_desc_bytes(desc: &wgpu::TextureDescriptor<'_>) -> u64 {
    texture_extent_bytes(
        desc.size.width,
        desc.size.height,
        desc.size.depth_or_array_layers,
        desc.format,
        desc.sample_count,
        desc.mip_level_count,
    )
}

fn texture_extent_bytes(
    width: u32,
    height: u32,
    layers: u32,
    format: wgpu::TextureFormat,
    sample_count: u32,
    mip_level_count: u32,
) -> u64 {
    // `block_copy_size(None)` is `None` only for depth/stencil combinations
    // figgy never allocates; charge those 4 bytes per texel rather than
    // silently reporting zero.
    let block_bytes = u64::from(format.block_copy_size(None).unwrap_or(4));
    let (block_w, block_h) = format.block_dimensions();
    let samples = u64::from(sample_count.max(1));
    let layers = u64::from(layers.max(1));
    let mut total = 0u64;
    for level in 0..mip_level_count.max(1) {
        let w = (width >> level).max(1);
        let h = (height >> level).max(1);
        let blocks_x = u64::from(w.div_ceil(block_w.max(1)));
        let blocks_y = u64::from(h.div_ceil(block_h.max(1)));
        total = total.saturating_add(
            blocks_x
                .saturating_mul(blocks_y)
                .saturating_mul(layers)
                .saturating_mul(block_bytes)
                .saturating_mul(samples),
        );
    }
    total
}

/// Owns the actual allocation until the submission boundary is drained.
/// Drop also handles renderer teardown when no live charge retains the ledger.
#[derive(Debug)]
enum RetiredResource {
    Buffer(wgpu::Buffer),
    Texture(wgpu::Texture),
    #[cfg(test)]
    Probe(Arc<std::sync::atomic::AtomicUsize>),
}
impl Drop for RetiredResource {
    fn drop(&mut self) {
        match self {
            Self::Buffer(buffer) => buffer.destroy(),
            Self::Texture(texture) => texture.destroy(),
            #[cfg(test)]
            Self::Probe(drops) => {
                drops.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

/// Keep the handle and its credit together across concurrent owner drops.
#[derive(Debug)]
struct RetiredAllocation {
    kind: GpuResourceKind,
    bytes: u64,
    resource: RetiredResource,
}

pub(crate) struct RetirementBatch {
    bytes: [u64; GPU_RESOURCE_KIND_COUNT],
    resources: Vec<RetiredResource>,
}
impl RetirementBatch {
    pub(crate) fn is_empty(&self) -> bool {
        self.resources.is_empty() && self.bytes.iter().all(|bytes| *bytes == 0)
    }
}

/// Running GPU byte counts and the memory budget of one device bundle
/// ([`crate::RendererDevice`]), shared by every renderer built from it (#160).
///
/// Counters remain atomic. Final tracked owners queue physical resources for
/// destruction at the host's submission/completion boundary. Ownership crosses
/// an atomic queue without a renderer mutex. Queue publication may spin/yield
/// under contention; this is not a wait-free or frame-time guarantee.
#[derive(Debug)]
pub struct GpuLedger {
    pending_resources: concurrent_queue::ConcurrentQueue<RetiredAllocation>,
    live: [AtomicU64; GPU_RESOURCE_KIND_COUNT],
    retired: [RetiredBytes; GPU_RESOURCE_KIND_COUNT],
    creations: [AtomicU64; GPU_RESOURCE_KIND_COUNT],
    peak_bytes: AtomicU64,
    /// The host's ceiling for [`Self::total_bytes`], read only while
    /// `budget_set` is true. Two atomics rather than a sentinel, so a budget
    /// of `u64::MAX` bytes stays distinct from no budget: resident admission
    /// refuses a promotion when none is set.
    budget: AtomicU64,
    budget_set: AtomicBool,
    /// Frames open on this bundle: one for each renderer built from it that
    /// holds a [`FrameGuard`](crate::FrameGuard) open (#512). The bundle
    /// retires only while it is zero, so a frame one renderer holds open is
    /// never retired by another renderer's boundary.
    open_frames: AtomicU32,
}

/// Fixed-size, generation-free accounting for pending and submitted retirements.
/// The total never drops when a batch is detached. A completion owns only its
/// exact byte count, so it cannot credit a later retirement.
#[derive(Debug, Default)]
pub(crate) struct RetiredBytes {
    total: AtomicU64,
    pending: AtomicU64,
}

impl RetiredBytes {
    // The byte counters saturate: a u64 of bytes cannot overflow from real
    // allocations, and these run from `Drop` paths that cannot report one.
    pub(crate) fn retire(&self, bytes: u64) {
        self.add_total(bytes);
        self.pending
            .update(Ordering::Release, Ordering::Relaxed, |n| {
                n.saturating_add(bytes)
            });
    }

    // Physical resources carry their own pending credit in the queue entry.
    // Publishing it through the independent byte-only counter could let a
    // completion credit bytes before the corresponding handle was drained.
    fn add_total(&self, bytes: u64) {
        self.total
            .update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                n.saturating_add(bytes)
            });
    }

    pub(crate) fn total(&self) -> u64 {
        self.total.load(Ordering::Relaxed)
    }

    pub(crate) fn take_pending(&self) -> u64 {
        self.pending.swap(0, Ordering::AcqRel)
    }

    pub(crate) fn complete(&self, bytes: u64) {
        // A completion owns exactly the bytes its batch took, so it never
        // exceeds the total; saturating as `remove_live` does keeps a
        // mis-paired credit at zero instead of wrapping.
        self.total
            .update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                n.saturating_sub(bytes)
            });
    }
}

#[cfg(feature = "test-internals")]
impl Default for GpuLedger {
    fn default() -> Self {
        Self::new()
    }
}

impl GpuLedger {
    /// A fresh ledger with no budget, for the renderer's own tests
    /// (`test-internals`, #497): a host's ledger is its
    /// [`RendererDevice`](crate::RendererDevice)'s.
    #[cfg(feature = "test-internals")]
    pub fn new() -> Self {
        Self::empty()
    }

    /// A fresh ledger with no budget: the one a device bundle starts with.
    #[cfg(not(feature = "test-internals"))]
    pub(crate) fn new() -> Self {
        Self::empty()
    }

    fn empty() -> Self {
        Self {
            // host-alloc: W1-d
            pending_resources: concurrent_queue::ConcurrentQueue::unbounded(),
            live: std::array::from_fn(|_| AtomicU64::new(0)),
            retired: std::array::from_fn(|_| RetiredBytes::default()),
            creations: std::array::from_fn(|_| AtomicU64::new(0)),
            peak_bytes: AtomicU64::new(0),
            budget: AtomicU64::new(u64::MAX),
            budget_set: AtomicBool::new(false),
            open_frames: AtomicU32::new(0),
        }
    }

    /// Count a frame a renderer of this bundle opened (#512).
    pub(crate) fn open_frame(&self) {
        // Saturating: a count of `u32::MAX` open frames cannot be reached by
        // real renderers, and this must not wrap to zero.
        self.open_frames
            .update(Ordering::AcqRel, Ordering::Acquire, |n| n.saturating_add(1));
    }

    /// Uncount a frame a renderer of this bundle closed (#512).
    pub(crate) fn close_frame(&self) {
        self.open_frames
            .update(Ordering::AcqRel, Ordering::Acquire, |n| n.saturating_sub(1));
    }

    /// Whether any renderer of this bundle holds a frame open (#512).
    pub(crate) fn frame_open(&self) -> bool {
        self.open_frames.load(Ordering::Acquire) > 0
    }

    /// The device's memory budget: `None` when device limits are the only
    /// bound.
    pub fn budget(&self) -> Option<u64> {
        // Acquire pairs with the Release in `set_budget`, so a set flag is
        // never read beside the value it replaced.
        self.budget_set
            .load(Ordering::Acquire)
            .then(|| self.budget.load(Ordering::Relaxed))
    }

    /// The device's memory budget as the bound a check compares against:
    /// `u64::MAX` when there is none.
    pub fn budget_limit(&self) -> u64 {
        self.budget().unwrap_or(u64::MAX)
    }

    /// Set the device's memory budget for every renderer that shares this
    /// ledger. Never evicts what is held.
    pub fn set_budget(&self, budget: Option<u64>) {
        match budget {
            Some(bytes) => {
                self.budget.store(bytes, Ordering::Relaxed);
                self.budget_set.store(true, Ordering::Release);
            }
            None => self.budget_set.store(false, Ordering::Release),
        }
    }

    /// Charge `bytes` to `kind` and count one creation.
    ///
    /// Called at the allocation, so the creation count is exactly "how many
    /// GPU objects this scenario made" — the number the allocation gate
    /// asserts against.
    pub fn record_alloc(&self, kind: GpuResourceKind, bytes: u64) {
        let i = kind.index();
        self.live[i].fetch_add(bytes, Ordering::Relaxed);
        self.creations[i].fetch_add(1, Ordering::Relaxed);
        self.bump_peak();
    }

    /// Move `bytes` from live to retired: the handle is gone, the device may
    /// still hold the memory until the queue drains.
    pub fn record_retire(&self, kind: GpuResourceKind, bytes: u64) {
        let i = kind.index();
        self.retired[i].retire(bytes);
        self.remove_live(kind, bytes);
    }

    fn remove_live(&self, kind: GpuResourceKind, bytes: u64) {
        // Saturating so a mis-paired credit reports zero rather than wrapping
        // to a nonsense total that would refuse every later allocation.
        self.live[kind.index()].update(Ordering::Relaxed, Ordering::Relaxed, |live| {
            live.saturating_sub(bytes)
        });
    }

    /// Compatibility helper for callers that have already observed GPU
    /// completion of every pending retirement (not merely queue submission).
    /// Does not credit batches already detached for asynchronous completion.
    /// Renderer hosts use `Renderer::end_gpu_frame`; this is test support.
    #[cfg(test)]
    pub(crate) fn end_submission(&self) {
        self.complete_retirement(self.take_retirement());
    }

    fn retire_resource(&self, kind: GpuResourceKind, bytes: u64, resource: RetiredResource) {
        self.retired[kind.index()].add_total(bytes);
        self.remove_live(kind, bytes);
        // host-alloc: W1-d
        if let Err(refused) = self.pending_resources.push(RetiredAllocation {
            kind,
            bytes,
            resource,
        }) {
            // The unbounded queue is never closed, so this does not happen;
            // if it did, destroy the resource now and credit its bytes.
            let allocation = refused.into_inner();
            self.retired[allocation.kind.index()].complete(allocation.bytes);
            drop(allocation);
        }
    }

    /// Whether a retirement waits for a submission boundary: a queued
    /// resource or byte-only credit not yet taken by [`Self::take_retirement`].
    pub(crate) fn has_pending_retirement(&self) -> bool {
        !self.pending_resources.is_empty()
            || self
                .retired
                .iter()
                .any(|row| row.pending.load(Ordering::Relaxed) > 0)
    }

    pub(crate) fn take_retirement(&self) -> RetirementBatch {
        // Bound work by the observed item count rather than draining forever
        // while other threads release owners. This is not an atomic epoch
        // cutoff when multiple callers drain concurrently. Hosts still submit
        // or discard recorded work before announcing the submission boundary.
        let count = self.pending_resources.len();
        let mut batch = RetirementBatch {
            bytes: std::array::from_fn(|i| self.retired[i].take_pending()),
            // host-alloc: W1-d
            resources: Vec::with_capacity(count),
        };
        for _ in 0..count {
            let Ok(allocation) = self.pending_resources.pop() else {
                break;
            };
            let row = &mut batch.bytes[allocation.kind.index()];
            *row = row.saturating_add(allocation.bytes);
            // host-alloc: W1-d
            batch.resources.push(allocation.resource);
        }
        batch
    }

    pub(crate) fn complete_retirement(&self, batch: RetirementBatch) {
        // Destroy before crediting: a JS handle drop alone does not release
        // WebGPU allocations promptly, even after submitted work completes.
        drop(batch.resources);
        for (slot, bytes) in self.retired.iter().zip(batch.bytes) {
            slot.complete(bytes);
        }
    }

    /// Live + retired across every kind — the number a budget is spent against.
    pub fn total_bytes(&self) -> u64 {
        let mut total = 0u64;
        for i in 0..GPU_RESOURCE_KIND_COUNT {
            total = total
                .saturating_add(self.live[i].load(Ordering::Relaxed))
                .saturating_add(self.retired[i].total());
        }
        total
    }

    /// Immutable report of every row.
    pub fn snapshot(&self) -> GpuMemoryUsage {
        GpuMemoryUsage {
            live: std::array::from_fn(|i| self.live[i].load(Ordering::Relaxed)),
            retired: std::array::from_fn(|i| self.retired[i].total()),
            creations: std::array::from_fn(|i| self.creations[i].load(Ordering::Relaxed)),
            peak_bytes: self.peak_bytes.load(Ordering::Relaxed),
        }
    }

    /// Highest `total_bytes` seen since construction.
    ///
    /// Sampled at each charge, so it catches a transient that no external
    /// observer could have called `snapshot` in time to see — the staging
    /// buffer alive beside a fresh column, or the old and new pool buffers
    /// coexisting across a growth copy.
    pub fn peak_bytes(&self) -> u64 {
        self.peak_bytes.load(Ordering::Relaxed)
    }

    /// Forget the recorded peak; the next charge starts a fresh high-water
    /// mark. Test support.
    #[cfg(test)]
    pub(crate) fn reset_peak(&self) {
        self.peak_bytes.store(self.total_bytes(), Ordering::Relaxed);
    }

    fn bump_peak(&self) {
        let total = self.total_bytes();
        self.peak_bytes.fetch_max(total, Ordering::Relaxed);
    }
}

/// A snapshot of the ledger, one row per [`GpuResourceKind`].
///
/// Requested tracked bytes, not physical VRAM usage or a complete inventory of
/// device allocations. See [`crate::Renderer::gpu_memory_usage`] for exclusions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GpuMemoryUsage {
    live: [u64; GPU_RESOURCE_KIND_COUNT],
    retired: [u64; GPU_RESOURCE_KIND_COUNT],
    creations: [u64; GPU_RESOURCE_KIND_COUNT],
    peak_bytes: u64,
}

impl GpuMemoryUsage {
    pub fn live_bytes(&self) -> u64 {
        self.live.iter().fold(0u64, |a, b| a.saturating_add(*b))
    }

    pub fn retired_bytes(&self) -> u64 {
        self.retired.iter().fold(0u64, |a, b| a.saturating_add(*b))
    }

    /// Live + retired: what the device may still be holding.
    pub fn total_bytes(&self) -> u64 {
        self.live_bytes().saturating_add(self.retired_bytes())
    }

    /// Checked live + retired total for fail-closed resource admission.
    pub fn checked_total_bytes(&self) -> Option<u64> {
        self.live
            .iter()
            .chain(self.retired.iter())
            .try_fold(0u64, |total, bytes| total.checked_add(*bytes))
    }

    /// The pool row — the data itself.
    pub fn pool_bytes(&self) -> u64 {
        self.bytes_of(GpuResourceKind::ColumnPool)
    }

    /// Everything that is not the pool. Test support.
    #[cfg(test)]
    pub(crate) fn external_bytes(&self) -> u64 {
        self.total_bytes().saturating_sub(self.pool_bytes())
    }

    /// Live + retired for one kind.
    pub fn bytes_of(&self, kind: GpuResourceKind) -> u64 {
        let i = kind.index();
        self.live[i].saturating_add(self.retired[i])
    }

    pub fn live_bytes_of(&self, kind: GpuResourceKind) -> u64 {
        self.live[kind.index()]
    }

    pub fn retired_bytes_of(&self, kind: GpuResourceKind) -> u64 {
        self.retired[kind.index()]
    }

    /// How many GPU objects of this kind have been created since startup.
    pub fn creations_of(&self, kind: GpuResourceKind) -> u64 {
        self.creations[kind.index()]
    }

    /// How many GPU objects have been created since startup, all kinds.
    /// Test support.
    #[cfg(test)]
    pub(crate) fn total_creations(&self) -> u64 {
        self.creations
            .iter()
            .fold(0u64, |a, b| a.saturating_add(*b))
    }

    /// Highest total seen, including transients no observer could sample.
    pub fn peak_bytes(&self) -> u64 {
        self.peak_bytes
    }

    /// One line per non-empty row — for test failures and diagnostics.
    pub fn report(&self) -> String {
        // host-alloc: W1-c
        let mut out = String::new();
        for &kind in GpuResourceKind::ALL {
            let live = self.live_bytes_of(kind);
            let retired = self.retired_bytes_of(kind);
            let creations = self.creations_of(kind);
            if live == 0 && retired == 0 && creations == 0 {
                continue;
            }
            // host-alloc: W1-c
            out.push_str(&format!(
                "{:<18} live {:>12} retired {:>12} creations {:>6}\n",
                kind.label(),
                live,
                retired,
                creations
            ));
        }
        // host-alloc: W1-c
        out.push_str(&format!(
            "{:<18} live {:>12} retired {:>12} peak {:>12}\n",
            "TOTAL",
            self.live_bytes(),
            self.retired_bytes(),
            self.peak_bytes
        ));
        out
    }
}

/// A buffer charged to a ledger for as long as this owner or a prepared clone
/// of its accounting lifetime keeps the corresponding GPU handles alive.
///
/// `Deref` keeps every existing use (`&buffer`, `buffer.as_entire_binding()`,
/// `buffer.slice(..)`) spelled the same, so wrapping an allocation is a
/// one-line change at the creation site and nothing downstream moves.
#[derive(Debug)]
pub struct TrackedBuffer {
    buffer: wgpu::Buffer,
    charge: SharedCharge,
}

impl Clone for TrackedBuffer {
    fn clone(&self) -> Self {
        Self {
            buffer: self.buffer.clone(),
            charge: Arc::clone(&self.charge),
        }
    }
}

impl TrackedBuffer {
    /// Charge `buffer`'s size to `kind` and hold the charge.
    pub fn new(ledger: &Arc<GpuLedger>, kind: GpuResourceKind, buffer: wgpu::Buffer) -> Self {
        let bytes = buffer.size();
        let charge = shared_resource_charge(
            ledger,
            kind,
            bytes,
            Some(RetiredResource::Buffer(buffer.clone())),
        );
        Self { buffer, charge }
    }

    /// The charged size, as accounted (not re-read from the buffer).
    #[cfg(any(test, feature = "test-internals"))]
    pub fn charged_bytes(&self) -> u64 {
        self.charge.charged_bytes()
    }

    #[cfg(any(test, feature = "test-internals"))]
    pub fn kind(&self) -> GpuResourceKind {
        self.charge.kind()
    }

    /// Clone the accounting lifetime together with another GPU handle that
    /// keeps this buffer alive (for example a prepared bind group).
    pub fn shared_charge(&self) -> SharedCharge {
        Arc::clone(&self.charge)
    }
}

impl std::ops::Deref for TrackedBuffer {
    type Target = wgpu::Buffer;
    fn deref(&self) -> &wgpu::Buffer {
        &self.buffer
    }
}

/// A texture charged to a ledger for as long as this owner or a prepared clone
/// of its accounting lifetime keeps the corresponding GPU handles alive.
#[derive(Debug)]
pub struct TrackedTexture {
    texture: wgpu::Texture,
    charge: SharedCharge,
}

impl TrackedTexture {
    pub fn new(ledger: &Arc<GpuLedger>, kind: GpuResourceKind, texture: wgpu::Texture) -> Self {
        let bytes = texture_bytes(&texture);
        let charge = shared_resource_charge(
            ledger,
            kind,
            bytes,
            Some(RetiredResource::Texture(texture.clone())),
        );
        Self { texture, charge }
    }

    #[cfg(any(test, feature = "test-internals"))]
    pub fn charged_bytes(&self) -> u64 {
        self.charge.charged_bytes()
    }

    #[cfg(any(test, feature = "test-internals"))]
    pub fn kind(&self) -> GpuResourceKind {
        self.charge.kind()
    }

    /// Clone the accounting lifetime together with another GPU handle that
    /// keeps this texture alive (for example a prepared bind group).
    pub fn shared_charge(&self) -> SharedCharge {
        Arc::clone(&self.charge)
    }
}

impl std::ops::Deref for TrackedTexture {
    type Target = wgpu::Texture;
    fn deref(&self) -> &wgpu::Texture {
        &self.texture
    }
}

/// Running total for a lump charge, held while an owner builds its buffers.
///
/// The reason this type exists rather than a plain `u64`: buffers are created
/// through [`charged_buffer`] / [`charged_buffer_init`], which take a tally, so
/// there is **no path that allocates and forgets to charge**. Before this, each
/// owner summed its buffer sizes by hand — `line_arc` next to each creation,
/// `gpu_pick` eighty lines away from them — and a new buffer only had to miss
/// that sum to make the ledger under-report silently. The sizes now come from
/// the descriptor the device is handed, so they cannot disagree with it either.
///
/// `Cell` rather than `&mut` because the creation helpers are called from `Fn`
/// closures that also capture the device.
#[derive(Debug, Default)]
pub struct ChargeTally {
    bytes: std::cell::Cell<u64>,
}

impl ChargeTally {
    pub fn new() -> Self {
        Self {
            bytes: std::cell::Cell::new(0),
        }
    }

    /// Bytes tallied so far.
    pub fn bytes(&self) -> u64 {
        self.bytes.get()
    }

    /// Add bytes the device was asked for outside of the helpers below.
    ///
    /// Only for resources the helpers cannot create — a texture, or a buffer
    /// built by a wrapper this module does not own. Prefer the helpers: they
    /// take the size from the descriptor, this takes your word for it.
    pub fn add(&self, bytes: u64) {
        self.bytes.set(self.bytes.get().saturating_add(bytes));
    }

    /// Hand the tallied bytes to the ledger as one charge.
    ///
    /// The returned charge is the owner's to hold; dropping it credits every
    /// byte tallied here back at once, which is the right lifetime for buffers
    /// that live and die with their owner's bind groups.
    pub fn into_charge(self, ledger: &Arc<GpuLedger>, kind: GpuResourceKind) -> GpuByteCharge {
        GpuByteCharge::new(ledger, kind, self.bytes.get())
    }
}

/// Create a buffer and tally exactly the size the device was asked for.
///
/// The buffer is created inside wgpu error scopes (`gpu_checked`),
/// so an out-of-memory or limit failure is an error, not a panic (#152).
/// The size is tallied only when the buffer was created.
pub fn charged_buffer(
    tally: &ChargeTally,
    device: &wgpu::Device,
    desc: &wgpu::BufferDescriptor<'_>,
) -> crate::Result<wgpu::Buffer> {
    // gpu-alloc: caller
    let buffer =
        crate::renderer::gpu_checked(device, "charged GPU buffer", || device.create_buffer(desc))?;
    tally.add(desc.size);
    Ok(buffer)
}

/// Create an initialized buffer and tally the size wgpu will actually allocate.
///
/// `create_buffer_init` rounds the contents up to `COPY_BUFFER_ALIGNMENT` (and
/// to at least that much for non-empty contents), so charging `contents.len()`
/// would under-report by up to three bytes per buffer. Empty contents allocate
/// a zero-sized buffer.
pub fn charged_buffer_init(
    tally: &ChargeTally,
    device: &wgpu::Device,
    desc: &wgpu::util::BufferInitDescriptor<'_>,
) -> crate::Result<wgpu::Buffer> {
    use wgpu::util::DeviceExt;
    // gpu-alloc: caller
    let buffer = crate::renderer::gpu_checked(device, "charged GPU buffer", || {
        device.create_buffer_init(desc)
    })?;
    tally.add(buffer_init_bytes(desc.contents.len() as u64));
    Ok(buffer)
}

/// Bytes `create_buffer_init` allocates for `contents_len` bytes of contents.
fn buffer_init_bytes(contents_len: u64) -> u64 {
    if contents_len == 0 {
        return 0;
    }
    let align_mask = wgpu::COPY_BUFFER_ALIGNMENT - 1;
    ((contents_len + align_mask) & !align_mask).max(wgpu::COPY_BUFFER_ALIGNMENT)
}

/// A lump charge shared by every clone of its owner.
///
/// Prepared views/results and picker/reducer clones can point at the *same*
/// device resources — wgpu handles are refcounted internally. An
/// inline charge would be cloned with the struct: double-charged on create,
/// double-credited on drop, and the report would drift by the number of live
/// clones. Behind a shared refcount it retires when the last clone dies.
/// Tracked resources remain owned by the ledger until the submission boundary
/// completes; only then are their allocations destroyed and bytes credited.
///
/// Each GPU lifetime owner creates one shared charge. Cloning the owner reuses
/// it, and an exact-key frame path does not allocate another charge.
pub type SharedCharge = Arc<GpuByteCharge>;

/// Hand a tally to the ledger as a charge every clone of the owner shares.
///
/// The single place this allocation happens, so the allowlist has one site to
/// point at instead of one per owner.
pub fn shared_charge(
    tally: ChargeTally,
    ledger: &Arc<GpuLedger>,
    kind: GpuResourceKind,
) -> SharedCharge {
    shared_byte_charge(ledger, kind, tally.bytes())
}

fn shared_byte_charge(ledger: &Arc<GpuLedger>, kind: GpuResourceKind, bytes: u64) -> SharedCharge {
    shared_resource_charge(ledger, kind, bytes, None)
}

fn shared_resource_charge(
    ledger: &Arc<GpuLedger>,
    kind: GpuResourceKind,
    bytes: u64,
    resource: Option<RetiredResource>,
) -> SharedCharge {
    // host-alloc: W1-b
    Arc::new(GpuByteCharge::with_resource(ledger, kind, bytes, resource))
}

/// A charge held on behalf of bytes whose handle is not itself trackable.
///
/// `line_arc` deliberately drops the chunk-sums and params buffers into its
/// bind groups (wgpu keeps bound resources alive), so no wrapper can observe
/// their lifetime. The owner charges them as one lump at build time and holds
/// this guard; the last shared owner moves the lump to retired accounting.
#[derive(Debug)]
pub struct GpuByteCharge {
    resource: Option<RetiredResource>,
    ledger: Arc<GpuLedger>,
    kind: GpuResourceKind,
    bytes: u64,
}

impl GpuByteCharge {
    pub fn new(ledger: &Arc<GpuLedger>, kind: GpuResourceKind, bytes: u64) -> Self {
        Self::with_resource(ledger, kind, bytes, None)
    }

    fn with_resource(
        ledger: &Arc<GpuLedger>,
        kind: GpuResourceKind,
        bytes: u64,
        resource: Option<RetiredResource>,
    ) -> Self {
        ledger.record_alloc(kind, bytes);
        Self {
            resource,
            ledger: Arc::clone(ledger),
            kind,
            bytes,
        }
    }

    pub fn charged_bytes(&self) -> u64 {
        self.bytes
    }

    #[cfg(any(test, feature = "test-internals"))]
    pub fn kind(&self) -> GpuResourceKind {
        self.kind
    }

    /// Transfer a still-live buffer to an owner accounted outside this ledger.
    /// The caller publishes the replacement accounting in the same infallible
    /// commit; unlike dropping a GPU owner, this creates no retirement debt.
    #[cfg(test)]
    pub(crate) fn transfer_to_external_accounting(mut self) {
        self.ledger.live[self.kind.index()]
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |live| {
                live.checked_sub(self.bytes)
            })
            .expect("transferred GPU bytes are live");
        self.bytes = 0;
    }
}

impl Drop for GpuByteCharge {
    fn drop(&mut self) {
        if let Some(resource) = self.resource.take() {
            self.ledger.retire_resource(self.kind, self.bytes, resource);
        } else {
            self.ledger.record_retire(self.kind, self.bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn retire_probe(
        ledger: &Arc<GpuLedger>,
        kind: GpuResourceKind,
        bytes: u64,
        drops: &Arc<std::sync::atomic::AtomicUsize>,
    ) {
        drop(GpuByteCharge::with_resource(
            ledger,
            kind,
            bytes,
            Some(RetiredResource::Probe(Arc::clone(drops))),
        ));
    }

    #[test]
    fn mixed_retirement_batches_destroy_and_credit_only_their_own_resources() {
        use std::sync::atomic::AtomicUsize;
        let ledger = Arc::new(GpuLedger::new());
        let first_drop = Arc::new(AtomicUsize::new(0));
        let second_drop = Arc::new(AtomicUsize::new(0));
        let late_drop = Arc::new(AtomicUsize::new(0));
        drop(GpuByteCharge::new(&ledger, GpuResourceKind::ArcScan, 64));
        retire_probe(&ledger, GpuResourceKind::PanelTexture, 128, &first_drop);
        let first = ledger.take_retirement();
        retire_probe(&ledger, GpuResourceKind::Uniform, 256, &second_drop);
        drop(GpuByteCharge::new(&ledger, GpuResourceKind::Readback, 512));
        let second = ledger.take_retirement();
        retire_probe(&ledger, GpuResourceKind::PanelTexture, 1024, &late_drop);

        assert_eq!(ledger.total_bytes(), 64 + 128 + 256 + 512 + 1024);
        assert_eq!(first_drop.load(Ordering::Relaxed), 0);
        assert_eq!(second_drop.load(Ordering::Relaxed), 0);
        ledger.complete_retirement(second);
        assert_eq!(second_drop.load(Ordering::Relaxed), 1);
        assert_eq!(first_drop.load(Ordering::Relaxed), 0);
        assert_eq!(late_drop.load(Ordering::Relaxed), 0);
        assert_eq!(ledger.total_bytes(), 64 + 128 + 1024);
        ledger.complete_retirement(first);
        assert_eq!(first_drop.load(Ordering::Relaxed), 1);
        assert_eq!(late_drop.load(Ordering::Relaxed), 0);
        assert_eq!(ledger.total_bytes(), 1024);
        ledger.complete_retirement(ledger.take_retirement());
        assert_eq!(late_drop.load(Ordering::Relaxed), 1);
        assert_eq!(ledger.total_bytes(), 0);
        assert!(ledger.take_retirement().is_empty());
    }

    #[test]
    fn last_ledger_owner_destroys_undrained_resources() {
        use std::sync::atomic::AtomicUsize;
        let ledger = Arc::new(GpuLedger::new());
        let drops = Arc::new(AtomicUsize::new(0));
        retire_probe(&ledger, GpuResourceKind::PanelTexture, 128, &drops);
        assert_eq!(drops.load(Ordering::Relaxed), 0);
        drop(ledger);
        assert_eq!(drops.load(Ordering::Relaxed), 1);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn concurrent_final_owner_drops_preserve_resources_and_credits() {
        use std::sync::{Barrier, atomic::AtomicUsize};
        const THREADS: usize = 8;
        const PER_THREAD: usize = 257;
        let ledger = Arc::new(GpuLedger::new());
        let drops = Arc::new(AtomicUsize::new(0));
        let done = AtomicUsize::new(0);
        let barrier = Barrier::new(THREADS + 1);
        std::thread::scope(|scope| {
            for worker in 0..THREADS {
                let (ledger, drops, done, barrier) = (&ledger, &drops, &done, &barrier);
                scope.spawn(move || {
                    barrier.wait();
                    for _ in 0..PER_THREAD {
                        let owner = GpuByteCharge::with_resource(
                            ledger,
                            GpuResourceKind::ALL[worker],
                            (worker + 1) as u64,
                            Some(RetiredResource::Probe(Arc::clone(drops))),
                        );
                        drop(owner);
                    }
                    done.fetch_add(1, Ordering::Release);
                });
            }
            barrier.wait();
            while done.load(Ordering::Acquire) != THREADS {
                ledger.complete_retirement(ledger.take_retirement());
                std::thread::yield_now();
            }
        });
        ledger.complete_retirement(ledger.take_retirement());
        assert_eq!(drops.load(Ordering::Relaxed), THREADS * PER_THREAD);
        assert_eq!(ledger.total_bytes(), 0);
        assert!(ledger.take_retirement().is_empty());
        for worker in 0..THREADS {
            assert_eq!(
                ledger.snapshot().creations_of(GpuResourceKind::ALL[worker]),
                PER_THREAD as u64
            );
        }
    }

    #[test]
    fn tracked_buffer_destroy_waits_for_shared_owner_and_completed_submission() {
        let (device, queue) = crate::data_render::shared_device().unwrap();
        let ledger = Arc::new(GpuLedger::new());
        let raw = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("retirement lifetime test"),
            size: 16,
            usage: wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let tracked = TrackedBuffer::new(&ledger, GpuResourceKind::StreamingUpload, raw.clone());
        let prepared_owner = tracked.shared_charge();
        drop(tracked);
        assert!(ledger.take_retirement().is_empty());
        assert_eq!(ledger.total_bytes(), 16);
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.clear_buffer(&raw, 0, None);
        drop(prepared_owner);
        let batch = ledger.take_retirement();
        assert_eq!(batch.resources.len(), 1);
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let submission = queue.submit([encoder.finish()]);
        device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: Some(std::time::Duration::from_secs(30)),
            })
            .unwrap();
        assert!(
            crate::test_gpu::block_on(scope.pop()).is_none(),
            "recorded work must remain valid"
        );
        assert_eq!(ledger.snapshot().retired_bytes(), 16);
        ledger.complete_retirement(batch);
        assert_eq!(ledger.total_bytes(), 0);
        // Hold a raw observer handle to prevent backend/JS garbage collection.
        // The allocation still has to be physically destroyed at completion.
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.clear_buffer(&raw, 0, None);
        queue.submit([encoder.finish()]);
        assert!(
            crate::test_gpu::block_on(scope.pop()).is_some(),
            "retired allocation was not destroyed"
        );
    }

    #[test]
    fn live_owner_transfer_does_not_create_retirement_debt() {
        let ledger = Arc::new(GpuLedger::new());
        let charge = GpuByteCharge::new(&ledger, GpuResourceKind::StreamingUpload, 4096);
        assert_eq!(ledger.total_bytes(), 4096);
        charge.transfer_to_external_accounting();
        assert_eq!(ledger.total_bytes(), 0);
        assert_eq!(ledger.snapshot().retired_bytes(), 0);
        assert_eq!(ledger.snapshot().total_creations(), 1);
    }

    #[test]
    fn kind_indices_are_unique_and_cover_every_row() {
        let mut seen = [false; GPU_RESOURCE_KIND_COUNT];
        for &kind in GpuResourceKind::ALL {
            let i = kind.index();
            assert!(!seen[i], "duplicate index for {}", kind.label());
            seen[i] = true;
        }
        assert!(seen.iter().all(|s| *s), "a row has no kind: {seen:?}");
    }

    #[test]
    fn rgba8_texture_bytes_are_width_times_height_times_four() {
        let desc = wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: 800,
                height: 600,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        };
        assert_eq!(texture_desc_bytes(&desc), 800 * 600 * 4);
    }

    #[test]
    fn multisampling_multiplies_the_charge() {
        let mut desc = wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: 256,
                height: 128,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        };
        let single = texture_desc_bytes(&desc);
        desc.sample_count = 4;
        assert_eq!(texture_desc_bytes(&desc), single * 4);
    }

    #[test]
    fn buffer_init_bytes_match_wgpu_padding() {
        // wgpu rounds contents up to COPY_BUFFER_ALIGNMENT and never allocates
        // less than that for non-empty contents; charging contents.len() would
        // under-report.
        assert_eq!(buffer_init_bytes(0), 0);
        assert_eq!(buffer_init_bytes(1), wgpu::COPY_BUFFER_ALIGNMENT);
        assert_eq!(buffer_init_bytes(4), 4);
        assert_eq!(buffer_init_bytes(5), 8);
        assert_eq!(buffer_init_bytes(96), 96);
    }

    #[test]
    fn a_tally_becomes_one_charge_credited_as_a_lump() {
        let ledger = Arc::new(GpuLedger::new());
        let tally = ChargeTally::new();
        tally.add(1024);
        tally.add(2048);
        assert_eq!(tally.bytes(), 3072);

        let charge = tally.into_charge(&ledger, GpuResourceKind::ArcScan);
        assert_eq!(charge.charged_bytes(), 3072);
        assert_eq!(
            ledger.snapshot().live_bytes_of(GpuResourceKind::ArcScan),
            3072
        );
        assert_eq!(
            ledger.snapshot().creations_of(GpuResourceKind::ArcScan),
            1,
            "a lump is one creation, whatever it covers"
        );

        drop(charge);
        assert_eq!(ledger.snapshot().live_bytes_of(GpuResourceKind::ArcScan), 0);
        assert_eq!(
            ledger.snapshot().retired_bytes_of(GpuResourceKind::ArcScan),
            3072
        );
    }

    #[test]
    fn retired_bytes_stay_in_the_total_until_completion() {
        let ledger = GpuLedger::new();
        ledger.record_alloc(GpuResourceKind::PanelTexture, 4096);
        assert_eq!(ledger.total_bytes(), 4096);

        ledger.record_retire(GpuResourceKind::PanelTexture, 4096);
        assert_eq!(
            ledger.total_bytes(),
            4096,
            "a dropped handle does not free device memory yet"
        );
        let usage = ledger.snapshot();
        assert_eq!(usage.live_bytes(), 0);
        assert_eq!(usage.retired_bytes(), 4096);

        let batch = ledger.take_retirement();
        assert_eq!(ledger.total_bytes(), 4096, "submission does not free bytes");
        assert!(ledger.take_retirement().is_empty());
        ledger.complete_retirement(batch);
        assert_eq!(ledger.total_bytes(), 0);
    }

    #[test]
    fn old_completion_cannot_credit_newer_or_unsubmitted_retirements() {
        let ledger = GpuLedger::new();
        ledger.record_alloc(GpuResourceKind::ArcScan, 600);
        ledger.record_retire(GpuResourceKind::ArcScan, 100);
        let first = ledger.take_retirement();
        ledger.record_retire(GpuResourceKind::ArcScan, 200);
        let second = ledger.take_retirement();
        ledger.record_retire(GpuResourceKind::ArcScan, 300);
        ledger.complete_retirement(first);
        assert_eq!(ledger.snapshot().retired_bytes(), 500);
        ledger.complete_retirement(second);
        assert_eq!(ledger.snapshot().retired_bytes(), 300);
        ledger.complete_retirement(ledger.take_retirement());
        assert_eq!(ledger.total_bytes(), 0);
    }

    #[test]
    fn retirement_batches_can_complete_out_of_order_without_generations() {
        let retired = RetiredBytes::default();
        retired.retire(64);
        let first = retired.take_pending();
        retired.retire(128);
        let second = retired.take_pending();
        retired.complete(second);
        assert_eq!(retired.total(), 64);
        retired.complete(first);
        assert_eq!(retired.total(), 0);
    }

    #[test]
    fn peak_records_a_transient_no_observer_could_sample() {
        let ledger = GpuLedger::new();
        ledger.record_alloc(GpuResourceKind::ColumnPool, 1000);
        // Old and new coexist, then the old one goes away and the frame ends.
        ledger.record_alloc(GpuResourceKind::ColumnPool, 2000);
        ledger.record_retire(GpuResourceKind::ColumnPool, 1000);
        ledger.end_submission();

        assert_eq!(ledger.total_bytes(), 2000, "settled");
        assert_eq!(ledger.peak_bytes(), 3000, "peak kept the coexistence");
        ledger.reset_peak();
        assert_eq!(ledger.peak_bytes(), 2000);
    }

    #[test]
    fn mispaired_credit_saturates_instead_of_wrapping() {
        let ledger = GpuLedger::new();
        ledger.record_alloc(GpuResourceKind::Uniform, 64);
        ledger.record_retire(GpuResourceKind::Uniform, 4096);
        ledger.end_submission();
        assert_eq!(
            ledger.total_bytes(),
            0,
            "an over-credit must not wrap to a huge live total"
        );
    }

    #[test]
    fn external_bytes_exclude_the_pool_row() {
        let ledger = GpuLedger::new();
        ledger.record_alloc(GpuResourceKind::ColumnPool, 8 * 1024 * 1024);
        ledger.record_alloc(GpuResourceKind::PanelTexture, 2 * 1024 * 1024);
        ledger.record_alloc(GpuResourceKind::MsaaTarget, 1024 * 1024);
        let usage = ledger.snapshot();
        assert_eq!(usage.pool_bytes(), 8 * 1024 * 1024);
        assert_eq!(usage.external_bytes(), 3 * 1024 * 1024);
        assert_eq!(usage.total_bytes(), 11 * 1024 * 1024);
    }

    #[test]
    fn creations_count_objects_not_bytes() {
        let ledger = GpuLedger::new();
        ledger.record_alloc(GpuResourceKind::ArcScan, 128);
        ledger.record_alloc(GpuResourceKind::ArcScan, 256);
        let usage = ledger.snapshot();
        assert_eq!(usage.creations_of(GpuResourceKind::ArcScan), 2);
        assert_eq!(usage.creations_of(GpuResourceKind::PickScratch), 0);
        assert_eq!(usage.total_creations(), 2);
        assert_eq!(usage.bytes_of(GpuResourceKind::ArcScan), 384);
    }

    #[test]
    fn report_lists_only_rows_that_were_touched() {
        let ledger = GpuLedger::new();
        ledger.record_alloc(GpuResourceKind::Lut, 1024);
        let text = ledger.snapshot().report();
        assert!(text.contains("lut"), "{text}");
        assert!(!text.contains("pick scratch"), "{text}");
        assert!(text.contains("TOTAL"), "{text}");
    }
}

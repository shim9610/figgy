//! Public-facing wgpu renderer.
//!
//! `Renderer::try_new` builds the shared GPU resources (pool, axis pipeline,
//! bind-group layouts, sampler, quad VB) in one call so users don't have to
//! wire `data_render::create_*_pipeline` / `ColumnPool::new` manually.
//! Line / scatter / errorbar pipelines and the errorbar extent engine compile
//! on first use.
//!
//! Ownership: holds `wgpu::Device` and `wgpu::Queue` so the same
//! device can be shared with the host (egui_wgpu, iced_wgpu, etc.) without
//! lifetime gymnastics.
//!
//! `try_new` returns `Result<_, FiggyError>` so unsupported target formats and
//! device resource limits are reported before wgpu validation can abort.

mod export;
#[cfg(all(not(target_arch = "wasm32"), any(feature = "radial", feature = "map")))]
pub(crate) use export::native_export_scoped;
#[cfg(all(not(target_arch = "wasm32"), feature = "radial"))]
pub(crate) use export::native_export_scoped_blocking;
pub use export::*;
pub(crate) use export::{EXPORT_FORMAT, EXPORT_TEXEL_BYTES, straight_rgba8};
mod picking;
pub use picking::*;
mod device;
#[cfg(target_arch = "wasm32")]
pub(crate) use device::browser_device_is_apple;
pub(crate) use device::four_pass_wgsl;
pub use device::*;
mod streaming;
use streaming::*;
mod fit;
pub use fit::*;
mod registry;
pub use registry::*;
mod style;
pub use style::*;
mod series;
pub use series::*;
mod window;
pub use window::*;
mod composite;
#[cfg(feature = "test-internals")]
pub(crate) use composite::DataPieces;
pub(crate) use composite::DataSteps;
#[cfg(feature = "test-internals")]
pub use composite::draw_chart_panel_columnar;
mod frame;
#[cfg(any(feature = "radial", feature = "map"))]
pub(crate) use frame::offscreen::{DrawnOffscreen, OffscreenBlit};
pub(crate) use frame::series_panel_index;
pub use frame::*;
mod prepare;
pub use prepare::energy_levels::energy_level_records;
pub(crate) use prepare::energy_levels::{emit_dataless, emit_feynman, feynman_error};
pub(crate) use prepare::value_label::draws_value_labels;
use prepare::*;
mod preparation;
pub use preparation::{PipelinePreparation, PreparationFeature, PreparedPipelines};

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

mod monotonic;
pub(crate) use monotonic::MonotonicPickRows;
use monotonic::{Lender, Placement, lend_none};
#[cfg(feature = "monotonic")]
pub use monotonic::{MonotonicGroupRef, MonotonicRange, MonotonicSourceNeed};
mod chart_handle;
pub use chart_handle::{ChartMut, ChartRef, DisplayHold};
#[cfg(feature = "monotonic")]
mod monotonic_chart;
#[cfg(feature = "monotonic")]
pub use monotonic_chart::{
    MonotonicChart, MonotonicChartDrawItem, MonotonicChartId, MonotonicChartRef,
};
#[cfg(feature = "radial")]
mod radial_chart;
#[cfg(feature = "radial")]
pub use radial_chart::{RadialChartId, RadialChartMut, RadialChartRef};
#[cfg(feature = "map")]
mod map_chart;
#[cfg(feature = "map")]
pub use map_chart::{MapArchiveId, MapChartId, MapChartMut, MapChartRef};
#[cfg(feature = "map")]
mod map_link;
#[cfg(feature = "map")]
pub use map_link::{LinkOwner, MapLinkId};
mod selection_prepare;
mod vector_marks;
#[cfg(test)]
pub(crate) use vector_marks::EmitFamilies;
pub(crate) use vector_marks::{MarksCursor, marks_readback_error};
mod surface_pick;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "shader_compile_tests.rs"]
pub(crate) mod shader_compile_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod value_label_kind_tests;

#[path = "streaming_runtime.rs"]
mod streaming_runtime;
pub use streaming_runtime::{
    StreamingOperation, StreamingSelectionRequest, StreamingSelectionTicket,
};
#[cfg(test)]
mod streaming_request_tests;
#[path = "streaming_surface.rs"]
mod streaming_surface;

use crate::axis_render;
use crate::chart::Chart;
use crate::color::Color;
use crate::config::{AxisOptions, AxisScale, Config, DrawStyle, PickedDataRef};
use crate::data::{ColumnSource, HiLoColumnSource};
use crate::data_config::{
    DataBarBinStyleConfig, DataBarStyleConfig, DataErrorBarPointStyleConfig,
    DataErrorBarStyleConfig, DataLineStyleConfig, DataRenderType, DataScatterPointStyleConfig,
    DataScatterStyleConfig, ErrorRef, HistogramSeries, LineFill, LineInterpolation, ParallelSeries,
    RgbImageSeries, ScatterShape, SeriesConfig, SizeScale, StreamlineSeries, TernarySeries,
    VectorSeries,
};
use crate::data_render::{
    self, AxisLayer, BatchSource, ColumnBarSelectionLayer, ColumnErrorBarDraw,
    ColumnFieldSelectionLayer, ColumnHandle, ColumnId, ColumnLineLayer, ColumnPickRingLayer,
    ColumnPool, ColumnScatterLayer, DefragPolicy, ERRORBAR_HAS_X, ERRORBAR_HAS_Y, PrimitiveStyle,
    RaggedId, RaggedSource, RecordId, RecordSource, RowSetSource, TriangleId, TriangleSource,
};
use crate::error::{FiggyError, Result, SurfaceAcquireKind};
use crate::gpu_memory::{
    GpuLedger, GpuMemoryUsage, GpuResourceKind, ResidentAdmission, ResidentAdmissionRequest,
    ResidentAdmissionStatus, TrackedBuffer, TrackedTexture,
};
use crate::init::{
    InitEvent, PickingOptions, PrewarmOptions, finished, observe_result, observe_result_async,
    observe_value, observe_value_async, started,
};
use crate::layout::Rect;
use crate::line::LineStylePreset;
use crate::select::HitId;
use crate::shader_assembly::{AssemblySet, ShaderSet};

/// Stable identity for one renderer-owned chart state.
///
/// Values are issued monotonically by a [`Renderer`] and are never reused.
/// The inner value is intentionally private so hosts cannot synthesize ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChartId {
    renderer_identity: u64,
    sequence: u64,
}

#[cfg(all(test, feature = "map"))]
impl ChartId {
    /// An id for a test that drives a chart's cache without a renderer.
    pub(crate) fn for_test(sequence: u64) -> Self {
        Self {
            renderer_identity: 0,
            sequence,
        }
    }
}

/// Opaque checked identity for renderer-owned visual state.
///
/// Hosts may compare or hash this value, but cannot construct one or perform
/// arithmetic on it. All successors are issued by `Renderer` with overflow
/// checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RenderRevision {
    renderer_identity: u64,
    sequence: u64,
}

impl RenderRevision {
    fn initial(renderer_identity: u64) -> Self {
        Self {
            renderer_identity,
            sequence: 0,
        }
    }

    fn successor(self, counter: &'static str) -> Result<Self> {
        self.sequence
            .checked_add(1)
            .map(|sequence| Self {
                renderer_identity: self.renderer_identity,
                sequence,
            })
            .ok_or(FiggyError::CounterExhausted { counter })
    }
}

/// Opaque O(1) identity for all renderer-visible output, including fonts
/// registered through the process-global font registry.

/// A snapshot of a renderer's background pipeline compiles (#299), read
/// with [`Renderer::pipeline_status`]. A renderer with no background
/// compiles (native, or a browser renderer that compiled everything at
/// creation) reports zero of each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct PipelineStatus {
    /// The compiles the last screen frame needed. Its `total` only changes
    /// with the chart.
    pub screen: PipelineCounts,
    /// Every compile scheduled so far. Its `total` grows when a chart first
    /// needs a module compiled on demand (vector, 3D surface, ternary
    /// region).
    pub all: PipelineCounts,
    /// Whether the last screen frame drew every series it was handed.
    pub frame_complete: bool,
}

/// A handle on a renderer's background pipeline compiles (#315) that does
/// not borrow the renderer, made by [`Renderer::pipeline_readiness`]. A
/// host awaits [`Self::series_ready`] or [`Self::pipelines_ready`] and
/// reads [`Self::status`] while it keeps using the renderer: drawing,
/// resizing or dropping it. It holds the renderer's compile queue weakly,
/// so it keeps nothing alive; once the renderer is dropped a wait ends with
/// [`ReadinessError::RendererDropped`]. A renderer with no background
/// compiles (native, or one that compiles each pipeline as it draws it)
/// gives a handle with nothing to wait for: its waits resolve at once.
#[derive(Clone)]
pub struct PipelineReadiness {
    #[cfg(target_arch = "wasm32")]
    pub(crate) queue: Option<crate::browser_compile::WeakCompileQueue>,
}

impl std::fmt::Debug for PipelineReadiness {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PipelineReadiness")
            .field("status", &self.status())
            .finish()
    }
}

/// A snapshot read through a [`PipelineReadiness`] (#315): the compiles of
/// the renderer's current shader set, like [`PipelineStatus`] without
/// `frame_complete` (only a draw decides that), and whether the renderer
/// was dropped. A dropped renderer counts zero.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ReadinessStatus {
    /// The compiles the renderer's last screen frame needed.
    pub screen: PipelineCounts,
    /// Every compile scheduled so far.
    pub all: PipelineCounts,
    /// Whether the renderer is gone, or stopped compiling in the
    /// background.
    pub renderer_dropped: bool,
}

/// What [`Renderer::service_gpu_completions`] found (#497): whether
/// submitted GPU work was still in flight when it polled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum GpuCompletions {
    /// No submission was in flight: every completion callback has run.
    Idle,
    /// Submissions were still in flight; their callbacks run on a later
    /// poll.
    Pending,
}

/// Why a [`PipelineReadiness`] wait did not end ready (#315).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReadinessError {
    /// A compile the wait covers ended other than compiled.
    Failed(PipelineFailure),
    /// The renderer was dropped, or stopped compiling in the background,
    /// before the wait ended.
    RendererDropped,
}

impl std::fmt::Display for ReadinessError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Failed(failure) => failure.fmt(f),
            Self::RendererDropped => f.write_str("the renderer was dropped"),
        }
    }
}

impl std::error::Error for ReadinessError {}

/// Counts of background compiles, by how they stand (#299).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct PipelineCounts {
    /// Pipelines scheduled.
    pub total: usize,
    /// Pipelines compiled.
    pub ready: usize,
    /// Pipelines waiting for or in their compile.
    pub compiling: usize,
    /// Pipelines whose compile ended otherwise ([`PipelineFailure`]). The
    /// draw that needs one creates it, which reports the error.
    pub failed: usize,
}

/// How a background compile failed (#299).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PipelineFailureKind {
    /// The browser rejected it with a `GPUPipelineError` of reason
    /// `"validation"`.
    Validation,
    /// The browser rejected it with a `GPUPipelineError` of reason
    /// `"internal"`, for example out of memory.
    Internal,
    /// The browser rejected it with something else (a call that threw).
    Rejected,
    /// The GPU device was lost first.
    DeviceLost,
    /// The renderer was dropped first.
    Cancelled,
}

/// One background compile that ended other than compiled (#299), read with
/// [`Renderer::pipeline_failures`] or carried by the error of
/// [`Renderer::series_ready`] and [`Renderer::pipelines_ready`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PipelineFailure {
    /// The pipeline's label (`figgy line columnar pipeline`).
    pub label: String,
    pub kind: PipelineFailureKind,
    /// The browser's message, or why it did not compile.
    pub message: String,
}

impl std::fmt::Display for PipelineFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({:?}): {}", self.label, self.kind, self.message)
    }
}

impl std::error::Error for PipelineFailure {}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct RendererVisualStamp {
    revision: RenderRevision,
    font_generation: u64,
}

/// Opaque O(1) identity for one renderer-owned chart's draw dependencies.
///
/// Hosts compare this value instead of cloning `Config` or `SeriesConfig`.
/// The renderer remains the sole owner and decides which revision changes
/// require a draw or raster refresh.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChartRenderStamp {
    renderer_identity: u64,
    chart_id: ChartId,
    desired: RenderRevision,
    raster: RenderRevision,
    annotation: RenderRevision,
}

impl ChartRenderStamp {
    pub fn needs_draw_since(&self, previous: Option<&Self>) -> bool {
        previous != Some(self)
    }

    pub fn needs_raster_since(&self, previous: Option<&Self>) -> bool {
        previous.is_none_or(|previous| {
            previous.renderer_identity != self.renderer_identity
                || previous.chart_id != self.chart_id
                || previous.raster != self.raster
        })
    }

    /// Whether the annotation layer's rasters must be redone since
    /// `previous`: an edit of `annotations.items`. A `refresh_axis` redoes
    /// them as well, so a host that refreshes the axis raster needs no
    /// separate annotation refresh for the same frame; otherwise it calls
    /// [`Renderer::refresh_annotations`]. Toggling `annotations.visible`
    /// never sets this: it only skips the composite.
    pub fn needs_annotation_raster_since(&self, previous: Option<&Self>) -> bool {
        previous.is_none_or(|previous| {
            previous.renderer_identity != self.renderer_identity
                || previous.chart_id != self.chart_id
                || previous.annotation != self.annotation
        })
    }
}

/// A resident-to-streamed authority change that is deliberately withheld
/// until its replacement stream has rendered the complete chart closure.
/// While this value is live the resident pool and chart registry remain the
/// only published source of truth.
pub(super) struct ResidentStreamHandoff {
    pub(super) columns: Vec<crate::StreamColumn>,
    pub(super) allocation_epochs: Vec<(ColumnId, u64)>,
    pub(super) expected_stream_revisions: Vec<(ColumnId, u64)>,
    pub(super) expected_chart_revisions: Vec<(ChartId, RenderRevision, RenderRevision)>,
}

/// Cartesian renderer owning its column pool, views' shared resources and pipeline caches.
pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// The bundle's pipeline cache (#478), which every pipeline this
    /// renderer creates goes through, streaming's excepted.
    pipeline_cache: Option<wgpu::PipelineCache>,
    /// The bundle's DX12 shader pack (#975), held so it stays loaded while
    /// this renderer creates pipelines.
    dxil_pack: device::DxilPackHold,
    /// Lost-device and uncaptured-error record shared with the
    /// [`RendererDevice`] this renderer was built from (#152).
    health: DeviceHealth,
    caps: RendererDeviceCaps,
    pool: ColumnPool,
    // Disjoint from pool ids: host metadata only, never payloads or copied slots.
    streaming_sources: HashMap<ColumnId, RegisteredStreamColumn>,
    // Logical host revision authority survives streamed -> resident promotion.
    // Only a true logical-column removal clears an entry.
    stream_revision_lineage: HashMap<ColumnId, u64>,
    next_stream_source_fit_epoch: u64,
    stream_runtime: Option<streaming_runtime::StreamRuntime>,
    chart_states: HashMap<ChartId, ChartRenderState>,
    chart_order: Vec<ChartId>,
    /// The monotonic charts (#271), registered by `register_monotonic_chart`
    /// and kept out of [`Renderer::chart_order`], so no general call is
    /// ever handed their ids. Internal passes over every chart walk both
    /// lists ([`Renderer::every_chart`]).
    monotonic_order: Vec<ChartId>,
    next_chart_id: u64,
    visual_revision: RenderRevision,
    renderer_identity: u64,
    observed_font_generation: u64,
    pending_defrag: bool,
    picker: RendererPicker,
    errorbar_extent_engine: Option<crate::gpu_extent::GpuErrorbarExtentEngine>,
    /// The sample count the render pipelines draw at
    /// ([`device::pipeline_sample_count`], #986): the host's pass count
    /// when that is multisampled, the device's preferred count for a
    /// 1-sample host, whose charts are then drawn offscreen at this count
    /// and blitted into its pass.
    target_sample_count: u32,
    /// The sample count of the host's pass, which
    /// [`Self::target_sample_count`] reports and every draw recorded into
    /// the host's pass (the offscreen blit, radial and map frames) uses.
    host_sample_count: u32,
    target_pipeline_generation: u64,

    // Bind group layouts (exposed so callers can build per-panel bind groups).
    texture_bgl: wgpu::BindGroupLayout,
    /// The annotation marks' layout and empty atlas (#603).
    mark_bindings: crate::annotation_marks::MarkBindings,
    transform_bgl: wgpu::BindGroupLayout,
    style_bgl: wgpu::BindGroupLayout,
    per_point_style_map_bgl: wgpu::BindGroupLayout,
    /// Group 3 of the mapped scatter pipelines: a scatter series' continuous
    /// value maps (`point_color_map` / `point_size_map`).
    point_value_map_bgl: wgpu::BindGroupLayout,
    /// The value-map group bound for a mapped scatter series that has no value
    /// map: every flag clear, so the shader reads nothing from it.
    neutral_point_value_map_bg: wgpu::BindGroup,
    /// The neutral group's buffers, bound again with the camera for a
    /// mapped scatter series on a 3D chart that has no value map (#132).
    neutral_point_value_map_buffers: data_render::PointValueMapBuffers,
    /// The vector export's marker emit (#752), compiled on the first export
    /// with data marks.
    vector_emit: Option<vector_marks::VectorEmit>,
    /// The export target's pipelines (#795): the export format at its
    /// sample count, of the renderer's shader set, kept after an export so
    /// the next one compiles only what it adds.
    /// [`Self::release_export_pipelines`] drops them.
    export_pipelines: Option<TargetPipelines>,
    _neutral_point_value_map_charge: crate::gpu_memory::SharedCharge,
    /// Group 3 of a 3D chart's mapped scatter entries: the value map and the
    /// camera in one group (#132).
    view3d_value_map_bgl: wgpu::BindGroupLayout,
    data_selection_bgl: wgpu::BindGroupLayout,
    /// Milkyway star-pass data layout (arc prefix + pool + offsets) —
    /// shared by the stars pipeline and every per-series star bind group.
    star_data_bgl: wgpu::BindGroupLayout,
    /// Field data layout (pool + grid table + levels + colourmap stops + lookup
    /// metadata + `FieldParams`) — shared by the field pipeline and every
    /// per-series field bind group.
    field_bgl: wgpu::BindGroupLayout,
    /// The 3D surface's group 3 (camera + surface look), with the field
    /// layout as group 2 (`data_render::surface_mesh`).
    surface_bgl: wgpu::BindGroupLayout,
    /// A ternary region fill's group 1 (the pool as storage and its
    /// params), group 0 the transform (`data_render::ternary_region`).
    region_bgl: wgpu::BindGroupLayout,
    /// A polygon series' group 2 (the pool, its params and its colour
    /// map), group 0 the transform (`data_render::polygon`, #650).
    polygon_bgl: wgpu::BindGroupLayout,
    /// The polygon edge index build's group 2 (the pool, the params and the
    /// index it writes), for the pick's build (#650).
    polygon_index_bgl: wgpu::BindGroupLayout,
    /// Vector data layout (pool + grid table + colourmap stops +
    /// `VectorParams`), group 2 of the assembled vector pipelines.
    vector_bgl: wgpu::BindGroupLayout,
    /// Group 2 of the molecule modules (#560).
    molecule_bgl: wgpu::BindGroupLayout,
    /// Category bar data layout (pool + `CategoryBarParams`), group 3 of the
    /// category bar pipelines and pick.
    category_bar_data_bgl: wgpu::BindGroupLayout,
    /// Parallel data layout (value map + pool + `ParallelParams` + the axis
    /// lane and range tables), group 3 of the line module's parallel entries
    /// and pick (#141).
    parallel_bgl: wgpu::BindGroupLayout,
    /// Value label layout (uniform + atlas + sampler), group 1 of the value
    /// label pipelines of the bar module.
    value_label_bgl: wgpu::BindGroupLayout,
    /// The padding tables every grid vector's cell-geometry field group shares.
    field_cell_tables: data_render::FieldCellTables,

    // Pipelines (precise + lazily-cached styled variants), all against
    // `surface_format`.
    pipelines: TargetPipelines,

    // Shared resources.
    sampler: wgpu::Sampler,
    /// Charged once per renderer; 32 bytes, but the gate counts objects too.
    quad_vb: TrackedBuffer,

    /// Per-series immutable GPU arc results, keyed by every input the scan or
    /// star-count kernel reads. A cache miss allocates and dispatches a new
    /// result; an old result is never rewritten, even after its token drops,
    /// because a host-owned command buffer may still reference it before a late
    /// submission. Mutated only in
    /// `&mut self` prepare-phase entry points (`prepare`/`paint`/export);
    /// the `&self` draw phase reads the token's owned snapshot, never this
    /// cache.
    arc_cache: HashMap<String, Vec<ArcResultEntry>>,
    /// One cached composite per qualifying resident panel; see
    /// [`ResidentDisplay`].
    resident_displays: Vec<ResidentDisplay>,
    /// Serial of the last composite drawn into any [`ResidentDisplay`].
    resident_display_serial: u64,
    /// One ink mask per panel of each chart a pick has read (#381, #569);
    /// see [`InkMask`].
    ink_masks: Vec<InkMask>,
    /// The pass that writes an [`InkMask`]: compiled by the prewarm, or by
    /// the first pick that draws one.
    ink_mask_pipeline: Option<InkMaskPipeline>,
    /// The four 1-sample passes of a flat panel on an Apple GPU (#978):
    /// their one-sample pipelines and the average, created by the first
    /// panel drawn that way. Every other device never creates it.
    four_pass: Option<FourPass>,
    /// The blit of charts drawn offscreen (#987), created by the first
    /// prepare that draws one: only on a browser that refuses viewports
    /// past the attachment.
    offscreen_blit: Option<OffscreenBlit>,
    /// The one-sample textures charts were drawn offscreen into (#987):
    /// those a prepared frame may still hold, or a command buffer the host
    /// recorded from one and has not submitted yet.
    offscreen_textures: Vec<Arc<frame::OffscreenTexture>>,
    /// Those no prepared frame held at the last submission boundary
    /// ([`Self::end_gpu_frame`]), which a prepare may draw into again; the
    /// ones still here at the next boundary are released (#986).
    offscreen_free: Vec<Arc<frame::OffscreenTexture>>,
    /// The multisampled targets of those draws, most recent first, at most
    /// [`SCRATCH_KEPT`].
    offscreen_scratches: Vec<(TrackedTexture, wgpu::TextureView)>,
    /// The hexagonal lattice check's pipeline (#692).
    hex_lattice_pipeline: Option<data_render::hex_lattice::HexLatticePipeline>,
    /// How many panels' ink masks have been drawn. Test support.
    #[cfg(any(test, feature = "test-internals"))]
    ink_mask_draws: u64,
    /// Anchor compute pipelines plus the label draw's module and layouts.
    /// Compiled on the first frame that asks for a contour label; a chart with
    /// none never pays for the shader.
    contour_label_pipelines: Option<crate::gpu_contour::ContourLabelPipelines>,
    /// Per-contour-series group-2 state, keyed by `series_id`. Since design
    /// B.4.9 this holds the same tables a field's scratch does — the isolines are
    /// drawn from the grid by `fs_contour`, so there are no traced segments to
    /// cache — plus the immutable label atlas and its placement-slot pool when
    /// the series has labels. A category bar, box plot or radar series with
    /// value labels holds its baked label atlas here too
    /// (`ScratchEntry::ValueLabels`), keyed as a contour's atlas is.
    contour_cache: HashMap<String, ScratchEntry>,
    /// Per-field-series group-2 state, keyed by `series_id`. Rebuilt only when
    /// its [`FieldSignature`] changes; a live token holds its own refcounted
    /// clone of the bind group, so replacement disturbs nothing it can draw.
    field_cache: HashMap<String, FieldScratch>,
    /// Per-scatter-series value-map state (group 3), keyed by `series_id`.
    /// Rebuilt only when its [`ValueMapSignature`] changes; a live token holds
    /// its own refcounted clone of the bind group, like `field_cache`.
    value_map_cache: HashMap<String, ValueMapScratch>,
    /// Per-vector-series group-2 state, keyed by `series_id`. Rebuilt only
    /// when its [`VectorSignature`] changes, like `field_cache`.
    vector_cache: HashMap<String, VectorScratch>,
    /// Each molecule series' group-2 state (#560).
    molecule_cache: HashMap<String, MoleculeScratch>,
    /// Each cartoon series' group-2 state (#562).
    cartoon_cache: HashMap<String, CartoonScratch>,
    /// The envelopes of every monotonic group (#271) and the pool columns
    /// its series draw from: CPU state sized by the plot width and the
    /// channel count, never by the sample count (M3).
    monotonic: monotonic::MonotonicState,
    arc_pipelines: Option<data_render::line_arc::ArcScanPipelines>,
    /// The background compiles of this renderer's render pipelines in the
    /// browser (#299): a renderer built by
    /// `for_window` with `FirstFrame::Immediately` has one; any other
    /// renderer creates each
    /// pipeline when it first draws it, as before.
    #[cfg(target_arch = "wasm32")]
    compile_queue: Option<crate::browser_compile::CompileQueue>,
    /// The background compiles of the export target's pipelines (#299),
    /// made on the first browser export of a renderer with a
    /// [`Self::compile_queue`]: an export compiles what it draws with here
    /// and waits for it, so its own creation finds the browser's cache.
    #[cfg(target_arch = "wasm32")]
    export_compile_queue: Option<crate::browser_compile::CompileQueue>,
    /// What the last browser export fitted its target to (#862), shared
    /// with the readiness step that fits it.
    #[cfg(target_arch = "wasm32")]
    export_fit: export::ExportFitSlot,
    /// Whether the last screen frame this renderer prepared drew every
    /// series it was handed (#299): false while a series waited for its
    /// pipelines' background compile. Always true natively.
    frame_complete: bool,
    /// Reused per prepared frame: whether each series of each item is
    /// drawn, flattened in item and series order. Holds no data.
    frame_residency: Vec<bool>,
    /// The queue's settled count when the last screen frame was prepared:
    /// a compile settled since then may let a left-out series draw.
    #[cfg(target_arch = "wasm32")]
    frame_settled: u64,
    /// Test-only narrowing of the arc-scan chunk size so the multi-chunk
    /// carry path is exercisable with small `n`. Always `None` in release.
    #[cfg(test)]
    arc_chunk_override: Option<u32>,
    /// Test-only: the `series_id` a registered frame leaves out as if its
    /// pipelines were still compiling in a browser (#299, #406), so a
    /// native test reaches the pass that draws without it. Always `None`
    /// in release.
    #[cfg(test)]
    pending_series_override: Option<String>,

    /// Constellation deep-space backdrop cache. The backdrop depends only on
    /// the panel size and the (nebula, dust, seed) options — NOT on axis
    /// ranges — so pan/zoom/`set_config` refreshes reuse the baked bytes
    /// instead of re-running the fBm lattice over the whole panel (~40 ms at
    /// 2000×1600). Single slot: multi-panel hosts with differing sizes fall
    /// back to re-baking per refresh, same as before the cache. Mutated only
    /// in `&mut self` entry points, like `arc_cache`.
    space_bg: Option<SpaceBgCache>,

    surface_format: wgpu::TextureFormat,

    /// Byte ledger for tracked GPU allocations outside the column pool. The
    /// pool reports its own bytes separately. This is not the whole device
    /// footprint; see [`Self::gpu_memory_usage`] for exclusions.
    ///
    /// Shared by `Arc` because final-owner `Drop` can retire resources from
    /// another thread, and `WindowedRenderer` owns its tracked MSAA target
    /// outside this struct. Credits return after submission completion.
    gpu_ledger: Arc<GpuLedger>,
    /// The registered radial charts' caches (#512), by issued id: one per
    /// chart, so several radial charts keep their own.
    #[cfg(feature = "radial")]
    radial_charts: HashMap<ChartId, radial_chart::RadialEntry>,
    /// The registered map charts (#699), by issued id.
    #[cfg(feature = "map")]
    map_charts: HashMap<ChartId, map_chart::MapEntry>,
    /// The map tile arena (#699), created by the first map prepare and
    /// shared by every map chart of the renderer.
    #[cfg(feature = "map")]
    map_arena: Option<crate::map::MapArena>,
    /// The map links (#699 phase 4), in the order they were made: ids and
    /// the revisions each last synced at, never a copy of either side.
    #[cfg(feature = "map")]
    map_links: Vec<map_link::MapLink>,

    /// Host policy for renderer-selected streamed -> resident transitions.
    /// `None` keeps native callers in explicit-control mode. This is separate
    /// from `memory_budget`: the latter governs checked allocation paths, while
    /// this cap decides whether one complete chart-column closure belongs in
    /// the resident representation.
    auto_resident_working_set_limit: Option<u64>,

    /// The frame a [`FrameGuard`] holds open, if any (#494).
    frame: FrameState,
}

/// In the browser a dropped renderer cannot wait for its submitted work, so
/// it hands its device and queue to that work's completion instead, and
/// destroys the device first when figgy requested it and nothing else holds
/// it: the browser device is never left for the garbage collector to end
/// (`release_after_submitted_work`, #322).
#[cfg(target_arch = "wasm32")]
impl Drop for Renderer {
    fn drop(&mut self) {
        // A frame this renderer held open (a forgotten guard) no longer holds
        // the bundle's retirement once the renderer is gone (#512).
        if self.frame.open {
            self.gpu_ledger.close_frame();
        }
        // The radial charts' bundle handles go first, so the release below
        // sees whether this renderer is the device's last holder (#322).
        #[cfg(feature = "radial")]
        self.radial_charts.clear();
        #[cfg(feature = "map")]
        self.map_charts.clear();
        #[cfg(feature = "map")]
        self.map_arena.take();
        release_after_submitted_work(&self.health, &self.device, &self.queue);
    }
}

// One descriptor fully defines each stylized render mode. The precise path is
// represented by `style_variant() == None` and never routes through this table.

impl Renderer {
    // Handle / accessor methods.

    // Column management (returns Result).

    // Standalone path — figgy owns instance / adapter / device / queue / surface.
    //
    // For hosts where figgy renders the window directly (e.g. winit). Caller
    // writes zero lines of wgpu setup code.

    // Host-integration API (egui_wgpu / iced_wgpu / standalone).
    //
    // `Renderer` does NOT own the surface, swap chain, or event loop — the
    // host (egui, iced, a wgpu app) manages those. The frame is split to
    // match host callback shapes: every mutation lives in `prepare`
    // (`&mut self`), recording lives in `paint_prepared` (`&self`).
    // Per-frame flow:
    //   1. Host prepare stage (`&mut` access is available): data uploads
    //      (`add_column`), `ensure_target_format` on format change, and
    //      `refresh_axis` after consuming `chart.consume_raster_dirty()`.
    //      (`update_transform` is no longer needed per frame — `prepare`
    //      writes the transform uniform itself.)
    //   2. `let prepared = renderer.prepare(&items)?` — compiles missing
    //      styled pipelines, writes per-panel transforms, dispatches arc
    //      scans, returns an owned `'static` token. Store it wherever the
    //      host carries state into its paint callback (egui
    //      `CallbackResources`, iced `Storage`, or a local for winit).
    //   3. Host paint stage (only `&self` is available):
    //      `renderer.paint_prepared(pass, target_size, &prepared)`
    //      — pure recording, repeatable, no lock required. Returns
    //      `FiggyError::StalePreparedFrame` if an invalidating `&mut` call
    //      interleaved; recover by re-preparing next frame.
    //   4. Prepare the panels through one `renderer.begin_frame()` guard and
    //      drop it after submitting every panel command buffer (or call
    //      `end_gpu_frame()` once). Never end the frame per panel during the
    //      prepare sweep: later panels can still own unsubmitted work. A
    //      prepare outside any frame retires what earlier frames left (#494).
    //
    // No `Mutex` is needed for the paint callback: `Renderer` is Send + Sync
    // and `paint_prepared` never mutates. Hosts that own the renderer
    // exclusively during their frame (winit loop, wasm wrapper) can keep
    // calling the one-shot `paint(&mut self, …)` facade, which runs both
    // phases back to back.
    //
    // egui pseudocode (`CallbackTrait`). Items are built by a FREE function
    // over the state's non-renderer fields so `s.renderer` stays free for
    // the `&mut` prepare call (disjoint field borrows) — a `&self` method
    // returning items would keep all of `*s` borrowed and fail to compile.
    // The token lives in a state field, crossing the callback boundary:
    // ```ignore
    // fn build_items<'a>(view: &'a ChartView, chart: &'a Chart, series: &'a [Series<'a>])
    //     -> Vec<PanelDraw<'a>> { /* prepare-only input */ }
    //
    // fn prepare(&self, _dev, _queue, _enc, res: &mut CallbackResources) -> Vec<CommandBuffer> {
    //     let s = res.get_mut::<FiggyState>().unwrap();
    //     if s.chart.consume_raster_dirty() {
    //         s.renderer.refresh_axis(&mut s.view, &s.chart, rect, crate::AxisRefresh::new()).unwrap();
    //     }
    //     let items = build_items(&s.view, &s.chart, &s.series);
    //     s.prepared = s.renderer.prepare(&items).ok(); // token into a state field
    //     vec![]
    // }
    // fn paint(&self, info, pass, res: &CallbackResources) {
    //     let s = res.get::<FiggyState>().unwrap();
    //     if let Some(prepared) = &s.prepared {
    //         let _ = s.renderer.paint_prepared(pass, target_size, prepared);
    //     }
    // }
    // ```
    // (One figgy widget per egui callback: with several callbacks sharing a
    // renderer, store one token per widget/panel — egui runs every
    // callback's prepare before any paint, so a single shared token would
    // be overwritten before the first paint. See the repository's
    // examples/egui/examples/egui_embed.rs.)

    // Headless PNG export.
}

// Export result type, scale clamping, PNG encoding.

// Public auxiliary types.

// DataRenderType branching helpers — which layers are needed and which
// sub-style to extract.

// WindowedRenderer — figgy owns the surface and swap chain.

#[cfg(test)]
mod prepare_raster_tests;
#[cfg(test)]
mod tests;

#[cfg(all(test, feature = "serde"))]
pub(crate) mod config_mutation;

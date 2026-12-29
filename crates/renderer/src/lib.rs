#![doc = include_str!("../README.md")]
#![doc = "\n## First chart: render a PNG\n\nThis is the complete native `line` example. With the `renderer` dependency above, copy it into `src/main.rs` and run `cargo run`. Rendering needs a working adapter; building the documentation does not.\n\n```rust,no_run\n"]
#![doc = include_str!("../examples/line.rs")]
#![doc = "\n```\n\nFor embedding, reuse your host's device/queue instead of the example's adapter setup. For editing, picking and exporting the current state, follow the workflow below.\n"]
#![doc = include_str!("../API.md")]

/// A call into a series kind's model code, compiled only with that kind's
/// feature (#620): `kind_call!("feynman", T, expr)`. Without the feature
/// the call reports the missing feature. The model refuses such a series at
/// validation in a build without it, so this is reached only when the model
/// was built with the feature and the renderer without it.
macro_rules! kind_call {
    ($feature:literal, $t:ty, $e:expr) => {{
        #[cfg(feature = $feature)]
        let result: ::core::result::Result<$t, crate::RuleKind> = $e;
        #[cfg(not(feature = $feature))]
        let result: ::core::result::Result<$t, crate::RuleKind> =
            Err(crate::RuleKind::FeatureDisabled {
                feature: $feature.into(),
            });
        result
    }};
}
pub(crate) use kind_call;

mod annotation;
#[cfg(feature = "annotation-image")]
mod annotation_image;
mod annotation_marks;
pub mod axis_render;
#[cfg(target_arch = "wasm32")]
mod browser_compile;
mod chart;
#[cfg(any(test, target_arch = "wasm32"))]
mod compile_schedule;
mod data;
/// The GPU drawing internals: pipelines, uniforms, the column pool's
/// machinery and the per-primitive draws the renderer issues. Public for the
/// renderer's own tests only (`test-internals`, #497); nothing here is a
/// stable API (#160). Device and surface setup is [`gpu`]; the column pool
/// types a host names are re-exported at the crate root.
#[cfg(feature = "test-internals")]
#[doc(hidden)]
pub mod data_render;
#[cfg(not(feature = "test-internals"))]
mod data_render;
mod decoration_render;
/// Sample data for the examples and the browser demo. Not part of the API
/// (#160).
#[doc(hidden)]
pub mod demo;
/// DX12 shader packs (#975): recording the HLSL of the stages an app
/// creates, for `figgy-dxil build`.
#[cfg(all(feature = "dxil-pack", not(target_arch = "wasm32")))]
mod dxil_pack;
#[cfg(all(feature = "dxil-pack", not(target_arch = "wasm32")))]
pub use dxil_pack::dxil_sources;
/// What a loaded DX12 shader pack answered (#975), for figgy's own tests.
#[cfg(all(
    feature = "dxil-pack",
    feature = "test-internals",
    not(target_arch = "wasm32")
))]
#[doc(hidden)]
pub use dxil_pack::runtime::{stats as dxil_pack_stats, table_sizes as dxil_pack_table_sizes};
mod error;
mod gpu_compile;

/// The wgpu crate figgy is built against. A host that shares its device,
/// queue or render pass with figgy names these types as `renderer::wgpu::*`,
/// so they are figgy's wgpu exactly, whatever version the host itself
/// depends on.
pub use wgpu;
/// GPU device and surface setup: the instance, adapter and device a
/// renderer is built on ([`RendererDevice::new`] takes the device and queue),
/// and the window surface helpers. A host that already owns a device skips
/// all of it.
pub mod gpu {
    pub use crate::data_render::{
        RenderOutcome, configure_surface, create_instance, create_surface_for_window,
        reconfigure_surface, render_clear, request_adapter_async as request_adapter,
        request_adapter_for_surface_async as request_adapter_for_surface,
        request_device_async as request_device, try_configure_surface,
    };
    #[cfg(not(target_arch = "wasm32"))]
    pub use crate::data_render::{
        request_adapter_blocking, request_adapter_for_surface_blocking, request_device_blocking,
        request_device_with_blocking,
    };
}
/// Contour label placement constants, for the renderer's own tests
/// (`test-internals`).
#[cfg(feature = "test-internals")]
#[doc(hidden)]
pub mod gpu_contour;
#[cfg(not(feature = "test-internals"))]
mod gpu_contour;
mod gpu_data_pick;
mod gpu_extent;
/// The GPU byte ledger's constructor and the tracked buffers, for the
/// renderer's own tests (`test-internals`).
#[cfg(feature = "test-internals")]
#[doc(hidden)]
pub mod gpu_memory;
#[cfg(not(feature = "test-internals"))]
mod gpu_memory;
mod gpu_pick;
#[cfg(not(target_arch = "wasm32"))]
mod gpu_poller;
mod gpu_readback;
mod init;
pub(crate) mod line_step;
/// The map chart's module (#699).
mod map;
/// The CPU twins of the shader coverage (`pick::cpu_twin`), for the
/// renderer's own tests (`test-internals` only).
#[cfg(feature = "test-internals")]
#[doc(hidden)]
pub mod pick;
#[cfg(not(feature = "test-internals"))]
mod pick;
/// The radial chart's module, whose vector parts the renderer's own tests read
/// (`test-internals` only).
#[cfg(feature = "test-internals")]
#[doc(hidden)]
pub mod radial;
#[cfg(not(feature = "test-internals"))]
mod radial;
/// The CPU canvas the decoration raster draws on, for the renderer's own
/// tests (`test-internals`).
#[cfg(feature = "test-internals")]
#[doc(hidden)]
pub mod raster;
#[cfg(not(feature = "test-internals"))]
mod raster;
mod render_warning;
mod renderer;
/// WGSL module assembly from fragment files (`assembled!`, each fragment's
/// text stored once) and the table of assembled modules, for the
/// renderer's own tests (`test-internals`).
#[cfg(feature = "test-internals")]
#[doc(hidden)]
pub mod shader_assembly;
#[cfg(not(feature = "test-internals"))]
mod shader_assembly;
pub use shader_assembly::ShaderSet;
// Hand-drawn geometry helpers + the `DecoStroker` strategy — consumed by the
// deco layer (`axis_render`) when `Config::draw_style` selects a stylized
// mode (`DrawStyle::Sketch`, …).
mod sketch;
mod streaming;
mod streaming_source;
mod streaming_upload;
/// The canvas text draws, for the renderer's own tests (`test-internals`).
/// The host's text calls are at the crate root.
#[cfg(feature = "test-internals")]
#[doc(hidden)]
pub mod text_render;
#[cfg(not(feature = "test-internals"))]
mod text_render;
mod vector_export;
/// Test support: the parts the vector export writes (`test-internals` only).
#[cfg(feature = "test-internals")]
#[doc(hidden)]
pub use vector_export::{WrittenPart, written_document_parts};

// Model layer (chart option SSoT, data containers, preset policies) lives in
// the sibling `model` crate. Re-exported module-by-module so every path keeps
// its single-crate spelling: `renderer::config::…`, `renderer::layout::…`, etc.
// (`chart` and `data` are renderer modules: dirty-flag tracking and the
// `ColumnSource` upload adapter are render-side machinery.)
pub use ::model::bounded_sources::{BoxColumn, BoxField};
/// The model's default builders, behind the `helpers` feature (#266).
#[cfg(feature = "helpers")]
pub use ::model::default;
/// Genomic coordinate axes (#645): the segment table a `bottom_x` or
/// `left_y` places data on, by segment and position.
pub use ::model::genomic;
/// Trees and dendrograms (#646): the tree series a tree column draws.
pub use ::model::hierarchy;
/// The chart chrome's placement, from the model (#160): where every grid
/// line, axis, tick and tick label goes. The renderer's machinery, public
/// for its own tests (`test-internals`).
#[cfg(feature = "test-internals")]
#[doc(hidden)]
pub use ::model::internal::chrome;
#[cfg(not(feature = "test-internals"))]
pub(crate) use ::model::internal::chrome;
/// The decoration sink the raster and vector writers draw through, from the
/// model: the renderer's machinery, public for its own tests.
#[doc(hidden)]
pub use ::model::internal::sink;
pub use ::model::monotonic;
pub use ::model::monotonic::{MappingChange, MonotonicError};
/// The monotonic sources and calls' results; with the `monotonic` feature
/// (#620).
#[cfg(feature = "monotonic")]
pub use ::model::monotonic::{
    MonotonicAppend, MonotonicInterleaved, MonotonicSlices, MonotonicSource, MonotonicSourceRef,
    MonotonicUpdate,
};
/// Chart themes, behind the `helpers` feature (#265).
#[cfg(feature = "helpers")]
pub use ::model::theme;
pub use ::model::{
    ConfigError, ConversionNote, ConversionNoteKind, ConversionReport, ConvertedColumn,
    ConvertedColumnRole, ConvertedDocument, Coordinates, RuleKind, SeriesUpload, UploadValues,
};
pub use ::model::{
    bounded_sources, box_plot, boxplot, categorical, color, colormap, config, coordinates,
    data_config, drag, format, layout, legend, line, preset, resize, select, size_legend, text,
    tick, validate,
};
// The sink types, at the root for the renderer's own modules and tests; hidden
// like `sink` itself.
#[doc(hidden)]
pub use sink::{DrawnPart, PlacedText, Sink, Slot};
#[cfg(feature = "helpers")]
mod helpers;
#[cfg(feature = "helpers")]
pub use helpers::{ExportFormat, HeadlessOptions, SaveError, check_theme_draw_style};
/// One call per chart that is built from existing parts (#946): volcano,
/// Manhattan, Kaplan–Meier and the other builders, behind the `bio` feature.
#[cfg(feature = "bio")]
pub mod bio;

// Public API re-exports.
pub use annotation::{
    AnnotationGeometry, AnnotationMap, AnnotationPreview, BoundedAnnotationFrame, LayerHit,
    pixel_space_for_config, preview_annotation,
};
pub use chart::{
    Chart, FitAxes, FitAxis, FitAxisRef, FitExtent, FitScope, LinkedFitData, box_plot_value_extent,
    category_bar_value_extent, range_bar_extents,
};
pub use color::Color;
pub use colormap::ColorMap;
pub use config::{
    BarAlign, ColorBarOptions, Config, DataSelectionsConfig, LayoutState, LegendMismatch,
    PickedDataRef,
};
pub use data::{
    COLUMN_VALUE_BYTES, COLUMN_VALUE_F32S, ColumnId, ColumnLanes, ColumnPairWriter,
    ColumnRangeWriteError, ColumnSource, HiLoColumnSource, StreamColumnSource,
    split_f64_to_f32_pair,
};
pub use data_config::{
    BoxSeries, CategoryBarSeries, ChannelImageSeries, DataBarBinStyleConfig, DataBarStyleOverride,
    DataErrorBarPointStyleConfig, DataErrorBarPointStyleOverride, DataErrorBarStyleConfig,
    DataLineStyleConfig, DataRenderType, DataScatterStyleConfig, ErrorBars, ErrorRef,
    FieldProjection, FieldSeries, HistogramSeries, ImageChannel, LineFill, LineInterpolation,
    MAX_CONTOUR_LEVELS, MonotonicFollow, MonotonicLineSeries, ParallelSeries, RadarPolygonSeries,
    RadarSeriesLabels, RangeBarSeries, RgbImageSeries, ScatterShape, SeriesConfig, SeriesRef,
    StreamlineArrows, StreamlineSeries, TernarySeries, VectorSeries, XySeries,
};
// The column pool: the sources a host registers, the growth and
// defragmentation policies, the pool a renderer reads from and its handles
// and errors. The rest of `data_render` is the renderer's machinery.
pub use data_render::{
    AllocError, BOX_PLOT_RECORD, BatchSource, ColumnHandle, ColumnPool, DefragPolicy, FishSource,
    FlowSource, FlowStats, GrowthPolicy, MAX_RECORD_FIELDS, RaggedSource, RecordSchema,
    RecordSource, RowSetSource, TREE_ROOT, TreeSource, TriangleSource,
};
// Where a paint call draws: the target's size and the host's clip (#581).
pub use data_render::PaintTarget;
pub use drag::Draggable;
pub use error::{FiggyError, FontRole, Result, SurfaceAcquireKind};
pub use gpu_data_pick::{DataPickResult, GpuDataPickTicket};
pub use gpu_extent::{
    GpuErrorbarExtent, GpuErrorbarExtentEngine, GpuErrorbarExtentTicket, GpuExtentError,
    GpuFieldExtentMode, GpuSeriesExtent, GpuSeriesExtentColumnIds, GpuSeriesExtentMode,
    GpuSeriesExtentTicket, GpuSeriesFitMode,
};
pub use gpu_memory::{
    GpuLedger, GpuMemoryUsage, GpuResourceKind, ResidentAdmission, ResidentAdmissionRequest,
    ResidentAdmissionStatus, StreamedAdmission,
};
pub use gpu_pick::{
    GpuPickError, GpuPickTicket, InkOwner, NearestDatum, NearestPick, NearestPickTicket,
};
#[cfg(feature = "region_select")]
pub use gpu_pick::{
    RegionSelectRequest, RegionSelectTicket, RowSelection, SelectionMode, SelectionRegion,
};
pub use gpu_readback::TryResolve;
#[cfg(target_arch = "wasm32")]
pub use init::wait_browser_submitted_work;
pub use init::{INIT_EVENT_SCHEMA_VERSION, InitEvent, InitPhase, PickingOptions, PrewarmOptions};
pub use pick::{PickResult, PickedData, PickedPoint};
pub use preset::{AxisPreset, ColorCycle};
pub use render_warning::{
    AnnotationSkip, RenderWarning, SpacingRejection, SubplotAxis, WarningAxis,
};
pub use renderer::{
    AnnotationRefresh, AutoFitAllTicket, AutoFitCommit, AxisRefresh, AxisViewState,
    ChartColumnsReplacement, ChartDrawItem, ChartId, ChartMut, ChartRef, ChartRenderStamp,
    ChartSourcesReplacement, ChartStyle, ChartView, ChartViewLayerStamps, ChartViewState,
    ColumnUpload, ColumnWordsRead, DisplayHold, ExportOptions, ExportReadiness, ExportScope,
    ExportSource, ExportStep, ExportTicket, FIT_RANGES_PADDING, FirstFrame, FitCommitToken,
    FrameGuard, GpuCompletions, GpuPickRequest, LinkExitFitTicket, LinkExitWrite, MIN_EXPORT_SCALE,
    PaperSize, PipelineCounts, PipelineFailure, PipelineFailureKind, PipelinePreparation,
    PipelineReadiness, PipelineStatus, PoolRelease, PowerPreference, PreparationFeature,
    PreparedFrame, PreparedPipelines, RadialLabelFitTicket, RasterImage, ReadinessError,
    ReadinessStatus, RegisteredChartDrawItem, RenderRevision, Renderer, RendererColumnUpsert,
    RendererDevice, ResolvedAutoFitAll, ResolvedLinkExitFit, ResolvedRadialLabelFit, Series,
    SeriesDrawInfo, StreamingOperation, StreamingSelectionRequest, StreamingSelectionTicket,
    StyleOptions, VECTOR_MARKS_CHUNK_BYTES, VectorData, VectorDocument, VectorExport,
    VectorExportStep, VectorMarks, VectorMarksTicket, VectorText, ViewOptions, WindowOptions,
    WindowedRenderer, clamp_export_scale, display_config_for_surface, dpi_to_scale,
    draw_style_supports, encode_png, energy_level_records, fit_display_panel, place_document,
};
/// The monotonic chart (#271); with the `monotonic` feature (#620).
#[cfg(feature = "monotonic")]
pub use renderer::{
    MonotonicChart, MonotonicChartDrawItem, MonotonicChartId, MonotonicChartRef, MonotonicGroupRef,
    MonotonicRange, MonotonicSourceNeed,
};
pub use resize::{Resizable, ResizeHandle};
pub use select::{
    AxisElement, AxisLabelElement, AxisTitleElement, ChartTitleElement, ColorBarAxisElement,
    ColorBarElement, ColorBarLabelElement, ColorBarTitleElement, DataAreaElement, HitId, HitMap,
    LegendElement, OverlayAxisElement, OverlayAxisLabelElement, OverlayAxisTitleElement,
    OverlayLegendElement, OverlayXAxisElement, OverlayXAxisLabelElement, OverlayXAxisTitleElement,
    Selectable, SelectionBox, SelectionGeometry, SelectionOutline, SubplotElement,
};
pub use streaming_source::{
    AutoStreamRange, AutoStreamSourceVersion, AutoStreamingProgress, AutoStreamingRangeRequest,
    AutoStreamingRequest, LogicalColumn, RenderInterruptStatus, StepDirection, StreamBounds,
    StreamColumn, StreamEncoding, StreamRangeSourceBinding, StreamReplay, StreamSourceBinding,
    StreamStatistics, StreamingChartOptions, StreamingLimits, StreamingProgress, StreamingState,
    StreamingStatus, StreamingUsage, ViewResidencyStatus,
};
pub use text::{MeasureText, TextAlign};
pub use text_render::{
    CpuTextMeasure, FontPolicy, TextMetrics, font_family_available, measure_plain_text,
    measure_rich_text, register_font_bytes, register_font_static,
};

/// The surface material shared by bars, boxes and sectors.
pub use model::Material;
pub use model::categorical::CategoricalChart;
/// The series, selection and style types of the legacy chart documents,
/// kept as readers for documents written before 0.13.
pub use model::legacy;
pub use model::{FillPattern, FillPatternKind};
// The current types the legacy document modules also re-export.
/// The map chart (#699): without the `map` feature the renderer registers
/// no map chart.
#[cfg(feature = "map")]
pub use map::{
    MapCamera, MapConfig, MapConfigError, MapError, MapFeature, MapFrame, MapHighlight,
    MapLabelOffset, MapLabelStyle, MapLayerStyle, MapLegend, MapLinkError, MapPick, MapPickTicket,
    MapScaleBar, MapSource, TileId, TileReply,
};
pub use model::{
    BoxOutlierShape, BoxPlotLabels, BoxPlotOverride, BoxPlotStyle, BoxPlotTarget, Category,
    CategoryBarDirection, CategoryBarLabelFormat, CategoryBarLabels, CategoryBarMode,
    CategoryBarOverride, CategoryBarStyle, CategoryBarTarget, RadarLabels, RadarMarker,
    RadarSeriesStyle,
};
pub use radial::{
    InnerLabelFallback, MAX_RADIAL_SLICES, MAX_SUNBURST_DEPTH, RadialChart, RadialError,
    RadialInteraction, RadialKind, RadialLabelFormat, RadialLabels, RadialOutline, RadialSlice,
    RadialSplit, RadialStyle, RadialTarget,
};
/// The radial chart's frame, pick and handles (#512): without the `radial`
/// feature (#620) the renderer registers no radial chart.
#[cfg(feature = "radial")]
pub use radial::{RadialExportBackground, RadialFrame, RadialLayout, RadialPickTicket};
#[cfg(feature = "map")]
pub use renderer::{LinkOwner, MapArchiveId, MapChartId, MapChartMut, MapChartRef, MapLinkId};
#[cfg(feature = "radial")]
pub use renderer::{RadialChartId, RadialChartMut, RadialChartRef};

pub use model::box_plot::BoxPlotChart;
/// Polar coordinates for the Cartesian chart: `PolarOptions` for
/// `Config.polar`, the angle unit and segment interpolation it reads, and the
/// `PolarGeometry` circle the chart draws into.
pub mod polar {
    #![doc = include_str!("../POLAR.md")]
    pub use model::polar::{
        DEFAULT_RADIAL_LABEL_ANGLE_DEGREES, MAX_POLAR_ARC_PIECES, screen_to_spoke_offset,
        spoke_offset_to_screen,
    };
}
pub use model::polar::{
    AngleMap, AngleUnit, GridShape, PolarGeometry, PolarInterpolation, PolarOptions,
};
/// Ternary coordinates for the Cartesian chart: `TernaryOptions` for
/// `Config.ternary` and the `TernaryGeometry` triangle the chart draws into.
pub mod ternary {
    #![doc = include_str!("../TERNARY.md")]
    pub use model::ternary::{side_component, ternary_axis};
}
pub use model::ternary::{TernaryGeometry, TernaryOptions, TernaryRegionStyle};
/// 3D charts: `View3d` for `Config.view_3d`, the camera a heatmap is drawn
/// through as a surface, and `SurfaceStyle`, the surface's look.
pub mod view3d {
    #![doc = include_str!("../SURFACE.md")]
    pub use model::view3d::{
        AmbientOcclusion, BoxEdge, DepthCue, Outline3d, Projection3d, SurfaceWireframe, ViewMatrix,
        box_axis,
    };
}
pub use model::view3d::{SurfaceStyle, View3d};
/// Parallel coordinates for the Cartesian chart (#141): `ParallelOptions`
/// for `Config.parallel`, one `ParallelAxis` range per category of the
/// bottom axis.
pub mod parallel {
    pub use model::parallel::LABEL_BACKDROP_PAD;
}
pub use model::parallel::{ParallelAxis, ParallelOptions};
/// Energy-level (Grotrian) diagrams (#203): the DataLess
/// [`DataRenderType::EnergyLevels`]
/// series' records, look and placement.
pub mod energy_levels {
    pub use model::energy_levels::{
        InsetMarkerParts, LevelBand, LevelBandStyle, LevelLabelSide, LevelStrokeStyle, PickedRow,
        TransitionArrowStyle, drawn_records,
    };
    /// The placement's results; with the `energy_levels` feature (#620).
    #[cfg(feature = "energy_levels")]
    pub use model::energy_levels::{LevelHit, LevelLayout};
    /// The placement bundle, for the renderer's own tests
    /// (`test-internals`); it lives in the model's hidden `internal` module.
    #[cfg(all(feature = "test-internals", feature = "energy_levels"))]
    #[doc(hidden)]
    pub use model::internal::energy_levels::LevelPlacement;
}
pub use model::energy_levels::{
    EnergyLevel, EnergyLevelSeries, EnergyLevelStyle, IonizationLimit, LabelPart, LevelRole,
    LevelView, SpectralColors, Transition, TransitionDirection, WavelengthLabels, WavelengthUnit,
};
// Triangle mesh fields (#210): the `DataRenderType::TriMesh` series, its
// value location and look.
pub use model::tri_mesh::{MeshValueLocation, MeshValues, TriMeshSeries};
// Ribbons and arcs between intervals (#649): the `DataRenderType::Ribbon`
// series, its ends and look; with the `ribbon` feature.
#[cfg(feature = "ribbon")]
pub use model::ribbon::{
    ArcSide, ChordLayout, FlowColor, FlowLayout, FlowNode, FlowPart, MAX_RIBBON_STROKE_WIDTH,
    RibbonAxis, RibbonEnd, RibbonFlow, RibbonLane, RibbonMode, RibbonOutline, RibbonSeries,
    SankeyLayout,
};
// Polygon series (#650): many filled polygons from a ragged vertex column.
pub use model::polygon::{PolygonCategory, PolygonColor, PolygonOutline, PolygonSeries};
// Fish and Muller plots (#674): clone frequencies over time as nested bands.
pub use model::fish::{FishLayout, FishSeries};
// Pathway and interaction networks (#669): the `DataRenderType::Edges`
// series between the rows of a node scatter series, and its heads.
pub use model::network::{EdgeHead, EdgeSeries, MAX_EDGE_GAP, MAX_EDGE_WIDTH};
// Molecules on a 3D chart (#560): the `DataRenderType::Molecule` series,
// its bonds and look.
// Cartoons on a 3D chart (#562): the `DataRenderType::Cartoon` series,
// its secondary-structure codes and look.
pub use model::cartoon::{
    CartoonColor, CartoonHelix, CartoonSeries, CartoonStyle, SecondaryStructure,
};
pub use model::molecule::{
    MoleculeBonds, MoleculeColor, MoleculeRepresentation, MoleculeSeries, MoleculeStyle,
};
/// Feynman diagrams (#234): a DataLess series kind, re-exported from the
/// model.
pub mod feynman {
    #![doc = include_str!("../FEYNMAN.md")]
}
pub use model::feynman::{
    FeynmanHit, FeynmanLabelPart, FeynmanLayout, FeynmanPicked, FeynmanSeries, FeynmanStyle,
    FeynmanVertex, MomentumArrow, MomentumSide, ParticleLine, Propagator, TimeDirection,
    VertexMarker, VertexRole, Wiggle,
};
/// Radar charts: radar series on a polar chart with a categorical angle
/// axis, and the legacy `RadarChart` document `Config::from_radar` reads.
pub mod radar {
    #![doc = include_str!("../RADAR.md")]
}
pub use model::radar::{MIN_RADAR_CATEGORIES, RadarChart};

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "../tests/support/gpu.rs"]
mod test_gpu;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod test_driver_quirks;

pub use model::decoration::{DecorationId, DecorationLayout, DecorationOffset};
#[doc(hidden)]
pub use model::internal::{ExpandedPanel, Expansion};
pub use model::{
    Anchor, AnchorKind, Annotation, AnnotationAxis, AnnotationElement, AnnotationHandle,
    AnnotationKind, AnnotationLayer, AnnotationLineStyle, AnnotationSpace, ArrowHead, ArrowStyle,
    AxisMap, AxisSpace, BoxStyle, CellRef, DockSide, InsetAnchor, InsetMarker, LayerRef, NoteAlign,
    OverlayLayer, PixelSpace, ShapeArea, ShapeStyle, Subplot, SubplotTextScale, TableAnnotation,
    TableLine, TableMetrics, TableStyle, TrackDock,
};
pub mod decoration;

pub use model::BoundedTitleOptions;

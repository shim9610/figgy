#![doc = include_str!("../README.md")]

pub mod bounded_sources;
pub mod categorical;
pub mod color;
pub mod colormap;
pub mod config;
pub mod coordinates;
pub use coordinates::Coordinates;
pub mod data;
pub mod data_config;
pub mod decoration;
mod defaults;
#[cfg(feature = "helpers")]
pub mod helpers;
#[cfg(feature = "helpers")]
pub use helpers::default;
#[cfg(feature = "helpers")]
pub use helpers::theme;
pub mod drag;
pub use decoration::{DecorationElement, DecorationId, DecorationLayout, DecorationOffset};
pub mod annotation;
pub mod layer;
pub use annotation::{
    Anchor, AnchorKind, Annotation, AnnotationAxis, AnnotationElement, AnnotationHandle,
    AnnotationKind, AnnotationLineStyle, AnnotationSpace, ArrowHead, ArrowStyle, AxisMap,
    AxisSpace, BoxStyle, MeasuredText, NoteAlign, PixelSpace, ShapeArea, ShapeStyle,
    TableAnnotation, TableLine, TableMetrics, TableStyle,
};
pub use layer::{
    AnnotationLayer, CellRef, DockSide, InsetAnchor, InsetMarker, LayerRef, OverlayLayer, Subplot,
    SubplotTextScale, TrackDock,
};
pub mod format;
pub mod genomic;
/// The renderer's machinery, not a host API (#496).
#[doc(hidden)]
pub mod internal;
// The crate's own paths to the machinery `internal` holds.
pub(crate) use internal::{chrome, sink};
pub mod layout;
pub mod legend;
pub mod line;
#[cfg(feature = "map")]
pub mod map;
pub mod monotonic;
pub mod preset;
pub mod probability;
pub mod radial;
pub mod resize;
pub mod rule;
pub mod select;
pub mod size_legend;
pub mod text;
pub mod tick;
pub use rule::RuleKind;
pub mod validate;
pub use validate::ConfigError;

// Public API re-exports.
pub use bounded_sources::{
    ConversionNote, ConversionNoteKind, ConversionReport, ConvertedColumn, ConvertedColumnRole,
    ConvertedDocument, SeriesUpload, UploadValues,
};
pub use color::Color;
pub use colormap::ColorMap;
pub use config::{
    AxisBreak, AxisBreakStyle, AxisBreaks, BarAlign, BreakMark, ColorBarOptions, Config,
    DOCUMENT_VERSION, DataSelectionsConfig, LayoutState, MAX_AXIS_BREAK_GAP_PX, MAX_AXIS_BREAKS,
    PickedDataRef, PieceSizing, RowsLook,
};
pub use data::ColumnId;
pub use data_config::{
    BarGroups, BoxPlotSeriesLabels, BoxSeries, CategoryBarSeries, CategoryBarSeriesLabels,
    ChannelImageSeries, DataBarBinStyleConfig, DataBarStyleOverride, DataErrorBarPointStyleConfig,
    DataErrorBarPointStyleOverride, DataErrorBarStyleConfig, DataLineStyleConfig, DataRenderType,
    DataScatterPointStyleConfig, DataScatterPointStyleOverride, DataScatterStyleConfig, ErrorBars,
    ErrorRef, FieldProjection, FieldSeries, HistogramSeries, ImageChannel, LineFill,
    LineInterpolation, LineOffsets, MAX_CONTOUR_LABEL_ANCHORS, MAX_CONTOUR_LEVELS, ParallelSeries,
    PointColorMap, PointSizeMap, RadarPolygonSeries, RadarSeriesLabels, RangeBarSeries,
    RgbImageSeries, ScatterShape, SeriesConfig, SeriesRef, SizeScale, StreamlineArrows,
    StreamlineSeries, TernarySeries, VectorColorMap, VectorComponents, VectorPivot, VectorScale,
    VectorSeries, VectorStyle, XySeries,
};
pub use drag::Draggable;
pub use preset::{AxisPreset, ColorCycle};
pub use resize::{Resizable, ResizeHandle};
pub use select::{
    AxisElement, AxisLabelElement, AxisTitleElement, ChartTitleElement, ColorBarAxisElement,
    ColorBarElement, ColorBarLabelElement, ColorBarTitleElement, DataAreaElement, HitId, HitMap,
    LegendElement, OverlayAxisElement, OverlayAxisLabelElement, OverlayAxisTitleElement,
    OverlayLegendElement, OverlayXAxisElement, OverlayXAxisLabelElement, OverlayXAxisTitleElement,
    Selectable, SelectionBox, SelectionGeometry, SelectionOutline, SubplotElement,
};
pub use text::{MeasureText, SwatchOutline, TextAlign, TextExtents};

pub mod material;
pub use material::{FillPattern, FillPatternKind, Material};

pub use categorical::CategoricalChart;
pub use radial::{
    InnerLabelFallback, RadialChart, RadialInteraction, RadialKind, RadialLabelFormat,
    RadialLabels, RadialOutline, RadialSlice, RadialSplit, RadialStyle, RadialTarget,
};

pub mod box_plot;
pub use box_plot::BoxPlotChart;
/// The module's former name, kept for one release (#496).
#[doc(hidden)]
pub mod boxplot {
    #![allow(deprecated)]
    #[deprecated(note = "renamed to `box_plot::BoxPlotChart`")]
    pub type BoxPlotChart = crate::box_plot::BoxPlotChart;
    #[deprecated(note = "renamed to `box_plot::BoxOutlierShape`")]
    pub type BoxOutlierShape = crate::box_plot::BoxOutlierShape;
    #[deprecated(note = "renamed to `box_plot::BoxPlotLabels`")]
    pub type BoxPlotLabels = crate::box_plot::BoxPlotLabels;
    #[deprecated(note = "renamed to `box_plot::BoxPlotOverride`")]
    pub type BoxPlotOverride = crate::box_plot::BoxPlotOverride;
    #[deprecated(note = "renamed to `box_plot::BoxPlotStyle`")]
    pub type BoxPlotStyle = crate::box_plot::BoxPlotStyle;
    #[deprecated(note = "renamed to `box_plot::BoxPlotTarget`")]
    pub type BoxPlotTarget = crate::box_plot::BoxPlotTarget;
}
pub mod cartoon;
pub mod energy_levels;
pub mod feynman;
pub mod fish;
pub mod hierarchy;
/// The series, selection and style types of the legacy chart documents,
/// kept as readers for documents written before 0.13 (#496).
pub mod legacy;
pub mod molecule;
pub mod network;
pub mod parallel;
pub mod polar;
pub mod polygon;
pub mod ribbon;
pub mod ternary;
pub mod tri_mesh;
pub mod view3d;
pub use cartoon::{CartoonColor, CartoonHelix, CartoonSeries, CartoonStyle, SecondaryStructure};
pub use energy_levels::{
    EnergyLevel, EnergyLevelSeries, EnergyLevelStyle, IonizationLimit, LabelPart, LevelLabelSide,
    LevelRole, LevelStrokeStyle, LevelView, SpectralColors, Transition, TransitionArrowStyle,
    TransitionDirection, WavelengthLabels, WavelengthUnit,
};
pub use feynman::{
    FeynmanHit, FeynmanLabelPart, FeynmanLayout, FeynmanPicked, FeynmanSeries, FeynmanStyle,
    FeynmanVertex, MomentumArrow, MomentumSide, ParticleLine, Propagator, TimeDirection,
    VertexMarker, VertexRole, Wiggle,
};
pub use fish::{FishLayout, FishSeries};
pub use hierarchy::{
    TreeAxis, TreeColors, TreeDepth, TreeNodeSet, TreeNodes, TreeSeries, TreeShape,
};
pub use molecule::{
    MoleculeBonds, MoleculeColor, MoleculeRepresentation, MoleculeSeries, MoleculeStyle,
};
pub use network::{EdgeHead, EdgeSeries};
pub use parallel::{ParallelAxis, ParallelOptions};
pub use polar::{
    AngleMap, AngleUnit, GridShape, MAX_POLAR_ARC_PIECES, PolarGeometry, PolarInterpolation,
    PolarOptions,
};
pub use polygon::{PolygonCategory, PolygonColor, PolygonOutline, PolygonSeries};
pub use ribbon::{
    ArcSide, ChordLayout, FlowColor, FlowLayout, FlowNode, FlowPart, MAX_RIBBON_STROKE_WIDTH,
    RibbonAxis, RibbonEnd, RibbonFlow, RibbonLane, RibbonMode, RibbonOutline, RibbonSeries,
    SankeyLayout,
};
pub use tri_mesh::{MeshValueLocation, MeshValues, TriMeshSeries};
pub mod radar;
pub use radar::{MIN_RADAR_CATEGORIES, RadarChart};
// The current types the legacy document modules also re-export.
pub use config::Category;
pub use data_config::{
    BoxOutlierShape, BoxPlotLabels, BoxPlotOverride, BoxPlotStyle, BoxPlotTarget,
    CategoryBarDirection, CategoryBarLabelFormat, CategoryBarLabels, CategoryBarMode,
    CategoryBarOverride, CategoryBarStyle, CategoryBarTarget, RadarLabels, RadarMarker,
    RadarSeriesStyle,
};

pub mod bounded_title;
pub use bounded_title::{BoundedTitleOptions, DocumentTextSizes};

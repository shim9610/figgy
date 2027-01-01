//! figgy charts as egui widgets, built every frame in egui_plot's style.
//! The builders follow egui_plot's; the items take the host's x and y
//! columns by reference instead of point lists, so porting egui_plot code
//! rewrites its item constructors (the README has a porting table).
//!
//! The crate's name is provisional. It embeds the figgy renderer in an egui
//! app that draws with `egui-wgpu` (eframe's `wgpu` renderer):
//!
//! - [`Plot`]: lines, points, bars, histograms, heatmaps, box plots,
//!   candles and bands ([`Line`], [`Points`], [`BarChart`], [`Histogram`],
//!   [`Heatmap`], [`BoxPlot`], [`Candles`], [`Band`]), with annotations
//!   ([`Text`], [`Note`], [`HLine`], [`VLine`], [`Span`], [`Arrows`]). An
//!   item takes the host's data by reference ([`PlotData`]: `&xs`,
//!   `xs.as_slice()`), or a host's own [`ColumnSource`] in a [`HostColumn`];
//!   the plot uploads it to the GPU on first use and again only when the
//!   item's `revision` or length changes.
//! - [`PolarPlot`] and [`RadarChart`]: polar lines, points, roses and
//!   annular heatmaps, and radar polygons ([`RadarPolygon`]).
//! - [`Plot3D`]: surfaces, lines and points in a 3D box ([`Surface`],
//!   [`Line3D`], [`Points3D`]), orbited by a drag.
//! - [`PieChart`]: pie, donut and sunburst charts of the host's
//!   [`Slice`]s.
//! - [`MonotonicPlot`]: live telemetry, oscilloscope and sensor views. A
//!   [`MonotonicGroup`] lends the host's [`MonotonicSource`] for the frame;
//!   the plot keeps no samples.
//! - [`FiggyStyle`]: chart colours, fonts and grids that follow
//!   [`egui::Visuals`], or one of figgy's theme families.
//!
//! Install the renderer once, then build plots every frame:
//!
//! ```no_run
//! # fn setup(cc: &eframe::CreationContext<'_>) -> Result<(), egui_figure::Error> {
//! let render_state = cc.wgpu_render_state.as_ref().expect("eframe's wgpu renderer");
//! egui_figure::FiggyContext::install(&cc.egui_ctx, render_state, Default::default())?;
//! # Ok(()) }
//! # fn ui(ui: &mut egui::Ui, xs: &[f64], ys: &[f64]) {
//! use egui_figure::{Legend, Line, Plot};
//! Plot::new("signal").legend(Legend::default()).show(ui, |plot_ui| {
//!     plot_ui.line(Line::new("signal", xs, ys));
//! });
//! # }
//! ```
//!
//! Each plot's state (bounds, selection, hidden items) lives in egui's
//! memory under its id; its chart, view and GPU columns live in the figgy
//! context, in egui-wgpu's `CallbackResources`. Each plot paints through an
//! egui-wgpu paint callback whose `prepare` opens a frame guard, prepares
//! the plot's chart and keeps the plot's own `PreparedFrame` token, and
//! whose `paint` records that token.
//!
//! The crate is native only: on `wasm32` the library is empty, and the
//! browser product is the `figgy` crate.

#![cfg(not(target_arch = "wasm32"))]

mod annotations;
mod buffer;
mod context;
mod error;
mod export;
mod figure;
mod input;
mod interaction;
mod items;
mod limits;
#[cfg(feature = "map")]
mod map;
mod monotonic;
mod options;
mod paint;
mod pie;
mod plot;
mod plot3d;
mod polar;
mod response;
mod shell;
mod slot;
mod style;
mod summary;

pub use annotations::{Arrows, Axis, HLine, Note, Span, Text, VLine};
pub use buffer::MonotonicBuffer;
#[cfg(feature = "test-internals")]
#[doc(hidden)]
pub use context::PlotStats;
pub use context::{FiggyContext, FiggyOptions};
pub use error::{Error, RendererError};
pub use export::ExportScale;
pub use figure::{Figure, FigureDocument, FigureUi};
pub use interaction::{Consumed, DragAction, InputPolicy, Interaction, Propagation, ZoomModifiers};
pub use items::{
    Band, BarChart, BoxPlot, Candles, Heatmap, Histogram, HostColumn, IdSource, Line, LineStyle,
    MarkerShape, PlotColumn, PlotData, Points, RadarPolygon, Violin, ViolinCurve,
};
pub use limits::{Capacity, raise_data_limits};
#[cfg(feature = "map")]
pub use map::{MapPlot, MapUi};
pub use monotonic::{MonotonicGroup, MonotonicLine, MonotonicPlot, MonotonicPlotUi};
pub use options::{AutoFit, Corner, Legend};
pub use pie::{PieChart, PieLabelFormat, PieLabels, PieUi, Slice};
pub use plot::{Plot, PlotUi, export_pdf, export_png, export_svg};
pub use plot3d::{Line3D, Plot3D, Plot3DUi, Points3D, Surface};
pub use polar::{AngleLabels, PolarPlot, PolarPlotUi, RadarChart, RadarUi};
pub use response::{DataIndex, PlotBounds, PlotResponse};
pub use style::{FiggyStyle, VisualsStyle};

/// The figgy renderer the widgets draw with: the document types the
/// widgets' and items' `configure` edit ([`Config`](renderer::Config),
/// [`SeriesConfig`](renderer::SeriesConfig),
/// [`RadialChart`](renderer::RadialChart)) and the export options of
/// [`export_svg`] and [`export_pdf`]. Its version is the one this crate
/// was built against.
pub use renderer;
/// figgy's colour, the stops of a [`ColorMap::Custom`] map. From an
/// [`egui::Color32`] `c`: `let [r, g, b, a] = c.to_srgba_unmultiplied();
/// Color::from_rgba8(r, g, b, a)`.
pub use renderer::Color;
/// Colour maps for [`Heatmap::colormap`].
pub use renderer::ColorMap;
/// The live data a [`MonotonicGroup`] lends, and the slice-backed source,
/// with the sample types and the runs [`MonotonicSource::lend`] visits.
pub use renderer::monotonic::{MonotonicElement, MonotonicRun, MonotonicSlices, MonotonicSource};
/// figgy's theme families, for [`FiggyStyle::named`].
pub use renderer::theme::ThemeFamily;
/// A 3D plot's projection.
pub use renderer::view3d::Projection3d;
/// Polar axes' angle unit and grid shape, and a radar polygon's marker.
pub use renderer::{AngleUnit, GridShape, RadarMarker};
/// The host data an item takes: implemented for `[f64]`, `[f32]` and
/// other slices, and implementable for a host type.
pub use renderer::{ColumnLanes, ColumnPairWriter, ColumnRangeWriteError, ColumnSource};
/// The rows a lasso or box selected ([`DragAction::Lasso`],
/// [`FiggyContext::region_selection`]) and how a selection joins another.
pub use renderer::{RowSelection, SelectionMode};

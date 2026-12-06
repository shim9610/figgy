//! figgy charts as egui widgets (#566).
//!
//! `figgy-egui` embeds the figgy renderer in an egui app that draws with
//! `egui-wgpu` (eframe's `wgpu` renderer). It covers what egui apps use:
//!
//! - [`MonotonicPlot`]: live telemetry, oscilloscope and sensor views
//!   through figgy's monotonic chart. The host keeps its samples and lends
//!   them as a [`MonotonicSource`](renderer::monotonic::MonotonicSource) to
//!   each call that reads them; the widget keeps no copy.
//! - [`Chart`]: line and scatter (`Xy`), category bars and heatmap
//!   (`Field`) series over columns registered through
//!   [`ColumnSource`](renderer::ColumnSource).
//! - [`PreparedChart`]: the escape hatch that paints any chart the host
//!   prepares itself.
//! - [`FiggyStyle`]: chart colours, fonts and grids that follow
//!   [`egui::Visuals`], or one of figgy's named theme families.
//!
//! [`FiggyContext::new`] installs one [`renderer::Renderer`] in egui-wgpu's
//! `CallbackResources`. Each widget paints through an egui-wgpu paint
//! callback: the callback's `prepare` opens a frame guard, prepares the
//! widget's chart and keeps the widget's own `PreparedFrame` token, and its
//! `paint` records that token.
//!
//! ```no_run
//! # fn demo(render_state: &egui_wgpu::RenderState, ui: &mut egui::Ui) -> Result<(), figgy_egui::Error> {
//! use figgy_egui::{FiggyContext, FiggyOptions, MonotonicPlot};
//! use renderer::{MonotonicGroupRef, MonotonicRange, SeriesConfig};
//! use renderer::monotonic::MonotonicSlices;
//!
//! let figgy = FiggyContext::new(render_state, FiggyOptions::default())?;
//! let series = vec![SeriesConfig::monotonic_line("ch0", "daq", 0)];
//! let mut plot = MonotonicPlot::new(&figgy, renderer::default::default_config(), series)?;
//!
//! // The host's samples, lent to each call that reads them.
//! let samples: Vec<f32> = (0..10_000).map(|i| (i as f32 * 0.01).sin()).collect();
//! let channels = [samples.as_slice()];
//! let source = MonotonicSlices::new(0.0, 1e-3, &channels);
//! plot.set_monotonic("daq", &source, MonotonicRange::Autoscale)?;
//!
//! // Every frame: the rect may have changed, so `show` takes the sources.
//! let response = plot.show(ui, &[MonotonicGroupRef::new("daq", &source)]);
//! if let Some(hovered) = &response.hovered {
//!     println!("hovering {hovered:?}");
//! }
//! # Ok(()) }
//! ```
//!
//! The crate is native only: on `wasm32` the library is empty, and the
//! browser product is the `figgy` crate.

#![cfg(not(target_arch = "wasm32"))]

mod context;
mod error;
mod export;
mod input;
mod paint;
mod response;
mod slot;
mod style;
mod widgets;

pub use context::{FiggyContext, FiggyOptions};
pub use error::Error;
pub use export::ExportScale;
pub use response::{DataIndex, FiggyResponse};
pub use style::{FiggyStyle, VisualsStyle};
pub use widgets::{Chart, MonotonicPlot, PrepareChart, PreparedChart};

/// The renderer this crate draws with, re-exported so hosts name the same
/// version.
pub use renderer;

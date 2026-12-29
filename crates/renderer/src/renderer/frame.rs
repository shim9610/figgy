//! Frame assembly: chart views and their layer textures, the prepared frame
//! and its per-series products, resident display caches, panel placement for
//! layered documents, and the prepare, refresh and paint entry points.

use super::*;

mod chart_view;
mod four_pass;
mod ink_mask;
pub(super) mod offscreen;
mod paint;
mod panels;
mod prepared;
mod prepared_layers;
mod resident;
mod submit;
mod views;
pub use views::{AnnotationRefresh, AxisRefresh, ViewOptions};

pub use chart_view::*;
pub(super) use four_pass::*;
pub(super) use ink_mask::*;
pub(super) use offscreen::*;
pub use panels::*;
pub use prepared::*;
pub(super) use prepared_layers::*;
pub(super) use resident::*;

/// Key + bytes of one baked constellation backdrop. `bake_gen` is a
/// monotonically increasing stamp; a `ChartView` whose grid texture already
/// holds this generation skips the (w·h·4)-byte re-upload too.
pub(super) struct SpaceBgCache {
    pub(super) key: SpaceBgKey,
    pub(super) bake_gen: u64,
    pub(super) rgba: Vec<u8>,
}

/// What the Milkyway backdrop is baked from. [`Self::bake`] reads the key
/// and nothing else, so a backdrop parameter that is not compared here does
/// not reach the raster.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct SpaceBgKey {
    pub(super) w: u32,
    pub(super) h: u32,
    pub(super) nebula: u32,
    pub(super) dust: u32,
    pub(super) seed: u32,
}

impl SpaceBgKey {
    fn bake(&self) -> Result<Vec<u8>> {
        let SpaceBgKey {
            w,
            h,
            nebula,
            dust,
            seed,
        } = *self;
        let Some(mut canvas) = crate::raster::Canvas::new(w, h) else {
            return Err(FiggyError::RasterWrapFailed {
                reason: format!("raster target allocation failed for {w}x{h}"),
            });
        };
        crate::axis_render::draw_space_background(
            &mut canvas,
            seed,
            f32::from_bits(nebula),
            f32::from_bits(dust),
        );
        Ok(canvas.into_rgba())
    }
}

/// One chart to prepare: its view, the chart itself and its series.
///
/// [`Renderer::prepare`] redraws the view's text and axis raster first when
/// the view is stale: the chart changed since the view was drawn (its
/// raster stamp), or the font generation moved. The raster draws the
/// selection the chart holds ([`Chart::selected`]).
pub struct ChartDrawItem<'a> {
    pub view: &'a mut ChartView,
    pub chart: &'a Chart,
    pub series: &'a [Series<'a>],
}

/// One resolved panel to draw: its view, the panel's internal config and
/// its series. What [`ChartDrawItem`] resolves to once the view is fresh,
/// and what exports and streaming build directly. Borrows only, so a copy
/// is a few references.
#[derive(Clone, Copy)]
pub(crate) struct PanelDraw<'a> {
    pub(crate) view: &'a ChartView,
    pub(crate) chart_config: &'a crate::config::Config,
    pub(crate) series: &'a [Series<'a>],
    /// The chart the panel was split from, for its bar slots (#770).
    pub(crate) bar_slots: BarSlotScope<'a>,
}

/// Prepare-only resources for an explicitly identified renderer-owned chart.
/// Config and ordered series are borrowed from the Renderer registry.
/// [`Renderer::prepare_registered`] redraws a stale view's raster from the
/// stored chart, its display placement and its selection first.
pub struct RegisteredChartDrawItem<'a> {
    pub chart_id: ChartId,
    pub view: &'a mut ChartView,
}

/// A registered chart resolved for preparation once its view is fresh.
#[derive(Clone, Copy)]
pub(crate) struct RegisteredPanel<'a> {
    pub(crate) chart_id: ChartId,
    pub(crate) view: &'a ChartView,
}

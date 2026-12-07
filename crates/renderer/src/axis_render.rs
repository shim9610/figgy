//! Axis renderer. Takes a `Config` and places axes, ticks, labels, and
//! titles through the sink; the raster entry points paint them onto the CPU
//! raster `Canvas` with the canvas sink. No data is drawn here — only axis
//! chrome.
//!
//! Public for the chrome layer kinds ([`AxisLayerKind`]) and the snap guide
//! colour, with no compatibility promise; the raster entry points are test
//! support (`test-internals`, #497). Text rendering is delegated to the
//! renderer's text module.

use crate::raster::Canvas;

use crate::config::{AxisOptions, AxisScale, Config, LogTickPolicy};
use crate::layout::Side;
use crate::render_warning::{RenderWarning, WarningAxis};
use crate::select::SelectionBox;
use crate::sketch::DecoStroker;
use crate::text_render::{CpuTextMeasure, FontPolicy};

pub(crate) use crate::data_render::{bake_contour_label_atlas, contour_label_texts};

pub use crate::decoration_render::SNAP_GUIDE_COLOR;
use crate::decoration_render::*;
/// The selection box draws on a CPU canvas, for the renderer's own tests
/// (`test-internals`).
#[cfg(feature = "test-internals")]
#[doc(hidden)]
pub use crate::decoration_render::{draw_selection_box, draw_selection_boxes};

mod space;
pub(crate) use space::*;

mod warnings;
pub(crate) use warnings::*;

pub(crate) use crate::chrome::*;

// Public entry.

/// Which layer of the axis raster to produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum AxisLayerKind {
    /// Grid lines + minor ticks only. Should be composited *below* data so
    /// data is not obscured.
    Grid,
    /// Axis lines, tick labels, axis titles, chart title, legend. Composited
    /// *above* data.
    Decoration,
    /// Both, in one layer (legacy single-pass). New code should use the
    /// separate Grid / Decoration layers.
    All,
}

#[cfg(any(test, feature = "test-internals"))]
#[doc(hidden)]
/// Rasterize one axis layer of `config` into an RGBA8 premultiplied buffer
/// matching `config.chart_area` in size: the grid below the GPU data layer,
/// the decoration above it, or both ([`AxisLayerKind::All`]).
///
/// The returned buffer is `width * height * 4` bytes; each pixel is
/// `[R, G, B, A]` with premultiplied alpha. Returns
/// [`crate::FiggyError::InvalidChartArea`] /
/// [`crate::FiggyError::RasterWrapFailed`] instead of panicking.
///
/// `selection` boxes are drawn on top of the Decoration / All layers
/// (selection never sits under the data). They come from
/// `SelectionGeometry::selection_box(cfg, …)` in absolute chart-surface
/// coordinates; this function shifts them into the chart_area-relative
/// raster frame.
///
/// `scale` is the display or export scale `config`'s pixel values carry
/// (#205), 1 for a plain logical-pixel config: what the renderer rasters for
/// a placed or exported document, where a broken axis' piece frames snap to
/// whole logical pixels and then scale, so a 2x raster is the 1x raster
/// doubled.
pub fn try_raster_chart_layer_to_rgba_with_selection_at(
    config: &Config,
    layer: AxisLayerKind,
    selection: &[SelectionBox],
    scale: f32,
) -> crate::Result<Vec<u8>> {
    let raster_cfg = raster_frame_config(config)?;
    let w = raster_cfg.chart_area.0.width;
    let h = raster_cfg.chart_area.0.height;

    let Some(mut canvas) = Canvas::new(w, h) else {
        return Err(crate::FiggyError::RasterWrapFailed {
            reason: format!("raster target allocation failed for {w}x{h}"),
        });
    };
    match layer {
        AxisLayerKind::Grid => {
            draw_layers(Some(&mut canvas), None, &raster_cfg, scale)?;
        }
        AxisLayerKind::Decoration => {
            draw_layers(None, Some(&mut canvas), &raster_cfg, scale)?;
        }
        AxisLayerKind::All => {
            draw_layers(Some(&mut canvas), None, &raster_cfg, scale)?;
            draw_layers(None, Some(&mut canvas), &raster_cfg, scale)?;
        }
    }
    if matches!(layer, AxisLayerKind::Decoration | AxisLayerKind::All) {
        finish_decoration_layer(&mut canvas, config, &raster_cfg, selection);
    }

    Ok(canvas.into_rgba())
}

/// The grid and decoration rasters of one panel from one placement pass:
/// what [`try_raster_chart_layer_to_rgba_with_selection_at`] produces for
/// `Grid` and `Decoration`, laid out once. With `grid` false the slot below
/// the data is not rastered (its buffer comes back empty): a panel whose
/// grid texture the caller fills otherwise, such as the cached Milkyway
/// backdrop, skips that work. The panel's tick warnings ([`tick_warnings`])
/// come with them, read from the timestamp plans of the same pass (#444).
pub(crate) fn raster_panel_layers(
    config: &Config,
    selection: &[SelectionBox],
    grid: bool,
    scale: f32,
) -> crate::Result<(Vec<u8>, Vec<u8>, Vec<RenderWarning>)> {
    let raster_cfg = raster_frame_config(config)?;
    let w = raster_cfg.chart_area.0.width;
    let h = raster_cfg.chart_area.0.height;
    let allocation_failed = || crate::FiggyError::RasterWrapFailed {
        reason: format!("raster target allocation failed for {w}x{h}"),
    };
    let mut below = if grid {
        Some(Canvas::new(w, h).ok_or_else(allocation_failed)?)
    } else {
        None
    };
    let mut above = Canvas::new(w, h).ok_or_else(allocation_failed)?;
    let planned = draw_layers(below.as_mut(), Some(&mut above), &raster_cfg, scale)?;
    finish_decoration_layer(&mut above, config, &raster_cfg, selection);
    Ok((
        below.map(Canvas::into_rgba).unwrap_or_default(),
        above.into_rgba(),
        raster_tick_warnings(&raster_cfg, planned),
    ))
}

/// One layer of a dirty-region raster ([`raster_panel_layers_dirty`]): the
/// full-size raster, correct inside `region`, and the region to upload.
pub(crate) struct DirtyLayer {
    pub(crate) rgba: Vec<u8>,
    pub(crate) region: crate::decoration_render::DirtyRegion,
}

/// The grid and decoration rasters of one panel redrawn where `config`'s
/// chrome differs from `held`'s, the config the panel's textures were
/// rastered from with the same `selection` and `scale` (#569). `None` when
/// the dirty-region raster does not apply and the caller rasters in full:
/// a style other than Precise (the sketch stroke and the Milkyway glow and
/// backdrop are excluded), another chart-area size, or prints that could
/// not be kept. A layer with nothing to redraw comes back `None`; the
/// texture keeps what it holds. The tick warnings come from the new emit,
/// as [`raster_panel_layers`] reads them.
///
/// Inside its region a layer's bytes are those [`raster_panel_layers`]
/// writes: every call whose pixels can reach a dirty texel is drawn, in
/// emit order, on a full-size canvas in the raster's own coordinates.
/// Outside it, the old and the new emit hold the same calls, so the texture
/// already holds those bytes.
pub(crate) fn raster_panel_layers_dirty(
    held: &Config,
    config: &Config,
    selection: &[SelectionBox],
    scale: f32,
) -> crate::Result<Option<DirtyRaster>> {
    use crate::config::DrawStyle;
    use crate::decoration_render::{FilterSink, PrintSink, dirty_regions};
    if !matches!(config.draw_style, DrawStyle::Precise)
        || !matches!(held.draw_style, DrawStyle::Precise)
        || held.chart_area.0.width != config.chart_area.0.width
        || held.chart_area.0.height != config.chart_area.0.height
    {
        return Ok(None);
    }
    let held_cfg = raster_frame_config(held)?;
    let raster_cfg = raster_frame_config(config)?;
    let (w, h) = (
        raster_cfg.chart_area.0.width,
        raster_cfg.chart_area.0.height,
    );
    let fp = FontPolicy::for_style(&raster_cfg.draw_style);
    let measure = CpuTextMeasure::with_policy(fp);
    // The prints of both emits: one entry per chrome draw call (grid lines,
    // ticks, labels), a size set by the chrome, not the data.
    let mut old = Vec::new();
    let mut new = Vec::new();
    let print = |cfg: &Config, prints: &mut Vec<_>| {
        let mut sink = PrintSink::new(prints);
        let planned = emit_chart_chrome(cfg, &measure, &mut sink, scale);
        (!sink.failed).then_some(planned)
    };
    let Some(_) = print(&held_cfg, &mut old) else {
        return Ok(None);
    };
    let Some(planned) = print(&raster_cfg, &mut new) else {
        return Ok(None);
    };
    let [below_region, above_region] = dirty_regions(&mut old, &mut new, (w, h));
    let warnings = raster_tick_warnings(&raster_cfg, planned);
    if below_region.is_empty() && above_region.is_empty() {
        return Ok(Some(DirtyRaster {
            below: None,
            above: None,
            warnings,
        }));
    }
    let allocation_failed = || crate::FiggyError::RasterWrapFailed {
        reason: format!("raster target allocation failed for {w}x{h}"),
    };
    let mut below = if below_region.is_empty() {
        None
    } else {
        Some(Canvas::new(w, h).ok_or_else(allocation_failed)?)
    };
    let mut above = if above_region.is_empty() {
        None
    } else {
        Some(Canvas::new(w, h).ok_or_else(allocation_failed)?)
    };
    let stroker = DecoStroker::from_style(&raster_cfg.draw_style);
    let mut canvas_sink =
        CanvasSink::new(below.as_mut(), above.as_mut(), stroker, fp).carrying(scale);
    let mut filter = FilterSink {
        inner: &mut canvas_sink,
        regions: [below_region, above_region],
    };
    emit_chart_chrome(&raster_cfg, &measure, &mut filter, scale);
    canvas_sink.finish()?;
    if let Some(canvas) = above.as_mut() {
        finish_decoration_layer(canvas, config, &raster_cfg, selection);
    }
    let layer = |canvas: Option<Canvas>, region| {
        canvas.map(|canvas| DirtyLayer {
            rgba: canvas.into_rgba(),
            region,
        })
    };
    Ok(Some(DirtyRaster {
        below: layer(below, below_region),
        above: layer(above, above_region),
        warnings,
    }))
}

/// The layers [`raster_panel_layers_dirty`] redrew, below and above the
/// data, and the panel's tick warnings.
pub(crate) struct DirtyRaster {
    pub(crate) below: Option<DirtyLayer>,
    pub(crate) above: Option<DirtyLayer>,
    pub(crate) warnings: Vec<RenderWarning>,
}

/// The style post-processing and the selection overlay of a decoration
/// raster: the Milkyway glow runs before the selection so interaction chrome
/// stays crisp, and the selection boxes move from absolute chart-surface
/// coordinates into the raster frame.
fn finish_decoration_layer(
    canvas: &mut Canvas,
    config: &Config,
    raster_cfg: &Config,
    selection: &[SelectionBox],
) {
    if let crate::config::DrawStyle::Milkyway(c) = &raster_cfg.draw_style {
        apply_decoration_glow(canvas, c.glow);
    }
    let ox = config.chart_area.0.x as f32;
    let oy = config.chart_area.0.y as f32;
    for b in selection {
        draw_selection_box(canvas, b, [ox, oy], 1.0);
    }
}

/// `config` in the CPU raster's frame: the raster buffer covers exactly the
/// chart area, so the chart area moves to the origin. [`tick_warnings`] derives
/// from the same frame as the raster, so the two cannot disagree about the
/// data area.
fn raster_frame_config(config: &Config) -> crate::Result<Config> {
    use crate::layout::{ChartArea, Rect};

    let w = config.chart_area.0.width;
    let h = config.chart_area.0.height;
    if w == 0 || h == 0 {
        return Err(crate::FiggyError::InvalidChartArea {
            width: w,
            height: h,
        });
    }

    let mut raster_cfg = config.clone();
    raster_cfg.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: w,
        height: h,
    });
    Ok(raster_cfg)
}

/// Paint the chart's chrome into the canvases of its two slots, either of
/// which may be absent: the one placement pass of every decoration, through
/// [`emit_chart_chrome`]. The constellation style's deep-space backdrop is
/// painted first into the slot below the data, in place of the grid.
/// `scale` is the scale `config`'s pixels carry ([`emit_chart_chrome`]).
/// Returns whether each axis has a timestamp plan, as the pass planned it
/// ([`emit_chart_chrome`]).
fn draw_layers(
    below: Option<&mut Canvas>,
    above: Option<&mut Canvas>,
    config: &Config,
    scale: f32,
) -> crate::Result<[bool; 4]> {
    let mut below = below;
    if let crate::config::DrawStyle::Milkyway(c) = &config.draw_style
        && let Some(canvas) = below.as_deref_mut()
    {
        draw_space_background(canvas, c.seed, c.nebula, c.dust);
    }
    let backdrop = matches!(config.draw_style, crate::config::DrawStyle::Milkyway(_));
    let stroker = DecoStroker::from_style(&config.draw_style);
    let fp = FontPolicy::for_style(&config.draw_style);
    let mut sink =
        CanvasSink::new(if backdrop { None } else { below }, above, stroker, fp).carrying(scale);
    let planned = emit_chart_chrome(config, &CpuTextMeasure::with_policy(fp), &mut sink, scale);
    sink.finish()?;
    Ok(planned)
}

#[cfg(any(test, feature = "test-internals"))]
#[doc(hidden)]
/// Grid layer — only the parts that should sit below the data layer.
///
/// The constellation style repurposes this slot as its deep-space backdrop
/// (the compositing order already puts it under the data): grid lines are
/// not drawn in that mode — the style declares its own background instead.
pub fn draw_grid_layer(canvas: &mut Canvas, config: &Config) -> crate::Result<()> {
    draw_layers(Some(canvas), None, config, 1.0).map(|_| ())
}

#[cfg(any(test, feature = "test-internals"))]
#[doc(hidden)]
/// Decoration layer — axis lines, tick labels, axis titles, chart title,
/// legend. Drawn above the data so data never overlaps axis chrome.
pub fn draw_decoration_layer(canvas: &mut Canvas, config: &Config) -> crate::Result<()> {
    draw_layers(None, Some(canvas), config, 1.0).map(|_| ())
}

#[cfg(test)]
mod tests;

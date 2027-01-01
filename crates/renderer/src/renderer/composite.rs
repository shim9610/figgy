//! The compositor: the z-order of a frame's chart panels.
//!
//! A renderer owns its elements' placement, raster and sinks; a slot is a z
//! position in the composite, declared by each element where it is emitted
//! ([`crate::sink::Slot`]); this file alone knows the order the slots are
//! drawn in. No renderer knows it.
//!
//! One panel, in slot order:
//!
//! ```text
//! Slot::Below   the grid texture (space background, grid, polar rings and spokes)
//!               → the annotation underlay (spans), as GPU marks (#603)
//! Data          every fill → every body → every picked highlight
//!               → every value label, in SSOT series order
//!               (`data_render::composite`), scissored to the data area
//! Slot::Above   the decoration texture (axis lines and ticks, tick labels,
//!               titles, legend, colourbar, selection boxes)
//! ```
//!
//! A frame of several panels (the base, overlay and subplot panels of a
//! layered document) draws the panels in [`FRAME_SLOTS`] order: the `Below`
//! slot and the data of every panel first, in panel order, then the `Above`
//! slot of every panel, in panel order. So on every layer the decoration is
//! above the data, as on a single-layer chart: an overlay's data never covers
//! the base panel's axes and labels. The selection boxes are inside the
//! decoration texture of the topmost panel. Insets follow, each drawn as one
//! unit in their tree order. The document's annotation overlay is drawn last
//! ([`draw_annotation_overlay`], #414): one layer of GPU marks the size of
//! the document (#603), over every panel, subplots and insets included, so its items
//! and the inset markers stay above every layer. Its underlay keeps its
//! place under the base panel's data, clipped to the base panel.
//!
//! The textures stay per layer so SSOT invalidation keeps refreshing one
//! layer at a time: the raster of the two chrome slots is one placement pass
//! (`axis_render::raster_panel_layers`), the annotation marks another, and
//! the data slot is issued from the series layers or blitted from the
//! resident composite that caches exactly its fills and bodies.

use crate::data_render::{AxisLayer, PaintTarget, SeriesLayers};
use crate::layout::Rect;
use crate::sink::Slot;

/// The most rects a panel's data is drawn in: a piece per cut plus one on
/// each axis (#200).
pub(crate) const MAX_DATA_PIECES: usize =
    (crate::config::MAX_AXIS_BREAKS + 1) * (crate::config::MAX_AXIS_BREAKS + 1);

/// An empty rect, filling the unused pieces.
const NO_RECT: Rect = Rect {
    x: 0,
    y: 0,
    width: 0,
    height: 0,
};

/// The rects a panel's data slot is drawn in (#200): its data area, or on a
/// broken axis one rect per piece, so nothing is drawn in a gap. Each draw
/// of the data slot is scissored to each rect in turn; a mark crossing a gap
/// is drawn once per piece it reaches and shows only inside them.
///
/// On a `Panels` axis each piece also carries its shift: how far its linear
/// map is moved from the first piece's, the map the panel's transform holds
/// (`data_render::panels_scale`), as a fraction of the data area (right on
/// x, up on y). Every shift is zero on a `Continuous` axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DataPieces {
    rects: [Rect; MAX_DATA_PIECES],
    shifts: [[f64; 2]; MAX_DATA_PIECES],
    /// Each piece's exact band before rounding, as fractions of the data
    /// area in the shader's `t` (`[x0, x1, y0, y1]`, left to right and
    /// bottom to top): where its markers' centres lie (#895).
    bands: [[f64; 4]; MAX_DATA_PIECES],
    count: usize,
    /// Whether the panel draws its markers whole past each piece's edge
    /// (`Config::clip_markers`, #895).
    whole_markers: bool,
}

/// One piece of an axis: its pixel band, its `Panels` shift and its exact
/// band as fractions of the axis' length.
type AxisBand = ((u32, u32), f64, (f64, f64));

/// One axis' pieces in the drawn direction (left to right, bottom to top,
/// which is the shader's `t`: an inverted axis is mirrored), each as its
/// pixel band of the area's `len` pixels, its `Panels` shift and its
/// exact band.
fn axis_bands(
    axis: &crate::config::AxisOptions,
    len: u32,
) -> ([AxisBand; crate::config::MAX_AXIS_BREAKS + 1], usize) {
    let map = crate::layout::BreakMap::of(axis, len as f32);
    let panels = crate::data_render::panels_scale(axis, len as f32);
    let mut out = [((0u32, len), 0.0, (0.0, 1.0)); crate::config::MAX_AXIS_BREAKS + 1];
    let mut count = 0;
    let px = |t: f64| (t.clamp(0.0, 1.0) * f64::from(len)).round() as u32;
    for (drawn, raw) in map.pieces().zip(map.raw_pieces()) {
        let ((a, b), raw_start) = if axis.inverted {
            ((1.0 - drawn.1, 1.0 - drawn.0), 1.0 - raw.1)
        } else {
            (drawn, raw.0)
        };
        let shift = panels.map_or(0.0, |scale| a - raw_start * scale);
        if px(b) > px(a) {
            out[count] = ((px(a), px(b)), shift, (a, b));
            count += 1;
        }
    }
    // The drawn order of a mirrored axis runs the other way.
    out[..count].sort_by_key(|((a, _), _, _)| *a);
    (out, count)
}

impl DataPieces {
    /// The whole data area, one piece.
    pub(crate) fn whole(area: Rect) -> Self {
        let mut rects = [NO_RECT; MAX_DATA_PIECES];
        rects[0] = area;
        Self {
            rects,
            shifts: [[0.0; 2]; MAX_DATA_PIECES],
            bands: [[0.0, 1.0, 0.0, 1.0]; MAX_DATA_PIECES],
            count: 1,
            whole_markers: false,
        }
    }

    /// The pieces of `area` that `config`'s broken axes leave
    /// ([`crate::layout::BreakMap`]): the bands of `bottom_x` across and of
    /// `left_y` up, rounded to whole pixels.
    pub(crate) fn of(config: &crate::config::Config, area: Rect) -> Self {
        let (xs, nx) = axis_bands(&config.bottom_x, area.width);
        let (ys, ny) = axis_bands(&config.left_y, area.height);
        let whole_markers = !config.clips_markers();
        if nx <= 1 && ny <= 1 {
            return Self {
                whole_markers,
                ..Self::whole(area)
            };
        }
        let mut pieces = Self {
            rects: [NO_RECT; MAX_DATA_PIECES],
            shifts: [[0.0; 2]; MAX_DATA_PIECES],
            bands: [[0.0; 4]; MAX_DATA_PIECES],
            count: 0,
            whole_markers,
        };
        for &((x0, x1), sx, (fx0, fx1)) in &xs[..nx] {
            // A y band is measured up from the bottom of the area.
            for &((y0, y1), sy, (fy0, fy1)) in &ys[..ny] {
                pieces.rects[pieces.count] = Rect {
                    x: area.x + x0,
                    y: area.y + (area.height - y1),
                    width: x1 - x0,
                    height: y1 - y0,
                };
                pieces.shifts[pieces.count] = [sx, sy];
                pieces.bands[pieces.count] = [fx0, fx1, fy0, fy1];
                pieces.count += 1;
            }
        }
        pieces
    }

    /// Each piece's exact band, as fractions of the data area in the
    /// shader's `t` (`[x0, x1, y0, y1]`).
    pub(crate) fn bands(&self) -> &[[f64; 4]] {
        &self.bands[..self.count]
    }

    /// Whether the panel draws its markers whole past each piece's edge
    /// (#895): every piece then draws its markers at a transform of its own
    /// whose marker window is its band, under the panel's scissor.
    pub(crate) fn whole_markers(&self) -> bool {
        self.whole_markers
    }

    pub(crate) fn rects(&self) -> &[Rect] {
        &self.rects[..self.count]
    }

    /// Each piece's `Panels` shift, as a fraction of the data area.
    pub(crate) fn shifts(&self) -> &[[f64; 2]] {
        &self.shifts[..self.count]
    }

    /// Whether some piece is drawn at a shifted map (`Panels`).
    pub(crate) fn shifted(&self) -> bool {
        self.shifts().iter().any(|s| s[0] != 0.0 || s[1] != 0.0)
    }

    /// The same pieces relative to `(x, y)`; `None` when a piece starts
    /// before it.
    pub(crate) fn relative_to(&self, x: u32, y: u32) -> Option<Self> {
        let mut out = *self;
        for rect in &mut out.rects[..out.count] {
            rect.x = rect.x.checked_sub(x)?;
            rect.y = rect.y.checked_sub(y)?;
        }
        Some(out)
    }
}

/// The series layers each data piece is drawn with (#200): the panel's own
/// list for every piece, or on a `Panels` axis a list per shifted piece,
/// bound to that piece's transform.
#[derive(Clone, Copy)]
pub(crate) struct PieceSeries<'s, 'a> {
    lists: [&'s [SeriesLayers<'a>]; MAX_DATA_PIECES],
}

impl<'s, 'a> PieceSeries<'s, 'a> {
    /// The same list for every piece.
    pub(crate) fn shared(list: &'s [SeriesLayers<'a>]) -> Self {
        Self {
            lists: [list; MAX_DATA_PIECES],
        }
    }

    /// `own[k]` for a piece drawn at its own transform, `base` for the rest.
    pub(crate) fn of(
        base: &'s [SeriesLayers<'a>],
        own: &'s [Option<Vec<SeriesLayers<'a>>>; MAX_DATA_PIECES],
    ) -> Self {
        let mut lists = [base; MAX_DATA_PIECES];
        for (list, own) in lists.iter_mut().zip(own) {
            if let Some(own) = own {
                *list = own;
            }
        }
        Self { lists }
    }

    /// The list piece `k` is drawn with.
    pub(crate) fn piece(&self, k: usize) -> &'s [SeriesLayers<'a>] {
        self.lists.get(k).copied().unwrap_or(&[])
    }

    /// Series `index` alone, in every piece: the ink mask draws one series
    /// at a time (#381). Every piece's list has the same series.
    pub(crate) fn series(&self, index: usize) -> Self {
        Self {
            lists: self
                .lists
                .map(|list| list.get(index..=index).unwrap_or(&[])),
        }
    }
}

/// The order a frame draws its panels' slots in: every panel's
/// [`Slot::Below`] with its data, then every panel's [`Slot::Above`].
pub(crate) const FRAME_SLOTS: [Slot; 2] = [Slot::Below, Slot::Above];

/// The steps of one panel's data slot a draw issues, in their order: the
/// GPU fills, bodies and picked highlights (`gpu`), the CPU rasters of the
/// DataLess series (`cpu`), then the GPU value labels (`labels`). A frame
/// and the PNG export draw every step; the vector export draws the GPU
/// steps around each panel's CPU step into separate images and writes the
/// DataLess series between them as vector parts (#234).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DataSteps {
    pub(crate) gpu: bool,
    pub(crate) cpu: bool,
    pub(crate) labels: bool,
}

impl DataSteps {
    /// Every step: the data slot as a frame draws it.
    pub(crate) const ALL: Self = Self {
        gpu: true,
        cpu: true,
        labels: true,
    };
}

/// One slot of the annotation layer (#603): its marks and the target's
/// marks pipeline. Drawn at the layer's viewport, like a texture blit.
#[derive(Clone, Copy)]
pub(crate) struct MarkLayerDraw<'a> {
    pub pipeline: &'a wgpu::RenderPipeline,
    pub marks: &'a crate::annotation_marks::MarkDraw,
}

impl MarkLayerDraw<'_> {
    pub(crate) fn record(&self, pass: &mut wgpu::RenderPass<'_>) {
        self.marks.record(pass, self.pipeline);
    }
}

/// A full-screen textured layer of one slot: the pipeline that blits a
/// panel-sized texture and the texture's bind group.
pub(crate) struct PanelChrome<'a> {
    /// The grid texture: what the chart emits into [`crate::sink::Slot::Below`];
    /// `None` draws the slot's data without it (the vector export's data
    /// image).
    pub below: Option<AxisLayer<'a>>,
    /// The annotation spans, when the layer draws any.
    pub annotation_underlay: Option<MarkLayerDraw<'a>>,
    /// Where the annotation textures are drawn, in target pixels: the
    /// document's area (#414), which the underlay is blitted over, clipped
    /// to the panel. The panel rect for a panel without subplots.
    pub annotation_rect: Rect,
    /// The decoration texture: what the chart emits into
    /// [`crate::sink::Slot::Above`]; `None` when the chrome is not drawn.
    pub above: Option<AxisLayer<'a>>,
    /// The annotation lines, arrows and text, when the layer draws any.
    pub annotation_overlay: Option<MarkLayerDraw<'a>>,
}

/// Draw one chart panel's `slot`: [`Slot::Below`] draws the grid, the
/// annotation underlay and the data slot, [`Slot::Above`] the decoration and
/// the annotation overlay. Both in turn draw the whole panel; a frame of
/// several panels draws each slot for every panel ([`FRAME_SLOTS`]). The
/// function configures viewport and scissor itself, so callers only supply
/// rects.
///
/// `target` is the pixel size of the current color attachment, with the
/// host's clip and offset if it has them (#581). The viewport is the whole
/// `panel_rect` moved by the offset, which may reach past the target on any
/// side; the scissors (the panel and the data area) are clamped to the
/// target and the clip, so a panel that partially exits either is clipped,
/// not squeezed (#573). The data
/// slot's fills and bodies come from `cached_bodies` when given: a
/// panel-sized texture of exactly what `issue_series_bodies_in` draws. The
/// picked highlights always come from `series_list`, so a selection never
/// needs the bodies drawn again. `series_list` and `cached_bodies` are read
/// by the `Below` slot only, and `steps` picks which steps of the data slot
/// it issues.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_chart_panel(
    pass: &mut wgpu::RenderPass<'_>,
    target: PaintTarget,
    panel_rect: Rect,
    data: &DataPieces,
    chrome: &PanelChrome<'_>,
    series: PieceSeries<'_, '_>,
    cached_bodies: Option<AxisLayer<'_>>,
    slot: Slot,
    steps: DataSteps,
    cursor: &mut crate::data_render::DrawCursor<'_>,
) {
    let Some(panel_clamped) = target.clamp(panel_rect) else {
        return;
    };

    // The viewport is the whole panel, which may reach past the target: the
    // panel-sized layers and the data transforms keep their pixel grid, and
    // the scissors below clip them to the target (#573).
    target.set_viewport(pass, panel_rect);
    let panel_scissor = |pass: &mut wgpu::RenderPass<'_>| {
        pass.set_scissor_rect(
            panel_clamped.x,
            panel_clamped.y,
            panel_clamped.width,
            panel_clamped.height,
        );
    };
    let data_scissor = |pass: &mut wgpu::RenderPass<'_>, piece: Rect| {
        pass.set_scissor_rect(piece.x, piece.y, piece.width, piece.height);
    };
    // Each piece with the series layers it is drawn with.
    let pieces = || {
        data.rects()
            .iter()
            .enumerate()
            .filter_map(|(k, &piece)| target.clamp(piece).map(|rect| (rect, series.piece(k))))
    };
    // Markers drawn whole past the plot edge (#895): each piece's markers
    // under the panel's scissor, within the target, their transform's
    // marker window hiding the ones centred outside the piece.
    let markers = |piece: Rect| {
        data.whole_markers()
            .then_some(crate::data_render::MarkerScissor {
                piece: [piece.x, piece.y, piece.width, piece.height],
                markers: [
                    panel_clamped.x,
                    panel_clamped.y,
                    panel_clamped.width,
                    panel_clamped.height,
                ],
            })
    };
    // Every draw but a line stroke goes into the pass where its place in
    // the draw sequence falls (`cursor`, #978): all of them on one pass.
    let blit = |pass: &mut wgpu::RenderPass<'_>,
                layer: &AxisLayer<'_>,
                cursor: &crate::data_render::DrawCursor<'_>| {
        if cursor.here() {
            pass.set_pipeline(layer.pipeline);
            pass.set_bind_group(0, layer.bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
    };

    match slot {
        Slot::Below => {
            // Slot::Below: the grid, then the annotation spans over it.
            panel_scissor(pass);
            if let Some(layer) = &chrome.below {
                blit(pass, layer, cursor);
            }
            if let Some(layer) = &chrome.annotation_underlay {
                // The underlay covers the document (#414): placed over it,
                // clipped to this panel as before.
                target.set_viewport(pass, chrome.annotation_rect);
                if cursor.here() {
                    layer.record(pass);
                }
                target.set_viewport(pass, panel_rect);
            }

            // The data slot, scissored to the data area (to each of its
            // pieces on a broken axis): every fill, then every body, then
            // every picked highlight, each in SSOT series order.
            if steps.gpu {
                match cached_bodies {
                    Some(layer) => {
                        // The composite was clipped to the data area when it
                        // was drawn; clipping its blit again would apply the
                        // data scissor twice at the edge samples, which a
                        // direct draw applies once.
                        panel_scissor(pass);
                        blit(pass, &layer, cursor);
                    }
                    None => {
                        for (piece, series_list) in pieces() {
                            data_scissor(pass, piece);
                            crate::data_render::issue_series_bodies_in(
                                pass,
                                series_list,
                                markers(piece),
                                cursor,
                            );
                        }
                    }
                }
            }
            for (piece, series_list) in pieces() {
                data_scissor(pass, piece);
                if steps.gpu && cursor.here() {
                    for s in series_list {
                        crate::data_render::issue_series_picked_with(pass, s, markers(piece));
                    }
                }
                // The CPU rasters of energy-level series (#203), over the
                // panel's GPU data and under its value labels.
                if steps.cpu {
                    for s in series_list {
                        if let Some(layer) = &s.energy_levels {
                            blit(pass, layer, cursor);
                        }
                    }
                }
                // The value labels over all of the panel's data and its
                // picked highlights, never in the cached bodies: a label
                // drag or a selected label redraws only them.
                if steps.labels && cursor.here() {
                    for s in series_list {
                        crate::data_render::issue_series_value_labels(pass, s);
                    }
                }
            }
        }
        Slot::Above => {
            // Slot::Above: the decoration, then the annotation overlay on top
            // of everything.
            panel_scissor(pass);
            if let Some(layer) = &chrome.above {
                blit(pass, layer, cursor);
            }
            if let Some(layer) = &chrome.annotation_overlay {
                target.set_viewport(pass, chrome.annotation_rect);
                if cursor.here() {
                    layer.record(pass);
                }
                target.set_viewport(pass, panel_rect);
            }
        }
    }
}

/// Draw the document's annotation overlay (#414): its lines, arrows, text,
/// selection box and inset markers, over every panel of the document,
/// subplots and insets included. `rect` is where its texture lies in target
/// pixels (`PanelChrome::annotation_rect`); the draw is clipped to the
/// target and its clip.
pub(crate) fn draw_annotation_overlay(
    pass: &mut wgpu::RenderPass<'_>,
    target: PaintTarget,
    rect: Rect,
    layer: &MarkLayerDraw<'_>,
) {
    let Some(clip) = target.clamp(rect) else {
        return;
    };
    target.set_viewport(pass, rect);
    pass.set_scissor_rect(clip.x, clip.y, clip.width, clip.height);
    layer.record(pass);
}

/// The panel draw in slot order without a cached data slot: the panel draw of a
/// host that issues every series itself.
#[allow(clippy::too_many_arguments)]
#[cfg(any(test, feature = "test-internals"))]
pub fn draw_chart_panel_columnar(
    pass: &mut wgpu::RenderPass<'_>,
    target_size: (u32, u32),
    panel_rect: Rect,
    data_area: Rect,
    grid: AxisLayer<'_>,
    series_list: &[SeriesLayers<'_>],
    decoration: AxisLayer<'_>,
) {
    let target = PaintTarget::new(target_size);
    // A host-issued panel draws no annotation layer: the layer is the
    // document's (#414), drawn by the renderer's own paint.
    let chrome = PanelChrome {
        below: Some(grid),
        annotation_underlay: None,
        annotation_rect: panel_rect,
        above: Some(decoration),
        annotation_overlay: None,
    };
    for slot in FRAME_SLOTS {
        draw_chart_panel(
            pass,
            target,
            panel_rect,
            // A host-issued panel draws its whole data area.
            &DataPieces::whole(data_area),
            &chrome,
            PieceSeries::shared(series_list),
            None,
            slot,
            DataSteps::ALL,
            &mut crate::data_render::DrawCursor::all(),
        );
    }
}

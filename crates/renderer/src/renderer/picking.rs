//! GPU picking on registered charts: the pick request, the per-series
//! pick descriptors, the pick plan, the picker state machine and the
//! pick_chart entry points.

use super::*;

mod data_pick;
mod data_pick_series;
mod descriptors;
mod energy_levels;
mod entry;
mod nearest;
mod picker;
mod plan;
#[cfg(feature = "region_select")]
mod region;

pub(super) use descriptors::*;
pub(super) use energy_levels::*;
pub(super) use picker::*;
pub(super) use plan::*;

/// Host-space input for one renderer-owned exact GPU pick.
///
/// The renderer derives the transform and data-area clip from its authoritative
/// chart config. Hosts provide only the physical canvas position and the panel
/// placement used for the current display.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct GpuPickRequest {
    pub canvas_position_px: [f32; 2],
    /// Where the whole document ([`Config::document_area`]) is displayed, as
    /// [`fit_display_panel`] places it. Without subplots this is the
    /// displayed chart panel.
    pub display_panel_px: Rect,
    pub display_scale: f32,
    /// How far from the cursor, in canvas pixels, drawn ink still makes a
    /// registered chart's pick ([`ChartMut::pick`]) hit: the host's
    /// pick reach around what is drawn (#381). The datum answered is the
    /// nearest one, whatever its distance. A streamed display's pick and
    /// the typed data picks keep reading it as the reach around the
    /// picked primitive.
    pub max_distance_px: f32,
}

impl GpuPickRequest {
    /// A pick at `canvas_position_px` of the document displayed at
    /// `display_panel_px` and `display_scale`, reaching `max_distance_px`
    /// around drawn ink (the fields' docs say what each one means).
    pub const fn new(
        canvas_position_px: [f32; 2],
        display_panel_px: Rect,
        display_scale: f32,
        max_distance_px: f32,
    ) -> Self {
        Self {
            canvas_position_px,
            display_panel_px,
            display_scale,
            max_distance_px,
        }
    }

    /// This request at another canvas position.
    pub const fn with_canvas_position_px(self, canvas_position_px: [f32; 2]) -> Self {
        Self {
            canvas_position_px,
            ..self
        }
    }

    /// This request with another pick reach.
    pub const fn with_max_distance_px(self, max_distance_px: f32) -> Self {
        Self {
            max_distance_px,
            ..self
        }
    }
}

/// The piece of a broken data area whose markers a cursor at `[x, y]`
/// picks when the panel draws markers whole past the plot edge (#895): the
/// piece it is in, else the nearest one (the gaps and the axis bands show
/// only the markers that reach there from a piece).
fn whole_marker_piece(pieces: &super::composite::DataPieces, [x, y]: [f32; 2]) -> usize {
    let distance = |r: &Rect| {
        let dx = (r.x as f32 - x).max(x - (r.x + r.width) as f32).max(0.0);
        let dy = (r.y as f32 - y).max(y - (r.y + r.height) as f32).max(0.0);
        dx * dx + dy * dy
    };
    pieces
        .rects()
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| distance(a).total_cmp(&distance(b)))
        .map_or(0, |(k, _)| k)
}

/// The marker window (#895) the point pick of `panel` reads for `request`
/// (before [`pick_request_outside_gaps`] moves it): on a broken axis the
/// band of the piece the cursor picks in, moved back by that piece's
/// shift as the cursor is; else `transform`'s own.
fn pick_marker_window(
    panel: &Config,
    request: &GpuPickRequest,
    transform: &crate::data_render::ScatterTransform,
) -> [f32; 4] {
    let Ok(area) = panel.data_area() else {
        return transform.marker_window;
    };
    let pieces = super::composite::DataPieces::of(panel, area.0);
    if !pieces.whole_markers() || pieces.rects().len() <= 1 {
        return transform.marker_window;
    }
    let k = whole_marker_piece(&pieces, request.canvas_position_px);
    let [sx, sy] = pieces.shifts()[k];
    let [x0, x1, y0, y1] = pieces.bands()[k];
    transform.marker_window_of([x0 - sx, x1 - sx, y0 - sy, y1 - sy])
}

/// [`pick_request_outside_gaps`] for the point pick: when `panel` draws
/// markers whole past the plot edge on a broken axis (#895), they reach
/// into the gaps and past the data area, so a cursor there picks as in the
/// nearest piece, whose markers are the only ones drawn there; the ink
/// read keeps any other mark from answering there.
fn pick_request_for_markers(panel: &Config, request: GpuPickRequest) -> GpuPickRequest {
    if let Ok(area) = panel.data_area() {
        let pieces = super::composite::DataPieces::of(panel, area.0);
        if pieces.whole_markers() && pieces.rects().len() > 1 {
            let [x, y] = request.canvas_position_px;
            let shift = pieces.shifts()[whole_marker_piece(&pieces, [x, y])];
            return GpuPickRequest {
                canvas_position_px: [
                    x - (shift[0] * f64::from(area.0.width)) as f32,
                    y + (shift[1] * f64::from(area.0.height)) as f32,
                ],
                ..request
            };
        }
    }
    pick_request_outside_gaps(panel, request).0
}

/// `request` as the pick of `panel` (the active layer's panel as displayed)
/// answers it: unchanged, except that a cursor inside a gap of a broken
/// axis (#200), inside the data area but in none of its pieces, where
/// nothing is drawn, picks as a cursor far off the chart with no reach, so
/// it hits nothing, and a cursor in a shifted piece of a `Panels` axis is
/// moved back by the piece's shift. Both the point pick and the typed data
/// pick go through it. The second value is how far the cursor moved: the
/// data-area clip the picker checks the cursor against moves with it, so
/// a moved cursor is inside the moved clip exactly when it was inside the
/// data area.
fn pick_request_outside_gaps(
    panel: &Config,
    request: GpuPickRequest,
) -> (GpuPickRequest, [f32; 2]) {
    let Ok(area) = panel.data_area() else {
        return (request, [0.0; 2]);
    };
    let pieces = super::composite::DataPieces::of(panel, area.0);
    if pieces.rects().len() <= 1 {
        return (request, [0.0; 2]);
    }
    let [x, y] = request.canvas_position_px;
    let inside = |r: &Rect| {
        x >= r.x as f32
            && x < (r.x + r.width) as f32
            && y >= r.y as f32
            && y < (r.y + r.height) as f32
    };
    if !inside(&area.0) {
        return (request, [0.0; 2]);
    }
    // A piece of a `Panels` axis is drawn at the panel's transform shifted
    // by its shift (`DataPieces`), so the cursor is picked shifted back.
    if let Some((_, shift)) = pieces
        .rects()
        .iter()
        .zip(pieces.shifts())
        .find(|(rect, _)| inside(rect))
    {
        let offset = [
            -(shift[0] * f64::from(area.0.width)) as f32,
            (shift[1] * f64::from(area.0.height)) as f32,
        ];
        let request = GpuPickRequest {
            canvas_position_px: [x + offset[0], y + offset[1]],
            ..request
        };
        return (request, offset);
    }
    let request = GpuPickRequest {
        canvas_position_px: [-1.0e6, -1.0e6],
        max_distance_px: 0.0,
        ..request
    };
    (request, [0.0; 2])
}

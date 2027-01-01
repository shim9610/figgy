//! What a widget reports back to the host each frame.

use renderer::PickedData;
use renderer::config::PickedDataRef;

use crate::Error;

/// A datum a widget reports: its series and its logical index in the
/// series' source. Values stay in the renderer's columns; read
/// them from your own data by this index.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DataIndex {
    /// A point of a line or scatter series, or a sample of a monotonic
    /// line (its logical sample index, counted from the start of the
    /// source of the last full call).
    Point {
        /// The series.
        series_id: String,
        /// The point's row.
        index: usize,
    },
    /// A bar of a bar chart or a box of a box plot (its category row), a
    /// candle (its row), or a histogram bin.
    Bin {
        /// The series.
        series_id: String,
        /// The bar's row.
        index: usize,
    },
    /// One half of a split violin of a box plot: the box's category row
    /// and the side (a symmetric violin reports [`Self::Bin`]).
    ViolinHalf {
        /// The series.
        series_id: String,
        /// The box's category row.
        index: usize,
        /// The high half (`true`) or the low half.
        high: bool,
    },
    /// A summary candle: the host rows `first..=last` it summarises (see
    /// [`Candles`](crate::Candles)).
    Range {
        /// The series.
        series_id: String,
        /// The first host row.
        first: usize,
        /// The last host row.
        last: usize,
    },
    /// A cell of a heatmap (`Field`) series.
    Cell {
        /// The series.
        series_id: String,
        /// The cell's column.
        x: usize,
        /// The cell's row.
        y: usize,
    },
    /// A contour level of a `Field` series.
    ContourLevel {
        /// The series.
        series_id: String,
        /// The level's row.
        level: usize,
    },
    /// The value label of category `index` of a bar series.
    ValueLabel {
        /// The series.
        series_id: String,
        /// The category row.
        index: usize,
    },
    /// A slice of a [`PieChart`](crate::PieChart): its ring (0 the centre,
    /// a sunburst's children further out) and its position on that ring,
    /// in document order.
    Slice {
        /// The ring.
        ring: usize,
        /// The slice's position on the ring.
        index: usize,
    },
    /// Another kind of datum.
    Other {
        /// The series.
        series_id: String,
    },
    /// A feature of a [`MapPlot`](crate::MapPlot): its archive layer and
    /// its id in that layer.
    MapFeature {
        /// The archive layer.
        layer: u32,
        /// The feature's id in the layer.
        feature: u32,
    },
}

impl DataIndex {
    /// The datum a data pick answered.
    pub(crate) fn from_picked(picked: &PickedData) -> Self {
        Self::from_ref(&picked.to_ref())
    }

    /// The datum a stored data selection names.
    pub(crate) fn from_ref(reference: &PickedDataRef) -> Self {
        use renderer::data_config::ViolinSide;
        match reference {
            PickedDataRef::Point {
                series_id,
                point_index,
                ..
            } => Self::Point {
                series_id: series_id.clone(),
                index: *point_index,
            },
            PickedDataRef::HistogramBin {
                series_id,
                bin_index,
                half: Some(side @ (ViolinSide::Low | ViolinSide::High)),
                ..
            } => Self::ViolinHalf {
                series_id: series_id.clone(),
                index: *bin_index,
                high: *side == ViolinSide::High,
            },
            PickedDataRef::HistogramBin {
                series_id,
                bin_index,
                ..
            } => Self::Bin {
                series_id: series_id.clone(),
                index: *bin_index,
            },
            PickedDataRef::MatrixCell {
                series_id,
                x_index,
                y_index,
                ..
            } => Self::Cell {
                series_id: series_id.clone(),
                x: *x_index,
                y: *y_index,
            },
            PickedDataRef::ContourLevel {
                series_id,
                level_index,
                ..
            } => Self::ContourLevel {
                series_id: series_id.clone(),
                level: *level_index,
            },
            PickedDataRef::ValueLabel {
                series_id,
                category_index,
                ..
            } => Self::ValueLabel {
                series_id: series_id.clone(),
                index: *category_index,
            },
            other => Self::Other {
                series_id: other.series_id().to_owned(),
            },
        }
    }

    /// A summary candle's pick as the host rows it covers.
    pub(crate) fn summarized(
        self,
        summaries: &std::collections::HashMap<
            String,
            (
                crate::summary::SummaryKey,
                std::sync::Arc<crate::summary::Summary>,
            ),
        >,
    ) -> Self {
        match self {
            Self::Bin { series_id, index } => {
                match summaries
                    .get(&series_id)
                    .and_then(|(_, summary)| summary.rows.get(index))
                {
                    Some(&[first, last]) => Self::Range {
                        series_id,
                        first,
                        last,
                    },
                    None => Self::Bin { series_id, index },
                }
            }
            other => other,
        }
    }

    /// The series the datum belongs to (empty for a pie slice and a map
    /// feature).
    pub fn series_id(&self) -> &str {
        match self {
            Self::Point { series_id, .. }
            | Self::Bin { series_id, .. }
            | Self::ViolinHalf { series_id, .. }
            | Self::Range { series_id, .. }
            | Self::Cell { series_id, .. }
            | Self::ContourLevel { series_id, .. }
            | Self::ValueLabel { series_id, .. }
            | Self::Other { series_id } => series_id,
            // A pie has one series; a map has layers, not series.
            Self::Slice { .. } | Self::MapFeature { .. } => "",
        }
    }
}

/// The data bounds a plot shows: `min` and `max` are `[x, y]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlotBounds {
    /// The lower x and y.
    pub min: [f64; 2],
    /// The upper x and y.
    pub max: [f64; 2],
}

impl PlotBounds {
    /// The bounds `x` by `y`.
    pub fn from_ranges(x: [f64; 2], y: [f64; 2]) -> Self {
        Self {
            min: [x[0], y[0]],
            max: [x[1], y[1]],
        }
    }

    /// The x range.
    pub fn x(&self) -> [f64; 2] {
        [self.min[0], self.max[0]]
    }

    /// The y range.
    pub fn y(&self) -> [f64; 2] {
        [self.min[1], self.max[1]]
    }

    /// Whether both ranges are finite and increasing.
    pub fn is_valid(&self) -> bool {
        (0..2).all(|axis| {
            let (min, max) = (self.min[axis], self.max[axis]);
            min.is_finite() && max.is_finite() && min < max
        })
    }
}

/// What a plot's `show` returns: the closure's value, the egui response of
/// the plot's rect, and what figgy reports.
#[derive(Debug)]
pub struct PlotResponse<R> {
    /// What the closure returned.
    pub inner: R,
    /// The egui response of the plot's rect.
    pub response: egui::Response,
    /// The plot's id, for [`export_png`](crate::export_png) and
    /// [`FiggyContext::forget`](crate::FiggyContext::forget).
    pub id: egui::Id,
    /// The plot (data) area, in egui points: where `bounds` is drawn.
    pub plot_rect: Option<egui::Rect>,
    /// The bounds shown this frame.
    pub bounds: Option<PlotBounds>,
    /// The pointer over the plot, in data coordinates.
    pub pointer: Option<[f64; 2]>,
    /// The datum under the pointer, from the last resolved hover pick.
    pub hovered_data: Option<DataIndex>,
    /// The selected datum, set by a click or by the arrow keys.
    pub selected_data: Option<DataIndex>,
    /// The name of the selected annotation (an arrow of an
    /// [`Arrows`](crate::Arrows) item is `"name#index"`), set by a click on
    /// it; a drag moves it.
    pub selected_annotation: Option<String>,
    /// Whether a live plot ([`MonotonicPlot`](crate::MonotonicPlot)) is
    /// following its newest samples (`Some(true)`) or paused where the user
    /// panned it (`Some(false)`); `None` for every other plot. Change it
    /// with [`MonotonicPlot::set_following`](crate::MonotonicPlot::set_following).
    pub following: Option<bool>,
    /// Whether the selected sample of a live plot is inside the shown
    /// window; `None` with no selection or on another plot. A selected
    /// sample that slid out of the window keeps its index and loses its
    /// ring: a host may clear or keep it.
    pub selected_in_view: Option<bool>,
    /// The primary drag action in effect: the builder's `.primary_drag`,
    /// or the tool chosen in the toolbox or with `set_primary_drag`.
    pub primary_drag: crate::DragAction,
    /// What the widget did with its input this frame.
    pub interaction: crate::Interaction,
    /// The plot's GPU data was freed to make room for another plot's
    /// (or by [`FiggyContext::clear_unused`](crate::FiggyContext::clear_unused))
    /// and was uploaded again from the host's data this frame. Its
    /// bounds, hidden items, tool and selection were kept.
    pub reloaded: bool,
    /// The error of a call this frame refused. A refused upload or a plot
    /// with no chart draws only the message (see `show_errors`); another
    /// error leaves the chart as it was drawn.
    pub error: Option<Error>,
}

impl<R> std::ops::Deref for PlotResponse<R> {
    type Target = egui::Response;

    fn deref(&self) -> &egui::Response {
        &self.response
    }
}

//! What a widget reports back to the host each frame.

use renderer::PickedData;
use renderer::config::PickedDataRef;

use crate::Error;

/// A datum a widget reports: its series and its logical index in the
/// series' source. Values stay in the renderer's columns (rule 2); read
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
    /// A bar of a category bar series (its category row), or a histogram
    /// bin.
    Bin {
        /// The series.
        series_id: String,
        /// The bar's row.
        index: usize,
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
    /// Another kind of datum (a chart drawn through
    /// [`PreparedChart`](crate::PreparedChart) can hold any kind).
    Other {
        /// The series.
        series_id: String,
    },
}

impl DataIndex {
    /// The datum a data pick answered.
    pub fn from_picked(picked: &PickedData) -> Self {
        Self::from_ref(&picked.to_ref())
    }

    /// The datum a stored data selection names.
    pub fn from_ref(reference: &PickedDataRef) -> Self {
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

    /// The series the datum belongs to.
    pub fn series_id(&self) -> &str {
        match self {
            Self::Point { series_id, .. }
            | Self::Bin { series_id, .. }
            | Self::Cell { series_id, .. }
            | Self::ContourLevel { series_id, .. }
            | Self::ValueLabel { series_id, .. }
            | Self::Other { series_id } => series_id,
        }
    }
}

/// A widget's [`egui::Response`] with what figgy reports: the hovered and
/// selected data and the error of a refused call. It dereferences to the
/// egui response, so `response.clicked()` and friends work as usual.
#[derive(Debug)]
pub struct FiggyResponse {
    /// The egui response of the widget's rect.
    pub response: egui::Response,
    /// The datum under the pointer, from the last resolved hover pick.
    pub hovered: Option<DataIndex>,
    /// The selected datum (`Config::picked_data`), set by a click or by
    /// the arrow keys.
    pub selected: Option<DataIndex>,
    /// The error of a call this frame refused. The widget keeps drawing
    /// the chart as it was.
    pub error: Option<Error>,
}

impl std::ops::Deref for FiggyResponse {
    type Target = egui::Response;

    fn deref(&self) -> &egui::Response {
        &self.response
    }
}

impl From<FiggyResponse> for egui::Response {
    fn from(response: FiggyResponse) -> Self {
        response.response
    }
}

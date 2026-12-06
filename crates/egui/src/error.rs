//! The crate's error type.

use renderer::FiggyError;

/// Why a widget call was refused.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The renderer refused the call.
    Figgy(FiggyError),
    /// No [`FiggyContext`](crate::FiggyContext) is installed on this
    /// render state, or it was shut down.
    NotInstalled,
    /// The widget is not in the context's registry: it was removed, or it
    /// belongs to a context that was shut down.
    UnknownWidget,
    /// A series reads a streamed column (rule 8): the widgets take resident
    /// columns only. Register the column with `add_column`, or draw a
    /// streamed chart through [`PreparedChart`](crate::PreparedChart).
    StreamedSource {
        /// The series that reads it.
        series_id: String,
        /// The streamed column.
        column: String,
    },
    /// A series kind [`Chart`](crate::Chart) does not take: it draws `Xy`,
    /// category bar and `Field` series. Other kinds go through
    /// [`PreparedChart`](crate::PreparedChart), and monotonic lines through
    /// [`MonotonicPlot`](crate::MonotonicPlot).
    UnsupportedSeries {
        /// The series.
        series_id: String,
    },
    /// The automatic bounds could not be fitted.
    Extent(renderer::GpuExtentError),
    /// The style could not be applied to the chart.
    Theme(renderer::theme::ThemeError),
    /// The widget key counter is exhausted; a key is never reused.
    CounterExhausted,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Figgy(error) => write!(f, "{error}"),
            Self::NotInstalled => f.write_str("no figgy context is installed on this render state"),
            Self::UnknownWidget => {
                f.write_str("the widget is not registered in this figgy context")
            }
            Self::StreamedSource { series_id, column } => write!(
                f,
                "series {series_id:?} reads the streamed column {column:?}; egui_figure widgets take resident columns only"
            ),
            Self::UnsupportedSeries { series_id } => write!(
                f,
                "series {series_id:?} is not an Xy, category bar or Field series; draw it through PreparedChart"
            ),
            Self::Extent(error) => write!(f, "the bounds could not be fitted: {error}"),
            Self::Theme(error) => write!(f, "the style could not be applied: {error}"),
            Self::CounterExhausted => f.write_str("the widget key counter is exhausted"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Figgy(error) => Some(error),
            _ => None,
        }
    }
}

impl From<FiggyError> for Error {
    fn from(error: FiggyError) -> Self {
        Self::Figgy(error)
    }
}

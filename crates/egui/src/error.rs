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
    /// The automatic bounds could not be fitted.
    Extent(renderer::GpuExtentError),
    /// The style could not be applied to the chart.
    Theme(renderer::theme::ThemeError),
    /// A [`MonotonicBuffer::push`](crate::MonotonicBuffer::push) chunk held
    /// another number of channels than the buffer has.
    ChannelCount {
        /// The buffer's channels.
        expected: usize,
        /// The chunk's.
        got: usize,
    },
    /// The renderer refused an item's data: past the device's limits
    /// (see [`FiggyContext::capacity`](crate::FiggyContext::capacity) and
    /// [`raise_data_limits`](crate::raise_data_limits)), or out of memory.
    /// The plot does not upload the same data again: it reports this error
    /// each frame until an item's revision or length changes.
    UploadRefused {
        /// The item's name.
        item: String,
        /// The renderer's reason.
        reason: String,
    },
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Figgy(error) => write!(f, "{error}"),
            Self::NotInstalled => f.write_str("no figgy context is installed on this render state"),
            Self::UnknownWidget => {
                f.write_str("the widget is not registered in this figgy context")
            }
            Self::Extent(error) => write!(f, "the bounds could not be fitted: {error}"),
            Self::Theme(error) => write!(f, "the style could not be applied: {error}"),
            Self::ChannelCount { expected, got } => write!(
                f,
                "the chunk holds {got} channels; the buffer has {expected}"
            ),
            Self::UploadRefused { item, reason } => {
                write!(f, "the data of {item:?} could not be uploaded: {reason}")
            }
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

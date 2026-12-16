//! The crate's error type.

use renderer::FiggyError;

/// An error the renderer reported: its message, with the renderer's
/// own error as [`std::error::Error::source`]. Opaque, so the crate's
/// error type does not change with the renderer's.
#[derive(Debug)]
pub struct RendererError(Box<dyn std::error::Error + Send + Sync + 'static>);

impl RendererError {
    pub(crate) fn new(error: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self(Box::new(error))
    }

    /// The renderer's error, for the crate's own matching.
    pub(crate) fn figgy(&self) -> Option<&FiggyError> {
        self.0.downcast_ref()
    }
}

impl std::fmt::Display for RendererError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for RendererError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&*self.0)
    }
}

/// Why a widget call was refused.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The renderer refused the call.
    Renderer(RendererError),
    /// No [`FiggyContext`](crate::FiggyContext) is installed on this
    /// render state, or it was shut down.
    NotInstalled,
    /// The widget is not in the context's registry: it was removed, or it
    /// belongs to a context that was shut down.
    UnknownWidget,
    /// Another widget shown in this pass has the same id: the first one
    /// shown draws, this one draws nothing. Give each its own id source
    /// (`new`), `.id`, or a `ui.push_id` scope.
    DuplicateId {
        /// The id both widgets resolved to.
        id: egui::Id,
    },
    /// The automatic bounds could not be fitted.
    Fit(RendererError),
    /// The style could not be applied to the chart.
    Style(RendererError),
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
    /// A [`MonotonicPlot`](crate::MonotonicPlot) was given more than one
    /// [`MonotonicGroup`](crate::MonotonicGroup). The groups share the
    /// plot's x axis, which this release moves for one group at a time:
    /// the plot draws the first group only. Show series sampled at other
    /// rates or starts in separate `MonotonicPlot`s; lines of one group
    /// (channels of one source) share a plot as they are ([#618](https://github.com/shim9610/figgy/issues/618)).
    SeveralLiveGroups {
        /// The groups given, in order; the first is drawn.
        groups: Vec<String>,
    },
    /// A [`MonotonicPlot`](crate::MonotonicPlot) exports with its groups'
    /// sources (rule M1): call
    /// [`MonotonicPlot::export_png`](crate::MonotonicPlot::export_png).
    ExportNeedsSources,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Renderer(error) => write!(f, "{error}"),
            Self::NotInstalled => f.write_str("no figgy context is installed on this render state"),
            Self::UnknownWidget => {
                f.write_str("the widget is not registered in this figgy context")
            }
            Self::DuplicateId { id } => write!(
                f,
                "another widget shown in this frame has the id {id:?}: give each its own id"
            ),
            Self::Fit(error) => write!(f, "the bounds could not be fitted: {error}"),
            Self::Style(error) => write!(f, "the style could not be applied: {error}"),
            Self::ChannelCount { expected, got } => write!(
                f,
                "the chunk holds {got} channels; the buffer has {expected}"
            ),
            Self::UploadRefused { item, reason } => {
                write!(f, "the data of {item:?} could not be uploaded: {reason}")
            }
            Self::SeveralLiveGroups { groups } => write!(
                f,
                "a MonotonicPlot draws one group in this release; {groups:?} were given and \
                 only the first is drawn: show the others in their own MonotonicPlot (#618)"
            ),
            Self::ExportNeedsSources => f.write_str(
                "a MonotonicPlot exports with its groups' sources: call MonotonicPlot::export_png",
            ),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Renderer(error) | Self::Fit(error) | Self::Style(error) => Some(error),
            _ => None,
        }
    }
}

impl From<FiggyError> for Error {
    fn from(error: FiggyError) -> Self {
        Self::Renderer(RendererError::new(error))
    }
}

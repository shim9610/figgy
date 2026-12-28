//! The renderer's machinery: items the renderer crate needs that are not a
//! host API and carry no compatibility promise (#160, #496). Hidden from the
//! documentation; a host never names this module.

/// Where the chart's chrome goes: the grid, axes, ticks and tick labels,
/// placed through a [`sink::Sink`] (#160).
pub mod chrome;
/// How a document expands into the panels the renderer draws (overlays,
/// subplots, line offsets).
pub mod expand;
pub mod fields;
/// The monotonic chart's CPU cache (#271): the M4 envelope, its pixel grid
/// and the mapping it is built for. Reached only through the renderer's
/// `MonotonicChartId` handle (rule M4).
#[cfg(feature = "monotonic")]
pub mod monotonic {
    pub use crate::monotonic::config::same_mapping;
    pub use crate::monotonic::envelope::{
        MIN_SAMPLES_PER_THREAD, MonotonicEnvelope, MonotonicView,
    };
    pub use crate::monotonic::grid::{MonotonicGrid, VisibleSlice};
    pub use crate::monotonic::mapping::MonotonicMapping;
    pub use crate::monotonic::reduce::{CELL_POINTS, EnvelopeCell};
}
/// The argument bundle an energy-level series is placed with each draw
/// ([`energy_levels::LevelPlacement`]): built by the renderer, not a host API.
pub mod energy_levels {
    #[cfg(feature = "energy_levels")]
    pub use crate::energy_levels::placement::LevelPlacement;
}
pub mod sink;
pub mod validate;

pub use expand::{ExpandedPanel, Expansion};
pub use sink::{DrawnPart, PlacedText, Sink, Slot};

/// The length of a colour map's lookup table, the texture the renderer
/// samples ([`crate::ColorMap::lut`]).
pub const LUT_LEN: usize = crate::colormap::LUT_LEN;

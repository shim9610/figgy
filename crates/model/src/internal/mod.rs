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
pub mod sink;
pub mod validate;

pub use expand::{ExpandedPanel, Expansion};
pub use sink::{DrawnPart, PlacedText, Sink, Slot};

/// The length of a colour map's lookup table, the texture the renderer
/// samples ([`crate::ColorMap::lut`]).
pub const LUT_LEN: usize = crate::colormap::LUT_LEN;

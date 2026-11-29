//! The x-to-pixel mapping a monotonic envelope is built for (#271).

use crate::config::AxisScale;
use crate::layout::BreakMap;

use super::MappingChange;

/// The x-to-pixel mapping an envelope is built for: everything that decides
/// the pixel column of a sample. A change to any field needs the source
/// ([`MonotonicEnvelope::check_mapping`](crate::internal::monotonic::MonotonicEnvelope::check_mapping)); the y range, colours, styles and
/// texts do not, since the envelope is in data units.
#[derive(Clone, Debug, PartialEq)]
pub struct MonotonicMapping {
    /// The x range, in data units.
    pub x_min: f64,
    pub x_max: f64,
    /// The plot width in device pixels: a resize, a layout change that moves
    /// the plot's edges, a DPI change and a 2x export all change it.
    pub plot_width_px: u32,
    /// The x axis scale. Only a linear axis is accepted.
    pub x_scale: AxisScale,
    /// The x axis breaks. Only an unbroken axis is accepted.
    pub x_breaks: BreakMap,
    /// Whether the x axis is inverted.
    pub x_inverted: bool,
    /// Whole pixel columns kept beyond each edge of the plot, reduced like
    /// the columns inside it: a stroke reaches into the plot from samples
    /// up to its half width (and its antialiasing) outside it, so a renderer
    /// keeps a fixed number of them, set when the envelope is built. Zero
    /// keeps only the edge samples.
    pub margin_px: u32,
}

impl MonotonicMapping {
    /// A linear, unbroken, not inverted mapping.
    pub fn linear(x_min: f64, x_max: f64, plot_width_px: u32) -> Self {
        Self {
            x_min,
            x_max,
            plot_width_px,
            x_scale: AxisScale::Linear,
            x_breaks: BreakMap::IDENTITY,
            x_inverted: false,
            margin_px: 0,
        }
    }

    /// The first field in which `current` differs from `self`, `None` when
    /// they are equal. The x range compares bit for bit.
    pub fn change_to(&self, current: &Self) -> Option<MappingChange> {
        if self.x_min.to_bits() != current.x_min.to_bits()
            || self.x_max.to_bits() != current.x_max.to_bits()
        {
            Some(MappingChange::XRange)
        } else if self.plot_width_px != current.plot_width_px || self.margin_px != current.margin_px
        {
            Some(MappingChange::PlotWidth)
        } else if self.x_scale != current.x_scale {
            Some(MappingChange::XScale)
        } else if self.x_breaks != current.x_breaks {
            Some(MappingChange::XBreaks)
        } else if self.x_inverted != current.x_inverted {
            Some(MappingChange::XInversion)
        } else {
            None
        }
    }
}

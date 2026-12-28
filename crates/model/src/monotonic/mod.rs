//! The CPU core of the monotonic-x line chart (#271): fast, large, evenly
//! spaced data (`x = start + i * interval`) drawn at display resolution.
//!
//! Per pixel column the core reduces the samples to **M4** (first, min, max
//! and last, in x order) on the CPU, so a renderer draws about
//! `4 × plot width` vertices per channel. A column with at most 4 samples
//! keeps them all.
//!
//! - **Source.** The host lends its samples through [`MonotonicSource`], as
//!   contiguous runs ([`MonotonicRun`]); [`MonotonicSlices`] and
//!   [`MonotonicInterleaved`] are the built-in impls. Elements are `f64`,
//!   `f32`, `i32`, `i16`, `u16` or `u8` ([`MonotonicElement`]). The source is
//!   an argument to every call and is never retained.
//! - **Calls.** [`MonotonicEnvelope::set_monotonic`](crate::internal::monotonic::MonotonicEnvelope::set_monotonic) takes the source,
//!   which carries `start` and `interval`, and reduces in full.
//!   [`MonotonicEnvelope::append_monotonic`](crate::internal::monotonic::MonotonicEnvelope::append_monotonic) takes only new samples and
//!   merges them; with [`MonotonicAppend::sliding`] the window moves by the
//!   same count. No call but the full one reads earlier samples.
//! - **Staleness.** The envelope records the [`MonotonicMapping`] it was
//!   built for. [`MonotonicEnvelope::check_mapping`](crate::internal::monotonic::MonotonicEnvelope::check_mapping) refuses any other
//!   mapping with [`MonotonicError::SourceRequired`]: only the source can
//!   rebuild it.
//!
//! See `MONOTONIC.md` in this crate for the rules (M1–M7).

// Without the `monotonic` feature (#620) only the error types below are
// compiled: the renderer's error enum names them. The sources, the
// reduction and the envelope are the feature's.
#[cfg(feature = "monotonic")]
pub(crate) mod config;
#[cfg(feature = "monotonic")]
mod element;
#[cfg(feature = "monotonic")]
pub(crate) mod envelope;
#[cfg(feature = "monotonic")]
pub(crate) mod grid;
#[cfg(feature = "monotonic")]
pub(crate) mod mapping;
#[cfg(feature = "monotonic")]
pub(crate) mod reduce;
#[cfg(feature = "monotonic")]
mod source;

#[cfg(all(test, feature = "monotonic"))]
mod bench;
#[cfg(all(test, feature = "monotonic"))]
mod tests;

#[cfg(feature = "monotonic")]
pub use config::{MonotonicAxis, MonotonicConfig};
#[cfg(feature = "monotonic")]
pub use element::MonotonicElement;
#[cfg(feature = "monotonic")]
pub use envelope::{MonotonicAppend, MonotonicUpdate};
// The cache behind the monotonic chart handle (rule M4): the renderer
// reaches it through `crate::internal::monotonic`, a host never does.
#[cfg(all(test, feature = "monotonic"))]
use crate::internal::monotonic::{
    EnvelopeCell, MonotonicEnvelope, MonotonicGrid, MonotonicView, same_mapping,
};
#[cfg(feature = "monotonic")]
pub(crate) use mapping::MonotonicMapping;
#[cfg(feature = "monotonic")]
pub use source::{
    DynMonotonicSource, MonotonicInterleaved, MonotonicRun, MonotonicSlices, MonotonicSource,
    MonotonicSourceRef,
};

/// Which part of the mapping changed since the envelope was built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MappingChange {
    /// The envelope was never built, or its last call failed.
    NotBuilt,
    XRange,
    PlotWidth,
    XScale,
    XBreaks,
    XInversion,
}

/// Why a monotonic call failed.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum MonotonicError {
    /// The envelope was built for another mapping and holds no data to
    /// rebuild from: the call needs the source.
    SourceRequired { change: MappingChange },
    /// `start` is not finite, or `interval` is not finite and positive.
    InvalidGrid { start: f64, interval: f64 },
    /// The x range is not finite and increasing, or the width is zero.
    InvalidMapping {
        x_min: f64,
        x_max: f64,
        plot_width_px: u32,
    },
    /// The x scale is not linear or the x axis is broken: not meaningful for
    /// this source, refused (#271).
    UnsupportedXMapping,
    /// An interleaved buffer with a zero stride.
    InvalidStride,
    /// An interleaved column outside the frame.
    InvalidColumn { column: usize, stride: usize },
    /// An append before any full call.
    NotBuilt,
    /// An append with another number of channels: that is a full call.
    ChannelCountChanged { expected: usize, found: usize },
    /// A slide would move the window over old samples that were counted but
    /// not kept (they lay past the trail edge): that needs a full call with
    /// the source.
    SlidePastKept,
    /// The logical sample count would overflow.
    CountOverflow,
    /// The envelope's memory could not be allocated.
    OutOfMemory,
}

impl std::fmt::Display for MonotonicError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SourceRequired { change } => write!(
                f,
                "the x mapping changed ({change:?}) since the envelope was built; \
                 the call needs the source"
            ),
            Self::InvalidGrid { start, interval } => write!(
                f,
                "start {start} must be finite and interval {interval} finite and positive"
            ),
            Self::InvalidMapping {
                x_min,
                x_max,
                plot_width_px,
            } => write!(
                f,
                "x range {x_min}..{x_max} must be finite and increasing, \
                 and plot width {plot_width_px} positive"
            ),
            Self::UnsupportedXMapping => {
                f.write_str("a monotonic series needs a linear, unbroken x axis")
            }
            Self::InvalidStride => f.write_str("an interleaved stride must be positive"),
            Self::InvalidColumn { column, stride } => {
                write!(f, "column {column} lies outside a frame of {stride} values")
            }
            Self::NotBuilt => f.write_str("an append needs a full call first"),
            Self::ChannelCountChanged { expected, found } => write!(
                f,
                "an append keeps the {expected} channels, found {found}; that is a full call"
            ),
            Self::SlidePastKept => f.write_str(
                "the slide moves over samples that were counted but not kept; \
                 it needs a full call with the source",
            ),
            Self::CountOverflow => f.write_str("the sample count would overflow"),
            Self::OutOfMemory => f.write_str("the envelope's memory could not be allocated"),
        }
    }
}

impl std::error::Error for MonotonicError {}

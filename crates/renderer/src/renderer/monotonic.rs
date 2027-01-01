//! Monotonic-x line series (#271): the renderer side of the M4 envelope.
//!
//! The CPU core ([`crate::monotonic`]) reduces a group's samples to its
//! envelope. This module keeps one envelope per group and per x-to-pixel
//! mapping its series are drawn at (one, unless a subplot shows the group at
//! another range or width), uploads each series' channel to its two pool
//! columns, and checks wherever a frame, an export or a pick is prepared
//! that the envelope was built for the mapping it is drawn at. The source is
//! an argument to every call and is never retained (M1, M3).
//!
//! # Upload layout
//!
//! A series' envelope is uploaded as any line's columns: two pool columns,
//! x and y, one segment per pair of consecutive rows. A solid line on a
//! precise chart strokes them one envelope column per instance
//! (`monotonic_stroke_entry.wgsl`, #999), every other line through the
//! line pipeline's segments.
//! Each envelope slot (the lead edge, the `width + 1` columns, the trail
//! edge) takes [`ROWS_PER_SLOT`] rows: each of the cell's 4 points followed
//! by its join marker. A marker repeats its point when the line goes on to
//! the next point and is NaN when it breaks there; a cell with fewer than 4
//! points repeats its last one. A repeated point makes a zero-length
//! segment, which the stroke collapses to nothing, and a NaN row masks both
//! segments that touch it, as a NaN sample does in any line. An empty slot
//! repeats the last point before it while the line runs across it and is
//! NaN otherwise. So the rows are a fixed function of the slots: row `r`
//! belongs to slot `r / 8` and point `(r % 8) / 2`, which is how a pick's
//! row maps back to a logical sample index and a selection's index to a row,
//! by arithmetic and one look at the envelope. x is `start + index ×
//! interval` in data units, so the projection places every kept point
//! exactly where a full draw places it, slide offset or not.

//!
//! # Without the `monotonic` feature
//!
//! A build without the feature (#620) compiles none of this and refuses a
//! monotonic series at validation, so no chart holds one. [`off`] keeps the
//! few names the general registry, frame, pick and export paths reach
//! through, each with the behaviour of a chart that has no monotonic
//! series.

#[cfg(feature = "monotonic")]
use std::sync::Arc;

#[cfg(feature = "monotonic")]
use super::*;
#[cfg(feature = "monotonic")]
use crate::data::ColumnPairWriter;
#[cfg(feature = "monotonic")]
use crate::monotonic::{
    MappingChange, MonotonicAppend, MonotonicError, MonotonicSource, MonotonicSourceRef,
    MonotonicUpdate,
};
#[cfg(feature = "monotonic")]
use model::internal::monotonic::{CELL_POINTS, EnvelopeCell, MonotonicEnvelope, MonotonicMapping};

#[cfg(feature = "monotonic")]
mod export;
#[cfg(feature = "monotonic")]
mod plan;
#[cfg(feature = "monotonic")]
mod resize;
#[cfg(feature = "monotonic")]
mod selection;
#[cfg(feature = "monotonic")]
mod state;

#[cfg(feature = "monotonic")]
pub use state::*;

/// What a monotonic series' highlight reads of its envelope (#651):
/// sample `i` is in envelope column `floor(a + i × b)`, whose centre is
/// at `x0 + (column − margin + 0.5) × x_per_pixel`. Scalars only (M3).
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(feature = "monotonic"), allow(dead_code))]
pub(crate) struct MonotonicHighlightScalars {
    pub(crate) a: f64,
    pub(crate) b: f64,
    pub(crate) x0: f64,
    pub(crate) x_per_pixel: f64,
    pub(crate) margin: usize,
    pub(crate) width: usize,
    pub(crate) len: usize,
}

#[cfg_attr(not(feature = "monotonic"), allow(dead_code))]
impl MonotonicHighlightScalars {
    /// The lane bases of a monotonic highlight's or stroke's parameters
    /// (`HighlightRowsGpu::bases`, `monotonic_highlight_entry.wgsl` and
    /// `monotonic_stroke_entry.wgsl`): the envelope's x and y columns, the
    /// row set's when given (else x's), and these scalars.
    pub(crate) fn bases(
        &self,
        x: &crate::data_render::ColumnHandle,
        y: &crate::data_render::ColumnHandle,
        rows: Option<&crate::data_render::ColumnHandle>,
    ) -> crate::error::Result<[u32; 12]> {
        use crate::error::FiggyError;
        let base = |h: &crate::data_render::ColumnHandle| -> crate::error::Result<u32> {
            if h.first() != 0 {
                return Err(FiggyError::internal(
                    "a resident column starts at its first value",
                ));
            }
            u32::try_from(h.column_offset() / 4).map_err(|_| FiggyError::GpuResourceLimit {
                resource: "figgy highlighted rows pool word",
                requested: h.column_offset() / 4,
                limit: u64::from(u32::MAX),
            })
        };
        // An f64 as the `(hi, lo)` pair's bits.
        let pair = |v: f64| {
            let hi = v as f32;
            [hi.to_bits(), ((v - f64::from(hi)) as f32).to_bits()]
        };
        let lane = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
        let mut bases = [base(x)?; 12];
        bases[crate::data_render::HIGHLIGHT_BASE_ROWS] = base(rows.unwrap_or(x))?;
        bases[crate::data_render::HIGHLIGHT_BASE_Y] = base(y)?;
        [bases[3], bases[4]] = pair(self.a);
        [bases[5], bases[6]] = pair(self.b);
        [bases[7], bases[8]] = pair(self.x0);
        bases[9] = (self.x_per_pixel as f32).to_bits();
        bases[10] = lane(self.margin);
        bases[11] = lane(self.width);
        Ok(bases)
    }
}

#[cfg(not(feature = "monotonic"))]
mod off;
#[cfg(not(feature = "monotonic"))]
pub(crate) use off::*;

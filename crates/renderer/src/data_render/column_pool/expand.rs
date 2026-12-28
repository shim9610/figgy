//! How a column is stored in the pool (#317, #630): a single-lane column
//! (a [`ColumnLanes::Single`](crate::ColumnLanes) source, or index lanes)
//! takes 4 bytes per value, a pair column 8. Either is staged exactly as
//! the pool holds it, `[16-byte header][values]` padded to [`ALIGN`], and
//! copied into the pool as is: no expansion on the GPU.

use super::*;

/// How a column is staged and stored, decided once per column at the
/// upload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct StagedLanes {
    /// Stored at 4 bytes per value: a single-lane source or index lanes.
    pub(super) compact: bool,
    /// The source declared [`ColumnLanes::Single`](crate::ColumnLanes): a
    /// non-zero second lane fails the upload.
    pub(super) single: bool,
}

impl StagedLanes {
    /// The storage of a column whose source declares `lanes`; `index` for
    /// index lanes, which are always single.
    pub(super) fn of(lanes: crate::ColumnLanes, index: bool) -> Self {
        let single = lanes == crate::ColumnLanes::Single && !index;
        Self {
            compact: single || index,
            single,
        }
    }

    /// Pair storage, for a column whose lanes are not a source's (a streamed
    /// promotion, CLAUDE.md rule 8).
    pub(super) const PAIRS: Self = Self {
        compact: false,
        single: false,
    };

    /// Bytes one value takes in the pool.
    pub(super) fn value_bytes(self) -> u64 {
        u64::from(self.stored_words()) * crate::data::COLUMN_SINGLE_LANE_BYTES as u64
    }

    /// The column's bytes before its padding: the header and the values.
    pub(super) fn raw_bytes(self, len_values: usize) -> u64 {
        (len_values as u64)
            .saturating_mul(self.value_bytes())
            .saturating_add(COLUMN_HEADER_BYTES)
    }

    /// [`Self::raw_bytes`], or `None` on overflow.
    pub(super) fn checked_raw_bytes(self, len_values: usize) -> Option<u64> {
        (len_values as u64)
            .checked_mul(self.value_bytes())?
            .checked_add(COLUMN_HEADER_BYTES)
    }

    /// The column's padded region in the pool, or `None` on overflow. Its
    /// staging is the same bytes.
    pub(super) fn region_bytes(self, len_values: usize) -> Option<u64> {
        try_align_up(self.checked_raw_bytes(len_values)?, ALIGN)
    }

    /// The lanes a slot of this storage records.
    pub(super) fn stored(self) -> crate::ColumnLanes {
        if self.compact {
            crate::ColumnLanes::Single
        } else {
            crate::ColumnLanes::Pair
        }
    }

    /// The words one value takes in the pool (#630), the header's first
    /// word.
    pub(super) fn stored_words(self) -> u32 {
        if self.compact { 1 } else { 2 }
    }

    /// The value count of `raw_bytes` staged bytes ([`Self::raw_bytes`]).
    pub(super) fn len_of(self, raw_bytes: u64) -> usize {
        (raw_bytes.saturating_sub(COLUMN_HEADER_BYTES) / self.value_bytes()) as usize
    }
}

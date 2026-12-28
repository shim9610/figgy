//! Data containers (re-exported from the model crate) plus the renderer's
//! `ColumnSource` upload adapter.
//!
//! `ColumnSource` lives here, not in the model crate, because it is render
//! plumbing: its contract is "fill a wgpu mapped staging buffer with
//! little-endian numeric lanes" — an optimization detail of the GPU upload
//! path, not part of the chart declaration.

pub use ::model::data::*;

pub const COLUMN_VALUE_F32S: usize = 2;
pub const COLUMN_VALUE_BYTES: usize = std::mem::size_of::<f32>() * COLUMN_VALUE_F32S;
/// Bytes one value of a single-lane column takes in staging and in the pool
/// (#317, #630): the first lane only. A pair column takes
/// [`COLUMN_VALUE_BYTES`].
pub(crate) const COLUMN_SINGLE_LANE_BYTES: usize = std::mem::size_of::<f32>();

/// Values the writer encodes into its stack block before one copy into
/// staging (#692), for the per-value writes and the built-in slice sources'
/// bulk write alike: a batching parameter, not a limit; every value is
/// written.
const WRITE_BLOCK_VALUES: usize = 512;

/// Which lanes of the pool's `(hi, lo)` pair a [`ColumnSource`] writes
/// (#317), and so how wide the pool stores each value (#630).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnLanes {
    /// Every value is written as `(value, 0)`: an f32 source. A resident
    /// column stores the first lane only, 4 bytes per value, and shaders
    /// read its second lane as 0. A single-lane source that writes a
    /// non-zero second lane fails its upload with an error.
    Single,
    /// Values are written as `(hi, lo)` splits: an f64 source, or any source
    /// that does not declare otherwise. Stored at 8 bytes per value, even
    /// when every value happens to be exact in f32.
    Pair,
}
/// Safe write-only access to a column's logical `(hi, lo)` f32 pairs.
///
/// Sources can inspect only the number of pairs and write a complete pair by
/// index. The mapped bytes and the renderer's wgpu dependency stay private.
/// The writer records the column's statistics from the values written: the
/// finite minimum and maximum and the smallest value above zero, from the
/// f64 itself for [`Self::write_value`] and from `hi + lo` for
/// [`Self::write_pair`]. A source supplies values, never statistics.
pub struct ColumnPairWriter<'a> {
    dst: PairDst<'a>,
    observer: Option<&'a mut dyn FnMut(usize, f32, f32)>,
    /// Store each pair as a `u32` index lane instead of the f32 pair: a
    /// ragged column's offsets (`SHADER_COMMON.md` §5.14).
    index_lanes: bool,
    /// Bytes each value takes in `dst`: [`COLUMN_VALUE_BYTES`] for the pair
    /// layout, [`COLUMN_SINGLE_LANE_BYTES`] for compact single-lane staging,
    /// which stores the first lane (the hi f32 bits, or the index lane) at
    /// `index * 4` and leaves the zero second lane to the GPU (#317).
    value_bytes: usize,
    /// Set when a source that declared [`ColumnLanes::Single`] writes a
    /// second lane whose bits are not zero. The caller rejects the upload
    /// once the source returns, as for `out_of_range` (#317). `None` for a
    /// pair source and for index lanes, whose second lane is part of the
    /// index.
    second_lane_written: Option<&'a std::cell::Cell<bool>>,
    /// Set when the source writes an index outside `0..len()`. The write is
    /// not performed, and the caller that built the writer rejects the
    /// upload once the source returns (#152).
    out_of_range: &'a std::cell::Cell<bool>,
    /// The first written value that f32 cannot hold (#609): a finite f64
    /// whose split reads as infinite or as zero. The caller that built the
    /// writer refuses the upload once the source returns.
    unrepresentable: Option<(usize, f64)>,
    /// The statistics of the pairs written so far.
    bounds: EncodedBounds,
    /// `dst`'s length in values, counted once.
    len: usize,
    /// The per-value writes not yet in `dst` (#692): a run of consecutive
    /// indices from `block_start`, each pair as written and the value its
    /// statistics record (NaN for none). A write only stores here; a write
    /// that does not continue the run, a full block and the end of the
    /// write ([`Self::flush`]) encode the run into `dst`'s layout, copy it
    /// once, and fold its statistics and second-lane check over the
    /// block, so no check or update is made per value.
    block_pairs: [[f32; 2]; WRITE_BLOCK_VALUES],
    block_recorded: [f64; WRITE_BLOCK_VALUES],
    block_start: usize,
    block_len: usize,
}

impl Drop for ColumnPairWriter<'_> {
    fn drop(&mut self) {
        self.flush();
    }
}

/// Where a [`ColumnPairWriter`] puts its encoded blocks.
///
/// `Mapped` writes into a mapped staging view. `Queued` hands each block to
/// [`wgpu::Queue::write_buffer`] at its offset in an unmapped staging
/// buffer: on `wasm32`, wgpu's WebGPU backend copies a whole mapped range
/// into the wasm heap and back (`WebBufferMappedRange::temporary_mapping`),
/// so a column staged through a mapping leaves a column-sized wasm
/// allocation behind, and the queued form holds only the writer's block.
pub(crate) enum PairDst<'a> {
    Mapped(wgpu::WriteOnly<'a, [u8]>),
    Queued {
        queue: &'a wgpu::Queue,
        buffer: &'a wgpu::Buffer,
        /// The byte offset of `dst`'s first byte in `buffer`.
        offset: u64,
        /// `dst`'s length in bytes.
        len: usize,
    },
    /// Nowhere: an observe-only writer's (`ColumnPairWriter::observe_only`)
    /// destination of `len` bytes, which drops every block. The tree layout
    /// pass reads a source's values through it (#646).
    Discard {
        len: usize,
    },
}

impl<'a> From<wgpu::WriteOnly<'a, [u8]>> for PairDst<'a> {
    fn from(dst: wgpu::WriteOnly<'a, [u8]>) -> Self {
        Self::Mapped(dst)
    }
}

impl PairDst<'_> {
    /// The destination's length in bytes.
    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Mapped(dst) => dst.len(),
            Self::Queued { len, .. } | Self::Discard { len } => *len,
        }
    }

    /// Copy `bytes` to byte `at` of the destination. Every caller writes
    /// whole 4-byte values at 4-byte offsets of a 4-byte aligned
    /// destination, as `write_buffer` requires.
    pub(crate) fn write(&mut self, at: usize, bytes: &[u8]) {
        match self {
            Self::Mapped(dst) => dst.slice(at..at + bytes.len()).copy_from_slice(bytes),
            Self::Queued {
                queue,
                buffer,
                offset,
                len,
            } => {
                // The writer counts its values from `len`, so every block
                // lies inside it; a block that did not would write past
                // the column's range, and is dropped instead.
                if at.checked_add(bytes.len()).is_some_and(|end| end <= *len) {
                    queue.write_buffer(buffer, *offset + at as u64, bytes);
                }
            }
            Self::Discard { .. } => {}
        }
    }
}

impl<'a> ColumnPairWriter<'a> {
    /// A writer over `dst`. `len()` counts complete pairs only, so a write
    /// never reaches past `dst`; a write outside `0..len()` sets
    /// `out_of_range`, which the caller checks after the source returns.
    pub(crate) fn new(
        dst: impl Into<PairDst<'a>>,
        out_of_range: &'a std::cell::Cell<bool>,
    ) -> Self {
        Self {
            dst: dst.into(),
            observer: None,
            index_lanes: false,
            value_bytes: COLUMN_VALUE_BYTES,
            second_lane_written: None,
            out_of_range,
            unrepresentable: None,
            bounds: EncodedBounds::default(),
            len: 0,
            block_pairs: [[0.0; 2]; WRITE_BLOCK_VALUES],
            block_recorded: [0.0; WRITE_BLOCK_VALUES],
            block_start: 0,
            block_len: 0,
        }
        .counted()
    }

    /// Store every pair as an index: the integer `hi + lo`, summed in f64,
    /// as `u32` bits in the first lane and 0 in the second, so a shader reads
    /// it as `bitcast<u32>` and every index up to `u32::MAX` is exact. The
    /// observer still sees the pair the source wrote. A value that is not an
    /// integer in `0..=u32::MAX` stores a saturated index; the caller rejects
    /// such a column before it is published.
    pub(crate) fn with_index_lanes(mut self, index_lanes: bool) -> Self {
        self.index_lanes = index_lanes;
        self
    }

    /// Hold the source to the single-lane contract (#317): a write whose
    /// second lane is not bitwise zero sets `second_lane_written`, which the
    /// caller turns into an upload error. With `compact`, each value is
    /// staged as its first lane alone, 4 bytes at `index * 4`, and `len()`
    /// counts 4-byte values. Index lanes are always single (their second
    /// lane is 0) and are never held to the contract: a large index's
    /// `(hi, lo)` split is the index.
    pub(crate) fn with_single_lane(
        mut self,
        compact: bool,
        second_lane_written: Option<&'a std::cell::Cell<bool>>,
    ) -> Self {
        if compact {
            self.value_bytes = COLUMN_SINGLE_LANE_BYTES;
        }
        self.second_lane_written = second_lane_written;
        self.counted()
    }

    pub(crate) fn new_observed(
        dst: impl Into<PairDst<'a>>,
        out_of_range: &'a std::cell::Cell<bool>,
        observer: &'a mut dyn FnMut(usize, f32, f32),
    ) -> Self {
        let mut writer = Self::new(dst, out_of_range);
        writer.observer = Some(observer);
        writer
    }

    /// A writer of `values` pairs that stores nothing and hands every
    /// write to `observer`: how the tree layout pass reads the host's parent
    /// source, which only writes (#646). A write outside `0..values` sets
    /// `out_of_range` and is not observed.
    pub(crate) fn observe_only(
        values: usize,
        out_of_range: &'a std::cell::Cell<bool>,
        observer: &'a mut dyn FnMut(usize, f32, f32),
    ) -> Self {
        let len = values.saturating_mul(COLUMN_VALUE_BYTES);
        Self::new_observed(PairDst::Discard { len }, out_of_range, observer)
    }

    #[cfg(test)]
    pub(crate) fn from_bytes_for_test(
        dst: &'a mut [u8],
        out_of_range: &'a std::cell::Cell<bool>,
    ) -> Self {
        Self::new(wgpu::WriteOnly::from_mut(dst), out_of_range)
    }

    /// Number of logical `(hi, lo)` pairs available for writing.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Count `dst`'s values for the layout chosen.
    fn counted(mut self) -> Self {
        self.len = self.dst.len() / self.value_bytes;
        self
    }

    /// Returns `true` when no logical pairs are available for writing.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Write one little-endian `(hi, lo)` pair. The statistics record the
    /// pair's `hi + lo`.
    ///
    /// A write with `index` outside `0..self.len()` is not performed, and
    /// the upload this writer belongs to fails with an error once the source
    /// returns.
    #[inline]
    pub fn write_pair(&mut self, index: usize, hi: f32, lo: f32) {
        self.store(index, hi, lo, EncodedBounds::pair_value(hi, lo));
    }

    /// Write one f64 value as its `(hi, lo)` split (about 48 bits).
    /// The statistics record the value itself, so a host's `0.3` stays `0.3`
    /// rather than the few-ulp-off sum of its split.
    ///
    /// A finite value outside f32's range, one the GPU would read as
    /// infinite (past about 3.4e38) or as zero (below about 1.4e-45), fails
    /// the upload this writer belongs to with an error naming the column,
    /// the index and the value (#609); NaN and the infinities keep their
    /// meaning as gaps.
    #[inline]
    pub fn write_value(&mut self, index: usize, value: f64) {
        let (hi, lo) = split_f64_to_f32_pair(value);
        // The value itself, or what the GPU reads when it underflows or
        // overflows f32.
        let (recorded, outside) = recorded_value(value, hi, lo);
        if outside {
            self.mark_outside(index, value);
        }
        self.store(index, hi, lo, recorded);
    }

    /// Record `value` at `index` as the first value outside f32's range,
    /// unless one is recorded already or `index` is not the writer's.
    #[cold]
    #[inline(never)]
    fn mark_outside(&mut self, index: usize, value: f64) {
        if self.unrepresentable.is_none() && index < self.len {
            self.unrepresentable = Some((index, value));
        }
    }

    /// Record the first value of `chunk`, written from index `first`, that
    /// `encode` finds outside f32's range, as [`Self::mark_outside`] does.
    #[cold]
    #[inline(never)]
    fn mark_first_outside<T: Copy>(
        &mut self,
        first: usize,
        chunk: &[T],
        encode: &impl Fn(T) -> (f32, f32, f64, bool),
        original: &impl Fn(T) -> f64,
    ) {
        if let Some(k) = chunk.iter().position(|&v| encode(v).3) {
            self.mark_outside(first + k, original(chunk[k]));
        }
    }

    /// The first written value outside f32's range ([`Self::write_value`],
    /// #609), with its index: the upload is refused when there is one.
    pub(crate) fn unrepresentable(&self) -> Option<(usize, f64)> {
        self.unrepresentable
    }

    /// Store a pair; `false` when `index` is out of range and nothing was
    /// written.
    ///
    /// The pair goes into the writer's block, which reaches `dst` when the
    /// run of consecutive indices ends, the block fills or the write ends.
    #[inline]
    fn store(&mut self, index: usize, hi: f32, lo: f32, recorded: f64) -> bool {
        if index >= self.len {
            self.out_of_range.set(true);
            return false;
        }
        if self.block_len == WRITE_BLOCK_VALUES || index != self.block_start + self.block_len {
            self.flush();
            self.block_start = index;
        }
        self.block_pairs[self.block_len] = [hi, lo];
        self.block_recorded[self.block_len] = recorded;
        self.block_len += 1;
        if let Some(observer) = self.observer.as_mut() {
            observer(index, hi, lo);
        }
        true
    }

    /// [`Self::write_value`] of every value of `values`, at indices from 0:
    /// the built-in slice sources' write (#692), with the same bytes and
    /// statistics.
    pub(crate) fn write_values_from<T: Copy>(&mut self, values: &[T], value: impl Fn(T) -> f64) {
        self.write_block_from(
            values,
            |v| {
                let v = value(v);
                let (hi, lo) = split_f64_to_f32_pair(v);
                // As `write_value` records it (#609).
                let (recorded, outside) = recorded_value(v, hi, lo);
                (hi, lo, recorded, outside)
            },
            &value,
            |writer, index, v| writer.write_value(index, value(v)),
        );
    }

    /// [`Self::write_pair`] of every pair of `values`, at indices from 0:
    /// the built-in slice sources' write (#692), with the same bytes and
    /// statistics.
    pub(crate) fn write_pairs_from<T: Copy>(
        &mut self,
        values: &[T],
        pair: impl Fn(T) -> (f32, f32),
    ) {
        self.write_block_from(
            values,
            |v| {
                let (hi, lo) = pair(v);
                (hi, lo, EncodedBounds::pair_value(hi, lo), false)
            },
            |_| f64::NAN,
            |writer, index, v| {
                let (hi, lo) = pair(v);
                writer.write_pair(index, hi, lo);
            },
        );
    }

    /// Write `values` at indices from 0, `encode` giving each one's pair,
    /// the value its statistics record (NaN for none) and, for a value
    /// outside f32's range, the value itself (#609). The range, lane and
    /// layout checks are made once per call, not per value; the pairs are
    /// encoded into a stack block and copied into staging once per block,
    /// and the bounds and the second-lane bits are folded over the block.
    /// A writer with an observer (the batch transaction's per-row measure)
    /// or index lanes takes `each`, the per-value write.
    fn write_block_from<T: Copy>(
        &mut self,
        values: &[T],
        encode: impl Fn(T) -> (f32, f32, f64, bool),
        original: impl Fn(T) -> f64,
        each: impl Fn(&mut Self, usize, T),
    ) {
        // Earlier per-value writes reach `dst` first, so a later write of
        // the same index wins, as it did value by value.
        self.flush();
        if self.observer.is_some() || self.index_lanes {
            for (index, &v) in values.iter().enumerate() {
                each(self, index, v);
            }
            return;
        }
        let count = values.len().min(self.len());
        if count < values.len() {
            // The per-value write refuses every index past `len()`.
            self.out_of_range.set(true);
        }
        let bytes = self.value_bytes;
        let pair = bytes == COLUMN_VALUE_BYTES;
        let mut block = [0u8; WRITE_BLOCK_VALUES * COLUMN_VALUE_BYTES];
        let (mut min, mut max, mut min_positive) =
            (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY);
        let mut lo_bits = 0u32;
        for (number, chunk) in values[..count].chunks(WRITE_BLOCK_VALUES).enumerate() {
            let first = number * WRITE_BLOCK_VALUES;
            // Folded without a branch, so the loop stays as fast as
            // without the check (#609); a block that holds a value outside
            // f32's range is searched once for the first one.
            let mut any_outside = false;
            for (k, &v) in chunk.iter().enumerate() {
                let (hi, lo, recorded, outside) = encode(v);
                any_outside |= outside;
                if pair {
                    block[k * 8..k * 8 + 4].copy_from_slice(&hi.to_le_bytes());
                    block[k * 8 + 4..k * 8 + 8].copy_from_slice(&lo.to_le_bytes());
                } else {
                    block[k * 4..k * 4 + 4].copy_from_slice(&hi.to_le_bytes());
                }
                lo_bits |= lo.to_bits();
                // `recorded` is finite or NaN; NaN leaves every bound, and
                // `+ 0.0` makes a negative zero positive, as `record_value`.
                let recorded = recorded + 0.0;
                min = min.min(recorded);
                max = max.max(recorded);
                min_positive = min_positive.min(if recorded > 0.0 {
                    recorded
                } else {
                    f64::INFINITY
                });
            }
            self.dst.write(first * bytes, &block[..chunk.len() * bytes]);
            if any_outside {
                self.mark_first_outside(first, chunk, &encode, &original);
            }
        }
        if min <= max {
            self.bounds.record_value(min);
            self.bounds.record_value(max);
            if min_positive.is_finite() {
                self.bounds.record_value(min_positive);
            }
        }
        if lo_bits != 0
            && let Some(flag) = self.second_lane_written
        {
            flag.set(true);
        }
    }

    /// Encode the block of per-value writes into `dst`'s layout, copy it
    /// once, and fold its statistics and second-lane check
    /// over it (#692).
    fn flush(&mut self) {
        let count = self.block_len;
        if count == 0 {
            return;
        }
        self.block_len = 0;
        let bytes = self.value_bytes;
        let pair = bytes == COLUMN_VALUE_BYTES;
        let mut block = [0u8; WRITE_BLOCK_VALUES * COLUMN_VALUE_BYTES];
        let mut lo_bits = 0u32;
        for (k, &[hi, lo]) in self.block_pairs[..count].iter().enumerate() {
            let first = if self.index_lanes {
                index_lane(hi, lo).to_le_bytes()
            } else {
                lo_bits |= lo.to_bits();
                hi.to_le_bytes()
            };
            let second = if self.index_lanes {
                [0; 4]
            } else {
                lo.to_le_bytes()
            };
            block[k * bytes..k * bytes + 4].copy_from_slice(&first);
            if pair {
                block[k * 8 + 4..k * 8 + 8].copy_from_slice(&second);
            }
        }
        let start = self.block_start * bytes;
        self.dst.write(start, &block[..count * bytes]);
        // `recorded` is finite or NaN; NaN leaves every bound, and `+ 0.0`
        // makes a negative zero positive, as `record_value`.
        let (mut min, mut max, mut min_positive) =
            (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY);
        for &recorded in &self.block_recorded[..count] {
            let recorded = recorded + 0.0;
            min = min.min(recorded);
            max = max.max(recorded);
            min_positive = min_positive.min(if recorded > 0.0 {
                recorded
            } else {
                f64::INFINITY
            });
        }
        if min <= max {
            self.bounds.record_value(min);
            self.bounds.record_value(max);
            if min_positive.is_finite() {
                self.bounds.record_value(min_positive);
            }
        }
        if lo_bits != 0
            && let Some(flag) = self.second_lane_written
        {
            flag.set(true);
        }
    }

    /// The statistics of the pairs written: `None` when none was finite.
    pub(crate) fn bounds(&mut self) -> Option<crate::StreamBounds> {
        self.flush();
        self.bounds.finish()
    }
}

/// The `u32` index lane of a `(hi, lo)` pair: `hi + lo` summed in f64,
/// exact for every integer up to `u32::MAX`, saturated outside that range
/// (NaN stores 0).
pub(crate) fn index_lane(hi: f32, lo: f32) -> u32 {
    (hi as f64 + lo as f64) as u32
}

/// Failure reported by a range-capable column adapter before a stream chunk is
/// published. Existing full-column adapters remain source-compatible and
/// report `Unsupported` until they implement the range method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ColumnRangeWriteError {
    Unsupported,
    InvalidRange,
    SourceFailed,
}

impl ColumnRangeWriteError {
    pub(crate) fn reason(self) -> &'static str {
        match self {
            Self::Unsupported => "source does not support range writes",
            Self::InvalidRange => "requested source range is invalid",
            Self::SourceFailed => "source failed while writing the requested range",
        }
    }
}

#[derive(Debug, Default, Clone, Copy)]
struct EncodedBounds {
    min: f64,
    max: f64,
    min_positive: Option<f64>,
    any: bool,
}

impl EncodedBounds {
    /// The value [`Self::record`] records for a pair, NaN for none.
    fn pair_value(hi: f32, lo: f32) -> f64 {
        if (hi + lo).is_finite() {
            hi as f64 + lo as f64
        } else {
            f64::NAN
        }
    }

    fn record_value(&mut self, value: f64) {
        if !value.is_finite() {
            return;
        }
        let value = if value == 0.0 { 0.0 } else { value };
        if self.any {
            self.min = self.min.min(value);
            self.max = self.max.max(value);
        } else {
            self.min = value;
            self.max = value;
            self.any = true;
        }
        if value > 0.0 && self.min_positive.is_none_or(|current| value < current) {
            self.min_positive = Some(value);
        }
    }

    fn finish(&self) -> Option<crate::StreamBounds> {
        self.any.then_some(crate::StreamBounds {
            min: self.min,
            max: self.max,
            min_positive: self.min_positive,
        })
    }
}

fn checked_source_range(
    total: usize,
    start: u64,
    len: usize,
) -> std::result::Result<std::ops::Range<usize>, ColumnRangeWriteError> {
    let start = usize::try_from(start).map_err(|_| ColumnRangeWriteError::InvalidRange)?;
    let end = start
        .checked_add(len)
        .filter(|end| *end <= total)
        .ok_or(ColumnRangeWriteError::InvalidRange)?;
    Ok(start..end)
}

/// The value the statistics record for f64 `value` written as `(hi, lo)`:
/// the value itself, or what the GPU reads when it underflows or overflows
/// f32. And whether `value` is a finite, non-zero f64 the GPU would read as
/// zero or infinite: a value outside f32's range (#609). Computed without a
/// branch.
#[inline(always)]
fn recorded_value(value: f64, hi: f32, lo: f32) -> (f64, bool) {
    let changed = (hi == 0.0) | !hi.is_finite();
    let outside = changed & value.is_finite() & (value != 0.0);
    let recorded = if changed {
        EncodedBounds::pair_value(hi, lo)
    } else {
        value
    };
    (recorded, outside)
}

/// Why an upload with a value outside f32's range is refused (#609): the
/// column, the first such index the source wrote and the value.
pub(crate) fn unrepresentable_reason(column: &str, index: usize, value: f64) -> String {
    let reads_as = if value.abs() > 1.0 {
        "infinite"
    } else {
        "zero"
    };
    format!(
        "column {column:?}: value {value:e} at index {index} is outside the f32 range the column \
         pool stores (magnitudes from about 1.4e-45 to 3.4e38) and would read as {reads_as}"
    )
}

pub fn split_f64_to_f32_pair(v: f64) -> (f32, f32) {
    let hi = v as f32;
    if !v.is_finite() || !hi.is_finite() {
        return (hi, 0.0);
    }
    let lo = (v - hi as f64) as f32;
    (hi, lo)
}

/// Adapter from any column-shaped data into the scalar figgy GPU upload path.
///
/// A source writes its values into mapped staging as `(hi, lo)` f32 pairs
/// and nothing else: the [`ColumnPairWriter`] records the column's
/// statistics (minimum, maximum, smallest positive) from those pairs while
/// they are written, so the renderer owns them and no separate pass over the
/// values is needed. Nulls encode as `f32::NAN`; null / non-numeric handling
/// is the implementor's responsibility.
pub trait ColumnSource {
    fn len(&self) -> usize;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Write every value as a `(value, 0)` f32 pair, or as a `(hi, lo)` split
    /// for a source that keeps more than f32 precision, each index in
    /// `0..len()` once.
    fn write_pairs(&self, dst: &mut ColumnPairWriter<'_>);

    /// Which lanes [`Self::write_pairs`] writes (#317). The default,
    /// [`ColumnLanes::Pair`], stores 8 bytes per value. A source that writes
    /// every value as `(value, 0)` returns [`ColumnLanes::Single`] so a
    /// resident column stages, transfers and keeps in the pool 4 bytes per
    /// value (#630); the values the GPU reads are the same. A single-lane
    /// source that writes a non-zero second lane fails its upload. Streamed
    /// and ranged uploads ignore it and store pairs.
    fn lanes(&self) -> ColumnLanes {
        ColumnLanes::Pair
    }

    /// Write `dst.len()` values beginning at the logical `start` index
    /// directly into mapped staging: one streamed chunk. The writer records
    /// that chunk's statistics.
    fn write_pair_range(
        &self,
        _start: u64,
        _dst: &mut ColumnPairWriter<'_>,
    ) -> std::result::Result<(), ColumnRangeWriteError> {
        Err(ColumnRangeWriteError::Unsupported)
    }
}

/// High-precision column upload path.
///
/// Each logical value is encoded as two f32 lanes `(hi, lo)` so shaders can
/// subtract split axis bounds before recombining. This preserves small
/// timestamp deltas around large Unix epoch values. As for
/// [`ColumnSource`], the writer records the statistics.
pub trait HiLoColumnSource {
    fn len(&self) -> usize;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Write every value as a `(hi, lo)` pair, each index in `0..len()` once.
    fn write_pairs(&self, dst: &mut ColumnPairWriter<'_>);

    /// Write `dst.len()` hi/lo values beginning at the logical `start` index
    /// directly into mapped staging: one streamed chunk.
    fn write_pair_range(
        &self,
        _start: u64,
        _dst: &mut ColumnPairWriter<'_>,
    ) -> std::result::Result<(), ColumnRangeWriteError> {
        Err(ColumnRangeWriteError::Unsupported)
    }
}

/// Borrowed range-capable source selected by registered stream encoding.
#[derive(Clone, Copy)]
pub enum StreamColumnSource<'a> {
    Scalar(&'a dyn ColumnSource),
    HiLo(&'a dyn HiLoColumnSource),
}

impl StreamColumnSource<'_> {
    pub fn len(self) -> usize {
        match self {
            Self::Scalar(source) => source.len(),
            Self::HiLo(source) => source.len(),
        }
    }

    pub fn encoding(self) -> crate::StreamEncoding {
        match self {
            Self::Scalar(_) => crate::StreamEncoding::ScalarF32,
            Self::HiLo(_) => crate::StreamEncoding::HiLoF32,
        }
    }

    pub(crate) fn write_range(
        self,
        start: u64,
        dst: &mut ColumnPairWriter<'_>,
    ) -> std::result::Result<(), ColumnRangeWriteError> {
        match self {
            Self::Scalar(source) => source.write_pair_range(start, dst),
            Self::HiLo(source) => source.write_pair_range(start, dst),
        }
    }
}

// Built-in implementations for numeric column types.

/// Write `values[start..]` through `pair`, at writer indices from 0.
fn write_range_with<T: Copy>(
    values: &[T],
    start: u64,
    dst: &mut ColumnPairWriter<'_>,
    pair: impl Fn(T) -> (f32, f32),
) -> std::result::Result<(), ColumnRangeWriteError> {
    let range = checked_source_range(values.len(), start, dst.len())?;
    dst.write_pairs_from(&values[range], pair);
    Ok(())
}

/// Write `values[start..]` as f64 values, at writer indices from 0.
fn write_value_range<T: Copy>(
    values: &[T],
    start: u64,
    dst: &mut ColumnPairWriter<'_>,
    value: impl Fn(T) -> f64,
) -> std::result::Result<(), ColumnRangeWriteError> {
    let range = checked_source_range(values.len(), start, dst.len())?;
    dst.write_values_from(&values[range], value);
    Ok(())
}

/// Write every value through `pair`.
fn write_all_with<T: Copy>(
    values: &[T],
    dst: &mut ColumnPairWriter<'_>,
    pair: impl Fn(T) -> (f32, f32),
) {
    dst.write_pairs_from(values, pair);
}

/// Write every value as an f64.
fn write_all_values<T: Copy>(
    values: &[T],
    dst: &mut ColumnPairWriter<'_>,
    value: impl Fn(T) -> f64,
) {
    dst.write_values_from(values, value);
}

/// A missing value is NaN (#107).
fn optional(value: Option<f64>) -> f64 {
    value.unwrap_or(f64::NAN)
}

// The values themselves: a slice of the host's memory, written straight into
// mapped staging and never copied on the CPU (rules 2 and 5). A
// `Vec` and a borrowed slice all upload through these, so
// `add_column("x", &xs)` takes the host's vector as it is (#265).
//
// An f64 slice writes the (hi, lo) split on both paths: it keeps about 48
// bits on the GPU, not f32's 24 (#107), and streamed windows use the same
// split (the maintainer's exception to rule 8 for upload precision).
impl ColumnSource for [f64] {
    fn len(&self) -> usize {
        <[f64]>::len(self)
    }
    fn write_pairs(&self, dst: &mut ColumnPairWriter<'_>) {
        write_all_values(self, dst, |value| value);
    }
    fn write_pair_range(
        &self,
        start: u64,
        dst: &mut ColumnPairWriter<'_>,
    ) -> std::result::Result<(), ColumnRangeWriteError> {
        write_value_range(self, start, dst, |value| value)
    }
}

impl HiLoColumnSource for [f64] {
    fn len(&self) -> usize {
        <[f64]>::len(self)
    }
    fn write_pairs(&self, dst: &mut ColumnPairWriter<'_>) {
        write_all_values(self, dst, |value| value);
    }
    fn write_pair_range(
        &self,
        start: u64,
        dst: &mut ColumnPairWriter<'_>,
    ) -> std::result::Result<(), ColumnRangeWriteError> {
        write_value_range(self, start, dst, |value| value)
    }
}

// Indices (a triangle index column, #210) and other unsigned integers: each
// value is written as the f64 `(hi, lo)` split, which holds every `u32`
// exactly, so an index column stores every index up to `u32::MAX` in its
// `u32` lane (SHADER_COMMON.md §5.14).
impl ColumnSource for [u32] {
    fn len(&self) -> usize {
        <[u32]>::len(self)
    }
    fn write_pairs(&self, dst: &mut ColumnPairWriter<'_>) {
        write_all_values(self, dst, f64::from);
    }
    fn write_pair_range(
        &self,
        start: u64,
        dst: &mut ColumnPairWriter<'_>,
    ) -> std::result::Result<(), ColumnRangeWriteError> {
        write_value_range(self, start, dst, f64::from)
    }
}

// An f32 slice writes `(value, 0)`: single lane (#317).
impl ColumnSource for [f32] {
    fn len(&self) -> usize {
        <[f32]>::len(self)
    }
    fn write_pairs(&self, dst: &mut ColumnPairWriter<'_>) {
        write_all_with(self, dst, |value| (value, 0.0));
    }
    fn lanes(&self) -> ColumnLanes {
        ColumnLanes::Single
    }
    fn write_pair_range(
        &self,
        start: u64,
        dst: &mut ColumnPairWriter<'_>,
    ) -> std::result::Result<(), ColumnRangeWriteError> {
        write_range_with(self, start, dst, |value| (value, 0.0))
    }
}

impl HiLoColumnSource for [f32] {
    fn len(&self) -> usize {
        <[f32]>::len(self)
    }
    fn write_pairs(&self, dst: &mut ColumnPairWriter<'_>) {
        write_all_with(self, dst, |value| (value, 0.0));
    }
    fn write_pair_range(
        &self,
        start: u64,
        dst: &mut ColumnPairWriter<'_>,
    ) -> std::result::Result<(), ColumnRangeWriteError> {
        write_range_with(self, start, dst, |value| (value, 0.0))
    }
}

// A missing value is NaN (#107), written with the f64 `(hi, lo)` split.
impl ColumnSource for [Option<f64>] {
    fn len(&self) -> usize {
        <[Option<f64>]>::len(self)
    }
    fn write_pairs(&self, dst: &mut ColumnPairWriter<'_>) {
        write_all_values(self, dst, optional);
    }
    fn write_pair_range(
        &self,
        start: u64,
        dst: &mut ColumnPairWriter<'_>,
    ) -> std::result::Result<(), ColumnRangeWriteError> {
        write_value_range(self, start, dst, optional)
    }
}

impl HiLoColumnSource for [Option<f64>] {
    fn len(&self) -> usize {
        <[Option<f64>]>::len(self)
    }
    fn write_pairs(&self, dst: &mut ColumnPairWriter<'_>) {
        write_all_values(self, dst, optional);
    }
    fn write_pair_range(
        &self,
        start: u64,
        dst: &mut ColumnPairWriter<'_>,
    ) -> std::result::Result<(), ColumnRangeWriteError> {
        write_value_range(self, start, dst, optional)
    }
}

/// The containers a host holds its values in, each uploading through its
/// slice: a `Vec` and a borrowed slice (#265). Arrays are left
/// out on purpose: a trait `len` on `[T; N]` would shadow the slice's `len`
/// in any scope that imports these traits.
macro_rules! slice_backed_source {
    // A `ColumnSource` container also forwards its slice's lanes (#317);
    // `HiLoColumnSource` has none.
    (ColumnSource for $($value:ty),+) => {$(
        slice_backed_source!(@one ColumnSource, $value, lanes);
    )+};
    (HiLoColumnSource for $($value:ty),+) => {$(
        slice_backed_source!(@one HiLoColumnSource, $value,);
    )+};
    (@one $trait:ident, $value:ty, $($lanes:ident)?) => {
        impl $trait for Vec<$value> {
            fn len(&self) -> usize {
                <[$value]>::len(self)
            }
            fn write_pairs(&self, dst: &mut ColumnPairWriter<'_>) {
                $trait::write_pairs(self.as_slice(), dst)
            }
            $(fn $lanes(&self) -> ColumnLanes {
                $trait::$lanes(self.as_slice())
            })?
            fn write_pair_range(
                &self,
                start: u64,
                dst: &mut ColumnPairWriter<'_>,
            ) -> std::result::Result<(), ColumnRangeWriteError> {
                $trait::write_pair_range(self.as_slice(), start, dst)
            }
        }
        impl $trait for &[$value] {
            fn len(&self) -> usize {
                <[$value]>::len(self)
            }
            fn write_pairs(&self, dst: &mut ColumnPairWriter<'_>) {
                $trait::write_pairs(*self, dst)
            }
            $(fn $lanes(&self) -> ColumnLanes {
                $trait::$lanes(*self)
            })?
            fn write_pair_range(
                &self,
                start: u64,
                dst: &mut ColumnPairWriter<'_>,
            ) -> std::result::Result<(), ColumnRangeWriteError> {
                $trait::write_pair_range(*self, start, dst)
            }
        }
    };
}

slice_backed_source!(ColumnSource for f64, f32, u32, Option<f64>);
slice_backed_source!(HiLoColumnSource for f64, f32, Option<f64>);

/// The borrowed values of a converted legacy document
/// (`Config::from_categorical`'s uploads): written straight from the
/// document into the staging pairs, as `(hi, lo)` so the document's f64
/// values keep their precision. A missing value uploads NaN. A box plot's
/// record and outlier uploads are not one column and hold no values here:
/// they upload through their [`BoxColumn`](::model::bounded_sources::BoxColumn)
/// adapters.
impl ColumnSource for ::model::bounded_sources::UploadValues<'_> {
    fn len(&self) -> usize {
        ::model::bounded_sources::UploadValues::len(self)
    }
    fn write_pairs(&self, dst: &mut ColumnPairWriter<'_>) {
        for index in 0..ColumnSource::len(self) {
            dst.write_value(index, self.value(index));
        }
    }
}

/// One column of a converted box plot document (`Config::from_boxplot`'s
/// record fields, outlier values and offsets): every value is computed from
/// the borrowed summaries while it is written into the staging pairs, as
/// `(hi, lo)` so the document's f64 values keep their precision and every
/// offset reaches the pool's `u32` index lanes exactly. A missing box writes
/// NaN.
impl ColumnSource for ::model::bounded_sources::BoxColumn<'_> {
    fn len(&self) -> usize {
        ::model::bounded_sources::BoxColumn::len(self)
    }
    fn write_pairs(&self, dst: &mut ColumnPairWriter<'_>) {
        self.for_each(|index, value| dst.write_value(index, value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Bounds = Option<crate::StreamBounds>;

    fn upload(
        len: usize,
        write: impl FnOnce(&mut ColumnPairWriter<'_>),
    ) -> (Vec<(f32, f32)>, Bounds) {
        let mut bytes = vec![0; len * COLUMN_VALUE_BYTES];
        let out_of_range = std::cell::Cell::new(false);
        let bounds = {
            let mut writer = ColumnPairWriter::from_bytes_for_test(&mut bytes, &out_of_range);
            write(&mut writer);
            writer.bounds()
        };
        (decode_pairs(&bytes), bounds)
    }

    fn scalar_upload(source: &dyn ColumnSource) -> (Vec<(f32, f32)>, Bounds) {
        upload(source.len(), |dst| source.write_pairs(dst))
    }

    fn hilo_upload(source: &dyn HiLoColumnSource) -> (Vec<(f32, f32)>, Bounds) {
        upload(source.len(), |dst| source.write_pairs(dst))
    }

    fn decode_pairs(bytes: &[u8]) -> Vec<(f32, f32)> {
        bytes
            .chunks_exact(COLUMN_VALUE_BYTES)
            .map(|pair| {
                (
                    f32::from_le_bytes(pair[..4].try_into().unwrap()),
                    f32::from_le_bytes(pair[4..].try_into().unwrap()),
                )
            })
            .collect()
    }

    // A `Vec` and a borrowed slice upload the same pairs and
    // statistics through both traits, whole and by range (#265).
    #[test]
    fn vecs_and_slices_upload_as_their_column_does() {
        let values = vec![1e9f64 + 0.25, -2.5, f64::NAN, 4.0];
        let column = values.clone();
        let slice: &[f64] = &values;
        let expected = scalar_upload(&column);
        assert_eq!(
            format!("{:?}", scalar_upload(&values)),
            format!("{expected:?}")
        );
        assert_eq!(
            format!("{:?}", scalar_upload(&slice)),
            format!("{expected:?}")
        );
        let expected = hilo_upload(&column);
        assert_eq!(
            format!("{:?}", hilo_upload(&values)),
            format!("{expected:?}")
        );
        assert_eq!(
            format!("{:?}", hilo_upload(&slice)),
            format!("{expected:?}")
        );
        let range =
            |source: &dyn ColumnSource| upload(2, |dst| source.write_pair_range(1, dst).unwrap());
        let expected = range(&column);
        assert_eq!(format!("{:?}", range(&values)), format!("{expected:?}"));
        assert_eq!(format!("{:?}", range(&slice)), format!("{expected:?}"));

        let narrow = vec![0.5f32, 1.5];
        let narrow_column = narrow.clone();
        assert_eq!(scalar_upload(&narrow), scalar_upload(&narrow_column));
        assert_eq!(hilo_upload(&narrow.as_slice()), hilo_upload(&narrow_column));
        let gaps = vec![Some(1.5), None];
        assert_eq!(
            format!("{:?}", hilo_upload(&gaps)),
            format!("{:?}", hilo_upload(&gaps.clone()))
        );
        let indices = vec![0u32, u32::MAX];
        assert_eq!(scalar_upload(&indices), scalar_upload(&indices.clone()));
    }

    #[test]
    fn built_in_sources_write_requested_ranges_without_full_column_buffers() {
        let source = vec![1.0f64, 2.25, 3.5, 4.75, 6.0];
        let (scalar_pairs, scalar_bounds) = upload(2, |dst| {
            <Vec<f64> as ColumnSource>::write_pair_range(&source, 2, dst).unwrap()
        });
        assert_eq!(scalar_pairs, vec![(3.5, 0.0), (4.75, 0.0)]);
        assert_eq!(
            scalar_bounds,
            Some(crate::StreamBounds {
                min: 3.5,
                max: 4.75,
                min_positive: Some(3.5),
            })
        );

        let (pairs, hilo_bounds) = upload(2, |dst| {
            <Vec<f64> as HiLoColumnSource>::write_pair_range(&source, 1, dst).unwrap()
        });
        assert_eq!(pairs.len(), 2);
        assert_eq!(pairs[0].0 as f64 + pairs[0].1 as f64, 2.25);
        assert_eq!(pairs[1].0 as f64 + pairs[1].1 as f64, 3.5);
        assert_eq!(
            hilo_bounds,
            Some(crate::StreamBounds {
                min: 2.25,
                max: 3.5,
                min_positive: Some(2.25),
            })
        );
    }

    #[test]
    fn pair_writer_reports_logical_length_and_checks_bounds() {
        let mut bytes = [0; 2 * COLUMN_VALUE_BYTES];
        let out_of_range = std::cell::Cell::new(false);
        {
            let mut writer = ColumnPairWriter::from_bytes_for_test(&mut bytes, &out_of_range);
            assert_eq!(writer.len(), 2);
            assert!(!writer.is_empty());
            writer.write_pair(1, 3.5, -0.25);
        }
        assert_eq!(decode_pairs(&bytes)[1], (3.5, -0.25));
        assert!(!out_of_range.get());

        let mut empty = [];
        assert!(ColumnPairWriter::from_bytes_for_test(&mut empty, &out_of_range).is_empty());
    }

    #[test]
    fn pair_writer_rejects_out_of_bounds_writes() {
        let mut bytes = [7; COLUMN_VALUE_BYTES + 3];
        let out_of_range = std::cell::Cell::new(false);
        let mut writer = ColumnPairWriter::from_bytes_for_test(&mut bytes, &out_of_range);
        assert_eq!(writer.len(), 1);
        writer.write_pair(1, 0.0, 0.0);
        drop(writer);
        assert!(out_of_range.get());
        assert_eq!(bytes, [7; COLUMN_VALUE_BYTES + 3]);
    }

    #[test]
    fn pair_writer_records_statistics_of_the_pairs_written() {
        // Non-finite and out-of-range writes leave the statistics alone; a
        // negative zero counts as zero; the smallest positive is tracked.
        let out_of_range = std::cell::Cell::new(false);
        let mut bytes = [0; 5 * COLUMN_VALUE_BYTES];
        let mut writer = ColumnPairWriter::from_bytes_for_test(&mut bytes, &out_of_range);
        assert_eq!(writer.bounds(), None);
        writer.write_pair(0, f32::NAN, 0.0);
        writer.write_pair(1, f32::INFINITY, 0.0);
        assert_eq!(writer.bounds(), None);
        writer.write_pair(2, -0.0, 0.0);
        writer.write_pair(3, 4.0, 0.5);
        writer.write_pair(4, -2.0, 0.0);
        writer.write_pair(9, 100.0, 0.0);
        assert_eq!(
            writer.bounds(),
            Some(crate::StreamBounds {
                min: -2.0,
                max: 4.5,
                min_positive: Some(4.5),
            })
        );
        assert!(out_of_range.get());
    }

    #[test]
    fn built_in_scalar_stats_follow_recorded_f32_values() {
        // The smallest subnormal is the smallest magnitude f32 holds: it is
        // kept, and so is f32's largest value (#609).
        let min_subnormal = f32::from_bits(1);
        let source = vec![min_subnormal as f64, f32::MAX as f64, 0.0];
        let (pairs, bounds) = scalar_upload(&source);

        assert_eq!(pairs[0], (min_subnormal, 0.0));
        assert_eq!(pairs[1], (f32::MAX, 0.0));
        let bounds = bounds.unwrap();
        assert_eq!(bounds.min_positive, Some(min_subnormal as f64));
        assert_eq!((bounds.min, bounds.max), (0.0, f32::MAX as f64));
    }

    /// The first value outside f32's range a write recorded (#609), by the
    /// block write, the per-value write and the observed per-value write.
    fn outside(values: &[f64]) -> [Option<(usize, f64)>; 3] {
        let run = |write: &dyn Fn(&mut ColumnPairWriter<'_>), observed: bool| {
            let mut bytes = vec![0; values.len() * COLUMN_VALUE_BYTES];
            let out_of_range = std::cell::Cell::new(false);
            let mut observer = |_: usize, _: f32, _: f32| {};
            let mut writer = if observed {
                ColumnPairWriter::new_observed(
                    wgpu::WriteOnly::from_mut(bytes.as_mut_slice()),
                    &out_of_range,
                    &mut observer,
                )
            } else {
                ColumnPairWriter::from_bytes_for_test(&mut bytes, &out_of_range)
            };
            write(&mut writer);
            assert!(!out_of_range.get());
            writer.unrepresentable()
        };
        [
            run(&|dst| ColumnSource::write_pairs(values, dst), false),
            run(
                &|dst| {
                    for (index, &value) in values.iter().enumerate() {
                        dst.write_value(index, value);
                    }
                },
                false,
            ),
            run(&|dst| ColumnSource::write_pairs(values, dst), true),
        ]
    }

    // A finite value that f32 reads as infinite or zero is reported with
    // its index, the first one written (#609); the block write finds it in
    // a later block too.
    #[test]
    fn values_outside_f32_are_reported_with_their_index() {
        for value in [1e300, -1e300, 1e-300, -1e-300, f64::MAX, f64::from_bits(1)] {
            let mut values = vec![1.0; 2 * WRITE_BLOCK_VALUES + 7];
            values[WRITE_BLOCK_VALUES + 3] = value;
            values[2 * WRITE_BLOCK_VALUES + 1] = 1e300;
            assert_eq!(
                outside(&values),
                [Some((WRITE_BLOCK_VALUES + 3, value)); 3],
                "{value:e}"
            );
        }
        let optional = [Some(1.0), None, Some(1e-300)];
        let (_, bounds) = scalar_upload(&optional.as_slice());
        assert!(bounds.is_some());
        let mut bytes = vec![0; optional.len() * COLUMN_VALUE_BYTES];
        let out_of_range = std::cell::Cell::new(false);
        let mut writer = ColumnPairWriter::from_bytes_for_test(&mut bytes, &out_of_range);
        ColumnSource::write_pairs(optional.as_slice(), &mut writer);
        assert_eq!(writer.unrepresentable(), Some((2, 1e-300)));
    }

    // Values at f32's edges, zeros, NaN and the infinities are held: NaN
    // and the infinities keep their meaning as gaps (#609).
    #[test]
    fn values_inside_f32_and_gaps_are_not_reported() {
        let values = [
            f32::MAX as f64,
            -(f32::MAX as f64),
            f32::MIN_POSITIVE as f64,
            f32::from_bits(1) as f64,
            -(f32::from_bits(1) as f64),
            0.0,
            -0.0,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            1e38,
            1e-38,
        ];
        assert_eq!(outside(&values), [None; 3]);
        let (pairs, _) = hilo_upload(&values.as_slice());
        let expected: Vec<_> = values.iter().map(|&v| split_f64_to_f32_pair(v)).collect();
        assert_eq!(format!("{pairs:?}"), format!("{expected:?}"));
        assert_eq!(pairs[0], (f32::MAX, 0.0));
        assert_eq!(pairs[2], (f32::MIN_POSITIVE, 0.0));
    }

    #[test]
    fn built_in_hilo_stats_and_precision_use_recorded_pairs() {
        let cancellation = 16_777_215.5_f64;
        let epoch_a = 1_700_000_000_000.125_f64;
        let epoch_b = epoch_a + 0.75;
        let source = vec![cancellation, epoch_a, epoch_b];
        let (pairs, bounds) = hilo_upload(&source);
        let (cancel_hi, cancel_lo) = split_f64_to_f32_pair(cancellation);

        assert_eq!(pairs[0], (cancel_hi, cancel_lo));
        // The statistics are the written f64 values themselves.
        let bounds = bounds.unwrap();
        assert_eq!(bounds.min_positive, Some(cancellation));
        assert_eq!((bounds.min, bounds.max), (cancellation, epoch_b));
        let epoch_delta = (pairs[2].0 - pairs[1].0) + (pairs[2].1 - pairs[1].1);
        assert!((epoch_delta as f64 - 0.75).abs() < 1.0e-3);
    }

    /// An f64 written by value keeps its exact value in the statistics,
    /// where the sum of its split is a few ulps off (0.3 would fit an axis
    /// to 0.2999999999999998); one the GPU reads as zero is recorded as 0.
    #[test]
    fn written_f64_values_keep_their_exact_statistics() {
        let (hi, lo) = split_f64_to_f32_pair(0.3);
        assert_ne!(
            hi as f64 + lo as f64,
            0.3,
            "the probe needs an inexact split"
        );
        let (_, bounds) = upload(3, |dst| {
            dst.write_value(0, 0.3);
            dst.write_value(1, 0.9);
            dst.write_value(2, f64::from_bits(1));
        });
        assert_eq!(
            bounds,
            Some(crate::StreamBounds {
                min: 0.0,
                max: 0.9,
                min_positive: Some(0.3),
            })
        );
    }

    #[test]
    fn optional_columns_leave_missing_values_out_of_the_statistics() {
        let source = vec![None, Some(-3.0), None, Some(7.0)];
        let (pairs, bounds) = scalar_upload(&source);
        assert!(pairs[0].0.is_nan() && pairs[2].0.is_nan());
        assert_eq!(
            bounds,
            Some(crate::StreamBounds {
                min: -3.0,
                max: 7.0,
                min_positive: Some(7.0),
            })
        );
        let all_missing: Vec<Option<f64>> = vec![None, None];
        assert_eq!(scalar_upload(&all_missing).1, None);
    }

    #[test]
    fn split_pair_preserves_small_delta_near_large_epoch() {
        let a = 1_700_000_000_000.125_f64;
        let b = a + 0.75;
        let direct = (b as f32) - (a as f32);
        let (a_hi, a_lo) = split_f64_to_f32_pair(a);
        let (b_hi, b_lo) = split_f64_to_f32_pair(b);
        let split_delta = (b_hi - a_hi) + (b_lo - a_lo);

        assert_eq!(direct, 0.0);
        assert!((split_delta as f64 - 0.75).abs() < 1.0e-3);
    }

    /// #692: the per-value writes go through the writer's block, which
    /// reaches staging when a run of consecutive indices ends, the block
    /// fills or the writer is dropped. Whatever the order (runs, gaps,
    /// backward jumps, repeated indices, writes past the end), every index
    /// holds the last pair written to it, in the pair and the compact
    /// layouts and as index lanes, and the second-lane and out-of-range
    /// flags are as each write sets them (a pair with a non-zero second
    /// lane breaks the single-lane contract; index lanes are never held to
    /// it).
    #[test]
    fn per_value_writes_land_in_any_order_through_the_block() {
        let len = 3 * WRITE_BLOCK_VALUES + 17;
        // Indices in runs of several lengths, backward jumps and repeats.
        let mut order: Vec<usize> = (0..len).collect();
        order.reverse();
        order.extend(WRITE_BLOCK_VALUES - 3..2 * WRITE_BLOCK_VALUES + 5);
        order.extend((0..len).step_by(7));
        order.extend(0..len);
        order.extend([5, 5, 4, len - 1, 0]);
        let pair = |k: usize| (k as f32 * 0.5 - 7.0, (k % 3) as f32 * 1e-9);
        for (compact, index_lanes) in [(false, false), (true, false), (false, true)] {
            let per = if compact {
                COLUMN_SINGLE_LANE_BYTES
            } else {
                COLUMN_VALUE_BYTES
            };
            let mut bytes = vec![0xAB; len * per];
            let out_of_range = std::cell::Cell::new(false);
            let second_lane = std::cell::Cell::new(false);
            let mut expected = vec![0xABu8; len * per];
            {
                let mut writer = ColumnPairWriter::from_bytes_for_test(&mut bytes, &out_of_range)
                    .with_index_lanes(index_lanes)
                    .with_single_lane(compact, (!index_lanes).then_some(&second_lane));
                for (k, &index) in order.iter().enumerate() {
                    let (hi, lo) = pair(k);
                    writer.write_pair(index, hi, lo);
                    let at = index * per;
                    if index_lanes {
                        expected[at..at + 4].copy_from_slice(&index_lane(hi, lo).to_le_bytes());
                        expected[at + 4..at + 8].copy_from_slice(&[0; 4]);
                    } else {
                        expected[at..at + 4].copy_from_slice(&hi.to_le_bytes());
                        if !compact {
                            expected[at + 4..at + 8].copy_from_slice(&lo.to_le_bytes());
                        }
                    }
                }
                assert!(!out_of_range.get());
                writer.write_pair(len, 1.0, 0.0);
                assert!(
                    out_of_range.get(),
                    "a write past the end is refused at once"
                );
            }
            assert_eq!(
                bytes, expected,
                "compact {compact}, index lanes {index_lanes}"
            );
            assert_eq!(
                second_lane.get(),
                !index_lanes,
                "compact {compact}, index lanes {index_lanes}: second lane"
            );
        }
    }

    /// The bulk write of the built-in slice sources (#692) writes the same
    /// bytes, statistics, second-lane and out-of-range flags as the
    /// per-value write, for f64 values and f32 pairs, in the pair and the
    /// compact single-lane layouts, across several blocks.
    #[test]
    fn the_bulk_write_matches_the_per_value_write() {
        struct Outcome {
            bytes: Vec<u8>,
            bounds: Bounds,
            second_lane: bool,
            out_of_range: bool,
        }
        fn run(
            len: usize,
            compact: bool,
            write: impl FnOnce(&mut ColumnPairWriter<'_>),
        ) -> Outcome {
            let bytes_per = if compact {
                COLUMN_SINGLE_LANE_BYTES
            } else {
                COLUMN_VALUE_BYTES
            };
            let mut bytes = vec![0xAB; len * bytes_per];
            let out_of_range = std::cell::Cell::new(false);
            let second_lane = std::cell::Cell::new(false);
            let bounds = {
                let mut writer = ColumnPairWriter::from_bytes_for_test(&mut bytes, &out_of_range)
                    .with_single_lane(compact, Some(&second_lane));
                write(&mut writer);
                writer.bounds()
            };
            Outcome {
                bytes,
                bounds,
                second_lane: second_lane.get(),
                out_of_range: out_of_range.get(),
            }
        }
        fn same(a: &Outcome, b: &Outcome, what: &str) {
            assert_eq!(a.bytes, b.bytes, "{what}: bytes");
            assert_eq!(
                a.bounds.map(|b| (
                    b.min.to_bits(),
                    b.max.to_bits(),
                    b.min_positive.map(f64::to_bits)
                )),
                b.bounds.map(|b| (
                    b.min.to_bits(),
                    b.max.to_bits(),
                    b.min_positive.map(f64::to_bits)
                )),
                "{what}: bounds"
            );
            assert_eq!(a.second_lane, b.second_lane, "{what}: second lane");
            assert_eq!(a.out_of_range, b.out_of_range, "{what}: out of range");
        }
        let specials = [
            0.0,
            -0.0,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            1.0e-50,
            -1.0e-50,
            f64::MIN_POSITIVE,
            1.0e300,
            -1.0e300,
            0.3,
            -7.25,
            1.0e9 + 0.123,
        ];
        let mut s = 7u64;
        let noise: Vec<f64> = (0..1500)
            .map(|i| {
                s = s
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                if i % 97 == 5 {
                    specials[i % specials.len()]
                } else {
                    ((s >> 11) as f64 / (1u64 << 53) as f64 - 0.4) * 1.0e4
                }
            })
            .collect();
        let ramp: Vec<f64> = (0..1500).map(|i| 3.0 + 0.25 * i as f64).collect();
        let positive: Vec<f64> = noise.iter().map(|v| v.abs() + 1.0).collect();
        for values in [&noise, &ramp, &positive, &specials.to_vec()] {
            for compact in [false, true] {
                for len in [values.len(), values.len() - 1] {
                    let what = format!("{} values, compact {compact}, len {len}", values.len());
                    let bulk = run(len, compact, |w| w.write_values_from(values, |v| v));
                    let each = run(len, compact, |w| {
                        for (i, &v) in values.iter().enumerate() {
                            w.write_value(i, v);
                        }
                    });
                    same(&bulk, &each, &what);
                    let pair = |v: f64| (v as f32, if v > 0.0 { 0.0 } else { 1.0e-3 });
                    let bulk = run(len, compact, |w| w.write_pairs_from(values, pair));
                    let each = run(len, compact, |w| {
                        for (i, &v) in values.iter().enumerate() {
                            let (hi, lo) = pair(v);
                            w.write_pair(i, hi, lo);
                        }
                    });
                    same(&bulk, &each, &format!("pairs, {what}"));
                }
            }
        }
    }
}

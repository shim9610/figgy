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
/// Bytes one value takes in compact single-lane staging (#317): the first
/// lane only. The pool still stores [`COLUMN_VALUE_BYTES`] per value; the
/// upload expands the compact values on the GPU.
pub(crate) const COLUMN_SINGLE_LANE_BYTES: usize = std::mem::size_of::<f32>();

/// Values the writer encodes into its stack block before one copy into
/// staging (#692), for the per-value writes and the built-in slice sources'
/// bulk write alike: a batching parameter, not a limit; every value is
/// written.
const WRITE_BLOCK_VALUES: usize = 512;

/// Which lanes of the pool's `(hi, lo)` pair a [`ColumnSource`] writes
/// (#317). The pool stores every value as the pair either way; the lanes
/// only decide how much the resident upload stages and transfers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnLanes {
    /// Every value is written as `(value, 0)`: an f32 source. The resident
    /// upload stages and transfers the first lane only, 4 bytes per value,
    /// and the GPU writes the zero second lane. A single-lane source that
    /// writes a non-zero second lane fails its upload with an error.
    Single,
    /// Values are written as `(hi, lo)` splits: an f64 source, or any source
    /// that does not declare otherwise. Staged at 8 bytes per value.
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
    dst: wgpu::WriteOnly<'a, [u8]>,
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
    /// The statistics of the pairs written so far.
    bounds: EncodedBounds,
    /// The column's uniform step, measured as the pairs are written (#134).
    step: Option<&'a mut UniformStep>,
    /// `dst`'s length in values, counted once.
    len: usize,
    /// The per-value writes not yet in `dst` (#692): a run of consecutive
    /// indices from `block_start`, each pair as written and the value its
    /// statistics record (NaN for none). A write only stores here; a write
    /// that does not continue the run, a full block and the end of the
    /// write ([`Self::flush`]) encode the run into `dst`'s layout, copy it
    /// once, and fold its statistics, uniform step and second-lane check
    /// over the block, so no check or update is made per value.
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

impl<'a> ColumnPairWriter<'a> {
    /// A writer over `dst`. `len()` counts complete pairs only, so a write
    /// never reaches past `dst`; a write outside `0..len()` sets
    /// `out_of_range`, which the caller checks after the source returns.
    pub(crate) fn new(
        dst: wgpu::WriteOnly<'a, [u8]>,
        out_of_range: &'a std::cell::Cell<bool>,
    ) -> Self {
        Self {
            dst,
            observer: None,
            index_lanes: false,
            value_bytes: COLUMN_VALUE_BYTES,
            second_lane_written: None,
            out_of_range,
            bounds: EncodedBounds::default(),
            step: None,
            len: 0,
            block_pairs: [[0.0; 2]; WRITE_BLOCK_VALUES],
            block_recorded: [0.0; WRITE_BLOCK_VALUES],
            block_start: 0,
            block_len: 0,
        }
        .counted()
    }

    /// Measure the uniform step of the pairs written into `step` (#134).
    pub(crate) fn with_uniform_step(mut self, step: &'a mut UniformStep) -> Self {
        self.step = Some(step);
        self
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
        dst: wgpu::WriteOnly<'a, [u8]>,
        out_of_range: &'a std::cell::Cell<bool>,
        observer: &'a mut dyn FnMut(usize, f32, f32),
    ) -> Self {
        let mut writer = Self::new(dst, out_of_range);
        writer.observer = Some(observer);
        writer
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
    /// rather than the few-ulp-off sum of its split; a value the GPU reads
    /// as zero (below f32 range) or as infinite (past it) is recorded as
    /// the GPU reads it.
    #[inline]
    pub fn write_value(&mut self, index: usize, value: f64) {
        let (hi, lo) = split_f64_to_f32_pair(value);
        // The value itself, or what the GPU reads when it underflows or
        // overflows f32.
        let recorded = if hi == 0.0 || !hi.is_finite() {
            EncodedBounds::pair_value(hi, lo)
        } else {
            value
        };
        self.store(index, hi, lo, recorded);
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
                // As `write_value` records it: the value itself, or what the
                // GPU reads when it underflows or overflows f32.
                let recorded = if hi == 0.0 || !hi.is_finite() {
                    EncodedBounds::pair_value(hi, lo)
                } else {
                    v
                };
                (hi, lo, recorded)
            },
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
                (hi, lo, EncodedBounds::pair_value(hi, lo))
            },
            |writer, index, v| {
                let (hi, lo) = pair(v);
                writer.write_pair(index, hi, lo);
            },
        );
    }

    /// Write `values` at indices from 0, `encode` giving each one's pair and
    /// the value its statistics record (NaN for none). The range, lane and
    /// layout checks are made once per call, not per value; the pairs are
    /// encoded into a stack block and copied into staging once per block,
    /// and the bounds and the second-lane bits are folded over the block.
    /// A writer with an observer (the batch transaction's per-row measure)
    /// or index lanes takes `each`, the per-value write.
    fn write_block_from<T: Copy>(
        &mut self,
        values: &[T],
        encode: impl Fn(T) -> (f32, f32, f64),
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
        let mut folded = BlockFold::new();
        for (number, chunk) in values[..count].chunks(WRITE_BLOCK_VALUES).enumerate() {
            let first = number * WRITE_BLOCK_VALUES;
            self.write_block(first, chunk.len(), &mut folded, |k| encode(chunk[k]));
        }
        self.fold(folded);
    }

    /// Encode the block of per-value writes into `dst`'s layout, copy it
    /// once, and fold its statistics, uniform step and second-lane check
    /// over it (#692).
    fn flush(&mut self) {
        let count = self.block_len;
        if count == 0 {
            return;
        }
        self.block_len = 0;
        let pairs = self.block_pairs;
        let recorded = self.block_recorded;
        let mut folded = BlockFold::new();
        self.write_block(self.block_start, count, &mut folded, |k| {
            let [hi, lo] = pairs[k];
            (hi, lo, recorded[k])
        });
        self.fold(folded);
    }

    /// Write `count` values at `first` in one pass (#692): `value(k)` gives
    /// the `k`th pair and the value its statistics record (NaN for none).
    /// The same loop encodes the block in `dst`'s layout, folds the bounds
    /// and the second-lane bits into `folded`, and checks the uniform step
    /// with no branch per value; the block then takes one copy into `dst`.
    #[inline(always)]
    fn write_block(
        &mut self,
        first: usize,
        count: usize,
        folded: &mut BlockFold,
        value: impl Fn(usize) -> (f32, f32, f64),
    ) {
        let run = self.step.as_deref_mut().and_then(|step| {
            step.begin_run(first, count, |k| {
                let (hi, lo, _) = value(k);
                hi as f64 + lo as f64
            })
        });
        let mut block = [0u8; WRITE_BLOCK_VALUES * COLUMN_VALUE_BYTES];
        let bytes = self.value_bytes;
        match run {
            Some(mut run) => {
                self.encode_block::<true>(&mut block, count, folded, &mut run, &value);
                if let Some(step) = self.step.as_deref_mut() {
                    step.end_run(run, count);
                }
            }
            None => {
                let mut idle = StepRun::IDLE;
                self.encode_block::<false>(&mut block, count, folded, &mut idle, &value);
            }
        }
        let start = first * bytes;
        self.dst
            .slice(start..start + count * bytes)
            .copy_from_slice(&block[..count * bytes]);
    }

    /// The fused loop of [`Self::write_block`]; `STEP` checks the uniform
    /// step from `run.lead` on.
    #[inline(always)]
    fn encode_block<const STEP: bool>(
        &self,
        block: &mut [u8; WRITE_BLOCK_VALUES * COLUMN_VALUE_BYTES],
        count: usize,
        folded: &mut BlockFold,
        run: &mut StepRun,
        value: &impl Fn(usize) -> (f32, f32, f64),
    ) {
        let bytes = self.value_bytes;
        let pair = bytes == COLUMN_VALUE_BYTES;
        let index_lanes = self.index_lanes;
        let (mut min, mut max, mut min_positive) = (folded.min, folded.max, folded.min_positive);
        let mut lo_bits = folded.lo_bits;
        let (mut prev, mut bad) = (run.prev, run.bad);
        for k in 0..count {
            let (hi, lo, recorded) = value(k);
            let (first, second) = if index_lanes {
                (index_lane(hi, lo).to_le_bytes(), [0; 4])
            } else {
                lo_bits |= lo.to_bits();
                (hi.to_le_bytes(), lo.to_le_bytes())
            };
            block[k * bytes..k * bytes + 4].copy_from_slice(&first);
            if pair {
                block[k * 8 + 4..k * 8 + 8].copy_from_slice(&second);
            }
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
            if STEP {
                let sum = hi as f64 + lo as f64;
                bad |= (k >= run.lead)
                    & (!sum.is_finite() | (((sum - prev) - run.step).abs() > run.tolerance));
                prev = sum;
            }
        }
        (folded.min, folded.max, folded.min_positive) = (min, max, min_positive);
        folded.lo_bits = lo_bits;
        (run.prev, run.bad) = (prev, bad);
    }

    /// Record what [`Self::write_block`] folded: the bounds and the
    /// single-lane contract's flag.
    fn fold(&mut self, folded: BlockFold) {
        if folded.min <= folded.max {
            self.bounds.record_value(folded.min);
            self.bounds.record_value(folded.max);
            if folded.min_positive.is_finite() {
                self.bounds.record_value(folded.min_positive);
            }
        }
        if folded.lo_bits != 0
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

/// What a block write folds over its values (#692): the bounds of the
/// recorded values and the OR of the second-lane bits.
struct BlockFold {
    min: f64,
    max: f64,
    min_positive: f64,
    lo_bits: u32,
}

impl BlockFold {
    fn new() -> Self {
        Self {
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
            min_positive: f64::INFINITY,
            lo_bits: 0,
        }
    }
}

/// A uniform step check over one block (#692): from value `lead` on, each
/// value's difference from the one before is held to `step` within
/// `tolerance`; `bad` collects any miss.
struct StepRun {
    lead: usize,
    prev: f64,
    step: f64,
    tolerance: f64,
    bad: bool,
}

impl StepRun {
    /// No check: the loop that takes it does not read it.
    const IDLE: Self = Self {
        lead: 0,
        prev: 0.0,
        step: 0.0,
        tolerance: 0.0,
        bad: false,
    };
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

/// The uniform step of a column's values, measured while they are written
/// (#134): `Some(step)` when at least two values were written in index
/// order, every one finite, and every consecutive difference equals the
/// first within 1e-6 relative; `None` otherwise, including a zero step. A
/// hexagonal grid's coordinate columns are held to it at registration; the
/// pool keeps the one scalar, never the values (rule 2).
#[derive(Debug, Clone, Copy)]
pub(crate) struct UniformStep {
    next: usize,
    prev: f64,
    step: f64,
    count: usize,
    uniform: bool,
}

impl UniformStep {
    pub(crate) fn new() -> Self {
        Self {
            next: 0,
            prev: 0.0,
            step: 0.0,
            count: 0,
            uniform: true,
        }
    }

    pub(crate) fn record(&mut self, index: usize, hi: f32, lo: f32) {
        self.record_value(index, hi as f64 + lo as f64);
    }

    /// Start checking a run of `count` values from `start` (#692), `sum(k)`
    /// giving the `k`th value as `hi + lo` summed in f64: the leading values
    /// that set the step are recorded one by one, and the rest are left to
    /// the caller's loop, which [`Self::end_run`] closes. `None` when the
    /// column is already not uniform or nothing is left to check.
    #[inline]
    fn begin_run(
        &mut self,
        start: usize,
        count: usize,
        sum: impl Fn(usize) -> f64,
    ) -> Option<StepRun> {
        if !self.uniform {
            return None;
        }
        let mut lead = 0;
        while self.uniform && self.count < 2 && lead < count {
            self.record_value(start + lead, sum(lead));
            lead += 1;
        }
        if !self.uniform || lead == count {
            return None;
        }
        if start + lead != self.next {
            self.uniform = false;
            return None;
        }
        Some(StepRun {
            lead,
            prev: self.prev,
            step: self.step,
            tolerance: 1e-6 * self.step.abs(),
            bad: false,
        })
    }

    /// Close a run of `count` values that [`Self::begin_run`] started.
    #[inline]
    fn end_run(&mut self, run: StepRun, count: usize) {
        if run.bad {
            self.uniform = false;
            return;
        }
        let checked = count - run.lead;
        self.prev = run.prev;
        self.count += checked;
        self.next += checked;
    }

    /// [`Self::record`] of a run of values from `start`, each `hi + lo`
    /// summed in f64, with the same result.
    #[cfg(test)]
    pub(crate) fn record_run(&mut self, start: usize, values: &[f64]) {
        let Some(mut run) = self.begin_run(start, values.len(), |k| values[k]) else {
            return;
        };
        for (k, &value) in values.iter().enumerate() {
            run.bad |= (k >= run.lead)
                & (!value.is_finite() | (((value - run.prev) - run.step).abs() > run.tolerance));
            run.prev = value;
        }
        self.end_run(run, values.len());
    }

    /// [`Self::record`] of a value already summed.
    fn record_value(&mut self, index: usize, value: f64) {
        if !self.uniform {
            return;
        }
        if index != self.next || !value.is_finite() {
            self.uniform = false;
            return;
        }
        match self.count {
            0 => {}
            1 => {
                self.step = value - self.prev;
                if self.step == 0.0 || !self.step.is_finite() {
                    self.uniform = false;
                }
            }
            _ => {
                let step = value - self.prev;
                if (step - self.step).abs() > 1e-6 * self.step.abs() {
                    self.uniform = false;
                }
            }
        }
        self.prev = value;
        self.count += 1;
        self.next += 1;
    }

    pub(crate) fn finish(self) -> Option<f64> {
        (self.uniform && self.count >= 2).then_some(self.step)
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
    /// [`ColumnLanes::Pair`], stages 8 bytes per value. A source that writes
    /// every value as `(value, 0)` returns [`ColumnLanes::Single`] so the
    /// resident upload stages and transfers 4 bytes per value; the pool's
    /// layout and the values the GPU reads are the same. A single-lane
    /// source that writes a non-zero second lane fails its upload. Streamed
    /// uploads ignore it.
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
        let min_subnormal = f32::from_bits(1);
        let source = vec![f64::from_bits(1), f64::MAX, min_subnormal as f64];
        let (pairs, bounds) = scalar_upload(&source);

        assert_eq!(pairs[0], (0.0, 0.0));
        assert_eq!(pairs[1], (f32::INFINITY, 0.0));
        // The value the GPU reads: a magnitude below f32 range is 0 there,
        // and a value past it is infinite and left out.
        let bounds = bounds.unwrap();
        assert_eq!(bounds.min_positive, Some(min_subnormal as f64));
        assert_eq!((bounds.min, bounds.max), (0.0, min_subnormal as f64));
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

    /// The bulk write of the built-in slice sources (#692) writes the same
    /// bytes, statistics, uniform step, second-lane and out-of-range flags
    /// as the per-value write, for f64 values and f32 pairs, in the pair and
    /// the compact single-lane layouts, across several blocks.
    /// #692: the per-value writes go through the writer's block, which
    /// reaches staging when a run of consecutive indices ends, the block
    /// fills or the writer is dropped. Whatever the order (runs, gaps,
    /// backward jumps, repeated indices, writes past the end), every index
    /// holds the last pair written to it, in the pair and the compact
    /// layouts and as index lanes, and the second-lane and out-of-range
    /// flags are as each write sets them (a pair with a non-zero second
    /// lane breaks the single-lane contract; index lanes are never held to
    /// it).
    /// #692: a run of values measures the same uniform step as the values
    /// recorded one by one, whatever the run boundaries: uniform columns,
    /// a break at any position, a non-finite value, a zero step and a run
    /// that does not start where the last one ended.
    #[test]
    fn a_uniform_step_run_matches_the_values_one_by_one() {
        let uniform: Vec<f64> = (0..2000).map(|i| 0.5 + i as f64 * 0.25).collect();
        let mut cases: Vec<Vec<f64>> = vec![uniform.clone(), vec![3.0; 50], vec![1.0], vec![]];
        for at in [1, 2, 3, 700, 1999] {
            let mut broken = uniform.clone();
            broken[at] += 0.01;
            cases.push(broken.clone());
            broken[at] = f64::NAN;
            cases.push(broken.clone());
            broken[at] = f64::INFINITY;
            cases.push(broken);
        }
        for values in &cases {
            let mut one = UniformStep::new();
            for (index, &v) in values.iter().enumerate() {
                one.record_value(index, v);
            }
            for split in [1usize, 2, 3, 7, 512, 1000, 5000] {
                let mut run = UniformStep::new();
                let mut start = 0;
                for chunk in values.chunks(split) {
                    run.record_run(start, chunk);
                    start += chunk.len();
                }
                assert_eq!(
                    run.finish().map(f64::to_bits),
                    one.finish().map(f64::to_bits),
                    "{} values in runs of {split}",
                    values.len()
                );
            }
        }
        // A run that skips an index is not uniform.
        let mut gap = UniformStep::new();
        gap.record_run(0, &uniform[..10]);
        gap.record_run(11, &uniform[11..20]);
        assert_eq!(gap.finish(), None);
    }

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

    #[test]
    fn the_bulk_write_matches_the_per_value_write() {
        struct Outcome {
            bytes: Vec<u8>,
            bounds: Bounds,
            step: Option<f64>,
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
            let mut step = UniformStep::new();
            let bounds = {
                let mut writer = ColumnPairWriter::from_bytes_for_test(&mut bytes, &out_of_range)
                    .with_uniform_step(&mut step)
                    .with_single_lane(compact, Some(&second_lane));
                write(&mut writer);
                writer.bounds()
            };
            Outcome {
                bytes,
                bounds,
                step: step.finish(),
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
            assert_eq!(
                a.step.map(f64::to_bits),
                b.step.map(f64::to_bits),
                "{what}: step"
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

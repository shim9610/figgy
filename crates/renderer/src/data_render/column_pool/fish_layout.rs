//! The fish column's layout record (#674): one pass over the host's clone
//! rows, in pre-order, that writes each clone's place among its siblings
//! and the sums its band's placement needs straight into the record
//! member's staging.
//!
//! The host's [`FishSource::rows`] is one write-only [`ColumnSource`] that
//! holds, for each clone, its parent's row and then its fraction at each
//! time, so the parent and the fractions of a clone arrive together. The
//! record member's own source ([`FishLayoutSource`]) streams it through an
//! observe-only writer, as the tree record does (`tree_layout.rs`): a stack
//! holds the current root path, each frame with its fractions, its
//! children's running sum and its place among its siblings per time. A
//! clone's earlier siblings' sum is known when its fractions arrive; its
//! children's sum and count when it is popped. The pass keeps no clone on
//! the CPU: the stack is sized by the depth times the times and dropped
//! when the upload returns (CLAUDE.md rules 2 and 3, the input decided on
//! #674).
//!
//! The record holds one block per clone and, after them, one block for the
//! virtual root every root sits in. A block is [`FISH_HEADER_PAIRS`] pairs
//! and then [`FISH_TIME_PAIRS`] per time, as `SHADER_COMMON.md` §5.36 and
//! `polygon.wgsl` read it:
//!
//! | pair | first word | second word |
//! |---|---|---|
//! | 0 | parent row (the virtual root's row for a root; `FISH_ROOT` for the virtual root) | edge count from the virtual root |
//! | 1 | index among its parent's children | its children |
//! | 2 + 2t | fraction at time `t`, `hi` | fraction, `lo` |
//! | 3 + 2t | its earlier siblings' fractions summed (f32) | its children's fractions summed (f32) |
//!
//! The fractions are the host's values, written once, unchanged, as their
//! `(hi, lo)` split: the record is the column's only copy. The virtual
//! root's fraction is the roots' largest total over the times, the height
//! of the band they share.

use std::cell::Cell;

use super::{ColumnPairWriter, ColumnSource, FishStats, TREE_ROOT};

/// Header pairs per block of the layout record.
pub(crate) const FISH_HEADER_PAIRS: usize = 2;
/// Pairs per time in a block of the layout record.
pub(crate) const FISH_TIME_PAIRS: usize = 2;

/// The parent word of the virtual root's block.
pub(crate) const FISH_ROOT: u32 = TREE_ROOT;

/// How much a clone's children's sum may pass its own fraction, relative
/// to the fraction: the rounding of an inclusive table whose children add
/// up to exactly their parent.
const CHILDREN_SLACK: f64 = 1e-6;

/// Why a fish column's rows were refused, found while they were laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FishLayoutError {
    /// A parent that is not an integer in `0..=u32::MAX`.
    ParentNotIndex { row: usize },
    /// The values did not arrive in order.
    Order,
    /// The first row is not a root.
    FirstNotRoot,
    /// Row `row` names a parent that is not on the current root path.
    NotPreOrder { row: usize },
    /// A fraction that is NaN, infinite or negative.
    Fraction { row: usize, time: usize },
    /// A clone's children sum to more than its fraction.
    ChildrenExceed { row: usize, time: usize },
    /// The layout stack could not grow.
    Allocation,
}

/// The pairs of one block of the record: `times` per-time pairs after the
/// header.
pub(crate) fn fish_block_pairs(times: usize) -> usize {
    FISH_HEADER_PAIRS + FISH_TIME_PAIRS * times
}

/// One clone on the current root path. Its per-time values are
/// `3 * times` floats at `slot * 3 * times` of the walk's value stack:
/// its fractions, its children's running sum and its earlier siblings'
/// sum.
#[derive(Clone, Copy)]
struct Frame {
    node: u32,
    parent: u32,
    depth: u32,
    sibling: u32,
    children: u32,
}

/// The pass's state between values.
struct Walk<'w, 'd> {
    dst: &'w mut ColumnPairWriter<'d>,
    times: usize,
    /// The virtual root's row: the clone count.
    virtual_row: u32,
    frames: Vec<Frame>,
    values: Vec<f64>,
    next: usize,
    max_depth: u32,
    error: Option<FishLayoutError>,
}

impl Walk<'_, '_> {
    fn fail(&mut self, error: FishLayoutError) {
        if self.error.is_none() {
            self.error = Some(error);
        }
    }

    fn block(&self, node: u32) -> usize {
        node as usize * fish_block_pairs(self.times)
    }

    /// The values of the frame at `slot`: its fractions, its children's
    /// sum and its earlier siblings' sum, each `times` long.
    fn span(&self, slot: usize) -> std::ops::Range<usize> {
        let width = 3 * self.times;
        slot * width..(slot + 1) * width
    }

    /// Push a frame for `node` under the top frame, with zeroed sums.
    fn push(&mut self, node: u32, parent: u32, depth: u32, sibling: u32) {
        let width = 3 * self.times;
        if self.frames.try_reserve(1).is_err() || self.values.try_reserve(width).is_err() {
            self.fail(FishLayoutError::Allocation);
            return;
        }
        self.max_depth = self.max_depth.max(depth);
        self.frames.push(Frame {
            node,
            parent,
            depth,
            sibling,
            children: 0,
        });
        self.values.resize(self.values.len() + width, 0.0);
    }

    /// Pop the top clone: its children are all known, so its block is
    /// finished. The virtual root at the bottom is never popped here.
    fn pop(&mut self) {
        if self.frames.len() <= 1 || self.error.is_some() {
            return;
        }
        let slot = self.frames.len() - 1;
        let frame = self.frames[slot];
        let span = self.span(slot);
        let times = self.times;
        let base = self.block(frame.node);
        let word = f32::from_bits;
        self.dst
            .write_pair(base, word(frame.parent), word(frame.depth));
        self.dst
            .write_pair(base + 1, word(frame.sibling), word(frame.children));
        for t in 0..times {
            let own = self.values[span.start + t];
            let children = self.values[span.start + times + t];
            let prefix = self.values[span.start + 2 * times + t];
            if children > own + own.abs() * CHILDREN_SLACK {
                self.error = Some(FishLayoutError::ChildrenExceed {
                    row: frame.node as usize,
                    time: t,
                });
                return;
            }
            self.dst.write_pair(
                base + FISH_HEADER_PAIRS + FISH_TIME_PAIRS * t + 1,
                prefix as f32,
                children as f32,
            );
        }
        self.frames.pop();
        self.values.truncate(span.start);
    }

    /// Row `row`'s parent: pop every frame that is not its parent, then
    /// push it.
    fn parent(&mut self, row: usize, hi: f32, lo: f32) {
        let value = hi as f64 + lo as f64;
        if !(value.is_finite() && value >= 0.0 && value <= u32::MAX as f64 && value.fract() == 0.0)
        {
            self.fail(FishLayoutError::ParentNotIndex { row });
            return;
        }
        let parent = value as u32;
        let node = row as u32;
        if parent == TREE_ROOT {
            while self.frames.len() > 1 && self.error.is_none() {
                self.pop();
            }
        } else {
            if row == 0 {
                self.fail(FishLayoutError::FirstNotRoot);
                return;
            }
            while self.frames.len() > 1
                && self.frames.last().is_some_and(|top| top.node != parent)
                && self.error.is_none()
            {
                self.pop();
            }
            if self.frames.len() <= 1 {
                self.fail(FishLayoutError::NotPreOrder { row });
                return;
            }
        }
        if self.error.is_some() {
            return;
        }
        let Some(top) = self.frames.last_mut() else {
            self.fail(FishLayoutError::Allocation);
            return;
        };
        let sibling = top.children;
        top.children += 1;
        let (depth, parent_row) = (top.depth + 1, top.node);
        self.push(node, parent_row, depth, sibling);
    }

    /// Row `row`'s fraction at time `t`: written as given, and added to its
    /// parent's children's sum after its own earlier siblings' sum is
    /// taken.
    fn fraction(&mut self, row: usize, t: usize, hi: f32, lo: f32) {
        let value = hi as f64 + lo as f64;
        if !(value.is_finite() && value >= 0.0) {
            self.fail(FishLayoutError::Fraction { row, time: t });
            return;
        }
        let slot = self.frames.len() - 1;
        let own = self.span(slot);
        let parent = self.span(slot - 1);
        let times = self.times;
        let earlier = self.values[parent.start + times + t];
        self.values[parent.start + times + t] = earlier + value;
        self.values[own.start + t] = value;
        self.values[own.start + 2 * times + t] = earlier;
        let base = self.block(row as u32);
        self.dst
            .write_pair(base + FISH_HEADER_PAIRS + FISH_TIME_PAIRS * t, hi, lo);
    }

    fn value(&mut self, index: usize, hi: f32, lo: f32) {
        if self.error.is_some() {
            return;
        }
        if index != self.next {
            self.fail(FishLayoutError::Order);
            return;
        }
        self.next = index + 1;
        let width = self.times + 1;
        let (row, k) = (index / width, index % width);
        if k == 0 {
            self.parent(row, hi, lo);
        } else {
            self.fraction(row, k - 1, hi, lo);
        }
    }

    /// Pop what is left after the last row and write the virtual root's
    /// block: the roots' largest total is the shared band's height.
    fn finish(&mut self) -> f64 {
        while self.frames.len() > 1 && self.error.is_none() {
            self.pop();
        }
        let times = self.times;
        let span = self.span(0);
        let extent = self.values[span.start + times..span.start + 2 * times]
            .iter()
            .fold(0.0f64, |max, &v| max.max(v));
        let base = self.block(self.virtual_row);
        let word = f32::from_bits;
        let roots = self.frames[0].children;
        self.dst.write_pair(base, word(FISH_ROOT), word(0));
        self.dst.write_pair(base + 1, word(0), word(roots));
        let (hi, lo) = crate::data::split_f64_to_f32_pair(extent);
        for t in 0..times {
            let pair = base + FISH_HEADER_PAIRS + FISH_TIME_PAIRS * t;
            self.dst.write_pair(pair, hi, lo);
            self.dst
                .write_pair(pair + 1, 0.0, self.values[span.start + times + t] as f32);
        }
        extent
    }
}

/// The source of a fish column's record member: it lays the clones out
/// from the host's rows as it writes. `len()` is the record's pair count:
/// a block per clone and the virtual root's.
pub(crate) struct FishLayoutSource<'a> {
    pub rows: &'a dyn ColumnSource,
    pub times: usize,
    /// What the pass found: its statistics, or why it refused the rows.
    pub outcome: Cell<Option<Result<FishStats, FishLayoutError>>>,
}

impl<'a> FishLayoutSource<'a> {
    pub(crate) fn new(rows: &'a dyn ColumnSource, times: usize) -> Self {
        Self {
            rows,
            times,
            outcome: Cell::new(None),
        }
    }

    /// The clones the rows hold, `rows / (times + 1)`.
    pub(crate) fn clones(&self) -> usize {
        self.rows.len() / (self.times + 1)
    }
}

impl ColumnSource for FishLayoutSource<'_> {
    fn len(&self) -> usize {
        (self.clones() + 1).saturating_mul(fish_block_pairs(self.times))
    }

    fn write_pairs(&self, dst: &mut ColumnPairWriter<'_>) {
        let clones = self.clones();
        let values = self.rows.len();
        let mut walk = Walk {
            dst,
            times: self.times,
            virtual_row: clones as u32,
            frames: Vec::new(),
            values: Vec::new(),
            next: 0,
            max_depth: 0,
            error: None,
        };
        // The virtual root, at the bottom of the stack for the whole pass.
        walk.push(clones as u32, FISH_ROOT, 0, 0);
        walk.max_depth = 0;
        {
            let out_of_range = Cell::new(false);
            let mut observe = |index: usize, hi: f32, lo: f32| walk.value(index, hi, lo);
            let mut rows = ColumnPairWriter::observe_only(values, &out_of_range, &mut observe);
            self.rows.write_pairs(&mut rows);
            drop(rows);
            if out_of_range.get() {
                walk.fail(FishLayoutError::Order);
            }
        }
        if walk.error.is_none() && walk.next != values {
            walk.fail(FishLayoutError::Order);
        }
        let extent = if walk.error.is_none() {
            walk.finish()
        } else {
            0.0
        };
        if let Some(error) = walk.error {
            self.outcome.set(Some(Err(error)));
            return;
        }
        self.outcome.set(Some(Ok(FishStats {
            clones: clones as u32,
            times: self.times as u32,
            roots: walk.frames[0].children,
            max_depth: walk.max_depth,
            extent,
        })));
    }
}

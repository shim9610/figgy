//! The tree column's layout record (#646): one pass over the host's parent
//! source, in pre-order, that writes each node's parent and its place in
//! the tree straight into the record member's staging.
//!
//! The host's [`TreeSource::parent`] is a write-only [`ColumnSource`], so
//! the record member's own source ([`TreeLayoutSource`]) streams it through
//! an observe-only writer (`ColumnPairWriter::observe_only`) and lays the
//! tree out as the parents arrive: a stack holds the current root path, a
//! node's depth and the leaves before it are known when it is pushed, and
//! its subtree's last row, its `y` and its clade's deepest edge count when
//! it is popped. The pass keeps no parent and no node on the CPU: the stack
//! is sized by the tree's depth and dropped when the upload returns
//! (CLAUDE.md rules 2 and 3, the layout record decided on #646).
//!
//! The record, [`TREE_RECORD_PAIRS`] `(hi, lo)` pairs per node, as
//! `SHADER_COMMON.md` §5.33 and `data_render/tree_columnar.wgsl` read it:
//!
//! | pair | first word | second word |
//! |---|---|---|
//! | 0 | parent row (`TREE_ROOT` for a root) | edge count from its root |
//! | 1 | last row of its subtree | leaves before it in pre-order |
//! | 2 | `y` hi (f32 bits) | `y` lo (f32 bits) |
//! | 3 | deepest edge count in its clade | 0 |
//!
//! `y` is in leaf slots: leaf `r` (the `r`-th leaf in row order) at `r`,
//! an internal node at the midpoint of its first and last child, the
//! convention of `ape`, ggtree and SciPy. It is exact as an f64 and kept
//! as its `(hi, lo)` split.

use std::cell::Cell;

use super::{ColumnPairWriter, ColumnSource, TREE_ROOT, TreeStats};

/// `(hi, lo)` pairs per node in the layout record.
pub(crate) const TREE_RECORD_PAIRS: usize = 4;

/// Why a tree column's parents were refused, found while they were laid
/// out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TreeLayoutError {
    /// A parent that is not an integer in `0..=u32::MAX`.
    ParentNotIndex { row: usize },
    /// The rows did not arrive in row order.
    Order,
    /// The first row is not a root.
    FirstNotRoot,
    /// Row `row` names a parent that is not on the current root path: the
    /// rows are not in pre-order (or name a later row).
    NotPreOrder { row: usize },
    /// The layout stack could not grow.
    Allocation,
}

/// One node on the current root path.
#[derive(Clone, Copy)]
struct Frame {
    node: u32,
    parent: u32,
    depth: u32,
    leaves_before: u32,
    clade_max_depth: u32,
    /// The `y` of its first and last child, NaN before any.
    first_y: f64,
    last_y: f64,
}

/// The pass's state between parents.
struct Walk<'w, 'd> {
    dst: &'w mut ColumnPairWriter<'d>,
    stack: Vec<Frame>,
    next_row: usize,
    leaves: u32,
    roots: u32,
    max_depth: u32,
    error: Option<TreeLayoutError>,
}

impl Walk<'_, '_> {
    fn fail(&mut self, error: TreeLayoutError) {
        if self.error.is_none() {
            self.error = Some(error);
        }
    }

    /// Pop the top frame: its subtree ended at the row before `next_row`.
    fn pop(&mut self) {
        let Some(frame) = self.stack.pop() else {
            return;
        };
        let end = (self.next_row - 1) as u32;
        let y = if frame.first_y.is_nan() {
            // A leaf: the next leaf slot.
            let slot = self.leaves as f64;
            self.leaves += 1;
            slot
        } else {
            (frame.first_y + frame.last_y) * 0.5
        };
        if let Some(parent) = self.stack.last_mut() {
            if parent.first_y.is_nan() {
                parent.first_y = y;
            }
            parent.last_y = y;
            parent.clade_max_depth = parent.clade_max_depth.max(frame.clade_max_depth);
        }
        let (y_hi, y_lo) = crate::data::split_f64_to_f32_pair(y);
        let base = frame.node as usize * TREE_RECORD_PAIRS;
        let word = f32::from_bits;
        self.dst
            .write_pair(base, word(frame.parent), word(frame.depth));
        self.dst
            .write_pair(base + 1, word(end), word(frame.leaves_before));
        self.dst.write_pair(base + 2, y_hi, y_lo);
        self.dst
            .write_pair(base + 3, word(frame.clade_max_depth), word(0));
    }

    fn push(&mut self, node: u32, parent: u32, depth: u32) {
        if self.stack.try_reserve(1).is_err() {
            self.fail(TreeLayoutError::Allocation);
            return;
        }
        self.max_depth = self.max_depth.max(depth);
        self.stack.push(Frame {
            node,
            parent,
            depth,
            leaves_before: self.leaves,
            clade_max_depth: depth,
            first_y: f64::NAN,
            last_y: f64::NAN,
        });
    }

    fn parent(&mut self, row: usize, hi: f32, lo: f32) {
        if self.error.is_some() {
            return;
        }
        if row != self.next_row {
            self.fail(TreeLayoutError::Order);
            return;
        }
        let value = hi as f64 + lo as f64;
        if !(value.is_finite() && value >= 0.0 && value <= u32::MAX as f64 && value.fract() == 0.0)
        {
            self.fail(TreeLayoutError::ParentNotIndex { row });
            return;
        }
        let parent = value as u32;
        let node = row as u32;
        // The previous row is already on the stack: this row pops every
        // frame that is not its parent, which finishes those subtrees.
        self.next_row = row + 1;
        if parent == TREE_ROOT {
            // Every open subtree ended at the previous row.
            self.next_row = row;
            while !self.stack.is_empty() {
                self.pop();
            }
            self.next_row = row + 1;
            self.roots += 1;
            self.push(node, parent, 0);
            return;
        }
        if row == 0 {
            self.fail(TreeLayoutError::FirstNotRoot);
            return;
        }
        self.next_row = row;
        while self.stack.last().is_some_and(|top| top.node != parent) {
            self.pop();
        }
        self.next_row = row + 1;
        let Some(top) = self.stack.last() else {
            self.fail(TreeLayoutError::NotPreOrder { row });
            return;
        };
        let depth = top.depth + 1;
        self.push(node, parent, depth);
    }

    /// Pop what is left after the last row.
    fn finish(&mut self) {
        while !self.stack.is_empty() {
            self.pop();
        }
    }
}

/// The source of a tree column's record member: it lays the tree out from
/// the host's parents as it writes. `len()` is the record's pair count,
/// [`TREE_RECORD_PAIRS`] per node.
pub(crate) struct TreeLayoutSource<'a> {
    pub parent: &'a dyn ColumnSource,
    /// What the pass found: its statistics, or why it refused the parents.
    pub outcome: Cell<Option<Result<TreeStats, TreeLayoutError>>>,
}

impl<'a> TreeLayoutSource<'a> {
    pub(crate) fn new(parent: &'a dyn ColumnSource) -> Self {
        Self {
            parent,
            outcome: Cell::new(None),
        }
    }
}

impl ColumnSource for TreeLayoutSource<'_> {
    fn len(&self) -> usize {
        self.parent.len().saturating_mul(TREE_RECORD_PAIRS)
    }

    fn write_pairs(&self, dst: &mut ColumnPairWriter<'_>) {
        let nodes = self.parent.len();
        let mut walk = Walk {
            dst,
            stack: Vec::new(),
            next_row: 0,
            leaves: 0,
            roots: 0,
            max_depth: 0,
            error: None,
        };
        {
            let out_of_range = Cell::new(false);
            let mut observe = |row: usize, hi: f32, lo: f32| walk.parent(row, hi, lo);
            let mut parents = ColumnPairWriter::observe_only(nodes, &out_of_range, &mut observe);
            self.parent.write_pairs(&mut parents);
            drop(parents);
            if out_of_range.get() {
                walk.fail(TreeLayoutError::Order);
            }
        }
        if walk.error.is_none() && walk.next_row != nodes {
            walk.fail(TreeLayoutError::Order);
        }
        if let Some(error) = walk.error {
            self.outcome.set(Some(Err(error)));
            return;
        }
        walk.next_row = nodes;
        walk.finish();
        let stats = TreeStats {
            nodes: nodes as u32,
            leaves: walk.leaves,
            roots: walk.roots,
            max_depth: walk.max_depth,
        };
        self.outcome.set(Some(Ok(stats)));
    }
}

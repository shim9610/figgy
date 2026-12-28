//! GPU columnar memory pool — column-sized slabs in one big buffer, with an
//! offset table and ping-pong defrag.
//!
//! - One `primary` GPU buffer holds every column, packed by offset.
//! - `slots: HashMap<ColumnId, ColumnSlot>` is the SSoT mapping id → byte
//!   range; `free: Vec<FreeRegion>` tracks holes (first-fit on add, coalesce
//!   with neighbors on remove).
//! - Column sources write pairs and collect `min_positive` in one pass over
//!   the mapped staging range. wgpu 29+ maps that range as write-only, so the
//!   renderer never reads the mapped bytes back.
//! - `defragment` packs survivors into a backup buffer with GPU-internal
//!   copies (no PCIe traffic) then swaps `primary <-> backup`.
//!
//! # Resident upload: pair and single-lane storage
//!
//! Every column region starts with a 16-byte header `[lane_words, 0,
//! count, 0]` and holds its values after it, padded to [`ALIGN`]. How wide
//! a value is depends on the column's lanes (#317, #630):
//!
//! - **Pair** columns (f64 sources, `HiLoColumnSource`, any source that
//!   keeps the default [`ColumnLanes::Pair`](crate::ColumnLanes)) hold an
//!   8-byte `(hi, lo)` f32 pair per value; the header says 2 lane words.
//! - **Single-lane** columns (a source whose [`ColumnSource::lanes`] is
//!   `Single`, such as an f32 slice, and the index lanes of ragged offsets
//!   and triangle indices) hold 4 bytes per value; the header says 1. The
//!   writer stores the first lane only. A single-lane source that writes a
//!   non-zero second lane fails its upload ([`AllocError::AllocationFailed`],
//!   resource `"column source"`).
//!
//! Either kind is staged exactly as the pool holds it and copied staging →
//! pool in one plain copy per upload (per staging chunk in a batch); the
//! staging is charged to the ledger. An f64 column whose values happen to
//! be f32-exact stays a pair column: only the declared lanes decide. Every
//! resident upload site takes this path: `add_column`, the upserts,
//! `add_columns` and the batch upserts, records, ragged and triangle
//! columns. Relayout, growth and defragmentation copy pool bytes on the GPU
//! and stage nothing. Ranged (chunked) uploads, streamed sources and
//! streamed promotion stage pairs as before (streaming is not extended).
//! Shaders read the lane count from the header once per column
//! (`common/column_lanes.wgsl`), and the vertex-buffer pipelines bind a
//! single-lane slot at 4-byte stride through a lane variant.

//! # Source kinds
//!
//! Per-point data enters the pool in one of four kinds, all through
//! [`ColumnSource`]:
//!
//! - **Columns**: one `ColumnSource` per id ([`ColumnPool::add_column`],
//!   [`ColumnPool::add_columns`], the upserts). A [`ColumnSlot`] holds its
//!   byte range and scalar statistics.
//! - **Records** ([`RecordSource`], [`ColumnPool::upsert_record`]): a fixed
//!   set of named scalar fields per row, checked by name against a static
//!   [`RecordSchema`]. Every field is a column of the pool, uploaded together
//!   in one batch transaction (one region, one staging write); a
//!   `RecordSlot` names the field columns in schema order in a fixed array
//!   of [`MAX_RECORD_FIELDS`] and keeps the per-field [`RecordStats`].
//! - **Ragged columns** ([`RaggedSource`], [`ColumnPool::upsert_ragged`]):
//!   variable-length groups of values, group `g` being
//!   `values[offsets[g]..offsets[g + 1]]`. The values and the offsets are two
//!   columns of the pool uploaded in one batch; a `RaggedSlot` names them
//!   and keeps the [`RaggedStats`], measured while the offsets are written
//!   (a non-monotone offsets column is rejected).
//! - **Triangle index columns** ([`TriangleSource`],
//!   [`ColumnPool::upsert_triangles`], #210): three vertex indices per
//!   triangle, in triangle order, for a triangle mesh series. One member
//!   column of the pool; a `TriangleSlot` names it and keeps the
//!   [`TriangleStats`] (the triangle count and the smallest and largest
//!   index), measured while the indices are written. An index column that
//!   is empty, whose length is not a multiple of 3, or that holds a value
//!   other than an integer in `0..=u32::MAX` is rejected.
//!
//! A ragged column's offsets and a triangle column's indices are indices, so
//! the pool stores them as single `u32`
//! lanes: the source writes `(hi, lo)` pairs like every column, and the pool
//! writes each offset's integer `hi + lo` (summed in f64) as one 4-byte
//! `u32` value, read with `bitcast<u32>`. Every offset up to
//! `u32::MAX` is exact, so neither has a value cap below the `u32` index
//! space. A shader reads a record field, a ragged or a triangle column by its pool
//! lane base (`handle.offset / 4`), as every column (`SHADER_COMMON.md`
//! §5.14).
//!
//! The member columns of a record, ragged or triangle column are owned by it:
//! their ids are internal, the host cannot replace, remove or stream them, and
//! deleting the owner ([`ColumnPool::remove_record`],
//! [`ColumnPool::remove_ragged`], [`ColumnPool::remove_triangles`]) frees
//! them. All three are resident only: streaming is not extended to them, and
//! the renderer rejects a streamed id on either side.
//!
//! `ColumnHandle` carries a public `generation` value. Mutations that can
//! invalidate positional handles, including removal, replacement, relocation,
//! and clear, bump it so callers can detect staleness with `is_valid_handle`
//! and re-fetch with `handle_for`.
//!
//! Auto-defrag is opt-in via [`DefragPolicy`] (default `Manual`). With
//! `OnAllocFailure`, an `OutOfSpace` from `add_column` triggers one
//! `defragment()` and a single retry.
//!
//! All offsets and sizes are [`ALIGN`] = 256-byte aligned to satisfy wgpu's
//! storage-binding alignment; vertex slices reuse the same value to keep
//! mode switching free of caveats.

use std::{collections::HashMap, fmt, sync::Arc};

use crate::gpu_memory::{GpuLedger, GpuResourceKind, TrackedBuffer};
use wgpu::{Buffer, BufferDescriptor, BufferUsages, Device, Queue};

use crate::data::{
    COLUMN_VALUE_BYTES, ColumnPairWriter, ColumnSource, HiLoColumnSource, PairDst,
    StreamColumnSource,
};

// Defined in the model crate (`model::data`); re-exported here so
// `data_render::ColumnId` stays a valid path.
pub use crate::data::ColumnId;

/// A pool method that is `pub` under `test-internals`, where the renderer's
/// own tests drive a standalone pool, and `pub(crate)` otherwise: a host
/// reads a renderer's pool and never mutates one (#497).
macro_rules! test_internals_pub {
    // A method only the tests call: compiled for them and the feature.
    ($(#[$meta:meta])* test fn $($item:tt)*) => {
        $(#[$meta])*
        #[cfg(feature = "test-internals")]
        pub fn $($item)*

        $(#[$meta])*
        #[cfg(all(test, not(feature = "test-internals")))]
        pub(crate) fn $($item)*
    };
    ($(#[$meta:meta])* fn $($item:tt)*) => {
        $(#[$meta])*
        #[cfg(feature = "test-internals")]
        pub fn $($item)*

        $(#[$meta])*
        #[cfg(not(feature = "test-internals"))]
        pub(crate) fn $($item)*
    };
}

mod alloc;
mod expand;
mod fish_layout;
mod flow_layout;
mod monitor;
mod transactions;
mod tree_layout;

pub(crate) use alloc::COLUMN_HEADER_BYTES;
// The map tile arena (#699) allocates with the pool's first-fit allocator.
#[cfg(feature = "test-internals")]
pub use alloc::ColumnDefragment;
pub use alloc::{DefragPolicy, FreeRegion, GrowthPolicy};
use alloc::{RegionUndo, align_up, alloc_region, alloc_region_from, batch_region_bytes};
#[cfg(feature = "map")]
pub(crate) use alloc::{
    alloc_region_from as map_alloc_region, coalesce_regions as map_coalesce_regions,
};
use alloc::{checked_column_raw_bytes, coalesce_regions, column_header, column_raw_bytes};
use alloc::{column_region_bytes, out_of_space};
use alloc::{plan_batch_chunks, streamed_batch_region_bytes, try_align_up};
use expand::StagedLanes;
#[cfg_attr(not(feature = "hierarchy"), allow(unused_imports))]
pub(crate) use fish_layout::fish_block_pairs;
use fish_layout::{FishLayoutError, FishLayoutSource};
pub(crate) use flow_layout::FLOW_RECORD_PAIRS;
use flow_layout::{FlowLayoutError, FlowLayoutSource};
pub use monitor::GpuAllocCtx;
pub(crate) use monitor::PoolIdentity;
use monitor::{buffer_ceiling, create_buffer_checked};
#[cfg(feature = "test-internals")]
pub use transactions::ColumnBatchInsert;
pub(crate) use transactions::OrderTableSlot;
pub(crate) use transactions::StreamedColumnUpload;
pub use transactions::{ColumnRemoval, ColumnUpsert};
pub(crate) use transactions::{ColumnSourcesBatch, ResidentBatchCapacityError};
pub(crate) use transactions::{ColumnStaging, ColumnStagingError};
pub(crate) use tree_layout::TREE_RECORD_PAIRS;
use tree_layout::{TreeLayoutError, TreeLayoutSource};

/// Alignment (in bytes) for every offset and size in the pool.
pub const ALIGN: u64 = 256;

/// One column's occupied region inside the pool.
#[derive(Debug, Clone)]
pub struct ColumnSlot {
    pub id: ColumnId,
    pub offset: u64,
    pub byte_size: u64,
    pub len_values: usize,
    /// The words one value takes in the pool (#630): `Pair` is the 8-byte
    /// `(hi, lo)` pair, `Single` one 4-byte word (an f32 value whose `lo`
    /// reads as 0, or a `u32` index lane): `Single` for a source that
    /// declares [`ColumnLanes::Single`](crate::ColumnLanes) and for index
    /// lanes, `Pair` for every other column.
    pub(crate) lanes: crate::ColumnLanes,
    /// The finite range of the values written, recorded by the upload's
    /// `ColumnPairWriter` while they were written (`+inf` / `-inf` when none
    /// was finite), so auto-fit reads it without rescanning data that lives
    /// on the GPU. The source supplies values only, never these statistics.
    pub min: f64,
    pub max: f64,
    /// Smallest strictly-positive value, recorded the same way — the
    /// log-axis auto-fit lower bound when the data contains zeros or
    /// negatives. `None` when no positive value exists.
    ///
    /// Scalar stats like this are the only per-value information retained on
    /// the CPU. The pool keeps no CPU copy of the data itself; per-point
    /// geometry (dashed-line arc length) is computed on the GPU
    /// (`line_arc.wgsl`).
    pub min_positive: Option<f64>,
}

impl ColumnSlot {
    /// The byte offset of the column's first value in the pool: past the
    /// header at the start of its region (#630). Handles carry this offset.
    pub(crate) fn values_offset(&self) -> u64 {
        self.offset + COLUMN_HEADER_BYTES
    }
}

/// The most fields one record holds. The box plot's schema has nine;
/// twelve leaves room for three more without changing the slot layout, and
/// twelve field lane bases fill exactly three `vec4<u32>` of a shader
/// uniform.
pub const MAX_RECORD_FIELDS: usize = 12;

/// Separates a record, ragged or triangle column id from its member column
/// ids. Their ids may not contain it.
const MEMBER_SEPARATOR: char = '\u{1f}';

/// The id of a record source in the pool. Records, ragged columns and
/// columns share one id space.
pub(crate) type RecordId = ColumnId;

/// The id of a ragged column in the pool. Records, ragged columns and
/// columns share one id space.
pub(crate) type RaggedId = ColumnId;

/// The id of a triangle index column in the pool (#210). It shares the one id
/// space of columns, records and ragged columns.
pub(crate) type TriangleId = ColumnId;

/// The id of a tree column in the pool (#646). It shares the one id space
/// of columns, records, ragged and triangle columns.
pub(crate) type TreeId = ColumnId;

/// The id of a flow column in the pool (#678). It shares the one id space
/// of columns and the other composites.
pub(crate) type FlowId = ColumnId;

/// A record schema: the field names in slot order, each with whether the
/// field is required. Static per consumer; a record's fields are checked by
/// name against it at upsert.
pub type RecordSchema = [(&'static str, bool)];

/// The box plot's record schema: one row per box. The five summary fields
/// are required; `mean`, `sample_count`, `ci_low` and `ci_high` are optional,
/// and an optional field that is not supplied reads as NaN. A missing box is
/// a row whose every field is NaN.
pub const BOX_PLOT_RECORD: &RecordSchema = &[
    ("median", true),
    ("q1", true),
    ("q3", true),
    ("whisker_low", true),
    ("whisker_high", true),
    ("mean", false),
    ("sample_count", false),
    ("ci_low", false),
    ("ci_high", false),
];
// The schema fills the fixed `[_; MAX_RECORD_FIELDS]` tables one entry per
// field, and the web upload zips it with `UploadValues::box_fields`'
// `[_; 9]` (#152).
const _: () = assert!(BOX_PLOT_RECORD.len() <= MAX_RECORD_FIELDS);
const _: () = assert!(BOX_PLOT_RECORD.len() == 9);

/// A record: named scalar fields of the same length, one row per element.
///
/// `fields` pairs a schema field name with its column source, in any order.
/// Every name must be a field of `schema`, every required field of `schema`
/// must be present, no name may repeat, and every source must have the same
/// non-zero length; [`crate::Renderer::upsert_record`] rejects anything else with
/// an explicit error.
#[derive(Clone, Copy)]
pub struct RecordSource<'a> {
    pub schema: &'static RecordSchema,
    pub fields: &'a [(&'a str, &'a dyn ColumnSource)],
}

/// A ragged column: `offsets.len() - 1` groups of values, group `g` being
/// `values[offsets[g]..offsets[g + 1]]`.
///
/// `offsets` starts at 0, never decreases, holds integers and ends at
/// `values.len()`. Both sources are non-empty: a host whose every group is
/// empty registers no ragged column. [`crate::Renderer::upsert_ragged`] checks the
/// offsets while it writes them and rejects anything else with an explicit
/// error. There is no value cap below the `u32` index space: the pool stores
/// the offsets as `u32` lanes. An offset is the integer its source writes as
/// `hi + lo`, so a source that writes offsets past 2^24 writes the
/// `(hi, lo)` split ([`split_f64_to_f32_pair`](crate::data::split_f64_to_f32_pair)),
/// as the document conversion and the WASM wrapper do; `Vec<f64>` writes
/// `(value as f32, 0)`, exact to 2^24 only.
#[derive(Clone, Copy)]
pub struct RaggedSource<'a> {
    pub values: &'a dyn ColumnSource,
    pub offsets: &'a dyn ColumnSource,
}

/// A triangle index column (#210): `indices.len() / 3` triangles, triangle
/// `t` being the vertices `indices[3t]`, `indices[3t + 1]` and
/// `indices[3t + 2]` of its mesh's vertex columns.
///
/// The source writes every index once, in row order; its length is a non-zero
/// multiple of 3 and every index an integer in `0..=u32::MAX`.
/// [`crate::Renderer::upsert_triangles`] checks this while it writes the indices
/// and rejects anything else with an explicit error. Whether an index names a
/// vertex the mesh has is a series question, checked against the vertex
/// columns when the series registers. The pool stores the indices as `u32`
/// lanes; an index is the integer its source writes as `hi + lo`, so a
/// source writes indices past 2^24 as the `(hi, lo)` split, as
/// `Vec<u32>` and the WASM wrapper do.
#[derive(Clone, Copy)]
pub struct TriangleSource<'a> {
    pub indices: &'a dyn ColumnSource,
}

/// A row set column (#651): rows of a series to highlight, in any order,
/// duplicates allowed. A series names it in `SeriesConfig::highlight_rows`.
///
/// The source writes every row once, in row order (the order of the set,
/// not of the rows), each an integer in `0..=u32::MAX`.
/// [`crate::Renderer::upsert_row_set`] checks this while it writes the rows
/// and rejects anything else with an explicit error. A row past a series'
/// length is not an error: it draws nothing. The pool stores the rows as
/// `u32` lanes, 4 bytes per row, as a triangle index column's indices; a
/// source writes rows past 2^24 as the `(hi, lo)` split, as `[u32]` does.
#[derive(Clone, Copy)]
pub struct RowSetSource<'a> {
    pub rows: &'a dyn ColumnSource,
}

/// A tree column (#646): one row per node, in pre-order (a node comes
/// before its descendants and every subtree is a contiguous run of rows),
/// row `i` holding the row of its parent, or [`TREE_ROOT`] for a root.
/// Several roots make a forest.
///
/// The source writes every parent once, in row order, each an integer.
/// [`crate::Renderer::upsert_tree`] reads it once, while it lays the tree
/// out, and rejects with an explicit error a source that is empty, out of
/// order, names a parent that is not on the current root path (the rows are
/// not in pre-order), or does not start with a root. The pool keeps no
/// parent on the CPU: the tree column's one member holds, per node, its
/// parent and the renderer's layout record (`SHADER_COMMON.md` §5.33).
#[derive(Clone, Copy)]
pub struct TreeSource<'a> {
    pub parent: &'a dyn ColumnSource,
}

/// A flow column (#678 Sankey, #677 chord): one link per row, from a
/// source node to a target node with a weight. Nodes are indices from 0;
/// weights are finite and not negative. [`crate::Renderer::upsert_flow`]
/// reads the three sources once, while it lays the links out into the
/// column's one member (its layout record, `flow_layout.rs`): each link's
/// offset inside its source's outflow and its target's inflow, in row
/// order. The CPU keeps each node's inflow and outflow total
/// ([`FlowStats`]), nothing per link.
#[derive(Clone, Copy)]
pub struct FlowSource<'a> {
    pub from: &'a dyn ColumnSource,
    pub to: &'a dyn ColumnSource,
    pub weight: &'a dyn ColumnSource,
}

/// The parent of a root in a [`TreeSource`]: `u32::MAX`.
pub const TREE_ROOT: u32 = u32::MAX;

/// A fish column (#674): the clones of a fish or Muller plot, one row per
/// clone in pre-order (a clone comes before its descendants), each row
/// `times + 1` values long: the row of the clone's parent, or
/// [`TREE_ROOT`] for a root, then the clone's fraction at each of the
/// `times` times. A fraction includes the clone's descendants, so a
/// clone's children sum to at most its own fraction at every time.
///
/// The source writes every value once, in order. [`crate::Renderer::upsert_fish`]
/// reads it once, while it lays the clones out, and rejects with an explicit
/// error a source that is empty, has fewer than two times or a length that
/// is not a multiple of `times + 1`, is out of order, names a parent that is
/// not an integer or not on the current root path, does not start with a
/// root, holds a fraction that is not finite and non-negative, or whose
/// children sum to more than their parent. The pool keeps nothing on the
/// CPU: the fish column's one member, its layout record, holds the
/// fractions and the renderer's layout sums (`SHADER_COMMON.md` §5.36).
#[derive(Clone, Copy)]
pub struct FishSource<'a> {
    pub rows: &'a dyn ColumnSource,
    pub times: usize,
}

/// One upload of a batch transaction (#311,
/// `crate::ChartMut::begin_replace_sources`): a plain column, a record or a
/// ragged column, inserted under its id or replacing what the id holds of
/// the same kind. The sources are borrowed; nothing is copied.
#[derive(Clone, Copy)]
pub enum BatchSource<'a> {
    /// A plain column, as `Renderer::add_columns` registers one.
    Column(&'a dyn ColumnSource),
    /// A plain column a chunked upload (`Renderer::begin_column_upload`)
    /// wrote into its staging buffer (#334). The batch copies that staging
    /// into the pool; nothing is written again. Its id is the upload's, and
    /// `crate::ChartMut::begin_replace_sources` checks the upload as
    /// `Renderer::commit_column_upload` does: the renderer that began it,
    /// every value written and the column's revision. Once a batch that
    /// holds it is returned, the staging is unmapped and takes no chunk.
    Staged(&'a crate::ColumnUpload),
    /// A record, checked as [`crate::Renderer::upsert_record`] checks one.
    Record(RecordSource<'a>),
    /// A ragged column, checked as [`crate::Renderer::upsert_ragged`] checks one.
    Ragged(RaggedSource<'a>),
}

/// The scalar statistics of a record, measured from the encoded `(hi, lo)`
/// values while the fields were written. Index `k` is schema field `k`;
/// a field that is not present has `present[k] == false`, no counts and an
/// empty range (`min = +inf`, `max = -inf`), as has a field without a
/// finite value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RecordStats {
    /// Rows: the length of every field.
    pub len: u32,
    pub present: [bool; MAX_RECORD_FIELDS],
    /// Smallest finite value per field.
    pub min: [f64; MAX_RECORD_FIELDS],
    /// Largest finite value per field.
    pub max: [f64; MAX_RECORD_FIELDS],
    /// Finite values per field.
    pub finite: [u32; MAX_RECORD_FIELDS],
    /// NaN values per field (infinities are `len - finite - nan`).
    pub nan: [u32; MAX_RECORD_FIELDS],
}

/// The scalar statistics of a ragged column, measured while it was written.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RaggedStats {
    pub groups: u32,
    /// Values in all groups: `offsets[groups]`.
    pub total: u32,
    /// Smallest finite value, `+inf` without one.
    pub min: f64,
    /// Largest finite value, `-inf` without one.
    pub max: f64,
    pub finite: u32,
    pub nan: u32,
    /// Whether the offsets never decrease. Always `true` for a resident
    /// ragged column: an upload whose offsets decrease is rejected.
    pub non_decreasing: bool,
    /// The length of the longest group.
    pub max_group: u32,
}

/// The scalar statistics of a triangle index column, measured while its
/// indices were written: no index is kept, only these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TriangleStats {
    /// The triangle count: the index count divided by 3.
    pub triangles: u32,
    /// The smallest index.
    pub min_index: u32,
    /// The largest index. A series' vertex columns need `max_index + 1`
    /// values for every triangle to have its vertices.
    pub max_index: u32,
}

/// The scalar statistics of a row set column, measured while its rows were
/// written: no row is kept, only these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowSetStats {
    /// The number of rows in the set, duplicates included.
    pub rows: u32,
    /// The smallest row; 0 for an empty set.
    pub min_row: u32,
    /// The largest row; 0 for an empty set.
    pub max_row: u32,
}

/// The scalar statistics of a tree column (#646), measured while it was
/// laid out: no node is kept, only these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TreeStats {
    /// The node count: the tree column's rows.
    pub nodes: u32,
    /// The leaves: the slots the leaf axis spans, `0..leaves`.
    pub leaves: u32,
    /// The roots: 1 for a tree, more for a forest.
    pub roots: u32,
    /// The largest edge count from a node to its root.
    pub max_depth: u32,
}

/// What a flow column's layout pass measured (#678): the link and node
/// counts and each node's totals. Nodes are the indices `0..nodes`; the
/// totals sit two per node, its inflow then its outflow, the sums of its
/// links' weights. Sized by the node count, never by the links (the
/// per-node exception decided on #678).
#[derive(Debug, Clone, PartialEq)]
pub struct FlowStats {
    /// The link count: the flow column's rows.
    pub links: u32,
    /// One more than the largest node index a link names.
    pub nodes: u32,
    /// `[inflow, outflow]` of node `k` at `2k` and `2k + 1`.
    pub totals: std::sync::Arc<[f64]>,
}

impl FlowStats {
    /// Node `node`'s inflow and outflow, zero past the nodes the links name.
    pub fn node_totals(&self, node: usize) -> (f64, f64) {
        match self.totals.get(2 * node..2 * node + 2) {
            Some(pair) => (pair[0], pair[1]),
            None => (0.0, 0.0),
        }
    }
}

/// The scalar statistics of a fish column (#674), measured while it was
/// laid out: no clone is kept, only these.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FishStats {
    /// The clones: the fish column's rows.
    pub clones: u32,
    /// The times each clone has a fraction at.
    pub times: u32,
    /// The roots: 1 for a single founder.
    pub roots: u32,
    /// The largest edge count from a clone to its root, counting a root
    /// as 1.
    pub max_depth: u32,
    /// The roots' largest total over the times: the height of the band
    /// they share, which a fit spans from 0.
    pub extent: f64,
}

/// A resident record: its member columns in schema order, a fixed array with
/// no `Vec`. `epoch` is the allocation epoch of its first member column; a
/// replacement always has a larger one.
#[derive(Debug, Clone)]
pub(crate) struct RecordSlot {
    pub schema: &'static RecordSchema,
    /// The pool column of schema field `k`, `None` when it was not supplied.
    pub fields: [Option<ColumnId>; MAX_RECORD_FIELDS],
    /// Read by the box plot draws (`bar` feature, #620).
    #[cfg_attr(not(feature = "bar"), allow(dead_code))]
    pub len: u32,
    /// The allocation epoch of this upload: a fit's stamp (#570).
    pub epoch: u64,
    pub stats: RecordStats,
}

/// A resident ragged column: its two member columns.
#[derive(Debug, Clone)]
pub(crate) struct RaggedSlot {
    pub values: ColumnId,
    pub offsets: ColumnId,
    /// Read by the box plot draws (`bar` feature, #620).
    #[cfg_attr(not(feature = "bar"), allow(dead_code))]
    pub groups: u32,
    /// Read by the pool's tests.
    #[cfg_attr(not(test), allow(dead_code))]
    pub total: u32,
    /// The allocation epoch of this upload: a fit's stamp (#570).
    pub epoch: u64,
    pub stats: RaggedStats,
}

/// A resident triangle index column: its one member column.
#[derive(Debug, Clone)]
pub(crate) struct TriangleSlot {
    pub indices: ColumnId,
    /// Read by the pool's tests.
    #[cfg_attr(not(test), allow(dead_code))]
    pub triangles: u32,
    /// The allocation epoch of this upload: a fit's stamp (#570).
    pub epoch: u64,
    pub stats: TriangleStats,
}

/// A resident row set column (#651): its one member column, absent for an
/// empty set, which holds no pool bytes.
#[derive(Debug, Clone)]
pub(crate) struct RowSetSlot {
    pub rows: Option<ColumnId>,
    pub stats: RowSetStats,
}

/// A resident tree column: its one member column, the layout record.
#[derive(Debug, Clone)]
pub(crate) struct TreeSlot {
    pub record: ColumnId,
    /// The allocation epoch of this upload: a fit's stamp (#570).
    pub epoch: u64,
    pub stats: TreeStats,
    /// A fish column's statistics (#674): it shares the tree columns'
    /// registry, and a tree lookup does not see it.
    pub fish: Option<FishStats>,
}

/// A resident flow column: its one member column, the layout record.
#[derive(Debug, Clone)]
pub(crate) struct FlowSlot {
    pub record: ColumnId,
    /// The allocation epoch of this upload: a fit's stamp (#570).
    pub epoch: u64,
    pub stats: FlowStats,
}

/// A record looked up in the pool ([`ColumnPool::record`]).
#[derive(Clone, Copy)]
pub struct RecordRef<'a> {
    pool: &'a ColumnPool,
    slot: &'a RecordSlot,
}

impl<'a> RecordRef<'a> {
    pub(crate) fn slot(&self) -> &'a RecordSlot {
        self.slot
    }

    pub fn stats(&self) -> RecordStats {
        self.slot.stats
    }

    /// The handle of schema field `index`, `None` when it was not supplied.
    pub fn field_at(&self, index: usize) -> Option<ColumnHandle> {
        let id = self.slot.fields.get(index)?.as_deref()?;
        self.pool.handle_for(id)
    }

    /// The handle of the field named `name`, `None` when the schema has no
    /// such field or it was not supplied.
    pub fn field(&self, name: &str) -> Option<ColumnHandle> {
        let index = self
            .slot
            .schema
            .iter()
            .position(|(field, _)| *field == name)?;
        self.field_at(index)
    }
}

/// A ragged column looked up in the pool ([`ColumnPool::ragged`]).
#[derive(Clone, Copy)]
pub struct RaggedRef<'a> {
    pool: &'a ColumnPool,
    slot: &'a RaggedSlot,
}

impl<'a> RaggedRef<'a> {
    pub(crate) fn slot(&self) -> &'a RaggedSlot {
        self.slot
    }

    pub fn stats(&self) -> RaggedStats {
        self.slot.stats
    }

    /// The values column. `None` only if the member was removed from under
    /// its ragged column, which the pool's own remove and upsert reject.
    pub fn values(&self) -> Option<ColumnHandle> {
        self.pool.handle_for(&self.slot.values)
    }

    /// The offsets column; `None` as for [`Self::values`].
    pub fn offsets(&self) -> Option<ColumnHandle> {
        self.pool.handle_for(&self.slot.offsets)
    }
}

/// A tree column looked up in the pool ([`ColumnPool::tree`], #646).
#[derive(Clone, Copy)]
pub struct TreeRef<'a> {
    pool: &'a ColumnPool,
    slot: &'a TreeSlot,
}

impl<'a> TreeRef<'a> {
    pub(crate) fn slot(&self) -> &'a TreeSlot {
        self.slot
    }

    pub fn stats(&self) -> TreeStats {
        self.slot.stats
    }

    /// The layout record column: [`TREE_RECORD_PAIRS`] pairs per node.
    /// `None` only if the member was removed from under its tree column,
    /// which the pool's own remove and upsert reject.
    pub fn record(&self) -> Option<ColumnHandle> {
        self.pool.handle_for(&self.slot.record)
    }
}

/// A flow column looked up in the pool ([`ColumnPool::flow`], #678).
#[derive(Clone, Copy)]
pub struct FlowRef<'a> {
    pool: &'a ColumnPool,
    slot: &'a FlowSlot,
}

impl<'a> FlowRef<'a> {
    pub(crate) fn slot(&self) -> &'a FlowSlot {
        self.slot
    }

    pub fn stats(&self) -> &'a FlowStats {
        &self.slot.stats
    }

    /// The layout record column: [`FLOW_RECORD_PAIRS`] pairs per link.
    pub fn record(&self) -> Option<ColumnHandle> {
        self.pool.handle_for(&self.slot.record)
    }
}

/// A fish column looked up in the pool ([`ColumnPool::fish`], #674).
#[derive(Clone, Copy)]
pub struct FishRef<'a> {
    pool: &'a ColumnPool,
    slot: &'a TreeSlot,
    stats: FishStats,
}

impl<'a> FishRef<'a> {
    pub(crate) fn slot(&self) -> &'a TreeSlot {
        self.slot
    }

    pub fn stats(&self) -> FishStats {
        self.stats
    }

    /// The layout record column: a block per clone and the virtual root's
    /// (`fish_layout.rs`).
    pub fn record(&self) -> Option<ColumnHandle> {
        self.pool.handle_for(&self.slot.record)
    }
}

/// A triangle index column looked up in the pool ([`ColumnPool::triangles`]).
#[derive(Clone, Copy)]
pub struct TriangleRef<'a> {
    pool: &'a ColumnPool,
    slot: &'a TriangleSlot,
}

impl<'a> TriangleRef<'a> {
    pub(crate) fn slot(&self) -> &'a TriangleSlot {
        self.slot
    }

    pub fn stats(&self) -> TriangleStats {
        self.slot.stats
    }

    /// The index column, three `u32` lanes per triangle. `None` only if the
    /// member was removed from under its triangle column, which the pool's
    /// own remove and upsert reject.
    pub fn indices(&self) -> Option<ColumnHandle> {
        self.pool.handle_for(&self.slot.indices)
    }
}

/// A row set column looked up in the pool ([`ColumnPool::row_set`], #651).
#[derive(Clone, Copy)]
pub struct RowSetRef<'a> {
    pool: &'a ColumnPool,
    slot: &'a RowSetSlot,
}

impl<'a> RowSetRef<'a> {
    pub(crate) fn slot(&self) -> &'a RowSetSlot {
        self.slot
    }

    pub fn stats(&self) -> RowSetStats {
        self.slot.stats
    }

    /// The rows, one `u32` lane each. `None` for an empty set, and only
    /// otherwise if the member was removed from under its row set, which
    /// the pool's own remove and upsert reject.
    pub fn rows(&self) -> Option<ColumnHandle> {
        self.pool.handle_for(self.slot.rows.as_deref()?)
    }
}

/// Lightweight handle handed out to the chart layer. `generation` lets
/// callers detect a stale handle after any invalidating pool mutation.
///
/// Only the pool issues handles: the fields are private, so a handle names
/// an allocation the pool made (#497). Read them with the getters.
#[derive(Debug, Clone, Copy)]
pub struct ColumnHandle {
    pub(crate) generation: u32,
    pub(crate) offset: u64,
    pub(crate) byte_size: u64,
    pub(crate) len_values: usize,
    /// The words one value takes in the pool, as the column's slot records
    /// them (#630). Streamed columns are always `Pair`.
    pub(crate) lanes: crate::ColumnLanes,
    /// The index, in its column, of the value at `offset`: 0 for a whole
    /// column. A streamed view can start inside a column (the source cache
    /// lends ranges of whole cached columns); its column's header stays at
    /// the column's start, `first` values before `offset` (#630).
    pub(crate) first: u64,
}

/// A pool reads its own column statistics: the fits of [`crate::Chart`]
/// take a pool or anything that holds one, such as the [`crate::Renderer`]
/// (#497) or a provisional pool a replacement lends.
impl AsRef<ColumnPool> for ColumnPool {
    fn as_ref(&self) -> &ColumnPool {
        self
    }
}

impl ColumnHandle {
    /// The pool generation the handle was issued at: it is stale once the
    /// pool's generation moves past it.
    pub fn generation(&self) -> u32 {
        self.generation
    }

    /// The column's byte offset in the pool buffer.
    pub fn offset(&self) -> u64 {
        self.offset
    }

    /// The byte offset of the first value of the handle's whole column: the
    /// header (#630) is the `COLUMN_HEADER_BYTES` before it. A storage
    /// reader takes this lane base and reads value `first() + i`, so it
    /// finds the header at `base - 4` for every handle.
    pub(crate) fn column_offset(&self) -> u64 {
        self.offset - self.first * u64::from(self.lane_words()) * 4
    }

    /// The handle's first value's index in its column (see `first`).
    pub(crate) fn first(&self) -> u64 {
        self.first
    }

    /// The column's size in bytes.
    pub fn byte_size(&self) -> u64 {
        self.byte_size
    }

    /// The number of values the column holds.
    pub fn len_values(&self) -> usize {
        self.len_values
    }

    /// The f32 words one value takes in the pool: 2 for a pair, 1 for a
    /// single lane (#630).
    pub(crate) fn lane_words(&self) -> u32 {
        match self.lanes {
            crate::ColumnLanes::Pair => 2,
            crate::ColumnLanes::Single => 1,
        }
    }

    /// The bytes one value takes in the pool: 8 for a pair, 4 for a single
    /// lane (#630). A vertex binding steps by this, and a draw that starts a
    /// binding some values into the column shifts by multiples of it.
    pub(crate) fn value_bytes(&self) -> u64 {
        u64::from(self.lane_words()) * 4
    }

    /// Pass directly into `pool.buffer().slice(byte_range)`.
    pub fn byte_range(&self) -> std::ops::Range<u64> {
        self.offset..(self.offset + self.byte_size)
    }
}

/// Allocation failure modes.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum AllocError {
    /// No free region is large enough (try defrag then retry).
    OutOfSpace {
        requested: u64,
        largest_free: u64,
        total_free: u64,
    },
    /// Requested GPU buffer is larger than the device can allocate.
    ResourceLimit {
        resource: &'static str,
        requested: u64,
        limit: u64,
    },
    /// A requested allocation would exceed the host-declared renderer budget.
    BudgetExceeded {
        resource: &'static str,
        requested: u64,
        limit: u64,
    },
    /// Resource creation failed despite satisfying static device limits.
    AllocationFailed {
        resource: &'static str,
        reason: String,
    },
    /// A column with this id already exists.
    DuplicateId(ColumnId),
    /// Source has length zero.
    EmptySource,
    /// A monotonic identity counter cannot advance without wrapping.
    CounterExhausted { counter: &'static str },
    /// An internal invariant of the pool did not hold. This is a figgy bug,
    /// reported as an error instead of a panic (#152).
    Internal { invariant: &'static str },
    /// The GPU reported an error while the pool created or wrote a resource.
    Gpu {
        resource: &'static str,
        reason: String,
    },
    /// The id names a member column of a resident record, ragged or triangle
    /// column. A member is replaced or removed only through its owner (#152).
    MemberColumn(ColumnId),
}

impl std::fmt::Display for AllocError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AllocError::OutOfSpace {
                requested,
                largest_free,
                total_free,
            } => write!(
                f,
                "ColumnPool out of space: need {} bytes, largest free = {}, total free = {}",
                requested, largest_free, total_free
            ),
            AllocError::ResourceLimit {
                resource,
                requested,
                limit,
            } => write!(
                f,
                "{resource} exceeds GPU buffer limit: requested {requested}, limit {limit}"
            ),
            AllocError::BudgetExceeded {
                resource,
                requested,
                limit,
            } => write!(
                f,
                "{resource} exceeds renderer memory budget: requested {requested}, limit {limit}"
            ),
            AllocError::AllocationFailed { resource, reason } => {
                write!(f, "{resource} allocation failed: {reason}")
            }
            AllocError::DuplicateId(id) => write!(
                f,
                "ColumnPool duplicate id: {id}; replace the column with upsert_column, or \
                 remove_column it first"
            ),
            AllocError::EmptySource => write!(f, "ColumnPool: empty source not allowed"),
            AllocError::CounterExhausted { counter } => {
                write!(f, "ColumnPool {counter} exhausted")
            }
            AllocError::Internal { invariant } => {
                write!(f, "ColumnPool internal invariant failed: {invariant}")
            }
            AllocError::Gpu { resource, reason } => {
                write!(f, "ColumnPool {resource}: GPU error: {reason}")
            }
            AllocError::MemberColumn(id) => write!(
                f,
                "ColumnPool: {id:?} is a member column of a record, ragged or triangle \
                 column; replace or remove it through its owner"
            ),
        }
    }
}

impl std::error::Error for AllocError {}

/// GPU column slab + CPU-side offset table.
///
/// A host reads a renderer's pool through [`crate::Renderer::pool`] (#497):
/// the column statistics (`slot`, `handle_for`, `record`, `ragged`,
/// `triangles`), the capacity and the byte counts, and the fits of
/// [`crate::Chart`] take the renderer itself. The mutating calls are the
/// renderer's own: a host cannot build a pool (`new` is test support,
/// `test-internals`).
pub struct ColumnPool {
    identity: PoolIdentity,
    primary: TrackedBuffer,
    capacity: u64,
    slots: HashMap<ColumnId, ColumnSlot>,
    /// Resident records; their member columns are in `slots`.
    records: HashMap<RecordId, RecordSlot>,
    /// Resident ragged columns; their member columns are in `slots`.
    raggeds: HashMap<RaggedId, RaggedSlot>,
    /// Resident triangle index columns; their member columns are in `slots`.
    triangles: HashMap<TriangleId, TriangleSlot>,
    /// Resident row set columns (#651); their member columns are in `slots`.
    row_sets: HashMap<ColumnId, RowSetSlot>,
    /// Resident tree columns (#646); their member columns are in `slots`.
    trees: HashMap<TreeId, TreeSlot>,
    /// Resident flow columns (#678); their member columns are in `slots`.
    flows: HashMap<FlowId, FlowSlot>,
    /// Inverse category order tables (#647), one per order allocation,
    /// keyed by its address; their member columns are in `slots`.
    order_tables: HashMap<usize, OrderTableSlot>,
    /// Kept sorted by offset (coalesce and first-fit both rely on this).
    free: Vec<FreeRegion>,
    generation: u32,
    allocation_epochs: HashMap<ColumnId, u64>,
    allocation_epoch_counter: u64,
    layout_generation: u64,
    /// Ping-pong target for defrag. Lazily created on the first defrag,
    /// then alternates with `primary`.
    backup: Option<TrackedBuffer>,
    /// Whether to auto-defrag on alloc failure. Default `Manual`.
    pub defrag_policy: DefragPolicy,
    /// Whether an upload that does not fit may enlarge the pool.
    /// Default `OnAllocFailure`: the pool grows to the device's limit.
    pub growth_policy: GrowthPolicy,
    /// In a browser, the growths not yet known to be valid and the last
    /// confirmed buffer and layout they return to on failure (#869).
    #[cfg(target_arch = "wasm32")]
    pending_growth: Option<alloc::PendingGrowth>,
}

impl ColumnPool {
    /// New pool. `capacity_bytes` is rounded up to a multiple of `ALIGN`.
    /// Test support (`test-internals`, #497): a host's pool is its
    /// renderer's, read through [`crate::Renderer::pool`].
    #[cfg(feature = "test-internals")]
    pub fn new(ctx: GpuAllocCtx<'_>, capacity_bytes: u64) -> Result<Self, AllocError> {
        Self::create(ctx, capacity_bytes)
    }

    /// New pool. `capacity_bytes` is rounded up to a multiple of `ALIGN`.
    #[cfg(not(feature = "test-internals"))]
    pub(crate) fn new(ctx: GpuAllocCtx<'_>, capacity_bytes: u64) -> Result<Self, AllocError> {
        Self::create(ctx, capacity_bytes)
    }

    fn create(ctx: GpuAllocCtx<'_>, capacity_bytes: u64) -> Result<Self, AllocError> {
        let device = ctx.device;
        let max_buffer_size = buffer_ceiling(device);
        let requested = capacity_bytes.max(ALIGN);
        let capacity = try_align_up(requested, ALIGN).ok_or(AllocError::ResourceLimit {
            resource: "column pool buffer",
            requested,
            limit: max_buffer_size,
        })?;
        if capacity > max_buffer_size {
            return Err(AllocError::ResourceLimit {
                resource: "column pool buffer",
                requested: capacity,
                limit: max_buffer_size,
            });
        }
        let primary_desc = BufferDescriptor {
            label: Some("figgy column pool primary"),
            size: capacity,
            // VERTEX | STORAGE so the pool can serve both binding kinds.
            // COPY_DST for staging→primary uploads, COPY_SRC for the
            // primary→backup defrag copy.
            usage: BufferUsages::VERTEX
                | BufferUsages::STORAGE
                | BufferUsages::COPY_DST
                | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        };
        let primary =
            create_buffer_checked(device, ctx.ledger, &primary_desc, "column pool buffer")?;
        Ok(Self {
            identity: PoolIdentity::new(),
            primary,
            capacity,
            slots: HashMap::new(),
            records: HashMap::new(),
            raggeds: HashMap::new(),
            triangles: HashMap::new(),
            row_sets: HashMap::new(),
            trees: HashMap::new(),
            flows: HashMap::new(),
            order_tables: HashMap::new(),
            free: vec![FreeRegion {
                offset: 0,
                size: capacity,
            }],
            generation: 0,
            allocation_epochs: HashMap::new(),
            allocation_epoch_counter: 0,
            layout_generation: 0,
            backup: None,
            defrag_policy: DefragPolicy::Manual,
            growth_policy: GrowthPolicy::OnAllocFailure,
            #[cfg(target_arch = "wasm32")]
            pending_growth: None,
        })
    }

    pub fn capacity(&self) -> u64 {
        self.capacity
    }

    test_internals_pub! {
        fn buffer(&self) -> &Buffer {
            &self.primary
        }
    }

    pub fn generation(&self) -> u32 {
        self.generation
    }

    pub(crate) fn layout_generation(&self) -> u64 {
        self.layout_generation
    }

    /// The last allocation epoch issued: it moves on every upload of any
    /// column, so a reader that saw it unchanged knows no column changed.
    pub(crate) fn allocation_epoch_counter(&self) -> u64 {
        self.allocation_epoch_counter
    }

    pub(crate) fn allocation_epoch(&self, id: &str) -> Option<u64> {
        self.allocation_epochs.get(id).copied()
    }

    /// The ids of every resident column a host registered: record, ragged and
    /// triangle member columns are part of their owner and are left out.
    pub(crate) fn column_ids(&self) -> impl Iterator<Item = &str> + '_ {
        self.slots
            .keys()
            .map(String::as_str)
            .filter(|id| !self.is_member_column(id))
    }

    fn checked_generation_successor(&self) -> Result<u32, AllocError> {
        self.generation
            .checked_add(1)
            .ok_or(AllocError::CounterExhausted {
                counter: "public generation",
            })
    }

    fn checked_layout_successor(&self) -> Result<u64, AllocError> {
        self.layout_generation
            .checked_add(1)
            .ok_or(AllocError::CounterExhausted {
                counter: "layout generation",
            })
    }

    fn checked_allocation_epoch_successor(&self) -> Result<u64, AllocError> {
        self.allocation_epoch_counter
            .checked_add(1)
            .ok_or(AllocError::CounterExhausted {
                counter: "allocation epoch",
            })
    }

    pub fn slot(&self, id: &str) -> Option<&ColumnSlot> {
        self.slots.get(id)
    }

    test_internals_pub! {
        /// Drop all columns, records, ragged and triangle columns. The primary
        /// buffer is reused (capacity unchanged).
        /// Bumps public and layout generations; allocation epochs are removed
        /// without resetting their monotonic issuer.
        test fn clear(&mut self) -> Result<(), AllocError> {
            let next_generation = self.checked_generation_successor()?;
            let next_layout_generation = self.checked_layout_successor()?;
            self.slots.clear();
            self.records.clear();
            self.raggeds.clear();
            self.triangles.clear();
            self.row_sets.clear();
            self.trees.clear();
            self.flows.clear();
            self.order_tables.clear();
            self.allocation_epochs.clear();
            self.free.clear();
            self.free.push(FreeRegion {
                offset: 0,
                size: self.capacity,
            });
            self.generation = next_generation;
            self.layout_generation = next_layout_generation;
            Ok(())
        }
    }

    pub fn handle_for(&self, id: &str) -> Option<ColumnHandle> {
        self.slots.get(id).map(|s| ColumnHandle {
            generation: self.generation,
            offset: s.offset + COLUMN_HEADER_BYTES,
            byte_size: s.byte_size - COLUMN_HEADER_BYTES,
            len_values: s.len_values,
            lanes: s.lanes,
            first: 0,
        })
    }

    /// True if the handle is still valid for the current public pool state.
    /// Removal, replacement, relocation, or clear invalidates previously
    /// issued handles.
    pub(crate) fn is_valid_handle(&self, h: &ColumnHandle) -> bool {
        h.generation == self.generation
    }

    test_internals_pub! {
        /// Add a column to the pool with a zero-copy stream upload.
        ///
        /// When `defrag_policy == OnAllocFailure` and the first attempt returns
        /// `OutOfSpace`, this calls `defragment()` once and retries; the original
        /// `OutOfSpace` is returned if the retry still fails.
        test fn add_column(
            &mut self,
            id: ColumnId,
            source: &dyn ColumnSource,
            ctx: GpuAllocCtx<'_>,
        ) -> Result<ColumnHandle, AllocError> {
            // Only clone `id` for retry under OnAllocFailure; the default path allocates nothing extra.
            // Clone `id` only for the retry rungs; with both policies off the
            // default path allocates nothing extra.
            let defrag_retry = self.defrag_policy == DefragPolicy::OnAllocFailure;
            let grow_retry = self.growth_policy == GrowthPolicy::OnAllocFailure;
            let retry_id = (defrag_retry || grow_retry).then(|| id.clone());
            let first = self.try_add_column(id, source, ctx);
            let Err(e @ AllocError::OutOfSpace { .. }) = first else {
                return first;
            };
            let Some(rid) = retry_id else {
                return Err(e);
            };
            // Rung 1: defrag and retry.
            if defrag_retry {
                self.defragment(ctx)?;
                match self.try_add_column(rid.clone(), source, ctx) {
                    Err(AllocError::OutOfSpace { .. }) if grow_retry => {}
                    other => return other,
                }
            }
            if !grow_retry {
                return Err(e);
            }
            // Rung 2: enlarge and retry. A growth that cannot happen — ceiling,
            // budget, or a failed allocation — leaves the original OutOfSpace as
            // the answer, so what callers read does not change.
            let needed = StagedLanes::of(source.lanes(), false)
                .region_bytes(source.len())
                .unwrap_or(u64::MAX);
            if self.grow_for_pending_upload(ctx, needed).is_err() {
                return Err(e);
            }
            self.try_add_column(rid, source, ctx)
        }
    }

    test_internals_pub! {
        /// Add many columns in one transaction: **one** contiguous pool region,
        /// **one** staging buffer, **one** copy, **one** submit.
        ///
        /// This is the upload path a matrix declaration needs. Calling
        /// [`Self::add_column`] per column costs a first-fit search, a staging
        /// buffer, a command encoder and a `queue.submit` *each*; at the thousands
        /// of columns a grid has, that is the whole cost of the upload. Nothing
        /// here is matrix-specific, so any host with many columns gets the same
        /// path (design §B.2, where it is named `add_matrix_columns`).
        ///
        /// What it does **not** do, unlike the four-column demo batch it replaces:
        /// it does not duplicate the whole pool buffer, it does not stage per
        /// column, and it copies no allocator plan. The region is taken as a single
        /// reservation, so a failure rolls back by returning that one region; slots
        /// are published only once every fallible step is behind us, which is why
        /// the maps are `try_reserve`d up front rather than cloned.
        ///
        /// Every id must be new and distinct within the batch — `DuplicateId`
        /// otherwise, with nothing uploaded. An empty slice is a no-op.
        test fn add_columns(
            &mut self,
            columns: &[(&str, &dyn ColumnSource)],
            ctx: GpuAllocCtx<'_>,
        ) -> Result<(), AllocError> {
            self.begin_add_columns(columns, ctx)?.commit();
            Ok(())
        }
    }

    test_internals_pub! {
        test fn add_hilo_column(
            &mut self,
            id: ColumnId,
            source: &dyn HiLoColumnSource,
            ctx: GpuAllocCtx<'_>,
        ) -> Result<ColumnHandle, AllocError> {
            // Clone `id` only for the retry rungs; with both policies off the
            // default path allocates nothing extra.
            let defrag_retry = self.defrag_policy == DefragPolicy::OnAllocFailure;
            let grow_retry = self.growth_policy == GrowthPolicy::OnAllocFailure;
            let retry_id = (defrag_retry || grow_retry).then(|| id.clone());
            let first = self.try_add_hilo_column(id, source, ctx);
            let Err(e @ AllocError::OutOfSpace { .. }) = first else {
                return first;
            };
            let Some(rid) = retry_id else {
                return Err(e);
            };
            // Rung 1: defrag and retry.
            if defrag_retry {
                self.defragment(ctx)?;
                match self.try_add_hilo_column(rid.clone(), source, ctx) {
                    Err(AllocError::OutOfSpace { .. }) if grow_retry => {}
                    other => return other,
                }
            }
            if !grow_retry {
                return Err(e);
            }
            // Rung 2: enlarge and retry. A growth that cannot happen — ceiling,
            // budget, or a failed allocation — leaves the original OutOfSpace as
            // the answer, so what callers read does not change.
            let needed = try_align_up(
                column_raw_bytes(source.len()),
                ALIGN,
            )
            .unwrap_or(u64::MAX);
            if self.grow_for_pending_upload(ctx, needed).is_err() {
                return Err(e);
            }
            self.try_add_hilo_column(rid, source, ctx)
        }
    }

    test_internals_pub! {
        /// Failure-atomic scalar upsert when no dependent batch preparation is
        /// needed between prepare and commit.
        test fn upsert_column(
            &mut self,
            id: ColumnId,
            source: &dyn ColumnSource,
            ctx: GpuAllocCtx<'_>,
        ) -> Result<ColumnHandle, AllocError> {
            Ok(self.begin_upsert_column(id, source, ctx)?.commit())
        }
    }

    test_internals_pub! {
        /// Failure-atomic hi/lo upsert when no dependent batch preparation is
        /// needed between prepare and commit.
        test fn upsert_hilo_column(
            &mut self,
            id: ColumnId,
            source: &dyn HiLoColumnSource,
            ctx: GpuAllocCtx<'_>,
        ) -> Result<ColumnHandle, AllocError> {
            Ok(self.begin_upsert_hilo_column(id, source, ctx)?.commit())
        }
    }

    test_internals_pub! {
        /// Remove a column. Returns its region to the free list and coalesces
        /// with neighbors. Public handles are invalidated, the removed allocation
        /// epoch is discarded, and the layout generation remains unchanged.
        test fn remove_column(&mut self, id: &str) -> Result<bool, AllocError> {
            let Some(removal) = self.begin_remove_column(id)? else {
                return Ok(false);
            };
            Ok(removal.commit())
        }
    }

    test_internals_pub! {
        /// Relayout into a larger buffer and publish immediately.
        fn grow_to(
            &mut self,
            ctx: GpuAllocCtx<'_>,
            target_capacity: u64,
        ) -> Result<bool, AllocError> {
            if target_capacity < self.capacity {
                return Err(AllocError::AllocationFailed {
                    resource: "column pool growth",
                    reason: "shrinking through grow_to is not supported".into(),
                });
            }
            Ok(self.begin_relayout(ctx, target_capacity)?.commit())
        }
    }

    /// Pack every live column tightly and publish immediately.
    pub(crate) fn defragment(&mut self, ctx: GpuAllocCtx<'_>) -> Result<bool, AllocError> {
        Ok(self.begin_defragment(ctx)?.commit())
    }
}

#[cfg(test)]
mod tests;

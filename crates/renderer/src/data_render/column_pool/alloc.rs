//! Free regions, first-fit allocation, growth, relayout and defragmentation.

use super::*;

#[inline]
pub(super) fn align_up(x: u64, a: u64) -> u64 {
    (x + a - 1) & !(a - 1)
}

#[inline]
pub(super) fn try_align_up(x: u64, a: u64) -> Option<u64> {
    x.checked_add(a - 1).map(|v| v & !(a - 1))
}

pub(crate) fn out_of_space(requested: u64, free: &[FreeRegion]) -> AllocError {
    AllocError::OutOfSpace {
        requested,
        largest_free: free.iter().map(|region| region.size).max().unwrap_or(0),
        total_free: free.iter().map(|region| region.size).sum(),
    }
}

pub(crate) fn alloc_region_from(free: &mut Vec<FreeRegion>, size: u64) -> Result<u64, AllocError> {
    let Some(index) = free.iter().position(|region| region.size >= size) else {
        return Err(out_of_space(size, free));
    };
    let region = free[index];
    let offset = region.offset;
    if region.size == size {
        free.remove(index);
    } else {
        free[index] = FreeRegion {
            offset: region.offset + size,
            size: region.size - size,
        };
    }
    Ok(offset)
}

pub(crate) fn coalesce_regions(free: &mut Vec<FreeRegion>) {
    if free.len() < 2 {
        return;
    }
    free.sort_by_key(|region| region.offset);
    let mut merged: Vec<FreeRegion> = Vec::with_capacity(free.len());
    for region in free.drain(..) {
        if let Some(last) = merged.last_mut()
            && last.offset + last.size == region.offset
        {
            last.size += region.size;
            continue;
        }
        merged.push(region);
    }
    *free = merged;
}

/// A free region. Adjacent regions are merged on coalesce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FreeRegion {
    pub offset: u64,
    pub size: u64,
}

#[derive(Clone, Copy)]
pub(super) enum RegionReservationRollback {
    ExactFit,
    Split,
}

/// A first-fit allocation that restores the free list unless committed.
///
/// This guard deliberately borrows only the free-list field. The upload path
/// can therefore prepare staging data and publish the slot while the
/// reservation remains armed, and any error or unwind before publication
/// restores the allocator to its exact prior ordering and contents.
#[must_use = "dropping an uncommitted reservation restores the free list"]
pub(super) struct RegionReservation<'a> {
    pub(super) free: &'a mut Vec<FreeRegion>,
    pub(super) index: usize,
    pub(super) original: FreeRegion,
    pub(super) rollback: RegionReservationRollback,
    /// Cleared by `commit` and `into_undo`; an armed guard restores the
    /// free list when dropped.
    pub(super) armed: bool,
}

/// The free-list edit `alloc_region` made, in undo form.
///
/// A transaction that outlives the reservation guard — the free list is one
/// field of the pool, and a guard holding the whole pool cannot also hold a
/// borrow of that field — takes this record instead and replays it if it has
/// to roll back.
pub(super) struct RegionUndo {
    pub(super) index: usize,
    pub(super) original: FreeRegion,
    pub(super) rollback: RegionReservationRollback,
}

impl RegionUndo {
    pub(super) fn apply(self, free: &mut Vec<FreeRegion>) {
        match self.rollback {
            // The reservation's exclusive borrow (or the guard that holds
            // the pool) keeps the list exactly as `alloc_region` left it, so
            // `index` is in range. Rollback runs from `Drop` and cannot
            // report an error, so the index is bounded rather than trusted.
            RegionReservationRollback::ExactFit => {
                // `remove` retained enough Vec capacity for this insertion,
                // so rollback itself does not allocate.
                free.insert(self.index.min(free.len()), self.original);
            }
            RegionReservationRollback::Split => {
                if let Some(region) = free.get_mut(self.index) {
                    *region = self.original;
                }
            }
        }
    }
}

impl RegionReservation<'_> {
    pub(super) fn offset(&self) -> u64 {
        self.original.offset
    }

    #[cfg(any(test, feature = "test-internals"))]
    pub(super) fn commit(mut self) {
        self.armed = false;
    }

    /// Defuse the guard and hand back its undo record.
    ///
    /// The free list stays edited; the caller becomes responsible for replaying
    /// the record if its own transaction fails.
    pub(super) fn into_undo(mut self) -> RegionUndo {
        self.armed = false;
        RegionUndo {
            index: self.index,
            original: self.original,
            rollback: self.rollback,
        }
    }
}

impl Drop for RegionReservation<'_> {
    fn drop(&mut self) {
        if self.armed {
            self.armed = false;
            RegionUndo {
                index: self.index,
                original: self.original,
                rollback: self.rollback,
            }
            .apply(&mut *self.free);
        }
    }
}

pub(super) fn alloc_region(
    free: &mut Vec<FreeRegion>,
    size: u64,
) -> Result<RegionReservation<'_>, AllocError> {
    let Some(index) = free.iter().position(|region| region.size >= size) else {
        return Err(out_of_space(size, free));
    };
    let original = free[index];
    let rollback = if original.size == size {
        free.remove(index);
        RegionReservationRollback::ExactFit
    } else {
        free[index] = FreeRegion {
            offset: original.offset + size,
            size: original.size - size,
        };
        RegionReservationRollback::Split
    };
    Ok(RegionReservation {
        free,
        index,
        original,
        rollback,
        armed: true,
    })
}

/// Auto-defrag policy. No `Default` impl — figgy avoids the `Default` trait;
/// callers set this explicitly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefragPolicy {
    /// No automatic defrag. Caller must invoke `defragment()` directly.
    Manual,
    /// On `add_column`'s `OutOfSpace`, attempt one defrag and retry. If that
    /// still fails, the original `OutOfSpace` is returned.
    OnAllocFailure,
}

/// Whether the pool may enlarge itself when an upload does not fit.
///
/// Default is [`GrowthPolicy::OnAllocFailure`]: a registered column is
/// refused only when the device or the budget cannot hold it.
/// [`GrowthPolicy::Fixed`] keeps a fixed capacity for hosts that want it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrowthPolicy {
    /// Never enlarge. A full pool reports `OutOfSpace`.
    Fixed,
    /// After a defrag retry still does not fit, relayout into a larger buffer
    /// and retry once. Bounded by the device ceiling and the caller's budget;
    /// if growth cannot happen the original `OutOfSpace` is returned unchanged.
    OnAllocFailure,
}

/// Bytes of the header in front of every resident column's values (#630):
/// four words, `[lane words, 0, value count, 0]`. A column's region starts
/// with it and its values start this many bytes in, so a shader finds the
/// lane words at `base - 4` of the values' lane base.
pub(crate) const COLUMN_HEADER_BYTES: u64 = 16;

/// One column's unpadded byte size: the header and its `(hi, lo)` pairs.
pub(super) fn column_raw_bytes(len_values: usize) -> u64 {
    (len_values as u64)
        .saturating_mul(COLUMN_VALUE_BYTES as u64)
        .saturating_add(COLUMN_HEADER_BYTES)
}

/// [`column_raw_bytes`], or `None` on overflow.
pub(super) fn checked_column_raw_bytes(len_values: usize) -> Option<u64> {
    (len_values as u64)
        .checked_mul(COLUMN_VALUE_BYTES as u64)?
        .checked_add(COLUMN_HEADER_BYTES)
}

/// The header of a column of `len_values` values stored with `lane_words`
/// words per value (#630): `[lane words, 0, value count, 0]`, as the pool
/// and the column's staging hold it. The value count saturates at
/// `u32::MAX`; no reader takes the count from the header.
pub(super) fn column_header(lane_words: u32, len_values: usize) -> [u8; 16] {
    let count = u32::try_from(len_values).unwrap_or(u32::MAX).to_le_bytes();
    let mut header = [0u8; 16];
    header[..4].copy_from_slice(&lane_words.to_le_bytes());
    header[8..12].copy_from_slice(&count);
    header
}

/// One pair column's padded footprint inside the pool, or `None` on
/// overflow. A source column's footprint is its [`StagedLanes::region_bytes`].
pub(super) fn column_region_bytes(len_values: usize) -> Option<u64> {
    try_align_up(column_raw_bytes(len_values), ALIGN)
}

/// Total region a batch occupies, with the per-column limit checks.
/// `index_column` is the column stored as index lanes.
///
/// Each column is padded to `ALIGN`, so every per-column offset inside the
/// region is aligned without a second pass.
pub(super) fn batch_region_bytes(
    columns: &[(&str, &dyn ColumnSource)],
    ceiling: u64,
    index_column: Option<usize>,
) -> Result<u64, AllocError> {
    let mut total = 0u64;
    for (index, (_, source)) in columns.iter().enumerate() {
        let len_values = source.len();
        if len_values == 0 {
            return Err(AllocError::EmptySource);
        }
        let lanes = StagedLanes::of(source.lanes(), index_column == Some(index));
        let byte_size = lanes
            .region_bytes(len_values)
            .ok_or(AllocError::ResourceLimit {
                resource: "batch column staging buffer",
                requested: lanes.raw_bytes(len_values),
                limit: ceiling,
            })?;
        // A single column bigger than the device can hold cannot be staged at
        // all, batched or not.
        if byte_size > ceiling {
            return Err(AllocError::ResourceLimit {
                resource: "batch column staging buffer",
                requested: byte_size,
                limit: ceiling,
            });
        }
        total = total
            .checked_add(byte_size)
            .ok_or(AllocError::ResourceLimit {
                resource: "batch column region",
                requested: u64::MAX,
                limit: ceiling,
            })?;
    }
    Ok(total)
}

/// One staging buffer's worth of a batch: a run of columns, where each goes
/// inside the buffer and the pool region, and where the run starts inside
/// the pool region. The staging holds the columns exactly as the region
/// does, pair and single-lane alike (#630), so a chunk uploads with one
/// copy, and one chunk covers the whole batch unless the device ceiling
/// forces a split.
pub(super) struct BatchChunk {
    pub(super) columns: std::ops::Range<usize>,
    pub(super) placements: Vec<ChunkColumn>,
    pub(super) region_offset: u64,
    /// The chunk's share of the pool region, and its staging's size.
    pub(super) byte_size: u64,
}

/// Where one batch column goes inside its chunk, decided once per column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ChunkColumn {
    /// Offset inside the chunk's share of the pool region and inside its
    /// staging buffer.
    pub(super) region: usize,
    /// The column's padded region size.
    pub(super) bytes: u64,
    pub(super) lanes: StagedLanes,
}

/// Split a batch into chunks of at most `ceiling` region bytes.
/// `index_column` is the column stored as index lanes. Each source's
/// [`ColumnSource::lanes`] is read here, once.
pub(super) fn plan_batch_chunks(
    columns: &[(&str, &dyn ColumnSource)],
    ceiling: u64,
    index_column: Option<usize>,
) -> Result<Vec<BatchChunk>, AllocError> {
    let alloc_failed = |error: std::collections::TryReserveError| AllocError::AllocationFailed {
        resource: "batch staging plan",
        reason: error.to_string(),
    };
    let mut chunks: Vec<BatchChunk> = Vec::new();
    let mut start = 0usize;
    let mut placements: Vec<ChunkColumn> = Vec::new();
    placements
        .try_reserve(columns.len())
        .map_err(alloc_failed)?;
    let mut chunk_bytes = 0u64;
    let mut region_offset = 0u64;

    for (index, (_, source)) in columns.iter().enumerate() {
        let len_values = source.len();
        let lanes = StagedLanes::of(source.lanes(), index_column == Some(index));
        let byte_size = lanes.region_bytes(len_values).ok_or(AllocError::Internal {
            invariant: "every batch column was sized by batch_region_bytes",
        })?;
        if chunk_bytes + byte_size > ceiling && index > start {
            chunks.try_reserve(1).map_err(alloc_failed)?;
            chunks.push(BatchChunk {
                columns: start..index,
                placements: std::mem::take(&mut placements),
                region_offset,
                byte_size: chunk_bytes,
            });
            placements
                .try_reserve(columns.len() - index)
                .map_err(alloc_failed)?;
            region_offset += chunk_bytes;
            chunk_bytes = 0;
            start = index;
        }
        placements.push(ChunkColumn {
            region: chunk_bytes as usize,
            bytes: byte_size,
            lanes,
        });
        chunk_bytes += byte_size;
    }
    chunks.try_reserve(1).map_err(alloc_failed)?;
    chunks.push(BatchChunk {
        columns: start..columns.len(),
        placements,
        region_offset,
        byte_size: chunk_bytes,
    });
    Ok(chunks)
}

pub(super) fn streamed_batch_region_bytes(
    columns: &[StreamedColumnUpload<'_>],
    ceiling: u64,
) -> Result<u64, AllocError> {
    let mut total = 0u64;
    for column in columns {
        let len_values = column.len_values;
        if len_values == 0 {
            return Err(AllocError::EmptySource);
        }
        let byte_size = column_region_bytes(len_values).ok_or(AllocError::ResourceLimit {
            resource: "streamed promotion staging buffer",
            requested: column_raw_bytes(len_values),
            limit: ceiling,
        })?;
        if byte_size > ceiling {
            return Err(AllocError::ResourceLimit {
                resource: "streamed promotion staging buffer",
                requested: byte_size,
                limit: ceiling,
            });
        }
        total = total
            .checked_add(byte_size)
            .ok_or(AllocError::ResourceLimit {
                resource: "streamed promotion batch",
                requested: u64::MAX,
                limit: ceiling,
            })?;
    }
    Ok(total)
}

pub(super) struct DefragmentRollback {
    pub(super) slots: Option<HashMap<ColumnId, ColumnSlot>>,
    pub(super) free: Vec<FreeRegion>,
    pub(super) generation: u32,
    pub(super) layout_generation: u64,
    pub(super) swapped_primary: bool,
    pub(super) candidate_was_backup: bool,
    /// Capacity to restore. A growth that rolls back must un-publish the new
    /// size along with the new buffer.
    pub(super) capacity: u64,
}

/// A provisionally-applied column-pool defragmentation.
///
/// GPU copies have already been submitted when a relocating guard is returned.
/// Returned preparation errors occur before the provisional pool is published;
/// asynchronous device failures remain governed by wgpu's device error model.
#[must_use = "dropping a ColumnDefragment rolls the provisional layout back"]
pub struct ColumnDefragment<'a> {
    pub(super) pool: &'a mut ColumnPool,
    pub(super) rollback: Option<DefragmentRollback>,
    /// Read by `changed`, which only the tests call.
    #[cfg_attr(not(any(test, feature = "test-internals")), allow(dead_code))]
    pub(super) changed: bool,
    pub(super) relocated: bool,
    pub(super) legacy_result: bool,
    /// A resized candidate cannot reuse the old-capacity slab. On commit the
    /// old primary, parked in `backup` for rollback, is released.
    pub(super) resized: bool,
    /// In a browser, the checks of a growth that starts a pending chain: the
    /// commit keeps the old primary and layout with them (#869).
    #[cfg(target_arch = "wasm32")]
    pub(super) growth_checks: Option<GrowthCheckSlot>,
}

impl ColumnDefragment<'_> {
    /// The exact pool view that will remain live after [`Self::commit`].
    pub fn pool(&self) -> &ColumnPool {
        self.pool
    }

    /// Whether any allocator state was normalized or relocated.
    #[cfg(any(test, feature = "test-internals"))]
    pub fn changed(&self) -> bool {
        self.changed
    }

    /// Whether live columns moved to a different backing layout.
    pub fn relocated(&self) -> bool {
        self.relocated
    }

    /// Publish the provisional state and return the legacy defragment result.
    pub fn commit(mut self) -> bool {
        let rollback = self.rollback.take();
        if self.resized {
            // In a browser the first growth of a chain keeps the old primary
            // and layout until its checks resolve (#869); a later growth of
            // the chain copied out of the old primary already.
            #[cfg(target_arch = "wasm32")]
            if let (Some(checks), Some(rollback)) = (self.growth_checks.take(), rollback) {
                self.pool.hold_confirmed(checks, rollback);
            }
            #[cfg(not(target_arch = "wasm32"))]
            drop(rollback);
            // The old-capacity slab cannot serve a defrag at the new size;
            // dropping it retires its bytes in the ledger.
            self.pool.backup = None;
        }
        self.legacy_result
    }
}

impl Drop for ColumnDefragment<'_> {
    fn drop(&mut self) {
        let Some(mut rollback) = self.rollback.take() else {
            return;
        };

        if let Some(mut slots) = rollback.slots.take() {
            std::mem::swap(&mut self.pool.slots, &mut slots);
        }
        std::mem::swap(&mut self.pool.free, &mut rollback.free);
        self.pool.generation = rollback.generation;
        self.pool.layout_generation = rollback.layout_generation;
        self.pool.capacity = rollback.capacity;

        if rollback.swapped_primary {
            let Some(old_primary) = self.pool.backup.take() else {
                return;
            };
            let candidate = std::mem::replace(&mut self.pool.primary, old_primary);
            if rollback.candidate_was_backup {
                self.pool.backup = Some(candidate);
            } else {
            }
        }
    }
}

/// What the checks of a browser growth chain found so far (#869): how many
/// growths were issued, how many have resolved, and whether any failed.
#[cfg(target_arch = "wasm32")]
#[derive(Clone, Copy, Default)]
pub(super) struct GrowthChecks {
    issued: u32,
    resolved: u32,
    failed: bool,
}

/// The checks of one chain, shared with the futures that resolve them.
/// Browser only: one thread, no lock.
#[cfg(target_arch = "wasm32")]
pub(super) type GrowthCheckSlot = std::rc::Rc<std::cell::Cell<GrowthChecks>>;

/// The error scopes around one browser growth's buffer and copies.
#[cfg(target_arch = "wasm32")]
pub(super) struct GrowthScopes {
    // Declared innermost first: fields drop in this order, so scopes that an
    // early return leaves unpopped come off the stack in reverse push order.
    internal: wgpu::ErrorScopeGuard,
    validation: wgpu::ErrorScopeGuard,
    out_of_memory: wgpu::ErrorScopeGuard,
}

#[cfg(target_arch = "wasm32")]
impl GrowthScopes {
    pub(super) fn push(device: &wgpu::Device) -> Self {
        let out_of_memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        Self {
            internal,
            validation,
            out_of_memory,
        }
    }

    /// Pop the scopes now, in reverse push order, and count them in `chain`,
    /// or in a new chain that is returned for the commit to hold.
    pub(super) fn pop(self, chain: Option<&GrowthCheckSlot>) -> Option<GrowthCheckSlot> {
        let internal = self.internal.pop();
        let validation = self.validation.pop();
        let out_of_memory = self.out_of_memory.pop();
        let (checks, fresh) = match chain {
            Some(chain) => (std::rc::Rc::clone(chain), None),
            None => {
                let fresh = GrowthCheckSlot::default();
                (std::rc::Rc::clone(&fresh), Some(fresh))
            }
        };
        let mut issued = checks.get();
        issued.issued += 1;
        checks.set(issued);
        wasm_bindgen_futures::spawn_local(async move {
            let failed = out_of_memory.await.is_some()
                | validation.await.is_some()
                | internal.await.is_some();
            let mut now = checks.get();
            now.resolved += 1;
            now.failed |= failed;
            checks.set(now);
        });
        fresh
    }
}

/// The last confirmed buffer and layout of a pool whose browser growths are
/// still being checked (#869): the old primary and the metadata that
/// described it. Metadata only; the column values stay on the GPU.
#[cfg(target_arch = "wasm32")]
pub(super) struct PendingGrowth {
    pub(super) checks: GrowthCheckSlot,
    pub(super) primary: TrackedBuffer,
    pub(super) capacity: u64,
    pub(super) slots: HashMap<ColumnId, ColumnSlot>,
    pub(super) free: Vec<FreeRegion>,
    pub(super) allocation_epochs: HashMap<ColumnId, u64>,
    pub(super) records: HashMap<RecordId, RecordSlot>,
    pub(super) raggeds: HashMap<RaggedId, RaggedSlot>,
    pub(super) triangles: HashMap<TriangleId, TriangleSlot>,
    pub(super) row_sets: HashMap<ColumnId, RowSetSlot>,
    pub(super) trees: HashMap<TreeId, TreeSlot>,
    pub(super) flows: HashMap<FlowId, FlowSlot>,
    pub(super) order_tables: HashMap<usize, OrderTableSlot>,
}

/// A browser growth that could not be allocated (#869): the pool is back on
/// its last confirmed buffer, without the columns written since.
#[cfg(target_arch = "wasm32")]
pub(crate) struct GrowthFailure {
    /// The capacity the failed chain had reached, in bytes.
    pub(crate) requested: u64,
    /// The capacity the pool is back to, in bytes.
    pub(crate) restored: u64,
    /// The host ids no longer resident, sorted: columns, records, ragged,
    /// triangle, tree and flow columns added, replaced or removed since.
    pub(crate) removed: std::collections::BTreeSet<ColumnId>,
}

#[cfg(target_arch = "wasm32")]
impl ColumnPool {
    /// Keep the pool's last confirmed buffer and layout (the old primary,
    /// parked in `backup`, and `rollback`'s layout) until `checks` resolve.
    fn hold_confirmed(&mut self, checks: GrowthCheckSlot, rollback: DefragmentRollback) {
        let (Some(primary), Some(slots)) = (self.backup.take(), rollback.slots) else {
            return;
        };
        self.pending_growth = Some(PendingGrowth {
            checks,
            primary,
            capacity: rollback.capacity,
            slots,
            free: rollback.free,
            // A relayout changes neither the epochs nor the composites.
            allocation_epochs: self.allocation_epochs.clone(),
            records: self.records.clone(),
            raggeds: self.raggeds.clone(),
            triangles: self.triangles.clone(),
            row_sets: self.row_sets.clone(),
            trees: self.trees.clone(),
            flows: self.flows.clone(),
            order_tables: self.order_tables.clone(),
        });
    }

    /// Whether a browser growth waits for [`Self::settle_growth`] (#869).
    pub(crate) fn growth_pending(&self) -> bool {
        self.pending_growth.is_some()
    }

    /// Settle the browser growths whose checks have resolved (#869). All
    /// valid: the confirmed buffer is released and nothing changes. One
    /// failed: the pool returns to the confirmed buffer and layout, keeps
    /// only what is unchanged since, and reports what it dropped. Still
    /// pending: nothing changes.
    pub(crate) fn settle_growth(&mut self) -> Result<Option<GrowthFailure>, AllocError> {
        let Some(pending) = self.pending_growth.as_ref() else {
            return Ok(None);
        };
        let checks = pending.checks.get();
        if !checks.failed && checks.resolved < checks.issued {
            return Ok(None);
        }
        let next_generation = self.checked_generation_successor()?;
        let next_layout_generation = self.checked_layout_successor()?;
        let Some(pending) = self.pending_growth.take() else {
            return Ok(None);
        };
        if !checks.failed {
            // Every growth is valid: the confirmed buffer goes.
            return Ok(None);
        }
        Ok(Some(self.restore_confirmed(
            pending,
            next_generation,
            next_layout_generation,
        )))
    }

    fn restore_confirmed(
        &mut self,
        pending: PendingGrowth,
        generation: u32,
        layout_generation: u64,
    ) -> GrowthFailure {
        let PendingGrowth {
            primary,
            capacity,
            mut slots,
            mut free,
            allocation_epochs,
            mut records,
            mut raggeds,
            mut triangles,
            mut row_sets,
            mut trees,
            mut flows,
            mut order_tables,
            ..
        } = pending;
        let requested = self.capacity;
        // A column is kept when it is still resident with the allocation it
        // had when the layout was confirmed: its values are in `primary`.
        let unchanged = |id: &ColumnId| {
            self.slots.contains_key(id)
                && self.allocation_epochs.get(id).is_some()
                && self.allocation_epochs.get(id) == allocation_epochs.get(id)
        };
        let mut dropped = std::collections::HashSet::new();
        for id in slots.keys() {
            if !unchanged(id) {
                dropped.insert(id.clone());
            }
        }
        // A composite is kept when it is unchanged and so is every member.
        let member_kept = |id: &ColumnId, dropped: &std::collections::HashSet<ColumnId>| {
            slots.contains_key(id) && !dropped.contains(id)
        };
        let mut members_of_dropped = Vec::new();
        records.retain(|key, record| {
            let keep = self
                .records
                .get(key)
                .is_some_and(|now| now.epoch == record.epoch)
                && record
                    .fields
                    .iter()
                    .flatten()
                    .all(|f| member_kept(f, &dropped));
            if !keep {
                members_of_dropped.extend(record.fields.iter().flatten().cloned());
            }
            keep
        });
        raggeds.retain(|key, ragged| {
            let keep = self
                .raggeds
                .get(key)
                .is_some_and(|now| now.epoch == ragged.epoch)
                && member_kept(&ragged.values, &dropped)
                && member_kept(&ragged.offsets, &dropped);
            if !keep {
                members_of_dropped.push(ragged.values.clone());
                members_of_dropped.push(ragged.offsets.clone());
            }
            keep
        });
        triangles.retain(|key, triangle| {
            let keep = self
                .triangles
                .get(key)
                .is_some_and(|now| now.epoch == triangle.epoch)
                && member_kept(&triangle.indices, &dropped);
            if !keep {
                members_of_dropped.push(triangle.indices.clone());
            }
            keep
        });
        // A row set has no epoch of its own: it is kept when it names the
        // same rows column, unchanged.
        row_sets.retain(|key, set| {
            let keep = self
                .row_sets
                .get(key)
                .is_some_and(|now| now.rows == set.rows)
                && set
                    .rows
                    .as_ref()
                    .is_none_or(|rows| member_kept(rows, &dropped));
            if !keep {
                members_of_dropped.extend(set.rows.iter().cloned());
            }
            keep
        });
        trees.retain(|key, tree| {
            let keep = self
                .trees
                .get(key)
                .is_some_and(|now| now.epoch == tree.epoch)
                && member_kept(&tree.record, &dropped);
            if !keep {
                members_of_dropped.push(tree.record.clone());
            }
            keep
        });
        flows.retain(|key, flow| {
            let keep = self
                .flows
                .get(key)
                .is_some_and(|now| now.epoch == flow.epoch)
                && member_kept(&flow.record, &dropped);
            if !keep {
                members_of_dropped.push(flow.record.clone());
            }
            keep
        });
        order_tables.retain(|key, table| {
            let keep = self.order_tables.contains_key(key) && member_kept(&table.column, &dropped);
            if !keep {
                members_of_dropped.push(table.column.clone());
            }
            keep
        });
        dropped.extend(members_of_dropped);
        for id in &dropped {
            if let Some(slot) = slots.remove(id) {
                free.push(FreeRegion {
                    offset: slot.offset,
                    size: slot.byte_size,
                });
            }
        }
        Self::coalesce_free(&mut free);
        let mut allocation_epochs = allocation_epochs;
        allocation_epochs.retain(|id, _| slots.contains_key(id));

        // What the host no longer has: every resident id and composite that
        // is not kept, named by the id the host registered.
        let mut removed = std::collections::BTreeSet::new();
        for id in self.slots.keys() {
            if !slots.contains_key(id) {
                match id.split_once(MEMBER_SEPARATOR) {
                    // An order table is the renderer's own; it is made again.
                    Some(("", _)) => {}
                    Some((owner, _)) => {
                        removed.insert(owner.to_owned());
                    }
                    None => {
                        removed.insert(id.clone());
                    }
                }
            }
        }
        for key in self
            .records
            .keys()
            .filter(|key| !records.contains_key(*key))
        {
            removed.insert(key.clone());
        }
        for key in self
            .raggeds
            .keys()
            .filter(|key| !raggeds.contains_key(*key))
        {
            removed.insert(key.clone());
        }
        for key in self
            .triangles
            .keys()
            .filter(|key| !triangles.contains_key(*key))
        {
            removed.insert(key.clone());
        }
        for key in self.trees.keys().filter(|key| !trees.contains_key(*key)) {
            removed.insert(key.clone());
        }
        for key in self.flows.keys().filter(|key| !flows.contains_key(*key)) {
            removed.insert(key.clone());
        }
        for key in self
            .row_sets
            .keys()
            .filter(|key| !row_sets.contains_key(*key))
        {
            removed.insert(key.clone());
        }

        // The failed buffers go with the old primary's replacement.
        self.backup = None;
        self.primary = primary;
        self.capacity = capacity;
        self.slots = slots;
        self.free = free;
        self.allocation_epochs = allocation_epochs;
        self.records = records;
        self.raggeds = raggeds;
        self.triangles = triangles;
        self.row_sets = row_sets;
        self.trees = trees;
        self.flows = flows;
        self.order_tables = order_tables;
        self.generation = generation;
        self.layout_generation = layout_generation;
        GrowthFailure {
            requested,
            restored: capacity,
            removed,
        }
    }
}

impl ColumnPool {
    /// The biggest single region first fit could serve from.
    pub fn largest_free_region(&self) -> u64 {
        self.free
            .iter()
            .map(|region| region.size)
            .max()
            .unwrap_or(0)
    }

    test_internals_pub! {
        /// Pack every live column tightly from offset 0 of `primary` (ping-pong).
        ///
        /// Algorithm:
        /// 1. Sort slots by current offset (preserves cache locality).
        /// 2. Compute new ALIGN-rounded packed offsets.
        /// 3. If already packed, normalize the free list to one tail region and
        ///    return false.
        /// 4. Lazily create `backup` (same capacity / usage as `primary`).
        /// 5. `copy_buffer_to_buffer` each slot from `primary[old_off..]` into
        ///    `backup[new_off..]` — all GPU-internal, no PCIe traffic.
        /// 6. Submit, then swap `primary <-> backup`.
        /// 7. Bump public and layout generations, invalidating outstanding handles.
        /// 8. Update slot offsets/generation; free list = single tail region
        ///    `[next..capacity)`.
        ///
        /// Returns true iff something actually moved (caller must re-fetch
        /// handles via `handle_for`).
        /// Repack every live column into a buffer of `target_capacity`.
        /// Equal size defragments; a different size grows or shrinks. Shrinking
        /// requires enough capacity for all live columns and uses GPU-internal
        /// copies, never a CPU data mirror.
        ///
        /// A size change drops `backup` before allocating, so the peak is the old
        /// primary plus the candidate rather than three slabs.
        fn begin_relayout(
            &mut self,
            ctx: GpuAllocCtx<'_>,
            target_capacity: u64,
        ) -> Result<ColumnDefragment<'_>, AllocError> {
            let (device, queue) = (ctx.device, ctx.queue);
            let capacity = self.plan_relayout_capacity(ctx, target_capacity)?;
            let previous_capacity = self.capacity;
            let resized = capacity != previous_capacity;
            // Empty pool with no size change: just normalize the free list.
            if self.slots.is_empty() && !resized {
                let already =
                    self.free.len() == 1 && self.free[0].offset == 0 && self.free[0].size == capacity;
                if already {
                    return Ok(ColumnDefragment {
                        pool: self,
                        rollback: None,
                        changed: false,
                        relocated: false,
                        legacy_result: false,
                        resized: false,
                        #[cfg(target_arch = "wasm32")]
                        growth_checks: None,
                    });
                }
                let next_generation = self.checked_generation_successor()?;
                let next_layout_generation = self.checked_layout_successor()?;
                let normalized_free = vec![FreeRegion {
                    offset: 0,
                    size: capacity,
                }];
                let old_free = std::mem::replace(&mut self.free, normalized_free);
                let old_generation = std::mem::replace(&mut self.generation, next_generation);
                let old_layout_generation =
                    std::mem::replace(&mut self.layout_generation, next_layout_generation);
                return Ok(ColumnDefragment {
                    pool: self,
                    rollback: Some(DefragmentRollback {
                        slots: None,
                        free: old_free,
                        generation: old_generation,
                        layout_generation: old_layout_generation,
                        swapped_primary: false,
                        candidate_was_backup: false,
                        capacity: previous_capacity,
                    }),
                    changed: true,
                    relocated: false,
                    legacy_result: true,
                    resized: false,
                    #[cfg(target_arch = "wasm32")]
                    growth_checks: None,
                });
            }

            // Pack in the current offset order.
            let mut order: Vec<ColumnId> = self.slots.keys().cloned().collect();
            order.sort_by_key(|id| self.slots[id].offset);

            let mut new_offsets: Vec<u64> = Vec::with_capacity(order.len());
            let mut next: u64 = 0;
            for id in &order {
                new_offsets.push(next);
                next = align_up(next + self.slots[id].byte_size, ALIGN);
            }

            // Already packed? Normalize free list and return false.
            let already_packed = order
                .iter()
                .zip(new_offsets.iter())
                .all(|(id, &n)| self.slots[id].offset == n);
            if already_packed && !resized {
                let tail_ok = self.free.len() <= 1
                    && self
                        .free
                        .first()
                        .is_none_or(|r| r.offset == next && r.offset + r.size == capacity);
                if tail_ok {
                    return Ok(ColumnDefragment {
                        pool: self,
                        rollback: None,
                        changed: false,
                        relocated: false,
                        legacy_result: false,
                        resized: false,
                        #[cfg(target_arch = "wasm32")]
                        growth_checks: None,
                    });
                }
                let mut normalized_free = Vec::with_capacity(usize::from(next < capacity));
                if next < capacity {
                    normalized_free.push(FreeRegion {
                        offset: next,
                        size: capacity - next,
                    });
                }
                let generation = self.generation;
                let layout_generation = self.layout_generation;
                let old_free = std::mem::replace(&mut self.free, normalized_free);
                return Ok(ColumnDefragment {
                    pool: self,
                    rollback: Some(DefragmentRollback {
                        slots: None,
                        free: old_free,
                        generation,
                        layout_generation,
                        swapped_primary: false,
                        candidate_was_backup: false,
                        capacity: previous_capacity,
                    }),
                    changed: true,
                    relocated: false,
                    legacy_result: false,
                    resized: false,
                    #[cfg(target_arch = "wasm32")]
                    growth_checks: None,
                });
            }
            let next_generation = self.checked_generation_successor()?;
            let next_layout_generation = self.checked_layout_successor()?;

            let mut planned_slots = self.slots.clone();
            for (id, &new_off) in order.iter().zip(new_offsets.iter()) {
                if let Some(slot) = planned_slots.get_mut(id) {
                    slot.offset = new_off;
                }
            }
            let mut planned_free = Vec::with_capacity(usize::from(next < capacity));
            if next < capacity {
                planned_free.push(FreeRegion {
                    offset: next,
                    size: capacity - next,
                });
            }

            // A resized pool cannot reuse a backup at the old capacity; dropping
            // it retires its bytes in the ledger.
            if resized {
                self.backup = None;
            }
            // In a browser a growth learns whether its buffer and copies are
            // valid only when these scopes resolve: the commit keeps the last
            // confirmed buffer until then (#869). Native resolves the checked
            // creation below at once, as before.
            #[cfg(target_arch = "wasm32")]
            let growth_scopes = resized.then(|| GrowthScopes::push(device));
            // Lazily create backup with the same capacity/usage as primary.
            let candidate_was_backup = self.backup.is_some();
            if self.backup.is_none() {
                let backup_desc = BufferDescriptor {
                    label: Some("figgy column pool backup"),
                    size: capacity,
                    usage: BufferUsages::VERTEX
                        | BufferUsages::STORAGE
                        | BufferUsages::COPY_DST
                        | BufferUsages::COPY_SRC,
                    mapped_at_creation: false,
                };
                let fresh_backup =
                    create_buffer_checked(device, ctx.ledger, &backup_desc, "column pool backup")?;
                self.backup = Some(fresh_backup);
            }

            // primary[old_off..] -> backup[new_off..] (GPU-internal copy).
            // The `is_none` branch above guarantees `backup` is `Some`; the
            // checked error below exists only to handle invariant violations.
            {
                let backup = self
                    .backup
                    .as_ref()
                    .ok_or_else(|| AllocError::AllocationFailed {
                        resource: "column pool defragmentation",
                        reason: "backup buffer missing after preparation".into(),
                    })?;
                let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("figgy column pool defrag"),
                });
                for (id, &new_off) in order.iter().zip(new_offsets.iter()) {
                    let slot = &self.slots[id];
                    enc.copy_buffer_to_buffer(
                        &self.primary,
                        slot.offset,
                        backup,
                        new_off,
                        slot.byte_size,
                    );
                }
                queue.submit(std::iter::once(enc.finish()));
            }
            #[cfg(target_arch = "wasm32")]
            let growth_checks = growth_scopes.and_then(|scopes| {
                let chain = self.pending_growth.as_ref().map(|pending| &pending.checks);
                scopes.pop(chain)
            });

            // primary <-> backup ping-pong swap.
            let new_primary = self
                .backup
                .take()
                .ok_or_else(|| AllocError::AllocationFailed {
                    resource: "column pool defragmentation",
                    reason: "backup buffer missing before publication".into(),
                })?;
            let old_primary = std::mem::replace(&mut self.primary, new_primary);
            self.backup = Some(old_primary);

            self.capacity = capacity;
            let old_slots = std::mem::replace(&mut self.slots, planned_slots);
            let old_free = std::mem::replace(&mut self.free, planned_free);
            let old_generation = std::mem::replace(&mut self.generation, next_generation);
            let old_layout_generation =
                std::mem::replace(&mut self.layout_generation, next_layout_generation);

            Ok(ColumnDefragment {
                pool: self,
                rollback: Some(DefragmentRollback {
                    slots: Some(old_slots),
                    free: old_free,
                    generation: old_generation,
                    layout_generation: old_layout_generation,
                    swapped_primary: true,
                    candidate_was_backup,
                    capacity: previous_capacity,
                }),
                changed: true,
                relocated: true,
                legacy_result: true,
                resized,
                #[cfg(target_arch = "wasm32")]
                growth_checks,
            })
        }
    }

    /// Enlarge before an upsert that the current layout cannot satisfy.
    ///
    /// The upsert path is the only upload route the renderer exposes, so
    /// without this the growth policy would be unreachable from every public
    /// host API. It grows by the *deficit* — what the existing machinery
    /// (a contiguous free region, or the compaction the upsert would do
    /// anyway) cannot cover — so a pool that merely needs packing is packed
    /// rather than enlarged, and the bytes-per-value ratio stays flat.
    ///
    /// With growth disabled this is a no-op; opted-in growth reports the
    /// actual budget, device, or allocation failure to its caller.
    pub(super) fn grow_for_upsert_if_needed(
        &mut self,
        id: &str,
        byte_size: u64,
        ctx: GpuAllocCtx<'_>,
    ) -> Result<(), AllocError> {
        if self.growth_policy != GrowthPolicy::OnAllocFailure {
            return Ok(());
        }
        let replaced_existing = self.slots.contains_key(id);
        let may_compact = replaced_existing || self.defrag_policy == DefragPolicy::OnAllocFailure;
        let usable = if may_compact {
            // Compaction gathers every free byte, and the bytes of the column
            // being replaced become free as part of the same transaction.
            self.free_bytes()
                .saturating_add(self.slots.get(id).map_or(0, |slot| slot.byte_size))
        } else {
            // Without compaction only one contiguous region can serve it.
            self.largest_free_region()
        };
        if usable >= byte_size {
            return Ok(());
        }
        let deficit = byte_size - usable;
        self.grow_for_pending_upload(ctx, deficit)
    }

    /// Enlarge enough to hold `needed_bytes` more, preferring to double.
    ///
    /// Doubling keeps repeated uploads from relaying out on every column; the
    /// device ceiling caps it, and the result is never below what the pending
    /// upload actually needs. `plan_relayout_capacity` still has the final say
    /// on ceiling and budget.
    pub(super) fn grow_for_pending_upload(
        &mut self,
        ctx: GpuAllocCtx<'_>,
        needed_bytes: u64,
    ) -> Result<(), AllocError> {
        let ceiling = buffer_ceiling(ctx.device);
        let minimum = self
            .capacity
            .checked_add(needed_bytes)
            .ok_or(AllocError::ResourceLimit {
                resource: "column pool growth",
                requested: u64::MAX,
                limit: ceiling,
            })?;
        let doubled = self.capacity.saturating_mul(2).max(minimum);
        let target = doubled.min(ceiling).max(minimum);
        self.grow_to(ctx, target)?;
        Ok(())
    }

    /// Resolve and validate the capacity a relayout may publish.
    ///
    /// Reads the device ceiling here, at the allocation decision, and compares
    /// it against the caller's budget minus what is already held elsewhere.
    /// The peak charged to the budget is the old buffer plus the new one,
    /// because both exist between the copy and the swap.
    pub(super) fn plan_relayout_capacity(
        &self,
        ctx: GpuAllocCtx<'_>,
        target_capacity: u64,
    ) -> Result<u64, AllocError> {
        let ceiling = buffer_ceiling(ctx.device);
        let requested = target_capacity.max(ALIGN);
        let target = try_align_up(requested, ALIGN).ok_or(AllocError::ResourceLimit {
            resource: "column pool relayout",
            requested,
            limit: ceiling,
        })?;
        let resource = if target < self.capacity {
            "column pool shrink"
        } else {
            "column pool growth"
        };
        if target < self.used_bytes().max(ALIGN) {
            return Err(AllocError::OutOfSpace {
                requested: self.used_bytes(),
                largest_free: target,
                total_free: target,
            });
        }
        if target == self.capacity {
            return Ok(target);
        }
        if target > ceiling {
            return Err(AllocError::ResourceLimit {
                resource,
                requested: target,
                limit: ceiling,
            });
        }
        if let Some(limit) = ctx.ledger.budget() {
            // The ledger holds everything the device bundle charged, this
            // pool's slab and backup and other renderers' pools included.
            // Released buffers, a dropped backup among them, stay in its
            // retired total until queue completion and cannot finance the
            // new allocation.
            let peak =
                ctx.ledger
                    .total_bytes()
                    .checked_add(target)
                    .ok_or(AllocError::BudgetExceeded {
                        resource,
                        requested: u64::MAX,
                        limit,
                    })?;
            if peak > limit {
                return Err(AllocError::BudgetExceeded {
                    resource,
                    requested: peak,
                    limit,
                });
            }
        }
        Ok(target)
    }

    test_internals_pub! {
        /// Pack every live column tightly at the current capacity.
        fn begin_defragment(
            &mut self,
            ctx: GpuAllocCtx<'_>,
        ) -> Result<ColumnDefragment<'_>, AllocError> {
            self.begin_relayout(ctx, self.capacity)
        }
    }

    /// Sort `free` by offset and merge adjacent regions.
    pub(super) fn coalesce_free(free: &mut Vec<FreeRegion>) {
        if free.len() < 2 {
            return;
        }
        free.sort_by_key(|r| r.offset);
        let mut merged: Vec<FreeRegion> = Vec::with_capacity(free.len());
        for r in free.drain(..) {
            if let Some(last) = merged.last_mut()
                && last.offset + last.size == r.offset
            {
                last.size += r.size;
                continue;
            }
            merged.push(r);
        }
        *free = merged;
    }
}

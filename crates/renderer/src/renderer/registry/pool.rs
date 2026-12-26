//! Resident admission, defragmentation and the pool's memory and maintenance.

use super::*;

impl Renderer {
    /// [`DeviceHealth::check`], after settling the pool's browser growths
    /// (#869): the entry check of every call that reads or changes the
    /// pool. A growth the browser could not allocate returns the pool to its
    /// last confirmed buffer and layout, and this call fails with
    /// [`FiggyError::GpuResourceAllocationFailed`] naming the columns to
    /// register again. Native growths are checked when made, as before.
    pub(in crate::renderer) fn check_device_and_pool(&mut self) -> Result<()> {
        #[cfg(target_arch = "wasm32")]
        self.settle_pool_growth()?;
        self.check_device()
    }

    /// [`DeviceHealth::check`] for a call that cannot settle the pool: while
    /// a browser growth is unconfirmed, only a lost device is reported, and
    /// the errors from writes into its buffer wait for the next call that
    /// settles it (#869).
    pub(in crate::renderer) fn check_device(&self) -> Result<()> {
        #[cfg(target_arch = "wasm32")]
        if self.pool.growth_pending() {
            return self.health.check_lost();
        }
        self.health.check()
    }

    #[cfg(target_arch = "wasm32")]
    fn settle_pool_growth(&mut self) -> Result<()> {
        let Some(failure) = self.pool.settle_growth()? else {
            return Ok(());
        };
        // Every chart that reads a dropped column prepares again; the rest
        // re-resolve against the restored layout through its generation.
        let invalidation =
            self.prepare_columns_invalidation(failure.removed.iter().map(String::as_str))?;
        invalidation.publish(&mut self.chart_states, &mut self.visual_revision);
        match prepare_picker_for_pool_mutation(
            &mut self.picker,
            &self.pool,
            &self.chart_states,
            true,
            &[],
        ) {
            Ok(Some(picker)) => picker.commit(),
            Ok(None) => {}
            // A picker that reads a dropped column cannot be rebuilt: it
            // goes, and the next pick builds one, as after a removal.
            Err(_) => self.picker.active = None,
        }
        self.pending_defrag = false;
        // The writes into the failed buffer raised errors of their own; this
        // report is their cause.
        let errors = self.health.take_errors();
        let mut names = String::new();
        for (index, id) in failure.removed.iter().enumerate() {
            if index > 0 {
                names.push_str(", ");
            }
            names.push_str(id);
        }
        Err(FiggyError::GpuResourceAllocationFailed {
            resource: "column pool growth",
            reason: format!(
                "the browser could not allocate a column pool of {} bytes; the pool is back \
                 to its last confirmed {} bytes, and these columns are no longer resident: \
                 [{names}]; register them again ({errors} GPU error(s) from writes into \
                 the failed buffer are part of this report)",
                failure.requested, failure.restored
            ),
        })
    }

    /// Check whether an exact resident working set fits every declared static
    /// resource constraint without allocating or mutating renderer state.
    ///
    /// The check includes ALIGN-padded column storage, upload staging, a pool
    /// compaction/growth candidate, persistent derived bytes, caller-declared
    /// transition headroom, current live resources, and resources retired but
    /// not yet released by the GPU. It also applies the current pool policies,
    /// the device's combined buffer/storage-binding ceiling, the working-set
    /// cap, and [`Self::memory_budget`].
    ///
    /// Without a host memory budget the result is fail-closed as
    /// [`ResidentAdmissionStatus::MemoryBudgetUnset`]: WebGPU exposes device
    /// limits but not free VRAM. An admissible result is not a reservation, so
    /// the eventual atomic transition must repeat allocation-time checks and
    /// remain failure-atomic.
    pub fn resident_admission(&self, request: ResidentAdmissionRequest<'_>) -> ResidentAdmission {
        use crate::data::COLUMN_VALUE_BYTES;
        use crate::data_render::column_pool::{
            ALIGN, COLUMN_HEADER_BYTES, ResidentBatchCapacityError,
        };

        let usage = self.gpu_memory_usage();
        let Some(current_gpu_bytes) = usage.checked_total_bytes() else {
            return ResidentAdmission {
                status: ResidentAdmissionStatus::ArithmeticOverflow,
                resident_column_bytes: 0,
                resident_working_set_bytes: 0,
                derived_resident_bytes: 0,
                upload_staging_bytes: 0,
                pool_capacity_before: self.pool.capacity(),
                pool_capacity_after: self.pool.capacity(),
                pool_transition_bytes: 0,
                pool_free_bytes: self.pool.free_bytes(),
                pool_largest_free_bytes: self.pool.largest_free_region(),
                current_gpu_bytes: u64::MAX,
                transition_peak_bytes: u64::MAX,
                working_set_limit_bytes: request.working_set_limit_bytes,
                memory_budget_bytes: self.gpu_ledger.budget(),
                device_buffer_limit_bytes: self
                    .caps
                    .max_buffer_size
                    .min(self.caps.max_storage_buffer_binding_size),
            };
        };
        let device_buffer_limit_bytes = self
            .caps
            .max_buffer_size
            .min(self.caps.max_storage_buffer_binding_size);
        let mut report = ResidentAdmission {
            status: ResidentAdmissionStatus::ArithmeticOverflow,
            resident_column_bytes: 0,
            resident_working_set_bytes: 0,
            derived_resident_bytes: 0,
            upload_staging_bytes: 0,
            pool_capacity_before: self.pool.capacity(),
            pool_capacity_after: self.pool.capacity(),
            pool_transition_bytes: 0,
            pool_free_bytes: self.pool.free_bytes(),
            pool_largest_free_bytes: self.pool.largest_free_region(),
            current_gpu_bytes,
            transition_peak_bytes: current_gpu_bytes,
            working_set_limit_bytes: request.working_set_limit_bytes,
            memory_budget_bytes: self.gpu_ledger.budget(),
            device_buffer_limit_bytes,
        };

        for (column, &length) in request.column_value_counts.iter().enumerate() {
            if length > u64::from(u32::MAX) || usize::try_from(length).is_err() {
                report.status =
                    ResidentAdmissionStatus::ColumnLengthLimitExceeded { column, length };
                return report;
            }
            if length == 0 {
                continue;
            }
            // Each value as a `(hi, lo)` pair, the widest storage (streamed
            // promotion always stores pairs), after the column's 16-byte
            // header (#630).
            let Some(raw_bytes) = length
                .checked_mul(COLUMN_VALUE_BYTES as u64)
                .and_then(|bytes| bytes.checked_add(COLUMN_HEADER_BYTES))
            else {
                return report;
            };
            let Some(region_bytes) = raw_bytes
                .checked_add(ALIGN - 1)
                .map(|bytes| bytes & !(ALIGN - 1))
            else {
                return report;
            };
            if region_bytes > device_buffer_limit_bytes {
                report.status = ResidentAdmissionStatus::DeviceBufferLimitExceeded;
                return report;
            }
            let Some(total) = report.resident_column_bytes.checked_add(region_bytes) else {
                return report;
            };
            report.resident_column_bytes = total;
        }
        report.upload_staging_bytes = report.resident_column_bytes;
        for (buffer, &bytes) in request.derived_buffer_sizes.iter().enumerate() {
            if bytes > device_buffer_limit_bytes {
                report.status =
                    ResidentAdmissionStatus::DerivedBufferLimitExceeded { buffer, bytes };
                return report;
            }
            let Some(total) = report.derived_resident_bytes.checked_add(bytes) else {
                return report;
            };
            report.derived_resident_bytes = total;
        }
        let Some(working_set_bytes) = report
            .resident_column_bytes
            .checked_add(report.derived_resident_bytes)
            .and_then(|bytes| bytes.checked_add(request.already_resident_working_set_bytes))
        else {
            return report;
        };
        report.resident_working_set_bytes = working_set_bytes;
        if working_set_bytes > request.working_set_limit_bytes {
            report.status = ResidentAdmissionStatus::WorkingSetLimitExceeded;
            return report;
        }

        let pool_plan = match self
            .pool
            .plan_resident_batch_capacity(report.resident_column_bytes, device_buffer_limit_bytes)
        {
            Ok(plan) => plan,
            Err(ResidentBatchCapacityError::Overflow) => return report,
            Err(ResidentBatchCapacityError::DeviceLimit) => {
                report.status = ResidentAdmissionStatus::DeviceBufferLimitExceeded;
                return report;
            }
            Err(ResidentBatchCapacityError::Policy) => {
                report.status = ResidentAdmissionStatus::PoolCapacityUnavailable;
                return report;
            }
        };
        report.pool_capacity_after = pool_plan.capacity_after;
        report.pool_transition_bytes = pool_plan.transition_bytes;

        let Some(transition_peak_bytes) = current_gpu_bytes
            .checked_add(pool_plan.transition_bytes)
            .and_then(|bytes| bytes.checked_add(report.upload_staging_bytes))
            .and_then(|bytes| bytes.checked_add(report.derived_resident_bytes))
            .and_then(|bytes| bytes.checked_add(request.transition_headroom_bytes))
        else {
            return report;
        };
        report.transition_peak_bytes = transition_peak_bytes;
        let Some(memory_budget) = self.gpu_ledger.budget() else {
            report.status = ResidentAdmissionStatus::MemoryBudgetUnset;
            return report;
        };
        report.status = if transition_peak_bytes > memory_budget {
            ResidentAdmissionStatus::MemoryBudgetExceeded
        } else {
            ResidentAdmissionStatus::Admissible
        };
        report
    }

    /// Compact every live column to the start of the pool. `true` iff
    /// anything actually moved. Test support (`test-internals`, #497): the
    /// renderer defragments on its own after a removal.
    #[cfg(any(test, feature = "test-internals"))]
    #[doc(hidden)]
    pub fn defragment(&mut self) -> Result<bool> {
        let result = self.defragment_unreported();
        self.reported(result)
    }

    pub(super) fn defragment_unreported(&mut self) -> Result<bool> {
        self.check_device_and_pool()?;
        let defragment = self.pool.begin_defragment(pool_alloc_ctx(
            &self.device,
            &self.queue,
            &self.gpu_ledger,
        ))?;
        let picker = if defragment.relocated() {
            match self.picker.active.as_ref().map(|active| active.chart_id) {
                Some(chart_id) => {
                    let state = self
                        .chart_states
                        .get(&chart_id)
                        .ok_or(FiggyError::UnknownChart { id: chart_id })?;
                    let plan = PickChartPlan::for_active_layer_in(
                        defragment.pool(),
                        &state.config,
                        &state.series,
                    )?;
                    self.picker.prepare_active_pool_mutation(
                        defragment.pool(),
                        chart_id,
                        plan,
                        &[],
                    )?
                }
                None => None,
            }
        } else {
            None
        };
        let moved = defragment.commit();
        if let Some(picker) = picker {
            picker.commit();
        }
        self.pending_defrag = false;
        Ok(moved)
    }

    /// Release the defrag backup and shrink the resident pool to the live
    /// columns (never below `minimum_capacity`). This never reads columns
    /// back to the CPU. It waits for submitted GPU work before releasing an
    /// old slab and again before reporting retired bytes as reusable. It
    /// also drops the typed data pick kernels no registered chart can
    /// dispatch any more (#363); until then a removed chart's stay for
    /// reuse. It leaves the pick ink masks (#381) alone: a removed chart's
    /// masks go with the chart, and a live chart keeps its own (#399).
    ///
    /// Call only at a host quiescence point: no unsubmitted command buffer may
    /// still reference the old pool. A failed candidate leaves live columns
    /// and picker bindings on the previous primary.
    pub async fn release_unused_pool_memory(&mut self, minimum_capacity: u64) -> Result<()> {
        let result = self
            .release_unused_pool_memory_unreported(minimum_capacity)
            .await;
        self.reported(result)
    }

    pub(super) async fn release_unused_pool_memory_unreported(
        &mut self,
        minimum_capacity: u64,
    ) -> Result<()> {
        self.wait_submitted_work().await?;
        self.release_pool_backup();
        self.wait_submitted_work().await?;
        if let Some(result) = self.relayout_pool_to_used(minimum_capacity) {
            let waited = self.wait_submitted_work().await;
            result?;
            waited?;
        }
        self.release_unused_data_pick_kernels();
        Ok(())
    }

    /// [`Self::release_unused_pool_memory`] in steps (#722), so a host that
    /// shares one renderer between several charts keeps drawing while the
    /// queue drains. Await [`PoolRelease::wait`], then hand the step to
    /// [`Self::continue_release_unused_pool_memory`], until it returns
    /// `None`. The steps release what the awaited call releases, in the
    /// same order, each after the queued work before it is done.
    pub fn begin_release_unused_pool_memory(
        &mut self,
        minimum_capacity: u64,
    ) -> Result<PoolRelease> {
        self.check_device_and_pool()?;
        Ok(self.pool_release_step(minimum_capacity, PoolReleaseStage::DropBackup))
    }

    /// Take the next step of a release once its wait is done; `None` once
    /// the release is complete.
    pub fn continue_release_unused_pool_memory(
        &mut self,
        step: PoolRelease,
    ) -> Result<Option<PoolRelease>> {
        let result = self.continue_pool_release(step);
        self.reported(result)
    }

    fn continue_pool_release(&mut self, step: PoolRelease) -> Result<Option<PoolRelease>> {
        let PoolRelease {
            minimum_capacity,
            stage,
            waited,
            ..
        } = step;
        let waited = waited.ok_or_else(|| FiggyError::StaleStateToken {
            reason: "a pool release step was continued before its wait".into(),
        });
        match stage {
            PoolReleaseStage::DropBackup => {
                self.submitted_work_waited(waited?)?;
                self.release_pool_backup();
                Ok(Some(self.pool_release_step(
                    minimum_capacity,
                    PoolReleaseStage::Relayout,
                )))
            }
            PoolReleaseStage::Relayout => {
                self.submitted_work_waited(waited?)?;
                match self.relayout_pool_to_used(minimum_capacity) {
                    Some(relayout) => {
                        Ok(Some(self.pool_release_step(
                            minimum_capacity,
                            PoolReleaseStage::Finish(relayout),
                        )))
                    }
                    None => {
                        self.release_unused_data_pick_kernels();
                        Ok(None)
                    }
                }
            }
            PoolReleaseStage::Finish(relayout) => {
                relayout?;
                self.submitted_work_waited(waited?)?;
                self.release_unused_data_pick_kernels();
                Ok(None)
            }
        }
    }

    fn pool_release_step(&self, minimum_capacity: u64, stage: PoolReleaseStage) -> PoolRelease {
        PoolRelease {
            minimum_capacity,
            stage,
            done: self.submitted_work_done(),
            health: self.health.clone(),
            waited: None,
        }
    }

    /// [`Self::release_unused_pool_memory`], polling the device on this
    /// thread for each wait.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn release_unused_pool_memory_blocking(&mut self, minimum_capacity: u64) -> Result<()> {
        let result = (|| {
            self.wait_submitted_work_blocking()?;
            self.release_pool_backup();
            self.wait_submitted_work_blocking()?;
            if let Some(result) = self.relayout_pool_to_used(minimum_capacity) {
                let waited = self.wait_submitted_work_blocking();
                result?;
                waited?;
            }
            self.release_unused_data_pick_kernels();
            Ok(())
        })();
        self.reported(result)
    }

    /// The release's first step, once the queued work is done: drop the
    /// backup slab and end the frame.
    pub(super) fn release_pool_backup(&mut self) {
        self.pool.release_backup();
        self.retire_outside_frame();
    }

    /// The release's second step, once the backup's release has completed:
    /// relayout the pool to its used bytes (at least `minimum_capacity`),
    /// and end the frame. `None` when the pool is already that small; the
    /// relayout's result otherwise, to return after its work is waited for.
    pub(super) fn relayout_pool_to_used(&mut self, minimum_capacity: u64) -> Option<Result<()>> {
        let target = self.pool.used_bytes().max(minimum_capacity);
        if target >= self.pool.capacity() {
            return None;
        }
        let result = (|| -> Result<()> {
            let relayout = self.pool.begin_relayout(
                pool_alloc_ctx(&self.device, &self.queue, &self.gpu_ledger),
                target,
            )?;
            let picker = if relayout.relocated() {
                match self.picker.active.as_ref().map(|active| active.chart_id) {
                    Some(chart_id) => {
                        let state = self
                            .chart_states
                            .get(&chart_id)
                            .ok_or(FiggyError::UnknownChart { id: chart_id })?;
                        let plan = PickChartPlan::for_active_layer_in(
                            relayout.pool(),
                            &state.config,
                            &state.series,
                        )?;
                        self.picker.prepare_active_pool_mutation(
                            relayout.pool(),
                            chart_id,
                            plan,
                            &[],
                        )?
                    }
                    None => None,
                }
            } else {
                None
            };
            relayout.commit();
            if let Some(picker) = picker {
                picker.commit();
            }
            self.pending_defrag = false;
            Ok(())
        })();
        self.retire_outside_frame();
        Some(result)
    }

    pub fn has_pending_maintenance(&self) -> bool {
        self.pending_defrag
    }

    /// Settle queued stream cancellations before a host chooses its draw path,
    /// then perform pending pool compaction. The return value reports only
    /// whether compaction changed the pool; stream retirement may also occur
    /// when it is false.
    pub fn process_pending_maintenance(&mut self) -> Result<bool> {
        let result = self.process_pending_maintenance_unreported();
        self.reported(result)
    }

    pub(super) fn process_pending_maintenance_unreported(&mut self) -> Result<bool> {
        self.check_device_and_pool()?;
        self.service_stream_requests();
        if !self.pending_defrag {
            return Ok(false);
        }
        let result = self.defragment_unreported();
        self.reported(result)
    }

    pub fn set_defrag_policy(&mut self, policy: DefragPolicy) {
        self.pool.defrag_policy = policy;
    }

    /// Whether an upload that does not fit may enlarge the pool.
    pub fn pool_growth_policy(&self) -> data_render::GrowthPolicy {
        self.pool.growth_policy
    }

    /// Let uploads that do not fit enlarge the pool, or keep the fixed-capacity
    /// behavior.
    ///
    /// `GrowthPolicy::OnAllocFailure` is the default: an upload that
    /// does not fit relayouts the pool into a larger buffer first, which
    /// invalidates every live [`ColumnHandle`] and `PreparedFrame` exactly as a
    /// defragmentation does. Growth is bounded only by the device ceiling and
    /// by [`Self::set_memory_budget`]; when it cannot happen the original
    /// `OutOfSpace` is what the caller sees. `GrowthPolicy::Fixed` keeps the
    /// capacity `try_new` was given: an upload with nowhere to go reports
    /// `OutOfSpace` and the host decides.
    pub fn set_pool_growth_policy(&mut self, policy: data_render::GrowthPolicy) {
        self.pool.growth_policy = policy;
    }

    pub fn handle_for(&self, id: &str) -> Result<ColumnHandle> {
        if self.streaming_sources.contains_key(id) {
            return Err(FiggyError::ColumnNotResident { id: id.to_owned() });
        }
        self.pool
            .handle_for(id)
            .ok_or_else(|| FiggyError::UnknownColumn { id: id.to_string() })
    }

    #[cfg(test)]
    pub(crate) fn is_valid_handle(&self, h: &ColumnHandle) -> bool {
        self.pool.is_valid_handle(h)
    }
}

/// The renderer's column statistics, for the fits of [`crate::Chart`]
/// (`chart.auto_fit_x(&renderer, "x", 0.05)`, #497).
impl AsRef<ColumnPool> for Renderer {
    fn as_ref(&self) -> &ColumnPool {
        &self.pool
    }
}

/// One value word of a column: the pool stores every value as 8 bytes (a
/// scalar column's `(hi, lo)` f32 pair, an index column's `u32` lanes;
/// `SHADER_COMMON.md` §5.14).
const COLUMN_WORD_BYTES: u64 = 8;

/// One submitted chunk of a [`Renderer::read_column_words`]: the readback
/// buffer its words were copied into, and its map.
struct ColumnWordsChunk {
    readback: crate::gpu_readback::GpuReadback,
    /// Holds the readback buffer and its ledger charge until the words are
    /// decoded.
    _buffer: TrackedBuffer,
}

impl ColumnWordsChunk {
    /// After the map: append the chunk's words to `words`, in order.
    fn finish_into(mut self, words: &mut Vec<[u8; 8]>) -> Result<()> {
        self.readback
            .finish_checked(|mapped| {
                let (pairs, _) = mapped.as_chunks::<8>();
                words.extend_from_slice(pairs);
            })
            .map_err(column_words_error)
    }
}

/// A readback failure of [`Renderer::read_column_words`].
fn column_words_error(error: crate::gpu_readback::ReadbackError) -> FiggyError {
    use crate::gpu_readback::ReadbackError;
    let reason = match error {
        ReadbackError::Poll(error) | ReadbackError::Health(error) => return error,
        ReadbackError::Canceled(error) => format!("map_async sender dropped: {error}"),
        ReadbackError::Map(error) => format!("map_async: {error:?}"),
        ReadbackError::Range(error) => format!("get_mapped_range: {error:?}"),
    };
    FiggyError::GpuResourceAllocationFailed {
        resource: "column word readback",
        reason,
    }
}

impl Renderer {
    /// The handle of field `field` of the record column `record_id` (#497),
    /// to read with [`Self::read_column_words`]. `None` when no record is
    /// registered under `record_id`, its schema has no field `field`, or
    /// the field was not supplied.
    pub fn record_field_handle(&self, record_id: &str, field: &str) -> Option<ColumnHandle> {
        self.pool.record(record_id)?.field(field)
    }

    /// The index column of the triangle column `id` (#497), three `u32`
    /// lanes per triangle in one value word each, to read with
    /// [`Self::read_column_words`]. `None` when no triangle column is
    /// registered under `id`.
    pub fn triangle_indices_handle(&self, id: &str) -> Option<ColumnHandle> {
        self.pool.triangles(id)?.indices()
    }

    /// Read back the value words at `reads` (#497): for each
    /// `(handle, index)`, value `index` of the column `handle` names, as the
    /// pool stores it, as 8 bytes (a scalar column's `(hi, lo)` f32 pair, whose
    /// sum is the value; a triangle index column's `u32` index in its first
    /// four bytes). A single-lane column (#630) stores 4 bytes per value:
    /// its word holds them first and zeros after, the `(value, 0)` pair a
    /// shader reads. The result holds one word per read, in order.
    ///
    /// Only the requested words are copied out of the GPU pool, into a
    /// readback buffer sized by the request; the values stay GPU-resident
    /// and nothing is cached (rule 2). Every read is checked before any GPU
    /// work: a handle issued before the pool's last layout change is
    /// [`FiggyError::StaleHandle`], an index past the column's end
    /// [`FiggyError::ColumnIndexOutOfRange`]. There is no cap on the number
    /// of reads (rule 10): a request larger than the device's largest
    /// buffer is read in several copies, one after the other. An empty
    /// request submits nothing. On native the bundle's poll thread completes
    /// the wait; `read_column_words_blocking` (native) polls on the calling
    /// thread instead.
    pub async fn read_column_words(&self, reads: &[(ColumnHandle, usize)]) -> Result<Vec<[u8; 8]>> {
        let read = self.begin_read_column_words(reads)?;
        let result = read.resolve().await;
        self.reported(result)
    }

    /// [`Self::read_column_words`] without holding the renderer (#722):
    /// every copy of the read is submitted now, each into a readback
    /// buffer that holds as many words as the device allows, and the
    /// returned [`ColumnWordsRead`] maps and decodes them on its own. The renderer
    /// may draw, take edits or be dropped meanwhile; the words are the
    /// values as this call read them. Refused as `read_column_words`
    /// refuses.
    pub fn begin_read_column_words(
        &self,
        reads: &[(ColumnHandle, usize)],
    ) -> Result<ColumnWordsRead> {
        let result = (|| {
            let words = self.column_words_for(reads)?;
            let per_copy = self.column_words_per_copy();
            let mut chunks = Vec::new();
            chunks
                .try_reserve_exact(reads.len().div_ceil(per_copy))
                .map_err(|error| FiggyError::StateAllocationFailed {
                    resource: "column word readback",
                    reason: error.to_string(),
                })?;
            for chunk in reads.chunks(per_copy) {
                chunks.push(self.submit_column_words(chunk)?);
            }
            Ok(ColumnWordsRead { chunks, words })
        })();
        self.reported(result)
    }

    /// [`Self::read_column_words`], polling the device on this thread until
    /// each copy completes.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_column_words_blocking(
        &self,
        reads: &[(ColumnHandle, usize)],
    ) -> Result<Vec<[u8; 8]>> {
        let result = (|| {
            let mut words = self.column_words_for(reads)?;
            for chunk in reads.chunks(self.column_words_per_copy()) {
                let mut read = self.submit_column_words(chunk)?;
                read.readback.wait_blocking().map_err(column_words_error)?;
                read.finish_into(&mut words)?;
            }
            Ok(words)
        })();
        self.reported(result)
    }

    /// Check every read before any GPU work, and reserve the result: one
    /// word per read, sized by the request and never by a column (rule 3).
    fn column_words_for(&self, reads: &[(ColumnHandle, usize)]) -> Result<Vec<[u8; 8]>> {
        self.check_device()?;
        for &read in reads {
            self.column_word_offset(read)?;
        }
        let mut words = Vec::new();
        words.try_reserve_exact(reads.len()).map_err(|error| {
            FiggyError::StateAllocationFailed {
                resource: "column word readback",
                reason: error.to_string(),
            }
        })?;
        Ok(words)
    }

    /// The most words one readback buffer holds on this device.
    fn column_words_per_copy(&self) -> usize {
        let words = self.device.limits().max_buffer_size / COLUMN_WORD_BYTES;
        usize::try_from(words).unwrap_or(usize::MAX).max(1)
    }

    /// The pool byte offset of value `index` of the column `handle` names,
    /// refused as [`Self::read_column_words`] documents.
    fn column_word_offset(&self, (handle, index): (ColumnHandle, usize)) -> Result<u64> {
        let stale = FiggyError::StaleHandle {
            generation: handle.generation(),
            current: self.pool.generation(),
        };
        if !self.pool.is_valid_handle(&handle) {
            return Err(stale);
        }
        if index >= handle.len_values() {
            return Err(FiggyError::ColumnIndexOutOfRange {
                index,
                len: handle.len_values(),
            });
        }
        let pool_size = self.pool.buffer().size();
        let value_bytes = handle.value_bytes();
        (index as u64)
            .checked_mul(value_bytes)
            .and_then(|word| handle.offset().checked_add(word))
            .filter(|offset| {
                offset
                    .checked_add(value_bytes)
                    .is_some_and(|end| end <= pool_size)
            })
            // A current handle names a region of this pool; one that does
            // not was issued by another pool.
            .ok_or(stale)
    }

    /// Copy the words of `reads` (checked, and at most
    /// [`Self::column_words_per_copy`]) into a readback buffer and request
    /// its map.
    fn submit_column_words(&self, reads: &[(ColumnHandle, usize)]) -> Result<ColumnWordsChunk> {
        let size = reads.len() as u64 * COLUMN_WORD_BYTES;
        // gpu-alloc: Readback
        let buffer = TrackedBuffer::new(
            &self.gpu_ledger,
            GpuResourceKind::Readback,
            crate::renderer::gpu_checked(&self.device, "column word readback", || {
                self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("figgy column word readback"),
                    size,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                })
            })?,
        );
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("figgy column word copy"),
            });
        // A single-lane value fills the first half of its word; the
        // readback starts zeroed, so the second lane reads 0.
        for (slot, &read) in reads.iter().enumerate() {
            encoder.copy_buffer_to_buffer(
                self.pool.buffer(),
                self.column_word_offset(read)?,
                &buffer,
                slot as u64 * COLUMN_WORD_BYTES,
                read.0.value_bytes(),
            );
        }
        self.queue.submit([encoder.finish()]);
        let readback =
            crate::gpu_readback::GpuReadback::map(&self.device, &self.health, &buffer, Some(size));
        Ok(ColumnWordsChunk {
            readback,
            _buffer: buffer,
        })
    }
}

/// A submitted [`Renderer::begin_read_column_words`] (#722): the readback
/// of every copy, held without the renderer. Dropping it abandons the
/// read.
#[must_use = "resolve the read to get the words"]
pub struct ColumnWordsRead {
    /// The read's copies, in order: one per readback buffer.
    chunks: Vec<ColumnWordsChunk>,
    words: Vec<[u8; 8]>,
}

impl ColumnWordsRead {
    /// Map each copy's readback and return the words, one per read, in the
    /// order they were asked for: as [`Renderer::read_column_words`]
    /// returns them.
    pub async fn resolve(mut self) -> Result<Vec<[u8; 8]>> {
        for mut chunk in std::mem::take(&mut self.chunks) {
            chunk.readback.wait().await.map_err(column_words_error)?;
            chunk.finish_into(&mut self.words)?;
        }
        Ok(self.words)
    }
}

/// A release of unused pool memory between two of its steps (#722): the
/// completion of the work queued before the next step, held without the
/// renderer.
#[must_use = "wait, then continue the release"]
pub struct PoolRelease {
    minimum_capacity: u64,
    stage: PoolReleaseStage,
    done: crate::gpu_readback::Completion<()>,
    health: DeviceHealth,
    waited: Option<std::result::Result<(), crate::gpu_readback::ReadbackError>>,
}

/// The step a [`PoolRelease`] takes next.
enum PoolReleaseStage {
    DropBackup,
    Relayout,
    /// The relayout's result, returned once its work is done.
    Finish(Result<()>),
}

impl PoolRelease {
    /// Resolves once the GPU has finished the work queued before this
    /// step. On native the bundle's poll thread completes it.
    pub async fn wait(&mut self) {
        if self.waited.is_none() {
            self.waited = Some(self.done.wait(&self.health).await);
        }
    }
}

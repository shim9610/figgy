//! Records, ragged columns, triangle indices and column removal.

use super::*;

impl Renderer {
    /// Insert or replace the record `id`: named scalar fields of one length,
    /// checked by name against `source.schema` and uploaded as one batch
    /// transaction (`ColumnPool::upsert_record`). Records are resident
    /// only: a streamed id is rejected, and so is an id that names a column
    /// or a ragged column. Failure-atomic, as [`Self::add_columns`]; the
    /// active picker is prepared against the final pool before publication.
    pub fn upsert_record(
        &mut self,
        id: impl Into<RecordId>,
        source: &RecordSource<'_>,
    ) -> Result<RecordId> {
        let result = self.upsert_record_unreported(id, source);
        self.reported(result)
    }

    pub(super) fn upsert_record_unreported(
        &mut self,
        id: impl Into<RecordId>,
        source: &RecordSource<'_>,
    ) -> Result<RecordId> {
        self.check_device_and_pool()?;
        let id = id.into();
        self.reject_streamed_composite(&id, "a record")?;
        let old = self
            .pool
            .record(&id)
            .map(|record| record.slot().fields.clone())
            .unwrap_or_default();
        let mut changed = [""; data_render::MAX_RECORD_FIELDS + 1];
        changed[0] = id.as_str();
        let mut count = 1usize;
        for member in old.iter().flatten() {
            changed[count] = member;
            count += 1;
        }
        let replaced = count > 1;
        let changed = &changed[..count];
        let invalidation = self.prepare_columns_invalidation(changed.iter().copied())?;
        let ctx = pool_alloc_ctx(&self.device, &self.queue, &self.gpu_ledger);
        let (picker_state, chart_states) = (&mut self.picker, &self.chart_states);
        let (relocated, picker) =
            self.pool
                .upsert_record_with(id.clone(), source, ctx, move |pool, relocated| {
                    let picker = prepare_picker_for_pool_mutation(
                        picker_state,
                        pool,
                        chart_states,
                        relocated,
                        changed,
                    )?;
                    Ok((relocated, picker))
                })?;
        invalidation.publish(&mut self.chart_states, &mut self.visual_revision);
        if let Some(picker) = picker {
            picker.commit();
        }
        self.settle_composite_defrag(relocated, replaced);
        Ok(id)
    }

    /// Insert or replace the ragged column `id`: groups of values with
    /// offsets, uploaded as one batch transaction whose write observer
    /// rejects offsets that do not start at 0, decrease, or do not end at the
    /// value count (`ColumnPool::upsert_ragged`). Resident only, as
    /// [`Self::upsert_record`].
    pub fn upsert_ragged(
        &mut self,
        id: impl Into<RaggedId>,
        source: &RaggedSource<'_>,
    ) -> Result<RaggedId> {
        let result = self.upsert_ragged_unreported(id, source);
        self.reported(result)
    }

    pub(super) fn upsert_ragged_unreported(
        &mut self,
        id: impl Into<RaggedId>,
        source: &RaggedSource<'_>,
    ) -> Result<RaggedId> {
        self.check_device_and_pool()?;
        let id = id.into();
        self.reject_streamed_composite(&id, "a ragged column")?;
        let old = self
            .pool
            .ragged(&id)
            .map(|ragged| (ragged.slot().values.clone(), ragged.slot().offsets.clone()));
        let changed_ids = match old.as_ref() {
            Some((values, offsets)) => [id.as_str(), values.as_str(), offsets.as_str()],
            None => [id.as_str(), "", ""],
        };
        let replaced = old.is_some();
        let changed = &changed_ids[..if replaced { 3 } else { 1 }];
        let invalidation = self.prepare_columns_invalidation(changed.iter().copied())?;
        let ctx = pool_alloc_ctx(&self.device, &self.queue, &self.gpu_ledger);
        let (picker_state, chart_states) = (&mut self.picker, &self.chart_states);
        let (relocated, picker) =
            self.pool
                .upsert_ragged_with(id.clone(), source, ctx, move |pool, relocated| {
                    let picker = prepare_picker_for_pool_mutation(
                        picker_state,
                        pool,
                        chart_states,
                        relocated,
                        changed,
                    )?;
                    Ok((relocated, picker))
                })?;
        invalidation.publish(&mut self.chart_states, &mut self.visual_revision);
        if let Some(picker) = picker {
            picker.commit();
        }
        self.settle_composite_defrag(relocated, replaced);
        Ok(id)
    }

    /// Delete the record `id` and free its member columns. `false` when no
    /// such record is resident.
    pub fn remove_record(&mut self, id: &str) -> Result<bool> {
        let result = self.remove_record_unreported(id);
        self.reported(result)
    }

    pub(super) fn remove_record_unreported(&mut self, id: &str) -> Result<bool> {
        self.check_device_and_pool()?;
        let Some(record) = self.pool.record(id) else {
            return Ok(false);
        };
        let old = record.slot().fields.clone();
        let mut changed = [""; data_render::MAX_RECORD_FIELDS + 1];
        changed[0] = id;
        let mut count = 1usize;
        for member in old.iter().flatten() {
            changed[count] = member;
            count += 1;
        }
        let changed = &changed[..count];
        let invalidation = self.prepare_columns_invalidation(changed.iter().copied())?;
        let (picker_state, chart_states) = (&mut self.picker, &self.chart_states);
        let picker = self.pool.remove_record_with(id, move |pool| {
            prepare_picker_for_pool_mutation(picker_state, pool, chart_states, false, changed)
        })?;
        let Some(picker) = picker else {
            return Ok(false);
        };
        invalidation.publish(&mut self.chart_states, &mut self.visual_revision);
        if let Some(picker) = picker {
            picker.commit();
        }
        self.pending_defrag = true;
        Ok(true)
    }

    /// Delete the ragged column `id` and free its two member columns.
    /// `false` when no such ragged column is resident.
    pub fn remove_ragged(&mut self, id: &str) -> Result<bool> {
        let result = self.remove_ragged_unreported(id);
        self.reported(result)
    }

    pub(super) fn remove_ragged_unreported(&mut self, id: &str) -> Result<bool> {
        self.check_device_and_pool()?;
        let Some(ragged) = self.pool.ragged(id) else {
            return Ok(false);
        };
        let (values, offsets) = (ragged.slot().values.clone(), ragged.slot().offsets.clone());
        let changed_ids = [id, values.as_str(), offsets.as_str()];
        let changed = &changed_ids[..];
        let invalidation = self.prepare_columns_invalidation(changed.iter().copied())?;
        let (picker_state, chart_states) = (&mut self.picker, &self.chart_states);
        let picker = self.pool.remove_ragged_with(id, move |pool| {
            prepare_picker_for_pool_mutation(picker_state, pool, chart_states, false, changed)
        })?;
        let Some(picker) = picker else {
            return Ok(false);
        };
        invalidation.publish(&mut self.chart_states, &mut self.visual_revision);
        if let Some(picker) = picker {
            picker.commit();
        }
        self.pending_defrag = true;
        Ok(true)
    }

    /// Insert or replace the triangle index column `id` (#210): three vertex
    /// indices per triangle, uploaded as one member column whose write
    /// observer rejects a length that is not a non-zero multiple of 3 or an
    /// index that is not an integer in `0..=u32::MAX`
    /// (`ColumnPool::upsert_triangles`). Resident only, as
    /// [`Self::upsert_record`].
    pub fn upsert_triangles(
        &mut self,
        id: impl Into<TriangleId>,
        source: &TriangleSource<'_>,
    ) -> Result<TriangleId> {
        let result = self.upsert_triangles_unreported(id, source);
        self.reported(result)
    }

    pub(super) fn upsert_triangles_unreported(
        &mut self,
        id: impl Into<TriangleId>,
        source: &TriangleSource<'_>,
    ) -> Result<TriangleId> {
        self.check_device_and_pool()?;
        let id = id.into();
        self.reject_streamed_composite(&id, "a triangle index column")?;
        let old = self
            .pool
            .triangles(&id)
            .map(|triangles| triangles.slot().indices.clone());
        let changed_ids = match old.as_deref() {
            Some(indices) => [id.as_str(), indices],
            None => [id.as_str(), ""],
        };
        let replaced = old.is_some();
        let changed = &changed_ids[..if replaced { 2 } else { 1 }];
        let invalidation = self.prepare_columns_invalidation(changed.iter().copied())?;
        let ctx = pool_alloc_ctx(&self.device, &self.queue, &self.gpu_ledger);
        let (picker_state, chart_states) = (&mut self.picker, &self.chart_states);
        let (relocated, picker) =
            self.pool
                .upsert_triangles_with(id.clone(), source, ctx, move |pool, relocated| {
                    let picker = prepare_picker_for_pool_mutation(
                        picker_state,
                        pool,
                        chart_states,
                        relocated,
                        changed,
                    )?;
                    Ok((relocated, picker))
                })?;
        invalidation.publish(&mut self.chart_states, &mut self.visual_revision);
        if let Some(picker) = picker {
            picker.commit();
        }
        self.settle_composite_defrag(relocated, replaced);
        Ok(id)
    }

    /// Delete the triangle index column `id` and free its member column.
    /// `false` when no such column is resident.
    pub fn remove_triangles(&mut self, id: &str) -> Result<bool> {
        let result = self.remove_triangles_unreported(id);
        self.reported(result)
    }

    pub(super) fn remove_triangles_unreported(&mut self, id: &str) -> Result<bool> {
        self.check_device_and_pool()?;
        let Some(triangles) = self.pool.triangles(id) else {
            return Ok(false);
        };
        let indices = triangles.slot().indices.clone();
        let changed_ids = [id, indices.as_str()];
        let changed = &changed_ids[..];
        let invalidation = self.prepare_columns_invalidation(changed.iter().copied())?;
        let (picker_state, chart_states) = (&mut self.picker, &self.chart_states);
        let picker = self.pool.remove_triangles_with(id, move |pool| {
            prepare_picker_for_pool_mutation(picker_state, pool, chart_states, false, changed)
        })?;
        let Some(picker) = picker else {
            return Ok(false);
        };
        invalidation.publish(&mut self.chart_states, &mut self.visual_revision);
        if let Some(picker) = picker {
            picker.commit();
        }
        self.pending_defrag = true;
        Ok(true)
    }

    /// Insert or replace the tree column `id` (#646): one row per node, in
    /// pre-order, each its parent's row or [`crate::TREE_ROOT`]. The
    /// renderer reads the parent source once, in row order, while it lays
    /// the tree out into the column's one member (its layout record), and
    /// rejects parents that are not integers, out of order, not in
    /// pre-order or that do not start with a root (`ColumnPool::upsert_tree`).
    /// Resident only, as [`Self::upsert_record`]; a streamed id is refused,
    /// and a build without the `hierarchy` feature refuses every tree.
    pub fn upsert_tree(
        &mut self,
        id: impl Into<crate::data_render::TreeId>,
        source: &crate::TreeSource<'_>,
    ) -> Result<crate::data_render::TreeId> {
        let result = self.upsert_tree_unreported(id, source);
        self.reported(result)
    }

    pub(super) fn upsert_tree_unreported(
        &mut self,
        id: impl Into<crate::data_render::TreeId>,
        source: &crate::TreeSource<'_>,
    ) -> Result<crate::data_render::TreeId> {
        self.check_device_and_pool()?;
        let id = id.into();
        // A build without trees draws none, so it holds no tree column
        // either (#620).
        if !cfg!(feature = "hierarchy") {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: id,
                kind: crate::RuleKind::FeatureDisabled {
                    feature: "hierarchy".into(),
                },
            });
        }
        if self.streaming_sources.contains_key(&id) {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: id.clone(),
                kind: crate::RuleKind::StreamedTree,
            });
        }
        let old = self.pool.tree(&id).map(|tree| tree.slot().record.clone());
        let changed_ids = match old.as_deref() {
            Some(record) => [id.as_str(), record],
            None => [id.as_str(), ""],
        };
        let replaced = old.is_some();
        let changed = &changed_ids[..if replaced { 2 } else { 1 }];
        let invalidation = self.prepare_columns_invalidation(changed.iter().copied())?;
        let ctx = pool_alloc_ctx(&self.device, &self.queue, &self.gpu_ledger);
        let (picker_state, chart_states) = (&mut self.picker, &self.chart_states);
        let (relocated, picker) =
            self.pool
                .upsert_tree_with(id.clone(), source, ctx, move |pool, relocated| {
                    let picker = prepare_picker_for_pool_mutation(
                        picker_state,
                        pool,
                        chart_states,
                        relocated,
                        changed,
                    )?;
                    Ok((relocated, picker))
                })?;
        invalidation.publish(&mut self.chart_states, &mut self.visual_revision);
        if let Some(picker) = picker {
            picker.commit();
        }
        self.settle_composite_defrag(relocated, replaced);
        Ok(id)
    }

    /// Delete the tree column `id` and free its member column. `false` when
    /// no such column is resident.
    pub fn remove_tree(&mut self, id: &str) -> Result<bool> {
        let result = self.remove_tree_unreported(id);
        self.reported(result)
    }

    pub(super) fn remove_tree_unreported(&mut self, id: &str) -> Result<bool> {
        self.check_device_and_pool()?;
        let Some(tree) = self.pool.tree(id) else {
            return Ok(false);
        };
        let record = tree.slot().record.clone();
        let changed_ids = [id, record.as_str()];
        let changed = &changed_ids[..];
        let invalidation = self.prepare_columns_invalidation(changed.iter().copied())?;
        let (picker_state, chart_states) = (&mut self.picker, &self.chart_states);
        let picker = self.pool.remove_tree_with(id, move |pool| {
            prepare_picker_for_pool_mutation(picker_state, pool, chart_states, false, changed)
        })?;
        let Some(picker) = picker else {
            return Ok(false);
        };
        invalidation.publish(&mut self.chart_states, &mut self.visual_revision);
        if let Some(picker) = picker {
            picker.commit();
        }
        self.pending_defrag = true;
        Ok(true)
    }

    /// Insert or replace the flow column `id` (#678 Sankey, #677 chord): one
    /// link per row, a source node, a target node and a weight. The
    /// renderer reads the three sources once, while it lays the links out
    /// into the column's one member (its layout record): each link's place
    /// inside its nodes, in row order. It keeps each node's inflow and
    /// outflow on the CPU ([`crate::FlowStats`]) and nothing per link. A
    /// ribbon series with [`model::ribbon::RibbonSeries::flow`] draws it.
    /// Resident only: a streamed id is refused, and a build without the
    /// `ribbon` feature refuses every flow column.
    pub fn upsert_flow(
        &mut self,
        id: impl Into<crate::data_render::FlowId>,
        source: &crate::FlowSource<'_>,
    ) -> Result<crate::data_render::FlowId> {
        let result = self.upsert_flow_unreported(id, source);
        self.reported(result)
    }

    pub(super) fn upsert_flow_unreported(
        &mut self,
        id: impl Into<crate::data_render::FlowId>,
        source: &crate::FlowSource<'_>,
    ) -> Result<crate::data_render::FlowId> {
        self.health.check()?;
        let id = id.into();
        if !cfg!(feature = "ribbon") {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: id,
                kind: crate::RuleKind::FeatureDisabled {
                    feature: "ribbon".into(),
                },
            });
        }
        if self.streaming_sources.contains_key(&id) {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: id.clone(),
                kind: crate::RuleKind::StreamedFlow,
            });
        }
        let old = self.pool.flow(&id).map(|flow| flow.slot().record.clone());
        let changed_ids = match old.as_deref() {
            Some(record) => [id.as_str(), record],
            None => [id.as_str(), ""],
        };
        let replaced = old.is_some();
        let changed = &changed_ids[..if replaced { 2 } else { 1 }];
        let invalidation = self.prepare_columns_invalidation(changed.iter().copied())?;
        let ctx = pool_alloc_ctx(&self.device, &self.queue, &self.gpu_ledger);
        let (picker_state, chart_states) = (&mut self.picker, &self.chart_states);
        let (relocated, picker) =
            self.pool
                .upsert_flow_with(id.clone(), source, ctx, move |pool, relocated| {
                    let picker = prepare_picker_for_pool_mutation(
                        picker_state,
                        pool,
                        chart_states,
                        relocated,
                        changed,
                    )?;
                    Ok((relocated, picker))
                })?;
        invalidation.publish(&mut self.chart_states, &mut self.visual_revision);
        if let Some(picker) = picker {
            picker.commit();
        }
        self.settle_composite_defrag(relocated, replaced);
        Ok(id)
    }

    /// Delete the flow column `id` and free its member column. `false` when
    /// no such column is resident.
    pub fn remove_flow(&mut self, id: &str) -> Result<bool> {
        let result = self.remove_flow_unreported(id);
        self.reported(result)
    }

    pub(super) fn remove_flow_unreported(&mut self, id: &str) -> Result<bool> {
        self.health.check()?;
        let Some(flow) = self.pool.flow(id) else {
            return Ok(false);
        };
        let record = flow.slot().record.clone();
        let changed_ids = [id, record.as_str()];
        let changed = &changed_ids[..];
        let invalidation = self.prepare_columns_invalidation(changed.iter().copied())?;
        let (picker_state, chart_states) = (&mut self.picker, &self.chart_states);
        let picker = self.pool.remove_flow_with(id, move |pool| {
            prepare_picker_for_pool_mutation(picker_state, pool, chart_states, false, changed)
        })?;
        let Some(picker) = picker else {
            return Ok(false);
        };
        invalidation.publish(&mut self.chart_states, &mut self.visual_revision);
        if let Some(picker) = picker {
            picker.commit();
        }
        self.pending_defrag = true;
        Ok(true)
    }

    /// Insert or replace the fish column `id` (#674): one row per clone, in
    /// pre-order, each its parent's row or [`crate::TREE_ROOT`] and then its
    /// fraction at each of `source.times` times ([`crate::FishSource`]). The
    /// renderer reads the rows once, in order, while it lays the clones out
    /// into the column's one member (its layout record), and rejects rows
    /// that are not laid out as `FishSource` describes
    /// (`ColumnPool::upsert_fish`). Resident only; a streamed id is refused,
    /// and a build without the `hierarchy` feature refuses every fish.
    pub fn upsert_fish(
        &mut self,
        id: impl Into<crate::data_render::TreeId>,
        source: &crate::FishSource<'_>,
    ) -> Result<crate::data_render::TreeId> {
        let result = self.upsert_fish_unreported(id, source);
        self.reported(result)
    }

    pub(super) fn upsert_fish_unreported(
        &mut self,
        id: impl Into<crate::data_render::TreeId>,
        source: &crate::FishSource<'_>,
    ) -> Result<crate::data_render::TreeId> {
        self.check_device()?;
        let id = id.into();
        // A build without fish plots draws none, so it holds no fish column
        // either (#620).
        if !cfg!(feature = "hierarchy") {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: id,
                kind: crate::RuleKind::FeatureDisabled {
                    feature: "hierarchy".into(),
                },
            });
        }
        if self.streaming_sources.contains_key(&id) {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: id.clone(),
                kind: crate::RuleKind::StreamedFish,
            });
        }
        let old = self.pool.fish(&id).map(|fish| fish.slot().record.clone());
        let changed_ids = match old.as_deref() {
            Some(record) => [id.as_str(), record],
            None => [id.as_str(), ""],
        };
        let replaced = old.is_some();
        let changed = &changed_ids[..if replaced { 2 } else { 1 }];
        let invalidation = self.prepare_columns_invalidation(changed.iter().copied())?;
        let ctx = pool_alloc_ctx(&self.device, &self.queue, &self.gpu_ledger);
        let (picker_state, chart_states) = (&mut self.picker, &self.chart_states);
        let (relocated, picker) =
            self.pool
                .upsert_fish_with(id.clone(), source, ctx, move |pool, relocated| {
                    let picker = prepare_picker_for_pool_mutation(
                        picker_state,
                        pool,
                        chart_states,
                        relocated,
                        changed,
                    )?;
                    Ok((relocated, picker))
                })?;
        invalidation.publish(&mut self.chart_states, &mut self.visual_revision);
        if let Some(picker) = picker {
            picker.commit();
        }
        self.settle_composite_defrag(relocated, replaced);
        Ok(id)
    }

    /// Delete the fish column `id` and free its member column. `false` when
    /// no such column is resident.
    pub fn remove_fish(&mut self, id: &str) -> Result<bool> {
        let result = self.remove_fish_unreported(id);
        self.reported(result)
    }

    pub(super) fn remove_fish_unreported(&mut self, id: &str) -> Result<bool> {
        self.check_device()?;
        let Some(fish) = self.pool.fish(id) else {
            return Ok(false);
        };
        let record = fish.slot().record.clone();
        let changed_ids = [id, record.as_str()];
        let changed = &changed_ids[..];
        let invalidation = self.prepare_columns_invalidation(changed.iter().copied())?;
        let (picker_state, chart_states) = (&mut self.picker, &self.chart_states);
        let picker = self.pool.remove_fish_with(id, move |pool| {
            prepare_picker_for_pool_mutation(picker_state, pool, chart_states, false, changed)
        })?;
        let Some(picker) = picker else {
            return Ok(false);
        };
        invalidation.publish(&mut self.chart_states, &mut self.visual_revision);
        if let Some(picker) = picker {
            picker.commit();
        }
        self.pending_defrag = true;
        Ok(true)
    }

    /// Insert or replace the row set column `id` (#651): the rows of a
    /// series to highlight, which a series names in
    /// `SeriesConfig::highlight_rows`. The rows upload as one `u32` lane
    /// each (4 bytes per row, the only copy); the write observer rejects a
    /// row that is not an integer in `0..=u32::MAX`
    /// (`ColumnPool::upsert_row_set`). Any order, duplicates allowed, and an
    /// empty set holds no bytes. Several series and charts may name one
    /// set. Resident only, as [`Self::upsert_record`]: a host that links
    /// charts writes the rows `selected_rows` reports, mapped as it needs,
    /// here.
    pub fn upsert_row_set(
        &mut self,
        id: impl Into<ColumnId>,
        source: &RowSetSource<'_>,
    ) -> Result<ColumnId> {
        let result = self.upsert_row_set_unreported(id, source);
        self.reported(result)
    }

    pub(super) fn upsert_row_set_unreported(
        &mut self,
        id: impl Into<ColumnId>,
        source: &RowSetSource<'_>,
    ) -> Result<ColumnId> {
        self.check_device()?;
        let id = id.into();
        self.reject_streamed_composite(&id, "a row set column")?;
        let old = self
            .pool
            .row_set(&id)
            .and_then(|row_set| row_set.slot().rows.clone());
        let replaced = self.pool.row_set(&id).is_some();
        let changed_ids = match old.as_deref() {
            Some(rows) => [id.as_str(), rows],
            None => [id.as_str(), ""],
        };
        let changed = &changed_ids[..if old.is_some() { 2 } else { 1 }];
        let invalidation = self.prepare_columns_invalidation(changed.iter().copied())?;
        let ctx = pool_alloc_ctx(&self.device, &self.queue, &self.gpu_ledger);
        let (picker_state, chart_states) = (&mut self.picker, &self.chart_states);
        let (relocated, picker) =
            self.pool
                .upsert_row_set_with(id.clone(), source, ctx, move |pool, relocated| {
                    let picker = prepare_picker_for_pool_mutation(
                        picker_state,
                        pool,
                        chart_states,
                        relocated,
                        changed,
                    )?;
                    Ok((relocated, picker))
                })?;
        invalidation.publish(&mut self.chart_states, &mut self.visual_revision);
        if let Some(picker) = picker {
            picker.commit();
        }
        self.settle_composite_defrag(relocated, replaced);
        Ok(id)
    }

    /// Delete the row set column `id` and free its member column. `false`
    /// when no such column is resident. A series that still names it draws
    /// no highlight.
    pub fn remove_row_set(&mut self, id: &str) -> Result<bool> {
        let result = self.remove_row_set_unreported(id);
        self.reported(result)
    }

    pub(super) fn remove_row_set_unreported(&mut self, id: &str) -> Result<bool> {
        self.check_device()?;
        let Some(row_set) = self.pool.row_set(id) else {
            return Ok(false);
        };
        let rows = row_set.slot().rows.clone();
        let changed_ids = [id, rows.as_deref().unwrap_or("")];
        let changed = &changed_ids[..if rows.is_some() { 2 } else { 1 }];
        let invalidation = self.prepare_columns_invalidation(changed.iter().copied())?;
        let (picker_state, chart_states) = (&mut self.picker, &self.chart_states);
        let picker = self.pool.remove_row_set_with(id, move |pool| {
            prepare_picker_for_pool_mutation(picker_state, pool, chart_states, false, changed)
        })?;
        let Some(picker) = picker else {
            return Ok(false);
        };
        invalidation.publish(&mut self.chart_states, &mut self.visual_revision);
        if let Some(picker) = picker {
            picker.commit();
        }
        self.pending_defrag = true;
        Ok(true)
    }

    /// Records, ragged and triangle columns are resident only: streaming is
    /// not extended to them (CLAUDE.md rule 8).
    pub(super) fn reject_streamed_composite(&self, id: &str, kind: &str) -> Result<()> {
        if self.streaming_sources.contains_key(id) {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: id.to_owned(),
                kind: crate::RuleKind::CompositeNeedsResident {
                    kind: kind.to_string(),
                },
            });
        }
        Ok(())
    }

    /// Maintenance after a record, ragged or triangle upsert: freed old members leave
    /// holes worth compacting; a relayout without them already compacted.
    pub(super) fn settle_composite_defrag(&mut self, relocated: bool, replaced: bool) {
        if replaced {
            self.pending_defrag = true;
        } else if relocated {
            self.pending_defrag = false;
        }
    }

    /// Remove a column and cascade-remove every renderer-owned series that
    /// references it, so no registered chart can retain a freed data id.
    ///
    /// The core renderer does not rewrite `Config::legend`; legend document
    /// policy belongs to the host. The web wrapper removes rows for its
    /// auto-managed legend and preserves freely edited legend text.
    pub fn remove_column(&mut self, id: &str) -> Result<bool> {
        let result = self.remove_column_unreported(id);
        self.reported(result)
    }

    /// Remove several resident columns in one transaction (#794) and
    /// cascade-remove every renderer-owned series that reads any of them,
    /// as [`Self::remove_column`] does for one. Returns how many of `ids`
    /// were registered and removed; an id that is not registered is
    /// skipped.
    ///
    /// The pool's column table is planned once and every chart is visited
    /// once, whatever the number of ids, where removing them one at a time
    /// costs one table copy per id. All or nothing: an id twice, a record
    /// member or monotonic envelope column, or a streamed source (rule 8;
    /// [`Self::remove_column`] removes those) refuses the whole call and
    /// leaves every column, chart and selection as it was.
    pub fn remove_columns(&mut self, ids: &[&str]) -> Result<usize> {
        let result = self.remove_columns_unreported(ids);
        self.reported(result)
    }

    pub(super) fn remove_columns_unreported(&mut self, ids: &[&str]) -> Result<usize> {
        self.check_device_and_pool()?;
        self.remove_columns_impl(ids)
    }

    pub(super) fn remove_column_unreported(&mut self, id: &str) -> Result<bool> {
        self.check_device_and_pool()?;
        self.remove_column_impl(id, None)
    }

    /// Remove a column while atomically replacing one chart's config.
    ///
    /// This is the host boundary for a derived legend update caused by the
    /// series cascade. A missing column returns `false` without validating or
    /// publishing `next_config`. All fallible validation, revision, pool, and
    /// picker preparation completes before either authority is published.
    pub(crate) fn remove_column_with_chart_config(
        &mut self,
        id: &str,
        chart_id: ChartId,
        next_config: Config,
    ) -> Result<bool> {
        let result = self.remove_column_with_chart_config_unreported(id, chart_id, next_config);
        self.reported(result)
    }

    pub(super) fn remove_column_with_chart_config_unreported(
        &mut self,
        id: &str,
        chart_id: ChartId,
        next_config: Config,
    ) -> Result<bool> {
        self.check_device_and_pool()?;
        // A config that moves a monotonic series' x mapping needs its
        // group's source, which this call does not lend (#271).
        let monotonic = self
            .chart_states
            .get(&chart_id)
            .ok_or(FiggyError::UnknownChart { id: chart_id })?
            .series
            .iter()
            .any(|series| series.monotonic().is_some());
        let touched = monotonic
            && self.reconcile_monotonic(
                chart_id,
                Some(&next_config),
                None,
                Placement::Current,
                &mut lend_none,
            )?;
        let result = self.remove_column_impl(id, Some((chart_id, next_config)));
        if result.is_err() && touched {
            self.forget_monotonic_chart(chart_id);
        }
        result
    }
}

/// The first category order on `config`'s axes, its overlays' and its
/// subplots' at any depth, whose inverse table is not resident (#647).
#[cfg(any(feature = "bar", feature = "tile_matrix"))]
pub(in crate::renderer) fn missing_category_order(
    pool: &ColumnPool,
    config: &Config,
) -> Option<Arc<[u32]>> {
    let own = [
        &config.top_x,
        &config.bottom_x,
        &config.left_y,
        &config.right_y,
    ];
    let overlays = config
        .overlays
        .iter()
        .flat_map(|overlay| [&overlay.x_axis, &overlay.y_axis]);
    own.into_iter()
        .chain(overlays)
        .filter(|axis| axis.categories.is_some())
        .filter_map(|axis| axis.category_order.as_ref())
        .find(|order| !order.is_empty() && pool.order_table(order).is_none())
        .cloned()
        .or_else(|| {
            config
                .subplots
                .iter()
                .find_map(|subplot| missing_category_order(pool, &subplot.config))
        })
}

impl Renderer {
    /// Make the inverse table of every category order `config` draws on
    /// resident, and release the tables of orders no one holds any more
    /// (#647). One table per order allocation, shared by every series and
    /// track drawn on it: an order already resident costs a lookup. Runs
    /// before anything reads the tables (a prepare, a pick, an export);
    /// a reorder is a new order `Arc`, so it uploads one table and no
    /// column.
    #[cfg(any(feature = "bar", feature = "tile_matrix"))]
    pub(in crate::renderer) fn ensure_category_orders(&mut self, config: &Config) -> Result<()> {
        self.release_stale_category_orders()?;
        while let Some(order) = missing_category_order(&self.pool, config) {
            self.insert_category_order(&order)?;
        }
        Ok(())
    }

    /// [`Self::ensure_category_orders`] for the registered chart `id`.
    #[cfg(any(feature = "bar", feature = "tile_matrix"))]
    pub(in crate::renderer) fn ensure_registered_category_orders(
        &mut self,
        id: ChartId,
    ) -> Result<()> {
        self.release_stale_category_orders()?;
        while let Some(order) = self
            .chart_states
            .get(&id)
            .and_then(|state| missing_category_order(&self.pool, &state.config))
        {
            self.insert_category_order(&order)?;
        }
        Ok(())
    }

    #[cfg(not(any(feature = "bar", feature = "tile_matrix")))]
    pub(in crate::renderer) fn ensure_category_orders(&mut self, _config: &Config) -> Result<()> {
        Ok(())
    }

    #[cfg(not(any(feature = "bar", feature = "tile_matrix")))]
    pub(in crate::renderer) fn ensure_registered_category_orders(
        &mut self,
        _id: ChartId,
    ) -> Result<()> {
        Ok(())
    }

    /// Upload `order`'s inverse table, as a composite member is uploaded:
    /// the active picker is prepared against the final pool, and a
    /// relocation the upload needed is settled.
    #[cfg(any(feature = "bar", feature = "tile_matrix"))]
    fn insert_category_order(&mut self, order: &Arc<[u32]>) -> Result<()> {
        let ctx = pool_alloc_ctx(&self.device, &self.queue, &self.gpu_ledger);
        let (picker_state, chart_states) = (&mut self.picker, &self.chart_states);
        let inserted = self
            .pool
            .insert_order_table_with(order, ctx, move |pool, relocated| {
                let picker = prepare_picker_for_pool_mutation(
                    picker_state,
                    pool,
                    chart_states,
                    relocated,
                    &[],
                )?;
                Ok((relocated, picker))
            })?;
        if let Some((relocated, picker)) = inserted {
            if let Some(picker) = picker {
                picker.commit();
            }
            self.settle_composite_defrag(relocated, false);
        }
        Ok(())
    }

    /// Free the tables of orders that no configuration holds any more.
    #[cfg(any(feature = "bar", feature = "tile_matrix"))]
    fn release_stale_category_orders(&mut self) -> Result<()> {
        while let Some(column) = self.pool.stale_order_table().map(str::to_owned) {
            let (picker_state, chart_states) = (&mut self.picker, &self.chart_states);
            let picker = self.pool.remove_order_table_with(&column, move |pool| {
                prepare_picker_for_pool_mutation(picker_state, pool, chart_states, false, &[])
            })?;
            if let Some(Some(picker)) = picker {
                picker.commit();
            }
            self.pending_defrag = true;
        }
        Ok(())
    }
}

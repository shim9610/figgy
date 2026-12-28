//! Exact scalar cursor lookup through the field shader's bounded axis walk.
use super::*;
use crate::data_render::stream_field::{self as field, Action, SourceRole};

impl StreamDrawCursor {
    /// The pick tile of a cursor whose field pick an earlier check found.
    fn field_pick(&self) -> Result<&field::PickTile> {
        self.field
            .as_ref()
            .and_then(|field| field.pick.as_ref())
            .ok_or(FiggyError::internal(
                "a field pick cursor keeps its pick tile",
            ))
    }

    /// Mutable [`StreamDrawCursor::field_pick`].
    fn field_pick_mut(&mut self) -> Result<&mut field::PickTile> {
        self.field
            .as_mut()
            .and_then(|field| field.pick.as_mut())
            .ok_or(FiggyError::internal(
                "a field pick cursor keeps its pick tile",
            ))
    }
}

impl Renderer {
    pub(super) fn request_stream_field_pick(
        &mut self,
        job: StreamJob,
    ) -> StreamResult<StreamDrawRequestStatus> {
        let draw = live_runtime(&self.stream_runtime)?
            .draws
            .iter()
            .find(|draw| draw.job == job)
            .ok_or(StreamError::WrongState)?;
        if draw.field.is_none() {
            let mut state = self.new_stream_field(job, true)?;
            let budget = self.stream_field_budget(
                80 + super::field_runtime::field_upload_bytes(state.max_pairs),
            )?;
            if self
                .gpu_memory_usage()
                .total_bytes()
                .checked_add(
                    80 + field::PIXEL_BYTES
                        + 64
                        + super::field_runtime::field_upload_bytes(state.max_pairs),
                )
                .ok_or(StreamError::Overflow)?
                > budget.max_renderer_bytes
            {
                return Err(StreamError::TooLarge.into());
            }
            let draw = live_runtime(&self.stream_runtime)?.live_draw(job)?;
            let query = draw
                .auxiliary_pick
                .as_ref()
                .ok_or(StreamError::WrongState)?
                .field_query(u32::try_from(draw.series).map_err(|_| StreamError::TooLarge)?)?;
            let mut tile = field::PickTile::new(
                &self.device,
                Arc::clone(&state.resources),
                self.stream_field_budget(super::field_runtime::field_upload_bytes(
                    state.max_pairs,
                ))?,
                state.max_pairs,
                query,
            )?;
            let mut encoder = self.device.create_command_encoder(&Default::default());
            let step = tile.initialize(&mut encoder)?;
            self.queue.submit([encoder.finish()]);
            tile.commit(step)?;
            state.pick = Some(tile);
            live_runtime_mut(&mut self.stream_runtime)?
                .live_draw_mut(job)?
                .field = Some(state);
        }
        let draw = live_runtime(&self.stream_runtime)?.live_draw(job)?;
        let Action::Source(request) = draw.field_pick()?.action()? else {
            return Err(StreamError::WrongState.into());
        };
        let snapshot = draw.auto_snapshot().ok_or(StreamError::WrongState)?;
        let series = &snapshot.series[draw.series];
        let id = match request.role {
            SourceRole::Axis(0) => &series.x_column,
            SourceRole::Axis(_) => &series.y_column,
            SourceRole::ZColumn(_) => return Err(StreamError::WrongState.into()),
        }
        .clone();
        match self.request_stream_columns(
            job,
            &[StreamSourceRange {
                column: &id,
                offset: u64::from(request.start),
                len: u64::from(request.len),
            }],
        )? {
            StreamRequestStatus::Backpressure => Ok(StreamDrawRequestStatus::Backpressure),
            StreamRequestStatus::Ready(ticket) => {
                live_runtime_mut(&mut self.stream_runtime)?
                    .live_draw_mut(job)?
                    .pending = Some(ticket);
                Ok(StreamDrawRequestStatus::Ready(ticket))
            }
        }
    }

    pub(super) fn submit_stream_field_pick(
        &mut self,
        ticket: StreamTicket,
        supply: StreamSupply<'_>,
        explicit_view: Option<&ChartView>,
        target: &wgpu::Texture,
    ) -> StreamResult<wgpu::SubmissionIndex> {
        let snapshot = self.auto_stream_snapshot(ticket.job);
        let view = snapshot
            .as_ref()
            .map(|s| &s.view)
            .or(explicit_view)
            .ok_or(StreamError::WrongState)?;
        let draw = live_runtime(&self.stream_runtime)?
            .draws
            .iter()
            .find(|draw| draw.job == ticket.job)
            .ok_or(StreamError::WrongState)?;
        if draw.pending != Some(ticket)
            || target != &draw.target
            || !Arc::ptr_eq(&view.stream_revision, &draw.view_revision)
            || view.stream_revision.load(Ordering::Acquire) != draw.expected_view_revision
        {
            return Err(StreamError::Stale.into());
        }
        let Action::Source(request) = draw.field_pick()?.action()? else {
            return Err(StreamError::WrongState.into());
        };
        self.validate_stream_supply_kind(ticket, supply)?;
        let requested = self.stream_request_columns(ticket)?;
        if requested.len() != 1
            || requested[0].range.offset != u64::from(request.start)
            || requested[0].range.len != u64::from(request.len)
        {
            return Err(StreamError::InvalidRange.into());
        }
        let range = requested[0].range;
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let chunk = match self.accept_stream_supply_with_headroom(
            ticket,
            supply,
            &mut encoder,
            field::STEP_BYTES,
            None,
        ) {
            Ok(chunk) => chunk,
            Err(error) => {
                drop(encoder);
                self.retire_outside_frame();
                return Err(error);
            }
        };
        let recorded = (|| -> StreamResult<(field::RecordedStep, bool)> {
            let handle = chunk.column_handle(range)?;
            let budget = self.stream_field_budget(0)?;
            let draw = live_runtime_mut(&mut self.stream_runtime)?
                .draws
                .iter_mut()
                .find(|draw| draw.job == ticket.job)
                .ok_or(FiggyError::internal(
                    "a recorded field pick ticket's cursor is live",
                ))?;
            let (step, complete) = draw.field_pick_mut()?.record_source(
                &self.device,
                &mut encoder,
                budget,
                request,
                &chunk.work,
                u32::try_from(handle.offset / 8).map_err(|_| StreamError::TooLarge)?,
                chunk.work.shared_charge(),
            )?;
            if complete {
                draw.auxiliary_pick
                    .as_mut()
                    .ok_or(FiggyError::internal(
                        "a field pick keeps its auxiliary pick",
                    ))?
                    .reduce_field(&mut encoder)?;
            }
            Ok((step, complete))
        })();
        let (step, complete) = match recorded {
            Ok(value) => value,
            Err(error) => {
                drop((encoder, chunk));
                self.discard_stream_recording(ticket)?;
                self.retire_outside_frame();
                return Err(error);
            }
        };
        let result = self.queue_stream_recording(ticket, encoder.finish());
        drop(chunk);
        let draw = live_runtime_mut(&mut self.stream_runtime)?
            .draws
            .iter_mut()
            .find(|draw| draw.job == ticket.job)
            .ok_or(FiggyError::internal(
                "a recorded field pick ticket's cursor is live",
            ))?;
        match result {
            Ok(submission) => {
                draw.field_pick_mut()?.commit(step)?;
                draw.pending = None;
                if complete {
                    draw.auxiliary_pick
                        .as_mut()
                        .ok_or(FiggyError::internal(
                            "a field pick keeps its auxiliary pick",
                        ))?
                        .commit_field()?;
                    draw.offset = 1;
                }
                self.retire_outside_frame();
                Ok(submission)
            }
            Err(error) => {
                draw.field_pick_mut()?.discard(step)?;
                self.discard_stream_recording(ticket)?;
                self.retire_outside_frame();
                Err(error)
            }
        }
    }
}

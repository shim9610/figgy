//! The region selection of a registered chart (#684): the rows of one
//! series drawn inside a lasso or a box, placed as the nearest-datum pick
//! places them.

use super::*;

impl Renderer {
    /// [`ChartMut::select_region`].
    pub(crate) fn select_chart_region(
        &mut self,
        id: ChartId,
        request: crate::RegionSelectRequest<'_>,
    ) -> crate::Result<crate::RegionSelectTicket> {
        let result = self.select_chart_region_unreported(id, request);
        self.reported_as(result, std::convert::identity)
    }

    fn select_chart_region_unreported(
        &mut self,
        id: ChartId,
        request: crate::RegionSelectRequest<'_>,
    ) -> crate::Result<crate::RegionSelectTicket> {
        let state = self
            .chart_states
            .get(&id)
            .ok_or(crate::gpu_pick::GpuPickError::UnknownChart(id))?;
        if !state
            .series
            .iter()
            .any(|series| series.series_id == request.series_id)
        {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: request.series_id.to_string(),
                kind: crate::RuleKind::SeriesNotInChart,
            });
        }
        // The layer group the region is drawn on: the one under its first
        // vertex, as a pick at that vertex routes (a box's first corner).
        let first = match request.region {
            crate::SelectionRegion::Lasso(path) => path.first().copied(),
            crate::SelectionRegion::Box([x0, y0, _, _]) => Some([x0, y0]),
        };
        let Some(first) = first.filter(|at| at.iter().all(|c| c.is_finite())) else {
            return match first {
                // An empty lasso selects nothing; the series' length is not
                // needed to say so.
                None => Ok(crate::RegionSelectTicket::nothing(0)),
                Some(_) => Err(crate::gpu_pick::GpuPickError::InvalidRegion(
                    "a region vertex is not a finite canvas position",
                )
                .into()),
            };
        };
        self.sync_chart_map_links(id)?;
        self.ensure_registered_category_orders(id)?;
        let planned = self.plan_chart_nearest(
            id,
            GpuPickRequest::new(first, request.display_panel_px, request.display_scale, 0.0),
        )?;
        // A monotonic series has its own chart handle and never reaches
        // here; refuse one anyway rather than answer its kept points.
        if planned
            .monotonic_rows
            .iter()
            .any(|rows| rows.series_id == request.series_id)
        {
            return Err(crate::gpu_pick::GpuPickError::RegionNotSupported {
                series_id: request.series_id.to_owned(),
                reason: "a monotonic line is not region-selectable",
            }
            .into());
        }
        let picker = &mut self.picker;
        let active_registry =
            picker
                .active
                .as_ref()
                .ok_or(crate::gpu_pick::GpuPickError::Internal(
                    "successful chart preparation publishes an active picker registry",
                ))?;
        let pipeline = match &mut picker.region {
            Some(pipeline) if pipeline.set() == planned.set => pipeline,
            slot => slot.insert(crate::gpu_pick::RegionSelectPipeline::new(planned.set)),
        };
        Ok(active_registry.engine.select_region(
            pipeline,
            &self.pool,
            request.display_scale,
            &planned.slots,
            request.series_id,
            &request.region,
        )?)
    }
}

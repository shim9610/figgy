//! Vector layers: arrows and streamline arrowheads.

use super::*;

impl PrepareContext<'_> {
    /// A series' arrows, or a streamline's arrowheads on its arc slots.
    pub(super) fn vector_layer<'a>(
        &'a self,
        s: &SeriesInputs<'a, '_>,
    ) -> Result<Option<data_render::vector::ColumnVectorLayer<'a>>> {
        let SeriesInputs {
            view,
            pipelines,
            products,
            phase,
            idx,
            cfg,
            rt,
            primitives,
            ..
        } = *s;
        let camera_binding = |mapped: bool| self.camera_binding(s, mapped);
        // Arrows: the group-2 state was resolved in `ensure_vector_scratches`
        // and is reused whole while nothing it depends on changes.
        let vector = if primitives.vector && phase.is_none() {
            let scratch =
                self.vector_cache
                    .get(cfg.series_id.as_str())
                    .ok_or(FiggyError::internal(
                        "prepare ensured this vector's scratch",
                    ))?;
            let pipeline = match scratch.input {
                data_render::vector::VectorInput::Points => {
                    pipelines.precise(PrecisePipeline::VectorPoints)
                }
                data_render::vector::VectorInput::Grid => {
                    pipelines.precise(PrecisePipeline::VectorGrid)
                }
                data_render::vector::VectorInput::Path => {
                    pipelines.precise(PrecisePipeline::VectorPath)
                }
                data_render::vector::VectorInput::Points3d => {
                    pipelines.view3d[View3dPipeline::Vector as usize].as_ref()
                }
                #[cfg(feature = "network")]
                data_render::vector::VectorInput::Edges => {
                    pipelines.precise(PrecisePipeline::VectorEdges)
                }
            }
            .ok_or(FiggyError::internal("prepare ensured vector pipeline"))?;
            // A 3D chart's arrows (#211) bind the panel's camera.
            let view3d = (scratch.input == data_render::vector::VectorInput::Points3d)
                .then(|| camera_binding(false))
                .transpose()?;
            let selected = self.edge_selection(s, scratch);
            Some(data_render::vector::ColumnVectorLayer {
                pipeline,
                transform_bg: &view.transform_bg,
                style_bg: scratch.style_bg.clone(),
                vector_bg: scratch.vector_bg.clone(),
                charge: std::borrow::Cow::Owned(Arc::clone(&scratch.charge)),
                count: scratch.count,
                indirect: None,
                view3d,
                selected,
            })
        } else if primitives.line
            && phase.is_none()
            && rt
                .streamlines()
                .is_some_and(|streamlines| streamlines.arrows.is_some())
        {
            // Streamline arrowheads: the vector glyph on the arc slots of
            // the line's arc scan, drawn indirect in the vector slot,
            // under the stroke (#51, D5). A series too short to scan has
            // no slots and draws no heads.
            let scratch =
                self.vector_cache
                    .get(cfg.series_id.as_str())
                    .ok_or(FiggyError::internal(
                        "prepare ensured this streamline's arrowhead scratch",
                    ))?;
            let pipeline =
                pipelines
                    .precise(PrecisePipeline::VectorPath)
                    .ok_or(FiggyError::internal(
                        "prepare ensured the path vector pipeline",
                    ))?;
            products
                .arcs
                .get(idx)
                .and_then(|series| series.arc.as_ref())
                .and_then(|arc| arc.star.as_ref())
                .map(|slots| data_render::vector::ColumnVectorLayer {
                    pipeline,
                    transform_bg: &view.transform_bg,
                    style_bg: scratch.style_bg.clone(),
                    vector_bg: scratch.vector_bg.clone(),
                    charge: std::borrow::Cow::Owned(Arc::clone(&scratch.charge)),
                    count: scratch.count,
                    indirect: Some((&slots.indirect, &slots.vs_bg)),
                    view3d: None,
                    selected: None,
                })
        } else {
            None
        };
        Ok(vector)
    }

    /// An edge series' picked edge (#669): the edge selection of the
    /// series, redrawn over the edges in the selection's colour with its
    /// outline width added to the shaft. The edge's instances are its
    /// pieces; an edge past the drawn ones has none.
    #[cfg(feature = "network")]
    fn edge_selection<'a>(
        &'a self,
        s: &SeriesInputs<'a, '_>,
        scratch: &VectorScratch,
    ) -> Option<(
        &'a wgpu::RenderPipeline,
        wgpu::BindGroup,
        std::ops::Range<u32>,
    )> {
        if scratch.input != data_render::vector::VectorInput::Edges {
            return None;
        }
        let visual = selection_prepare::edge_selection_visuals(
            s.chart_config,
            s.cfg,
            selection_prepare::SelectionRows::RESIDENT.refs,
        )
        .next()?;
        let pipeline = s.pipelines.precise(PrecisePipeline::VectorEdgesSelection)?;
        let pieces = scratch
            .signature
            .grid
            .get(3)
            .map_or(1, |entry| entry.len.max(1));
        let edge = u32::try_from(visual.edge_index).ok()?;
        let start = edge.checked_mul(pieces)?;
        let end = start.checked_add(pieces)?;
        if end > scratch.count {
            return None;
        }
        let scale = s.series.style.display_scale;
        let style = PrimitiveStyle::from_color_with_width(visual.color, visual.width_px * scale);
        let buffer = data_render::create_style_uniform_buffer(&self.device, &style);
        let style_bg = data_render::create_style_bind_group(&self.device, self.style_bgl, &buffer);
        Some((pipeline, style_bg, start..end))
    }

    #[cfg(not(feature = "network"))]
    #[allow(clippy::unused_self)]
    fn edge_selection<'a>(
        &'a self,
        _: &SeriesInputs<'a, '_>,
        _: &VectorScratch,
    ) -> Option<(
        &'a wgpu::RenderPipeline,
        wgpu::BindGroup,
        std::ops::Range<u32>,
    )> {
        None
    }
}

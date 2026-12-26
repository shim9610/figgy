//! Cartoon layers (#562): the residues of a cartoon series on a 3D chart
//! and its picked residues.

use super::*;

impl PrepareContext<'_> {
    /// A cartoon series' draw and its picked highlights. The group-2 state
    /// was resolved in `ensure_cartoon_scratches`; a series without one (a
    /// flat panel, a streamed phase) draws nothing.
    pub(super) fn cartoon_layers(
        &self,
        s: &SeriesInputs<'_, '_>,
    ) -> Result<(
        Option<data_render::cartoon::ColumnCartoonLayer>,
        Vec<data_render::cartoon::ColumnCartoonLayer>,
    )> {
        use data_render::cartoon::{CartoonPass, ColumnCartoonLayer};
        let none = || Ok((None, Vec::new()));
        if s.rt.cartoon().is_none() || s.phase.is_some() || s.camera_3d.is_none() {
            return none();
        }
        let Some(scratch) = self.cartoon_cache.get(s.cfg.series_id.as_str()) else {
            return none();
        };
        let pipeline = |pass: CartoonPass| {
            s.pipelines.cartoon[pass as usize]
                .clone()
                .ok_or(FiggyError::internal(
                    "prepare ensured the cartoon pipelines",
                ))
        };
        let view3d = self.camera_binding(s, false)?;
        let indices = s
            .pipelines
            .cartoon_indices
            .clone()
            .ok_or(FiggyError::internal(
                "prepare ensured the cartoon index buffer",
            ))?;
        let layer_with = |pass: CartoonPass,
                          residues: std::ops::Range<u32>,
                          style_bg: wgpu::BindGroup|
         -> Result<_> {
            Ok(ColumnCartoonLayer {
                pipeline: pipeline(pass)?,
                transform_bg: s.view.transform_bg.clone(),
                style_bg,
                data_bg: scratch.data_bg.clone(),
                charge: Arc::clone(&scratch.charge),
                residues,
                view3d: view3d.clone(),
                indices: indices.clone(),
                thin: scratch.thin,
            })
        };
        let layer = |pass: CartoonPass, residues: std::ops::Range<u32>| {
            layer_with(pass, residues, scratch.style_bg.clone())
        };
        let draw = layer(CartoonPass::Draw, 0..scratch.residues)?;
        // The picked residues (points) of the visible selection.
        let mut picked = Vec::new();
        let selections = s
            .chart_config
            .picked_data
            .as_ref()
            .filter(|config| config.visible);
        // The residues of the row set the series highlights (#651), under
        // the picked ones: one live draw, its style marked, piece `q` the
        // residue of row `rows[q]`.
        let visible = s
            .chart_config
            .picked_data
            .as_ref()
            .is_none_or(|config| config.visible);
        if visible
            && let Some(id) = s.cfg.highlight_rows.as_deref()
            && let Some((base, count)) = self.row_set_lanes(s.cfg, id, |id| {
                self.pool
                    .handle_for(id)
                    .ok_or(FiggyError::UnknownColumn { id: id.to_string() })
            })?
        {
            let mut style = PrimitiveStyle::from_color_with_width(Color::BLACK, 0.0);
            style.shape_id = data_render::SELECTION_ROWS_SHAPE;
            style.cap_half_px = f32::from_bits(base);
            let buffer = data_render::create_style_uniform_buffer(&self.device, &style);
            let style_bg =
                data_render::create_style_bind_group(&self.device, self.style_bgl, &buffer);
            picked.push(layer_with(CartoonPass::Picked, 0..count, style_bg)?);
        }
        for picked_ref in selections.iter().flat_map(|config| config.refs.iter()) {
            if !picked_data_ref_matches_series(s.cfg, picked_ref) {
                continue;
            }
            let PickedDataRef::Point { point_index, .. } = picked_ref else {
                continue;
            };
            let Some(residue) = u32::try_from(*point_index)
                .ok()
                .filter(|residue| *residue < scratch.residues)
            else {
                continue;
            };
            picked
                .try_reserve(1)
                .map_err(|error| FiggyError::StateAllocationFailed {
                    resource: "cartoon picked layers",
                    reason: error.to_string(),
                })?;
            picked.push(layer(CartoonPass::Picked, residue..residue + 1)?);
        }
        Ok((Some(draw), picked))
    }
}

//! Molecule layers (#560): the atoms and bonds of a molecule series on a 3D
//! chart and its picked atoms and bonds.

use super::*;

impl PrepareContext<'_> {
    /// A molecule series' draw and its picked highlights. The group-2 state
    /// was resolved in `ensure_molecule_scratches`; a series without one (a
    /// flat panel, a streamed phase) draws nothing.
    pub(super) fn molecule_layers(
        &self,
        s: &SeriesInputs<'_, '_>,
    ) -> Result<(
        Option<data_render::molecule::ColumnMoleculeLayer>,
        Vec<data_render::molecule::ColumnMoleculePickedLayer>,
    )> {
        use data_render::molecule::{ColumnMoleculeLayer, ColumnMoleculePickedLayer, MoleculePass};
        let none = || Ok((None, Vec::new()));
        if s.rt.molecule().is_none() || s.phase.is_some() || s.camera_3d.is_none() {
            return none();
        }
        let Some(scratch) = self.molecule_cache.get(s.cfg.series_id.as_str()) else {
            return none();
        };
        let pipeline = |pass: MoleculePass| {
            s.pipelines.molecule[pass as usize]
                .clone()
                .ok_or(FiggyError::internal(
                    "prepare ensured the molecule pipelines",
                ))
        };
        let view3d = self.camera_binding(s, false)?;
        // The atoms are quads `0..atoms`, the bond slots follow them. The
        // sum cannot saturate: every atom and bond row is a pair of f32 in
        // the pool the shader binds whole, and a binding's size is a `u32`
        // count of bytes, so the pool holds fewer than 2^29 rows.
        let atoms = scratch.atoms;
        let layer = ColumnMoleculeLayer {
            pipeline: pipeline(MoleculePass::Draw)?,
            transform_bg: s.view.transform_bg.clone(),
            style_bg: scratch.style_bg.clone(),
            data_bg: scratch.data_bg.clone(),
            charge: Arc::clone(&scratch.charge),
            quads: atoms.saturating_add(scratch.bond_instances),
            view3d: view3d.clone(),
        };
        // The picked atoms (points) and bonds of the visible selection.
        let mut picked = Vec::new();
        let selections = s
            .chart_config
            .picked_data
            .as_ref()
            .filter(|config| config.visible);
        // The atoms of the row set the series highlights (#651), under the
        // picked ones: one live draw, its style marked, quad `q` the atom
        // of row `rows[q]`.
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
            picked.push(ColumnMoleculePickedLayer {
                pipeline: pipeline(MoleculePass::Picked)?,
                transform_bg: s.view.transform_bg.clone(),
                style_bg: data_render::create_style_bind_group(
                    &self.device,
                    self.style_bgl,
                    &buffer,
                ),
                data_bg: scratch.data_bg.clone(),
                charge: Arc::clone(&scratch.charge),
                quads: 0..count,
                view3d: view3d.clone(),
            });
        }
        for picked_ref in selections.iter().flat_map(|config| config.refs.iter()) {
            if !picked_data_ref_matches_series(s.cfg, picked_ref) {
                continue;
            }
            let quads = match picked_ref {
                PickedDataRef::Point { point_index, .. } => {
                    let Some(atom) = u32::try_from(*point_index)
                        .ok()
                        .filter(|atom| *atom < scratch.atoms)
                    else {
                        continue;
                    };
                    atom..atom + 1
                }
                PickedDataRef::MoleculeBond { bond_index, .. } => {
                    let slots = scratch.bond_slots;
                    let Some(first) = u32::try_from(*bond_index)
                        .ok()
                        .and_then(|bond| bond.checked_mul(slots))
                        .filter(|first| *first < scratch.bond_instances)
                    else {
                        continue;
                    };
                    let first = atoms.saturating_add(first);
                    first..first.saturating_add(slots)
                }
                _ => continue,
            };
            picked
                .try_reserve(1)
                .map_err(|error| FiggyError::StateAllocationFailed {
                    resource: "molecule picked layers",
                    reason: error.to_string(),
                })?;
            picked.push(ColumnMoleculePickedLayer {
                pipeline: pipeline(MoleculePass::Picked)?,
                transform_bg: s.view.transform_bg.clone(),
                style_bg: scratch.style_bg.clone(),
                data_bg: scratch.data_bg.clone(),
                charge: Arc::clone(&scratch.charge),
                quads,
                view3d: view3d.clone(),
            });
        }
        Ok((Some(layer), picked))
    }
}

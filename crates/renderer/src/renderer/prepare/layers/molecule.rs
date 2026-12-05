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
        let layer = ColumnMoleculeLayer {
            atoms_pipeline: pipeline(MoleculePass::Atoms)?,
            bonds_pipeline: pipeline(MoleculePass::Bonds)?,
            transform_bg: s.view.transform_bg.clone(),
            style_bg: scratch.style_bg.clone(),
            data_bg: scratch.data_bg.clone(),
            charge: Arc::clone(&scratch.charge),
            atoms: scratch.atoms,
            bond_instances: scratch.bond_instances,
            view3d: view3d.clone(),
        };
        // The picked atoms (points) and bonds of the visible selection.
        let mut picked = Vec::new();
        let selections = s
            .chart_config
            .picked_data
            .as_ref()
            .filter(|config| config.visible);
        for picked_ref in selections.iter().flat_map(|config| config.refs.iter()) {
            if !picked_data_ref_matches_series(s.cfg, picked_ref) {
                continue;
            }
            let (pass, instances) = match picked_ref {
                PickedDataRef::Point { point_index, .. } => {
                    let Some(atom) = u32::try_from(*point_index)
                        .ok()
                        .filter(|atom| *atom < scratch.atoms)
                    else {
                        continue;
                    };
                    (MoleculePass::PickedAtom, atom..atom + 1)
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
                    (MoleculePass::PickedBond, first..first + slots)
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
                pipeline: pipeline(pass)?,
                transform_bg: s.view.transform_bg.clone(),
                style_bg: scratch.style_bg.clone(),
                data_bg: scratch.data_bg.clone(),
                charge: Arc::clone(&scratch.charge),
                instances,
                vertices: if pass == MoleculePass::PickedBond {
                    data_render::molecule::MOLECULE_BOND_VERTICES
                } else {
                    data_render::molecule::MOLECULE_QUAD_VERTICES
                },
                view3d: view3d.clone(),
            });
        }
        Ok((Some(layer), picked))
    }
}

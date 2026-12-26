//! Molecule preparation (#560): each molecule series' group-2 state, built
//! from a signature compared before anything is uploaded, as the vector
//! series' is.

use super::*;

/// Per-series molecule scratch cache limit, as `VECTOR_SCRATCH_CACHE_LIMIT`.
pub(in crate::renderer) const MOLECULE_SCRATCH_CACHE_LIMIT: usize = 256;

/// Everything a molecule series' group-2 state depends on.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::renderer) struct MoleculeSignature {
    pub(in crate::renderer) pool_layout_generation: u64,
    pub(in crate::renderer) params: data_render::molecule::MoleculeParamsGpu,
    pub(in crate::renderer) epochs: Vec<u64>,
    pub(in crate::renderer) stops: Vec<[f32; 4]>,
}

/// One molecule series' resolved GPU state.
pub(in crate::renderer) struct MoleculeScratch {
    pub(in crate::renderer) signature: MoleculeSignature,
    pub(in crate::renderer) style_bg: wgpu::BindGroup,
    pub(in crate::renderer) data_bg: wgpu::BindGroup,
    pub(in crate::renderer) charge: crate::gpu_memory::SharedCharge,
    pub(in crate::renderer) sources: Arc<GridSources>,
    /// Atom instances; zero draws none.
    pub(in crate::renderer) atoms: u32,
    /// Bond instances (bonds times their slots); zero draws none.
    pub(in crate::renderer) bond_instances: u32,
    /// Bond slots per bond: [`data_render::molecule::MOLECULE_ORDER_SLOTS`]
    /// with an order column, else 1.
    pub(in crate::renderer) bond_slots: u32,
}

impl PrepareContext<'_> {
    /// Prepare every molecule series' group-2 state, returning the column
    /// receipts for the token as `ensure_vector_scratches` does.
    pub(in crate::renderer) fn ensure_molecule_scratches(
        &mut self,
        items: &[PanelDraw<'_>],
    ) -> Result<Vec<Arc<GridSources>>> {
        self.frame_batch(|ctx| ctx.ensure_molecule_scratches_in_frame(items))
    }

    fn ensure_molecule_scratches_in_frame(
        &mut self,
        items: &[PanelDraw<'_>],
    ) -> Result<Vec<Arc<GridSources>>> {
        retain_frame_series(
            &mut self.molecule_cache,
            items,
            MOLECULE_SCRATCH_CACHE_LIMIT,
        );
        let mut receipts = Vec::new();
        for item in items {
            if item.chart_config.view_3d().is_none() {
                continue;
            }
            for series in item.series {
                let Some(sources) =
                    self.ensure_molecule_scratch(item.chart_config, series.config)?
                else {
                    continue;
                };
                receipts
                    .try_reserve(1)
                    .map_err(|error| FiggyError::StateAllocationFailed {
                        resource: "molecule source receipts",
                        reason: error.to_string(),
                    })?;
                receipts.push(sources);
            }
        }
        Ok(receipts)
    }

    /// Build or reuse one molecule series' group-2 bind group. The
    /// signature is compared before anything is created, so a steady frame
    /// uploads nothing.
    pub(in crate::renderer) fn ensure_molecule_scratch(
        &mut self,
        chart_config: &Config,
        cfg: &SeriesConfig,
    ) -> Result<Option<Arc<GridSources>>> {
        use crate::{MoleculeColor, MoleculeRepresentation};
        use data_render::molecule as m;
        let Some(molecule) = cfg.render_type.molecule() else {
            return Ok(None);
        };
        let Some(view) = chart_config.view_3d() else {
            return Ok(None);
        };
        let invalid = |reason: crate::RuleKind| FiggyError::InvalidSeriesConfig {
            series_id: cfg.series_id.clone(),
            kind: reason,
        };
        molecule
            .validate()
            .map_err(|reason| invalid(reason.into_kind()))?;
        let z_id = chart_config
            .drawn_z_column(cfg)
            .ok_or_else(|| invalid(crate::RuleKind::MoleculeWithoutZColumn))?;
        let handle = |id: &str| {
            self.pool
                .handle_for(id)
                .ok_or_else(|| FiggyError::UnknownColumn { id: id.to_string() })
        };
        let lane = |handle: &ColumnHandle| {
            u32::try_from(handle.offset / 4)
                .map_err(|_| invalid(crate::RuleKind::ColumnOffsetLaneOverflow))
        };
        let mut ids: Vec<ColumnId> = Vec::new();
        let mut epochs = Vec::new();
        let mut atoms = usize::MAX;
        let mut bonds = usize::MAX;
        // Each column's lane base, its length bounding the atoms or the
        // bonds, and its epoch stamping the signature.
        let mut column = |id: &str, bound: &mut usize| -> Result<u32> {
            let h = handle(id)?;
            *bound = (*bound).min(h.len_values);
            ids.try_reserve(1)
                .and_then(|()| epochs.try_reserve(1))
                .map_err(|error| FiggyError::StateAllocationFailed {
                    resource: "molecule source ids",
                    reason: error.to_string(),
                })?;
            ids.push(id.to_string());
            epochs.push(
                self.pool
                    .allocation_epoch(id)
                    .ok_or_else(|| FiggyError::UnknownColumn { id: id.to_string() })?,
            );
            lane(&h)
        };
        let style = molecule.resolved_style();
        let mut params = m::MoleculeParamsGpu {
            x_base: column(&cfg.x_column, &mut atoms)?,
            y_base: column(&cfg.y_column, &mut atoms)?,
            z_base: column(z_id, &mut atoms)?,
            element_base: column(&molecule.elements, &mut atoms)?,
            radius_base: 0,
            chain_base: 0,
            residue_base: 0,
            value_base: 0,
            from_base: 0,
            to_base: 0,
            order_base: 0,
            atom_count: 0,
            bond_count: 0,
            flags: 0,
            color_mode: m::MOLECULE_COLOR_ELEMENT,
            stop_count: 0,
            atom_scale: style.atom_scale,
            bond_radius: style.bond_radius,
            radius_to_box: 0.0,
            bond_slots: 1,
            z_min: [0.0; 2],
            z_max: [0.0; 2],
            uniform_color: [0.0; 4],
            nan_color: [0.0; 4],
            eye_pos: [0.0; 4],
            right: [0.0; 4],
            up: [0.0; 4],
            look: [0.0; 4],
            material: [0.0; 8],
        };
        if let Some(id) = &molecule.radius {
            params.radius_base = column(id, &mut atoms)?;
            params.flags |= m::MOLECULE_FLAG_RADIUS;
        }
        if let Some(id) = &molecule.chain {
            params.chain_base = column(id, &mut atoms)?;
            params.flags |= m::MOLECULE_FLAG_CHAIN;
        }
        if let Some(id) = &molecule.residue {
            params.residue_base = column(id, &mut atoms)?;
            params.flags |= m::MOLECULE_FLAG_RESIDUE;
        }
        if let Some(id) = &molecule.value {
            params.value_base = column(id, &mut atoms)?;
            params.flags |= m::MOLECULE_FLAG_VALUE;
        }
        let draws_bonds = style.representation.draws_bonds();
        match molecule.bonds.as_ref().filter(|_| draws_bonds) {
            Some(b) => {
                params.from_base = column(&b.from, &mut bonds)?;
                params.to_base = column(&b.to, &mut bonds)?;
                if let Some(order) = &b.order {
                    params.order_base = column(order, &mut bonds)?;
                    params.flags |= m::MOLECULE_FLAG_ORDER;
                    params.bond_slots = m::MOLECULE_ORDER_SLOTS;
                }
            }
            None => bonds = 0,
        }
        params.atom_count = u32::try_from(atoms).unwrap_or(u32::MAX);
        params.bond_count = u32::try_from(bonds).unwrap_or(u32::MAX);
        params.color_mode = match style.color {
            MoleculeColor::Element => m::MOLECULE_COLOR_ELEMENT,
            MoleculeColor::Chain => m::MOLECULE_COLOR_CHAIN,
            MoleculeColor::Residue => m::MOLECULE_COLOR_RESIDUE,
            MoleculeColor::Value => m::MOLECULE_COLOR_VALUE,
            MoleculeColor::Uniform(c) => {
                params.uniform_color = [c.r * c.a, c.g * c.a, c.b * c.a, c.a];
                m::MOLECULE_COLOR_UNIFORM
            }
            // #551: a colour mode this renderer does not know; covered by
            // `MoleculeColor::ALL`. Element colours.
            _ => m::MOLECULE_COLOR_ELEMENT,
        };
        params.look[0] = match style.representation {
            MoleculeRepresentation::BallAndStick => m::MOLECULE_BALL_AND_STICK,
            MoleculeRepresentation::Spacefill => m::MOLECULE_SPACEFILL,
            MoleculeRepresentation::Licorice => m::MOLECULE_LICORICE,
            // #551: covered by `MoleculeRepresentation::ALL`.
            _ => m::MOLECULE_BALL_AND_STICK,
        };
        params.look[1] = style.emphasis_brightness;
        let material = data_render::MaterialGpu::pack(
            style.material,
            0.5,
            0.0,
            1.0,
            style.gloss,
            0.0,
            0.0,
            0.0,
        );
        params
            .material
            .copy_from_slice(bytemuck::cast_slice(bytemuck::bytes_of(&material)));
        params.radius_to_box = m::molecule_radius_to_box(chart_config);
        let (eye, right, up) = m::molecule_camera(view);
        params.eye_pos = eye;
        params.right = right;
        params.up = up;
        let mut stops = Vec::new();
        if matches!(style.color, MoleculeColor::Value) {
            let bar = chart_config
                .colorbar
                .as_ref()
                .ok_or_else(|| invalid(crate::RuleKind::MoleculeNeedsColorbar))?;
            let colorbar = colorbar_gpu(bar);
            params.z_min = colorbar.z_min;
            params.z_max = colorbar.z_max;
            if colorbar.log_z {
                params.flags |= m::MOLECULE_FLAG_LOG_Z;
            }
            params.nan_color = colorbar.nan_color_premul;
            let table = colorbar_stops("molecule colourmap stops", bar)?;
            stops = table.stops;
            params.stop_count = table.stop_count;
        }
        if stops.is_empty() {
            // A storage binding cannot be zero-sized: one padding entry.
            stops.push([0.0; 4]);
        }
        let signature = MoleculeSignature {
            pool_layout_generation: self.pool.layout_generation(),
            params,
            epochs,
            stops,
        };
        if let Some(scratch) = self.molecule_cache.get(cfg.series_id.as_str())
            && scratch.signature == signature
        {
            return Ok(Some(Arc::clone(&scratch.sources)));
        }
        let sources = Arc::new(GridSources {
            ids,
            epochs: signature.epochs.clone(),
        });
        let scratch = self.build_molecule_scratch(signature, sources)?;
        if !self.in_frame {
            evict_if_full(
                &mut self.molecule_cache,
                cfg.series_id.as_str(),
                MOLECULE_SCRATCH_CACHE_LIMIT,
            );
        }
        self.molecule_cache
            .try_reserve(1)
            .map_err(|error| FiggyError::StateAllocationFailed {
                resource: "molecule scratch cache",
                reason: error.to_string(),
            })?;
        let receipt = Arc::clone(&scratch.sources);
        self.molecule_cache.insert(cfg.series_id.clone(), scratch);
        Ok(Some(receipt))
    }

    /// Build the group-1 and group-2 state a signature describes; the
    /// signature is the build's only input besides the device.
    fn build_molecule_scratch(
        &self,
        signature: MoleculeSignature,
        sources: Arc<GridSources>,
    ) -> Result<MoleculeScratch> {
        let params = &signature.params;
        let [r, g, b, a] = params.uniform_color;
        let style_buf = data_render::create_style_uniform_buffer(
            &self.device,
            &PrimitiveStyle::from_color(Color::new(r, g, b, a)),
        );
        let style_bg =
            data_render::create_style_bind_group(&self.device, &self.style_bgl, &style_buf);
        let data_render::molecule::MoleculeDataBindGroup { bind_group, charge } =
            data_render::molecule::create_molecule_data_bind_group(
                &self.device,
                &self.gpu_ledger,
                self.molecule_bgl,
                self.pool.buffer(),
                &signature.stops,
                bytemuck::bytes_of(params),
            )?;
        let atoms = params.atom_count;
        let bond_slots = params.bond_slots;
        let bond_instances = params.bond_count.saturating_mul(bond_slots);
        Ok(MoleculeScratch {
            signature,
            style_bg,
            data_bg: bind_group,
            charge,
            sources,
            atoms,
            bond_instances,
            bond_slots,
        })
    }
}

impl Renderer {
    pub(in crate::renderer) fn ensure_molecule_scratches(
        &mut self,
        items: &[PanelDraw<'_>],
    ) -> Result<Vec<Arc<GridSources>>> {
        self.preparation_parts().1.ensure_molecule_scratches(items)
    }
}

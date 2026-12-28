//! Cartoon preparation (#562): each cartoon series' group-2 state, built
//! from a signature compared before anything is uploaded, as the molecule
//! series' is.

use super::*;

/// Per-series cartoon scratch cache limit, as `MOLECULE_SCRATCH_CACHE_LIMIT`.
pub(in crate::renderer) const CARTOON_SCRATCH_CACHE_LIMIT: usize = 256;

/// Everything a cartoon series' group-2 state depends on.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::renderer) struct CartoonSignature {
    pub(in crate::renderer) pool_layout_generation: u64,
    pub(in crate::renderer) params: data_render::cartoon::CartoonParamsGpu,
    pub(in crate::renderer) epochs: Vec<u64>,
    pub(in crate::renderer) stops: Vec<[f32; 4]>,
}

/// One cartoon series' resolved GPU state.
pub(in crate::renderer) struct CartoonScratch {
    pub(in crate::renderer) signature: CartoonSignature,
    pub(in crate::renderer) style_bg: wgpu::BindGroup,
    pub(in crate::renderer) data_bg: wgpu::BindGroup,
    pub(in crate::renderer) charge: crate::gpu_memory::SharedCharge,
    pub(in crate::renderer) sources: Arc<GridSources>,
    /// The residues drawn; zero draws none.
    pub(in crate::renderer) residues: u32,
    /// Whether the series is drawn at the thin level of detail.
    pub(in crate::renderer) thin: bool,
}

impl PrepareContext<'_> {
    /// Prepare every cartoon series' group-2 state, returning the column
    /// receipts for the token as `ensure_molecule_scratches` does.
    pub(in crate::renderer) fn ensure_cartoon_scratches(
        &mut self,
        items: &[PanelDraw<'_>],
    ) -> Result<Vec<Arc<GridSources>>> {
        self.frame_batch(|ctx| ctx.ensure_cartoon_scratches_in_frame(items))
    }

    fn ensure_cartoon_scratches_in_frame(
        &mut self,
        items: &[PanelDraw<'_>],
    ) -> Result<Vec<Arc<GridSources>>> {
        retain_frame_series(&mut self.cartoon_cache, items, CARTOON_SCRATCH_CACHE_LIMIT);
        let mut receipts = Vec::new();
        for item in items {
            if item.chart_config.view_3d().is_none() {
                continue;
            }
            for series in item.series {
                let Some(sources) =
                    self.ensure_cartoon_scratch(item.chart_config, series.config)?
                else {
                    continue;
                };
                receipts
                    .try_reserve(1)
                    .map_err(|error| FiggyError::StateAllocationFailed {
                        resource: "cartoon source receipts",
                        reason: error.to_string(),
                    })?;
                receipts.push(sources);
            }
        }
        Ok(receipts)
    }

    /// Build or reuse one cartoon series' group-2 bind group. The signature
    /// is compared before anything is created, so a steady frame uploads
    /// nothing.
    pub(in crate::renderer) fn ensure_cartoon_scratch(
        &mut self,
        chart_config: &Config,
        cfg: &SeriesConfig,
    ) -> Result<Option<Arc<GridSources>>> {
        use crate::{CartoonColor, CartoonHelix};
        use data_render::cartoon as c;
        let Some(cartoon) = cfg.render_type.cartoon() else {
            return Ok(None);
        };
        let Some(view) = chart_config.view_3d() else {
            return Ok(None);
        };
        let invalid = |reason: crate::RuleKind| FiggyError::InvalidSeriesConfig {
            series_id: cfg.series_id.clone(),
            kind: reason,
        };
        cartoon
            .validate()
            .map_err(|reason| invalid(reason.into_kind()))?;
        let z_id = chart_config
            .drawn_z_column(cfg)
            .ok_or_else(|| invalid(crate::RuleKind::CartoonWithoutZColumn))?;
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
        let mut residues = usize::MAX;
        // Each column's lane base, its length bounding the residues, and its
        // epoch stamping the signature.
        let mut column = |id: &str| -> Result<u32> {
            let h = handle(id)?;
            residues = residues.min(h.len_values);
            ids.try_reserve(1)
                .and_then(|()| epochs.try_reserve(1))
                .map_err(|error| FiggyError::StateAllocationFailed {
                    resource: "cartoon source ids",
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
        let style = cartoon.resolved_style();
        let mut params = c::CartoonParamsGpu {
            x_base: column(&cfg.x_column)?,
            y_base: column(&cfg.y_column)?,
            z_base: column(z_id)?,
            structure_base: column(&cartoon.structure)?,
            chain_base: 0,
            residue_base: 0,
            value_base: 0,
            residue_count: 0,
            flags: 0,
            color_mode: c::CARTOON_COLOR_STRUCTURE,
            stop_count: 0,
            helix: c::CARTOON_HELIX_RIBBON,
            radius_to_box: 0.0,
            pad: [0.0; 3],
            z_min: [0.0; 2],
            z_max: [0.0; 2],
            uniform_color: [0.0; 4],
            nan_color: [0.0; 4],
            eye_pos: [0.0; 4],
            sizes: [
                style.tube_radius,
                0.5 * style.ribbon_width,
                0.5 * style.ribbon_thickness,
                0.5 * style.arrow_width,
            ],
            sizes2: [
                style.cylinder_radius,
                style.nucleic_radius,
                style.emphasis_brightness,
                0.0,
            ],
            material: [0.0; 8],
        };
        if let Some(id) = &cartoon.chain {
            params.chain_base = column(id)?;
            params.flags |= c::CARTOON_FLAG_CHAIN;
        }
        if let Some(id) = &cartoon.residue {
            params.residue_base = column(id)?;
            params.flags |= c::CARTOON_FLAG_RESIDUE;
        }
        if let Some(id) = &cartoon.value {
            params.value_base = column(id)?;
            params.flags |= c::CARTOON_FLAG_VALUE;
        }
        params.residue_count = u32::try_from(residues).unwrap_or(u32::MAX);
        params.color_mode = match style.color {
            CartoonColor::Structure => c::CARTOON_COLOR_STRUCTURE,
            CartoonColor::Chain => c::CARTOON_COLOR_CHAIN,
            CartoonColor::Residue => c::CARTOON_COLOR_RESIDUE,
            CartoonColor::Value => c::CARTOON_COLOR_VALUE,
            CartoonColor::Uniform(color) => {
                params.uniform_color = [
                    color.r * color.a,
                    color.g * color.a,
                    color.b * color.a,
                    color.a,
                ];
                c::CARTOON_COLOR_UNIFORM
            }
            // #551: a colour mode this renderer does not know; covered by
            // `CartoonColor::ALL`. Structure colours.
            _ => c::CARTOON_COLOR_STRUCTURE,
        };
        params.helix = match style.helix {
            CartoonHelix::Cylinder => c::CARTOON_HELIX_CYLINDER,
            // #551: covered by `CartoonHelix::ALL`.
            _ => c::CARTOON_HELIX_RIBBON,
        };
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
        params.radius_to_box = data_render::molecule::molecule_radius_to_box(chart_config);
        // The level of detail, from the widest section's size on screen.
        let mut widest = style
            .ribbon_width
            .max(style.arrow_width)
            .max(2.0 * style.tube_radius)
            .max(2.0 * style.nucleic_radius);
        if style.helix == CartoonHelix::Cylinder {
            widest = widest.max(2.0 * style.cylinder_radius);
        }
        if c::cartoon_is_thin(chart_config, f64::from(widest), 1.0) {
            params.flags |= c::CARTOON_FLAG_THIN;
        }
        let (eye, _, _) = data_render::molecule::molecule_camera(view);
        params.eye_pos = eye;
        let mut stops = Vec::new();
        if matches!(style.color, CartoonColor::Value) {
            let bar = chart_config
                .colorbar
                .as_ref()
                .ok_or_else(|| invalid(crate::RuleKind::CartoonNeedsColorbar))?;
            let colorbar = colorbar_gpu(bar);
            params.z_min = colorbar.z_min;
            params.z_max = colorbar.z_max;
            if colorbar.log_z {
                params.flags |= c::CARTOON_FLAG_LOG_Z;
            }
            params.nan_color = colorbar.nan_color_premul;
            let table = colorbar_stops("cartoon colourmap stops", bar)?;
            stops = table.stops;
            params.stop_count = table.stop_count;
        }
        if stops.is_empty() {
            // A storage binding cannot be zero-sized: one padding entry.
            stops.push([0.0; 4]);
        }
        let signature = CartoonSignature {
            pool_layout_generation: self.pool.layout_generation(),
            params,
            epochs,
            stops,
        };
        if let Some(scratch) = self.cartoon_cache.get(cfg.series_id.as_str())
            && scratch.signature == signature
        {
            return Ok(Some(Arc::clone(&scratch.sources)));
        }
        let sources = Arc::new(GridSources {
            ids,
            epochs: signature.epochs.clone(),
        });
        let scratch = self.build_cartoon_scratch(signature, sources)?;
        if !self.in_frame {
            evict_if_full(
                &mut self.cartoon_cache,
                cfg.series_id.as_str(),
                CARTOON_SCRATCH_CACHE_LIMIT,
            );
        }
        self.cartoon_cache
            .try_reserve(1)
            .map_err(|error| FiggyError::StateAllocationFailed {
                resource: "cartoon scratch cache",
                reason: error.to_string(),
            })?;
        let receipt = Arc::clone(&scratch.sources);
        self.cartoon_cache.insert(cfg.series_id.clone(), scratch);
        Ok(Some(receipt))
    }

    /// Build the group-1 and group-2 state a signature describes, through
    /// the molecule's data layout and bind group builder.
    fn build_cartoon_scratch(
        &self,
        signature: CartoonSignature,
        sources: Arc<GridSources>,
    ) -> Result<CartoonScratch> {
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
        let residues = params.residue_count;
        let thin = params.flags & data_render::cartoon::CARTOON_FLAG_THIN != 0;
        Ok(CartoonScratch {
            thin,
            signature,
            style_bg,
            data_bg: bind_group,
            charge,
            sources,
            residues,
        })
    }
}

impl Renderer {
    pub(in crate::renderer) fn ensure_cartoon_scratches(
        &mut self,
        items: &[PanelDraw<'_>],
    ) -> Result<Vec<Arc<GridSources>>> {
        self.preparation_parts().1.ensure_cartoon_scratches(items)
    }
}

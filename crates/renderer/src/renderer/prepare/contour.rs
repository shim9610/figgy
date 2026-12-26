//! Contour preparation: level and label validation, contour signatures and
//! scratch, label snapshots and the ensure_contour_scratch path.

use super::*;

pub(in crate::renderer) fn contour_levels(rt: &DataRenderType) -> Result<Vec<f32>> {
    let empty: [f64; 0] = [];
    let source = extract_contour(rt).map_or(&empty[..], |contour| &contour.levels);
    let mut levels =
        crate::gpu_contour::try_collect("contour levels", source.iter().map(|l| *l as f32))?;
    if levels.is_empty() {
        levels.push(0.0);
    }
    Ok(levels)
}

/// How many levels the declaration actually names — the padding
/// `contour_levels` adds is not one of them.
pub(in crate::renderer) fn declared_level_count(rt: &DataRenderType) -> usize {
    extract_contour(rt).map_or(0, |contour| contour.levels.len())
}

pub(in crate::renderer) fn validate_contour_level_count(
    series_id: &str,
    rt: &DataRenderType,
) -> Result<()> {
    let count = declared_level_count(rt);
    if count > crate::data_config::MAX_CONTOUR_LEVELS {
        return Err(FiggyError::InvalidSeriesConfig {
            series_id: series_id.to_owned(),
            kind: crate::RuleKind::ContourLevelCount {
                count: count as u64,
                max: crate::data_config::MAX_CONTOUR_LEVELS as u64,
            },
        });
    }
    Ok(())
}

pub(in crate::renderer) fn validate_contour_label_config(
    series_id: &str,
    rt: &DataRenderType,
) -> Result<()> {
    let Some(labels) = extract_contour(rt).and_then(|contour| contour.labels.as_ref()) else {
        return Ok(());
    };
    labels
        .validate()
        .map_err(|reason| FiggyError::InvalidSeriesConfig {
            series_id: series_id.to_owned(),
            kind: reason.into_kind(),
        })
}

pub(in crate::renderer) fn contour_labels_use_automatic(rt: &DataRenderType) -> bool {
    let Some(contour) = extract_contour(rt) else {
        return false;
    };
    let Some(labels) = contour.labels.as_ref() else {
        return false;
    };
    labels.visible
        && labels.font_size > 0.0
        && !contour.levels.is_empty()
        && !labels
            .anchors
            .iter()
            .any(|anchor| (anchor.level_index as usize) < contour.levels.len())
}

/// Validate the frame-dependent spacing product and return the exact value the
/// automatic dispatch must consume. Explicit placement never multiplies it.
pub(in crate::renderer) fn preflight_contour_label_spacing(
    series_id: &str,
    rt: &DataRenderType,
    contour_enabled: bool,
    scale: f32,
) -> Result<Option<f32>> {
    validate_contour_label_config(series_id, rt)?;
    if !contour_enabled || !contour_labels_use_automatic(rt) {
        return Ok(None);
    }
    let labels = extract_contour(rt)
        .and_then(|contour| contour.labels.as_ref())
        .ok_or(FiggyError::internal(
            "automatic contour labels have a label config",
        ))?;
    let spacing_px = labels.spacing_px * scale;
    if !spacing_px.is_finite() || spacing_px <= 0.0 {
        return Err(FiggyError::InvalidSeriesConfig {
            series_id: series_id.to_owned(),
            kind: crate::RuleKind::ContourLabelSpacingScaled,
        });
    }
    Ok(Some(spacing_px))
}

/// Whether a series declares contour labels that would actually be drawn.
///
/// Hidden labels and a non-positive font size are the same answer as no label
/// declaration at all — nothing to bake, so nothing to compile a pipeline for.
pub(in crate::renderer) fn series_wants_contour_labels(rt: &DataRenderType) -> bool {
    extract_contour(rt)
        .and_then(|contour| contour.labels.as_ref())
        .is_some_and(|labels| labels.visible && labels.font_size > 0.0)
}

/// Per-series contour scratch cache limit, mirroring `ARC_PREFIX_CACHE_LIMIT`.
pub(in crate::renderer) const CONTOUR_SCRATCH_CACHE_LIMIT: usize = 256;

/// What a cached contour's GPU state was resolved from.
///
/// Equality means the same isolines would be drawn: the levels, their colours,
/// the grid, the coordinate columns and the pool layout are all in it. Shaped
/// like [`FieldSignature`] because since design B.4.9 a contour *is* a field
/// draw — the same quad and the same group-2 tables, through `fs_contour`.
///
/// The colourmap stops are absent on purpose: `fs_contour` takes its colour from
/// `level_colors` and never samples the ramp, so the stop table is padding for
/// the layout and cannot change what is drawn.
#[derive(Debug, PartialEq)]
pub(in crate::renderer) struct ContourSignature {
    pub(in crate::renderer) pool_layout_generation: u64,
    pub(in crate::renderer) params: data_render::FieldParamsGpu,
    pub(in crate::renderer) grid: Vec<data_render::GridColumnGpu>,
    pub(in crate::renderer) epochs: Vec<u64>,
    pub(in crate::renderer) levels: Vec<f32>,
    /// Per-level stroke colour, premultiplied — as drawn, so comparing
    /// signatures compares pixels.
    pub(in crate::renderer) level_colors: Vec<[f32; 4]>,
    /// `None` when the series draws no labels.
    pub(in crate::renderer) label: Option<ContourLabelSignature>,
}

/// What a contour series' baked label atlas and anchor buffer were resolved
/// from — the part of it not already in [`ContourSignature`].
///
/// The level GPU values and stroke colours are in the outer signature already,
/// so this holds only what the atlas adds: the final strings, the independent
/// label colour, the face, the background, and any host anchor override.
/// `spacing_px` is
/// deliberately absent — it is a screen distance the anchor pass reads every
/// frame, not something an atlas is baked for.
#[derive(Debug, PartialEq)]
pub(in crate::renderer) struct ContourLabelSignature {
    /// Everything the atlas bake reads: the final formatted strings (which
    /// capture f64 level distinctions and colourbar/level-spacing changes
    /// without keying the atlas to an unrelated chart axis), the face, the
    /// colours and the padding. The bake takes this and nothing else, so the
    /// compare covers all of it.
    pub(in crate::renderer) atlas: data_render::ContourLabelAtlasInput,
    /// Runtime font registration invalidates a previously baked atlas even
    /// when every chart-owned formatting field is unchanged.
    pub(in crate::renderer) font_generation: u64,
    /// The resolved host override. Empty means the GPU picks the anchors.
    pub(in crate::renderer) anchors: Vec<crate::gpu_contour::LabelAnchorGpu>,
}

/// One series' entry in the label atlas scratch cache
/// (`Renderer::contour_cache`), keyed by `series_id`: a contour series'
/// resolved GPU state with its label atlas, or the value label atlas of a
/// category bar, box plot or radar series. One map, one eviction rule
/// (`evict_if_full`, [`CONTOUR_SCRATCH_CACHE_LIMIT`]); a series id that
/// changes kind replaces its entry.
pub(in crate::renderer) enum ScratchEntry {
    Contour(ContourScratchEntry),
    ValueLabels(super::value_label::ValueLabelScratch),
    /// An energy-level series' CPU raster (#203).
    EnergyLevels(super::energy_levels::EnergyLevelScratch),
}

impl ScratchEntry {
    /// The contour scratch, when this is a contour series' entry.
    pub(in crate::renderer) fn contour(&self) -> Option<&ContourScratchEntry> {
        match self {
            Self::Contour(entry) => Some(entry),
            Self::ValueLabels(_) | Self::EnergyLevels(_) => None,
        }
    }

    pub(in crate::renderer) fn contour_mut(&mut self) -> Option<&mut ContourScratchEntry> {
        match self {
            Self::Contour(entry) => Some(entry),
            Self::ValueLabels(_) | Self::EnergyLevels(_) => None,
        }
    }
}

/// One contour series' resolved GPU state — the same shape a field's is.
pub(in crate::renderer) struct ContourScratchEntry {
    pub(in crate::renderer) signature: ContourSignature,
    pub(in crate::renderer) style_bg: wgpu::BindGroup,
    pub(in crate::renderer) field_bg: wgpu::BindGroup,
    pub(in crate::renderer) charge: crate::gpu_memory::SharedCharge,
    pub(in crate::renderer) sources: Arc<GridSources>,
    /// False when the grid has no cell to interpolate a contour across.
    pub(in crate::renderer) drawable: bool,
    /// `None` when the series draws no labels — hidden, no label declaration, or
    /// every formatted string empty. Atlas/device-limit failures are errors.
    pub(in crate::renderer) label: Option<crate::gpu_contour::ContourLabelState>,
}

impl PrepareContext<'_> {
    /// Prepare every contour series' reusable GPU state.
    ///
    /// Reads each panel's `contour_spacings` and sets its `contour` snapshot
    /// in place. Returns the grid receipts for the token, the same way
    /// `ensure_field_scratches` does. Automatic label anchors are the only
    /// contour compute dispatch and remain frame-dependent.
    /// `scale` is the export DPI multiplier — the same one
    /// `create_style_for_series` at a display scale applies to every other pixel dimension.
    /// It rides in the signature, so switching between a window frame and an
    /// export rebuilds the level styles rather than drawing one at the other's
    /// stroke width.
    ///
    /// `labels` names the registered chart each panel draws, whose value
    /// labels then reuse their atlas and cells across frames (#443).
    pub(in crate::renderer) fn ensure_contour_scratches(
        &mut self,
        items: &[PanelDraw<'_>],
        scale: f32,
        panels: &mut [PreparedPanelProducts],
        labels: ValueLabelSources<'_>,
    ) -> Result<Vec<Arc<GridSources>>> {
        self.frame_batch(|ctx| ctx.ensure_contour_scratches_in_frame(items, scale, panels, labels))
    }

    fn ensure_contour_scratches_in_frame(
        &mut self,
        items: &[PanelDraw<'_>],
        scale: f32,
        panels: &mut [PreparedPanelProducts],
        labels: ValueLabelSources<'_>,
    ) -> Result<Vec<Arc<GridSources>>> {
        retain_frame_series(&mut self.contour_cache, items, CONTOUR_SCRATCH_CACHE_LIMIT);
        let mut receipts = Vec::new();
        if items.len() != panels.len() {
            return Err(FiggyError::internal(
                "one contour spacing list per draw item",
            ));
        }
        for (index, (item, panel)) in items.iter().zip(panels.iter_mut()).enumerate() {
            let label_slot = labels
                .of(index, items.len())
                .map(|source| (source, ValueLabelRole::Draw));
            let item_spacings = &panel.contour_spacings;
            if item.series.len() != item_spacings.len() {
                return Err(FiggyError::internal("one contour spacing per series"));
            }
            let transform = data_render::scatter_transform_from_config(item.chart_config);
            self.require_full_shaders(&transform)?;
            let ca = item.chart_config.chart_area.0;
            let da = item
                .chart_config
                .data_area()
                .map(|area| area.0)
                .unwrap_or(ca);
            let mut encoder = None;
            let mut per_series = Vec::with_capacity(item.series.len());
            for (series, effective_spacing_px) in item.series.iter().zip(item_spacings) {
                let cfg = series.config;
                // The value labels of a category bar, box plot or radar
                // series bake through this module's atlas builder too, at
                // the panel config's tick label size (an export's config is
                // scaled already).
                let value_labels =
                    self.ensure_value_label_scratch(item.chart_config, cfg, label_slot)?;
                // An energy-level series rasters on the CPU here, beside the
                // other CPU bakes (#203).
                let energy_levels = self.ensure_energy_level_scratch(
                    item.chart_config,
                    cfg,
                    items,
                    series.style.display_scale,
                )?;
                if !effective_series_primitives(&item.chart_config.draw_style, &cfg.render_type)
                    .contour
                {
                    per_series.push(PreparedContourSeries {
                        scratch: None,
                        value_labels,
                        value_label_data: None,
                        energy_levels,
                    });
                    continue;
                }
                let sources = self.ensure_contour_scratch(cfg, item.chart_config, scale)?;
                receipts
                    .try_reserve(1)
                    .map_err(|error| FiggyError::StateAllocationFailed {
                        resource: "contour source receipts",
                        reason: error.to_string(),
                    })?;
                receipts.push(sources);

                let automatic = self
                    .contour_cache
                    .get(cfg.series_id.as_str())
                    .and_then(ScratchEntry::contour)
                    .and_then(|entry| entry.label.as_ref())
                    .is_some_and(crate::gpu_contour::ContourLabelState::is_automatic);
                if automatic && encoder.is_none() {
                    encoder = Some(self.device.create_command_encoder(
                        &wgpu::CommandEncoderDescriptor {
                            label: Some("figgy contour label encoder"),
                        },
                    ));
                }

                let label = self.contour_label_snapshot(
                    cfg.series_id.as_str(),
                    &mut encoder,
                    &transform,
                    (ca, da),
                    *effective_spacing_px,
                )?;
                let entry = self
                    .contour_cache
                    .get(cfg.series_id.as_str())
                    .and_then(ScratchEntry::contour)
                    .ok_or(FiggyError::internal("contour scratch was just ensured"))?;
                per_series.push(PreparedContourSeries {
                    scratch: Some(PreparedContourScratch {
                        style_bg: entry.style_bg.clone(),
                        field_bg: entry.field_bg.clone(),
                        charge: Arc::clone(&entry.charge),
                        drawable: entry.drawable,
                        label,
                    }),
                    value_labels,
                    value_label_data: None,
                    energy_levels,
                });
            }
            if let Some(encoder) = encoder {
                self.queue.submit(std::iter::once(encoder.finish()));
            }
            // A registered panel's value label cells, once every member's
            // atlas is resolved (a radar group's), from the entry that keeps
            // them across frames (#443).
            if label_slot.is_some() {
                for (index, series) in item.series.iter().enumerate() {
                    let Some(atlas) = per_series[index].value_labels.clone() else {
                        continue;
                    };
                    let data = self.ensure_value_label_data(
                        item.chart_config,
                        item.series.iter().map(|spec| spec.config),
                        series.config,
                        &atlas,
                        series.style.display_scale,
                        label_slot,
                        |_, member, _| {
                            Ok(per_series
                                .get(member)
                                .and_then(|series| series.value_labels.clone()))
                        },
                    )?;
                    per_series[index].value_label_data = data;
                }
            }
            panel.contour = PreparedContourItem { series: per_series };
        }
        Ok(receipts)
    }

    /// The label snapshot a contour series draws with at `transform`: the
    /// explicit placement, or the automatic one for this exact transform and
    /// anchor plan (dispatched into `encoder` on a miss, reused on a hit).
    /// `None` without labels. Shared by the draw and the contour pick, which
    /// leaves the same label gaps unpicked.
    pub(in crate::renderer) fn contour_label_snapshot(
        &mut self,
        series_id: &str,
        encoder: &mut Option<wgpu::CommandEncoder>,
        transform: &data_render::ScatterTransform,
        (ca, da): (Rect, Rect),
        effective_spacing_px: Option<f32>,
    ) -> Result<Option<crate::gpu_contour::ContourLabelSnapshot>> {
        // No contour state or no labels: nothing to snapshot (the documented
        // `None`).
        let Some(entry) = self
            .contour_cache
            .get_mut(series_id)
            .and_then(ScratchEntry::contour_mut)
        else {
            return Ok(None);
        };
        let Some(label) = entry.label.as_mut() else {
            return Ok(None);
        };
        if !label.is_automatic() {
            return Ok(label.explicit_snapshot());
        }
        let effective_spacing_px = effective_spacing_px.ok_or(FiggyError::internal(
            "automatic contour spacing was preflighted",
        ))?;
        let pipelines = self
            .contour_label_pipelines
            .as_ref()
            .ok_or(FiggyError::internal("contour label pipelines ensured"))?;
        let params = &entry.signature.params;
        let plan = crate::gpu_contour::ContourLabelState::anchor_plan(
            da.width as f32,
            da.height as f32,
            effective_spacing_px,
            params.level_count,
        );
        let encoder = encoder.get_or_insert_with(|| {
            self.device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("figgy contour label encoder"),
                })
        });
        Ok(Some(label.dispatch_automatic(
            &self.device,
            &self.queue,
            &self.gpu_ledger,
            encoder,
            pipelines,
            transform,
            crate::gpu_contour::AnchorParamsGpu {
                lattice_x: plan.lattice_x,
                lattice_y: plan.lattice_y,
                level_count: plan.levels,
                kept_capacity: crate::gpu_contour::MAX_CONTOUR_LABELS_TOTAL,
                area_x: ca.x as f32,
                area_y: ca.y as f32,
                area_w: ca.width as f32,
                area_h: ca.height as f32,
                clip_x: da.x as f32,
                clip_y: da.y as f32,
                clip_w: da.width as f32,
                clip_h: da.height as f32,
                spacing_px: effective_spacing_px,
                label_h_px: label.cell_h_px(),
                label_vertices: crate::gpu_contour::LABEL_VERTICES,
                _pad0: 0,
            },
            &entry.field_bg,
        )?))
    }

    /// The label snapshot a contour pick of `cfg` sees: the one the draw at
    /// `chart_config` (the pick's display configuration) and `scale` paints
    /// its label gaps from, through [`Self::contour_label_snapshot`]. Any
    /// anchor dispatch is submitted before the pick that reads it.
    pub(in crate::renderer) fn contour_pick_label(
        &mut self,
        cfg: &SeriesConfig,
        chart_config: &Config,
        scale: f32,
    ) -> Result<Option<crate::gpu_contour::ContourLabelSnapshot>> {
        if !series_wants_contour_labels(&cfg.render_type) {
            return Ok(None);
        }
        let spacing =
            preflight_contour_label_spacing(cfg.series_id.as_str(), &cfg.render_type, true, scale)?;
        if self.contour_label_pipelines.is_none() {
            *self.contour_label_pipelines =
                Some(crate::gpu_contour::ContourLabelPipelines::new_by_set(
                    &self.device,
                    self.pipeline_cache.as_ref(),
                    &self.field_bgl,
                    self.pipelines.shaders.set,
                ));
        }
        let transform = data_render::scatter_transform_from_config(chart_config);
        self.require_full_shaders(&transform)?;
        let ca = chart_config.chart_area.0;
        let da = chart_config.data_area().map(|area| area.0).unwrap_or(ca);
        let mut encoder = None;
        let label = self.contour_label_snapshot(
            cfg.series_id.as_str(),
            &mut encoder,
            &transform,
            (ca, da),
            spacing,
        )?;
        if let Some(encoder) = encoder {
            self.queue.submit(std::iter::once(encoder.finish()));
        }
        Ok(label)
    }

    /// Build or reuse one contour series' GPU state.
    ///
    /// Since design B.4.9 this resolves the same group-2 tables a field does: the
    /// isolines are drawn from the grid itself by `fs_contour`, so there is no
    /// trace to dispatch and nothing here depends on the panel transform. The
    /// label anchors do — `ensure_contour_scratches` captures one placement
    /// snapshot per panel/item + series occurrence.
    ///
    /// `scale` is the export DPI multiplier, applied to the stroke width and the
    /// label font exactly as `create_style_for_series` at a display scale applies it
    /// everywhere else.
    pub(in crate::renderer) fn ensure_contour_scratch(
        &mut self,
        cfg: &SeriesConfig,
        chart_config: &Config,
        scale: f32,
    ) -> Result<Arc<GridSources>> {
        let rt = &cfg.render_type;
        let matrix =
            extract_matrix(rt).ok_or(FiggyError::internal("a contour series has a matrix"))?;
        let contour = extract_contour(rt).ok_or(FiggyError::internal(
            "a contour series has a contour config",
        ))?;
        validate_contour_level_count(cfg.series_id.as_str(), rt)?;
        let resolved = self.resolve_grid(cfg, matrix)?;
        let levels = contour_levels(rt)?;
        let level_count = u32::try_from(declared_level_count(rt)).unwrap_or(u32::MAX);

        let mut flags = 0u32;
        if resolved.columns_are_y {
            flags |= data_render::FIELD_FLAG_COLUMNS_ARE_Y;
        }
        if resolved.centers {
            flags |= data_render::FIELD_FLAG_CENTERS;
        }
        // The contour's lattice is the sample-point lattice — that is where z
        // lives, and an isoline does not move because a fill decided to draw flat
        // cells. `fs_contour` asks for `LATTICE_SAMPLES` explicitly, so this flag
        // is redundant for it; set anyway so this bind group's params describe the
        // lattice its shader actually walks.
        flags |= data_render::FIELD_FLAG_INTERPOLATED;

        // Per-level stroke: `per_level_color` when given, the line's own colour
        // otherwise. Colours are not derived from the colormap here — a helper
        // that wants that writes them into the config (design B.3).
        //
        // Premultiplied, because that is what the shader composites and what the
        // blend state expects; storing it as drawn also makes a signature
        // comparison a comparison of pixels.
        let level_colors: Vec<[f32; 4]> = crate::gpu_contour::try_collect(
            "contour level colours",
            (0..level_count as usize).map(|index| {
                let color = contour
                    .per_level_color
                    .as_ref()
                    .and_then(|colors| colors.get(index))
                    .copied()
                    .unwrap_or(contour.line.line_color);
                let a = color.a.clamp(0.0, 1.0);
                [color.r * a, color.g * a, color.b * a, a]
            }),
        )?;

        let params = data_render::FieldParamsGpu {
            x_base: lane_u32(resolved.x.offset / 4, "contour x column lane")?,
            y_base: lane_u32(resolved.y.offset / 4, "contour y column lane")?,
            x_len: u32::try_from(resolved.x.len_values).unwrap_or(u32::MAX),
            y_len: u32::try_from(resolved.y.len_values).unwrap_or(u32::MAX),
            cols: u32::try_from(resolved.extent.cols).unwrap_or(u32::MAX),
            rows: u32::try_from(resolved.extent.rows).unwrap_or(u32::MAX),
            level_count,
            // One padding stop: `fs_contour` never samples the ramp, and a
            // zero-sized storage binding is invalid.
            stop_count: 1,
            flags,
            // Fill-only; the contour pass never reads it.
            opacity: 1.0,
            line_width_px: contour.line.line_width * scale,
            level_color_count: u32::try_from(level_colors.len()).unwrap_or(u32::MAX),
            // Colourbar bounds are the *fill*'s business. Levels are in data
            // units (design B.5), so the lines need no z range at all.
            z_min: [0.0, 0.0],
            z_max: [0.0, 0.0],
            image: [0; 4],
            cell: [0; 4],
            cell_px: [0.0; 4],
            border_color: [0.0; 4],
            outline_color: [0.0; 4],
        };

        // What the labels are baked from. `spacing_px` is not in here: it is a
        // screen distance the anchor pass reads every frame, so changing it moves
        // the labels without rebaking a single glyph.
        let mut label_sig = None;
        if let Some(labels) = contour.labels.as_ref()
            && labels.visible
            && labels.font_size > 0.0
            && level_count > 0
        {
            let mut anchors = crate::gpu_contour::try_collect(
                "contour label anchor overrides",
                labels.anchors.iter().map(|anchor| {
                    let (x_hi, x_lo) = crate::data::split_f64_to_f32_pair(anchor.x);
                    let (y_hi, y_lo) = crate::data::split_f64_to_f32_pair(anchor.y);
                    crate::gpu_contour::LabelAnchorGpu {
                        x: [x_hi, x_lo],
                        y: [y_hi, y_lo],
                        // A direction, so it needs no pair split.
                        dir: [anchor.tx as f32, anchor.ty as f32],
                        level: anchor.level_index,
                        // Resolved from the baked atlas immediately before the
                        // explicit anchors are uploaded.
                        width_px: 0.0,
                    }
                }),
            )?;
            // An anchor naming a level the declaration no longer has is stale,
            // not fatal: it draws nothing and the rest still do.
            // The list holds at most `MAX_CONTOUR_LABEL_ANCHORS` anchors:
            // `ContourLabelConfig::validate` rejected a longer one.
            anchors.retain(|anchor| anchor.level < level_count);
            let texts = axis_render::contour_label_texts(chart_config, labels, &contour.levels);
            label_sig = data_render::ContourLabelAtlasInput::from_config(
                chart_config,
                labels,
                texts,
                scale,
            )
            .map(|atlas| ContourLabelSignature {
                atlas,
                font_generation: crate::text_render::font_generation(),
                anchors,
            });
        }

        let signature = ContourSignature {
            pool_layout_generation: self.pool.layout_generation(),
            params,
            grid: resolved.grid,
            epochs: resolved.epochs,
            levels,
            level_colors,
            label: label_sig,
        };
        if let Some(ScratchEntry::Contour(entry)) = self.contour_cache.get(cfg.series_id.as_str())
            && entry.signature == signature
        {
            return Ok(Arc::clone(&entry.sources));
        }

        // A contour interpolates point-to-point, so it needs two samples along
        // each axis before it has a cell to place a line in.
        let drawable = resolved.extent.cols >= 2 && resolved.extent.rows >= 2;
        let sources = Self::grid_receipt(matrix, &signature.epochs)?;

        // `fs_contour` does not read `Style`, but the layout is shared with the
        // fill and group 1 has to be bound. Transparent, so a future entry point
        // that did read it would draw nothing rather than something arbitrary.
        let style_buf = data_render::create_style_uniform_buffer(
            &self.device,
            &PrimitiveStyle::from_color(Color::new(0.0, 0.0, 0.0, 0.0)),
        );
        let style_bg =
            data_render::create_style_bind_group(&self.device, &self.style_bgl, &style_buf);
        let lookup_tables = data_render::build_field_lookup_tables(
            &[[0.0; 4]],
            &signature.levels[..level_count as usize],
        )?;
        let (field_bg, charge, _) = data_render::create_field_data_bind_group(
            &self.device,
            &self.gpu_ledger,
            &self.field_bgl,
            self.pool.buffer(),
            data_render::FieldTables {
                grid: &signature.grid,
                levels: &signature.levels,
                stops: &lookup_tables.stops,
                level_colors: if signature.level_colors.is_empty() {
                    &[[0.0; 4]]
                } else {
                    &signature.level_colors
                },
                lookup_metadata: &lookup_tables.metadata,
                params: &signature.params,
            },
        )?;

        let label = match signature.label.as_ref() {
            Some(label_sig) => self.build_contour_label(cfg.series_id.as_str(), label_sig)?,
            None => None,
        };

        if !self.in_frame {
            evict_if_full(
                &mut self.contour_cache,
                cfg.series_id.as_str(),
                CONTOUR_SCRATCH_CACHE_LIMIT,
            );
        }
        self.contour_cache
            .try_reserve(1)
            .map_err(|error| FiggyError::StateAllocationFailed {
                resource: "contour scratch cache",
                reason: error.to_string(),
            })?;
        let receipt = Arc::clone(&sources);
        self.contour_cache.insert(
            cfg.series_id.clone(),
            ScratchEntry::Contour(ContourScratchEntry {
                signature,
                style_bg,
                field_bg,
                charge,
                sources,
                drawable,
                label,
            }),
        );
        Ok(receipt)
    }

    /// Bake one contour series' label atlas and allocate its anchor state.
    ///
    /// `None` when nothing is bakeable because every string is empty. A requested
    /// atlas that cannot fit the device limit is an explicit series error rather
    /// than silently dropping labels.
    /// Build the label state a label signature describes.
    ///
    /// The signature is this function's only input besides the device: the
    /// atlas is baked from `label_sig.atlas` alone, so the compare the cache
    /// makes covers everything the bake can read.
    pub(in crate::renderer) fn build_contour_label(
        &mut self,
        series_id: &str,
        label_sig: &ContourLabelSignature,
    ) -> Result<Option<crate::gpu_contour::ContourLabelState>> {
        let Some(baked) = axis_render::bake_contour_label_atlas(
            &label_sig.atlas,
            self.caps.max_texture_dimension_2d,
        )
        .map_err(|error| FiggyError::InvalidSeriesConfig {
            series_id: series_id.to_owned(),
            kind: crate::RuleKind::ContourLabelAtlas {
                detail: error.to_string(),
            },
        })?
        else {
            return Ok(None);
        };
        let cell_w = crate::gpu_contour::try_collect(
            "contour label cell widths",
            baked.cells.iter().map(|cell| cell.width),
        )?;
        if self.contour_label_pipelines.is_none() {
            *self.contour_label_pipelines =
                Some(crate::gpu_contour::ContourLabelPipelines::new_by_set(
                    &self.device,
                    self.pipeline_cache.as_ref(),
                    &self.field_bgl,
                    self.pipelines.shaders.set,
                ));
        }
        let pipelines = self
            .contour_label_pipelines
            .as_ref()
            .ok_or(FiggyError::internal("contour label pipelines ensured"))?;
        let state = crate::gpu_contour::ContourLabelState::build(
            &self.device,
            &self.queue,
            &self.gpu_ledger,
            pipelines,
            &self.sampler,
            self.caps.max_texture_dimension_2d,
            crate::gpu_contour::LabelAtlas {
                rgba: &baked.rgba,
                width: baked.width,
                height: baked.height,
                cell_h: baked.cell_h,
                cell_stride_w: baked.cell_stride_w,
                cell_stride_h: baked.cell_stride_h,
                columns: baked.columns,
                rows: baked.rows,
                gutter: baked.gutter,
                cell_w: &cell_w,
            },
            (!label_sig.anchors.is_empty()).then_some(label_sig.anchors.as_slice()),
        )?;
        Ok(Some(state))
    }

    /// Compile the label shader's module and layouts if any item wants labels.
    ///
    /// Separate from `ensure_precise_variants_for_items` because that function
    /// may only *use* them: it is the single site allowed to compile a target
    /// pipeline (design B.6), and it has no `&mut self` to create the module
    /// with.
    pub(in crate::renderer) fn ensure_contour_label_pipelines(&mut self, items: &[PanelDraw<'_>]) {
        if self.contour_label_pipelines.is_some() {
            return;
        }
        let wanted = items.iter().any(|item| {
            item.series.iter().any(|series| {
                effective_series_primitives(
                    &item.chart_config.draw_style,
                    &series.config.render_type,
                )
                .contour
                    && series_wants_contour_labels(&series.config.render_type)
            })
        });
        if wanted {
            *self.contour_label_pipelines =
                Some(crate::gpu_contour::ContourLabelPipelines::new_by_set(
                    &self.device,
                    self.pipeline_cache.as_ref(),
                    &self.field_bgl,
                    self.pipelines.shaders.set,
                ));
        }
    }
}

impl Renderer {
    /// Prepare every contour series' reusable GPU state.
    ///
    /// Reads each panel's `contour_spacings` and sets its `contour` snapshot
    /// in place. Returns the grid receipts for the token, the same way
    /// `ensure_field_scratches` does. Automatic label anchors are the only
    /// contour compute dispatch and remain frame-dependent.
    /// `scale` is the export DPI multiplier — the same one
    /// `create_style_for_series` at a display scale applies to every other pixel dimension.
    /// It rides in the signature, so switching between a window frame and an
    /// export rebuilds the level styles rather than drawing one at the other's
    /// stroke width.
    pub(in crate::renderer) fn ensure_contour_scratches(
        &mut self,
        items: &[PanelDraw<'_>],
        scale: f32,
        panels: &mut [PreparedPanelProducts],
    ) -> Result<Vec<Arc<GridSources>>> {
        self.preparation_parts().1.ensure_contour_scratches(
            items,
            scale,
            panels,
            super::value_label::ValueLabelSources::NONE,
        )
    }

    /// Build or reuse one contour series' GPU state.
    ///
    /// Since design B.4.9 this resolves the same group-2 tables a field does: the
    /// isolines are drawn from the grid itself by `fs_contour`, so there is no
    /// trace to dispatch and nothing here depends on the panel transform. The
    /// label anchors do — `ensure_contour_scratches` captures one placement
    /// snapshot per panel/item + series occurrence.
    ///
    /// `scale` is the export DPI multiplier, applied to the stroke width and the
    /// label font exactly as `create_style_for_series` at a display scale applies it
    /// everywhere else.
    pub(in crate::renderer) fn ensure_contour_scratch(
        &mut self,
        cfg: &SeriesConfig,
        chart_config: &Config,
        scale: f32,
    ) -> Result<Arc<GridSources>> {
        self.preparation_parts()
            .1
            .ensure_contour_scratch(cfg, chart_config, scale)
    }

    /// Compile the label shader's module and layouts if any item wants labels.
    ///
    /// Separate from `ensure_precise_variants_for_items` because that function
    /// may only *use* them: it is the single site allowed to compile a target
    /// pipeline (design B.6), and it has no `&mut self` to create the module
    /// with.
    pub(in crate::renderer) fn ensure_contour_label_pipelines(&mut self, items: &[PanelDraw<'_>]) {
        self.preparation_parts()
            .1
            .ensure_contour_label_pipelines(items)
    }
}

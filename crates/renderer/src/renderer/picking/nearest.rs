//! The nearest-datum pick of a registered chart (#381): every pickable
//! layer at the cursor in one registry, each series placed where its own
//! panel draws it.

use super::*;

/// A nearest-datum pick's plan ([`Renderer::plan_chart_nearest`]): one slot
/// per registered series, in registry order.
pub(super) struct NearestPlan {
    pub(super) slots: Vec<crate::gpu_pick::NearestSlot>,
    pub(super) monotonic_rows: Vec<crate::renderer::MonotonicPickRows>,
    /// The subplot whose layer group was searched (`None`: the base layer
    /// and its overlays).
    pub(super) subplot: Option<usize>,
    /// The layer an exact tie goes to.
    pub(super) active: crate::LayerRef,
    pub(super) set: AssemblySet,
}

impl Renderer {
    /// Each series' datum nearest to the cursor, and the nearest of them,
    /// on every pickable layer drawn at the cursor (#381): the base layer
    /// and its overlays, or, over a subplot, that subplot and its overlays.
    ///
    /// Each series is placed with the projection its panel draws it with
    /// (each layer's own axes, a line offset member's own panel, a 3D
    /// chart's camera), and its distance is the screen distance from the
    /// cursor to the datum. There is no pick reach:
    /// `request.max_distance_px` is not used, and a series the draw places
    /// any datum of always answers. No style is read: a line is picked by
    /// its points, a marker by its centre.
    ///
    /// The nearest datum is the nearest of all, whatever its layer; an
    /// exact distance tie goes to the active layer, then to the series
    /// drawn later (on top). [`crate::gpu_pick::NearestPick::per_series`]
    /// keeps every series' answer with its layer, so a host can apply a
    /// rule of its own (the active layer only, for example). Whether the
    /// cursor hits anything is not decided here.
    ///
    /// The typed data picks ([`ChartMut::pick_data`]) and the DataLess
    /// series (energy levels, Feynman diagrams) are not part of this pick.
    /// A chart whose series read a streamed source is refused with
    /// [`crate::gpu_pick::GpuPickError::ColumnNotResident`] (rule 8), as
    /// [`ChartMut::pick`] refuses it; a streamed display keeps its own
    /// pick.
    pub(crate) fn pick_chart_nearest(
        &mut self,
        id: ChartId,
        request: GpuPickRequest,
    ) -> crate::Result<crate::gpu_pick::NearestPickTicket> {
        let result = self.pick_chart_nearest_unreported(id, request);
        self.reported_as(result.map_err(FiggyError::from), std::convert::identity)
    }

    pub(super) fn pick_chart_nearest_unreported(
        &mut self,
        id: ChartId,
        request: GpuPickRequest,
    ) -> std::result::Result<crate::gpu_pick::NearestPickTicket, crate::gpu_pick::GpuPickError>
    {
        self.pick_chart_nearest_grouped(id, request)
            .map(|(ticket, _, _)| ticket)
    }

    /// [`ChartMut::pick_nearest`], with the subplot whose layer group it
    /// searched (`None`: the base layer and its overlays) and the layer an
    /// exact tie goes to.
    fn pick_chart_nearest_grouped(
        &mut self,
        id: ChartId,
        request: GpuPickRequest,
    ) -> std::result::Result<
        (
            crate::gpu_pick::NearestPickTicket,
            Option<usize>,
            crate::LayerRef,
        ),
        crate::gpu_pick::GpuPickError,
    > {
        let planned = self.plan_chart_nearest(id, request)?;
        let picker = &mut self.picker;
        let active_registry =
            picker
                .active
                .as_ref()
                .ok_or(crate::gpu_pick::GpuPickError::Internal(
                    "successful chart preparation publishes an active picker registry",
                ))?;
        let pipelines = match &mut picker.nearest {
            Some(pipelines) if pipelines.set() == planned.set => pipelines,
            slot => slot.insert(crate::gpu_pick::NearestPickPipelines::new(planned.set)),
        };
        let mut ticket = active_registry.engine.pick_nearest(
            pipelines,
            &self.pool,
            request.display_scale,
            &planned.slots,
            planned.active,
        )?;
        ticket.monotonic = planned.monotonic_rows;
        Ok((ticket, planned.subplot, planned.active))
    }

    /// The nearest-datum pick's plan at `request`'s cursor: the layer group
    /// drawn there, each series' slot placed where its panel draws it, with
    /// the picker registry prepared for the plan's series (in slot order).
    pub(super) fn plan_chart_nearest(
        &mut self,
        id: ChartId,
        request: GpuPickRequest,
    ) -> std::result::Result<NearestPlan, crate::gpu_pick::GpuPickError> {
        self.pick_health()?;
        self.ensure_gpu_picking()?;
        self.admit_chart_shaders(id);
        let state = self
            .chart_states
            .get(&id)
            .ok_or(crate::gpu_pick::GpuPickError::UnknownChart(id))?;
        // A streamed source is refused (rule 8), as every registered-chart
        // pick refuses one.
        for series in &state.series {
            if let Err(FiggyError::ColumnNotResident { id }) = self.require_resident_series(series)
            {
                return Err(crate::gpu_pick::GpuPickError::ColumnNotResident(id));
            }
        }
        let displayed = place_document(
            &state.config,
            request.display_scale,
            request.display_panel_px,
        );
        // The layer group at the cursor: over a subplot (on the base layer)
        // the subplot drawn there, otherwise the active layer's group.
        let active = subplot_route(&state.config, &displayed, request.canvas_position_px)
            .unwrap_or_else(|| state.config.active_layer());
        let (first, overlays, subplot) = match active {
            crate::LayerRef::Subplot(index) | crate::LayerRef::SubplotOverlay(index, _) => (
                crate::LayerRef::Subplot(index),
                state.config.subplots[index].config.overlays.len(),
                Some(index),
            ),
            _ => (crate::LayerRef::Base, state.config.overlays.len(), None),
        };
        let active = match active {
            crate::LayerRef::Annotations => crate::LayerRef::Base,
            layer => layer,
        };
        let series = pickable_series(&self.pool, &state.series);
        let monotonic_rows = self
            .monotonic
            .pick_rows(&series)
            .map_err(crate::gpu_pick::GpuPickError::from_figgy)?;
        let mut descriptors = Vec::new();
        let mut slots = Vec::new();
        descriptors.try_reserve_exact(series.len()).map_err(|_| {
            crate::gpu_pick::GpuPickError::AllocationFailed {
                resource: "nearest pick plan",
            }
        })?;
        slots.try_reserve_exact(series.len()).map_err(|_| {
            crate::gpu_pick::GpuPickError::AllocationFailed {
                resource: "nearest pick slots",
            }
        })?;
        let mut needed = crate::shader_assembly::AssemblySet::Basic;
        // The layers drawn as panels of their own: a document squeezed
        // below its margins draws its base panel alone, with every series
        // on it (`expand_for_render`), and a layer it does not draw is not
        // planned again, so each series is planned once.
        let panel_count =
            render_panel_count(&displayed).map_err(crate::gpu_pick::GpuPickError::from_figgy)?;
        let panel_layers = displayed.panel_layers();
        for k in 0..=overlays {
            let layer = match (k, subplot) {
                (0, _) => first,
                (k, Some(index)) => crate::LayerRef::SubplotOverlay(index, k - 1),
                (k, None) => crate::LayerRef::Overlay(k - 1),
            };
            let drawn_as = panel_layers
                .get(panel_index(&displayed, panel_count, layer))
                .copied();
            if k > 0 && drawn_as != Some(layer) {
                continue;
            }
            // The group's first layer is planned as the panel draws it: the
            // base panel when the document fell back to it.
            let layer = drawn_as.unwrap_or(layer);
            let inputs = layer_pick_inputs(&displayed, layer, &series)?;
            let plan = PickChartPlan::new_in(
                &inputs.panel,
                &inputs.series,
                BarSlotScope::Declared(&displayed, &series),
            )?;
            let first_member = inputs.series.len() - inputs.member_count();
            for descriptor in plan.descriptors {
                // A line offset member is placed where its own panel draws
                // it; every other series where its layer's panel does.
                let position = inputs
                    .series
                    .iter()
                    .position(|item| item.series_id == descriptor.series_id);
                let panel = position
                    .and_then(|position| position.checked_sub(first_member))
                    .map_or(&*inputs.panel, |member| &inputs.member_panels[member]);
                let mut transform = data_render::scatter_transform_from_config(panel);
                transform.marker_window = pick_marker_window(panel, &request, &transform);
                needed = needed.max(transform.shader_set_needed());
                let moved = pick_request_for_markers(panel, request);
                let chart_rect = panel.chart_area.0;
                let query = crate::gpu_pick::GpuPickQuery {
                    transform,
                    chart_rect_px: [
                        chart_rect.x as f32,
                        chart_rect.y as f32,
                        chart_rect.width as f32,
                        chart_rect.height as f32,
                    ],
                    data_area_px: None,
                    canvas_position_px: moved.canvas_position_px,
                    max_distance_px: 0.0,
                    draw_style: crate::gpu_pick::GpuPickDrawStyle::of(&panel.draw_style),
                };
                // A 3D panel: its camera mapped onto the cursor's pixel, as
                // the 3D ID pick maps it (`Renderer::pick_surface`), and the
                // series' height column.
                let view3d = panel.view_3d().and_then(|_| {
                    let (px, py) = (
                        f64::from(moved.canvas_position_px[0]),
                        f64::from(moved.canvas_position_px[1]),
                    );
                    let target = ((px - 0.5, py - 0.5), (1.0, 1.0));
                    let camera = data_render::surface_mesh::view3d_gpu(panel, target, target)?;
                    let heights = position
                        .and_then(|position| panel.drawn_z_column(&inputs.series[position]))
                        .and_then(|z| self.pool.handle_for(z))
                        .and_then(|handle| {
                            Some((
                                u32::try_from(handle.offset / 4).ok()?,
                                u32::try_from(handle.len_values).ok()?,
                            ))
                        })
                        .unwrap_or((0, 0));
                    Some((camera, heights))
                });
                // A molecule's bond slot (#560): its atoms' x and y lane
                // bases and the atom count; the heights are `view3d`'s.
                let lane = |id: &str| {
                    self.pool.handle_for(id).and_then(|handle| {
                        Some((
                            u32::try_from(handle.offset / 4).ok()?,
                            u32::try_from(handle.len_values).ok()?,
                        ))
                    })
                };
                // A cartoon's trace slot (#562): the same kernel in its
                // trace mode, over the residues' x, y (and `view3d`'s
                // heights) and the chain column.
                let cartoon = descriptor
                    .resource
                    .molecule_bonds
                    .then(|| position.map(|position| &inputs.series[position]))
                    .flatten()
                    .and_then(|cfg| Some((cfg, cfg.render_type.cartoon()?)));
                let bonds = if let Some((cfg, cartoon)) = cartoon {
                    let chain = match &cartoon.chain {
                        Some(id) => match lane(id) {
                            Some((base, _)) => base.saturating_add(1),
                            None => continue,
                        },
                        None => 0,
                    };
                    // The residues the draw counts: every per-residue
                    // column bounds them, as it bounds the draw.
                    let Some(residues) = cartoon
                        .columns()
                        .try_fold(u32::MAX, |count, id| Some(count.min(lane(id)?.1)))
                    else {
                        continue;
                    };
                    match (
                        lane(&cfg.x_column),
                        lane(&cfg.y_column),
                        view3d.as_ref().map(|(_, heights)| *heights),
                    ) {
                        (Some((x_base, x_len)), Some((y_base, y_len)), Some((_, z_len))) => {
                            Some(crate::gpu_pick::NearestBonds {
                                x_base,
                                y_base,
                                atoms: x_len.min(y_len).min(z_len).min(residues),
                                element_base: chain,
                                radius_base_plus_one: 0,
                                atom_scale: 0.0,
                                fixed_radius: 0.0,
                                radius_to_box: 0.0,
                                trace: true,
                            })
                        }
                        _ => continue,
                    }
                } else if descriptor.resource.molecule_bonds {
                    let molecule = position.map(|position| &inputs.series[position]);
                    let Some((cfg, molecule)) =
                        molecule.and_then(|cfg| Some((cfg, cfg.render_type.molecule()?)))
                    else {
                        continue;
                    };
                    let style = molecule.resolved_style();
                    let radius = match &molecule.radius {
                        Some(id) => match lane(id) {
                            Some((base, _)) => base.saturating_add(1),
                            None => continue,
                        },
                        None => 0,
                    };
                    match (
                        lane(&cfg.x_column),
                        lane(&cfg.y_column),
                        lane(&molecule.elements),
                        view3d.as_ref().map(|(_, heights)| *heights),
                    ) {
                        (
                            Some((x_base, x_len)),
                            Some((y_base, y_len)),
                            Some((element_base, element_len)),
                            Some((_, z_len)),
                        ) => {
                            let licorice =
                                style.representation == crate::MoleculeRepresentation::Licorice;
                            Some(crate::gpu_pick::NearestBonds {
                                x_base,
                                y_base,
                                atoms: x_len.min(y_len).min(z_len).min(element_len),
                                element_base,
                                radius_base_plus_one: radius,
                                atom_scale: style.atom_scale,
                                fixed_radius: if licorice { style.bond_radius } else { 0.0 },
                                radius_to_box: data_render::molecule::molecule_radius_to_box(panel),
                                trace: false,
                            })
                        }
                        _ => continue,
                    }
                } else {
                    None
                };
                // A series on a genomic axis (#645): its segment columns and
                // the panel's start table, placed by the genomic kernel.
                let genomic = match position.map(|position| &inputs.series[position]) {
                    Some(cfg) if crate::renderer::device::series_on_genomic_axis(cfg) => {
                        let segments = |id: &Option<crate::data::ColumnId>| match id {
                            Some(id) => lane(id),
                            None => Some((0, 0)),
                        };
                        let (Some(x), Some(y)) = (
                            segments(&cfg.x_segment_column),
                            segments(&cfg.y_segment_column),
                        ) else {
                            continue;
                        };
                        let Some(starts) =
                            self.genomic_pick_starts(state.ink_view.as_ref(), panel)?
                        else {
                            continue;
                        };
                        Some(crate::gpu_pick::NearestGenomic {
                            segments: [x, y],
                            starts,
                        })
                    }
                    _ => None,
                };
                let clip_px = panel.data_area().ok().map(|area| {
                    let area = area.0;
                    [
                        area.x as f32,
                        area.y as f32,
                        area.width as f32,
                        area.height as f32,
                    ]
                });
                slots.push(crate::gpu_pick::NearestSlot {
                    query,
                    layer,
                    view3d,
                    bonds,
                    genomic,
                    clip_px,
                });
                descriptors.push(descriptor);
            }
        }
        let set = self.picker.ready_bundle()?.set;
        if set < needed {
            return Err(crate::gpu_pick::GpuPickError::Internal(
                "a chart with an axis break, a probability or Web Mercator axis or polar coordinates is picked with a shader set that holds them",
            ));
        }
        self.picker
            .prepare_plan(&self.pool, id, PickChartPlan { descriptors })?;
        Ok(NearestPlan {
            slots,
            monotonic_rows,
            subplot,
            active,
            set,
        })
    }

    /// The pick of a registered chart (#381), [`ChartMut::pick`]: the
    /// nearest-datum pick of [`ChartMut::pick_nearest`], and a read of
    /// the ink masks of the same layer group around the cursor, brought up
    /// to date first ([`Self::refresh_ink_masks`], #569). The cursor
    /// hits when ink lies within `request.max_distance_px` canvas pixels
    /// of it; the series that owns the nearest inked texel decides the hit
    /// (an exact tie goes to the active layer, then to the panel and the
    /// series drawn later).
    pub(super) fn pick_chart_inked(
        &mut self,
        id: ChartId,
        request: GpuPickRequest,
    ) -> std::result::Result<crate::gpu_pick::GpuPickTicket, crate::gpu_pick::GpuPickError> {
        let reach = request.max_distance_px;
        let cursor = request.canvas_position_px;
        let reads_ink = reach.is_finite() && reach >= 0.0 && cursor.iter().all(|c| c.is_finite());
        // The masks are drawn on demand (#569): each panel whose data
        // layer changed since its mask was drawn is drawn again here, and
        // the passes are submitted before the read below. They go before
        // the nearest compute (#692): on a tiling GPU a large pass that
        // starts while earlier work still runs takes the driver's second
        // parameter buffer, and its first overflow there costs one partial
        // render per tile band (Apple M4: ~400 ms once per process); an
        // idle host's first pick then starts the ink pass on an idle GPU.
        if reads_ink {
            self.refresh_ink_masks(id, Some(crate::gpu_pick::InkRead::bounds(cursor, reach)))
                .map_err(crate::gpu_pick::GpuPickError::from_figgy)?;
        }
        let (nearest, subplot, active_layer) = self.pick_chart_nearest_grouped(id, request)?;
        if !reads_ink {
            return Ok(crate::gpu_pick::GpuPickTicket::from_nearest(nearest, None));
        }
        let state = self
            .chart_states
            .get(&id)
            .ok_or(crate::gpu_pick::GpuPickError::UnknownChart(id))?;
        let layers = state.config.panel_layers();
        let in_group = |layer: crate::LayerRef| match (subplot, layer) {
            (None, crate::LayerRef::Base | crate::LayerRef::Overlay(_)) => true,
            (
                Some(index),
                crate::LayerRef::Subplot(at) | crate::LayerRef::SubplotOverlay(at, _),
            ) => at == index,
            _ => false,
        };
        let mut masks = Vec::new();
        masks.try_reserve_exact(layers.len()).map_err(|_| {
            crate::gpu_pick::GpuPickError::AllocationFailed {
                resource: "ink read masks",
            }
        })?;
        for mask in self.ink_masks.iter().filter(|mask| mask.chart == id) {
            let layer = layers
                .get(mask.panel)
                .copied()
                .unwrap_or(crate::LayerRef::Base);
            if !in_group(layer) {
                continue;
            }
            // The active layer's panels first, then the panel drawn later.
            let rank = (u64::from(layer == active_layer) << 32)
                | u64::try_from(mask.panel).unwrap_or(u64::from(u32::MAX));
            masks.push(crate::gpu_pick::InkMaskRead {
                texture: &mask.texture,
                origin: [i64::from(mask.panel_rect.x), i64::from(mask.panel_rect.y)],
                layer,
                rank,
                owners: &mask.owners,
            });
        }
        let active = self
            .picker
            .active
            .as_ref()
            .ok_or(crate::gpu_pick::GpuPickError::Internal(
                "successful chart preparation publishes an active picker registry",
            ))?;
        let ink =
            crate::gpu_pick::InkRead::submit(&active.engine.handles(), &masks, cursor, reach)?;
        Ok(crate::gpu_pick::GpuPickTicket::from_nearest(nearest, ink))
    }
}

impl Renderer {
    /// The start table a pick of a series on `panel`'s genomic axes reads
    /// (#645): the chart's ink view's (`ink_view`) when one of its panels
    /// was written from the same tables, else one written for this pick.
    /// `None` when the panel has no genomic axis.
    #[cfg_attr(not(feature = "genomic"), allow(unused_variables))]
    pub(in crate::renderer) fn genomic_pick_starts(
        &self,
        ink_view: Option<&ChartView>,
        panel: &Config,
    ) -> std::result::Result<Option<crate::gpu_pick::NearestStarts>, crate::gpu_pick::GpuPickError>
    {
        #[cfg(feature = "genomic")]
        {
            if let Some(view) = ink_view
                && let Some(held) = std::iter::once(view)
                    .chain(&view.overlay_views)
                    .filter_map(|view| view.genomic.as_ref())
                    .find(|held| held.matches(panel))
            {
                return Ok(Some(crate::gpu_pick::NearestStarts::held(
                    held.buffer(),
                    data_render::genomic_compressed(panel),
                )));
            }
            let Some(axes) = data_render::genomic_axes(panel) else {
                return Ok(None);
            };
            let table = data_render::create_starts_table(&self.device, &self.gpu_ledger, axes)
                .map_err(crate::gpu_pick::GpuPickError::from_figgy)?;
            Ok(Some(crate::gpu_pick::NearestStarts::written(
                table,
                data_render::genomic_compressed(panel),
            )))
        }
        #[cfg(not(feature = "genomic"))]
        Ok(None)
    }
}

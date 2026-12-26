//! Per-series extras: selection highlights, value labels, parallel rows
//! and trees.

use super::*;

impl PrepareContext<'_> {
    /// A series' selection highlights: its picked rings, bars and fields.
    pub(super) fn selection_layers<'a>(
        &'a self,
        s: &SeriesInputs<'a, '_>,
        bar: Option<&data_render::ColumnBarLayer<'a>>,
        category_bars: Option<&data_render::ColumnCategoryBarLayer<'a>>,
        violin: Option<&data_render::ColumnCategoryBarLayer<'a>>,
        box_points: Option<&data_render::ColumnCategoryBarLayer<'a>>,
        mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
    ) -> Result<selection_prepare::SelectionLayers<'a>> {
        let SeriesInputs {
            view,
            chart_config,
            pipelines,
            products,
            styled,
            column_buffer,
            phase,
            idx,
            primitives,
            x_h,
            y_h,
            z_3d,
            ..
        } = *s;
        let series = &s.series;
        let camera_binding = |mapped: bool| self.camera_binding(s, mapped);
        let layers = if phase.is_some() {
            selection_prepare::SelectionLayers {
                picked: Vec::new(),
                selected_bars: Vec::new(),
                selected_fields: Vec::new(),
            }
        } else {
            self.build_selection_layers(
                view,
                chart_config,
                series,
                pipelines,
                selection_prepare::SelectionColumns {
                    buffer: column_buffer,
                    x: x_h,
                    y: y_h,
                    bar: bar.map(|layer| (layer.edges, layer.values)),
                    category: category_bars.map(|layer| layer.data.clone()),
                    violin: violin.map(|layer| (layer.data.clone(), layer.count)),
                    box_points: box_points.map(|layer| layer.data.clone()),
                    rows: selection_prepare::SelectionRows::RESIDENT,
                    mapped_point_bg: None,
                    view3d: z_3d
                        .filter(|_| primitives.scatter || primitives.vector)
                        .map(|z| {
                            camera_binding(styled.is_none() && series.style.scatter_map.is_some())
                                .map(|binding| (z, binding))
                        })
                        .transpose()?,
                },
                products
                    .contours
                    .get(idx)
                    .and_then(|series| series.scratch.as_ref()),
                styled.is_none(),
                &mut lookup,
            )?
        };
        Ok(layers)
    }

    /// A bar, box or radar series' value labels over its own geometry.
    pub(super) fn value_label_layer<'a>(
        &'a self,
        s: &SeriesInputs<'a, '_>,
        category_bars: Option<&data_render::ColumnCategoryBarLayer<'a>>,
        mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
    ) -> Result<Option<data_render::ColumnValueLabelLayer<'a>>> {
        let SeriesInputs {
            view,
            chart_config,
            pipelines,
            products,
            column_buffer,
            phase,
            idx,
            cfg,
            rt,
            primitives,
            ..
        } = *s;
        let series = &s.series;
        // Value labels: the atlas this prepare resolved for the series,
        // placed over the series' own category bar group 3 (a bar or
        // box series') or its category and value columns (a radar
        // series'), with its uniform at the style's display scale. Only
        // a series that draws its bars, boxes or polygon draws labels.
        let atlas = products
            .contours
            .get(idx)
            .and_then(|series| series.value_labels.as_ref());
        let value_labels = match atlas {
            Some(atlas) if phase.is_none() => {
                let data = match category_bars {
                    Some(layer) => Some(layer.data.clone()),
                    None if rt.radar().is_some() && primitives.line => {
                        Some(self.radar_label_columns(
                            chart_config,
                            s.series_specs.iter().map(|spec| spec.config),
                            cfg,
                            column_buffer,
                            series.style.display_scale,
                            &mut lookup,
                        )?)
                    }
                    None => None,
                };
                // A radar series' labels are placed with those of its label
                // group's members (#272), whose cells come from the atlases
                // this prepare resolved for them.
                // A registered series' data is kept by its atlas entry
                // (#443); any other is built here.
                let kept = products
                    .contours
                    .get(idx)
                    .and_then(|series| series.value_label_data.clone());
                let labels = match kept {
                    Some(labels) => Some(labels),
                    None => self.value_label_data(
                        chart_config,
                        s.series_specs.iter().map(|spec| spec.config),
                        cfg,
                        atlas,
                        series.style.display_scale,
                        |index, _| {
                            Ok(products
                                .contours
                                .get(index)
                                .and_then(|series| series.value_labels.clone()))
                        },
                    )?,
                };
                // The series' label kind picks its pipelines (#626).
                let kinds = data_render::value_label_kind(&cfg.render_type, true)
                    .and_then(|(kind, _)| PrecisePipeline::value_label(kind));
                let pipeline = kinds.and_then(|(draw, _)| pipelines.precise(draw));
                match (data, labels, pipeline) {
                    (Some(data), Some(labels), Some(pipeline)) => {
                        Some(data_render::ColumnValueLabelLayer {
                            pipeline,
                            transform_bg: &view.transform_bg,
                            labels,
                            data,
                            selected: selected_value_label(chart_config, cfg)
                                .zip(kinds.and_then(|(_, selection)| pipelines.precise(selection))),
                        })
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        Ok(value_labels)
    }

    /// A tree series' wedges, edges and markers, and its picked subtree
    /// (#646). `None` while one of its pipelines is not created yet.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn tree_layer<'a>(
        &'a self,
        view: &'a ChartView,
        chart_config: &'a Config,
        pipelines: &'a TargetPipelines,
        column_buffer: &'a wgpu::Buffer,
        series: Series<'a>,
        tree: &model::hierarchy::TreeSeries,
        mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
    ) -> Result<Option<data_render::ColumnTreeLayer<'a>>> {
        // Edges coloured by node draw from their own entry (#664).
        let edge_kind = if tree.node_colors.is_some() {
            PrecisePipeline::TreeColored
        } else {
            PrecisePipeline::Tree
        };
        let (Some(edges), Some(dots), Some(wedges)) = (
            pipelines.precise(edge_kind),
            pipelines.precise(PrecisePipeline::TreeDot),
            pipelines.precise(PrecisePipeline::TreeWedge),
        ) else {
            return Ok(None);
        };
        let cfg = series.config;
        let scale = series.style.display_scale;
        // The picked node: a point selection of this series. Its subtree is
        // redrawn in the selection's style.
        let visual = selection_prepare::point_selection_visuals(
            chart_config,
            cfg,
            selection_prepare::SelectionRows::RESIDENT.refs,
        )
        .into_iter()
        .next();
        let selected_row = visual
            .as_ref()
            .and_then(|visual| u32::try_from(visual.point_index).ok());
        let tree_bgl = data_render::create_tree_data_bind_group_layout(&self.device);
        let data = build_tree_data(
            &self.device,
            self.gpu_ledger,
            &tree_bgl,
            column_buffer,
            self.pool,
            cfg,
            tree,
            scale,
            selected_row,
            &mut lookup,
        )?;
        let selected = visual
            .zip(pipelines.precise(PrecisePipeline::TreeSelection))
            .map(|(visual, pipeline)| {
                let style =
                    PrimitiveStyle::from_color_with_width(visual.color, visual.width_px * scale);
                let buffer = data_render::create_style_uniform_buffer(&self.device, &style);
                data_render::TreeSelection {
                    pipeline,
                    style_bg: data_render::create_style_bind_group(
                        &self.device,
                        self.style_bgl,
                        &buffer,
                    ),
                }
            });
        // The nodes a row set highlights (#651): each node's own pieces in
        // one draw through the picked subtree's entry, its style marked.
        let highlighted = match cfg.highlight_rows.as_deref() {
            Some(id)
                if chart_config
                    .picked_data
                    .as_ref()
                    .is_none_or(|look| look.visible) =>
            {
                match self.row_set_lanes(cfg, id, &mut lookup)? {
                    Some((base, count)) => {
                        if count.checked_mul(3).is_none() {
                            return Err(FiggyError::GpuResourceLimit {
                                resource: "figgy highlighted tree pieces",
                                requested: u64::from(count) * 3,
                                limit: u64::from(u32::MAX),
                            });
                        }
                        let look = chart_config
                            .picked_data
                            .clone()
                            .unwrap_or_else(crate::DataSelectionsConfig::new);
                        let mut style = PrimitiveStyle::from_color_with_width(
                            look.highlight_color,
                            look.outline_width_px * scale,
                        );
                        style.shape_id = data_render::SELECTION_ROWS_SHAPE;
                        style.cap_half_px = f32::from_bits(base);
                        let buffer = data_render::create_style_uniform_buffer(&self.device, &style);
                        let pipeline = pipelines.precise(PrecisePipeline::TreeSelection).ok_or(
                            FiggyError::internal("prepare ensured the tree selection pipeline"),
                        )?;
                        Some((
                            data_render::TreeSelection {
                                pipeline,
                                style_bg: data_render::create_style_bind_group(
                                    &self.device,
                                    self.style_bgl,
                                    &buffer,
                                ),
                            },
                            count,
                        ))
                    }
                    None => None,
                }
            }
            _ => None,
        };
        // The tip leaders (#664): their own entry in the leader's colour,
        // width and dash.
        let leaders = match &tree.tip_leaders {
            Some(line) => {
                let Some(pipeline) = pipelines.precise(PrecisePipeline::TreeLeader) else {
                    return Ok(None);
                };
                let mut style =
                    PrimitiveStyle::from_color_with_width(line.line_color, line.line_width * scale);
                style.pack_dash_pattern(line.line_style.pattern(), scale);
                let buffer = data_render::create_style_uniform_buffer(&self.device, &style);
                Some(data_render::TreeLeaders {
                    pipeline,
                    style_bg: data_render::create_style_bind_group(
                        &self.device,
                        self.style_bgl,
                        &buffer,
                    ),
                })
            }
            None => None,
        };
        let arcs = crate::line_step::arc_pieces(chart_config.polar());
        let mode = crate::line_step::mode_word(model::LineInterpolation::Linear, arcs);
        Ok(Some(data_render::ColumnTreeLayer {
            pipelines: data_render::TreePipelines {
                edges,
                dots,
                wedges,
            },
            transform_bg: &view.transform_bg,
            style_bg: &series.style.line_bg,
            data,
            vertices: crate::line_step::strip_vertex_count(4, mode),
            wedge_vertices: 3 * arcs.max(1),
            selected,
            highlighted,
            leaders,
        }))
    }

    /// A parallel coordinates series' rows and its picked row.
    pub(super) fn parallel_layer<'a>(
        &'a self,
        s: &SeriesInputs<'a, '_>,
        mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
    ) -> Result<Option<data_render::ColumnParallelLayer<'a>>> {
        let SeriesInputs {
            view,
            chart_config,
            pipelines,
            column_buffer,
            phase,
            cfg,
            rt,
            primitives,
            ..
        } = *s;
        let series = &s.series;
        // A parallel coordinates series' rows (#141): the axis lane and
        // range tables over the chart's parallel axes, the rows coloured
        // through the value map `ensure_value_map_scratch` resolved when
        // a colour column is named. Resident and precise only; the
        // picked row (a point selection of this series) is redrawn in
        // the selection's style over every body.
        let parallel = if primitives.parallel && phase.is_none() {
            let value_map = match rt.parallel().and_then(|p| p.color_column.as_deref()) {
                Some(_) => {
                    &self
                        .value_map_cache
                        .get(cfg.series_id.as_str())
                        .ok_or_else(|| FiggyError::InvalidSeriesConfig {
                            series_id: cfg.series_id.clone(),
                            kind: crate::RuleKind::ParallelValueMapMissing,
                        })?
                        .buffers
                }
                None => self.neutral_point_value_map_buffers,
            };
            let data = build_parallel_data(
                &self.device,
                self.gpu_ledger,
                self.parallel_bgl,
                column_buffer,
                value_map,
                chart_config,
                cfg,
                &mut lookup,
            )?;
            let selected = selection_prepare::point_selection_visuals(
                chart_config,
                cfg,
                selection_prepare::SelectionRows::RESIDENT.refs,
            )
            .into_iter()
            .next()
            .zip(pipelines.precise(PrecisePipeline::LineParallelSelection))
            .and_then(|(visual, pipeline)| {
                let row = u32::try_from(visual.point_index).ok()?;
                let style = PrimitiveStyle::from_color_with_width(
                    visual.color,
                    visual.width_px * series.style.display_scale,
                );
                let buffer = data_render::create_style_uniform_buffer(&self.device, &style);
                Some(data_render::ParallelSelection {
                    pipeline,
                    style_bg: data_render::create_style_bind_group(
                        &self.device,
                        self.style_bgl,
                        &buffer,
                    ),
                    row,
                })
            });
            // The rows a row set highlights (#651): every row's segments in
            // one draw through the picked row's entry, its style marked.
            let highlighted = match cfg.highlight_rows.as_deref() {
                Some(id)
                    if chart_config
                        .picked_data
                        .as_ref()
                        .is_none_or(|look| look.visible) =>
                {
                    match self.row_set_lanes(cfg, id, &mut lookup)? {
                        Some((base, count)) => {
                            let segments = data.segments();
                            if u64::from(count) * u64::from(segments) > u64::from(u32::MAX) {
                                return Err(FiggyError::GpuResourceLimit {
                                    resource: "figgy highlighted parallel segments",
                                    requested: u64::from(count) * u64::from(segments),
                                    limit: u64::from(u32::MAX),
                                });
                            }
                            let look = chart_config
                                .picked_data
                                .clone()
                                .unwrap_or_else(crate::DataSelectionsConfig::new);
                            let mut style = PrimitiveStyle::from_color_with_width(
                                look.highlight_color,
                                look.outline_width_px * series.style.display_scale,
                            );
                            style.shape_id = data_render::SELECTION_ROWS_SHAPE;
                            style.cap_half_px = f32::from_bits(base);
                            let buffer =
                                data_render::create_style_uniform_buffer(&self.device, &style);
                            let pipeline = pipelines
                                .precise(PrecisePipeline::LineParallelSelection)
                                .ok_or(FiggyError::internal(
                                    "prepare ensured the parallel selection pipeline",
                                ))?;
                            Some(data_render::ParallelSelection {
                                pipeline,
                                style_bg: data_render::create_style_bind_group(
                                    &self.device,
                                    self.style_bgl,
                                    &buffer,
                                ),
                                row: count,
                            })
                        }
                        None => None,
                    }
                }
                _ => None,
            };
            Some(data_render::ColumnParallelLayer {
                pipeline: pipelines.precise(PrecisePipeline::LineParallel).ok_or(
                    FiggyError::internal("prepare ensured the parallel pipeline"),
                )?,
                transform_bg: &view.transform_bg,
                style_bg: &series.style.line_bg,
                data,
                selected,
                highlighted,
            })
        } else {
            None
        };
        Ok(parallel)
    }
}

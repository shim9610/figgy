//! Bar layers: category bars, box plots, range bars, violins and histograms.

use super::*;

impl PrepareContext<'_> {
    /// A category bar, box plot or range bar series' bars, over its
    /// panel's group of the same kind.
    pub(super) fn category_bar_layer<'a>(
        &'a self,
        s: &SeriesInputs<'a, '_>,
        mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
    ) -> Result<Option<data_render::ColumnCategoryBarLayer<'a>>> {
        let SeriesInputs {
            chart_config,
            series_specs,
            bar_slots,
            pipelines,
            column_buffer,
            phase,
            cfg,
            rt,
            primitives,
            ..
        } = *s;
        let series = &s.series;
        // Category bars: the group is this panel's category bar series;
        // the params and the override table are resolved against the
        // panel's categorical axis on every prepare, so a reordered axis
        // or an edited override is drawn at once. No streamed form.
        let category_bars = if primitives.category_bars && phase.is_none() {
            let bars = rt.category_bars().ok_or(FiggyError::internal(
                "the category bar primitive has a category bar config",
            ))?;
            let group = series_specs
                .iter()
                .filter(|s| {
                    effective_series_primitives(&chart_config.draw_style, &s.config.render_type)
                        .category_bars
                })
                .map(|s| s.config);
            let params = category_bar_params(
                chart_config,
                group.clone(),
                cfg,
                bar_slots,
                series.style.display_scale,
                &mut lookup,
                self.pool,
            )?;
            let style_map = crate::renderer::style::category_bar_style_map(
                &self.device,
                self.per_point_style_map_bgl,
                category_bar_categories(chart_config).unwrap_or(&[]),
                bars,
                series.style.display_scale,
            )?;
            // A letter's outline follows the group's value lanes (#671),
            // and an error record goes last (#902).
            let letter_words = category_bar_letter_words(cfg)?;
            let errors = category_bar_error_record(
                chart_config,
                cfg,
                series.style.display_scale,
                &mut lookup,
            )?;
            let record = errors.as_ref().map_or(&[][..], |r| &r[..]);
            let data = data_render::create_category_bar_data_bind_group(
                &self.device,
                self.gpu_ledger,
                self.category_bar_data_bgl,
                column_buffer,
                &params,
                (params.members as usize)
                    .saturating_add(letter_words)
                    .saturating_add(record.len()),
                |push| {
                    category_bar_lanes(chart_config, group, cfg, &mut lookup, &mut *push)?;
                    push_category_bar_letter(cfg, push);
                    record.iter().for_each(|&word| push(word));
                    Ok(())
                },
                style_map,
            )?;
            let kind = if letter_words > 0 {
                PrecisePipeline::CategoryBarLetter
            } else {
                PrecisePipeline::CategoryBar
            };
            Some((
                data,
                params.count,
                data_render::BarLayerKind::CategoryBars,
                data_render::CATEGORY_BAR_VERTICES,
                pipelines.precise(kind).ok_or(FiggyError::internal(
                    "prepare ensured category bar pipeline",
                ))?,
                errors
                    .map(|_| {
                        pipelines.precise(PrecisePipeline::CategoryBarErrors).ok_or(
                            FiggyError::internal("prepare ensured the bar error pipeline"),
                        )
                    })
                    .transpose()?,
            ))
        } else if primitives.box_plot && phase.is_none() {
            // Box plots: the group is this panel's box plot series; the
            // params read the record's and the outlier column's member
            // lanes, and the style map resolves the overrides against the
            // panel's categorical axis on every prepare. No streamed form.
            let boxes = rt.box_plot().ok_or(FiggyError::internal(
                "the box plot primitive has a box plot config",
            ))?;
            let (params, lanes, vertices) = box_plot_params(
                chart_config,
                series_specs
                    .iter()
                    .filter(|s| {
                        effective_series_primitives(&chart_config.draw_style, &s.config.render_type)
                            .box_plot
                    })
                    .map(|s| s.config),
                cfg,
                bar_slots,
                series.style.display_scale,
                self.pool,
                &mut lookup,
            )?;
            let style_map = crate::renderer::style::box_plot_style_map(
                &self.device,
                self.per_point_style_map_bgl,
                category_bar_categories(chart_config).unwrap_or(&[]),
                boxes,
                series.style.display_scale,
            )?;
            let data = data_render::create_category_bar_data_bind_group(
                &self.device,
                self.gpu_ledger,
                self.category_bar_data_bgl,
                column_buffer,
                &params,
                lanes.len(),
                |push| {
                    lanes.iter().for_each(|&lane| push(lane));
                    Ok(())
                },
                style_map,
            )?;
            Some((
                data,
                params.count,
                data_render::BarLayerKind::BoxPlot,
                vertices,
                pipelines
                    .precise(PrecisePipeline::BoxPlot)
                    .ok_or(FiggyError::internal("prepare ensured box plot pipeline"))?,
                None,
            ))
        } else if primitives.range_bars && phase.is_none() {
            // Range bars: the group is this panel's range bar series; the
            // params read every column's lane and the style map holds the
            // part colours. No streamed form.
            let (data, count) = range_bar_data(
                &self.device,
                self.gpu_ledger,
                self.category_bar_data_bgl,
                self.per_point_style_map_bgl,
                column_buffer,
                chart_config,
                series_specs
                    .iter()
                    .filter(|s| {
                        effective_series_primitives(&chart_config.draw_style, &s.config.render_type)
                            .range_bars
                    })
                    .map(|s| s.config),
                cfg,
                bar_slots,
                series.style.display_scale,
                &mut lookup,
            )?;
            // On a genomic value axis the genomic entry places each value
            // at its row's segment start (#645); on a polar chart each bar
            // is a sector, through entries of its own (#666).
            let polar = chart_config.polar().is_some();
            let pipeline = if crate::renderer::device::series_on_genomic_axis(cfg) {
                pipelines
                    .genomic_lanes(
                        if polar {
                            GenomicPipeline::RangeBarPolar
                        } else {
                            GenomicPipeline::RangeBar
                        }
                        .on(crate::data_render::genomic_compressed(chart_config)),
                    )
                    .ok_or(FiggyError::internal(
                        "prepare ensured the genomic range bar pipeline",
                    ))?
                    .pairs
            } else {
                pipelines
                    .precise(if polar {
                        PrecisePipeline::RangeBarPolar
                    } else {
                        PrecisePipeline::RangeBar
                    })
                    .ok_or(FiggyError::internal("prepare ensured range bar pipeline"))?
            };
            // Error bars (#902) on the rectangular plain range bars the
            // model lets carry them.
            let errors =
                rt.range_bars()
                    .is_some_and(|bars| bars.errors.is_some())
                    .then(|| {
                        pipelines.precise(PrecisePipeline::RangeBarErrors).ok_or(
                            FiggyError::internal("prepare ensured the bar error pipeline"),
                        )
                    })
                    .transpose()?;
            Some((
                data,
                count,
                data_render::BarLayerKind::RangeBars,
                data_render::RANGE_BAR_VERTICES,
                pipeline,
                errors,
            ))
        } else if primitives.range_links && phase.is_none() {
            // Range links (#357): routed from the panel's range bar series
            // they name, through that series' group 3. No streamed form.
            let (data, count) = range_link_data(
                &self.device,
                self.gpu_ledger,
                self.category_bar_data_bgl,
                self.per_point_style_map_bgl,
                column_buffer,
                chart_config,
                series_specs
                    .iter()
                    .filter(|s| {
                        effective_series_primitives(&chart_config.draw_style, &s.config.render_type)
                            .range_bars
                    })
                    .map(|s| s.config),
                cfg,
                bar_slots,
                series.style.display_scale,
                &mut lookup,
            )?;
            Some((
                data,
                count,
                data_render::BarLayerKind::RangeLinks,
                data_render::RANGE_LINK_VERTICES,
                pipelines
                    .precise(PrecisePipeline::RangeLink)
                    .ok_or(FiggyError::internal("prepare ensured range link pipeline"))?,
                None,
            ))
        } else if primitives.ribbon && phase.is_none() {
            // Ribbons (#649): the series' own group 3 over the pool, its
            // links rebuilt from its columns on every draw. No streamed
            // form.
            #[cfg(feature = "ribbon")]
            {
                let ribbon = ribbon_data(
                    &self.device,
                    self.gpu_ledger,
                    self.category_bar_data_bgl,
                    self.per_point_style_map_bgl,
                    column_buffer,
                    self.pool,
                    chart_config,
                    cfg,
                    &|id| {
                        series_specs
                            .iter()
                            .map(|s| s.config)
                            .find(|s| s.series_id == id)
                    },
                    series.style.display_scale,
                    &mut lookup,
                )?;
                let kind = crate::renderer::device::RibbonPipeline::for_series(
                    false,
                    cfg,
                    crate::data_render::genomic_compressed(chart_config),
                );
                Some((
                    ribbon.data,
                    ribbon.count,
                    data_render::BarLayerKind::Ribbons,
                    ribbon.vertices,
                    pipelines.ribbon[kind as usize]
                        .as_ref()
                        .ok_or(FiggyError::internal("prepare ensured the ribbon pipeline"))?,
                    None,
                ))
            }
            #[cfg(not(feature = "ribbon"))]
            None
        } else {
            None
        };
        // A tile matrix (#648): its cells and glyphs from its own group 3
        // and glyph table, through its own module. No streamed form.
        #[cfg(feature = "tile_matrix")]
        let category_bars = match category_bars {
            None if primitives.tile_matrix && phase.is_none() => {
                let (data, counts) = tile_matrix_data(
                    &self.device,
                    self.gpu_ledger,
                    self.category_bar_data_bgl,
                    self.per_point_style_map_bgl,
                    column_buffer,
                    self.pool,
                    chart_config,
                    cfg,
                    series.style.display_scale,
                    &mut lookup,
                )?;
                Some((
                    data,
                    counts.instances(),
                    data_render::BarLayerKind::TileMatrix,
                    data_render::tile_matrix::TILE_MATRIX_VERTICES,
                    pipelines
                        .precise(PrecisePipeline::TileMatrix)
                        .ok_or(FiggyError::internal("prepare ensured tile matrix pipeline"))?,
                    None,
                ))
            }
            other => other,
        };
        let genomic = crate::renderer::device::series_on_genomic_axis(cfg)
            || crate::renderer::device::ribbon_on_genomic_axis(cfg);
        let Some((data, count, kind, vertices, pipeline, errors)) = category_bars else {
            return Ok(None);
        };
        // A ribbon's body reads `dash_len` as its dash: its lit mark leaves
        // it.
        let keep_dash = kind == data_render::BarLayerKind::Ribbons;
        let lit = self.category_lit(s, |rows| rows, genomic, keep_dash, &mut lookup)?;
        Ok(Some(data_render::ColumnCategoryBarLayer {
            kind,
            pipeline,
            errors,
            genomic,
            // The series' own group 0 when it is moved or dimmed (#1040).
            transform_bg: s.group0(genomic)?,
            style_bg: &series.style.bar_bg,
            data,
            count,
            vertices,
            lit,
        }))
    }

    /// The second draw of a dimmed category layer (#1040): its body's style
    /// marked with the row set the series highlights, so instance `i` draws
    /// row `rows[i]` (`selection_rows.wgsl`), over an unfaded group 0.
    /// `instances` is the draw's instance count from the set's length (a
    /// violin draws its every segment). `None` for a series that is not dimmed. The rows are the
    /// host's row set, read in place.
    fn category_lit<'a>(
        &'a self,
        s: &SeriesInputs<'a, '_>,
        instances: impl FnOnce(u32) -> u32,
        genomic: bool,
        keep_dash: bool,
        lookup: impl FnMut(&str) -> Result<ColumnHandle>,
    ) -> Result<Option<data_render::CategoryBarLit<'a>>> {
        if crate::renderer::selection_prepare::series_dim_opacity(self.pool, s.chart_config, s.cfg)
            .is_none()
        {
            return Ok(None);
        }
        let Some((base, count, _)) =
            self.series_highlight_lanes(s.chart_config, &s.series, lookup)?
        else {
            return Ok(None);
        };
        let mut style =
            crate::renderer::style::series_bar_style(s.rt, s.series.style.display_scale);
        style.series_salt = crate::sketch::fnv1a(&s.cfg.series_id);
        style.shape_id = data_render::SELECTION_ROWS_SHAPE;
        style.cap_half_px = f32::from_bits(base);
        if !keep_dash {
            style.dash_len = count;
        }
        let buffer = data_render::create_style_uniform_buffer(&self.device, &style);
        Ok(Some(data_render::CategoryBarLit {
            transform_bg: s.lit_group0(genomic)?,
            style_bg: data_render::create_style_bind_group(&self.device, &self.style_bgl, &buffer),
            instances: instances(count),
        }))
    }

    /// A box plot series' violins and raw points.
    pub(super) fn box_extra_layers<'a>(
        &'a self,
        s: &SeriesInputs<'a, '_>,
        mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
    ) -> Result<BoxExtraLayers<'a>> {
        let SeriesInputs {
            chart_config,
            series_specs,
            bar_slots,
            pipelines,
            column_buffer,
            phase,
            cfg,
            primitives,
            ..
        } = *s;
        let series = &s.series;
        // A box plot's violins and raw points: their own group 3 over the
        // box group's layout, under and over its boxes. No streamed form.
        let box_group = || {
            series_specs
                .iter()
                .filter(|s| {
                    effective_series_primitives(&chart_config.draw_style, &s.config.render_type)
                        .box_plot
                })
                .map(|s| s.config)
        };
        let mut box_extra = |points: bool, pipeline: Option<&'a wgpu::RenderPipeline>| {
            let kind = if points {
                data_render::BarLayerKind::BoxPoints
            } else {
                data_render::BarLayerKind::Violins
            };
            box_extras_data(
                &self.device,
                self.gpu_ledger,
                self.category_bar_data_bgl,
                self.per_point_style_map_bgl,
                column_buffer,
                self.pool,
                chart_config,
                box_group(),
                cfg,
                bar_slots,
                series.style.display_scale,
                &mut lookup,
                points,
            )
            .and_then(|(data, count, _)| {
                // A violin's highlighted groups again over its faded
                // segments (#1040); a raw point is not a row of the set.
                let lit = if points {
                    None
                } else {
                    self.category_lit(s, |_| count, false, false, &mut lookup)?
                };
                Ok(data_render::ColumnCategoryBarLayer {
                    genomic: false,
                    kind,
                    errors: None,
                    pipeline: pipeline
                        .ok_or(FiggyError::internal("prepare ensured the violin pipelines"))?,
                    transform_bg: s.group0(false)?,
                    style_bg: &series.style.bar_bg,
                    data,
                    count,
                    vertices: data_render::VIOLIN_VERTICES,
                    lit,
                })
            })
        };
        let violin = (primitives.violin && phase.is_none())
            .then(|| box_extra(false, pipelines.precise(PrecisePipeline::Violin)))
            .transpose()?;
        let box_points = (primitives.box_points && phase.is_none())
            .then(|| box_extra(true, pipelines.precise(PrecisePipeline::BoxPoints)))
            .transpose()?;
        Ok((violin, box_points))
    }

    /// A histogram series' bars, read along the bar's own orientation.
    pub(super) fn bar_layer<'a>(
        &'a self,
        s: &SeriesInputs<'a, '_>,
    ) -> Result<Option<data_render::ColumnBarLayer<'a>>> {
        let SeriesInputs {
            view,
            pipelines,
            column_buffer,
            phase,
            rt,
            primitives,
            x_h,
            y_h,
            ..
        } = *s;
        let series = &s.series;
        // Bars: the edge column and the value column are picked from the
        // bar's own orientation — never from the column lengths (design
        // §B.3). `Vertical` reads x as edges, `Horizontal` reads y.
        // A histogram is resident only (#284): no stream phase draws bars.
        let bar = if primitives.bar && phase.is_none() {
            let bar_cfg = extract_bar(rt)
                .ok_or(FiggyError::internal("primitives.bar implies a bar config"))?;
            let (edges, values) = match bar_cfg.orientation {
                crate::data_config::BarOrientation::Vertical => (x_h, y_h),
                crate::data_config::BarOrientation::Horizontal => (y_h, x_h),
            };
            let style_map = series.style.bar_map.as_ref();
            // The variant the slots' lanes need (#630), resolved before the
            // envelope's GPU work: a miss drops the layer, and the frame
            // builds it again once the variant is created.
            let Some(pipeline) = match style_map {
                None => pipelines
                    .precise_lanes(PrecisePipeline::Bar)
                    .ok_or(FiggyError::internal("prepare ensured bar pipeline"))?,
                Some(_) => pipelines
                    .precise_lanes(PrecisePipeline::BarMapped)
                    .ok_or(FiggyError::internal("prepare ensured mapped bar pipeline"))?,
            }
            .get(data_render::bar_lanes(&edges, &values)) else {
                return Ok(None);
            };
            Some(data_render::ColumnBarLayer {
                envelope: Some(
                    pipelines
                        .bar_envelope
                        .as_ref()
                        .ok_or(FiggyError::internal(
                            "prepare ensured histogram envelope pipeline",
                        ))?
                        .prepare(
                            &self.device,
                            &self.queue,
                            &self.gpu_ledger,
                            column_buffer,
                            edges,
                            values,
                            match bar_cfg.orientation {
                                crate::data_config::BarOrientation::Vertical => {
                                    view.panel_rect.width
                                }
                                crate::data_config::BarOrientation::Horizontal => {
                                    view.panel_rect.height
                                }
                            },
                            &view.transform_bg,
                            &series.style.bar_bg,
                            style_map.map(|map| &map.bind_group),
                        )?,
                ),
                pipeline,
                transform_bg: s.group0(false)?,
                style_bg: &series.style.bar_bg,
                style_map_bg: style_map.map(|map| &map.bind_group),
                pool_buffer: column_buffer,
                edges,
                values,
            })
        } else {
            None
        };
        Ok(bar)
    }
}

//! Bar, box and range bar selection highlights.

use super::*;

impl PrepareContext<'_> {
    /// A histogram bin's outline.
    pub(super) fn histogram_bin_selection<'a>(
        &'a self,
        s: &SelectionInputs<'a, '_>,
        selection_cfg: &crate::config::DataSelectionsConfig,
        bin_index: &usize,
        selected_bars: &mut Vec<ColumnBarSelectionLayer<'a>>,
    ) -> Result<()> {
        let SelectionInputs {
            view,
            series,
            pipelines,
            columns,
            rt,
            column_buffer,
            ..
        } = *s;
        let (edges, values) = columns
            .bar
            .ok_or(FiggyError::internal("bar primitive has selection columns"))?;
        let count = data_render::bar_instance_count(edges.len_values, values.len_values);
        let Some(instance) = columns.rows.instance(*bin_index, count as usize) else {
            return Ok(());
        };
        // The bin's global index keys its overrides, whatever
        // instance the outline draws.
        let Ok(global_bin) = u32::try_from(*bin_index) else {
            return Ok(());
        };
        // The draw's own unresolved bar `Style` with the
        // selection in lanes a bar never reads as fill or
        // border (`bar_columnar.wgsl`): the outline resolves
        // the bin's gap and width on the GPU exactly when the
        // draw binds the style map.
        let bar_cfg =
            extract_bar(rt).ok_or(FiggyError::internal("histogram selection has a bar config"))?;
        let mut outline_style = PrimitiveStyle::from_bar(bar_cfg, series.style.display_scale);
        outline_style.color_premul =
            PrimitiveStyle::from_color(selection_cfg.highlight_color).color_premul;
        outline_style.line_width_px = selection_cfg.outline_width_px;
        outline_style.dash_len = global_bin;
        let outline_buffer = data_render::create_style_uniform_buffer(&self.device, &outline_style);
        let style_bg =
            data_render::create_style_bind_group(&self.device, &self.style_bgl, &outline_buffer);
        let style_map = series.style.bar_map.as_ref();
        let pipeline = match style_map {
            Some(_) => pipelines
                .precise_lanes(PrecisePipeline::BarSelectionMapped)
                .ok_or(FiggyError::internal(
                    "prepare ensured mapped histogram selection pipeline",
                ))?,
            None => pipelines
                .precise_lanes(PrecisePipeline::BarSelection)
                .ok_or(FiggyError::internal(
                    "prepare ensured histogram selection pipeline",
                ))?,
        };
        // The variant the bin's slots need (#630); a miss leaves the
        // highlight out until the frame builds it again.
        let Some(pipeline) = pipeline.get(data_render::bar_lanes(&edges, &values)) else {
            return Ok(());
        };
        selected_bars.push(ColumnBarSelectionLayer {
            kind: data_render::BarLayerKind::Histogram,
            pipeline,
            transform_bg: &view.transform_bg,
            style_bg,
            style_map_bg: style_map.map(|map| &map.bind_group),
            pool_buffer: column_buffer,
            edges,
            values,
            instance,
            instances: 1,
            category: None,
            emit_styles: None,
            vertices: data_render::BAR_SELECTION_VERTICES,
        });
        Ok(())
    }

    /// A box plot's box or violin body.
    pub(super) fn box_selection<'a>(
        &'a self,
        s: &SelectionInputs<'a, '_>,
        selection_cfg: &crate::config::DataSelectionsConfig,
        bin_index: &usize,
        half: &Option<ViolinSide>,
        selected_bars: &mut Vec<ColumnBarSelectionLayer<'a>>,
    ) -> Result<()> {
        let SelectionInputs {
            view,
            series,
            pipelines,
            columns,
            rt,
            column_buffer,
            ..
        } = *s;
        let Some(category) = columns.category.clone() else {
            return Ok(());
        };
        let Ok(row) = u32::try_from(*bin_index) else {
            return Ok(());
        };
        let boxes = rt.box_plot().ok_or(FiggyError::internal(
            "a box plot selection has a box plot config",
        ))?;
        let mut highlight =
            PrimitiveStyle::from_box_plot(boxes.color, &boxes.style, series.style.display_scale);
        highlight.color_premul =
            PrimitiveStyle::from_color(selection_cfg.highlight_color).color_premul;
        highlight.line_width_px = selection_cfg.outline_width_px;
        highlight.dash_len = row;
        let box_buffer = data_render::create_style_uniform_buffer(&self.device, &highlight);
        let style_bg =
            data_render::create_style_bind_group(&self.device, &self.style_bgl, &box_buffer);
        // The violin's outline first, under the box's ring:
        // every segment, the vertex stage keeping the row's
        // (and the selected half's: a selected half rings
        // that half alone, not the box).
        if let Some((violin, segments)) = columns.violin.clone() {
            highlight.primitive_flags = match half {
                None | Some(ViolinSide::Both) => 0,
                Some(ViolinSide::Low) => data_render::VIOLIN_SIDE_LOW,
                Some(ViolinSide::High) => data_render::VIOLIN_SIDE_HIGH,
            };
            let buffer = data_render::create_style_uniform_buffer(&self.device, &highlight);
            selected_bars.push(ColumnBarSelectionLayer {
                kind: data_render::BarLayerKind::Violins,
                pipeline: pipelines.precise(PrecisePipeline::ViolinSelection).ok_or(
                    FiggyError::internal("prepare ensured violin selection pipeline"),
                )?,
                transform_bg: &view.transform_bg,
                style_bg: data_render::create_style_bind_group(
                    &self.device,
                    &self.style_bgl,
                    &buffer,
                ),
                style_map_bg: None,
                pool_buffer: column_buffer,
                edges: columns.x,
                values: columns.y,
                instance: 0,
                instances: segments,
                category: Some(violin),
                emit_styles: Some(data_render::BarHighlightStyles {
                    body: series.style.bar_bg.clone(),
                    ring: buffer,
                }),
                vertices: data_render::CATEGORY_BAR_VERTICES,
            });
        }
        if half.is_some_and(|half| half != ViolinSide::Both) {
            return Ok(());
        }
        selected_bars.push(ColumnBarSelectionLayer {
            kind: data_render::BarLayerKind::BoxPlot,
            pipeline: pipelines.precise(PrecisePipeline::BoxPlotSelection).ok_or(
                FiggyError::internal("prepare ensured box plot selection pipeline"),
            )?,
            transform_bg: &view.transform_bg,
            style_bg,
            style_map_bg: None,
            pool_buffer: column_buffer,
            edges: columns.x,
            values: columns.y,
            instance: row,
            instances: 1,
            category: Some(category),
            emit_styles: Some(data_render::BarHighlightStyles {
                body: series.style.bar_bg.clone(),
                ring: box_buffer,
            }),
            vertices: data_render::CATEGORY_BAR_VERTICES,
        });
        Ok(())
    }

    /// A box plot's raw point.
    pub(super) fn box_point_selection<'a>(
        &'a self,
        s: &SelectionInputs<'a, '_>,
        selection_cfg: &crate::config::DataSelectionsConfig,
        point_index: &usize,
        selected_bars: &mut Vec<ColumnBarSelectionLayer<'a>>,
    ) -> Result<()> {
        let SelectionInputs {
            view,
            series,
            pipelines,
            columns,
            rt,
            column_buffer,
            ..
        } = *s;
        let Some(points) = columns.box_points.clone() else {
            return Ok(());
        };
        let Ok(index) = u32::try_from(*point_index) else {
            return Ok(());
        };
        let boxes = rt.box_plot().ok_or(FiggyError::internal(
            "a box point selection has a box plot config",
        ))?;
        let mut highlight =
            PrimitiveStyle::from_box_plot(boxes.color, &boxes.style, series.style.display_scale);
        highlight.color_premul =
            PrimitiveStyle::from_color(selection_cfg.highlight_color).color_premul;
        highlight.line_width_px = selection_cfg.outline_width_px;
        let buffer = data_render::create_style_uniform_buffer(&self.device, &highlight);
        selected_bars.push(ColumnBarSelectionLayer {
            kind: data_render::BarLayerKind::BoxPoints,
            pipeline: pipelines
                .precise(PrecisePipeline::BoxPointSelection)
                .ok_or(FiggyError::internal(
                    "prepare ensured box point selection pipeline",
                ))?,
            transform_bg: &view.transform_bg,
            style_bg: data_render::create_style_bind_group(&self.device, &self.style_bgl, &buffer),
            style_map_bg: None,
            pool_buffer: column_buffer,
            edges: columns.x,
            values: columns.y,
            instance: index,
            instances: 1,
            category: Some(points),
            emit_styles: None,
            vertices: data_render::CATEGORY_BAR_VERTICES,
        });
        Ok(())
    }

    /// A range bar.
    pub(super) fn range_bar_selection<'a>(
        &'a self,
        s: &SelectionInputs<'a, '_>,
        selection_cfg: &crate::config::DataSelectionsConfig,
        bin_index: &usize,
        selected_bars: &mut Vec<ColumnBarSelectionLayer<'a>>,
    ) -> Result<()> {
        let SelectionInputs {
            view,
            chart_config,
            series,
            pipelines,
            columns,
            cfg,
            rt,
            column_buffer,
            ..
        } = *s;
        let Some(category) = columns.category.clone() else {
            return Ok(());
        };
        let Ok(row) = u32::try_from(*bin_index) else {
            return Ok(());
        };
        let ranges = rt.range_bars().ok_or(FiggyError::internal(
            "a range bar selection has a range bar config",
        ))?;
        let mut highlight = PrimitiveStyle::from_category_bars(
            ranges.color,
            &ranges.style,
            series.style.display_scale,
        );
        highlight.color_premul =
            PrimitiveStyle::from_color(selection_cfg.highlight_color).color_premul;
        highlight.line_width_px = selection_cfg.outline_width_px;
        highlight.dash_len = row;
        let buffer = data_render::create_style_uniform_buffer(&self.device, &highlight);
        let style_bg = data_render::create_style_bind_group(&self.device, &self.style_bgl, &buffer);
        // On a genomic value axis, the genomic entry and group 0 (#645); on
        // a polar chart, the sector's entries (#666).
        let polar = chart_config.polar().is_some();
        let (pipeline, transform_bg) = if crate::renderer::device::series_on_genomic_axis(cfg) {
            (
                pipelines
                    .genomic_lanes(
                        if polar {
                            GenomicPipeline::RangeBarPolarSelection
                        } else {
                            GenomicPipeline::RangeBarSelection
                        }
                        .on(crate::data_render::genomic_compressed(chart_config)),
                    )
                    .ok_or(FiggyError::internal(
                        "prepare ensured the genomic range bar selection pipeline",
                    ))?
                    .pairs,
                crate::renderer::prepare::genomic_group0(view, chart_config)?,
            )
        } else {
            (
                pipelines
                    .precise(if polar {
                        PrecisePipeline::RangeBarPolarSelection
                    } else {
                        PrecisePipeline::RangeBarSelection
                    })
                    .ok_or(FiggyError::internal(
                        "prepare ensured range bar selection pipeline",
                    ))?,
                &view.transform_bg,
            )
        };
        selected_bars.push(ColumnBarSelectionLayer {
            kind: data_render::BarLayerKind::RangeBars,
            pipeline,
            transform_bg,
            style_bg,
            style_map_bg: None,
            pool_buffer: column_buffer,
            edges: columns.x,
            values: columns.y,
            instance: row,
            instances: 1,
            category: Some(category),
            emit_styles: Some(data_render::BarHighlightStyles {
                body: series.style.bar_bg.clone(),
                ring: buffer,
            }),
            vertices: data_render::CATEGORY_BAR_VERTICES,
        });
        Ok(())
    }

    /// A tile matrix entry (#648): a ring around its glyph box, built from
    /// the same group 3 and glyph table as the draw; the entry is the
    /// instance.
    #[cfg(feature = "tile_matrix")]
    pub(super) fn tile_matrix_selection<'a>(
        &'a self,
        s: &SelectionInputs<'a, '_>,
        selection_cfg: &crate::config::DataSelectionsConfig,
        point_index: &usize,
        selected_bars: &mut Vec<ColumnBarSelectionLayer<'a>>,
    ) -> Result<()> {
        let SelectionInputs {
            view,
            pipelines,
            columns,
            column_buffer,
            ..
        } = *s;
        let Some(category) = columns.category.clone() else {
            return Ok(());
        };
        let Ok(row) = u32::try_from(*point_index) else {
            return Ok(());
        };
        let mut highlight = PrimitiveStyle::from_color(selection_cfg.highlight_color);
        highlight.line_width_px = selection_cfg.outline_width_px;
        let buffer = data_render::create_style_uniform_buffer(&self.device, &highlight);
        let style_bg = data_render::create_style_bind_group(&self.device, &self.style_bgl, &buffer);
        selected_bars.push(ColumnBarSelectionLayer {
            kind: data_render::BarLayerKind::TileMatrix,
            pipeline: pipelines
                .precise(PrecisePipeline::TileMatrixSelection)
                .ok_or(FiggyError::internal(
                    "prepare ensured tile matrix selection pipeline",
                ))?,
            transform_bg: &view.transform_bg,
            style_bg,
            style_map_bg: None,
            pool_buffer: column_buffer,
            edges: columns.x,
            values: columns.y,
            instance: row,
            instances: 1,
            category: Some(category),
            emit_styles: None,
            vertices: data_render::tile_matrix::TILE_MATRIX_VERTICES,
        });
        Ok(())
    }

    /// A range link (#357): the picked link's route again, in the
    /// selection's colour, widened by its outline width, from the same
    /// group 3 as the draw.
    pub(super) fn range_link_selection<'a>(
        &'a self,
        s: &SelectionInputs<'a, '_>,
        selection_cfg: &crate::config::DataSelectionsConfig,
        bin_index: &usize,
        selected_bars: &mut Vec<ColumnBarSelectionLayer<'a>>,
    ) -> Result<()> {
        let SelectionInputs {
            view,
            pipelines,
            columns,
            column_buffer,
            ..
        } = *s;
        let Some(category) = columns.category.clone() else {
            return Ok(());
        };
        let Ok(row) = u32::try_from(*bin_index) else {
            return Ok(());
        };
        let mut highlight = PrimitiveStyle::from_color(selection_cfg.highlight_color);
        highlight.line_width_px = selection_cfg.outline_width_px;
        let buffer = data_render::create_style_uniform_buffer(&self.device, &highlight);
        let style_bg = data_render::create_style_bind_group(&self.device, &self.style_bgl, &buffer);
        selected_bars.push(ColumnBarSelectionLayer {
            kind: data_render::BarLayerKind::RangeLinks,
            pipeline: pipelines
                .precise(PrecisePipeline::RangeLinkSelection)
                .ok_or(FiggyError::internal(
                    "prepare ensured range link selection pipeline",
                ))?,
            transform_bg: &view.transform_bg,
            style_bg,
            style_map_bg: None,
            pool_buffer: column_buffer,
            edges: columns.x,
            values: columns.y,
            instance: row,
            instances: 1,
            category: Some(category),
            emit_styles: None,
            vertices: data_render::RANGE_LINK_VERTICES,
        });
        Ok(())
    }

    /// A ribbon's link (#649): the picked link again from the same group 3
    /// as the draw, ringed (a band) or widened (a stroke) by the
    /// selection's outline width in its colour.
    #[cfg(feature = "ribbon")]
    pub(super) fn ribbon_selection<'a>(
        &'a self,
        s: &SelectionInputs<'a, '_>,
        selection_cfg: &crate::config::DataSelectionsConfig,
        bin_index: &usize,
        selected_bars: &mut Vec<ColumnBarSelectionLayer<'a>>,
    ) -> Result<()> {
        let SelectionInputs {
            view,
            chart_config,
            series,
            pipelines,
            columns,
            column_buffer,
            cfg,
            rt,
            ..
        } = *s;
        let Some(category) = columns.category.clone() else {
            return Ok(());
        };
        let Some(ribbon) = rt.ribbon() else {
            return Ok(());
        };
        let Ok(row) = u32::try_from(*bin_index) else {
            return Ok(());
        };
        let genomic = crate::renderer::device::ribbon_on_genomic_axis(cfg);
        let (_, vertices) = crate::renderer::series::ribbon_tessellation(
            chart_config,
            ribbon,
            series.style.display_scale,
        );
        let mut highlight = PrimitiveStyle::from_color(selection_cfg.highlight_color);
        highlight.line_width_px = selection_cfg.outline_width_px;
        let buffer = data_render::create_style_uniform_buffer(&self.device, &highlight);
        let style_bg = data_render::create_style_bind_group(&self.device, &self.style_bgl, &buffer);
        let kind = crate::renderer::device::RibbonPipeline::for_series(
            true,
            cfg,
            crate::data_render::genomic_compressed(chart_config),
        );
        selected_bars.push(ColumnBarSelectionLayer {
            kind: data_render::BarLayerKind::Ribbons,
            pipeline: pipelines.ribbon[kind as usize]
                .as_ref()
                .ok_or(FiggyError::internal(
                    "prepare ensured ribbon selection pipeline",
                ))?,
            transform_bg: if genomic {
                crate::renderer::prepare::genomic_group0(view, chart_config)?
            } else {
                &view.transform_bg
            },
            style_bg,
            style_map_bg: None,
            pool_buffer: column_buffer,
            edges: columns.x,
            values: columns.y,
            instance: row,
            instances: 1,
            category: Some(category),
            emit_styles: None,
            vertices,
        });
        Ok(())
    }

    /// A category bar.
    pub(super) fn category_bar_selection<'a>(
        &'a self,
        s: &SelectionInputs<'a, '_>,
        selection_cfg: &crate::config::DataSelectionsConfig,
        bin_index: &usize,
        selected_bars: &mut Vec<ColumnBarSelectionLayer<'a>>,
    ) -> Result<()> {
        let SelectionInputs {
            view,
            series,
            pipelines,
            columns,
            rt,
            column_buffer,
            ..
        } = *s;
        let Some(category) = columns.category.clone() else {
            return Ok(());
        };
        let Ok(row) = u32::try_from(*bin_index) else {
            return Ok(());
        };
        let bars = rt.category_bars().ok_or(FiggyError::internal(
            "a category bar selection has a category bar config",
        ))?;
        let mut highlight =
            PrimitiveStyle::from_category_bars(bars.color, &bars.style, series.style.display_scale);
        highlight.color_premul =
            PrimitiveStyle::from_color(selection_cfg.highlight_color).color_premul;
        highlight.line_width_px = selection_cfg.outline_width_px;
        highlight.dash_len = row;
        let buffer = data_render::create_style_uniform_buffer(&self.device, &highlight);
        let style_bg = data_render::create_style_bind_group(&self.device, &self.style_bgl, &buffer);
        selected_bars.push(ColumnBarSelectionLayer {
            kind: data_render::BarLayerKind::CategoryBars,
            pipeline: pipelines
                .precise(PrecisePipeline::CategoryBarSelection)
                .ok_or(FiggyError::internal(
                    "prepare ensured category bar selection pipeline",
                ))?,
            transform_bg: &view.transform_bg,
            style_bg,
            style_map_bg: None,
            pool_buffer: column_buffer,
            edges: columns.x,
            values: columns.y,
            instance: row,
            instances: 1,
            category: Some(category),
            emit_styles: Some(data_render::BarHighlightStyles {
                body: series.style.bar_bg.clone(),
                ring: buffer,
            }),
            vertices: data_render::CATEGORY_BAR_VERTICES,
        });
        Ok(())
    }
}

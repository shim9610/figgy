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
            emit_rows: None,
            vertices: data_render::BAR_SELECTION_VERTICES,
        });
        Ok(())
    }

    /// The outlines of the bins a histogram highlights (#651): one draw
    /// through its highlight entry, which reads each bin's edges and value
    /// from the pool. `rows` is the row set's lane base, `count` its length.
    pub(super) fn histogram_highlight_layer<'a>(
        &'a self,
        s: &SelectionInputs<'a, '_>,
        selection_cfg: &crate::config::DataSelectionsConfig,
        rows: u32,
        count: u32,
        selected_bars: &mut Vec<ColumnBarSelectionLayer<'a>>,
    ) -> Result<()> {
        let SelectionInputs {
            view,
            chart_config,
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
        let bar_cfg =
            extract_bar(rt).ok_or(FiggyError::internal("histogram selection has a bar config"))?;
        // The picked bin's outline style (`histogram_bin_selection`); a
        // dimmed histogram's (#1040) is the body's, its bins drawn as the
        // body draws them.
        let lit = !selection_cfg.rows_look.is_ring();
        let mut outline_style = PrimitiveStyle::from_bar(bar_cfg, series.style.display_scale);
        if lit {
            outline_style.series_salt = crate::sketch::fnv1a(&s.cfg.series_id);
            outline_style.primitive_flags |= data_render::SELECTION_LIT;
        } else {
            outline_style.color_premul =
                PrimitiveStyle::from_color(selection_cfg.highlight_color).color_premul;
            outline_style.line_width_px = selection_cfg.outline_width_px;
        }
        let outline_buffer = data_render::create_style_uniform_buffer(&self.device, &outline_style);
        let kind = device::bar_highlight_kind(chart_config, series).ok_or(FiggyError::internal(
            "a histogram highlight has a bar primitive",
        ))?;
        let pipeline = pipelines.highlight[kind as usize]
            .as_ref()
            .ok_or(FiggyError::internal(
                "prepare ensured the histogram highlight pipeline",
            ))?;
        let base = |h: &ColumnHandle| -> Result<u32> {
            if h.first() != 0 {
                return Err(FiggyError::internal(
                    "a resident column starts at its first value",
                ));
            }
            u32::try_from(h.column_offset() / 4).map_err(|_| FiggyError::GpuResourceLimit {
                resource: "figgy highlighted rows pool word",
                requested: h.column_offset() / 4,
                limit: u64::from(u32::MAX),
            })
        };
        let edge_base = base(&edges)?;
        let mut params = data_render::HighlightRowsGpu {
            bases: [edge_base; 12],
            counts: [count, 0, 0, 0],
        };
        params.bases[data_render::HIGHLIGHT_BASE_ROWS] = rows;
        params.bases[data_render::HIGHLIGHT_BASE_X] = edge_base;
        params.bases[data_render::HIGHLIGHT_BASE_Y] = base(&values)?;
        // A bin at or past the bins the draw has draws nothing.
        params.counts[1] = data_render::bar_instance_count(edges.len_values, values.len_values);
        let params_buf = data_render::create_highlight_params_buffer(&self.device, &params);
        // The vector export writes the outlines through the picked bin's
        // emit, which binds the outline's style as a plain style group.
        let emit_rows = data_render::HighlightEmit {
            style_bg: data_render::create_style_bind_group(
                &self.device,
                &self.style_bgl,
                &outline_buffer,
            ),
            rows,
            drawn: params.counts[1],
        };
        selected_bars.push(ColumnBarSelectionLayer {
            kind: data_render::BarLayerKind::Histogram,
            pipeline,
            transform_bg: &view.transform_bg,
            style_bg: data_render::create_highlight_bind_group(
                &self.device,
                &outline_buffer,
                column_buffer,
                &params_buf,
            ),
            style_map_bg: series.style.bar_map.as_ref().map(|map| &map.bind_group),
            pool_buffer: column_buffer,
            edges,
            values,
            instance: 0,
            instances: count,
            category: None,
            emit_styles: None,
            emit_rows: Some(emit_rows),
            vertices: if lit {
                data_render::BAR_VERTICES_PER_INSTANCE
            } else {
                data_render::BAR_SELECTION_VERTICES
            },
        });
        Ok(())
    }

    /// A box plot's box or violin body.
    pub(super) fn box_selection<'a>(
        &'a self,
        s: &SelectionInputs<'a, '_>,
        selection_cfg: &crate::config::DataSelectionsConfig,
        rows: BarRows,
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
        let boxes = rt.box_plot().ok_or(FiggyError::internal(
            "a box plot selection has a box plot config",
        ))?;
        let mut highlight =
            PrimitiveStyle::from_box_plot(boxes.color, &boxes.style, series.style.display_scale);
        highlight.color_premul =
            PrimitiveStyle::from_color(selection_cfg.highlight_color).color_premul;
        highlight.line_width_px = selection_cfg.outline_width_px;
        rows.key(&mut highlight);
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
                emit_rows: None,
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
            instance: rows.first(),
            instances: rows.count(),
            category: Some(category),
            emit_styles: Some(data_render::BarHighlightStyles {
                body: series.style.bar_bg.clone(),
                ring: box_buffer,
            }),
            emit_rows: None,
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
            emit_rows: None,
            vertices: data_render::CATEGORY_BAR_VERTICES,
        });
        Ok(())
    }

    /// A range bar.
    pub(super) fn range_bar_selection<'a>(
        &'a self,
        s: &SelectionInputs<'a, '_>,
        selection_cfg: &crate::config::DataSelectionsConfig,
        rows: BarRows,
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
        rows.key(&mut highlight);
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
            instance: rows.first(),
            instances: rows.count(),
            category: Some(category),
            emit_styles: Some(data_render::BarHighlightStyles {
                body: series.style.bar_bg.clone(),
                ring: buffer,
            }),
            emit_rows: None,
            vertices: data_render::CATEGORY_BAR_VERTICES,
        });
        Ok(())
    }

    /// A tile matrix entry (#648): a ring around its glyph box, built from
    /// the same group 3 and glyph table as the draw; the entry is the
    /// instance, or a highlight's row of its row set (#651).
    #[cfg(feature = "tile_matrix")]
    pub(super) fn tile_matrix_selection<'a>(
        &'a self,
        s: &SelectionInputs<'a, '_>,
        selection_cfg: &crate::config::DataSelectionsConfig,
        rows: BarRows,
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
        let mut highlight = PrimitiveStyle::from_color(selection_cfg.highlight_color);
        highlight.line_width_px = selection_cfg.outline_width_px;
        rows.mark(&mut highlight);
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
            instance: rows.first(),
            instances: rows.count(),
            category: Some(category),
            emit_styles: None,
            emit_rows: None,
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
        rows: BarRows,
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
        let mut highlight = PrimitiveStyle::from_color(selection_cfg.highlight_color);
        highlight.line_width_px = selection_cfg.outline_width_px;
        rows.mark(&mut highlight);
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
            instance: rows.first(),
            instances: rows.count(),
            category: Some(category),
            emit_styles: None,
            emit_rows: None,
            vertices: data_render::RANGE_LINK_VERTICES,
        });
        Ok(())
    }

    /// A ribbon's link (#649): the picked link, or each link a row set
    /// highlights (#651), again from the same group 3 as the draw, ringed
    /// (a band) or widened (a stroke) by the selection's outline width in
    /// its colour.
    #[cfg(feature = "ribbon")]
    pub(super) fn ribbon_selection<'a>(
        &'a self,
        s: &SelectionInputs<'a, '_>,
        selection_cfg: &crate::config::DataSelectionsConfig,
        rows: BarRows,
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
        let genomic = crate::renderer::device::ribbon_on_genomic_axis(cfg);
        let (_, vertices) = crate::renderer::series::ribbon_tessellation(
            chart_config,
            ribbon,
            series.style.display_scale,
        );
        let mut highlight = PrimitiveStyle::from_color(selection_cfg.highlight_color);
        highlight.line_width_px = selection_cfg.outline_width_px;
        rows.mark(&mut highlight);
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
            instance: rows.first(),
            instances: rows.count(),
            category: Some(category),
            emit_styles: None,
            emit_rows: None,
            vertices,
        });
        Ok(())
    }

    /// A category bar.
    pub(super) fn category_bar_selection<'a>(
        &'a self,
        s: &SelectionInputs<'a, '_>,
        selection_cfg: &crate::config::DataSelectionsConfig,
        rows: BarRows,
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
        let bars = rt.category_bars().ok_or(FiggyError::internal(
            "a category bar selection has a category bar config",
        ))?;
        let mut highlight =
            PrimitiveStyle::from_category_bars(bars.color, &bars.style, series.style.display_scale);
        highlight.color_premul =
            PrimitiveStyle::from_color(selection_cfg.highlight_color).color_premul;
        highlight.line_width_px = selection_cfg.outline_width_px;
        rows.key(&mut highlight);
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
            instance: rows.first(),
            instances: rows.count(),
            category: Some(category),
            emit_styles: Some(data_render::BarHighlightStyles {
                body: series.style.bar_bg.clone(),
                ring: buffer,
            }),
            emit_rows: None,
            vertices: data_render::CATEGORY_BAR_VERTICES,
        });
        Ok(())
    }
}

/// The rows a category family selection outlines (#651).
#[derive(Clone, Copy)]
pub(super) enum BarRows {
    /// One picked row.
    Picked(u32),
    /// The rows of a row set: its `u32` lane base and its length.
    Highlight { base: u32, count: u32 },
}

impl BarRows {
    /// A picked bin's row, or `None` past `u32`.
    pub(super) fn picked(bin_index: usize) -> Option<Self> {
        u32::try_from(bin_index).ok().map(Self::Picked)
    }

    fn first(self) -> u32 {
        match self {
            Self::Picked(row) => row,
            Self::Highlight { .. } => 0,
        }
    }

    fn count(self) -> u32 {
        match self {
            Self::Picked(_) => 1,
            Self::Highlight { count, .. } => count,
        }
    }

    /// Key a selection style by its row (`dash_len`), or mark it a
    /// highlight's (`common/selection_rows.wgsl`).
    fn key(self, style: &mut PrimitiveStyle) {
        match self {
            Self::Picked(row) => style.dash_len = row,
            Self::Highlight { .. } => self.mark(style),
        }
    }

    /// Mark a highlight's style: the row set's lane base and length in the
    /// lanes `common/selection_rows.wgsl` reads. A picked row's style is
    /// left as it is.
    fn mark(self, style: &mut PrimitiveStyle) {
        if let Self::Highlight { base, count } = self {
            style.shape_id = data_render::SELECTION_ROWS_SHAPE;
            style.cap_half_px = f32::from_bits(base);
            style.dash_len = count;
        }
    }
}

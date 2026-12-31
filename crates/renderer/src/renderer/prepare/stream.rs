//! Streamed series preparation: validation and the stream layer builders.

use super::*;

impl PrepareContext<'_> {
    /// A single exact pass; composite series and global-context primitives must
    /// be scheduled separately rather than repeated once per source chunk.
    pub(in crate::renderer) fn validate_stream_series(
        config: &Config,
        series: &SeriesConfig,
    ) -> Result<()> {
        let unsupported = || FiggyError::InvalidSeriesConfig {
            series_id: series.series_id.clone(),
            kind: crate::RuleKind::StreamedContoursOrStars,
        };
        // Streaming is not extended to images (#139, #662): the channel
        // grids are read from the resident pool through one table. Named
        // before the generic field gate so the reason is the image's.
        if series.render_type.image_grid_count() > 0 {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: streaming_runtime::STREAMED_IMAGE_REASON.into(),
            });
        }
        // Nor to markers drawn whole past the plot edge (#895, rule 8).
        if !config.clips_markers() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::StreamedWholeMarkers,
            });
        }
        // Nor to highlighted rows (rule 8, #651): a row set names rows
        // anywhere in the series, which only the resident pool holds.
        if series.highlight_rows.is_some() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::StreamedHighlightRows,
            });
        }
        // Nor to a draw order (rule 8, #1040): it names rows anywhere in
        // the series, which only the resident pool holds.
        if series.draw_order.is_some() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::StreamedDrawOrder,
            });
        }
        // Nor to series drawn beside their data (rule 8, #903).
        if series.has_pixel_offset() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::PixelOffsetStreamed,
            });
        }
        let primitives = effective_series_primitives(&config.draw_style, &series.render_type);
        if primitives.contour
            || (primitives.field && !streaming_runtime::is_stream_heatmap(&series.render_type))
            || (primitives.line && matches!(config.draw_style, DrawStyle::Milkyway(_)))
        {
            return Err(unsupported());
        }
        // Streaming is not extended to radar series: a polygon closes on its
        // first vertex, which no streamed chunk after the first holds.
        if series.render_type.radar().is_some() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::StreamedRadar,
            });
        }
        // Streaming is not extended to parallel coordinates (rule 8, #141):
        // every row reads one value per axis from the resident pool.
        if series.render_type.parallel().is_some() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: streaming_runtime::STREAMED_PARALLEL_REASON.into(),
            });
        }
        // Nor to trees (rule 8, #646): a node reads its parent's record
        // and distance anywhere in the resident pool.
        if series.render_type.tree().is_some() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::StreamedTree,
            });
        }
        // Nor to stems (rule 8, #206), although the error-bar path they
        // reuse streams.
        if matches!(
            &series.render_type,
            DataRenderType::Xy(crate::data_config::XySeries { stem: Some(_), .. })
        ) {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: streaming_runtime::STREAMED_STEM_REASON.into(),
            });
        }
        // Nor to molecules (rule 8, #560): a bond reads its two atoms
        // anywhere in the resident columns. Named before the 3D chart's
        // own refusal so the reason is the molecule's.
        if series.render_type.molecule().is_some() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: streaming_runtime::STREAMED_MOLECULE_REASON.into(),
            });
        }
        // Nor to cartoons (rule 8, #562): a residue reads its neighbours.
        if series.render_type.cartoon().is_some() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: streaming_runtime::STREAMED_CARTOON_REASON.into(),
            });
        }
        // Nor to triangle meshes (rule 8, #210): a triangle reads three
        // vertices anywhere in the resident columns.
        if series.render_type.tri_mesh().is_some() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: streaming_runtime::STREAMED_TRI_MESH_REASON.into(),
            });
        }
        // Nor to polygon series (rule 8, #650): a polygon reads its
        // vertices anywhere in its resident ragged column.
        if series.render_type.polygons().is_some() || series.render_type.fish().is_some() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: streaming_runtime::STREAMED_POLYGON_REASON.into(),
            });
        }
        // Nor to energy-level series (rule 8, #203): they are DataLess.
        if series.render_type.energy_levels().is_some() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: streaming_runtime::STREAMED_ENERGY_LEVELS_REASON.into(),
            });
        }
        // Nor to monotonic series (M5, #271): their own calls feed them.
        if series.monotonic().is_some() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: streaming_runtime::STREAMED_MONOTONIC_REASON.into(),
            });
        }
        // Nor to Feynman series (rule 8, #234): they are DataLess.
        if series.render_type.feynman().is_some() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: streaming_runtime::STREAMED_FEYNMAN_REASON.into(),
            });
        }
        // Streaming is not extended to streamlines (rule 8).
        if series.render_type.streamlines().is_some() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: streaming_runtime::STREAMED_STREAMLINES_REASON.into(),
            });
        }
        // Streaming is not extended to broken axes (rule 8, #200).
        if [&config.bottom_x, &config.left_y]
            .into_iter()
            .chain(
                config
                    .overlays
                    .iter()
                    .flat_map(|overlay| [&overlay.y_axis, &overlay.x_axis]),
            )
            .any(|axis| axis.breaks.as_ref().is_some_and(|b| !b.ranges.is_empty()))
        {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: streaming_runtime::STREAMED_BREAK_REASON.into(),
            });
        }
        // Nor to probability axes (rule 8, #209).
        if [&config.bottom_x, &config.left_y]
            .into_iter()
            .chain(
                config
                    .overlays
                    .iter()
                    .flat_map(|overlay| [&overlay.y_axis, &overlay.x_axis]),
            )
            .any(|axis| matches!(axis.scale, crate::config::AxisScale::Probability(_)))
        {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: streaming_runtime::STREAMED_PROBABILITY_REASON.into(),
            });
        }
        // Nor to Web Mercator axes (rule 8, #699).
        if [&config.bottom_x, &config.left_y]
            .into_iter()
            .chain(
                config
                    .overlays
                    .iter()
                    .flat_map(|overlay| [&overlay.y_axis, &overlay.x_axis]),
            )
            .any(|axis| matches!(axis.scale, crate::config::AxisScale::WebMercator))
        {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: streaming_runtime::STREAMED_WEB_MERCATOR_REASON.into(),
            });
        }
        // Nor to genomic axes (rule 8, #645): a point reads its segment
        // column and the start table beside the resident pool.
        if config.bottom_x.genomic.is_some()
            || config.left_y.genomic.is_some()
            || series.x_segment_column.is_some()
            || series.y_segment_column.is_some()
        {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::StreamedGenomic,
            });
        }
        // Streaming is not extended to polar charts.
        if config.polar().is_some() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::StreamedPolar,
            });
        }
        // Streaming is not extended to categorical axes.
        if [
            &config.top_x,
            &config.bottom_x,
            &config.left_y,
            &config.right_y,
        ]
        .into_iter()
        .chain(
            config
                .overlays
                .iter()
                .flat_map(|overlay| [&overlay.y_axis, &overlay.x_axis]),
        )
        .any(|axis| axis.categories.is_some())
        {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::StreamedCategoricalAxis,
            });
        }
        // Streaming is not extended to chosen ticks (#772, rule 8).
        if [
            &config.top_x,
            &config.bottom_x,
            &config.left_y,
            &config.right_y,
        ]
        .into_iter()
        .chain(
            config
                .overlays
                .iter()
                .flat_map(|overlay| [&overlay.y_axis, &overlay.x_axis]),
        )
        .any(|axis| !axis.extra_ticks.is_empty())
        {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::StreamedExtraTicks,
            });
        }
        // Streaming is not extended to ticks, labels and titles on a moved
        // axis line (#797, rule 8).
        if [
            &config.top_x,
            &config.bottom_x,
            &config.left_y,
            &config.right_y,
        ]
        .into_iter()
        .chain(
            config
                .overlays
                .iter()
                .flat_map(|overlay| [&overlay.y_axis, &overlay.x_axis]),
        )
        .any(|axis| {
            axis.tick_place != crate::config::AxisPlace::Edge
                || axis.label_place != crate::config::AxisPlace::Edge
                || axis.title_place != crate::config::AxisTitlePlace::Edge
                || axis.crossing_label != crate::config::CrossingLabel::Omit
        }) {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::StreamedAxisPlace,
            });
        }
        // Streaming is not extended to log bases of 2 and e or to plain
        // number separators, signs, affixes and elapsed time on axis labels
        // (#820, rule 8).
        let plain_extended = |format: &crate::format::LabelFormat| {
            matches!(format, crate::format::LabelFormat::Plain(plain)
                if plain.thousands.is_some()
                    || plain.decimal.is_some()
                    || plain.prefix.is_some()
                    || plain.suffix.is_some()
                    || plain.duration.is_some())
        };
        if [
            &config.top_x,
            &config.bottom_x,
            &config.left_y,
            &config.right_y,
        ]
        .into_iter()
        .chain(
            config
                .overlays
                .iter()
                .flat_map(|overlay| [&overlay.y_axis, &overlay.x_axis]),
        )
        .chain(config.colorbar.as_ref().map(|colorbar| &colorbar.axis))
        .any(|axis| {
            axis.log_base != crate::config::LogBase::Ten || plain_extended(&axis.label_style.format)
        }) {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::StreamedTickNumbers,
            });
        }
        // Streaming is not extended to the size legend (#798, rule 8).
        if config.size_legend.is_some() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::StreamedSizeLegend,
            });
        }
        // A fill between two series needs index-aligned chunks of two streams,
        // which nonresident streaming cannot guarantee, and a stepped line's
        // arc prefix is not part of the streamed canonical scan. Both are
        // resident-only by design, rejected here rather than drawn wrong.
        if primitives.line
            && let Some(line) = extract_line(&series.render_type)
            && (line.fill.is_some() || !line.interpolation.is_linear())
        {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::StreamedLineFillOrStep,
            });
        }
        // Nor to edge series (#669, rule 8): their edges read the node
        // series' resident columns.
        if series.render_type.edges().is_some() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::StreamedEdges,
            });
        }
        // Streaming is not extended to vector series: their shader reads the
        // resident pool as storage.
        if has_vector(&series.render_type) {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::StreamedVector,
            });
        }
        // Streaming is not extended to category bars: a stack reads the
        // other series' resident columns by their pool lanes.
        if series.render_type.category_bars().is_some() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::StreamedCategoryBars,
            });
        }
        // Nor to box plots: a box reads a resident record and ragged column
        // by their pool lanes, and so do its violin and raw points.
        if series.render_type.box_plot().is_some() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::StreamedBoxPlot,
            });
        }
        // Histograms are refused (#284): their columns are the host's bins,
        // one row per bin, which never need streaming.
        if matches!(series.render_type, DataRenderType::Histogram(_)) {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: streaming_runtime::STREAMED_HISTOGRAM_REASON.into(),
            });
        }
        // Nor to range bars: a bar reads its start, whiskers, colour and
        // progress columns by their pool lanes.
        if series.render_type.range_bars().is_some() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: streaming_runtime::STREAMED_RANGE_BARS_REASON.into(),
            });
        }
        // Nor to tile matrices (#648, rule 8): an entry reads its index,
        // glyph and value columns by their pool lanes.
        if series.render_type.tile_matrix().is_some() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::StreamedTileMatrix,
            });
        }
        // Nor to a fill pattern under a line (#901, rule 8).
        if crate::renderer::series::extract_line(&series.render_type)
            .is_some_and(|line| line.fill_pattern.is_some())
        {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::StreamedFillPattern,
            });
        }
        // Nor to a heat map's cell style (#827, rule 8).
        if crate::renderer::series::extract_field_fill(&series.render_type)
            .is_some_and(|fill| fill.has_cell_style())
        {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::StreamedHeatmapCellStyle,
            });
        }
        // Nor to range links (#357, rule 8): a link reads its bars' rows.
        if series.render_type.range_links().is_some() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::StreamedRangeLinks,
            });
        }
        // Nor to ribbons (#649, rule 8): a link reads every column it names
        // by its pool lane.
        if series.render_type.ribbon().is_some() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::StreamedRibbon,
            });
        }
        // Nor to 3D charts: a surface and its floor read their grid from the
        // resident pool through the camera of the panel composite.
        if config.view_3d().is_some() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::Streamed3d,
            });
        }
        // Nor to hexagonal grids (#134): the lattice is read, and checked
        // on the GPU (#692), from resident coordinate columns.
        if extract_matrix(&series.render_type)
            .is_some_and(|m| m.grid_layout == crate::data_config::GridLayout::Hexagonal)
        {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: streaming_runtime::STREAMED_HEXAGONAL_REASON.into(),
            });
        }
        // Nor to diagonal fields (#663): streaming is not extended to them.
        if crate::data_render::field_is_diagonal(&series.render_type) {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::StreamedDiagonal,
            });
        }
        // Nor to ternary series: a sample reads its third component from the
        // resident pool.
        if series.render_type.ternary_c_column().is_some() {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: streaming_runtime::STREAMED_TERNARY_REASON.into(),
            });
        }
        // The value maps read index-aligned columns on every draw; streaming
        // is not extended to them.
        if let Some(scatter) = extract_scatter(&series.render_type)
            && (scatter.point_color_map.is_some() || scatter.point_size_map.is_some())
        {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::StreamedPointMaps,
            });
        }
        // Nor to marker outlines, grounds and the tick (#821, rule 8).
        if extract_scatter(&series.render_type).is_some_and(|s| uses_marker_paint(&s)) {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::StreamedMarkerPaint,
            });
        }
        Ok(())
    }

    #[cfg(test)]
    pub(in crate::renderer) fn build_stream_series(
        &self,
        view: &ChartView,
        config: &Config,
        series: &Series<'_>,
        chunk: &crate::streaming_upload::RecordedChunk,
        columns: &[crate::streaming::ColumnRange],
        phase: streaming_runtime::StreamDrawPhase,
    ) -> Result<PreparedSeries> {
        self.build_stream_series_with_pipelines(
            view,
            config,
            series,
            chunk,
            columns,
            phase,
            self.pipelines,
        )
    }

    pub(in crate::renderer) fn build_stream_arc_series(
        &self,
        view: &ChartView,
        config: &Config,
        series: &Series<'_>,
        pool: &wgpu::Buffer,
        x: ColumnHandle,
        y: ColumnHandle,
        arc: ArcPrefix,
        charge: crate::gpu_memory::SharedCharge,
        pipelines: &TargetPipelines,
    ) -> Result<PreparedSeries> {
        Self::validate_stream_series(config, series.config)?;
        let specs = [Series {
            config: series.config,
            style: series.style,
        }];
        let mut layers = self.build_series_layers_with_columns(
            view,
            config,
            &specs,
            // Streamed sources have no bars (rule 8).
            BarSlotScope::Panel,
            pipelines,
            PreparedSeriesProducts {
                arcs: &[],
                contours: &[],
            },
            pipelines.style_set(&config.draw_style),
            pool,
            |id| {
                if id == series.config.x_column {
                    Ok(x)
                } else if id == series.config.y_column {
                    Ok(y)
                } else {
                    Err(FiggyError::UnknownColumn { id: id.into() })
                }
            },
            Some(streaming_runtime::StreamDrawPhase::Line),
            // A streamed series is never drawn beside its data (rule 8).
            &[],
        )?;
        let mut packet = PreparedSeries::from_layers(
            layers.remove(0),
            Some(charge),
            Some(Arc::clone(&series.style._charge)),
        );
        if let Some(line) = &mut packet.line {
            line.arc = Some(arc);
        }
        Ok(packet)
    }

    pub(in crate::renderer) fn build_stream_series_with_pipelines(
        &self,
        view: &ChartView,
        config: &Config,
        series: &Series<'_>,
        chunk: &crate::streaming_upload::RecordedChunk,
        columns: &[crate::streaming::ColumnRange],
        phase: streaming_runtime::StreamDrawPhase,
        pipelines: &TargetPipelines,
    ) -> Result<PreparedSeries> {
        Self::validate_stream_series(config, series.config)?;
        if phase == streaming_runtime::StreamDrawPhase::Field {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.config.series_id.clone(),
                kind: crate::RuleKind::StreamedFieldExecutor,
            });
        }
        if phase == streaming_runtime::StreamDrawPhase::Line
            && extract_line(&series.config.render_type).is_some_and(|line| {
                !matches!(line.line_style, LineStylePreset::Solid)
                    || style_variant(&config.draw_style)
                        .is_some_and(|variant| variant.needs_arc_prefix)
            })
        {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.config.series_id.clone(),
                kind: crate::RuleKind::StreamedLineArcPrefix,
            });
        }
        let expected = streaming_runtime::stream_phase_columns(series.config, phase);
        let first = columns
            .first()
            .ok_or_else(|| FiggyError::InvalidSeriesConfig {
                series_id: series.config.series_id.clone(),
                kind: crate::RuleKind::StreamedPrimitiveColumns,
            })?;
        let primitives = first.len.saturating_sub(phase.halo());
        if columns.len() != expected.count
            || columns.iter().enumerate().any(|(index, column)| {
                column.column != index as u64
                    || column.offset != first.offset
                    || column.len != primitives.saturating_add(phase.halo())
            })
        {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.config.series_id.clone(),
                kind: crate::RuleKind::StreamedPrimitiveRows,
            });
        }
        let specs = [Series {
            config: series.config,
            style: series.style,
        }];
        let mut layers = self.build_series_layers_with_columns(
            view,
            config,
            &specs,
            // Streamed sources have no bars (rule 8).
            BarSlotScope::Panel,
            pipelines,
            PreparedSeriesProducts {
                arcs: &[],
                contours: &[],
            },
            pipelines.style_set(&config.draw_style),
            &chunk.work,
            |id| {
                let index = expected.ids[..expected.count]
                    .iter()
                    .position(|column| *column == id)
                    .ok_or_else(|| FiggyError::UnknownColumn { id: id.into() })?;
                let range = columns[index];
                chunk
                    .column_handle(range)
                    .map_err(|error| FiggyError::InvalidSeriesConfig {
                        series_id: series.config.series_id.clone(),
                        kind: crate::RuleKind::StreamedColumnSpan {
                            detail: format!("{error:?}"),
                        },
                    })
            },
            Some(phase),
            // A streamed series is never drawn beside its data (rule 8).
            &[],
        )?;
        let mut prepared = PreparedSeries::from_layers(
            layers.remove(0),
            None,
            Some(Arc::clone(&series.style._charge)),
        );
        prepared._column_charge = Some(chunk.work.shared_charge());
        Ok(prepared)
    }
}

/// Whether a scatter style uses a marker paint that streaming does not draw
/// (#821, rule 8): an outline colour or width, a ground or the tick, on the
/// series or any style table row or override.
fn uses_marker_paint(style: &crate::data_config::DataScatterStyleConfig) -> bool {
    use crate::data_config::DataScatterPointStyleConfig as Row;
    let tick = |shape: Option<&crate::ScatterShape>| shape == Some(&crate::ScatterShape::Tick);
    let row = |r: &Row| {
        r.outline_color.is_some()
            || r.outline_width.is_some()
            || r.ground.is_some()
            || tick(r.point_shape.as_ref())
    };
    style.outline_color.is_some()
        || style.outline_width.is_some()
        || style.ground.is_some()
        || tick(Some(&style.point_shape))
        || style.point_style_table.iter().flatten().any(row)
        || style
            .point_style_overrides
            .iter()
            .flatten()
            .any(|o| row(&o.style))
}

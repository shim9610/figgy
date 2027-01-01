//! Point selection rings.

use super::*;

impl PrepareContext<'_> {
    /// The ring of one selected point: a marker's, a line anchor's or a
    /// point vector's anchor, mapped, ternary or 3D like its draw.
    pub(super) fn point_ring_layer<'a>(
        &'a self,
        s: &SelectionInputs<'a, '_>,
        visual: PointSelectionVisual,
        vector_points: Option<&crate::data_config::VectorStyle>,
        picked: &mut Vec<ColumnPickRingLayer<'a>>,
        lookup: impl FnMut(&str) -> Result<ColumnHandle>,
    ) -> Result<()> {
        let Some(instance) = s
            .columns
            .rows
            .instance(visual.point_index, s.x_h.len_values.min(s.y_h.len_values))
        else {
            return Ok(());
        };
        self.ring_layer(
            s,
            &visual,
            RingRows::Point(instance),
            vector_points,
            picked,
            lookup,
        )
    }

    /// The rings of the rows `cfg.highlight_rows` names (#651): one layer
    /// that draws a ring per row of the row set, through the highlight
    /// entry the series' picked ring has, in the chart's selection look.
    pub(super) fn point_highlight_layer<'a>(
        &'a self,
        s: &SelectionInputs<'a, '_>,
        vector_points: Option<&crate::data_config::VectorStyle>,
        picked: &mut Vec<ColumnPickRingLayer<'a>>,
        mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
    ) -> Result<()> {
        let Some((rows, count, visual)) = self.highlighted_rows(s, &mut lookup)? else {
            return Ok(());
        };
        if s.cfg.monotonic().is_some() {
            return self.monotonic_highlight_layer(s, &visual, rows, count, picked);
        }
        self.ring_layer(
            s,
            &visual,
            RingRows::Highlight { rows, count },
            vector_points,
            picked,
            lookup,
        )
    }

    /// A monotonic line's highlighted samples (#651, #271): one draw, each
    /// sample over the envelope span of the pixel column that holds it
    /// (`monotonic_highlight_entry.wgsl`), in the stroke's width plus the
    /// selection outline on each side. The rows are logical sample indices;
    /// the column comes from the envelope's scalars, no source is read.
    fn monotonic_highlight_layer<'a>(
        &'a self,
        s: &SelectionInputs<'a, '_>,
        visual: &PointSelectionVisual,
        rows: ColumnHandle,
        count: u32,
        picked: &mut Vec<ColumnPickRingLayer<'a>>,
    ) -> Result<()> {
        let Some(scalars) = self.monotonic.highlight_scalars(s.cfg) else {
            return Ok(());
        };
        let pipeline = s.pipelines.highlight[HighlightPipeline::Monotonic as usize]
            .as_ref()
            .ok_or(FiggyError::internal(
                "prepare ensured the monotonic highlight pipeline",
            ))?;
        let lane = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
        let bases = scalars.bases(&s.x_h, &s.y_h, Some(&rows))?;
        let params = data_render::HighlightRowsGpu {
            bases,
            counts: [count, lane(scalars.len), 0, 0],
        };
        let stroke_px =
            extract_line(s.rt).map_or(0.0, |line| line.line_width) * s.series.style.display_scale;
        let style =
            PrimitiveStyle::from_color_with_width(visual.color, stroke_px + 2.0 * visual.width_px);
        let style_buf = data_render::create_style_uniform_buffer(&self.device, &style);
        let params_buf = data_render::create_highlight_params_buffer(&self.device, &params);
        picked.push(ColumnPickRingLayer {
            pipeline,
            third: None,
            view3d: None,
            transform_bg: &s.view.transform_bg,
            segments: None,
            style_bg: data_render::create_highlight_bind_group(
                &self.device,
                &style_buf,
                s.column_buffer,
                &params_buf,
            ),
            style_map_bg: None,
            value_map_bg: None,
            value_map: None,
            quad_vb: &self.quad_vb,
            pool_buffer: s.column_buffer,
            x: s.x_h,
            y: s.y_h,
            style_index: None,
            color_value: None,
            size_value: None,
            instance: 0,
            highlight: Some(count),
            emit_rows: None,
        });
        Ok(())
    }

    /// A ring layer of `rows`, in `visual`'s look.
    fn ring_layer<'a>(
        &'a self,
        s: &SelectionInputs<'a, '_>,
        visual: &PointSelectionVisual,
        rows: RingRows,
        vector_points: Option<&crate::data_config::VectorStyle>,
        picked: &mut Vec<ColumnPickRingLayer<'a>>,
        mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
    ) -> Result<()> {
        let SelectionInputs {
            view,
            chart_config,
            series,
            pipelines,
            columns,
            use_scatter_style_mapping,
            cfg,
            rt,
            x_h,
            y_h,
            column_buffer,
            ..
        } = *s;
        let scatter_owned = extract_scatter(rt);
        let scatter_cfg = scatter_owned.as_deref();
        let has_line_anchor = extract_line(rt).is_some();
        // A zero-size marker still draws its dot and picks, so it
        // takes the ring too; a size-mapped point the map hides
        // (negative radius) is dropped by the mapped ring entry.
        let has_scatter_anchor = scatter_cfg.is_some();
        let has_vector_anchor = vector_points
            .is_some_and(|style| crate::data_render::vector::vector_anchor_radius_px(style) > 0.0);
        if !has_line_anchor && !has_scatter_anchor && !has_vector_anchor {
            return Ok(());
        }

        let precise_pick_style_map = if use_scatter_style_mapping {
            series.style.scatter_map.as_ref()
        } else {
            None
        };
        if precise_pick_style_map.is_some()
            && columns.rows.global_start != 0
            && columns.mapped_point_bg.is_none()
        {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: cfg.series_id.clone(),
                kind: crate::RuleKind::RebasedSelectionStyleMap,
            });
        }
        let style_index = match (precise_pick_style_map, scatter_cfg) {
            (Some(map), Some(scatter)) if map.has_index => {
                let Some(column) = scatter.point_style_index_column.as_ref() else {
                    return Err(FiggyError::InvalidSeriesConfig {
                        series_id: cfg.series_id.clone(),
                        kind: crate::RuleKind::ScatterStyleMapIndex,
                    });
                };
                let h = lookup(column)?;
                let count = x_h.len_values.min(y_h.len_values);
                if h.len_values < count {
                    return Err(FiggyError::InvalidSeriesConfig {
                        series_id: cfg.series_id.clone(),
                        kind: crate::RuleKind::ScatterStyleIndexShort {
                            column: column.to_string(),
                            len: h.len_values as u64,
                            need: count as u64,
                        },
                    });
                }
                Some(h)
            }
            _ => None,
        };

        let (color_value, size_value, value_map_bg) = self.scatter_value_map_columns(
            cfg,
            precise_pick_style_map.is_some(),
            x_h.len_values.min(y_h.len_values),
            &mut lookup,
        )?;
        // The ring sits `radius_extra_px` outside the marker drawn at
        // the point: the shader measures that marker from its radius
        // and shape at the render scale (`ring_marker_extent_px`),
        // under the chart's draw style. A mapped ring resolves both
        // per point like the mapped marker. A line-only anchor has no
        // marker; a point vector's anchor is the glyph's half width.
        let mut ring_style = PrimitiveStyle::from_color_with_width(visual.color, visual.width_px);
        let uses_mapped_pick = precise_pick_style_map.is_some();
        ring_style.cap_half_px = visual.radius_extra_px;
        ring_style.series_salt = crate::sketch::fnv1a(&cfg.series_id);
        ring_style.primitive_flags =
            crate::gpu_pick::GpuPickDrawStyle::of(&chart_config.draw_style).marker_mode();
        if let Some(scatter) = scatter_cfg {
            // The draw's own base radius in both branches: the mapped
            // ring resolves overrides per point as `vs_mapped` does,
            // and an unmapped ring rings a draw that reads no
            // overrides (a stylized style, or none exist).
            ring_style.point_radius_px = series.style.scatter_radius_px;
            ring_style.shape_id = data_render::shape_id(&scatter.point_shape);
            // The marker's stroke at the render scale, and whether a filled
            // marker is outlined (#821, #822): the ring clears the outline.
            ring_style.cap_width_px = crate::renderer::style::marker_stroke_half_px(
                scatter.outline_width,
                series.style.display_scale,
            );
            if scatter.outline_color.is_some() || scatter.outline_width.is_some() {
                ring_style.primitive_flags |= data_render::RING_OUTLINED;
            }
        } else {
            ring_style.point_radius_px = vector_points.map_or(0.0, |style| {
                crate::data_render::vector::vector_anchor_radius_px(style)
                    * series.style.display_scale
            });
            ring_style.shape_id = data_render::shape_id(&ScatterShape::CircleFilled);
            ring_style.primitive_flags = 0;
        }
        let ring_buf = data_render::create_style_uniform_buffer(&self.device, &ring_style);
        // A ternary point's ring: the ternary entries with its third
        // component.
        let ternary_c = rt.ternary_c_column().map(&mut lookup).transpose()?;
        // A genomic point's ring: the genomic ring entries with its
        // segment columns and the panel's start table (#645).
        let segments = crate::renderer::prepare::genomic_segments(cfg, x_h, &mut lookup)?;
        // A 3D point's ring: the 3D ring entries with its height and
        // camera (#132).
        let (third, view3d) = match &columns.view3d {
            None if segments.is_some() => (None, None),
            Some((z, binding)) => (Some(*z), Some(binding.clone())),
            None => (ternary_c, None),
        };
        let transform_bg = crate::renderer::prepare::series_group0(
            view,
            chart_config,
            columns.shift,
            segments.is_some(),
        )?;
        let style_map_bg =
            precise_pick_style_map.map(|map| columns.mapped_point_bg.unwrap_or(&map.bind_group));
        let value_map = self.scatter_value_map_buffers(cfg, precise_pick_style_map.is_some());
        let instance = match rows {
            RingRows::Point(instance) => instance,
            RingRows::Highlight { rows, count } => {
                // One draw rings every row of the set, through the
                // highlight entry this ring's kind has (#651): every column
                // is read from the pool by its lane base.
                let ring_kind = HighlightPipeline::of(
                    uses_mapped_pick,
                    view3d.is_none() && segments.is_none() && third.is_some(),
                    view3d.is_some(),
                    view3d.is_none() && segments.is_some(),
                );
                // A dimmed series (#1040) draws its highlighted markers
                // again in their own style, at full opacity, instead of
                // ringing them: the marker entries with the series' marker
                // style. A line or a point vector without markers keeps the
                // ring.
                let lit_marker = has_scatter_anchor
                    && chart_config
                        .picked_data
                        .as_ref()
                        .is_some_and(|look| !look.rows_look.is_ring());
                let kind = if lit_marker {
                    HighlightPipeline::marker(ring_kind, false)
                        .ok_or(FiggyError::internal("a point ring kind has a marker kind"))?
                } else {
                    ring_kind
                };
                let pipeline =
                    pipelines.highlight[kind as usize]
                        .as_ref()
                        .ok_or(FiggyError::internal(
                            "prepare ensured the highlight ring pipeline",
                        ))?;
                let params = row_set_params(
                    rows,
                    count,
                    [x_h, y_h],
                    third,
                    [style_index, color_value, size_value],
                    segments,
                )?;
                let params_buf = data_render::create_highlight_params_buffer(&self.device, &params);
                // The vector export writes the rings through the picked
                // ring's emit, which binds the ring's style as a plain
                // style group.
                let emit_rows = data_render::HighlightEmit {
                    style_bg: data_render::create_style_bind_group(
                        &self.device,
                        &self.style_bgl,
                        &ring_buf,
                    ),
                    rows: params.bases[data_render::HIGHLIGHT_BASE_ROWS],
                    drawn: params.counts[1],
                };
                picked.push(ColumnPickRingLayer {
                    pipeline,
                    third,
                    view3d,
                    transform_bg,
                    segments,
                    style_bg: data_render::create_highlight_bind_group(
                        &self.device,
                        if lit_marker {
                            &series.style.scatter_buf
                        } else {
                            &ring_buf
                        },
                        column_buffer,
                        &params_buf,
                    ),
                    style_map_bg,
                    value_map_bg,
                    value_map,
                    quad_vb: &self.quad_vb,
                    pool_buffer: column_buffer,
                    x: x_h,
                    y: y_h,
                    style_index,
                    color_value,
                    size_value,
                    instance: 0,
                    highlight: Some(count),
                    emit_rows: Some(emit_rows),
                });
                return Ok(());
            }
        };
        let style_bg =
            data_render::create_style_bind_group(&self.device, &self.style_bgl, &ring_buf);
        let ternary = |kind: TernaryPipeline| {
            pipelines.ternary_lanes(kind).ok_or(FiggyError::internal(
                "prepare ensured the ternary pick ring pipeline",
            ))
        };
        let view3d_ring = |kind: View3dPipeline| {
            pipelines.view3d_lanes(kind).ok_or(FiggyError::internal(
                "prepare ensured the 3D pick ring pipeline",
            ))
        };
        // A genomic point's ring: the genomic ring entries of a compressed
        // axis or not (#670).
        let compressed = crate::data_render::genomic_compressed(chart_config);
        let genomic_ring = |kind: GenomicPipeline| {
            pipelines
                .genomic_lanes(kind.on(compressed))
                .ok_or(FiggyError::internal(
                    "prepare ensured the genomic pick ring pipeline",
                ))
        };
        let pipeline = match (
            &view3d,
            segments.is_some(),
            third.is_some(),
            uses_mapped_pick,
        ) {
            (Some(_), _, _, true) => view3d_ring(View3dPipeline::RingMapped)?,
            (Some(_), _, _, false) => view3d_ring(View3dPipeline::Ring)?,
            (None, true, _, true) => genomic_ring(GenomicPipeline::RingMapped)?,
            (None, true, _, false) => genomic_ring(GenomicPipeline::Ring)?,
            (None, false, true, true) => ternary(TernaryPipeline::RingMapped)?,
            (None, false, true, false) => ternary(TernaryPipeline::Ring)?,
            (None, false, false, true) => pipelines
                .precise_lanes(PrecisePipeline::PickRingMapped)
                .ok_or(FiggyError::internal(
                    "prepare ensured mapped pick ring pipeline",
                ))?,
            (None, false, false, false) => pipelines
                .precise_lanes(PrecisePipeline::PickRing)
                .ok_or(FiggyError::internal("prepare ensured pick ring pipeline"))?,
        };
        let layer = ColumnPickRingLayer {
            pipeline: pipeline.pairs,
            third,
            view3d,
            transform_bg,
            segments,
            style_bg,
            style_map_bg,
            value_map_bg,
            value_map,
            quad_vb: &self.quad_vb,
            pool_buffer: column_buffer,
            x: x_h,
            y: y_h,
            style_index,
            color_value,
            size_value,
            instance,
            highlight: None,
            emit_rows: None,
        };
        // The variant the ring's slots need (#630); a miss leaves the ring
        // out until the frame builds it again.
        if let Some(layer) = with_lanes(layer, pipeline, ColumnPickRingLayer::lanes, |l, p| {
            l.pipeline = p;
        }) {
            picked.push(layer);
        }
        Ok(())
    }
}

/// The rows a ring layer draws.
#[derive(Clone, Copy)]
enum RingRows {
    /// One picked point, by its instance.
    Point(u32),
    /// The rows of a row set (#651): `rows` is its `u32` column, `count`
    /// its length.
    Highlight { rows: ColumnHandle, count: u32 },
}

/// The parameters of a draw through the highlight entries (#651, #1040):
/// the lane bases of the row set `rows` (`count` rows) and of the columns a
/// marker reads (`x`, `y`, the third component, the style index, colour
/// and size values and the genomic segments, the x column's base standing
/// in for one the series does not read), and the rows the series draws:
/// a row at or past its shortest column draws nothing, as the draw stops
/// there.
pub(in crate::renderer) fn row_set_params(
    rows: ColumnHandle,
    count: u32,
    [x_h, y_h]: [ColumnHandle; 2],
    third: Option<ColumnHandle>,
    [style_index, color_value, size_value]: [Option<ColumnHandle>; 3],
    segments: Option<[ColumnHandle; 2]>,
) -> Result<data_render::HighlightRowsGpu> {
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
    let x_base = base(&x_h)?;
    let or_x = |h: Option<ColumnHandle>| h.as_ref().map_or(Ok(x_base), base);
    let mut params = data_render::HighlightRowsGpu {
        bases: [x_base; 12],
        counts: [count, 0, 0, 0],
    };
    let bases = &mut params.bases;
    bases[data_render::HIGHLIGHT_BASE_ROWS] = base(&rows)?;
    bases[data_render::HIGHLIGHT_BASE_X] = x_base;
    bases[data_render::HIGHLIGHT_BASE_Y] = base(&y_h)?;
    bases[data_render::HIGHLIGHT_BASE_THIRD] = or_x(third)?;
    bases[data_render::HIGHLIGHT_BASE_STYLE_INDEX] = or_x(style_index)?;
    bases[data_render::HIGHLIGHT_BASE_COLOR] = or_x(color_value)?;
    bases[data_render::HIGHLIGHT_BASE_SIZE] = or_x(size_value)?;
    let [x_segment, y_segment] = segments.map_or([None; 2], |[x, y]| [Some(x), Some(y)]);
    bases[data_render::HIGHLIGHT_BASE_X_SEGMENT] = or_x(x_segment)?;
    bases[data_render::HIGHLIGHT_BASE_Y_SEGMENT] = or_x(y_segment)?;
    // A row at or past the shortest column the ring reads draws
    // nothing, as the draw stops at its shortest column.
    let drawn = [third, x_segment, y_segment]
        .into_iter()
        .flatten()
        .fold(x_h.len_values.min(y_h.len_values), |n, h| {
            n.min(h.len_values)
        });
    params.counts[1] = u32::try_from(drawn).unwrap_or(u32::MAX);
    Ok(params)
}

//! Line layers: strokes, area fills, ternary regions and star passes.

use super::*;

/// A genomic line's or fill's segment column and its axis (0 = x, 1 = y,
/// #645): the column of the one genomic axis it is drawn on. `None` for a
/// series on no genomic axis.
fn genomic_line_segment(
    cfg: &SeriesConfig,
    mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
) -> Result<Option<(ColumnHandle, u8)>> {
    if !crate::renderer::device::series_on_genomic_axis(cfg) {
        return Ok(None);
    }
    match (&cfg.x_segment_column, &cfg.y_segment_column) {
        (Some(x), None) => Ok(Some((lookup(x)?, 0))),
        (None, Some(y)) => Ok(Some((lookup(y)?, 1))),
        // Validation refuses a line or fill on two genomic axes.
        _ => Err(FiggyError::InvalidSeriesConfig {
            series_id: cfg.series_id.clone(),
            kind: crate::RuleKind::GenomicLineTwoAxes,
        }),
    }
}

impl PrepareContext<'_> {
    /// A series' stroke: the precise or styled strip, a streamline's
    /// mapped stroke, a ternary or 3D stroke.
    pub(super) fn line_layer<'a>(
        &'a self,
        s: &SeriesInputs<'a, '_>,
        mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
    ) -> Result<Option<ColumnLineLayer<'a>>> {
        let SeriesInputs {
            chart_config,
            pipelines,
            products,
            styled,
            column_buffer,
            phase,
            picks,
            idx,
            cfg,
            rt,
            primitives,
            x_h,
            y_h,
            z_3d,
            ..
        } = *s;
        let series = &s.series;
        let line_pick = picks.line;
        let camera_binding = |mapped: bool| self.camera_binding(s, mapped);
        let interpolation =
            extract_line(rt).map_or(LineInterpolation::Linear, |line| line.interpolation);
        // A radar polygon closes its outline, and its fill on a full
        // circle (in a sector the closing trapezoid would cover the
        // others).
        let closed = rt.radar().is_some();
        let line = if primitives.line
            && phase.is_none_or(|phase| phase == streaming_runtime::StreamDrawPhase::Line)
        {
            // A monotonic line's stroke (#999): one instance per envelope
            // slot, each covering its pixel column once, so overlapping
            // pieces never blend their fringes twice.
            if crate::renderer::device::monotonic_column_stroke(chart_config, cfg) {
                return self.monotonic_stroke_layer(s);
            }
            let arc = products
                .arcs
                .get(idx)
                .and_then(|series| series.arc.as_ref())
                .map(|arc| arc.prefix.clone());
            // A streamline series' colour column: its stroke draws through
            // the mapped line pipeline with the value map
            // `ensure_value_map_scratch` resolved (precise only, never
            // streamed).
            let value_map = match rt.streamlines().and_then(|s| s.color_map.as_ref()) {
                Some(map) if styled.is_none() && phase.is_none() => {
                    let scratch = self.value_map_cache.get(cfg.series_id.as_str()).ok_or(
                        FiggyError::internal(
                            "prepare ensured this streamline colour map's value map",
                        ),
                    )?;
                    Some(data_render::LineValueMap {
                        column: lookup(&map.column)?,
                        neutral_bg: self.neutral_point_value_map_bg,
                        value_map_bg: &scratch.bind_group,
                    })
                }
                _ => None,
            };
            // A ternary series' stroke: the ternary entry with its third
            // component (never mapped, never styled).
            let ternary_c = rt.ternary_c_column().map(&mut lookup).transpose()?;
            // A 3D series' stroke: the 3D entry with its height and the
            // panel's camera (#132).
            let line_3d = z_3d
                .map(|z| camera_binding(false).map(|binding| (z, binding)))
                .transpose()?;
            // A 3D stroke draws through its 3D entry only, so a 3D chart
            // compiles no planar line pipeline (#453); every other stroke
            // takes the planar pick's vertex count and texture.
            // A genomic series' stroke: the genomic entry for its axis with
            // its segment column at the third slots and the panel's start
            // table (#645). It is precise, so it takes the precise strip.
            let segment = genomic_line_segment(cfg, &mut lookup)?;
            let (verts, texture_bg) = match (line_pick, line_3d.is_some() || segment.is_some()) {
                (Some(pick), _) if segment.is_none() => (pick.verts, pick.texture_bg),
                (_, true) => (PRECISE_LINE_VERTICES, None),
                (_, false) => return Err(FiggyError::internal("prepare ensured line pipeline")),
            };
            let pipeline = if let Some((_, axis)) = segment {
                pipelines
                    .genomic_lanes(
                        if axis == 0 {
                            GenomicPipeline::LineX
                        } else {
                            GenomicPipeline::LineY
                        }
                        .on(crate::data_render::genomic_compressed(chart_config)),
                    )
                    .ok_or(FiggyError::internal(
                        "prepare ensured the genomic line pipeline",
                    ))?
            } else if line_3d.is_some() {
                pipelines
                    .view3d_lanes(View3dPipeline::Line)
                    .ok_or(FiggyError::internal("prepare ensured the 3D line pipeline"))?
            } else if value_map.is_some() {
                pipelines
                    .precise_lanes(PrecisePipeline::LineMapped)
                    .ok_or(FiggyError::internal("prepare ensured mapped line pipeline"))?
            } else if ternary_c.is_some() {
                pipelines
                    .ternary_lanes(TernaryPipeline::Line)
                    .ok_or(FiggyError::internal(
                        "prepare ensured the ternary line pipeline",
                    ))?
            } else {
                line_pick
                    .ok_or(FiggyError::internal("prepare ensured line pipeline"))?
                    .pipeline
            };
            let layer = ColumnLineLayer {
                pipeline: pipeline.pairs,
                third: line_3d
                    .as_ref()
                    .map(|(z, _)| *z)
                    .or(ternary_c)
                    .or(segment.map(|(column, _)| column)),
                view3d: line_3d.map(|(_, binding)| binding),
                genomic: segment.is_some(),
                transform_bg: s.group0(segment.is_some())?,
                style_bg: &series.style.line_bg,
                pool_buffer: column_buffer,
                x: x_h,
                y: y_h,
                arc,
                // One strip per step piece (or polar arc piece), joined
                // per `strip_slot`.
                verts_per_instance: crate::line_step::strip_vertex_count(
                    verts,
                    crate::line_step::mode_word(
                        interpolation,
                        crate::line_step::arc_pieces(chart_config.polar()),
                    ),
                ),
                texture_bg,
                closed,
                value_map,
                monotonic: None,
                coverage: None,
            };
            // A dense or translucent precise stroke draws as one shape
            // (#1028); a styled, streamed, colour-mapped, 3D or genomic one
            // keeps its pieces' own blending.
            let points = layer
                .x
                .len_values
                .min(layer.y.len_values)
                .min(layer.third.map_or(usize::MAX, |c| c.len_values));
            let opacity = extract_line(rt).map_or(1.0, |line| {
                model::internal::fields::data_line_style_config(&line)
                    .line_color
                    .a
            });
            let shape = styled.is_none()
                && phase.is_none()
                && layer.value_map.is_none()
                && layer.view3d.is_none()
                && !layer.genomic
                && crate::renderer::device::line_drawn_as_shape(chart_config, opacity, points);
            let lanes = layer.lanes();
            let Some(mut layer) = with_lanes(layer, pipeline, ColumnLineLayer::lanes, |l, p| {
                l.pipeline = p
            }) else {
                return Ok(None);
            };
            if shape
                && let Some((strokes, composite)) = pipelines.line_coverage(ternary_c.is_some())
                && let strokes = strokes.map(|stroke| stroke.and_then(|s| s.get(lanes)))
                && strokes[0].is_some()
            {
                layer.coverage = Some(data_render::LineCoverage {
                    strokes,
                    composite,
                    ternary: ternary_c.is_some(),
                });
            }
            Some(layer)
        } else {
            None
        };
        Ok(line)
    }

    /// The area fill under or beside a drawn line.
    pub(super) fn area_layer<'a>(
        &'a self,
        s: &SeriesInputs<'a, '_>,
        line_drawn: bool,
        mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
    ) -> Result<Option<data_render::ColumnAreaLayer<'a>>> {
        let SeriesInputs {
            chart_config,
            series_specs,
            pipelines,
            column_buffer,
            phase,
            cfg,
            rt,
            x_h,
            y_h,
            ..
        } = *s;
        let series = &s.series;
        let interpolation =
            extract_line(rt).map_or(LineInterpolation::Linear, |line| line.interpolation);
        let closed_fill = rt.radar().is_some() && polar_fill_closes(chart_config);
        // The area fill under / beside the line. Resident only: the fill
        // between two series needs index-aligned columns that no streamed
        // chunking can guarantee, and `validate_stream_series` has already
        // rejected a streamed fill before this point. The second y column
        // is the referenced series' own, resolved from the same series
        // list; `validate_line_fill` checked the reference and its x
        // column before any GPU work.
        let area = if line_drawn
            && phase.is_none()
            && let Some(line_config) = extract_line(rt)
            && let Some(fill) = line_config.fill.as_ref()
        {
            let base = match fill {
                LineFill::ToBaseline(_) => y_h,
                LineFill::ToSeries(target) => {
                    let target = series_specs
                        .iter()
                        .map(|other| other.config)
                        .find(|other| other.series_id == *target)
                        .ok_or_else(|| FiggyError::InvalidSeriesConfig {
                            series_id: cfg.series_id.clone(),
                            kind: crate::RuleKind::LineFillTargetMissing {
                                target: target.to_string(),
                            },
                        })?;
                    if target.x_column != cfg.x_column {
                        return Err(FiggyError::InvalidSeriesConfig {
                            series_id: cfg.series_id.clone(),
                            kind: crate::RuleKind::LineFillXColumn {
                                target: target.series_id.clone(),
                                x_column: cfg.x_column.clone(),
                                target_x_column: target.x_column.clone(),
                            },
                        });
                    }
                    lookup(&target.y_column)?
                }
                // #551: a variant this renderer does not know; covered by
                // `LineFill::ALL`.
                _ => {
                    return Err(FiggyError::internal(
                        "a line fill this renderer does not know",
                    ));
                }
            };
            // A genomic fill: the genomic entry for its axis with its
            // segment column and the panel's start table (#645).
            let segment = genomic_line_segment(cfg, &mut lookup)?;
            let pipeline = match segment {
                Some((_, axis)) => pipelines
                    .genomic_lanes(
                        if axis == 0 {
                            GenomicPipeline::AreaX
                        } else {
                            GenomicPipeline::AreaY
                        }
                        .on(crate::data_render::genomic_compressed(chart_config)),
                    )
                    .ok_or(FiggyError::internal(
                        "prepare ensured the genomic line area pipeline",
                    ))?,
                None => pipelines
                    .precise_lanes(PrecisePipeline::Area)
                    .ok_or(FiggyError::internal("prepare ensured line area pipeline"))?,
            };
            let layer = data_render::ColumnAreaLayer {
                pipeline: pipeline.pairs,
                transform_bg: s.group0(segment.is_some())?,
                style_bg: series.style.area_bg.as_ref().ok_or_else(|| {
                    FiggyError::InvalidSeriesConfig {
                        series_id: cfg.series_id.clone(),
                        kind: crate::RuleKind::LineFillStyleMissing,
                    }
                })?,
                pool_buffer: column_buffer,
                x: x_h,
                y: y_h,
                base,
                verts_per_instance: crate::line_step::strip_vertex_count(
                    data_render::LINE_PRECISE_VERTICES_PER_INSTANCE,
                    crate::line_step::mode_word(
                        interpolation,
                        crate::line_step::arc_pieces(chart_config.polar()),
                    ),
                ),
                closed: closed_fill,
                segment: segment.map(|(column, _)| column),
            };
            with_lanes(
                layer,
                pipeline,
                data_render::ColumnAreaLayer::lanes,
                |l, p| l.pipeline = p,
            )
        } else {
            None
        };
        Ok(area)
    }

    /// A ternary series' region fill and its ring-start scan.
    pub(super) fn region_layer<'a>(
        &'a self,
        s: &SeriesInputs<'a, '_>,
        mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
    ) -> Result<Option<data_render::ternary_region::ColumnTernaryRegionLayer<'a>>> {
        let SeriesInputs {
            chart_config,
            pipelines,
            column_buffer,
            phase,
            cfg,
            rt,
            x_h,
            y_h,
            ..
        } = *s;
        // A ternary series' region fill: the closed polygons its samples
        // outline, drawn into the composite's stencil attachment before
        // every series' fill and body. Resident only (streamed ternary
        // sources are rejected).
        let region = match (rt.ternary_region(), rt.ternary_c_column()) {
            (Some(style), Some(c)) if chart_config.ternary().is_some() && phase.is_none() => {
                let c_h = lookup(c)?;
                let params =
                    ternary_region_params(&cfg.series_id, style.color_premul(), x_h, y_h, c_h)?;
                // Each ring's first row, scanned before the draw reads it
                // for the closing edges (#49).
                let scan = pipelines
                    .ternary_region_scan
                    .as_ref()
                    .ok_or(FiggyError::internal(
                        "prepare ensured the ternary region pipelines",
                    ))?;
                let (ring_starts, ring_charge) = data_render::ternary_region::scan_ring_starts(
                    &self.device,
                    &self.queue,
                    &self.gpu_ledger,
                    scan,
                    column_buffer,
                    &params,
                    self.caps.max_compute_workgroups_per_dimension,
                )?
                .ok_or_else(|| ring_scan_too_large(&cfg.series_id))?;
                let (region_bg, charge) =
                    data_render::ternary_region::create_ternary_region_bind_group(
                        &self.gpu_ledger,
                        &self.device,
                        &self.region_bgl,
                        column_buffer,
                        &params,
                        &ring_starts,
                    )?;
                let pipeline =
                    |pass: data_render::ternary_region::TernaryRegionPass| {
                        pipelines.ternary_region[pass as usize].as_ref().ok_or(
                            FiggyError::internal("prepare ensured the ternary region pipelines"),
                        )
                    };
                Some(data_render::ternary_region::ColumnTernaryRegionLayer {
                    stencil: pipeline(data_render::ternary_region::TernaryRegionPass::Stencil)?,
                    cover: pipeline(data_render::ternary_region::TernaryRegionPass::Cover)?,
                    transform_bg: s.group0(false)?,
                    region_bg,
                    count: params.count,
                    charge: std::borrow::Cow::Owned(charge),
                    ring_charge: std::borrow::Cow::Owned(ring_charge),
                })
            }
            _ => None,
        };
        Ok(region)
    }

    /// A Milkyway line's star pass over its arc scan.
    pub(super) fn line_extra_layer<'a>(
        &'a self,
        s: &SeriesInputs<'a, '_>,
        line_drawn: bool,
    ) -> Result<Option<data_render::ColumnStarLayer<'a>>> {
        let SeriesInputs {
            products,
            picks,
            idx,
            ..
        } = *s;
        let series = &s.series;
        let stars_pick = picks.stars;
        // Star pass: per-series GPU state is the owned snapshot the
        // prepare phase cloned out of the arc scratch (indirect args +
        // VS bind group) — read from the token, never from `arc_cache`,
        // so an eviction/rebuild between prepare and paint cannot drop
        // or desync it. A missing star (n < 2, or a
        // theoretically-impossible prepare miss) just skips the stars —
        // the ribbon still draws.
        let group0 = s.group0(false)?;
        let line_extra = match (line_drawn, &stars_pick) {
            (true, Some(sp)) => products
                .arcs
                .get(idx)
                .and_then(|series| series.arc.as_ref())
                .and_then(|a| a.star.as_ref())
                .map(|star| data_render::ColumnStarLayer {
                    pipeline: sp.pipeline,
                    transform_bg: group0,
                    style_bg: &series.style.line_bg,
                    texture_bg: sp.texture_bg,
                    star_bg: &star.vs_bg,
                    indirect: &star.indirect,
                }),
            _ => None,
        };
        Ok(line_extra)
    }

    /// A monotonic line's stroke (#999): the column stroke over the
    /// envelope's slots (`monotonic_stroke_entry.wgsl`), with the envelope
    /// columns and their scalars bound like the monotonic highlight's. No
    /// envelope yet draws nothing.
    fn monotonic_stroke_layer<'a>(
        &'a self,
        s: &SeriesInputs<'a, '_>,
    ) -> Result<Option<ColumnLineLayer<'a>>> {
        let Some(scalars) = self.monotonic.highlight_scalars(s.cfg) else {
            return Ok(None);
        };
        let pipeline = s.pipelines.highlight[HighlightPipeline::MonotonicStroke as usize]
            .as_ref()
            .ok_or(FiggyError::internal(
                "prepare ensured the monotonic stroke pipeline",
            ))?;
        let bases = scalars.bases(&s.x_h, &s.y_h, None)?;
        let slots = s.x_h.len_values.min(s.y_h.len_values) / 8;
        let slots = u32::try_from(slots)
            .map_err(|_| FiggyError::internal("a monotonic envelope's slot count fits a draw"))?;
        // The target's sample count tells the fragment which samples it
        // stands for (`mono_samples`).
        let params = data_render::HighlightRowsGpu {
            bases,
            counts: [slots, s.pipelines.sample_count, 0, 0],
        };
        let params_buf = data_render::create_highlight_params_buffer(self.device, &params);
        let bind_group = data_render::create_highlight_bind_group(
            self.device,
            &s.series.style.line_buf,
            s.column_buffer,
            &params_buf,
        );
        Ok(Some(ColumnLineLayer {
            pipeline,
            transform_bg: s.group0(false)?,
            style_bg: &s.series.style.line_bg,
            pool_buffer: s.column_buffer,
            x: s.x_h,
            y: s.y_h,
            arc: None,
            verts_per_instance: PRECISE_LINE_VERTICES,
            texture_bg: None,
            closed: false,
            value_map: None,
            third: None,
            view3d: None,
            genomic: false,
            monotonic: Some(data_render::MonotonicStroke {
                bind_group,
                quad_vb: (**self.quad_vb).clone(),
                slots,
            }),
            coverage: None,
        }))
    }
}

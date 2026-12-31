//! Marker layers: scatter markers, error bars and stems.

use super::*;

/// A genomic series' segment columns (#645): the x and y segment columns
/// it names, `x` as filler for an axis that is not genomic. `None` for a
/// series that names none.
pub(in crate::renderer) fn genomic_segments(
    cfg: &SeriesConfig,
    x: ColumnHandle,
    mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
) -> Result<Option<[ColumnHandle; 2]>> {
    if !crate::renderer::device::series_on_genomic_axis(cfg) {
        return Ok(None);
    }
    let mut column = |id: &Option<crate::data::ColumnId>| match id {
        Some(id) => lookup(id),
        None => Ok(x),
    };
    Ok(Some([
        column(&cfg.x_segment_column)?,
        column(&cfg.y_segment_column)?,
    ]))
}

/// The genomic group 0 of `view` for `config` (#645): its transform and
/// the start table written from `config`'s genomic axes. A view whose
/// table was written from other axes was not refreshed from `config`.
#[cfg_attr(not(feature = "genomic"), allow(unused_variables))]
pub(in crate::renderer) fn genomic_group0<'a>(
    view: &'a ChartView,
    config: &Config,
) -> Result<&'a wgpu::BindGroup> {
    #[cfg(feature = "genomic")]
    if let Some(genomic) = view
        .genomic
        .as_ref()
        .filter(|genomic| genomic.matches(config))
    {
        return Ok(&genomic.bind_group);
    }
    Err(FiggyError::StalePreparedFrame {
        reason: "the view's genomic axes were not refreshed from this chart; call refresh_axis"
            .into(),
    })
}

impl PrepareContext<'_> {
    /// A series' markers: precise, mapped, styled, ternary or 3D.
    pub(super) fn scatter_layer<'a>(
        &'a self,
        s: &SeriesInputs<'a, '_>,
        mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
    ) -> Result<Option<ColumnScatterLayer<'a>>> {
        let SeriesInputs {
            pipelines,
            styled,
            column_buffer,
            phase,
            picks,
            cfg,
            rt,
            primitives,
            x_h,
            y_h,
            z_3d,
            ..
        } = *s;
        let series = &s.series;
        let scatter_pick = picks.scatter;
        let camera_binding = |mapped: bool| self.camera_binding(s, mapped);
        let scatter = if primitives.scatter
            && phase.is_none_or(|phase| phase == streaming_runtime::StreamDrawPhase::Scatter)
        {
            let precise_style_map = if styled.is_none() {
                series.style.scatter_map.as_ref()
            } else {
                None
            };
            let style_index = match (precise_style_map, extract_scatter(rt).as_deref()) {
                (Some(map), Some(sc)) if map.has_index => {
                    let Some(column) = sc.point_style_index_column.as_ref() else {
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
                precise_style_map.is_some(),
                x_h.len_values.min(y_h.len_values),
                &mut lookup,
            )?;
            // A ternary series' markers: the ternary entries with its
            // third component.
            let ternary_c = rt.ternary_c_column().map(&mut lookup).transpose()?;
            let ternary = |kind: TernaryPipeline| {
                pipelines.ternary_lanes(kind).ok_or(FiggyError::internal(
                    "prepare ensured the ternary scatter pipeline",
                ))
            };
            // A 3D series' markers: the 3D entries with its height and
            // the panel's camera, beside the value map when mapped
            // (#132).
            let view3d = |kind: View3dPipeline| {
                pipelines.view3d_lanes(kind).ok_or(FiggyError::internal(
                    "prepare ensured the 3D scatter pipeline",
                ))
            };
            let scatter_3d = z_3d
                .map(|z| camera_binding(precise_style_map.is_some()).map(|binding| (z, binding)))
                .transpose()?;
            // A genomic series' markers: the genomic entries with its
            // segment columns and the panel's start table (#645).
            let segments = genomic_segments(cfg, x_h, &mut lookup)?;
            let compressed = crate::data_render::genomic_compressed(s.chart_config);
            let genomic = |kind: GenomicPipeline| {
                pipelines
                    .genomic_lanes(kind.on(compressed))
                    .ok_or(FiggyError::internal(
                        "prepare ensured the genomic scatter pipeline",
                    ))
            };
            let pipeline = match (precise_style_map, ternary_c, scatter_3d.is_some()) {
                _ if segments.is_some() && precise_style_map.is_some() => {
                    genomic(GenomicPipeline::ScatterMapped)?
                }
                _ if segments.is_some() => genomic(GenomicPipeline::Scatter)?,
                (Some(_), _, true) => view3d(View3dPipeline::ScatterMapped)?,
                (None, _, true) => view3d(View3dPipeline::Scatter)?,
                (Some(_), Some(_), false) => ternary(TernaryPipeline::ScatterMapped)?,
                (None, Some(_), false) => ternary(TernaryPipeline::Scatter)?,
                (Some(_), None, false) => pipelines
                    .precise_lanes(PrecisePipeline::ScatterMapped)
                    .ok_or(FiggyError::internal(
                    "prepare ensured mapped scatter pipeline",
                ))?,
                (None, None, false) => {
                    scatter_pick
                        .ok_or(FiggyError::internal("prepare ensured scatter pipeline"))?
                        .pipeline
                }
            };
            // A draw order (#1040): the series' markers in the order's row
            // order, through the draw order entry its markers take, every
            // column read from the pool. A 3D chart and a stylized one
            // refuse a draw order.
            if let Some(id) = cfg.draw_order.as_deref()
                && scatter_3d.is_none()
                && styled.is_none()
            {
                return self.ordered_scatter_layer(
                    s,
                    id,
                    OrderedMarkers {
                        third: ternary_c,
                        segments,
                        style_map_bg: precise_style_map.map(|m| &m.bind_group),
                        value_map_bg,
                        style_index,
                        color_value,
                        size_value,
                    },
                    &mut lookup,
                );
            }
            let layer = ColumnScatterLayer {
                pipeline: pipeline.pairs,
                third: scatter_3d.as_ref().map(|(z, _)| *z).or(ternary_c),
                view3d: scatter_3d.map(|(_, binding)| binding),
                transform_bg: s.group0(segments.is_some())?,
                segments,
                style_bg: &series.style.scatter_bg,
                style_map_bg: precise_style_map.map(|m| &m.bind_group),
                value_map_bg,
                value_map: self.scatter_value_map_buffers(cfg, precise_style_map.is_some()),
                quad_vb: &self.quad_vb,
                pool_buffer: column_buffer,
                x: x_h,
                y: y_h,
                style_index,
                color_value,
                size_value,
                // A 3D marker draws through its 3D entry only, so a 3D chart
                // compiles no planar scatter pipeline (#453).
                texture_bg: scatter_pick.and_then(|pick| pick.texture_bg),
                order: None,
            };
            with_lanes(layer, pipeline, ColumnScatterLayer::lanes, |l, p| {
                l.pipeline = p;
            })
        } else {
            None
        };
        Ok(scatter)
    }

    /// A series' markers in its draw order (#1040,
    /// `SeriesConfig::draw_order`): one instance per entry of the order's
    /// row set, instance `i` drawing row `order[i]` through the draw order
    /// entry (`vs_rows_marker*`) that reads every column from the pool. The
    /// order is the host's row set, read in place: nothing per row is
    /// copied. An empty order draws no marker.
    fn ordered_scatter_layer<'a>(
        &'a self,
        s: &SeriesInputs<'a, '_>,
        id: &str,
        markers: OrderedMarkers<'a>,
        mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
    ) -> Result<Option<ColumnScatterLayer<'a>>> {
        let cfg = s.cfg;
        let series = &s.series;
        // A missing column fails as any missing column does, one of
        // another kind is named as such.
        if self.pool.row_set(id).is_none() {
            lookup(id)?;
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: cfg.series_id.clone(),
                kind: crate::RuleKind::DrawOrderNotRowSet {
                    column: id.to_string(),
                },
            });
        }
        // The order's member column, through the lookup: the frame and the
        // resident display record its allocation, so a new order draws.
        let Some(member) = self
            .pool
            .row_set(id)
            .and_then(|set| set.slot().rows.as_deref())
        else {
            // An empty order draws no marker.
            return Ok(None);
        };
        let rows = lookup(member)?;
        let count = u32::try_from(rows.len_values).map_err(|_| FiggyError::GpuResourceLimit {
            resource: "figgy draw order instance count",
            requested: rows.len_values as u64,
            limit: u64::from(u32::MAX),
        })?;
        let ring = crate::renderer::device::HighlightPipeline::of(
            markers.style_map_bg.is_some(),
            markers.segments.is_none() && markers.third.is_some(),
            false,
            markers.segments.is_some(),
        );
        let kind = crate::renderer::device::HighlightPipeline::marker(ring, true).ok_or(
            FiggyError::internal("a flat point ring kind has a draw order kind"),
        )?;
        let pipeline =
            s.pipelines.highlight[kind as usize]
                .as_ref()
                .ok_or(FiggyError::internal(
                    "prepare ensured the draw order pipeline",
                ))?;
        let params = crate::renderer::selection_prepare::row_set_params(
            rows,
            count,
            [s.x_h, s.y_h],
            markers.third,
            [markers.style_index, markers.color_value, markers.size_value],
            markers.segments,
        )?;
        let params_buf = data_render::create_highlight_params_buffer(&self.device, &params);
        let rows_bg = data_render::create_highlight_bind_group(
            &self.device,
            &series.style.scatter_buf,
            s.column_buffer,
            &params_buf,
        );
        Ok(Some(ColumnScatterLayer {
            pipeline,
            third: markers.third,
            view3d: None,
            transform_bg: s.group0(markers.segments.is_some())?,
            segments: markers.segments,
            style_bg: &series.style.scatter_bg,
            style_map_bg: markers.style_map_bg,
            value_map_bg: markers.value_map_bg,
            value_map: self.scatter_value_map_buffers(cfg, markers.style_map_bg.is_some()),
            quad_vb: &self.quad_vb,
            pool_buffer: s.column_buffer,
            x: s.x_h,
            y: s.y_h,
            style_index: markers.style_index,
            color_value: markers.color_value,
            size_value: markers.size_value,
            texture_bg: None,
            order: Some((rows_bg, count)),
        }))
    }

    /// A series' error bars, symmetric or asymmetric on either axis.
    pub(super) fn errorbar_layer<'a>(
        &'a self,
        s: &SeriesInputs<'a, '_>,
        mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
    ) -> Result<Option<ColumnErrorBarDraw<'a>>> {
        let SeriesInputs {
            pipelines,
            styled,
            column_buffer,
            phase,
            picks,
            cfg,
            rt,
            constellation_only,
            x_h,
            y_h,
            ..
        } = *s;
        let series = &s.series;
        let errorbar_pipe = picks.errorbar;
        let errorbar = if constellation_only
            || phase.is_some_and(|phase| phase != streaming_runtime::StreamDrawPhase::Errorbar)
        {
            None
        } else {
            match (extract_err_y(rt), extract_err_x(rt)) {
                (None, None) => None,
                (ey_opt, ex_opt) => {
                    let (ey_lo, ey_hi) = match ey_opt {
                        Some(ErrorRef::Symmetric { column }) => {
                            let h = lookup(column)?;
                            (h, h)
                        }
                        Some(ErrorRef::Asymmetric { lower, upper }) => {
                            (lookup(lower)?, lookup(upper)?)
                        }
                        // #551: a variant this renderer does not know; covered by
                        // `ErrorRef::ALL`.
                        Some(_) => {
                            return Err(FiggyError::internal(
                                "an error bar reference this renderer does not know",
                            ));
                        }
                        // The direction flag disables these attributes
                        // before the shader reads them. Reuse the anchor
                        // column so the bound slice still covers every draw.
                        None => (y_h, y_h),
                    };
                    let (ex_lo, ex_hi) = match ex_opt {
                        Some(ErrorRef::Symmetric { column }) => {
                            let h = lookup(column)?;
                            (h, h)
                        }
                        Some(ErrorRef::Asymmetric { lower, upper }) => {
                            (lookup(lower)?, lookup(upper)?)
                        }
                        // #551: a variant this renderer does not know; covered by
                        // `ErrorRef::ALL`.
                        Some(_) => {
                            return Err(FiggyError::internal(
                                "an error bar reference this renderer does not know",
                            ));
                        }
                        None => (x_h, x_h),
                    };
                    let precise_errorbar_style_map = if styled.is_none() {
                        series.style.errorbar_map.as_ref()
                    } else {
                        None
                    };
                    let errorbar_style_index =
                        match (precise_errorbar_style_map, extract_errorbar_style(rt)) {
                            (Some(map), Some(eb)) if map.has_index => {
                                let Some(column) = eb.error_bar_style_index_column.as_ref() else {
                                    return Err(FiggyError::InvalidSeriesConfig {
                                        series_id: cfg.series_id.clone(),
                                        kind: crate::RuleKind::ErrorBarStyleMapIndex,
                                    });
                                };
                                let h = lookup(column)?;
                                let count = [
                                    x_h.len_values,
                                    y_h.len_values,
                                    ey_lo.len_values,
                                    ey_hi.len_values,
                                    ex_lo.len_values,
                                    ex_hi.len_values,
                                ]
                                .into_iter()
                                .min()
                                .unwrap_or(0);
                                if h.len_values < count {
                                    return Err(FiggyError::InvalidSeriesConfig {
                                        series_id: cfg.series_id.clone(),
                                        kind: crate::RuleKind::ErrorBarStyleIndexShort {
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
                    let pipeline = match precise_errorbar_style_map {
                        None => errorbar_pipe
                            .ok_or(FiggyError::internal("prepare ensured errorbar pipeline"))?,
                        Some(_) => pipelines
                            .precise_lanes(PrecisePipeline::ErrorbarMapped)
                            .ok_or(FiggyError::internal(
                                "prepare ensured mapped errorbar pipeline",
                            ))?,
                    };
                    let layer = ColumnErrorBarDraw {
                        pipeline: pipeline.pairs,
                        transform_bg: s.group0(false)?,
                        style_bg: &series.style.errorbar_bg,
                        style_map_bg: precise_errorbar_style_map.map(|m| &m.bind_group),
                        pool_buffer: column_buffer,
                        x: x_h,
                        y: y_h,
                        err_y_lo: ey_lo,
                        err_y_hi: ey_hi,
                        err_x_lo: ex_lo,
                        err_x_hi: ex_hi,
                        style_index: errorbar_style_index,
                    };
                    with_lanes(layer, pipeline, ColumnErrorBarDraw::lanes, |l, p| {
                        l.pipeline = p;
                    })
                }
            }
        };
        Ok(errorbar)
    }

    /// A stem series' stems.
    pub(super) fn stem_layer<'a>(
        &'a self,
        s: &SeriesInputs<'a, '_>,
    ) -> Result<Option<ColumnErrorBarDraw<'a>>> {
        let SeriesInputs {
            column_buffer,
            phase,
            picks,
            constellation_only,
            primitives,
            x_h,
            y_h,
            ..
        } = *s;
        let series = &s.series;
        let stem_pipe = picks.stem;
        // The stems (#206): the error-bar module's second draw, the
        // error slots bound to the anchor columns as filler (the stem
        // reads only x and y). Every row is drawn (rule 10). A streamed
        // phase never draws one (rule 8: refused before a cursor).
        let stem = match (series.style.stem_bg.as_ref(), phase) {
            (Some(stem_bg), None) if !constellation_only && primitives.scatter => {
                let pipeline =
                    stem_pipe.ok_or(FiggyError::internal("prepare ensured stem pipeline"))?;
                let layer = ColumnErrorBarDraw {
                    pipeline: pipeline.pairs,
                    transform_bg: s.group0(false)?,
                    style_bg: stem_bg,
                    style_map_bg: None,
                    pool_buffer: column_buffer,
                    x: x_h,
                    y: y_h,
                    err_y_lo: y_h,
                    err_y_hi: y_h,
                    err_x_lo: x_h,
                    err_x_hi: x_h,
                    style_index: None,
                };
                with_lanes(layer, pipeline, ColumnErrorBarDraw::lanes, |l, p| {
                    l.pipeline = p;
                })
            }
            _ => None,
        };
        Ok(stem)
    }
}

/// The columns a series' ordered markers read (#1040), as its plain
/// markers bind them.
struct OrderedMarkers<'a> {
    third: Option<ColumnHandle>,
    segments: Option<[ColumnHandle; 2]>,
    style_map_bg: Option<&'a wgpu::BindGroup>,
    value_map_bg: Option<&'a wgpu::BindGroup>,
    style_index: Option<ColumnHandle>,
    color_value: Option<ColumnHandle>,
    size_value: Option<ColumnHandle>,
}

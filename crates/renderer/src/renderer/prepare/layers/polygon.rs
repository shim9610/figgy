//! A polygon series' layers (#650): its fill and its picked polygons'
//! highlights, over one group 2 built from the pool and the SSOT config. A
//! fish series (#674) draws through the same entries, its bands read from
//! its fish column's layout record.

use super::*;

/// The lane base of `handle`'s first value: the column's header is the 16
/// bytes before it (#630).
fn polygon_lane(series_id: &str, handle: ColumnHandle) -> Result<u32> {
    let invalid = |kind: crate::RuleKind| FiggyError::InvalidSeriesConfig {
        series_id: series_id.to_owned(),
        kind,
    };
    if !handle.offset.is_multiple_of(4) {
        return Err(invalid(crate::RuleKind::RegionColumnAlignment));
    }
    u32::try_from(handle.offset / 4).map_err(|_| invalid(crate::RuleKind::RegionColumnLaneOverflow))
}

/// A polygon series' params at `scale` render pixels per logical pixel:
/// the lane bases of its ragged vertex column, its y column and its colour
/// column, and its look. `lookup` resolves each column the draw reads and
/// records its allocation for the frame. `Ok(None)` for a series with no
/// polygon to draw.
pub(in crate::renderer) fn polygon_params(
    pool: &ColumnPool,
    cfg: &SeriesConfig,
    scale: f32,
    mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
) -> Result<Option<data_render::polygon::PolygonParamsGpu>> {
    if let Some(fish) = cfg.render_type.fish() {
        return fish_params(pool, cfg, fish, scale, lookup);
    }
    let Some(polygons) = cfg.render_type.polygons() else {
        return Ok(None);
    };
    let fail = |kind: crate::RuleKind| FiggyError::InvalidSeriesConfig {
        series_id: cfg.series_id.clone(),
        kind,
    };
    let ragged = pool
        .ragged(&cfg.x_column)
        .ok_or_else(|| fail(crate::RuleKind::PolygonVertices))?;
    let groups = ragged.stats().groups;
    let slot = ragged.slot();
    let values = lookup(&slot.values)?;
    let offsets = lookup(&slot.offsets)?;
    let y = lookup(&cfg.y_column)?;
    if groups == 0 {
        return Ok(None);
    }
    let vertices = u32::try_from(values.len_values.min(y.len_values))
        .map_err(|_| fail(crate::RuleKind::PolygonVertices))?;
    let look = PolygonLook {
        color: polygons.color,
        color_by: &polygons.color_by,
        fill_opacity: polygons.fill_opacity,
        outline: polygons.outline.as_ref(),
    };
    look.params(
        &cfg.series_id,
        scale,
        [
            polygon_lane(&cfg.series_id, values)?,
            polygon_lane(&cfg.series_id, y)?,
            polygon_lane(&cfg.series_id, offsets)?,
            groups,
        ],
        vertices,
        0.0,
        lookup,
    )
    .map(Some)
}

/// The SSOT look a polygon or fish series draws with, borrowed from its
/// config.
struct PolygonLook<'a> {
    color: crate::Color,
    color_by: &'a crate::PolygonColor,
    fill_opacity: f32,
    outline: Option<&'a crate::PolygonOutline>,
}

impl PolygonLook<'_> {
    /// The params of a series with `bases`, whose colouring reads one row
    /// per polygon (or clone), `count` (the vertices, or the clones) and
    /// a fish series' layout `layout` (0 for polygons).
    #[allow(clippy::too_many_arguments)]
    fn params(
        &self,
        series_id: &str,
        scale: f32,
        bases: [u32; 4],
        count: u32,
        layout: f32,
        mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
    ) -> Result<data_render::polygon::PolygonParamsGpu> {
        let (mode, color_base, color_rows) = match self.color_by {
            crate::PolygonColor::Value { column }
            | crate::PolygonColor::Category { column, .. } => {
                let handle = lookup(column)?;
                let mode = if matches!(self.color_by, crate::PolygonColor::Value { .. }) {
                    data_render::polygon::POLYGON_COLOR_VALUE
                } else {
                    data_render::polygon::POLYGON_COLOR_CATEGORY
                };
                (
                    mode,
                    polygon_lane(series_id, handle)?,
                    u32::try_from(handle.len_values).unwrap_or(u32::MAX),
                )
            }
            _ => (data_render::polygon::POLYGON_COLOR_SINGLE, 0, 0),
        };
        let color = self.color;
        let alpha = color.a.clamp(0.0, 1.0);
        let (outline_color, half, outline_opacity) = match self.outline {
            Some(outline) => (
                outline
                    .color
                    .map_or([0.0, 0.0, 0.0, -1.0], |c| [c.r, c.g, c.b, c.a]),
                outline.width_px.max(0.0) * scale * 0.5,
                outline.opacity,
            ),
            None => ([0.0, 0.0, 0.0, -1.0], 0.0, 0.0),
        };
        Ok(data_render::polygon::PolygonParamsGpu {
            series_premul: [color.r * alpha, color.g * alpha, color.b * alpha, alpha],
            outline_color,
            bases,
            color: [color_base, mode, count, color_rows],
            look: [self.fill_opacity, half, outline_opacity, layout],
        })
    }
}

/// A fish series' params (#674): the lane bases of its fish column's layout
/// record and its time column, its times and its bands (a clone between two
/// times each), its clones and its look. `Ok(None)` for a series with no
/// band to draw: a time column shorter than the fish column's times draws
/// nothing.
fn fish_params(
    pool: &ColumnPool,
    cfg: &SeriesConfig,
    fish: &crate::FishSeries,
    scale: f32,
    mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
) -> Result<Option<data_render::polygon::PolygonParamsGpu>> {
    let fail = |kind: crate::RuleKind| FiggyError::InvalidSeriesConfig {
        series_id: cfg.series_id.clone(),
        kind,
    };
    let column = pool
        .fish(&cfg.y_column)
        .ok_or_else(|| fail(crate::RuleKind::FishMissing))?;
    let stats = column.stats();
    let record = lookup(&column.slot().record)?;
    let time = lookup(&cfg.x_column)?;
    if stats.times < 2 || stats.clones == 0 || (time.len_values as u64) < u64::from(stats.times) {
        return Ok(None);
    }
    // The record's pair count bounds this, and registration kept that in
    // `u32`.
    let bands = stats.clones.checked_mul(stats.times - 1).ok_or_else(|| {
        fail(crate::RuleKind::FishOverflow {
            max: u64::from(u32::MAX),
            count: u64::from(stats.clones) * u64::from(stats.times - 1),
        })
    })?;
    let layout = match fish.layout {
        crate::FishLayout::Stacked => data_render::polygon::FISH_LAYOUT_STACKED,
        _ => data_render::polygon::FISH_LAYOUT_CENTERED,
    };
    let look = PolygonLook {
        color: fish.color,
        color_by: &fish.color_by,
        fill_opacity: fish.fill_opacity,
        outline: fish.outline.as_ref(),
    };
    look.params(
        &cfg.series_id,
        scale,
        [
            polygon_lane(&cfg.series_id, record)?,
            polygon_lane(&cfg.series_id, time)?,
            stats.times,
            bands,
        ],
        stats.clones,
        layout,
        lookup,
    )
    .map(Some)
}

/// Whether a polygon of `cfg` can hold a run of the edge index: the walks
/// of shorter polygons read no entry, so a series without one builds none.
/// A fish series (#674) walks no edges and builds none either.
pub(in crate::renderer) fn polygon_indexed(pool: &ColumnPool, cfg: &SeriesConfig) -> bool {
    cfg.render_type.fish().is_none()
        && pool.ragged(&cfg.x_column).is_some_and(|ragged| {
            ragged.stats().max_group > data_render::polygon::POLYGON_INDEX_CHUNK + 1
        })
}

impl PrepareContext<'_> {
    /// A polygon series' layers: its fill and the highlight of each of its
    /// polygons the visible selection names. Resident only: a streamed
    /// phase draws none (rule 8; registration refuses a streamed column).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn polygon_layers<'a>(
        &'a self,
        view: &'a ChartView,
        chart_config: &Config,
        series: &Series<'a>,
        pipelines: &'a TargetPipelines,
        column_buffer: &'a wgpu::Buffer,
        phase: Option<streaming_runtime::StreamDrawPhase>,
        mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
    ) -> Result<data_render::SeriesLayers<'a>> {
        let cfg = series.config;
        if phase.is_some() {
            return Ok(data_render::SeriesLayers::empty());
        }
        let Some(params) =
            polygon_params(&self.pool, cfg, series.style.display_scale, &mut lookup)?
        else {
            return Ok(data_render::SeriesLayers::empty());
        };
        // The colour map's group (`ensure_value_map_scratch`), or the
        // neutral one under a single colour.
        let color_map = match self.value_map_cache.get(cfg.series_id.as_str()) {
            Some(scratch) => &scratch.buffers,
            None => self.neutral_point_value_map_buffers,
        };
        let indexed = polygon_indexed(&self.pool, cfg);
        let data_render::polygon::PolygonBindGroups {
            bind_group: polygon_bg,
            build_bind_group,
            charge,
        } = data_render::polygon::create_polygon_bind_group(
            &self.gpu_ledger,
            &self.device,
            self.polygon_bgl,
            self.polygon_index_bgl,
            column_buffer,
            &params,
            color_map,
            indexed,
        )?;
        // The edge index in this draw's pixel frame, written before the
        // draw reads it: the transform uniform this prepare wrote is the
        // one the draw reads.
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("figgy polygon index"),
            });
        let recorded = !indexed || {
            let index = pipelines
                .polygon_index
                .as_ref()
                .ok_or(FiggyError::internal(
                    "prepare ensured the polygon index pipelines",
                ))?;
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("figgy polygon index"),
                timestamp_writes: None,
            });
            data_render::polygon::record_polygon_index(
                &mut pass,
                index,
                &view.transform_bg,
                &build_bind_group,
                params.color[2],
                self.caps.max_compute_workgroups_per_dimension,
            )
        };
        if !recorded {
            // 2^32 vertices make 2^21 workgroups of chunks: a grid of
            // 65,535 by 33 covers them on any adapter.
            return Err(FiggyError::internal(
                "the polygon index grid covers every vertex count",
            ));
        }
        if indexed {
            self.queue.submit([encoder.finish()]);
        }
        let pipeline = |pass: data_render::polygon::PolygonPass| {
            pipelines.polygon[pass.slot(indexed)]
                .as_ref()
                .ok_or(FiggyError::internal(
                    "prepare ensured the polygon pipelines",
                ))
        };
        let polygons = params.bases[3];
        // A fish series' selection names a clone, drawn as its bands
        // (#674): the times less one per clone.
        let fish = cfg.render_type.fish().is_some();
        let (selectable, per, fill, highlight) = if fish {
            (
                params.color[2],
                params.bases[2].saturating_sub(1),
                data_render::polygon::PolygonPass::FishFill,
                data_render::polygon::PolygonPass::FishSelection,
            )
        } else {
            (
                polygons,
                1,
                data_render::polygon::PolygonPass::Fill,
                data_render::polygon::PolygonPass::Selection,
            )
        };
        let mut selected_fields = Vec::new();
        let selections = chart_config
            .picked_data
            .as_ref()
            .filter(|config| config.visible && !config.refs.is_empty());
        if let Some(selection_cfg) = selections {
            for picked in &selection_cfg.refs {
                let PickedDataRef::Polygon { polygon_index, .. } = picked else {
                    continue;
                };
                let Ok(index) = u32::try_from(*polygon_index) else {
                    continue;
                };
                if !picked_data_ref_matches_series(cfg, picked) || index >= selectable {
                    continue;
                }
                let mut selection =
                    data_render::DataSelectionGpu::from_color(selection_cfg.highlight_color);
                selection.metrics[0] =
                    selection_cfg.outline_width_px.max(0.0) * series.style.display_scale;
                selection.indices = [data_render::DATA_SELECTION_KIND_POLYGON, index, 0, 0];
                let (selection_bg, selection_charge) =
                    data_render::create_data_selection_bind_group(
                        &self.gpu_ledger,
                        &self.device,
                        self.data_selection_bgl,
                        &selection,
                    )?;
                selected_fields.push(data_render::ColumnFieldSelectionLayer {
                    pipeline: pipeline(highlight)?,
                    transform_bg: &view.transform_bg,
                    selection_bg,
                    selection_charge,
                    field_bg: polygon_bg.clone(),
                    charge: charge.clone(),
                    drawable: true,
                    vertices: data_render::polygon::POLYGON_VERTICES,
                    instances: index * per..(index + 1) * per,
                    emit_cell: None,
                });
            }
        }
        // The polygons a row set highlights (#651): one instanced draw of
        // the selection entry, instance `i` outlining polygon `rows[i]`
        // (`polygon.wgsl`), read in place from the pool, under the picked
        // polygons. A fish series' rows are clones, each drawn as its
        // bands (`fish.wgsl::fish_selection_band`).
        if let Some((base, count, visual)) =
            self.series_highlight_lanes(chart_config, series, &mut lookup)?
        {
            let mut selection = data_render::DataSelectionGpu::from_color(visual.color);
            selection.metrics[0] = visual.width_px.max(0.0)
                * if chart_config.picked_data.is_some() {
                    series.style.display_scale
                } else {
                    1.0
                };
            selection.indices = [data_render::DATA_SELECTION_KIND_POLYGON_ROWS, base, 0, 0];
            let (selection_bg, selection_charge) = data_render::create_data_selection_bind_group(
                &self.gpu_ledger,
                &self.device,
                self.data_selection_bgl,
                &selection,
            )?;
            selected_fields.insert(
                0,
                data_render::ColumnFieldSelectionLayer {
                    pipeline: pipeline(highlight)?,
                    transform_bg: &view.transform_bg,
                    selection_bg,
                    selection_charge,
                    field_bg: polygon_bg.clone(),
                    charge: charge.clone(),
                    drawable: true,
                    vertices: data_render::polygon::POLYGON_VERTICES,
                    instances: 0..count.saturating_mul(per),
                    emit_cell: None,
                },
            );
        }
        Ok(data_render::SeriesLayers {
            polygon: Some(data_render::polygon::ColumnPolygonLayer {
                pipeline: pipeline(fill)?,
                transform_bg: &view.transform_bg,
                polygon_bg,
                charge: std::borrow::Cow::Owned(charge),
                polygons,
            }),
            selected_fields,
            ..data_render::SeriesLayers::empty()
        })
    }
}

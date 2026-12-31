//! Series layer building: build_series_layers and its per-kind arms.

#[cfg(feature = "bar")]
mod bars;
mod cartoon;
mod extras;
mod field;
mod lines;
mod markers;
pub(in crate::renderer) use markers::{genomic_group0, genomic_segments};
mod molecule;
mod polygon;
pub(in crate::renderer) use polygon::{polygon_indexed, polygon_params};
mod surface;
mod vector;

use super::*;

/// The region params a ternary series' draw and its pick scan over: every
/// column's f32 lane and the rows all three columns hold.
fn ternary_region_params(
    series_id: &str,
    color_premul: [f32; 4],
    x: ColumnHandle,
    y: ColumnHandle,
    c: ColumnHandle,
) -> Result<data_render::ternary_region::TernaryRegionParamsGpu> {
    let invalid = |reason: crate::RuleKind| FiggyError::InvalidSeriesConfig {
        series_id: series_id.to_owned(),
        kind: reason,
    };
    let lane = |handle: ColumnHandle| -> Result<u32> {
        if !handle.offset.is_multiple_of(4) {
            return Err(invalid(crate::RuleKind::RegionColumnAlignment));
        }
        u32::try_from(handle.offset / 4)
            .map_err(|_| invalid(crate::RuleKind::RegionColumnLaneOverflow))
    };
    let count = x.len_values.min(y.len_values).min(c.len_values);
    Ok(data_render::ternary_region::TernaryRegionParamsGpu {
        color_premul,
        x_base: lane(x)?,
        y_base: lane(y)?,
        c_base: lane(c)?,
        count: u32::try_from(count).map_err(|_| invalid(crate::RuleKind::RegionRowsOverflow))?,
    })
}

fn ring_scan_too_large(series_id: &str) -> FiggyError {
    FiggyError::InvalidSeriesConfig {
        series_id: series_id.to_owned(),
        kind: crate::RuleKind::RegionDispatchGrid,
    }
}

/// The vertices of one precise line strip instance: the planar and the 3D
/// line entries both draw a segment as a four-vertex strip.
const PRECISE_LINE_VERTICES: u32 = 4;

/// The style set resolved into per-primitive picks once. `stars` is the
/// constellation's arc-driven indirect star pass over the same polyline.
#[derive(Clone, Copy)]
struct LinePick<'p> {
    pipeline: LaneRef<'p>,
    verts: u32,
    texture_bg: Option<&'p wgpu::BindGroup>,
}
#[derive(Clone, Copy)]
struct StarsPick<'p> {
    pipeline: &'p wgpu::RenderPipeline,
    texture_bg: &'p wgpu::BindGroup,
}
#[derive(Clone, Copy)]
struct ScatterPick<'p> {
    pipeline: LaneRef<'p>,
    texture_bg: Option<&'p wgpu::BindGroup>,
}

/// The picks every series of one panel draws with: the line, star, scatter,
/// error-bar and stem pipelines of the panel's draw style.
#[derive(Clone, Copy)]
struct StylePicks<'p> {
    line: Option<LinePick<'p>>,
    stars: Option<StarsPick<'p>>,
    scatter: Option<ScatterPick<'p>>,
    errorbar: Option<LaneRef<'p>>,
    stem: Option<LaneRef<'p>>,
}

/// One series' inputs to the family builders: the panel's view, config,
/// pipelines and products, and the series' own columns and primitives.
#[derive(Clone, Copy)]
struct SeriesInputs<'a, 's> {
    view: &'a ChartView,
    chart_config: &'a Config,
    series_specs: &'s [Series<'a>],
    /// The chart the panel was split from, for its bar slots (#770).
    #[cfg_attr(not(feature = "bar"), allow(dead_code))]
    bar_slots: BarSlotScope<'a>,
    pipelines: &'a TargetPipelines,
    products: PreparedSeriesProducts<'a>,
    styled: Option<&'a StyleSet>,
    column_buffer: &'a wgpu::Buffer,
    phase: Option<streaming_runtime::StreamDrawPhase>,
    picks: StylePicks<'a>,
    camera_3d: Option<&'s data_render::surface_mesh::View3dGpu>,
    idx: usize,
    series: Series<'a>,
    cfg: &'a SeriesConfig,
    rt: &'a DataRenderType,
    constellation_only: bool,
    primitives: EffectiveSeriesPrimitives,
    x_h: ColumnHandle,
    y_h: ColumnHandle,
    z_3d: Option<ColumnHandle>,
    /// The transforms of a series drawn beside its data (#903); `None` for a
    /// series at its data, which binds the panel's.
    shift: Option<&'a super::frame::SeriesTransform>,
}

impl<'a> SeriesInputs<'a, '_> {
    /// The group 0 this series' 2D layers bind: its own moved transform
    /// when it is drawn beside its data (#903), else the panel's; the
    /// genomic one (beside the panel's start table, #645) for a layer on a
    /// genomic axis.
    fn group0(&self, genomic: bool) -> Result<&'a wgpu::BindGroup> {
        series_group0(self.view, self.chart_config, self.shift, genomic)
    }

    /// The group 0 a dimmed series' highlighted rows draw again with
    /// (#1040): its moved transform without the fade when it is moved,
    /// else the panel's.
    #[cfg_attr(not(feature = "bar"), allow(dead_code))]
    fn lit_group0(&self, genomic: bool) -> Result<&'a wgpu::BindGroup> {
        let lit = self.shift.and_then(|shift| shift.lit.as_deref());
        series_group0(self.view, self.chart_config, lit, genomic)
    }
}

/// [`SeriesInputs::group0`] from its parts, for the selection layers too.
pub(in crate::renderer) fn series_group0<'a>(
    view: &'a ChartView,
    chart_config: &Config,
    shift: Option<&'a super::frame::SeriesTransform>,
    genomic: bool,
) -> Result<&'a wgpu::BindGroup> {
    match (shift, genomic) {
        (None, false) => Ok(&view.transform_bg),
        (None, true) => genomic_group0(view, chart_config),
        (Some(shift), false) => Ok(&shift.base.bind_group),
        (Some(shift), true) => {
            // The panel's start table must be this chart's, as for an
            // unmoved series.
            genomic_group0(view, chart_config)?;
            shift
                .base
                .genomic_bind_group
                .as_ref()
                .ok_or(FiggyError::internal(
                    "a moved series on a genomic panel has its genomic group 0",
                ))
        }
    }
}

/// The field family's layers of one series.
struct FieldLayers<'a> {
    field: Option<data_render::ColumnFieldLayer<'a>>,
    mesh: Option<data_render::tri_mesh::ColumnTriMeshLayer<'a>>,
    mesh_contour: Option<data_render::tri_mesh::ColumnTriMeshLayer<'a>>,
    surface: Option<data_render::surface_mesh::ColumnSurfaceLayer<'a>>,
    selected_surface: Option<data_render::surface_mesh::ColumnSurfaceLayer<'a>>,
    /// The patches of the rows a row set highlights (#651).
    highlighted_surface: Option<data_render::surface_mesh::ColumnSurfaceLayer<'a>>,
    floor: Option<data_render::surface_mesh::ColumnSurfaceLayer<'a>>,
    contour: Option<data_render::ColumnContourLayer<'a>>,
}

/// A box plot series' violins and raw points.
#[cfg(feature = "bar")]
type BoxExtraLayers<'a> = (
    Option<data_render::ColumnCategoryBarLayer<'a>>,
    Option<data_render::ColumnCategoryBarLayer<'a>>,
);

impl PrepareContext<'_> {
    pub(in crate::renderer) fn build_series_layers<'a>(
        &'a self,
        view: &'a ChartView,
        chart_config: &'a Config,
        series_specs: &[Series<'a>],
        bar_slots: BarSlotScope<'a>,
        pipelines: &'a TargetPipelines,
        products: PreparedSeriesProducts<'a>,
        styled: Option<&'a StyleSet>,
        series_transforms: &'a [Option<Arc<super::frame::SeriesTransform>>],
    ) -> Result<(Vec<data_render::SeriesLayers<'a>>, HashMap<ColumnId, u64>)> {
        let pool = &self.pool;
        let mut column_sources = HashMap::new();
        let mut lookup = |id: &str| -> Result<ColumnHandle> {
            let handle = pool
                .handle_for(id)
                .ok_or_else(|| FiggyError::UnknownColumn { id: id.into() })?;
            let allocation_epoch = pool
                .allocation_epoch(id)
                .ok_or_else(|| FiggyError::UnknownColumn { id: id.into() })?;
            column_sources.entry(id.into()).or_insert(allocation_epoch);
            Ok(handle)
        };

        let layers = self.build_series_layers_with_columns(
            view,
            chart_config,
            series_specs,
            bar_slots,
            pipelines,
            products,
            styled,
            pool.buffer(),
            &mut lookup,
            None,
            series_transforms,
        )?;
        Ok((layers, column_sources))
    }

    /// Column locations and their lifetime authority are resolved by the caller;
    /// geometry and style interpretation remain shared with resident rendering.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::renderer) fn build_series_layers_with_columns<'a>(
        &'a self,
        view: &'a ChartView,
        chart_config: &'a Config,
        series_specs: &[Series<'a>],
        bar_slots: BarSlotScope<'a>,
        pipelines: &'a TargetPipelines,
        products: PreparedSeriesProducts<'a>,
        styled: Option<&'a StyleSet>,
        column_buffer: &'a wgpu::Buffer,
        mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
        phase: Option<streaming_runtime::StreamDrawPhase>,
        series_transforms: &'a [Option<Arc<super::frame::SeriesTransform>>],
    ) -> Result<Vec<data_render::SeriesLayers<'a>>> {
        // The stem pipeline (#206) per draw style: the precise and sketch
        // stem entries, a Milkyway jet (its `vs_jet` stem branch), none
        // under Constellation, which drops a stem series.
        let lane = |pairs, variants| LaneRef { pairs, variants };
        let stem_pipe = match styled {
            None => pipelines.precise_lanes(PrecisePipeline::ErrorbarStem),
            Some(StyleSet::Sketch { stem, lanes, .. }) => {
                Some(lane(stem, &lanes[SketchMember::Stem as usize]))
            }
            Some(StyleSet::Milkyway(c)) => Some(lane(&c.jets, &c.lanes[2])),
            Some(StyleSet::Constellation(_)) => None,
        };
        let (line_pick, stars_pick, scatter_pick, errorbar_pipe) = match styled {
            None => (
                pipelines
                    .precise_lanes(PrecisePipeline::Line)
                    .map(|pipeline| LinePick {
                        pipeline,
                        verts: PRECISE_LINE_VERTICES,
                        texture_bg: None,
                    }),
                None,
                pipelines
                    .precise_lanes(PrecisePipeline::Scatter)
                    .map(|pipeline| ScatterPick {
                        pipeline,
                        texture_bg: None,
                    }),
                pipelines.precise_lanes(PrecisePipeline::Errorbar),
            ),
            Some(StyleSet::Sketch {
                line,
                scatter,
                errorbar,
                line_verts,
                lanes,
                ..
            }) => (
                Some(LinePick {
                    pipeline: lane(line, &lanes[SketchMember::Line as usize]),
                    verts: *line_verts,
                    texture_bg: None,
                }),
                None,
                Some(ScatterPick {
                    pipeline: lane(scatter, &lanes[SketchMember::Scatter as usize]),
                    texture_bg: None,
                }),
                Some(lane(errorbar, &lanes[SketchMember::Errorbar as usize])),
            ),
            // Milkyway: line = ribbon + star pass, scatter = ringed
            // planets (premultiplied — they occlude the star field),
            // errorbar = bipolar jets with terminal shock knots.
            Some(StyleSet::Milkyway(c)) => (
                Some(LinePick {
                    pipeline: lane(&c.ribbon, &c.lanes[0]),
                    verts: data_render::MILKYWAY_RIBBON_VERTICES,
                    texture_bg: Some(&c.star_tex_bg),
                }),
                Some(StarsPick {
                    pipeline: &c.stars,
                    texture_bg: &c.star_tex_bg,
                }),
                Some(ScatterPick {
                    pipeline: lane(&c.planets, &c.lanes[1]),
                    texture_bg: Some(&c.star_tex_bg),
                }),
                Some(lane(&c.jets, &c.lanes[2])),
            ),
            // Constellation: only ScatterLine is supported. The line is the
            // regular columnar stroke with style-level alpha; the scatter
            // layer renders PSF stars at the data points.
            Some(StyleSet::Constellation(c)) => (
                Some(LinePick {
                    pipeline: lane(&c.line, &c.lanes[0]),
                    verts: 4,
                    texture_bg: None,
                }),
                None,
                Some(ScatterPick {
                    pipeline: lane(&c.stars, &c.lanes[1]),
                    texture_bg: Some(&c.star_tex_bg),
                }),
                None,
            ),
        };
        let picks = StylePicks {
            line: line_pick,
            stars: stars_pick,
            scatter: scatter_pick,
            errorbar: errorbar_pipe,
            stem: stem_pipe,
        };

        // A 3D chart's camera for this panel (#132): the scatter and line
        // series with a height column draw through the 3D entries with it.
        let camera_3d = chart_config.view_3d().and_then(|_| {
            let panel = view.panel_rect;
            let target = (
                (f64::from(panel.x), f64::from(panel.y)),
                (f64::from(panel.width), f64::from(panel.height)),
            );
            data_render::surface_mesh::view3d_gpu(chart_config, target, target)
        });
        let mut out = Vec::with_capacity(series_specs.len());
        for (idx, series) in series_specs.iter().enumerate() {
            let cfg = series.config;
            // The series' own transform when it is moved (#903) or dimmed
            // (#1040).
            let shift = series_transforms.get(idx).and_then(Option::as_deref);
            let rt = &cfg.render_type;
            let constellation_only = matches!(styled, Some(StyleSet::Constellation(_)));
            let primitives = effective_series_primitives(&chart_config.draw_style, rt);
            // A DataLess series (energy levels, a Feynman diagram) reads no
            // column: its only layer is the CPU raster this prepare resolved
            // (#203, #234). A streamed phase never draws one (rule 8).
            if cfg.is_dataless() {
                let energy_levels = products
                    .contours
                    .get(idx)
                    .and_then(|series| series.energy_levels.as_ref())
                    .filter(|_| phase.is_none())
                    .map(|raster| data_render::AxisLayer {
                        pipeline: &pipelines.axis,
                        bind_group: &raster.layer.bind_group,
                    });
                out.push(data_render::SeriesLayers {
                    energy_levels,
                    ..data_render::SeriesLayers::empty()
                });
                continue;
            }
            // A tree reads its tree column and distance column through its
            // own group 3 (#646): no generic handle is looked up, and it
            // draws nothing but its own layer. Resident and precise only.
            if let Some(tree) = tree_series(rt) {
                let layer = if primitives.tree && phase.is_none() {
                    self.tree_layer(
                        series_group0(view, chart_config, shift, false)?,
                        chart_config,
                        pipelines,
                        column_buffer,
                        *series,
                        tree,
                        &mut lookup,
                    )?
                } else {
                    None
                };
                out.push(data_render::SeriesLayers {
                    tree: layer,
                    ..data_render::SeriesLayers::empty()
                });
                continue;
            }
            // Range links read no column (#357): they route from their
            // bars' group 3, so the generic handles are the bars' own. Bars
            // left out of this pass (their pipelines still compiling, #299)
            // leave the links nothing to route: they draw nothing until the
            // bars draw too (#406).
            let columns = match rt.range_links() {
                Some(links) => match series_specs
                    .iter()
                    .find(|s| s.config.series_id == links.bars)
                {
                    Some(bars) => bars.config,
                    None => {
                        out.push(data_render::SeriesLayers::empty());
                        continue;
                    }
                },
                None => cfg,
            };
            // A polygon series' x column is its ragged vertex column
            // (#650): its layers read the pool through their own group.
            // A fish series draws through the same layers (#674).
            if rt.polygons().is_some() || rt.fish().is_some() {
                if !primitives.polygon {
                    out.push(data_render::SeriesLayers::empty());
                    continue;
                }
                out.push(self.polygon_layers(
                    view,
                    series_group0(view, chart_config, shift, false)?,
                    chart_config,
                    series,
                    pipelines,
                    column_buffer,
                    phase,
                    &mut lookup,
                )?);
                continue;
            }
            // A ribbon names no x or y column (#649): its columns are its
            // ends', read by its own group 3; the generic handles are its
            // source start's.
            // A flow series (#678) names no end column: its flow record's.
            let flow_record = rt
                .ribbon()
                .and_then(|ribbon| ribbon.flow.as_ref())
                .and_then(|flow| self.pool.flow(&flow.column))
                .map(|flow| &flow.slot().record);
            let (x_id, y_id) = match (rt.ribbon(), flow_record) {
                (Some(_), Some(record)) => (record, record),
                (Some(ribbon), None) => (&ribbon.source.start, &ribbon.source.start),
                (None, _) => (&columns.x_column, &columns.y_column),
            };
            // A dense tile matrix names no index column (#648): its layer
            // reads its own columns, so the generic handles are its first
            // value column's.
            let tile_column = rt
                .tile_matrix()
                .filter(|_| cfg!(feature = "tile_matrix"))
                .and_then(|tiles| {
                    [columns.x_column.as_str()]
                        .into_iter()
                        .chain(tiles.extra_columns())
                        .find(|id| !id.is_empty())
                });
            let x_h = match lookup(tile_column.unwrap_or(x_id)) {
                // A monotonic series before its group's first full call has
                // no envelope columns: it draws nothing (#271).
                Err(FiggyError::UnknownColumn { .. }) if cfg.monotonic().is_some() => {
                    out.push(data_render::SeriesLayers::empty());
                    continue;
                }
                other => other?,
            };
            // The height column of a scatter or line series on a 3D chart
            // (#132), and its camera group: the surface layout for the
            // precise entries, the combined value map and camera layout for
            // the mapped markers and their ring.
            // A point vector names its height too (#211): its arrows and its
            // picked anchor's ring draw through the camera.
            let z_3d = match (camera_3d.as_ref(), cfg.z_column.as_deref()) {
                (Some(_), Some(z))
                    if (primitives.line || primitives.scatter || primitives.vector)
                        && phase.is_none() =>
                {
                    Some(lookup(z)?)
                }
                _ => None,
            };
            // A box plot's `y_column` is its record, not a column: its
            // member columns are looked up with its params below.
            let y_h = if rt.box_plot().is_some()
                || (tile_column.is_some() && columns.y_column.is_empty())
            {
                x_h
            } else {
                lookup(y_id)?
            };
            // A radar polygon has one vertex per category: its columns are
            // data, so their lengths are checked here against the pool.
            if rt.radar().is_some() {
                radar_columns_fit(chart_config, cfg, x_h.len_values, y_h.len_values)?;
            }

            let s = SeriesInputs {
                view,
                chart_config,
                series_specs,
                bar_slots,
                pipelines,
                products,
                styled,
                column_buffer,
                phase,
                picks,
                camera_3d: camera_3d.as_ref(),
                idx,
                series: *series,
                cfg,
                rt,
                constellation_only,
                primitives,
                x_h,
                y_h,
                z_3d,
                shift,
            };
            let FieldLayers {
                field,
                mesh,
                mesh_contour,
                surface,
                selected_surface,
                highlighted_surface,
                floor,
                contour,
            } = self.field_layers(&s)?;
            let vector = self.vector_layer(&s, &mut lookup)?;
            let (molecule, picked_molecule) = self.molecule_layers(&s)?;
            let (cartoon, picked_cartoon) = self.cartoon_layers(&s)?;
            // Without the `bar` feature no series is a bar kind (#620).
            #[cfg(feature = "bar")]
            let category_bars = self.category_bar_layer(&s, &mut lookup)?;
            #[cfg(feature = "bar")]
            let (violin, box_points) = self.box_extra_layers(&s, &mut lookup)?;
            #[cfg(feature = "bar")]
            let bar = self.bar_layer(&s)?;
            #[cfg(not(feature = "bar"))]
            let (category_bars, violin, box_points, bar) = (None, None, None, None);
            let line = self.line_layer(&s, &mut lookup)?;
            let area = self.area_layer(&s, line.is_some(), &mut lookup)?;
            let region = self.region_layer(&s, &mut lookup)?;
            let line_extra = self.line_extra_layer(&s, line.is_some())?;
            let scatter = self.scatter_layer(&s, &mut lookup)?;
            let errorbar = self.errorbar_layer(&s, &mut lookup)?;
            let stem = self.stem_layer(&s)?;
            let selection_prepare::SelectionLayers {
                picked,
                selected_bars,
                selected_fields,
            } = self.selection_layers(
                &s,
                bar.as_ref(),
                category_bars.as_ref(),
                violin.as_ref(),
                box_points.as_ref(),
                &mut lookup,
            )?;
            let value_labels = self.value_label_layer(&s, category_bars.as_ref(), &mut lookup)?;
            let parallel = self.parallel_layer(&s, &mut lookup)?;
            // A 3D series' line and markers draw with the surfaces, not
            // among the flat bodies.
            let (line, line_3d) = match z_3d {
                Some(_) => (None, line),
                None => (line, None),
            };
            let (scatter, scatter_3d) = match z_3d {
                Some(_) => (None, scatter),
                None => (scatter, None),
            };
            let (vector, vector_3d) = match &vector {
                Some(layer) if layer.view3d.is_some() => (None, vector),
                _ => (vector, None),
            };
            out.push(data_render::SeriesLayers {
                area,
                field,
                mesh,
                mesh_contour,
                polygon: None,
                bar,
                violin,
                category_bars,
                box_points,
                contour,
                vector,
                errorbar,
                stem,
                line,
                parallel,
                tree: None,
                line_extra,
                scatter,
                line_3d,
                scatter_3d,
                vector_3d,
                molecule,
                picked_molecule,
                cartoon,
                picked_cartoon,
                selected_bars,
                selected_fields,
                picked,
                value_labels,
                energy_levels: None,
                surface,
                selected_surface,
                highlighted_surface,
                floor,
                region,
            });
        }
        Ok(out)
    }

    /// The panel camera's group 3 for a 3D series: the surface layout for
    /// the precise entries, the combined value map and camera layout for the
    /// mapped markers and their ring.
    fn camera_binding(
        &self,
        s: &SeriesInputs<'_, '_>,
        mapped: bool,
    ) -> Result<data_render::surface_mesh::View3dBinding> {
        data_render::surface_mesh::create_view3d_binding(
            &self.gpu_ledger,
            &self.device,
            if mapped {
                self.view3d_value_map_bgl
            } else {
                self.surface_bgl
            },
            s.camera_3d
                .ok_or(FiggyError::internal("a 3D series has its panel's camera"))?,
            s.series.style.display_scale,
            0,
            self.scatter_value_map_buffers(s.cfg, mapped),
        )
    }
}

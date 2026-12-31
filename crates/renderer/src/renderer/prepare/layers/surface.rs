//! 3D surface and floor layers of heatmaps, meshes and contours.

use super::*;

impl PrepareContext<'_> {
    /// Convert one panel's `Series` list into `SeriesLayers` ready for
    /// drawing. The `config.render_type` enum variant decides which of
    /// line/scatter/errorbar each series needs; column ids are resolved to
    /// handles via the pool. `prepared` supplies prepare-time arc and star
    /// products without a live `arc_cache` read. `styled` is the panel's
    /// resolved [`StyleSet`] — it selects the stylized pipeline variants
    /// (and the line strip's vertex count); `None` (precise mode, or the
    /// theoretically-impossible cache miss) selects the precise pipelines.
    /// Everything else is identical between the modes.
    /// The surface of one heatmap on a 3D chart and, when the chart's
    /// selection names one of its cells, that sample's patch: the field's
    /// group 2 snapshot under the surface pipelines, with the camera of the
    /// panel and the surface's look as group 3.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::renderer) fn surface_layers<'a>(
        &'a self,
        view: &'a ChartView,
        group0: &'a wgpu::BindGroup,
        chart_config: &'a Config,
        series: &Series<'a>,
        pipelines: &'a TargetPipelines,
        scratch: &FieldScratch,
        index: usize,
    ) -> Result<SurfaceLayers<'a>> {
        use data_render::surface_mesh::{self as mesh, SurfacePass};
        let cfg = series.config;
        let panel = view.panel_rect;
        let target = (
            (f64::from(panel.x), f64::from(panel.y)),
            (f64::from(panel.width), f64::from(panel.height)),
        );
        let (Some(camera), Some(pipeline)) = (
            mesh::view3d_gpu(chart_config, target, target),
            pipelines.surface[SurfacePass::Draw as usize].as_ref(),
        ) else {
            return Ok((None, None, None));
        };
        let params = &scratch.signature.params;
        let columns_are_y = params.flags & data_render::FIELD_FLAG_COLUMNS_ARE_Y != 0;
        let (along, across) = if columns_are_y {
            (params.rows, params.cols)
        } else {
            (params.cols, params.rows)
        };
        let quads = if scratch.drawable {
            mesh::surface_quad_count(along, across)
        } else {
            0
        };
        let style = cfg.render_type.surface_style();
        let color_base = params.cols;
        let scale = series.style.display_scale;
        let pick_id = u32::try_from(index)
            .unwrap_or(u32::MAX - 1)
            .saturating_add(1);
        let look = mesh::surface_params_gpu(style, color_base, scale, None, pick_id);
        let (surface_bg, surface_charge) = mesh::create_surface_bind_group(
            &self.gpu_ledger,
            &self.device,
            &self.surface_bgl,
            &camera,
            &look,
        )?;
        let surface = mesh::ColumnSurfaceLayer {
            pipeline,
            transform_bg: group0,
            style_bg: scratch.style_bg.clone(),
            field_bg: scratch.field_bg.clone(),
            surface_bg,
            vertices: mesh::SURFACE_QUAD_VERTICES,
            instances: quads,
            charge: std::borrow::Cow::Owned(Arc::clone(&scratch.charge)),
            surface_charge: std::borrow::Cow::Owned(surface_charge),
        };
        // The picked sample: the chart's matrix cell of this series, in
        // canonical x / y order, as the shader's constituent column and row.
        let picked = chart_config
            .picked_data
            .as_ref()
            .filter(|selection| selection.visible)
            .and_then(|selection| {
                selection.refs.iter().find_map(|picked| match picked {
                    PickedDataRef::MatrixCell {
                        series_id,
                        x_index,
                        y_index,
                        ..
                    } if *series_id == cfg.series_id => Some((selection, *x_index, *y_index)),
                    _ => None,
                })
            });
        let selected = match (
            picked,
            pipelines.surface[SurfacePass::Selected as usize].as_ref(),
        ) {
            (Some((selection, x, y)), Some(pipeline)) if quads > 0 => {
                let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y)) else {
                    return Ok((Some(surface), None, None));
                };
                let (c, r) = if columns_are_y { (y, x) } else { (x, y) };
                let look =
                    mesh::surface_params_gpu(style, color_base, scale, Some((c, r)), pick_id);
                let (surface_bg, surface_charge) = mesh::create_surface_bind_group(
                    &self.gpu_ledger,
                    &self.device,
                    &self.surface_bgl,
                    &camera,
                    &look,
                )?;
                let highlight = data_render::create_style_uniform_buffer(
                    &self.device,
                    &PrimitiveStyle::from_color(selection.highlight_color),
                );
                let style_bg =
                    data_render::create_style_bind_group(&self.device, &self.style_bgl, &highlight);
                Some(mesh::ColumnSurfaceLayer {
                    pipeline,
                    transform_bg: &view.transform_bg,
                    style_bg,
                    field_bg: scratch.field_bg.clone(),
                    surface_bg,
                    vertices: mesh::SURFACE_QUAD_VERTICES,
                    instances: mesh::SURFACE_SELECTED_INSTANCES,
                    charge: std::borrow::Cow::Owned(Arc::clone(&scratch.charge)),
                    surface_charge: std::borrow::Cow::Owned(surface_charge),
                })
            }
            _ => None,
        };
        let highlighted = match pipelines.surface[SurfacePass::Selected as usize].as_ref() {
            Some(pipeline) if quads > 0 => {
                let x_cells = super::super::registry::matrix_x_cells(cfg, |id| {
                    self.pool.handle_for(id).map_or(0, |h| h.len_values)
                });
                self.surface_highlight_layer(
                    view,
                    chart_config,
                    cfg,
                    pipeline,
                    scratch,
                    (&camera, &look),
                    (
                        mesh::SURFACE_QUAD_VERTICES,
                        mesh::SURFACE_SELECTED_INSTANCES,
                    ),
                    u32::try_from(x_cells).unwrap_or(u32::MAX),
                )?
            }
            _ => None,
        };
        Ok((Some(surface), selected, highlighted))
    }

    /// A triangle mesh on a 3D chart (#210): its triangles as a surface
    /// under the mesh surface pipelines, the one group 2 its flat draw
    /// resolves (`ensure_mesh_scratches`, with the height column as the
    /// table's third entry), with the panel camera and the mesh's look as
    /// group 3; and, when the chart's selection names one of its triangles,
    /// that triangle as the picked patch.
    pub(in crate::renderer) fn mesh_surface_layers<'a>(
        &'a self,
        view: &'a ChartView,
        group0: &'a wgpu::BindGroup,
        chart_config: &'a Config,
        series: &Series<'a>,
        pipelines: &'a TargetPipelines,
        scratch: &FieldScratch,
        index: usize,
    ) -> Result<SurfaceLayers<'a>> {
        use data_render::surface_mesh::{self as mesh, SurfacePass};
        use data_render::tri_mesh::TRI_MESH_VERTICES;
        let cfg = series.config;
        let panel = view.panel_rect;
        let target = (
            (f64::from(panel.x), f64::from(panel.y)),
            (f64::from(panel.width), f64::from(panel.height)),
        );
        let (Some(camera), Some(pipeline)) = (
            mesh::view3d_gpu(chart_config, target, target),
            pipelines.tri_surface[SurfacePass::Draw as usize].as_ref(),
        ) else {
            return Ok((None, None, None));
        };
        let triangles = if scratch.drawable {
            scratch.signature.params.rows
        } else {
            0
        };
        let style = cfg.render_type.tri_mesh().and_then(|m| m.surface.as_ref());
        let scale = series.style.display_scale;
        let pick_id = u32::try_from(index)
            .unwrap_or(u32::MAX - 1)
            .saturating_add(1);
        let look = mesh::surface_params_gpu(style, 0, scale, None, pick_id);
        let (surface_bg, surface_charge) = mesh::create_surface_bind_group(
            &self.gpu_ledger,
            &self.device,
            &self.surface_bgl,
            &camera,
            &look,
        )?;
        let surface = mesh::ColumnSurfaceLayer {
            pipeline,
            transform_bg: group0,
            style_bg: scratch.style_bg.clone(),
            field_bg: scratch.field_bg.clone(),
            surface_bg,
            vertices: TRI_MESH_VERTICES,
            instances: triangles,
            charge: std::borrow::Cow::Owned(Arc::clone(&scratch.charge)),
            surface_charge: std::borrow::Cow::Owned(surface_charge),
        };
        // The picked triangle of this series.
        let picked = chart_config
            .picked_data
            .as_ref()
            .filter(|selection| selection.visible)
            .and_then(|selection| {
                selection.refs.iter().find_map(|picked| match picked {
                    PickedDataRef::MeshTriangle {
                        series_id,
                        triangle_index,
                        ..
                    } if *series_id == cfg.series_id => Some((selection, *triangle_index)),
                    _ => None,
                })
            });
        let selected = match (
            picked,
            pipelines.tri_surface[SurfacePass::Selected as usize].as_ref(),
        ) {
            (Some((selection, triangle)), Some(pipeline)) if triangles > 0 => {
                let Ok(triangle) = u32::try_from(triangle) else {
                    return Ok((Some(surface), None, None));
                };
                if triangle >= triangles {
                    return Ok((Some(surface), None, None));
                }
                let look = mesh::surface_params_gpu(style, 0, scale, Some((triangle, 0)), pick_id);
                let (surface_bg, surface_charge) = mesh::create_surface_bind_group(
                    &self.gpu_ledger,
                    &self.device,
                    &self.surface_bgl,
                    &camera,
                    &look,
                )?;
                let highlight = data_render::create_style_uniform_buffer(
                    &self.device,
                    &PrimitiveStyle::from_color(selection.highlight_color),
                );
                let style_bg =
                    data_render::create_style_bind_group(&self.device, &self.style_bgl, &highlight);
                Some(mesh::ColumnSurfaceLayer {
                    pipeline,
                    transform_bg: &view.transform_bg,
                    style_bg,
                    field_bg: scratch.field_bg.clone(),
                    surface_bg,
                    vertices: TRI_MESH_VERTICES,
                    instances: 1,
                    charge: std::borrow::Cow::Owned(Arc::clone(&scratch.charge)),
                    surface_charge: std::borrow::Cow::Owned(surface_charge),
                })
            }
            _ => None,
        };
        let highlighted = match pipelines.tri_surface[SurfacePass::Selected as usize].as_ref() {
            Some(pipeline) if triangles > 0 => self.surface_highlight_layer(
                view,
                chart_config,
                cfg,
                pipeline,
                scratch,
                (&camera, &look),
                (TRI_MESH_VERTICES, 1),
                0,
            )?,
            _ => None,
        };
        Ok((Some(surface), selected, highlighted))
    }

    /// The patches of the rows a surface's row set highlights (#651): one
    /// draw through the picked patch's entry, `per_row` instances a row,
    /// its style marked `SELECTION_ROWS_SHAPE` with the set's lane base and
    /// `x_cells` (`surface_selected_vertex`). `look` is the surface's own
    /// look, with no picked sample.
    #[allow(clippy::too_many_arguments)]
    fn surface_highlight_layer<'a>(
        &'a self,
        view: &'a ChartView,
        chart_config: &Config,
        cfg: &SeriesConfig,
        pipeline: &'a wgpu::RenderPipeline,
        scratch: &FieldScratch,
        (camera, look): (
            &data_render::surface_mesh::View3dGpu,
            &data_render::surface_mesh::SurfaceParamsGpu,
        ),
        (vertices, per_row): (u32, u32),
        x_cells: u32,
    ) -> Result<Option<data_render::surface_mesh::ColumnSurfaceLayer<'a>>> {
        let Some(id) = cfg.highlight_rows.as_deref() else {
            return Ok(None);
        };
        let selection = chart_config
            .picked_data
            .clone()
            .unwrap_or_else(crate::DataSelectionsConfig::new);
        if !selection.visible {
            return Ok(None);
        }
        let Some((base, count)) = self.row_set_lanes(cfg, id, |id| {
            self.pool
                .handle_for(id)
                .ok_or(FiggyError::UnknownColumn { id: id.to_string() })
        })?
        else {
            return Ok(None);
        };
        let instances = count
            .checked_mul(per_row)
            .ok_or(FiggyError::GpuResourceLimit {
                resource: "figgy highlighted surface patches",
                requested: u64::from(count) * u64::from(per_row),
                limit: u64::from(u32::MAX),
            })?;
        let (surface_bg, surface_charge) = data_render::surface_mesh::create_surface_bind_group(
            &self.gpu_ledger,
            &self.device,
            &self.surface_bgl,
            camera,
            look,
        )?;
        let mut style = PrimitiveStyle::from_color(selection.highlight_color);
        style.shape_id = data_render::SELECTION_ROWS_SHAPE;
        style.cap_half_px = f32::from_bits(base);
        style.dash_len = x_cells;
        let buffer = data_render::create_style_uniform_buffer(&self.device, &style);
        Ok(Some(data_render::surface_mesh::ColumnSurfaceLayer {
            pipeline,
            transform_bg: &view.transform_bg,
            style_bg: data_render::create_style_bind_group(&self.device, &self.style_bgl, &buffer),
            field_bg: scratch.field_bg.clone(),
            surface_bg,
            vertices,
            instances,
            charge: std::borrow::Cow::Owned(Arc::clone(&scratch.charge)),
            surface_charge: std::borrow::Cow::Owned(surface_charge),
        }))
    }

    /// A triangle mesh's contours on a 3D chart's floor (#210): every
    /// triangle under the mesh floor pipeline (`vs_tri_floor` /
    /// `fs_tri_floor`), the mesh's group 2, the panel camera as group 3.
    pub(in crate::renderer) fn mesh_floor_layer<'a>(
        &'a self,
        view: &'a ChartView,
        group0: &'a wgpu::BindGroup,
        chart_config: &'a Config,
        series: &Series<'a>,
        pipelines: &'a TargetPipelines,
        scratch: &FieldScratch,
        index: usize,
    ) -> Option<Result<data_render::surface_mesh::ColumnSurfaceLayer<'a>>> {
        use data_render::surface_mesh::{self as mesh, SurfacePass};
        if !scratch.drawable {
            return None;
        }
        let panel = view.panel_rect;
        let target = (
            (f64::from(panel.x), f64::from(panel.y)),
            (f64::from(panel.width), f64::from(panel.height)),
        );
        let camera = mesh::view3d_gpu(chart_config, target, target)?;
        let pipeline = pipelines.tri_surface[SurfacePass::FloorContour as usize].as_ref()?;
        let pick_id = u32::try_from(index)
            .unwrap_or(u32::MAX - 1)
            .saturating_add(1);
        let look = mesh::surface_params_gpu(None, 0, series.style.display_scale, None, pick_id);
        let (surface_bg, surface_charge) = match mesh::create_surface_bind_group(
            &self.gpu_ledger,
            &self.device,
            &self.surface_bgl,
            &camera,
            &look,
        ) {
            Ok(group) => group,
            Err(error) => return Some(Err(error)),
        };
        Some(Ok(mesh::ColumnSurfaceLayer {
            pipeline,
            transform_bg: group0,
            style_bg: scratch.style_bg.clone(),
            field_bg: scratch.field_bg.clone(),
            surface_bg,
            vertices: data_render::tri_mesh::TRI_MESH_VERTICES,
            instances: scratch.signature.params.rows,
            charge: std::borrow::Cow::Owned(Arc::clone(&scratch.charge)),
            surface_charge: std::borrow::Cow::Owned(surface_charge),
        }))
    }

    /// A contour on a 3D chart's floor: the contour's group 2 under the
    /// floor pipeline (`vs_floor` / `fs_contour`), one instance, with the
    /// panel camera as group 3.
    pub(in crate::renderer) fn floor_layer<'a>(
        &'a self,
        view: &'a ChartView,
        group0: &'a wgpu::BindGroup,
        chart_config: &'a Config,
        series: &Series<'a>,
        pipelines: &'a TargetPipelines,
        scratch: &PreparedContourScratch,
        index: usize,
    ) -> Option<Result<data_render::surface_mesh::ColumnSurfaceLayer<'a>>> {
        use data_render::surface_mesh::{self as mesh, SurfacePass};
        if !scratch.drawable {
            return None;
        }
        let panel = view.panel_rect;
        let target = (
            (f64::from(panel.x), f64::from(panel.y)),
            (f64::from(panel.width), f64::from(panel.height)),
        );
        let camera = mesh::view3d_gpu(chart_config, target, target)?;
        let pipeline = pipelines.surface[SurfacePass::FloorContour as usize].as_ref()?;
        let pick_id = u32::try_from(index)
            .unwrap_or(u32::MAX - 1)
            .saturating_add(1);
        let look = mesh::surface_params_gpu(None, 0, series.style.display_scale, None, pick_id);
        let (surface_bg, surface_charge) = match mesh::create_surface_bind_group(
            &self.gpu_ledger,
            &self.device,
            &self.surface_bgl,
            &camera,
            &look,
        ) {
            Ok(group) => group,
            Err(error) => return Some(Err(error)),
        };
        Some(Ok(mesh::ColumnSurfaceLayer {
            pipeline,
            transform_bg: group0,
            style_bg: scratch.style_bg.clone(),
            field_bg: scratch.field_bg.clone(),
            surface_bg,
            vertices: mesh::SURFACE_QUAD_VERTICES,
            instances: 1,
            charge: std::borrow::Cow::Owned(Arc::clone(&scratch.charge)),
            surface_charge: std::borrow::Cow::Owned(surface_charge),
        }))
    }
}

/// A surface's layers (#651): its draw, its picked patch and the patches of
/// the rows it highlights.
type SurfaceLayers<'a> = (
    Option<data_render::surface_mesh::ColumnSurfaceLayer<'a>>,
    Option<data_render::surface_mesh::ColumnSurfaceLayer<'a>>,
    Option<data_render::surface_mesh::ColumnSurfaceLayer<'a>>,
);

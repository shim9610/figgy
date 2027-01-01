//! Field family layers: fields, meshes, surfaces, floors and contours.

use super::*;

impl PrepareContext<'_> {
    /// A series' field family: the flat field, a triangle mesh's fill and
    /// contours, a 3D chart's surface, its picked patch and floor, and the
    /// contour lines.
    pub(super) fn field_layers<'a>(&'a self, s: &SeriesInputs<'a, '_>) -> Result<FieldLayers<'a>> {
        let SeriesInputs {
            view,
            chart_config,
            pipelines,
            products,
            phase,
            idx,
            cfg,
            rt,
            primitives,
            column_buffer,
            ..
        } = *s;
        let series = &s.series;
        // A heatmap on a 3D chart draws as a surface into the panel
        // composite, never as the flat field, so it needs no flat field
        // pipeline (#453).
        let to_surface =
            chart_config.view_3d().is_some() && crate::renderer::device::draws_surface(rt);
        // A field: the group-2 state was resolved in `ensure_field_scratches`
        // (the prepare phase's `&mut self` half) and is reused whole while
        // nothing it depends on changes.
        let field = if primitives.field && !to_surface {
            let scratch = self
                .field_cache
                .get(cfg.series_id.as_str())
                .ok_or(FiggyError::internal("prepare ensured this field's scratch"))?;
            Some(data_render::ColumnFieldLayer {
                // A cell style (#827) draws through its own entry.
                pipeline: pipelines
                    .precise(
                        if scratch.signature.params.flags & data_render::FIELD_FLAG_CELL_STYLE != 0
                        {
                            PrecisePipeline::FieldCellStyle
                        } else {
                            PrecisePipeline::Field
                        },
                    )
                    .ok_or(FiggyError::internal("prepare ensured field pipeline"))?,
                transform_bg: s.group0(false)?,
                style_bg: scratch.style_bg.clone(),
                field_bg: scratch.field_bg.clone(),
                charge: std::borrow::Cow::Owned(Arc::clone(&scratch.charge)),
                drawable: scratch.drawable,
                cells: u64::from(scratch.signature.params.cols)
                    * u64::from(scratch.signature.params.rows),
                pool_buffer: column_buffer,
            })
        } else {
            None
        };

        // A triangle mesh (#210): its fill and its contours draw the one
        // group 2 `ensure_mesh_scratches` resolved, instancing the
        // triangle count (the shader rechecks every index on every draw).
        // On a 3D chart the fill is a surface into the panel composite
        // and the contours draw on the box floor, as a heatmap's do.
        let mut mesh = None;
        let mut mesh_contour = None;
        let mut mesh_surface = None;
        let mut mesh_selected = None;
        let mut mesh_highlighted = None;
        let mut mesh_floor = None;
        if (primitives.mesh || primitives.mesh_contour) && phase.is_none() {
            let scratch = self
                .field_cache
                .get(cfg.series_id.as_str())
                .ok_or(FiggyError::internal("prepare ensured this mesh's scratch"))?;
            let triangles = if scratch.drawable {
                scratch.signature.params.rows
            } else {
                0
            };
            if chart_config.view_3d().is_some() {
                if primitives.mesh {
                    let (surface, selected, highlighted) = self.mesh_surface_layers(
                        view,
                        s.group0(false)?,
                        chart_config,
                        series,
                        pipelines,
                        scratch,
                        idx,
                    )?;
                    mesh_surface = surface;
                    mesh_selected = selected;
                    mesh_highlighted = highlighted;
                }
                if primitives.mesh_contour {
                    mesh_floor = self
                        .mesh_floor_layer(
                            view,
                            s.group0(false)?,
                            chart_config,
                            series,
                            pipelines,
                            scratch,
                            idx,
                        )
                        .transpose()?;
                }
            }
            for (wanted, pass, slot) in [
                (
                    primitives.mesh,
                    data_render::tri_mesh::TriMeshPass::Fill,
                    &mut mesh,
                ),
                (
                    primitives.mesh_contour,
                    data_render::tri_mesh::TriMeshPass::Contour,
                    &mut mesh_contour,
                ),
            ] {
                if !wanted || chart_config.view_3d().is_some() {
                    continue;
                }
                *slot = Some(data_render::tri_mesh::ColumnTriMeshLayer {
                    pipeline: pipelines.tri_mesh[pass as usize]
                        .as_ref()
                        .ok_or(FiggyError::internal("prepare ensured the mesh pipeline"))?,
                    transform_bg: s.group0(false)?,
                    style_bg: scratch.style_bg.clone(),
                    field_bg: scratch.field_bg.clone(),
                    charge: std::borrow::Cow::Owned(Arc::clone(&scratch.charge)),
                    triangles,
                });
            }
        }

        // The surface reads the field's group 2 under its own camera and
        // look as group 3.
        let (surface, selected_surface, highlighted_surface) = if primitives.field && to_surface {
            let scratch = self
                .field_cache
                .get(cfg.series_id.as_str())
                .ok_or(FiggyError::internal("prepare ensured this field's scratch"))?;
            self.surface_layers(
                view,
                s.group0(false)?,
                chart_config,
                series,
                pipelines,
                scratch,
                idx,
            )?
        } else {
            (None, None, None)
        };
        let surface = surface.or(mesh_surface);
        let selected_surface = selected_surface.or(mesh_selected);
        let highlighted_surface = highlighted_surface.or(mesh_highlighted);

        // A contour on a 3D chart draws on the box floor
        // (`vs_floor`), never as flat isolines over the box.
        let floor_only = chart_config.view_3d().is_some();

        // Contour lines: the same quad the field draws, through
        // `fs_contour`. The group-2 tables were resolved in
        // `ensure_contour_scratches`; the isolines come out of the grid
        // itself, so there is nothing per-level about the draw call.
        // The floor's contour: the contour's own group 2 under the floor
        // pipeline, the panel camera as group 3.
        let floor = if primitives.contour && floor_only {
            let scratch = products
                .contours
                .get(idx)
                .and_then(|series| series.scratch.as_ref())
                .ok_or(FiggyError::internal(
                    "prepare captured this contour occurrence",
                ))?;
            self.floor_layer(
                view,
                s.group0(false)?,
                chart_config,
                series,
                pipelines,
                scratch,
                idx,
            )
            .transpose()?
        } else {
            None
        };
        let floor = floor.or(mesh_floor);

        let contour = if primitives.contour && !floor_only {
            let scratch = products
                .contours
                .get(idx)
                .and_then(|series| series.scratch.as_ref())
                .ok_or(FiggyError::internal(
                    "prepare captured this contour occurrence",
                ))?;
            let label = scratch
                .label
                .as_ref()
                .zip(pipelines.precise(PrecisePipeline::ContourLabel))
                .map(|(snapshot, pipeline)| data_render::ColumnContourLabel {
                    pipeline,
                    snapshot: snapshot.clone(),
                });
            let pipeline =
                if label.is_some() {
                    pipelines.precise(PrecisePipeline::ContourLabelled).ok_or(
                        FiggyError::internal("prepare ensured labelled contour pipeline"),
                    )?
                } else {
                    pipelines
                        .precise(PrecisePipeline::Contour)
                        .ok_or(FiggyError::internal("prepare ensured contour pipeline"))?
                };
            Some(data_render::ColumnContourLayer {
                pipeline,
                transform_bg: s.group0(false)?,
                style_bg: scratch.style_bg.clone(),
                field_bg: scratch.field_bg.clone(),
                charge: std::borrow::Cow::Owned(Arc::clone(&scratch.charge)),
                drawable: scratch.drawable,
                // The label pipeline is compiled only when some series wants
                // labels, so a `None` here means this series' labels are not
                // drawable this frame — never that the state is missing.
                label,
            })
        } else {
            None
        };
        Ok(FieldLayers {
            field,
            mesh,
            mesh_contour,
            surface,
            selected_surface,
            highlighted_surface,
            floor,
            contour,
        })
    }
}

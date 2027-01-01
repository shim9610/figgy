//! Field, vector cell, contour and mesh selection highlights.

use super::*;

impl PrepareContext<'_> {
    /// A field's cell outline.
    pub(super) fn field_cell_selection<'a>(
        &'a self,
        s: &SelectionInputs<'a, '_>,
        selection_cfg: &crate::config::DataSelectionsConfig,
        rows: CellRows,
        selected_fields: &mut Vec<ColumnFieldSelectionLayer<'a>>,
    ) -> Result<()> {
        let SelectionInputs {
            view,
            pipelines,
            cfg,
            ..
        } = *s;
        let scratch = self
            .field_cache
            .get(cfg.series_id.as_str())
            .ok_or(FiggyError::internal(
                "prepare ensured selected field scratch",
            ))?;
        // A dimmed heat map's highlighted cells (#1040) are painted as the
        // body paints them: the body's missing colour, and a width past
        // every cell so the coverage test is the cell's extent.
        let lit = !selection_cfg.rows_look.is_ring();
        let mut selection = data_render::DataSelectionGpu::from_color(if lit {
            missing_color(scratch.signature.nan_color)
        } else {
            selection_cfg.highlight_color
        });
        selection.metrics[0] = if lit {
            f32::MAX
        } else {
            selection_cfg.outline_width_px
        };
        selection.indices = rows.indices();
        if lit {
            selection.indices[0] = data_render::DATA_SELECTION_KIND_CELL_ROWS_LIT;
        }
        let (selection_bg, selection_charge) = data_render::create_data_selection_bind_group(
            &self.gpu_ledger,
            &self.device,
            &self.data_selection_bgl,
            &selection,
        )?;
        selected_fields.push(ColumnFieldSelectionLayer {
            pipeline: pipelines
                .precise(if lit {
                    PrecisePipeline::FieldSelectionLit
                } else {
                    PrecisePipeline::FieldSelection
                })
                .ok_or(FiggyError::internal(
                    "prepare ensured field selection pipeline",
                ))?,
            transform_bg: &view.transform_bg,
            selection_bg,
            selection_charge,
            field_bg: scratch.field_bg.clone(),
            charge: Arc::clone(&scratch.charge),
            drawable: scratch.drawable,
            vertices: data_render::FIELD_VERTICES,
            instances: 0..rows.count(),
            // The field emit writes a picked cell's outline, or each cell
            // of a highlighted row set (#651, #792).
            emit_cell: (!lit).then_some(selection),
        });
        Ok(())
    }

    /// A grid vector's cell outline.
    pub(super) fn vector_cell_selection<'a>(
        &'a self,
        s: &SelectionInputs<'a, '_>,
        selection_cfg: &crate::config::DataSelectionsConfig,
        rows: CellRows,
        selected_fields: &mut Vec<ColumnFieldSelectionLayer<'a>>,
    ) -> Result<()> {
        let SelectionInputs {
            view,
            pipelines,
            cfg,
            ..
        } = *s;
        let scratch = self
            .vector_cache
            .get(cfg.series_id.as_str())
            .ok_or(FiggyError::internal(
                "prepare ensured selected vector scratch",
            ))?;
        let Some((field_bg, charge)) = scratch.field.as_ref() else {
            return Ok(());
        };
        let mut selection =
            data_render::DataSelectionGpu::from_color(selection_cfg.highlight_color);
        selection.metrics[0] = selection_cfg.outline_width_px;
        selection.indices = rows.indices();
        let (selection_bg, selection_charge) = data_render::create_data_selection_bind_group(
            &self.gpu_ledger,
            &self.device,
            &self.data_selection_bgl,
            &selection,
        )?;
        selected_fields.push(ColumnFieldSelectionLayer {
            pipeline: pipelines.precise(PrecisePipeline::FieldSelection).ok_or(
                FiggyError::internal("prepare ensured field selection pipeline"),
            )?,
            transform_bg: &view.transform_bg,
            selection_bg,
            selection_charge,
            field_bg: field_bg.clone(),
            charge: Arc::clone(charge),
            drawable: scratch.count != 0,
            vertices: data_render::FIELD_VERTICES,
            instances: 0..rows.count(),
            emit_cell: None,
        });
        Ok(())
    }

    /// A contour level's isoline highlight.
    pub(super) fn contour_level_selection<'a>(
        &'a self,
        s: &SelectionInputs<'a, '_>,
        selection_cfg: &crate::config::DataSelectionsConfig,
        level_index: &usize,
        x_index: &usize,
        y_index: &usize,
        selected_fields: &mut Vec<ColumnFieldSelectionLayer<'a>>,
    ) -> Result<()> {
        let SelectionInputs {
            view,
            pipelines,
            contour_scratch,
            rt,
            ..
        } = *s;
        let (Some(level_index), Some(x_index), Some(y_index)) = (
            u32::try_from(*level_index).ok(),
            u32::try_from(*x_index).ok(),
            u32::try_from(*y_index).ok(),
        ) else {
            return Ok(());
        };
        if usize::try_from(level_index).ok().is_none_or(|index| {
            extract_contour(rt).is_none_or(|contour| index >= contour.levels.len())
        }) {
            return Ok(());
        }
        let scratch = contour_scratch.ok_or(FiggyError::internal(
            "prepare captured selected contour scratch",
        ))?;
        let mut selection =
            data_render::DataSelectionGpu::from_color(selection_cfg.highlight_color);
        selection.metrics[1] = selection_cfg.contour_width_extra_px;
        selection.indices = [
            data_render::DATA_SELECTION_KIND_CONTOUR_LEVEL,
            level_index,
            x_index,
            y_index,
        ];
        let (selection_bg, selection_charge) = data_render::create_data_selection_bind_group(
            &self.gpu_ledger,
            &self.device,
            &self.data_selection_bgl,
            &selection,
        )?;
        // A labelled contour's highlight leaves its label
        // gaps; the draw binds the label group with it.
        let pipeline = if scratch.label.is_some() {
            pipelines
                .precise(PrecisePipeline::FieldSelectionLabelled)
                .ok_or(FiggyError::internal(
                    "prepare ensured labelled contour selection pipeline",
                ))?
        } else {
            pipelines
                .precise(PrecisePipeline::FieldSelection)
                .ok_or(FiggyError::internal(
                    "prepare ensured contour selection pipeline",
                ))?
        };
        selected_fields.push(ColumnFieldSelectionLayer {
            pipeline,
            transform_bg: &view.transform_bg,
            selection_bg,
            selection_charge,
            field_bg: scratch.field_bg.clone(),
            charge: Arc::clone(&scratch.charge),
            drawable: scratch.drawable,
            vertices: data_render::FIELD_VERTICES,
            instances: 0..1,
            emit_cell: None,
        });
        Ok(())
    }

    /// A triangle mesh's triangle outline.
    pub(super) fn mesh_triangle_selection<'a>(
        &'a self,
        s: &SelectionInputs<'a, '_>,
        selection_cfg: &crate::config::DataSelectionsConfig,
        rows: MeshRows,
        selected_fields: &mut Vec<ColumnFieldSelectionLayer<'a>>,
    ) -> Result<()> {
        let SelectionInputs {
            view,
            pipelines,
            cfg,
            ..
        } = *s;
        let scratch = self
            .field_cache
            .get(cfg.series_id.as_str())
            .ok_or(FiggyError::internal(
                "prepare ensured selected mesh scratch",
            ))?;
        let Some((indices, instances)) = rows.draw(scratch.signature.params.rows) else {
            return Ok(());
        };
        // A dimmed mesh's highlighted triangles (#1040) are filled as the
        // body fills them, in its missing colour where a value is missing.
        let lit = !selection_cfg.rows_look.is_ring();
        let mut selection = data_render::DataSelectionGpu::from_color(if lit {
            missing_color(scratch.signature.nan_color)
        } else {
            selection_cfg.highlight_color
        });
        selection.metrics[0] = selection_cfg.outline_width_px;
        selection.indices = indices;
        if lit {
            selection.indices[0] = data_render::DATA_SELECTION_KIND_TRIANGLE_ROWS_LIT;
        }
        let (selection_bg, selection_charge) = data_render::create_data_selection_bind_group(
            &self.gpu_ledger,
            &self.device,
            &self.data_selection_bgl,
            &selection,
        )?;
        selected_fields.push(ColumnFieldSelectionLayer {
            pipeline: pipelines.tri_mesh[data_render::tri_mesh::TriMeshPass::Selection as usize]
                .as_ref()
                .ok_or(FiggyError::internal(
                    "prepare ensured mesh selection pipeline",
                ))?,
            transform_bg: &view.transform_bg,
            selection_bg,
            selection_charge,
            field_bg: scratch.field_bg.clone(),
            charge: Arc::clone(&scratch.charge),
            drawable: scratch.drawable,
            vertices: data_render::tri_mesh::TRI_MESH_VERTICES,
            instances,
            emit_cell: None,
        });
        Ok(())
    }

    /// A triangle mesh's contour level.
    pub(super) fn mesh_contour_selection<'a>(
        &'a self,
        s: &SelectionInputs<'a, '_>,
        selection_cfg: &crate::config::DataSelectionsConfig,
        level_index: &usize,
        selected_fields: &mut Vec<ColumnFieldSelectionLayer<'a>>,
    ) -> Result<()> {
        let SelectionInputs {
            view,
            pipelines,
            cfg,
            ..
        } = *s;
        let Ok(level_index) = u32::try_from(*level_index) else {
            return Ok(());
        };
        if cfg
            .render_type
            .tri_mesh()
            .and_then(|mesh| mesh.contour.as_ref())
            .is_none_or(|contour| level_index as usize >= contour.levels.len())
        {
            return Ok(());
        }
        let scratch = self
            .field_cache
            .get(cfg.series_id.as_str())
            .ok_or(FiggyError::internal(
                "prepare ensured selected mesh scratch",
            ))?;
        let mut selection =
            data_render::DataSelectionGpu::from_color(selection_cfg.highlight_color);
        selection.metrics[1] = selection_cfg.contour_width_extra_px;
        selection.indices = [
            data_render::DATA_SELECTION_KIND_CONTOUR_LEVEL,
            level_index,
            0,
            0,
        ];
        let (selection_bg, selection_charge) = data_render::create_data_selection_bind_group(
            &self.gpu_ledger,
            &self.device,
            &self.data_selection_bgl,
            &selection,
        )?;
        selected_fields.push(ColumnFieldSelectionLayer {
            pipeline: pipelines.tri_mesh[data_render::tri_mesh::TriMeshPass::Selection as usize]
                .as_ref()
                .ok_or(FiggyError::internal(
                    "prepare ensured mesh selection pipeline",
                ))?,
            transform_bg: &view.transform_bg,
            selection_bg,
            selection_charge,
            field_bg: scratch.field_bg.clone(),
            charge: Arc::clone(&scratch.charge),
            drawable: scratch.drawable,
            vertices: data_render::tri_mesh::TRI_MESH_VERTICES,
            instances: 0..scratch.signature.params.rows,
            emit_cell: None,
        });
        Ok(())
    }
}

/// A field's missing colour from its scratch signature's bits, as the
/// body's style holds it.
fn missing_color([r, g, b, a]: [u32; 4]) -> crate::Color {
    crate::Color::new(
        f32::from_bits(r),
        f32::from_bits(g),
        f32::from_bits(b),
        f32::from_bits(a),
    )
}

/// The cells a field selection layer outlines: a picked cell, or the cells
/// a row set highlights (#651), one instance each.
#[derive(Clone, Copy)]
pub(super) enum CellRows {
    Picked { x: u32, y: u32 },
    Highlight { base: u32, count: u32, x_cells: u32 },
}

impl CellRows {
    /// A picked cell; `None` past the `u32` the entry indexes with.
    pub(super) fn picked(x: usize, y: usize) -> Self {
        match (u32::try_from(x), u32::try_from(y)) {
            (Ok(x), Ok(y)) => Self::Picked { x, y },
            // Past every cell the entry draws: nothing.
            _ => Self::Picked {
                x: u32::MAX,
                y: u32::MAX,
            },
        }
    }

    fn indices(self) -> [u32; 4] {
        match self {
            Self::Picked { x, y } => [data_render::DATA_SELECTION_KIND_MATRIX_CELL, 0, x, y],
            Self::Highlight { base, x_cells, .. } => {
                [data_render::DATA_SELECTION_KIND_CELL_ROWS, base, x_cells, 0]
            }
        }
    }

    fn count(self) -> u32 {
        match self {
            Self::Picked { .. } => 1,
            Self::Highlight { count, .. } => count,
        }
    }
}

/// The triangles a mesh selection layer outlines: a picked triangle, or the
/// triangles a row set highlights (#651), one instance each.
#[derive(Clone, Copy)]
pub(super) enum MeshRows {
    Picked(Option<u32>),
    Highlight { base: u32, count: u32 },
}

impl MeshRows {
    pub(super) fn picked(triangle: usize) -> Self {
        Self::Picked(u32::try_from(triangle).ok())
    }

    /// The selection uniform's indices and the instances to draw, `None`
    /// when nothing draws (a picked triangle past the mesh's `triangles`).
    fn draw(self, triangles: u32) -> Option<([u32; 4], std::ops::Range<u32>)> {
        match self {
            Self::Picked(Some(t)) if t < triangles => Some((
                [data_render::DATA_SELECTION_KIND_MESH_TRIANGLE, t, 0, 0],
                t..t + 1,
            )),
            Self::Picked(_) => None,
            Self::Highlight { base, count } => Some((
                [data_render::DATA_SELECTION_KIND_TRIANGLE_ROWS, base, 0, 0],
                0..count,
            )),
        }
    }
}

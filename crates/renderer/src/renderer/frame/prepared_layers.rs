//! The prepared draw layers of each series kind.

use super::*;

/// Owned snapshot of one series' constellation/milkyway star pass, cloned
/// out of the arc scratch by the prepare phase. wgpu resources are
/// internally refcounted, so these clones keep the GPU objects alive (and
/// the draw phase cache-independent) even if `arc_cache` evicts or rebuilds
/// the entry before `paint_prepared` runs.
pub(in crate::renderer) struct PreparedStar {
    pub(in crate::renderer) indirect: wgpu::Buffer,
    pub(in crate::renderer) vs_bg: wgpu::BindGroup,
}

/// One series' arc-scan snapshot inside a token: the prefix buffer slice the
/// line binds and the star pass when the style has one. The frame's captured
/// column allocation epochs guard the source identity at paint time.
pub(in crate::renderer) struct PreparedArc {
    pub(in crate::renderer) prefix: ArcPrefix,
    pub(in crate::renderer) star: Option<PreparedStar>,
    pub(in crate::renderer) charge: crate::gpu_memory::SharedCharge,
}

pub(in crate::renderer) struct PreparedArcSeries {
    pub(in crate::renderer) arc: Option<PreparedArc>,
}

#[derive(Default)]
pub(in crate::renderer) struct PreparedArcItem {
    pub(in crate::renderer) view_revision: u64,
    pub(in crate::renderer) series: Vec<PreparedArcSeries>,
}

pub(in crate::renderer) struct PreparedContourScratch {
    pub(in crate::renderer) style_bg: wgpu::BindGroup,
    pub(in crate::renderer) field_bg: wgpu::BindGroup,
    pub(in crate::renderer) charge: crate::gpu_memory::SharedCharge,
    pub(in crate::renderer) drawable: bool,
    pub(in crate::renderer) label: Option<crate::gpu_contour::ContourLabelSnapshot>,
}

pub(in crate::renderer) struct PreparedContourSeries {
    pub(in crate::renderer) scratch: Option<PreparedContourScratch>,
    /// The series' value label atlas, baked by the contour label module's
    /// atlas builder; `None` for a series that draws no value labels.
    pub(in crate::renderer) value_labels: Option<Arc<data_render::ValueLabelAtlas>>,
    /// A registered series' value label uniform, cells and group 1 over
    /// `value_labels`, kept across frames by its atlas entry (#443);
    /// `None` builds them with the layer.
    pub(in crate::renderer) value_label_data: Option<data_render::ValueLabelData>,
    /// An energy-level series' CPU raster (#203); `None` for every other
    /// series.
    pub(in crate::renderer) energy_levels: Option<Arc<super::prepare::EnergyLevelRaster>>,
}

#[derive(Default)]
pub(in crate::renderer) struct PreparedContourItem {
    pub(in crate::renderer) series: Vec<PreparedContourSeries>,
}

/// One panel's prepare-phase products, in draw-item order. A frame keeps
/// them in one `Vec` that every phase fills in place: the contour label
/// spacing preflight sets `contour_spacings`, `ensure_contour_scratches`
/// sets `contour` and `prepare_arc_items` sets `arc`, and
/// `resolve_prepared_items` reads them. Separate per-phase `Vec`s would each
/// cost the frame another host allocation.
pub(in crate::renderer) struct PreparedPanelProducts {
    /// One effective contour label spacing per series, in series order.
    pub(in crate::renderer) contour_spacings: Vec<Option<f32>>,
    pub(in crate::renderer) contour: PreparedContourItem,
    pub(in crate::renderer) arc: PreparedArcItem,
}

impl PreparedPanelProducts {
    /// A panel whose contour and arc phases have not run yet.
    pub(in crate::renderer) fn with_contour_spacings(contour_spacings: Vec<Option<f32>>) -> Self {
        Self {
            contour_spacings,
            contour: PreparedContourItem::default(),
            arc: PreparedArcItem::default(),
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::renderer) struct PreparedSeriesProducts<'a> {
    pub(in crate::renderer) arcs: &'a [PreparedArcSeries],
    pub(in crate::renderer) contours: &'a [PreparedContourSeries],
}

pub(in crate::renderer) struct PreparedAreaLayer {
    pub(in crate::renderer) pipeline: wgpu::RenderPipeline,
    pub(in crate::renderer) transform_bg: wgpu::BindGroup,
    pub(in crate::renderer) style_bg: wgpu::BindGroup,
    pub(in crate::renderer) pool_buffer: wgpu::Buffer,
    pub(in crate::renderer) x: ColumnHandle,
    pub(in crate::renderer) y: ColumnHandle,
    pub(in crate::renderer) base: ColumnHandle,
    pub(in crate::renderer) verts_per_instance: u32,
    pub(in crate::renderer) closed: bool,
    pub(in crate::renderer) segment: Option<ColumnHandle>,
}

/// A tree series' layers, its picked subtree's redraw (#646) and its
/// highlighted nodes' (#651).
pub(in crate::renderer) struct PreparedTreeLayer {
    pub(in crate::renderer) edges: wgpu::RenderPipeline,
    pub(in crate::renderer) dots: wgpu::RenderPipeline,
    pub(in crate::renderer) wedges: wgpu::RenderPipeline,
    pub(in crate::renderer) transform_bg: wgpu::BindGroup,
    pub(in crate::renderer) style_bg: wgpu::BindGroup,
    pub(in crate::renderer) data: data_render::TreeData,
    pub(in crate::renderer) vertices: u32,
    pub(in crate::renderer) wedge_vertices: u32,
    pub(in crate::renderer) selected: Option<(wgpu::RenderPipeline, wgpu::BindGroup)>,
    /// A highlighted row set's redraw (#651): its pipeline, style and length.
    pub(in crate::renderer) highlighted: Option<(wgpu::RenderPipeline, wgpu::BindGroup, u32)>,
    pub(in crate::renderer) leaders: Option<(wgpu::RenderPipeline, wgpu::BindGroup)>,
}

impl PreparedTreeLayer {
    pub(super) fn own(layer: data_render::ColumnTreeLayer<'_>) -> Self {
        Self {
            edges: layer.pipelines.edges.clone(),
            dots: layer.pipelines.dots.clone(),
            wedges: layer.pipelines.wedges.clone(),
            transform_bg: layer.transform_bg.clone(),
            style_bg: layer.style_bg.clone(),
            data: layer.data,
            vertices: layer.vertices,
            wedge_vertices: layer.wedge_vertices,
            selected: layer
                .selected
                .map(|selected| (selected.pipeline.clone(), selected.style_bg)),
            highlighted: layer
                .highlighted
                .map(|(selected, rows)| (selected.pipeline.clone(), selected.style_bg, rows)),
            leaders: layer
                .leaders
                .map(|leaders| (leaders.pipeline.clone(), leaders.style_bg)),
        }
    }

    pub(super) fn borrow(&self) -> data_render::ColumnTreeLayer<'_> {
        data_render::ColumnTreeLayer {
            pipelines: data_render::TreePipelines {
                edges: &self.edges,
                dots: &self.dots,
                wedges: &self.wedges,
            },
            transform_bg: &self.transform_bg,
            style_bg: &self.style_bg,
            data: self.data.clone(),
            vertices: self.vertices,
            wedge_vertices: self.wedge_vertices,
            selected: self.selected.as_ref().map(|(pipeline, style_bg)| {
                data_render::TreeSelection {
                    pipeline,
                    style_bg: style_bg.clone(),
                }
            }),
            highlighted: self.highlighted.as_ref().map(|(pipeline, style_bg, rows)| {
                (
                    data_render::TreeSelection {
                        pipeline,
                        style_bg: style_bg.clone(),
                    },
                    *rows,
                )
            }),
            leaders: self
                .leaders
                .as_ref()
                .map(|(pipeline, style_bg)| data_render::TreeLeaders {
                    pipeline,
                    style_bg: style_bg.clone(),
                }),
        }
    }
}

/// A parallel coordinates series' rows and its picked row's redraw (#141).
pub(in crate::renderer) struct PreparedParallelLayer {
    pub(in crate::renderer) pipeline: wgpu::RenderPipeline,
    pub(in crate::renderer) transform_bg: wgpu::BindGroup,
    pub(in crate::renderer) style_bg: wgpu::BindGroup,
    pub(in crate::renderer) data: data_render::ParallelData,
    pub(in crate::renderer) selected: Option<(wgpu::RenderPipeline, wgpu::BindGroup, u32)>,
    /// A highlighted row set's redraw (#651): its pipeline, style and length.
    pub(in crate::renderer) highlighted: Option<(wgpu::RenderPipeline, wgpu::BindGroup, u32)>,
}

impl PreparedParallelLayer {
    pub(super) fn own(layer: data_render::ColumnParallelLayer<'_>) -> Self {
        Self {
            pipeline: layer.pipeline.clone(),
            transform_bg: layer.transform_bg.clone(),
            style_bg: layer.style_bg.clone(),
            data: layer.data,
            selected: layer
                .selected
                .map(|selected| (selected.pipeline.clone(), selected.style_bg, selected.row)),
            highlighted: layer
                .highlighted
                .map(|selected| (selected.pipeline.clone(), selected.style_bg, selected.row)),
        }
    }

    pub(super) fn borrow(&self) -> data_render::ColumnParallelLayer<'_> {
        data_render::ColumnParallelLayer {
            pipeline: &self.pipeline,
            transform_bg: &self.transform_bg,
            style_bg: &self.style_bg,
            data: self.data.clone(),
            selected: self.selected.as_ref().map(|(pipeline, style_bg, row)| {
                data_render::ParallelSelection {
                    pipeline,
                    style_bg: style_bg.clone(),
                    row: *row,
                }
            }),
            highlighted: self.highlighted.as_ref().map(|(pipeline, style_bg, rows)| {
                data_render::ParallelSelection {
                    pipeline,
                    style_bg: style_bg.clone(),
                    row: *rows,
                }
            }),
        }
    }
}

pub(in crate::renderer) struct PreparedLineLayer {
    pub(in crate::renderer) pipeline: wgpu::RenderPipeline,
    pub(in crate::renderer) transform_bg: wgpu::BindGroup,
    pub(in crate::renderer) style_bg: wgpu::BindGroup,
    pub(in crate::renderer) pool_buffer: wgpu::Buffer,
    pub(in crate::renderer) x: ColumnHandle,
    pub(in crate::renderer) y: ColumnHandle,
    pub(in crate::renderer) arc: Option<ArcPrefix>,
    pub(in crate::renderer) verts_per_instance: u32,
    pub(in crate::renderer) texture_bg: Option<wgpu::BindGroup>,
    pub(in crate::renderer) closed: bool,
    /// A colour-mapped stroke: the value column and the groups 2 and 3 of
    /// the mapped line pipeline.
    pub(in crate::renderer) value_map: Option<(ColumnHandle, wgpu::BindGroup, wgpu::BindGroup)>,
    pub(in crate::renderer) third: Option<ColumnHandle>,
    pub(in crate::renderer) view3d: Option<data_render::surface_mesh::View3dBinding>,
    pub(in crate::renderer) genomic: bool,
    /// A monotonic stroke's group 1, unit quad and slot count (#999).
    pub(in crate::renderer) monotonic: Option<data_render::MonotonicStroke>,
    /// The coverage stroke and composite of a line drawn as one shape
    /// (#1028): the strokes by channel, the composite, and whether the
    /// strokes are the ternary ones.
    pub(in crate::renderer) coverage: Option<CoverageOwned>,
}

/// [`data_render::LineCoverage`], owned.
pub(in crate::renderer) type CoverageOwned = (
    [Option<wgpu::RenderPipeline>; 4],
    wgpu::RenderPipeline,
    bool,
);

impl PreparedLineLayer {
    pub(super) fn own(layer: ColumnLineLayer<'_>) -> Self {
        PreparedLineLayer {
            pipeline: layer.pipeline.clone(),
            transform_bg: layer.transform_bg.clone(),
            style_bg: layer.style_bg.clone(),
            pool_buffer: layer.pool_buffer.clone(),
            x: layer.x,
            y: layer.y,
            arc: layer.arc,
            verts_per_instance: layer.verts_per_instance,
            texture_bg: layer.texture_bg.cloned(),
            closed: layer.closed,
            value_map: layer
                .value_map
                .map(|map| (map.column, map.neutral_bg.clone(), map.value_map_bg.clone())),
            third: layer.third,
            view3d: layer.view3d,
            genomic: layer.genomic,
            monotonic: layer.monotonic,
            coverage: layer.coverage.map(|c| {
                (
                    c.strokes.map(|s| s.cloned()),
                    c.composite.clone(),
                    c.ternary,
                )
            }),
        }
    }

    pub(super) fn borrow(&self) -> ColumnLineLayer<'_> {
        self.borrow_with(None)
    }

    /// The layer as drawn with the piece's group 0 in place of its own
    /// transform bind group when given: a `Panels` piece's moved map (#200),
    /// the genomic one for a genomic stroke (#645).
    pub(super) fn borrow_with<'a>(
        &'a self,
        piece: Option<super::prepared::PieceBinding<'a>>,
    ) -> ColumnLineLayer<'a> {
        ColumnLineLayer {
            pipeline: &self.pipeline,
            transform_bg: super::prepared::piece_transform(piece, self.genomic)
                .unwrap_or(&self.transform_bg),
            style_bg: &self.style_bg,
            pool_buffer: &self.pool_buffer,
            x: self.x,
            y: self.y,
            arc: self.arc.clone(),
            verts_per_instance: self.verts_per_instance,
            texture_bg: self.texture_bg.as_ref(),
            closed: self.closed,
            value_map: self.value_map.as_ref().map(|(column, neutral, map)| {
                data_render::LineValueMap {
                    column: *column,
                    neutral_bg: neutral,
                    value_map_bg: map,
                }
            }),
            third: self.third,
            view3d: self.view3d.clone(),
            genomic: self.genomic,
            monotonic: self.monotonic.clone(),
            coverage: self.coverage.as_ref().map(|(strokes, composite, ternary)| {
                data_render::LineCoverage {
                    strokes: strokes.each_ref().map(Option::as_ref),
                    composite,
                    ternary: *ternary,
                }
            }),
        }
    }
}

pub(in crate::renderer) struct PreparedScatterLayer {
    pub(in crate::renderer) pipeline: wgpu::RenderPipeline,
    pub(in crate::renderer) transform_bg: wgpu::BindGroup,
    pub(in crate::renderer) style_bg: wgpu::BindGroup,
    pub(in crate::renderer) style_map_bg: Option<wgpu::BindGroup>,
    pub(in crate::renderer) value_map_bg: Option<wgpu::BindGroup>,
    pub(in crate::renderer) value_map: Option<data_render::PointValueMapBuffers>,
    pub(in crate::renderer) quad_vb: wgpu::Buffer,
    pub(in crate::renderer) pool_buffer: wgpu::Buffer,
    pub(in crate::renderer) x: ColumnHandle,
    pub(in crate::renderer) y: ColumnHandle,
    pub(in crate::renderer) style_index: Option<ColumnHandle>,
    pub(in crate::renderer) color_value: Option<ColumnHandle>,
    pub(in crate::renderer) size_value: Option<ColumnHandle>,
    pub(in crate::renderer) texture_bg: Option<wgpu::BindGroup>,
    pub(in crate::renderer) third: Option<ColumnHandle>,
    pub(in crate::renderer) view3d: Option<data_render::surface_mesh::View3dBinding>,
    pub(in crate::renderer) segments: Option<[ColumnHandle; 2]>,
    pub(in crate::renderer) order: Option<(wgpu::BindGroup, u32)>,
}

impl PreparedScatterLayer {
    pub(super) fn own(layer: ColumnScatterLayer<'_>) -> Self {
        PreparedScatterLayer {
            pipeline: layer.pipeline.clone(),
            transform_bg: layer.transform_bg.clone(),
            style_bg: layer.style_bg.clone(),
            style_map_bg: layer.style_map_bg.cloned(),
            value_map_bg: layer.value_map_bg.cloned(),
            value_map: layer.value_map.cloned(),
            quad_vb: layer.quad_vb.clone(),
            pool_buffer: layer.pool_buffer.clone(),
            x: layer.x,
            y: layer.y,
            style_index: layer.style_index,
            color_value: layer.color_value,
            size_value: layer.size_value,
            texture_bg: layer.texture_bg.cloned(),
            third: layer.third,
            view3d: layer.view3d,
            segments: layer.segments,
            order: layer.order,
        }
    }

    pub(super) fn borrow(&self) -> ColumnScatterLayer<'_> {
        self.borrow_with(None)
    }

    /// The layer as drawn with `transform` in place of its own transform
    /// bind group when given: a `Panels` piece's moved map (#200). A
    /// genomic layer (#645) takes the piece's genomic group 0.
    pub(super) fn borrow_with<'a>(
        &'a self,
        transform: Option<super::PieceBinding<'a>>,
    ) -> ColumnScatterLayer<'a> {
        ColumnScatterLayer {
            pipeline: &self.pipeline,
            transform_bg: super::piece_transform(transform, self.segments.is_some())
                .unwrap_or(&self.transform_bg),
            style_bg: &self.style_bg,
            style_map_bg: self.style_map_bg.as_ref(),
            value_map_bg: self.value_map_bg.as_ref(),
            value_map: self.value_map.as_ref(),
            quad_vb: &self.quad_vb,
            pool_buffer: &self.pool_buffer,
            x: self.x,
            y: self.y,
            style_index: self.style_index,
            color_value: self.color_value,
            size_value: self.size_value,
            texture_bg: self.texture_bg.as_ref(),
            third: self.third,
            view3d: self.view3d.clone(),
            segments: self.segments,
            order: self.order.clone(),
        }
    }
}

pub(in crate::renderer) struct PreparedPickRingLayer {
    pub(in crate::renderer) pipeline: wgpu::RenderPipeline,
    pub(in crate::renderer) transform_bg: wgpu::BindGroup,
    pub(in crate::renderer) style_bg: wgpu::BindGroup,
    pub(in crate::renderer) style_map_bg: Option<wgpu::BindGroup>,
    pub(in crate::renderer) value_map_bg: Option<wgpu::BindGroup>,
    pub(in crate::renderer) value_map: Option<data_render::PointValueMapBuffers>,
    pub(in crate::renderer) quad_vb: wgpu::Buffer,
    pub(in crate::renderer) pool_buffer: wgpu::Buffer,
    pub(in crate::renderer) x: ColumnHandle,
    pub(in crate::renderer) y: ColumnHandle,
    pub(in crate::renderer) style_index: Option<ColumnHandle>,
    pub(in crate::renderer) color_value: Option<ColumnHandle>,
    pub(in crate::renderer) size_value: Option<ColumnHandle>,
    pub(in crate::renderer) instance: u32,
    pub(in crate::renderer) third: Option<ColumnHandle>,
    pub(in crate::renderer) view3d: Option<data_render::surface_mesh::View3dBinding>,
    pub(in crate::renderer) segments: Option<[ColumnHandle; 2]>,
    pub(in crate::renderer) highlight: Option<u32>,
    pub(in crate::renderer) emit_rows: Option<data_render::HighlightEmit>,
}

pub(in crate::renderer) struct PreparedBarSelectionLayer {
    pub(in crate::renderer) kind: data_render::BarLayerKind,
    pub(in crate::renderer) pipeline: wgpu::RenderPipeline,
    pub(in crate::renderer) transform_bg: wgpu::BindGroup,
    pub(in crate::renderer) style_bg: wgpu::BindGroup,
    pub(in crate::renderer) style_map_bg: Option<wgpu::BindGroup>,
    pub(in crate::renderer) pool_buffer: wgpu::Buffer,
    pub(in crate::renderer) edges: ColumnHandle,
    pub(in crate::renderer) values: ColumnHandle,
    pub(in crate::renderer) instance: u32,
    pub(in crate::renderer) instances: u32,
    pub(in crate::renderer) category: Option<data_render::CategoryBarData>,
    pub(in crate::renderer) emit_styles: Option<data_render::BarHighlightStyles>,
    pub(in crate::renderer) emit_rows: Option<data_render::HighlightEmit>,
    pub(in crate::renderer) vertices: u32,
}

pub(in crate::renderer) struct PreparedFieldSelectionLayer {
    pub(in crate::renderer) pipeline: wgpu::RenderPipeline,
    pub(in crate::renderer) transform_bg: wgpu::BindGroup,
    pub(in crate::renderer) selection_bg: wgpu::BindGroup,
    pub(in crate::renderer) selection_charge: crate::gpu_memory::SharedCharge,
    pub(in crate::renderer) field_bg: wgpu::BindGroup,
    pub(in crate::renderer) charge: crate::gpu_memory::SharedCharge,
    pub(in crate::renderer) drawable: bool,
    pub(in crate::renderer) vertices: u32,
    pub(in crate::renderer) instances: std::ops::Range<u32>,
    /// A heat map cell's selection, for the cell emit (#792).
    pub(in crate::renderer) emit_cell: Option<data_render::DataSelectionGpu>,
}

pub(in crate::renderer) struct PreparedStarLayer {
    pub(in crate::renderer) pipeline: wgpu::RenderPipeline,
    pub(in crate::renderer) transform_bg: wgpu::BindGroup,
    pub(in crate::renderer) style_bg: wgpu::BindGroup,
    pub(in crate::renderer) texture_bg: wgpu::BindGroup,
    pub(in crate::renderer) star_bg: wgpu::BindGroup,
    pub(in crate::renderer) indirect: wgpu::Buffer,
}

/// Owned field layer. The grid table, level list, colourmap stops, lookup
/// metadata and `FieldParams` are all inside `field_bg`, which owns their
/// buffers — so the token needs nothing else to redraw the field.
pub(in crate::renderer) struct PreparedFieldLayer {
    pub(in crate::renderer) pipeline: wgpu::RenderPipeline,
    pub(in crate::renderer) transform_bg: wgpu::BindGroup,
    pub(in crate::renderer) style_bg: wgpu::BindGroup,
    pub(in crate::renderer) field_bg: wgpu::BindGroup,
    pub(in crate::renderer) charge: crate::gpu_memory::SharedCharge,
    pub(in crate::renderer) drawable: bool,
    /// `cols * rows` of the grid (#792).
    pub(in crate::renderer) cells: u64,
    /// The column pool the grid reads, for the cell emit (#792).
    pub(in crate::renderer) pool_buffer: wgpu::Buffer,
}

/// Owned triangle mesh layer (#210): a refcounted clone of the mesh's group
/// 2, which owns every table the draw reads.
pub(in crate::renderer) struct PreparedTriMeshLayer {
    pub(in crate::renderer) pipeline: wgpu::RenderPipeline,
    pub(in crate::renderer) transform_bg: wgpu::BindGroup,
    pub(in crate::renderer) style_bg: wgpu::BindGroup,
    pub(in crate::renderer) field_bg: wgpu::BindGroup,
    pub(in crate::renderer) charge: crate::gpu_memory::SharedCharge,
    pub(in crate::renderer) triangles: u32,
}

impl PreparedTriMeshLayer {
    pub(super) fn own(layer: data_render::tri_mesh::ColumnTriMeshLayer<'_>) -> Self {
        Self {
            pipeline: layer.pipeline.clone(),
            transform_bg: layer.transform_bg.clone(),
            style_bg: layer.style_bg,
            field_bg: layer.field_bg,
            charge: layer.charge.into_owned(),
            triangles: layer.triangles,
        }
    }

    /// Borrowed for a draw, through `transform` when a panel piece of a
    /// broken axis draws it.
    pub(super) fn borrow<'a>(
        &'a self,
        transform: Option<&'a wgpu::BindGroup>,
    ) -> data_render::tri_mesh::ColumnTriMeshLayer<'a> {
        data_render::tri_mesh::ColumnTriMeshLayer {
            pipeline: &self.pipeline,
            transform_bg: transform.unwrap_or(&self.transform_bg),
            style_bg: self.style_bg.clone(),
            field_bg: self.field_bg.clone(),
            charge: std::borrow::Cow::Borrowed(&self.charge),
            triangles: self.triangles,
        }
    }
}

/// Owned polygon layer (#650): a refcounted clone of the series' group 2.
pub(in crate::renderer) struct PreparedPolygonLayer {
    pub(in crate::renderer) pipeline: wgpu::RenderPipeline,
    pub(in crate::renderer) transform_bg: wgpu::BindGroup,
    pub(in crate::renderer) polygon_bg: wgpu::BindGroup,
    pub(in crate::renderer) charge: crate::gpu_memory::SharedCharge,
    pub(in crate::renderer) polygons: u32,
}

impl PreparedPolygonLayer {
    pub(super) fn own(layer: data_render::polygon::ColumnPolygonLayer<'_>) -> Self {
        Self {
            pipeline: layer.pipeline.clone(),
            transform_bg: layer.transform_bg.clone(),
            polygon_bg: layer.polygon_bg,
            charge: layer.charge.into_owned(),
            polygons: layer.polygons,
        }
    }

    /// Borrowed for a draw, through `transform` when a panel piece of a
    /// broken axis draws it.
    pub(super) fn borrow<'a>(
        &'a self,
        transform: Option<&'a wgpu::BindGroup>,
    ) -> data_render::polygon::ColumnPolygonLayer<'a> {
        data_render::polygon::ColumnPolygonLayer {
            pipeline: &self.pipeline,
            transform_bg: transform.unwrap_or(&self.transform_bg),
            polygon_bg: self.polygon_bg.clone(),
            charge: std::borrow::Cow::Borrowed(&self.charge),
            polygons: self.polygons,
        }
    }
}

/// Owned surface layer (a heatmap on a 3D chart): refcounted clones of the
/// field's group 2 and the surface's group 3.
pub(in crate::renderer) struct PreparedSurfaceLayer {
    pub(in crate::renderer) pipeline: wgpu::RenderPipeline,
    pub(in crate::renderer) transform_bg: wgpu::BindGroup,
    pub(in crate::renderer) style_bg: wgpu::BindGroup,
    pub(in crate::renderer) field_bg: wgpu::BindGroup,
    pub(in crate::renderer) surface_bg: wgpu::BindGroup,
    pub(in crate::renderer) vertices: u32,
    pub(in crate::renderer) instances: u32,
    pub(in crate::renderer) charge: crate::gpu_memory::SharedCharge,
    pub(in crate::renderer) surface_charge: crate::gpu_memory::SharedCharge,
}

pub(in crate::renderer) struct PreparedTernaryRegionLayer {
    pub(in crate::renderer) stencil: wgpu::RenderPipeline,
    pub(in crate::renderer) cover: wgpu::RenderPipeline,
    pub(in crate::renderer) transform_bg: wgpu::BindGroup,
    pub(in crate::renderer) region_bg: wgpu::BindGroup,
    pub(in crate::renderer) count: u32,
    pub(in crate::renderer) charge: crate::gpu_memory::SharedCharge,
    pub(in crate::renderer) ring_charge: crate::gpu_memory::SharedCharge,
}

impl PreparedTernaryRegionLayer {
    pub(super) fn own(layer: data_render::ternary_region::ColumnTernaryRegionLayer<'_>) -> Self {
        Self {
            stencil: layer.stencil.clone(),
            cover: layer.cover.clone(),
            transform_bg: layer.transform_bg.clone(),
            region_bg: layer.region_bg,
            count: layer.count,
            charge: layer.charge.into_owned(),
            ring_charge: layer.ring_charge.into_owned(),
        }
    }

    pub(super) fn borrow(&self) -> data_render::ternary_region::ColumnTernaryRegionLayer<'_> {
        data_render::ternary_region::ColumnTernaryRegionLayer {
            stencil: &self.stencil,
            cover: &self.cover,
            transform_bg: &self.transform_bg,
            region_bg: self.region_bg.clone(),
            count: self.count,
            charge: std::borrow::Cow::Borrowed(&self.charge),
            ring_charge: std::borrow::Cow::Borrowed(&self.ring_charge),
        }
    }
}

impl PreparedSurfaceLayer {
    pub(super) fn own(layer: data_render::surface_mesh::ColumnSurfaceLayer<'_>) -> Self {
        Self {
            pipeline: layer.pipeline.clone(),
            transform_bg: layer.transform_bg.clone(),
            style_bg: layer.style_bg,
            field_bg: layer.field_bg,
            surface_bg: layer.surface_bg,
            vertices: layer.vertices,
            instances: layer.instances,
            charge: layer.charge.into_owned(),
            surface_charge: layer.surface_charge.into_owned(),
        }
    }

    pub(super) fn borrow(&self) -> data_render::surface_mesh::ColumnSurfaceLayer<'_> {
        data_render::surface_mesh::ColumnSurfaceLayer {
            pipeline: &self.pipeline,
            transform_bg: &self.transform_bg,
            style_bg: self.style_bg.clone(),
            field_bg: self.field_bg.clone(),
            surface_bg: self.surface_bg.clone(),
            vertices: self.vertices,
            instances: self.instances,
            charge: std::borrow::Cow::Borrowed(&self.charge),
            surface_charge: std::borrow::Cow::Borrowed(&self.surface_charge),
        }
    }
}

/// Owned vector layer: refcounted clones of the group-2 state, like the field.
pub(in crate::renderer) struct PreparedVectorLayer {
    pub(in crate::renderer) pipeline: wgpu::RenderPipeline,
    pub(in crate::renderer) transform_bg: wgpu::BindGroup,
    pub(in crate::renderer) style_bg: wgpu::BindGroup,
    pub(in crate::renderer) vector_bg: wgpu::BindGroup,
    pub(in crate::renderer) charge: crate::gpu_memory::SharedCharge,
    pub(in crate::renderer) count: u32,
    /// Streamline arrowheads: the indirect arguments and the arc slot group.
    pub(in crate::renderer) indirect: Option<(wgpu::Buffer, wgpu::BindGroup)>,
    /// A 3D chart's arrows (#211): the camera group.
    pub(in crate::renderer) view3d: Option<data_render::surface_mesh::View3dBinding>,
    /// An edge series' picked edge (#669): its redraw pipeline, the
    /// selection style and the edge's instances.
    pub(in crate::renderer) selected:
        Option<(wgpu::RenderPipeline, wgpu::BindGroup, std::ops::Range<u32>)>,
    /// An edge series' highlighted row set (#651): the same parts.
    pub(in crate::renderer) highlighted:
        Option<(wgpu::RenderPipeline, wgpu::BindGroup, std::ops::Range<u32>)>,
}

impl PreparedVectorLayer {
    pub(super) fn own(layer: data_render::vector::ColumnVectorLayer<'_>) -> Self {
        Self {
            pipeline: layer.pipeline.clone(),
            transform_bg: layer.transform_bg.clone(),
            style_bg: layer.style_bg,
            vector_bg: layer.vector_bg,
            charge: layer.charge.into_owned(),
            count: layer.count,
            indirect: layer
                .indirect
                .map(|(buffer, slots)| (buffer.clone(), slots.clone())),
            view3d: layer.view3d,
            selected: layer
                .selected
                .map(|(pipeline, style_bg, instances)| (pipeline.clone(), style_bg, instances)),
            highlighted: layer
                .highlighted
                .map(|(pipeline, style_bg, instances)| (pipeline.clone(), style_bg, instances)),
        }
    }

    /// The borrowed layer, with `transform` in place of its own when given
    /// (a `Panels` piece, #200); a 3D layer keeps its own.
    pub(super) fn borrow_with<'a>(
        &'a self,
        transform: Option<&'a wgpu::BindGroup>,
    ) -> data_render::vector::ColumnVectorLayer<'a> {
        data_render::vector::ColumnVectorLayer {
            pipeline: &self.pipeline,
            transform_bg: transform
                .filter(|_| self.view3d.is_none())
                .unwrap_or(&self.transform_bg),
            style_bg: self.style_bg.clone(),
            vector_bg: self.vector_bg.clone(),
            charge: std::borrow::Cow::Borrowed(&self.charge),
            count: self.count,
            indirect: self
                .indirect
                .as_ref()
                .map(|(buffer, slots)| (buffer, slots)),
            view3d: self.view3d.clone(),
            selected: self
                .selected
                .as_ref()
                .map(|(pipeline, style_bg, instances)| {
                    (pipeline, style_bg.clone(), instances.clone())
                }),
            highlighted: self
                .highlighted
                .as_ref()
                .map(|(pipeline, style_bg, instances)| {
                    (pipeline, style_bg.clone(), instances.clone())
                }),
        }
    }
}

/// Owned contour layer. The group-2 tables, the lump charge and the label state
/// are refcounted, so the token draws from its own clones even after a later
/// prepare replaces the scratch they came from.
pub(in crate::renderer) struct PreparedContourLayer {
    pub(in crate::renderer) pipeline: wgpu::RenderPipeline,
    pub(in crate::renderer) transform_bg: wgpu::BindGroup,
    pub(in crate::renderer) style_bg: wgpu::BindGroup,
    pub(in crate::renderer) field_bg: wgpu::BindGroup,
    pub(in crate::renderer) charge: crate::gpu_memory::SharedCharge,
    pub(in crate::renderer) drawable: bool,
    pub(in crate::renderer) label: Option<PreparedContourLabel>,
}

/// Owned label layer. Same reasoning as the lines above: the pipeline, bind group
/// and buffers are refcounted clones, so a later prepare replacing the scratch
/// cannot pull them out from under a token that can still be painted.
pub(in crate::renderer) struct PreparedContourLabel {
    pub(in crate::renderer) pipeline: wgpu::RenderPipeline,
    pub(in crate::renderer) snapshot: crate::gpu_contour::ContourLabelSnapshot,
}

pub(in crate::renderer) struct PreparedBarLayer {
    pub(in crate::renderer) envelope: Option<data_render::bar_envelope::Snapshot>,
    pub(in crate::renderer) pipeline: wgpu::RenderPipeline,
    pub(in crate::renderer) transform_bg: wgpu::BindGroup,
    pub(in crate::renderer) style_bg: wgpu::BindGroup,
    pub(in crate::renderer) style_map_bg: Option<wgpu::BindGroup>,
    pub(in crate::renderer) pool_buffer: wgpu::Buffer,
    pub(in crate::renderer) edges: ColumnHandle,
    pub(in crate::renderer) values: ColumnHandle,
}

/// Owned category bar layer: its data group and the charge of its params.
pub(in crate::renderer) struct PreparedCategoryBarLayer {
    pub(in crate::renderer) kind: data_render::BarLayerKind,
    pub(in crate::renderer) pipeline: wgpu::RenderPipeline,
    /// The series' error bars (#902), drawn after its bars.
    pub(in crate::renderer) errors: Option<wgpu::RenderPipeline>,
    /// Whether the layer binds the panel's genomic group 0 (#645).
    pub(in crate::renderer) genomic: bool,
    pub(in crate::renderer) transform_bg: wgpu::BindGroup,
    pub(in crate::renderer) style_bg: wgpu::BindGroup,
    pub(in crate::renderer) data: data_render::CategoryBarData,
    pub(in crate::renderer) count: u32,
    pub(in crate::renderer) vertices: u32,
    /// A dimmed series' highlighted rows (#1040): their group 0, marked
    /// style and instance count.
    pub(in crate::renderer) lit: Option<(wgpu::BindGroup, wgpu::BindGroup, u32)>,
}

impl PreparedCategoryBarLayer {
    pub(super) fn new(layer: data_render::ColumnCategoryBarLayer<'_>) -> Self {
        Self {
            kind: layer.kind,
            pipeline: layer.pipeline.clone(),
            errors: layer.errors.cloned(),
            genomic: layer.genomic,
            transform_bg: layer.transform_bg.clone(),
            style_bg: layer.style_bg.clone(),
            data: layer.data,
            count: layer.count,
            vertices: layer.vertices,
            lit: layer
                .lit
                .map(|lit| (lit.transform_bg.clone(), lit.style_bg, lit.instances)),
        }
    }

    /// The layer bound to `piece`'s transform, its genomic group 0 for a
    /// genomic layer, or its own transform when `None` (a shifted `Panels`
    /// piece, #200).
    pub(super) fn layer_with<'a>(
        &'a self,
        piece: Option<super::prepared::PieceBinding<'a>>,
        lit_piece: Option<super::prepared::PieceBinding<'a>>,
    ) -> data_render::ColumnCategoryBarLayer<'a> {
        data_render::ColumnCategoryBarLayer {
            kind: self.kind,
            pipeline: &self.pipeline,
            errors: self.errors.as_ref(),
            genomic: self.genomic,
            transform_bg: super::prepared::piece_transform(piece, self.genomic)
                .unwrap_or(&self.transform_bg),
            style_bg: &self.style_bg,
            data: self.data.clone(),
            count: self.count,
            vertices: self.vertices,
            lit: self
                .lit
                .as_ref()
                .map(
                    |(transform_bg, style_bg, instances)| data_render::CategoryBarLit {
                        transform_bg: super::prepared::piece_transform(lit_piece, self.genomic)
                            .unwrap_or(transform_bg),
                        style_bg: style_bg.clone(),
                        instances: *instances,
                    },
                ),
        }
    }
}

/// Owned value label layer: the label group (uniform and atlas), the
/// category bar data it reads, and the selected label's box pipeline.
pub(in crate::renderer) struct PreparedValueLabelLayer {
    pub(in crate::renderer) pipeline: wgpu::RenderPipeline,
    pub(in crate::renderer) transform_bg: wgpu::BindGroup,
    pub(in crate::renderer) labels: data_render::ValueLabelData,
    pub(in crate::renderer) data: data_render::CategoryBarData,
    pub(in crate::renderer) selected: Option<(u32, wgpu::RenderPipeline)>,
}

pub(in crate::renderer) struct PreparedErrorBarLayer {
    pub(in crate::renderer) pipeline: wgpu::RenderPipeline,
    pub(in crate::renderer) transform_bg: wgpu::BindGroup,
    pub(in crate::renderer) style_bg: wgpu::BindGroup,
    pub(in crate::renderer) style_map_bg: Option<wgpu::BindGroup>,
    pub(in crate::renderer) pool_buffer: wgpu::Buffer,
    pub(in crate::renderer) x: ColumnHandle,
    pub(in crate::renderer) y: ColumnHandle,
    pub(in crate::renderer) err_y_lo: ColumnHandle,
    pub(in crate::renderer) err_y_hi: ColumnHandle,
    pub(in crate::renderer) err_x_lo: ColumnHandle,
    pub(in crate::renderer) err_x_hi: ColumnHandle,
    pub(in crate::renderer) style_index: Option<ColumnHandle>,
}

impl PreparedErrorBarLayer {
    pub(super) fn own(layer: ColumnErrorBarDraw<'_>) -> Self {
        Self {
            pipeline: layer.pipeline.clone(),
            transform_bg: layer.transform_bg.clone(),
            style_bg: layer.style_bg.clone(),
            style_map_bg: layer.style_map_bg.cloned(),
            pool_buffer: layer.pool_buffer.clone(),
            x: layer.x,
            y: layer.y,
            err_y_lo: layer.err_y_lo,
            err_y_hi: layer.err_y_hi,
            err_x_lo: layer.err_x_lo,
            err_x_hi: layer.err_x_hi,
            style_index: layer.style_index,
        }
    }

    pub(super) fn borrow_with<'a>(
        &'a self,
        transform: Option<&'a wgpu::BindGroup>,
    ) -> ColumnErrorBarDraw<'a> {
        ColumnErrorBarDraw {
            pipeline: &self.pipeline,
            transform_bg: transform.unwrap_or(&self.transform_bg),
            style_bg: &self.style_bg,
            style_map_bg: self.style_map_bg.as_ref(),
            pool_buffer: &self.pool_buffer,
            x: self.x,
            y: self.y,
            err_y_lo: self.err_y_lo,
            err_y_hi: self.err_y_hi,
            err_x_lo: self.err_x_lo,
            err_x_hi: self.err_x_hi,
            style_index: self.style_index,
        }
    }
}

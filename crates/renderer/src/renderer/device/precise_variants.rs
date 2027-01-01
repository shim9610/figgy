//! Creating the precise (unstyled) pipeline variants a frame's items need.

use super::*;

/// The precise pipelines a frame's items need, read from their configs,
/// series and picks before any pipeline is created: a set of each kind
/// family, indexed by its kind (#341).
struct PreciseNeeds {
    precise: [bool; PRECISE_PIPELINES],
    ternary: [bool; TERNARY_PIPELINES],
    genomic: [bool; GENOMIC_PIPELINES],
    ribbon: [bool; RIBBON_PIPELINES],
    view3d: [bool; VIEW3D_PIPELINES],
    highlight: [bool; HIGHLIGHT_PIPELINES],
    tri_mesh: [bool; data_render::tri_mesh::TriMeshPass::ALL.len()],
}

impl PreciseNeeds {
    fn has(&self, kind: PrecisePipeline) -> bool {
        self.precise[kind as usize]
    }

    /// Add `kind` when `needed`.
    fn add(&mut self, kind: PrecisePipeline, needed: bool) {
        self.precise[kind as usize] |= needed;
    }

    /// `products` are the frame's prepared panels, one per item, once the
    /// contour scratches have run. With them, a contour series that draws
    /// its labels needs only the labelled pass: the plain pass is its
    /// fallback when it has no label snapshot (`build_series_layers`, #465).
    /// Without them every contour needs the plain pass.
    fn scan(items: &[PanelDraw<'_>], products: Option<&[PreparedPanelProducts]>) -> Self {
        use PrecisePipeline as K;
        use data_render::tri_mesh::TriMeshPass;
        let mut needs = Self {
            precise: [false; PRECISE_PIPELINES],
            ternary: [false; TERNARY_PIPELINES],
            genomic: [false; GENOMIC_PIPELINES],
            ribbon: [false; RIBBON_PIPELINES],
            view3d: [false; VIEW3D_PIPELINES],
            highlight: [false; HIGHLIGHT_PIPELINES],
            tri_mesh: [false; TriMeshPass::ALL.len()],
        };
        // A selected grid cell or contour level draws through the field
        // selection, which compiles with its labelled twin.
        let mut field_selection = false;
        let mut contour_label = false;
        let mut field_selection_lit = false;
        for (item_index, item) in items.iter().enumerate() {
            // This item's field selection alone, for its lit twin below.
            let outer_field_selection = std::mem::take(&mut field_selection);
            let typed_picks = item
                .chart_config
                .picked_data
                .as_ref()
                .filter(|config| config.visible && !config.refs.is_empty());
            let typed_point = typed_picks.is_some_and(|config| {
                config
                    .refs
                    .iter()
                    .any(|picked| matches!(picked, PickedDataRef::Point { .. }))
            });
            let typed_bin = typed_picks.is_some_and(|config| {
                config
                    .refs
                    .iter()
                    .any(|picked| matches!(picked, PickedDataRef::HistogramBin { .. }))
            });
            if let Some(config) = typed_picks {
                needs.add(K::PickRing, typed_point);
                needs.add(K::BarSelection, typed_bin);
                field_selection |= config.refs.iter().any(|picked| {
                    matches!(
                        picked,
                        PickedDataRef::MatrixCell { .. } | PickedDataRef::ContourLevel { .. }
                    )
                });
            }
            // The area fill is drawn under every style's line with the one
            // precise area pipeline.
            // A genomic series' fill draws through its genomic entry (#645).
            for series in item.series {
                let fill =
                    series_has_line_fill(&item.chart_config.draw_style, &series.config.render_type);
                if series_on_genomic_axis(series.config) {
                    let kind = if series.config.x_segment_column.is_some() {
                        GenomicPipeline::AreaX
                    } else {
                        GenomicPipeline::AreaY
                    };
                    let compressed = crate::data_render::genomic_compressed(item.chart_config);
                    needs.genomic[kind.on(compressed) as usize] |= fill;
                } else {
                    needs.add(K::Area, fill);
                }
            }
            // A series that highlights rows rings them through the
            // highlight entry its point rings take (#651), as
            // `point_highlight_layer` picks it.
            let stylized = style_variant(&item.chart_config.draw_style).is_some();
            for series in item.series {
                if series.config.highlight_rows.is_some() {
                    if let Some(kind) = highlight_kind(item.chart_config, series, stylized) {
                        needs.highlight[kind as usize] = true;
                    }
                    if let Some(kind) = bar_highlight_kind(item.chart_config, series) {
                        needs.highlight[kind as usize] = true;
                        // A dimmed chart's highlighted bins (#1040) draw
                        // through the lit twin; whether a series is dimmed
                        // also depends on its set, so both are ready.
                        if item
                            .chart_config
                            .picked_data
                            .as_ref()
                            .is_some_and(|picked| !picked.rows_look.is_ring())
                        {
                            needs.highlight[kind.lit() as usize] = true;
                        }
                    }
                    // A dimmed series redraws its highlighted markers in
                    // their own style (#1040).
                    if item
                        .chart_config
                        .picked_data
                        .as_ref()
                        .is_some_and(|look| !look.rows_look.is_ring())
                        && let Some(kind) = rows_marker_kind(item.chart_config, series, false)
                    {
                        needs.highlight[kind as usize] = true;
                    }
                }
                // A draw order draws the markers through its own entry
                // (#1040).
                if series.config.draw_order.is_some()
                    && let Some(kind) = rows_marker_kind(item.chart_config, series, true)
                {
                    needs.highlight[kind as usize] = true;
                }
            }
            if style_variant(&item.chart_config.draw_style).is_some() {
                // A stylized chart is never dimmed (`RowsLookDrawStyle`).
                field_selection |= outer_field_selection;
                continue;
            }
            // Whether the panel has the camera its 3D entries draw with.
            let camera = item.chart_config.view_matrix().is_some();
            for (series_index, series) in item.series.iter().enumerate() {
                let primitives = effective_series_primitives(
                    &item.chart_config.draw_style,
                    &series.config.render_type,
                );
                // On a 3D chart a heatmap draws as a surface and a contour on
                // the box floor, through the surface pipelines
                // (`ensure_surface_pipelines`), and a series with a height
                // column through the 3D entries below: none of them draws
                // through a planar pipeline, so none is compiled (#453).
                let planar = item.chart_config.view_3d().is_none();
                // As the layers decide (`build_series_layers_with_columns`):
                // a height column draws through the 3D entries when the
                // panel has a camera, and through the planar ones otherwise.
                let planar_series = !(camera && series.config.z_column.is_some());
                // A heat map with a cell style draws through its own entry
                // (#827); a plain one keeps the plain field pipeline.
                let field =
                    primitives.field && (planar || !draws_surface(&series.config.render_type));
                let cell_style =
                    crate::renderer::series::extract_field_fill(&series.config.render_type)
                        .is_some_and(|fill| fill.has_cell_style());
                needs.add(K::Field, field && !cell_style);
                needs.add(K::FieldCellStyle, field && cell_style);
                // A contour is the field quad through a different fragment entry
                // point, so it needs no line pipeline at all any more.
                // A series with a label snapshot draws through the labelled
                // pass; any other contour, the fallback included, through
                // the plain one (#465).
                let labelled = products.is_some_and(|products| {
                    products
                        .get(item_index)
                        .and_then(|panel| panel.contour.series.get(series_index))
                        .and_then(|series| series.scratch.as_ref())
                        .is_some_and(|scratch| scratch.label.is_some())
                });
                needs.add(K::Contour, primitives.contour && planar && !labelled);
                // A mesh on a 3D chart draws through the surface pipelines
                // (`ensure_surface_pipelines`), not the flat mesh ones.
                let mesh_flat = planar;
                needs.tri_mesh[TriMeshPass::Fill as usize] |= primitives.mesh && mesh_flat;
                needs.tri_mesh[TriMeshPass::Contour as usize] |=
                    primitives.mesh_contour && mesh_flat;
                // A picked triangle or level redraws through the mesh's
                // selection entry (#210).
                needs.tri_mesh[TriMeshPass::Selection as usize] |= (primitives.mesh
                    || primitives.mesh_contour)
                    && mesh_flat
                    && (series.config.highlight_rows.is_some()
                        || typed_picks.is_some_and(|config| {
                            config.refs.iter().any(|picked| {
                                matches!(
                                    picked,
                                    PickedDataRef::MeshTriangle { .. }
                                        | PickedDataRef::ContourLevel { .. }
                                )
                            })
                        }));
                // A field or grid vector outlines the cells it highlights
                // through the field selection entries (#651).
                field_selection |= series.config.highlight_rows.is_some()
                    && registry::SelectionRowSpace::of(&series.config.render_type)
                        == registry::SelectionRowSpace::Cells;
                // A genomic series' stroke draws through its genomic entry
                // (#645).
                let genomic_series = series_on_genomic_axis(series.config);
                // A solid monotonic line strokes through the monotonic
                // column stroke (#999), not the precise line.
                let column_stroke = monotonic_column_stroke(item.chart_config, series.config);
                needs.highlight[HighlightPipeline::MonotonicStroke as usize] |=
                    primitives.line && column_stroke;
                needs.add(
                    K::Line,
                    primitives.line && planar_series && !genomic_series && !column_stroke,
                );
                // Streamline arrowheads draw through the path vector pipeline.
                needs.add(
                    K::VectorPath,
                    primitives.line
                        && series
                            .config
                            .render_type
                            .streamlines()
                            .is_some_and(|streamlines| streamlines.arrows.is_some()),
                );
                needs.add(
                    K::LineMapped,
                    primitives.line
                        && series
                            .config
                            .render_type
                            .streamlines()
                            .is_some_and(|streamlines| streamlines.color_map.is_some()),
                );
                contour_label |= primitives.contour
                    && planar
                    && series_wants_contour_labels(&series.config.render_type);
                // A parallel series' rows, and the picked row's redraw when
                // a point is picked (#141).
                needs.add(K::LineParallel, primitives.parallel);
                needs.add(
                    K::LineParallelSelection,
                    primitives.parallel && (typed_point || series.config.highlight_rows.is_some()),
                );
                // A tree's edges (coloured by node from their own entry,
                // #664), its tip leaders (their own entry, #664), markers
                // and wedges, and the picked subtree's or highlighted nodes'
                // redraw (#646, #651).
                let tree = series.config.render_type.tree();
                let colored = tree.is_some_and(|tree| tree.node_colors.is_some());
                let leaders = tree.is_some_and(|tree| tree.tip_leaders.is_some());
                needs.add(K::Tree, primitives.tree && !colored);
                needs.add(K::TreeLeader, primitives.tree && leaders);
                needs.add(K::TreeColored, primitives.tree && colored);
                needs.add(K::TreeDot, primitives.tree);
                needs.add(K::TreeWedge, primitives.tree);
                needs.add(
                    K::TreeSelection,
                    primitives.tree && (typed_point || series.config.highlight_rows.is_some()),
                );
                needs.add(K::Scatter, primitives.scatter && planar_series);
                needs.add(K::Bar, primitives.bar);
                // A letter bar series draws through the letter bar module
                // (#671); its pick and highlight are the bars'.
                let letter = series
                    .config
                    .render_type
                    .category_bars()
                    .is_some_and(|b| b.letter.is_some());
                needs.add(K::CategoryBar, primitives.category_bars && !letter);
                needs.add(K::CategoryBarLetter, primitives.category_bars && letter);
                // A category family series outlines the rows it highlights
                // through its selection entries (#651).
                let outlined = typed_bin || series.config.highlight_rows.is_some();
                needs.add(
                    K::CategoryBarSelection,
                    primitives.category_bars && outlined,
                );
                needs.add(K::BoxPlot, primitives.box_plot);
                needs.add(K::BoxPlotSelection, primitives.box_plot && outlined);
                // Range bars on a genomic value axis draw through their
                // genomic entries (#645).
                // On a polar chart they are sectors, through entries of their
                // own (#666).
                let polar_range = primitives.range_bars && item.chart_config.polar().is_some();
                let plain_range = primitives.range_bars && !series_on_genomic_axis(series.config);
                needs.add(K::RangeBar, plain_range && !polar_range);
                needs.add(
                    K::RangeBarSelection,
                    plain_range && !polar_range && outlined,
                );
                needs.add(K::RangeBarPolar, plain_range && polar_range);
                needs.add(
                    K::RangeBarPolarSelection,
                    plain_range && polar_range && outlined,
                );
                // Error bars on bars (#902): through their own entries.
                let bar_errors = series
                    .config
                    .render_type
                    .category_bars()
                    .is_some_and(|b| b.errors.is_some());
                needs.add(K::CategoryBarErrors, primitives.category_bars && bar_errors);
                let range_errors = series
                    .config
                    .render_type
                    .range_bars()
                    .is_some_and(|b| b.errors.is_some());
                needs.add(
                    K::RangeBarErrors,
                    plain_range && !polar_range && range_errors,
                );
                needs.add(K::RangeLink, primitives.range_links);
                needs.add(K::RangeLinkSelection, primitives.range_links && outlined);
                needs.add(K::Violin, primitives.violin);
                needs.add(K::ViolinSelection, primitives.violin && outlined);
                needs.add(K::BoxPoints, primitives.box_points);
                needs.add(K::BoxPointSelection, primitives.box_points && typed_point);
                needs.add(K::TileMatrix, primitives.tile_matrix);
                needs.add(
                    K::TileMatrixSelection,
                    primitives.tile_matrix
                        && (typed_point || series.config.highlight_rows.is_some()),
                );
                // Value labels compile with any label the series can show;
                // `Emphasized` radar labels with or without a selection.
                // Each label kind has its own pipelines (#626).
                if let Some((draw, selection)) =
                    data_render::value_label_kind(&series.config.render_type, true)
                        .and_then(|(kind, _)| K::value_label(kind))
                {
                    needs.add(draw, true);
                    needs.add(
                        selection,
                        typed_picks.is_some_and(|config| {
                            config.refs.iter().any(|picked| {
                                matches!(picked, PickedDataRef::ValueLabel { series_id, .. }
                                    if *series_id == series.config.series_id)
                            })
                        }),
                    );
                }
                let vector_3d = item.chart_config.drawn_z_column(series.config).is_some()
                    && extract_vector(&series.config.render_type).is_some();
                if primitives.vector
                    && !vector_3d
                    && let Some((components, _)) = extract_vector(&series.config.render_type)
                {
                    match components.grid() {
                        Some(_) => needs.add(K::VectorGrid, true),
                        None => needs.add(K::VectorPoints, true),
                    }
                    // A selected grid cell draws through the field selection
                    // pipeline; a selected point anchor through the ring.
                }
                // An edge series' edges, and the picked edge's redraw
                // (#669).
                let edges = primitives.vector && series.config.render_type.edges().is_some();
                needs.add(K::VectorEdges, edges);
                needs.add(
                    K::VectorEdgesSelection,
                    edges
                        && (series.config.highlight_rows.is_some()
                            || typed_picks.is_some_and(|config| {
                                config.refs.iter().any(|picked| {
                                    matches!(picked, PickedDataRef::Edge { series_id, .. }
                                    if *series_id == series.config.series_id)
                                })
                            })),
                );
                field_selection |= primitives.vector
                    && typed_picks.is_some_and(|config| {
                        config
                            .refs
                            .iter()
                            .any(|picked| matches!(picked, PickedDataRef::MatrixCell { .. }))
                    });
                needs.add(
                    K::BarMapped,
                    primitives.bar && series.style.bar_map.is_some(),
                );
                // The outline takes the mapped entry exactly when the draw does.
                needs.add(
                    K::BarSelectionMapped,
                    primitives.bar && series.style.bar_map.is_some() && typed_bin,
                );
                needs.add(K::Errorbar, has_errorbar(&series.config.render_type));
                needs.add(K::ErrorbarStem, has_stem(&series.config.render_type));
                // `has_index` only means a style-index column is bound.
                // Sparse `*_style_overrides` still need the mapped shader.
                if primitives.scatter && series.style.scatter_map.is_some() {
                    needs.add(K::ScatterMapped, true);
                    needs.add(K::PickRingMapped, typed_point);
                }
                // A ternary series draws through the ternary entries.
                if series.config.render_type.ternary_c_column().is_some() {
                    let mapped = series.style.scatter_map.is_some();
                    let ring = typed_point;
                    let ternary = &mut needs.ternary;
                    ternary[TernaryPipeline::Line as usize] |= primitives.line;
                    ternary[TernaryPipeline::Scatter as usize] |= primitives.scatter && !mapped;
                    ternary[TernaryPipeline::ScatterMapped as usize] |=
                        primitives.scatter && mapped;
                    // A line-only series' anchors ring through the same
                    // entries as markers do.
                    let anchors = primitives.scatter || primitives.line;
                    ternary[TernaryPipeline::Ring as usize] |= anchors && !mapped && ring;
                    ternary[TernaryPipeline::RingMapped as usize] |= anchors && mapped && ring;
                }
                // A series on a genomic axis draws through the genomic
                // entries (#645).
                let compressed = crate::data_render::genomic_compressed(item.chart_config);
                if series_on_genomic_axis(series.config) {
                    let mapped = series.style.scatter_map.is_some();
                    let ring = typed_point;
                    let genomic = &mut needs.genomic;
                    genomic[GenomicPipeline::Scatter.on(compressed) as usize] |=
                        primitives.scatter && !mapped;
                    genomic[GenomicPipeline::ScatterMapped.on(compressed) as usize] |=
                        primitives.scatter && mapped;
                    // A line-only series' anchors ring through the same
                    // entries as markers do.
                    let anchors = primitives.scatter || primitives.line;
                    genomic[GenomicPipeline::Ring.on(compressed) as usize] |=
                        anchors && !mapped && ring;
                    genomic[GenomicPipeline::RingMapped.on(compressed) as usize] |=
                        anchors && mapped && ring;
                    let line = if series.config.x_segment_column.is_some() {
                        GenomicPipeline::LineX
                    } else {
                        GenomicPipeline::LineY
                    };
                    genomic[line.on(compressed) as usize] |= primitives.line;
                    let polar = item.chart_config.polar().is_some();
                    let (bars, selection) = if polar {
                        (
                            GenomicPipeline::RangeBarPolar,
                            GenomicPipeline::RangeBarPolarSelection,
                        )
                    } else {
                        (
                            GenomicPipeline::RangeBar,
                            GenomicPipeline::RangeBarSelection,
                        )
                    };
                    genomic[bars.on(compressed) as usize] |= primitives.range_bars;
                    genomic[selection.on(compressed) as usize] |= primitives.range_bars && outlined;
                }
                // A ribbon draws through its own module (#649), the genomic
                // one along a genomic axis; its highlight when a link is
                // picked.
                if primitives.ribbon {
                    needs.ribbon
                        [RibbonPipeline::for_series(false, series.config, compressed) as usize] =
                        true;
                    needs.ribbon
                        [RibbonPipeline::for_series(true, series.config, compressed) as usize] |=
                        typed_bin || series.config.highlight_rows.is_some();
                }
                needs.add(
                    K::ErrorbarMapped,
                    has_errorbar(&series.config.render_type) && series.style.errorbar_map.is_some(),
                );
                // A scatter or line series on a 3D chart draws through the
                // 3D entries (#132); its picks compile when it is picked.
                if item.chart_config.view_3d().is_some() && series.config.z_column.is_some() {
                    let mapped = series.style.scatter_map.is_some();
                    let ring = typed_point;
                    let view3d = &mut needs.view3d;
                    view3d[View3dPipeline::Line as usize] |= primitives.line;
                    view3d[View3dPipeline::Scatter as usize] |= primitives.scatter && !mapped;
                    view3d[View3dPipeline::ScatterMapped as usize] |= primitives.scatter && mapped;
                    view3d[View3dPipeline::Ring as usize] |= primitives.scatter && !mapped && ring;
                    view3d[View3dPipeline::RingMapped as usize] |=
                        primitives.scatter && mapped && ring;
                }
                // A point vector on a 3D chart draws its arrows through the
                // camera (#211); its picked anchor through the 3D ring.
                if vector_3d {
                    needs.view3d[View3dPipeline::Vector as usize] |= primitives.vector;
                    needs.view3d[View3dPipeline::Ring as usize] |= primitives.vector && typed_point;
                }
            }
            // A dimmed chart's highlighted cells (#1040) are painted
            // through their own entry.
            field_selection_lit |= item
                .chart_config
                .picked_data
                .as_ref()
                .is_some_and(|picked| !picked.rows_look.is_ring())
                && field_selection;
            field_selection |= outer_field_selection;
        }
        needs.add(K::FieldSelection, field_selection);
        needs.add(K::FieldSelectionLit, field_selection_lit);
        needs.add(K::FieldSelectionLabelled, field_selection);
        needs.add(K::ContourLabelled, contour_label);
        needs.add(K::ContourLabel, contour_label);
        needs
    }
}

/// The highlight entry (#651) the point rings of `series` take on a chart
/// of `config`, as `point_highlight_layer` picks it: `None` when the series
/// draws no point anchor (a marker, a line vertex or a point vector's
/// anchor).
pub(in crate::renderer) fn highlight_kind(
    config: &Config,
    series: &Series<'_>,
    stylized: bool,
) -> Option<HighlightPipeline> {
    let rt = &series.config.render_type;
    let primitives = effective_series_primitives(&config.draw_style, rt);
    let vector_points = primitives.vector
        && extract_vector(rt).is_some_and(|(components, _)| components.grid().is_none());
    if !(primitives.line || primitives.scatter || vector_points) {
        return None;
    }
    // A monotonic line's samples: their pixel columns' spans (#271).
    if series.config.monotonic().is_some() {
        return Some(HighlightPipeline::Monotonic);
    }
    let mapped = !stylized && series.style.scatter_map.is_some();
    let view3d = config.view_matrix().is_some()
        && series.config.z_column.is_some()
        && (primitives.scatter || primitives.vector);
    Some(HighlightPipeline::of(
        mapped,
        !view3d && rt.ternary_c_column().is_some(),
        view3d,
        !view3d && series_on_genomic_axis(series.config),
    ))
}

/// The row-set marker pipeline (#1040) `series` draws its markers through:
/// a dimmed series' highlighted rows, or with `order` its draw order. The
/// kind of its point ring ([`highlight_kind`]) with the marker entries;
/// `None` for a series without markers or on a stylized chart, which
/// refuses both.
pub(in crate::renderer) fn rows_marker_kind(
    config: &Config,
    series: &Series<'_>,
    order: bool,
) -> Option<HighlightPipeline> {
    let rt = &series.config.render_type;
    if !config.draw_style.is_precise()
        || !effective_series_primitives(&config.draw_style, rt).scatter
        || extract_scatter(rt).is_none()
        || series.config.monotonic().is_some()
    {
        return None;
    }
    HighlightPipeline::marker(highlight_kind(config, series, false)?, order)
}

/// Whether `series` strokes through the monotonic column stroke (#999,
/// `monotonic_stroke_entry.wgsl`): a monotonic line, solid, on a chart
/// drawn in the precise style. A dashed monotonic line keeps the precise
/// stroke's segments, whose dash phase runs along each of them, and a
/// styled chart its style's own stroke.
pub(in crate::renderer) fn monotonic_column_stroke(
    config: &Config,
    series: &crate::data_config::SeriesConfig,
) -> bool {
    cfg!(feature = "monotonic")
        && config.draw_style.is_precise()
        && series.monotonic().is_some_and(|monotonic| {
            matches!(
                monotonic.line.line_style,
                crate::line::LineStylePreset::Solid
            )
        })
}

/// Whether a line stroke draws as one shape (#1028): its pieces' coverage
/// gathered with `max`, then its colour blended once. A translucent line
/// always does, so where it crosses itself or its pieces overlap it is not
/// darker; an opaque one once its pieces overlap: when it has at least a
/// quarter as many segments as the plot area's width and height in logical
/// pixels together. The count is the series' own, not the part in view,
/// so zooming never changes the choice; only the data's length, the
/// layout or the colour does.
pub(in crate::renderer) fn line_drawn_as_shape(
    config: &Config,
    opacity: f32,
    points: usize,
) -> bool {
    if !(opacity > 0.0) || points < 2 {
        return false;
    }
    if opacity < 1.0 {
        return true;
    }
    let Ok(area) = config.data_area() else {
        return false;
    };
    let reach = u64::from(area.0.width) + u64::from(area.0.height);
    (points as u64 - 1).saturating_mul(4) >= reach
}

/// The highlight entry a histogram's highlighted bins take (#651), as
/// `histogram_highlight_layer` picks it; `None` for any other series.
pub(in crate::renderer) fn bar_highlight_kind(
    config: &Config,
    series: &Series<'_>,
) -> Option<HighlightPipeline> {
    let primitives = effective_series_primitives(&config.draw_style, &series.config.render_type);
    primitives.bar.then(|| {
        if series.style.bar_map.is_some() {
            HighlightPipeline::BarMapped
        } else {
            HighlightPipeline::Bar
        }
    })
}

/// Whether `series` is placed on a genomic axis (#645): it names a segment
/// column, which validation accepts only for a genomic axis. Always `false`
/// without the `genomic` feature, whose validation refuses the axis.
pub(in crate::renderer) fn series_on_genomic_axis(
    series: &crate::data_config::SeriesConfig,
) -> bool {
    cfg!(feature = "genomic")
        && (series.x_segment_column.is_some() || series.y_segment_column.is_some())
}

/// Whether `series` is a ribbon series placed by a flow (#678): it draws
/// through the flow ribbon module.
#[cfg_attr(not(feature = "ribbon"), allow(dead_code))]
pub(in crate::renderer) fn ribbon_is_flow(series: &crate::data_config::SeriesConfig) -> bool {
    cfg!(feature = "ribbon")
        && series
            .render_type
            .ribbon()
            .is_some_and(|ribbon| ribbon.flow.is_some())
}

/// Whether `series` is a ribbon whose intervals run along a genomic axis
/// (#649, #645): its ends name segment columns, which validation accepts
/// only for a genomic axis. Always `false` without both features.
pub(in crate::renderer) fn ribbon_on_genomic_axis(
    series: &crate::data_config::SeriesConfig,
) -> bool {
    cfg!(all(feature = "ribbon", feature = "genomic"))
        && series
            .render_type
            .ribbon()
            .is_some_and(|ribbon| ribbon.source.segment.is_some())
}

impl TargetPipelines {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::renderer) fn ensure_precise_variants_for_items(
        &mut self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        transform_bgl: &wgpu::BindGroupLayout,
        style_bgl: &wgpu::BindGroupLayout,
        per_point_style_map_bgl: &wgpu::BindGroupLayout,
        point_value_map_bgl: &wgpu::BindGroupLayout,
        [surface_bgl, view3d_value_map_bgl]: [&wgpu::BindGroupLayout; 2],
        data_selection_bgl: &wgpu::BindGroupLayout,
        field_bgl: &wgpu::BindGroupLayout,
        vector_bgl: &wgpu::BindGroupLayout,
        star_data_bgl: &wgpu::BindGroupLayout,
        category_bar_data_bgl: &wgpu::BindGroupLayout,
        parallel_bgl: &wgpu::BindGroupLayout,
        label_pipelines: Option<&crate::gpu_contour::ContourLabelPipelines>,
        surface_format: wgpu::TextureFormat,
        items: &[PanelDraw<'_>],
        products: Option<&[PreparedPanelProducts]>,
    ) {
        let needs = PreciseNeeds::scan(items, products);
        let layouts = PreciseLayouts {
            device,
            cache,
            transform_bgl,
            style_bgl,
            per_point_style_map_bgl,
            point_value_map_bgl,
            data_selection_bgl,
            field_bgl,
            vector_bgl,
            category_bar_data_bgl,
            parallel_bgl,
            star_data_bgl,
            label_pipelines,
            surface_format,
        };
        for kind in PrecisePipeline::ALL {
            if needs.has(kind) {
                self.ensure_precise(kind, &layouts);
            }
        }
        #[cfg(feature = "bar")]
        if needs.has(PrecisePipeline::Bar) || needs.has(PrecisePipeline::BarMapped) {
            self.ensure_bar_envelope(&layouts);
        }
        for pass in data_render::tri_mesh::TriMeshPass::ALL {
            if needs.tri_mesh[pass as usize] {
                self.ensure_tri_mesh_pass(
                    device,
                    cache,
                    layouts.tri_mesh(pass),
                    surface_format,
                    pass,
                );
            }
        }
        for kind in TernaryPipeline::ALL {
            if needs.ternary[kind as usize] {
                self.ensure_ternary(kind, &layouts);
            }
        }
        for kind in GenomicPipeline::ALL {
            if needs.genomic[kind as usize] {
                self.ensure_genomic(kind, &layouts);
            }
        }
        for kind in HighlightPipeline::ALL {
            if needs.highlight[kind as usize] {
                self.ensure_highlight(
                    kind,
                    device,
                    cache,
                    [
                        transform_bgl,
                        per_point_style_map_bgl,
                        point_value_map_bgl,
                        surface_bgl,
                        view3d_value_map_bgl,
                    ],
                    surface_format,
                );
            }
        }
        for kind in RibbonPipeline::ALL {
            if needs.ribbon[kind as usize] {
                self.ensure_ribbon(kind, &layouts);
            }
        }
        for kind in View3dPipeline::ALL {
            if needs.view3d[kind as usize] {
                self.ensure_view3d_pass(
                    device,
                    cache,
                    [
                        transform_bgl,
                        style_bgl,
                        per_point_style_map_bgl,
                        surface_bgl,
                        view3d_value_map_bgl,
                        vector_bgl,
                    ],
                    surface_format,
                    kind,
                );
            }
        }
    }
}

impl TargetPipelines {
    /// Create the lane variants (#630) the last layer build missed, over
    /// the layouts [`Self::ensure_precise_variants_for_items`] takes.
    /// Returns whether it created any.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::renderer) fn ensure_missed_lanes_for_items(
        &mut self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        transform_bgl: &wgpu::BindGroupLayout,
        style_bgl: &wgpu::BindGroupLayout,
        per_point_style_map_bgl: &wgpu::BindGroupLayout,
        point_value_map_bgl: &wgpu::BindGroupLayout,
        [surface_bgl, view3d_value_map_bgl]: [&wgpu::BindGroupLayout; 2],
        data_selection_bgl: &wgpu::BindGroupLayout,
        field_bgl: &wgpu::BindGroupLayout,
        vector_bgl: &wgpu::BindGroupLayout,
        star_data_bgl: &wgpu::BindGroupLayout,
        category_bar_data_bgl: &wgpu::BindGroupLayout,
        parallel_bgl: &wgpu::BindGroupLayout,
        label_pipelines: Option<&crate::gpu_contour::ContourLabelPipelines>,
        surface_format: wgpu::TextureFormat,
    ) -> bool {
        let layouts = PreciseLayouts {
            device,
            cache,
            transform_bgl,
            style_bgl,
            per_point_style_map_bgl,
            point_value_map_bgl,
            data_selection_bgl,
            field_bgl,
            vector_bgl,
            category_bar_data_bgl,
            parallel_bgl,
            star_data_bgl,
            label_pipelines,
            surface_format,
        };
        self.ensure_missed_lanes(
            &layouts,
            [
                transform_bgl,
                style_bgl,
                per_point_style_map_bgl,
                surface_bgl,
                view3d_value_map_bgl,
                vector_bgl,
            ],
        )
    }
}

/// The render pipelines a style draws every series of a chart through, by
/// label (#299): a style's set is compiled whole (`create_style_set`).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn style_pipeline_labels(key: StyleKey) -> &'static [&'static str] {
    match key {
        StyleKey::Sketch => &[
            "figgy line styled pipeline",
            "figgy scatter styled pipeline",
            "figgy errorbar styled pipeline",
            "figgy stem pipeline",
        ],
        StyleKey::Milkyway => &[
            "figgy milkyway ribbon pipeline",
            "figgy milkyway stars pipeline",
            "figgy milkyway planets pipeline",
            "figgy milkyway jets pipeline",
        ],
        StyleKey::Constellation => &[
            "figgy point constellation line pipeline",
            "figgy point constellation stars pipeline",
        ],
    }
}

impl PreciseNeeds {
    /// The labels of the render pipelines these needs create, as the
    /// pipeline constructors name them, the histogram envelope, the
    /// triangle mesh, ternary and 3D entries included. A labelled contour
    /// waits for its labelled pass only, and a selection's labelled twin is
    /// not waited for.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    fn labels(&self, mut each: impl FnMut(&'static str)) {
        use PrecisePipeline as K;
        for kind in PrecisePipeline::ALL {
            let waited = match kind {
                K::Contour => !self.has(K::ContourLabelled),
                K::FieldSelectionLabelled => false,
                _ => true,
            };
            if self.has(kind) && waited {
                each(kind.label());
            }
        }
        #[cfg(feature = "bar")]
        if self.has(K::Bar) || self.has(K::BarMapped) {
            each("histogram envelope fill");
            // The envelope's compute pass, created with the fill.
            each(data_render::bar_envelope::ENVELOPE_SCAN_LABEL);
        }
        for pass in data_render::tri_mesh::TriMeshPass::ALL {
            if self.tri_mesh[pass as usize] {
                each(pass.label());
            }
        }
        for kind in TernaryPipeline::ALL {
            if self.ternary[kind as usize] {
                each(kind.label());
            }
        }
        for kind in GenomicPipeline::ALL {
            if self.genomic[kind as usize] {
                each(kind.label());
            }
        }
        for kind in RibbonPipeline::ALL {
            if self.ribbon[kind as usize] {
                each(kind.label());
            }
        }
        for kind in View3dPipeline::ALL {
            if self.view3d[kind as usize] {
                each(kind.label());
            }
        }
        for kind in HighlightPipeline::ALL {
            if self.highlight[kind as usize] {
                each(kind.label());
            }
        }
    }
}

/// The labels of the render pipelines the frame needs to draw `series` on
/// a chart of `config` (#299): what [`PreciseNeeds::scan`] finds for that
/// series alone, or the whole set of a drawing style. A browser frame leaves
/// the series out until every one of them has compiled.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(in crate::renderer) fn series_pipeline_labels(
    view: &ChartView,
    config: &Config,
    series: &Series<'_>,
    each: impl FnMut(&'static str),
) {
    let item = PanelDraw {
        view,
        chart_config: config,
        series: std::slice::from_ref(series),
        bar_slots: BarSlotScope::Panel,
    };
    items_pipeline_labels(std::slice::from_ref(&item), each);
}

/// The labels of the render pipelines a draw of `items` needs (#299): what
/// [`PreciseNeeds::scan`] finds, the whole set of each drawing style, and
/// every pass of the 3D surfaces and ternary region fills, which their own
/// ensure paths create at once. A label can come more than once.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(in crate::renderer) fn items_pipeline_labels(
    items: &[PanelDraw<'_>],
    mut each: impl FnMut(&'static str),
) {
    PreciseNeeds::scan(items, None).labels(&mut each);
    for item in items {
        let config = item.chart_config;
        if let Some(variant) = style_variant(&config.draw_style) {
            for label in style_pipeline_labels(variant.key) {
                each(label);
            }
        }
        for series in item.series {
            let render_type = &series.config.render_type;
            if config.view_3d().is_some() {
                use data_render::surface_mesh::{SurfaceInput, SurfacePass};
                if draws_surface(render_type) || draws_floor(render_type) {
                    for pass in SurfacePass::ALL {
                        each(pass.label(SurfaceInput::Grid));
                    }
                }
                if draws_mesh_surface(render_type) || draws_mesh_floor(render_type) {
                    for pass in SurfacePass::ALL {
                        each(pass.label(SurfaceInput::Mesh));
                    }
                }
            }
            // A molecule on a 3D panel (#560): the pipelines
            // `ensure_molecule_pipelines` creates for it.
            if render_type.molecule().is_some() {
                let single = PanelDraw {
                    view: item.view,
                    chart_config: config,
                    series: std::slice::from_ref(series),
                    bar_slots: BarSlotScope::Panel,
                };
                for pass in data_render::molecule::MoleculePass::ALL {
                    if super::draws_molecule_pass(&single, pass) {
                        each(pass.label());
                    }
                }
            }
            // A cartoon on a 3D panel (#562): the pipelines
            // `ensure_cartoon_pipelines` creates for it.
            if render_type.cartoon().is_some() {
                let single = PanelDraw {
                    view: item.view,
                    chart_config: config,
                    series: std::slice::from_ref(series),
                    bar_slots: BarSlotScope::Panel,
                };
                for pass in data_render::cartoon::CartoonPass::ALL {
                    if super::draws_cartoon_pass(&single, pass) {
                        each(pass.label());
                    }
                }
            }
            // A polygon series (#650): the passes `ensure_polygon_pipelines`
            // creates for it.
            if render_type.polygons().is_some() || render_type.fish().is_some() {
                let single = PanelDraw {
                    view: item.view,
                    chart_config: config,
                    series: std::slice::from_ref(series),
                    bar_slots: BarSlotScope::Panel,
                };
                for pass in data_render::polygon::PolygonPass::ALL {
                    if super::draws_polygon_pass(&single, pass) {
                        each(pass.label());
                    }
                }
            }
            if config.ternary().is_some() && render_type.ternary_region().is_some() {
                for pass in data_render::ternary_region::TernaryRegionPass::ALL {
                    each(pass.label());
                }
                // The ring-start scan the region's draw dispatches first.
                each(data_render::ternary_region::RING_SCAN_LABEL);
            }
            // The compute passes the frame's preparation dispatches: the
            // contour label anchors and the arc prefix scan.
            if effective_series_primitives(&config.draw_style, render_type).contour
                && crate::renderer::prepare::series_wants_contour_labels(render_type)
            {
                for label in crate::gpu_contour::CONTOUR_ANCHOR_LABELS {
                    each(label);
                }
            }
            if crate::renderer::prepare::series_arc_need(&config.draw_style, series).0 {
                each(data_render::line_arc::ARC_SCAN_LABEL);
                // A 3D chart's line measures its chords through the camera
                // (`prepare_arc_items`), and only it waits for that entry
                // (#453).
                if render_type.ternary_c_column().is_none()
                    && series.config.z_column.is_some()
                    && config.view_matrix().is_some()
                {
                    each(data_render::line_arc::ARC_SCAN_3D_LABEL);
                }
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod label_tests {
    /// Every label a frame waits for names render or compute pipelines the
    /// browser contract compiles in the background, so no series waits for
    /// a compile that is never issued.
    #[test]
    fn every_waited_label_is_a_contract_pipeline() {
        let contract: serde_json::Value =
            serde_json::from_str(include_str!("../../shader_pipeline_contract.json")).unwrap();
        let labels: Vec<String> = contract["pipelines"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["kind"] == "render" || p["kind"] == "compute")
            .filter_map(|p| p["descriptor"]["label"].as_str().map(str::to_owned))
            .collect();
        let mut needs = super::PreciseNeeds::scan(&[], None);
        // Every need at once, without labels and then with them.
        needs.precise = [true; super::PRECISE_PIPELINES];
        needs.precise[super::PrecisePipeline::ContourLabelled as usize] = false;
        let mut waited = Vec::new();
        needs.labels(|label| waited.push(label));
        needs.precise = [true; super::PRECISE_PIPELINES];
        needs.tri_mesh = [true; 3];
        needs.ternary = [true; super::TERNARY_PIPELINES];
        needs.view3d = [true; super::VIEW3D_PIPELINES];
        needs.labels(|label| waited.push(label));
        use crate::data_render::surface_mesh::{SurfaceInput, SurfacePass};
        for pass in SurfacePass::ALL {
            waited.push(pass.label(SurfaceInput::Grid));
            waited.push(pass.label(SurfaceInput::Mesh));
        }
        for pass in crate::data_render::ternary_region::TernaryRegionPass::ALL {
            waited.push(pass.label());
        }
        waited.push(crate::data_render::ternary_region::RING_SCAN_LABEL);
        waited.push(crate::data_render::line_arc::ARC_SCAN_LABEL);
        waited.push(crate::data_render::line_arc::ARC_SCAN_3D_LABEL);
        waited.extend(crate::gpu_contour::CONTOUR_ANCHOR_LABELS);
        for key in [
            super::StyleKey::Sketch,
            super::StyleKey::Milkyway,
            super::StyleKey::Constellation,
        ] {
            waited.extend(super::style_pipeline_labels(key));
        }
        assert!(waited.len() > 40);
        for label in waited {
            assert!(labels.iter().any(|l| l == label), "{label}");
        }
    }

    /// The browser's compiler tells a lane variant (#630) by a vertex
    /// buffer of stride 4 and leaves it out, so a frame that waits on a
    /// label waits on its pair pipeline only. Each such descriptor is a
    /// variant: it has a pair twin of the same source, label and sample
    /// count, whose buffers are all wider.
    #[test]
    fn lane_variants_are_the_contract_descriptors_with_four_byte_buffers() {
        let contract: serde_json::Value =
            serde_json::from_str(include_str!("../../shader_pipeline_contract.json")).unwrap();
        let render: Vec<&serde_json::Value> = contract["pipelines"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["kind"] == "render")
            .collect();
        let variant = |p: &serde_json::Value| {
            p["descriptor"]["vertex"]["buffers"]
                .as_array()
                .is_some_and(|buffers| buffers.iter().any(|b| b["arrayStride"] == 4))
        };
        let key = |p: &serde_json::Value| {
            (
                p["source"].clone(),
                p["descriptor"]["label"].clone(),
                p["descriptor"]["multisample"]["count"].clone(),
            )
        };
        let mut variants = 0;
        for p in render.iter().copied().filter(|p| variant(p)) {
            variants += 1;
            assert!(
                render
                    .iter()
                    .any(|twin| !variant(twin) && key(twin) == key(p)),
                "{:?}",
                key(p)
            );
        }
        // The all-single variants of the full prewarm, at sample counts 1 and 4.
        let all_single = super::PrecisePipeline::ALL
            .iter()
            .filter(|kind| kind.all_single_lanes().is_some())
            .count();
        assert_eq!(variants, 2 * all_single);
    }
}

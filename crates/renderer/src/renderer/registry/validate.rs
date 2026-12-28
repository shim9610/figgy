//! Series and chart validation against the registered columns.

use super::*;

/// Validate a series list against the pool and the chart's own `Config`.
///
/// The config is needed because a field series is only fully declared with it:
/// `Config.colorbar` owns the z range and colormap. A series' colourbar is the
/// one of the chart that draws it (`Config::series_chart`): the root's for a
/// root or overlay series, its subplot's own for a subplot's series (#401).
pub(in crate::renderer) fn validate_renderer_series(
    pool: &impl ColumnRegistration,
    config: &Config,
    series: &[SeriesConfig],
) -> Result<()> {
    // Every rule on the series list that needs no column pool is the
    // model's (#160): ids, the chart-wide kinds' rules and polar axes.
    config.validate_series(series).map_err(config_error)?;
    // A hexagonal grid's coordinate columns (#134) are checked on the GPU
    // when the grid is prepared (#692): a non-uniform lattice draws and
    // picks nothing and is reported as a render warning.
    for item in series {
        if let Some(Err(e)) = item.label.as_ref().map(|label| label.validate_math()) {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: item.series_id.clone(),
                kind: crate::RuleKind::InvalidLabel {
                    detail: e.to_string(),
                },
            });
        }
        // A DataLess series registers no column (#203, #234): its values
        // are SSOT, held to the model's rules above. A monotonic series'
        // columns are its envelope, written by its own calls (#271): a
        // frame refuses it with `MonotonicSourceRequired` until they are.
        // Range links are SSOT too (#357): they read no column.
        if item.is_dataless()
            || item.monotonic().is_some()
            || item.render_type.range_links().is_some()
        {
            continue;
        }
        if let Some(molecule) = item.render_type.molecule() {
            validate_molecule_series(pool, config, item, molecule)?;
            continue;
        }
        if let Some(cartoon) = item.render_type.cartoon() {
            validate_cartoon_series(pool, config, item, cartoon)?;
            continue;
        }
        if let Some(mesh) = item.render_type.tri_mesh() {
            validate_tri_mesh_series(pool, config, item, mesh)?;
            continue;
        }
        // A ribbon reads only the columns it names (#649): its x and y
        // columns stay empty.
        if let Some(ribbon) = item.render_type.ribbon() {
            // A flow series (#678) reads a resident flow column; a node
            // series lists at least the nodes it names.
            let flow_column = ribbon.flow.as_ref().map(|flow| flow.column.as_str());
            if let Some(id) = flow_column {
                let needed = pool
                    .flow_nodes(id)
                    .ok_or_else(|| FiggyError::UnknownColumn { id: id.to_owned() })?;
                if let Some((nodes, _)) = ribbon.flow_node_part()
                    && nodes.len() < needed as usize
                {
                    return Err(FiggyError::InvalidSeriesConfig {
                        series_id: item.series_id.clone(),
                        kind: crate::RuleKind::FlowNodeCount {
                            nodes: nodes.len() as u64,
                            needed: u64::from(needed),
                        },
                    });
                }
            }
            for id in ribbon.columns() {
                if Some(id.as_str()) == flow_column {
                    continue;
                }
                validate_registered_column(pool, id)?;
            }
            if ribbon.color_map.is_some() && config.series_chart(&item.series_id).colorbar.is_none()
            {
                return Err(FiggyError::InvalidSeriesConfig {
                    series_id: item.series_id.clone(),
                    kind: crate::RuleKind::RibbonColorbar,
                });
            }
            if let Some(map) = &ribbon.size_map {
                map.validate()
                    .map_err(|reason| FiggyError::InvalidSeriesConfig {
                        series_id: item.series_id.clone(),
                        kind: reason.into_kind(),
                    })?;
            }
            continue;
        }
        if let Some(polygons) = item.render_type.polygons() {
            validate_polygon_series(pool, config, item, polygons)?;
            continue;
        }
        if let Some(fish) = item.render_type.fish() {
            validate_fish_series(pool, config, item, fish)?;
            continue;
        }
        // An edge series (#669): its index columns and the colour and
        // width columns it maps are resident; a streamed one is refused
        // (rule 8), and so is a node series whose coordinates stream: the
        // edges read them from the pool on every draw.
        if let Some(edges) = item.render_type.edges() {
            let nodes = series
                .iter()
                .find(|s| s.series_id == edges.nodes)
                .into_iter()
                .flat_map(|nodes| [nodes.x_column.as_str(), nodes.y_column.as_str()]);
            let named = [item.x_column.as_str(), item.y_column.as_str()]
                .into_iter()
                .chain(edges.edge_columns())
                .chain(nodes);
            for id in named {
                if pool.is_streamed(id) {
                    return Err(FiggyError::InvalidSeriesConfig {
                        series_id: item.series_id.clone(),
                        kind: crate::RuleKind::StreamedEdges,
                    });
                }
                validate_registered_column(pool, id)?;
            }
            continue;
        }
        // A tree reads a resident tree column, its distance column unless
        // it is a cladogram, and collapses rows of its own tree (#646).
        if let Some(tree) = item.render_type.tree() {
            let invalid = |kind| FiggyError::InvalidSeriesConfig {
                series_id: item.series_id.clone(),
                kind,
            };
            let stats = pool
                .tree_stats(tree.tree_column(item))
                .ok_or_else(|| invalid(crate::RuleKind::TreeMissing))?;
            if tree.depth == model::hierarchy::TreeDepth::Distance
                && let Some(column) = tree.distance_column(item)
            {
                validate_registered_column(pool, column)?;
            }
            if let Some(colors) = &tree.node_colors {
                validate_registered_column(pool, &colors.column)?;
            }
            // On an ordered leaf axis leaf `r` stands in slot `r` (#647).
            // A track's leaf axis is its link root's, which may not be
            // copied in yet: this runs before the links are synced.
            let leaf_x = tree.depth_axis == model::hierarchy::TreeAxis::Y;
            let cell = match config.layer_of_series(&item.series_id) {
                model::layer::LayerRef::Subplot(index)
                | model::layer::LayerRef::SubplotOverlay(index, _) => {
                    config.subplot_link_root(index, leaf_x)
                }
                _ => model::layer::CellRef::Parent,
            };
            let chart = match cell {
                model::layer::CellRef::Subplot(index) => config
                    .subplots
                    .get(index)
                    .map_or(config, |subplot| &subplot.config),
                _ => config,
            };
            let leaf_axis = if leaf_x {
                &chart.bottom_x
            } else {
                &chart.left_y
            };
            if let Some(order) = leaf_axis.category_order.as_deref()
                && order.len() != stats.leaves as usize
            {
                return Err(invalid(crate::RuleKind::TreeCategoryOrderLeaves {
                    leaves: u64::from(stats.leaves),
                    categories: order.len() as u64,
                }));
            }
            if let Some(&row) = tree.collapsed.as_deref().and_then(<[u32]>::last)
                && row >= stats.nodes
            {
                return Err(invalid(crate::RuleKind::TreeCollapsedRow {
                    row: u64::from(row),
                    nodes: u64::from(stats.nodes),
                }));
            }
            continue;
        }
        // A tile matrix (#648): its index columns (none in the dense
        // layout), glyph and value columns, one value per entry each.
        if let Some(tiles) = item.render_type.tile_matrix() {
            let mut entries = None;
            let named = [item.x_column.as_str(), item.y_column.as_str()]
                .into_iter()
                .filter(|id| !id.is_empty());
            for id in named.chain(tiles.extra_columns()) {
                let len = pool
                    .column_len(id)
                    .ok_or_else(|| FiggyError::UnknownColumn { id: id.to_owned() })?;
                match entries {
                    None => entries = Some(len),
                    Some(n) if n != len => {
                        return Err(FiggyError::InvalidSeriesConfig {
                            series_id: item.series_id.clone(),
                            kind: crate::RuleKind::TileMatrixColumnLength {
                                column: id.to_owned(),
                                len,
                                entries: n,
                            },
                        });
                    }
                    Some(_) => {}
                }
            }
            continue;
        }
        validate_registered_column(pool, &item.x_column)?;
        if let Some(boxes) = item.render_type.box_plot() {
            // A box plot reads a record and ragged columns, not columns,
            // besides its violin's densities and its raw points.
            let record = (!item.y_column.is_empty()).then_some(item.y_column.as_str());
            for id in record.into_iter().chain(boxes.ragged_columns()) {
                if !pool.contains_composite(id) {
                    return Err(FiggyError::InvalidSeriesConfig {
                        series_id: item.series_id.clone(),
                        kind: crate::RuleKind::BoxPlotNotResident { id: id.to_string() },
                    });
                }
            }
            for id in boxes.plain_columns() {
                validate_registered_column(pool, id)?;
            }
        } else {
            validate_registered_column(pool, &item.y_column)?;
        }
        if let Some(bars) = item.render_type.range_bars() {
            for id in bars.extra_columns() {
                validate_registered_column(pool, id)?;
            }
        }
        // A bar series' error columns (#902).
        let bar_errors = item
            .render_type
            .category_bars()
            .and_then(|bars| bars.errors.as_ref())
            .or_else(|| {
                item.render_type
                    .range_bars()
                    .and_then(|bars| bars.errors.as_ref())
            });
        if let Some(errors) = bar_errors {
            let (lower, upper) = errors.columns();
            validate_registered_column(pool, lower)?;
            validate_registered_column(pool, upper)?;
        }
        if let Some(c) = item.render_type.ternary_c_column() {
            validate_registered_column(pool, c)?;
        }
        if let Some(scatter) = extract_scatter(&item.render_type) {
            if let Some(column) = scatter.point_style_index_column.as_deref() {
                validate_registered_column(pool, column)?;
            }
            scatter
                .validate_outline()
                .map_err(|kind| FiggyError::InvalidSeriesConfig {
                    series_id: item.series_id.clone(),
                    kind,
                })?;
            if let Some(map) = scatter.point_color_map.as_ref() {
                validate_registered_column(pool, &map.column)?;
                if config.series_chart(&item.series_id).colorbar.is_none() {
                    return Err(FiggyError::InvalidSeriesConfig {
                        series_id: item.series_id.clone(),
                        kind: crate::RuleKind::ScatterColorMapNeedsColorbar,
                    });
                }
            }
            if let Some(map) = scatter.point_size_map.as_ref() {
                validate_registered_column(pool, &map.column)?;
                map.validate()
                    .map_err(|reason| FiggyError::InvalidSeriesConfig {
                        series_id: item.series_id.clone(),
                        kind: reason.into_kind(),
                    })?;
            }
        }
        if let Some(errorbar) = extract_errorbar_style(&item.render_type)
            && let Some(column) = errorbar.error_bar_style_index_column.as_deref()
        {
            validate_registered_column(pool, column)?;
        }
        if let Some(error) = extract_err_x(&item.render_type) {
            validate_error_ref_columns(pool, error)?;
        }
        if let Some(error) = extract_err_y(&item.render_type) {
            validate_error_ref_columns(pool, error)?;
        }
        if requires_colorbar(&item.render_type)
            && config.series_chart(&item.series_id).colorbar.is_none()
        {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: item.series_id.clone(),
                kind: crate::RuleKind::FieldNeedsColorbar,
            });
        }
        validate_contour_level_count(&item.series_id, &item.render_type)?;
        validate_contour_label_config(&item.series_id, &item.render_type)?;
        validate_line_fill(pool, series.iter(), item)?;
        // Every axis column of a parallel series is read on the GPU, and
        // its colour column maps through the colourbar (#141).
        if let Some(parallel) = item.render_type.parallel() {
            for column in &parallel.columns {
                validate_registered_column(pool, column)?;
            }
            if let Some(column) = &parallel.color_column {
                validate_registered_column(pool, column)?;
                if config.series_chart(&item.series_id).colorbar.is_none() {
                    return Err(FiggyError::InvalidSeriesConfig {
                        series_id: item.series_id.clone(),
                        kind: crate::RuleKind::ParallelColorMapNeedsColorbar,
                    });
                }
            }
        }
        if let Some(matrix) = extract_matrix(&item.render_type) {
            // A grid column that is not registered would read whatever else
            // happens to be at that offset. Count mismatches between the
            // declaration and the data are *not* checked here — those are drawn
            // to the smallest common extent and reported, never rejected.
            for column in &matrix.columns {
                validate_registered_column(pool, column)?;
            }
        }
        // An image's other channels alike (#139, #662), after its own rules.
        for k in 1..item.render_type.image_grid_count() {
            for column in item
                .render_type
                .image_grid(k)
                .into_iter()
                .flat_map(|m| &m.columns)
            {
                validate_registered_column(pool, column)?;
            }
        }
        if let Some((components, style)) = extract_vector(&item.render_type) {
            validate_vector_series(pool, config, item, components, style)?;
        }
        validate_streamline_series(pool, config, item)?;
    }
    Ok(())
}

/// A triangle mesh series' renderer rules (#210), after the model's: its
/// coordinate and value columns are registered (on a 3D chart its height
/// column too), its triangles are a resident triangle index column, a
/// colourbar colours it, its contour level count is in range, and every
/// index names a vertex the mesh has.
///
/// The vertex count is the shortest of `x_column`, `y_column`, on a 3D chart
/// `z_column`, and, for vertex values, the value column; only the index
/// column's statistics and the column lengths are read, never an index. A
/// later upload that shortens a column is not re-checked: the draw drops the
/// triangles that name a vertex past the end and `series_draw_info` reports
/// the truncation.
pub(in crate::renderer) fn validate_tri_mesh_series(
    pool: &impl ColumnRegistration,
    config: &Config,
    item: &SeriesConfig,
    mesh: &crate::TriMeshSeries,
) -> Result<()> {
    let fail = |reason: crate::RuleKind| FiggyError::InvalidSeriesConfig {
        series_id: item.series_id.clone(),
        kind: reason,
    };
    validate_registered_column(pool, &item.x_column)?;
    validate_registered_column(pool, &item.y_column)?;
    validate_registered_column(pool, &mesh.values.column)?;
    // The height column bounds the draw where the mesh is drawn in 3D
    // (`Config::drawn_z_column`); on a flat chart it is kept and unused.
    let height = config.drawn_z_column(item);
    if let Some(z) = height {
        validate_registered_column(pool, z)?;
    }
    let stats = pool.triangle_stats(&mesh.triangles).ok_or_else(|| {
        fail(crate::RuleKind::TrianglesNotResident {
            id: mesh.triangles.to_string(),
        })
    })?;
    if config.series_chart(&item.series_id).colorbar.is_none() {
        return Err(fail(crate::RuleKind::TriMeshNeedsColorbar));
    }
    if let Some(contour) = &mesh.contour
        && contour.levels.len() > crate::data_config::MAX_CONTOUR_LEVELS
    {
        return Err(fail(crate::RuleKind::ContourLevelCount {
            count: contour.levels.len() as u64,
            max: crate::data_config::MAX_CONTOUR_LEVELS as u64,
        }));
    }
    let len = |id: &str| pool.column_len(id).unwrap_or(0);
    let faces = mesh.values.at == crate::MeshValueLocation::Faces;
    let mut shortest = (len(&item.x_column), item.x_column.as_str());
    let values = (!faces).then(|| (len(&mesh.values.column), mesh.values.column.as_str()));
    let heights = height.map(|z| (len(z), z));
    for candidate in [
        Some((len(&item.y_column), item.y_column.as_str())),
        values,
        heights,
    ]
    .into_iter()
    .flatten()
    {
        if candidate.0 < shortest.0 {
            shortest = candidate;
        }
    }
    let (vertices, column) = shortest;
    if u64::from(stats.max_index) >= vertices {
        return Err(fail(crate::RuleKind::TriangleIndexPastVertices {
            index: u64::from(stats.max_index),
            vertices,
            column: column.to_string(),
        }));
    }
    if faces && len(&mesh.values.column) < u64::from(stats.triangles) {
        return Err(fail(crate::RuleKind::FaceValueColumnShort {
            column: mesh.values.column.clone(),
            len: len(&mesh.values.column),
            triangles: u64::from(stats.triangles),
        }));
    }
    Ok(())
}

/// A fish series' registration rules (#674), after the model's: its fish
/// column is resident (`y_column`), its time column (`x_column`) holds one
/// value per time, its value or category column one row per clone, and a
/// value colouring has a colourbar. A streamed column is refused (rule 8). Only the statistics
/// and the lengths are read, never a value.
pub(in crate::renderer) fn validate_fish_series(
    pool: &impl ColumnRegistration,
    config: &Config,
    item: &SeriesConfig,
    fish: &crate::FishSeries,
) -> Result<()> {
    let fail = |reason: crate::RuleKind| FiggyError::InvalidSeriesConfig {
        series_id: item.series_id.clone(),
        kind: reason,
    };
    let column = fish.clone_column();
    for id in std::iter::once(item.x_column.as_str()).chain(column.map(|c| c.as_str())) {
        if pool.is_streamed(id) {
            return Err(fail(crate::RuleKind::StreamedFish));
        }
        validate_registered_column(pool, id)?;
    }
    if pool.is_streamed(&item.y_column) {
        return Err(fail(crate::RuleKind::StreamedFish));
    }
    let stats = pool
        .fish_stats(&item.y_column)
        .ok_or_else(|| fail(crate::RuleKind::FishMissing))?;
    if pool.column_len(&item.x_column) != Some(u64::from(stats.times)) {
        return Err(fail(crate::RuleKind::FishTimeColumn));
    }
    if let Some(column) = column
        && pool.column_len(column) != Some(u64::from(stats.clones))
    {
        return Err(fail(crate::RuleKind::FishColumnLength));
    }
    if matches!(fish.color_by, crate::PolygonColor::Value { .. })
        && config.series_chart(&item.series_id).colorbar.is_none()
    {
        return Err(fail(crate::RuleKind::FishNeedsColorbar));
    }
    Ok(())
}

/// A polygon series' registration rules (#650), after the model's: its
/// vertices are a resident ragged column (`x_column`) and a resident column
/// with one value per vertex (`y_column`), its value or category column is
/// resident with one row per polygon, and a value colouring has a
/// colourbar. A streamed column is refused (rule 8). Only the statistics
/// and the lengths are read, never a value. A later upload that shortens a
/// column is not re-checked: the draw reads only the vertices both columns
/// hold, and a polygon past the colour column's rows takes the colour a
/// value that cannot be placed takes.
pub(in crate::renderer) fn validate_polygon_series(
    pool: &impl ColumnRegistration,
    config: &Config,
    item: &SeriesConfig,
    polygons: &crate::PolygonSeries,
) -> Result<()> {
    let fail = |reason: crate::RuleKind| FiggyError::InvalidSeriesConfig {
        series_id: item.series_id.clone(),
        kind: reason,
    };
    let column = polygons.polygon_column();
    for id in std::iter::once(item.y_column.as_str()).chain(column.map(|c| c.as_str())) {
        if pool.is_streamed(id) {
            return Err(fail(crate::RuleKind::StreamedPolygons));
        }
        validate_registered_column(pool, id)?;
    }
    let stats = pool
        .ragged_stats(&item.x_column)
        .ok_or_else(|| fail(crate::RuleKind::PolygonVertices))?;
    if pool.column_len(&item.y_column) != Some(u64::from(stats.total)) {
        return Err(fail(crate::RuleKind::PolygonVertices));
    }
    if let Some(column) = column
        && pool.column_len(column) != Some(u64::from(stats.groups))
    {
        return Err(fail(crate::RuleKind::PolygonColumnLength));
    }
    if matches!(polygons.color_by, crate::PolygonColor::Value { .. })
        && config.series_chart(&item.series_id).colorbar.is_none()
    {
        return Err(fail(crate::RuleKind::PolygonNeedsColorbar));
    }
    Ok(())
}

/// A molecule series' registration rules (#560): every column it names is
/// registered and resident (rule 8: a streamed one is refused), and each
/// bond endpoint column's values, by its scalar statistics, lie within the
/// atom rows. Only the statistics and the lengths are read, never a value.
/// A later upload that shortens an atom column is not re-checked: the draw
/// skips a bond that names an atom past the end.
pub(in crate::renderer) fn validate_molecule_series(
    pool: &impl ColumnRegistration,
    config: &Config,
    item: &SeriesConfig,
    molecule: &crate::MoleculeSeries,
) -> Result<()> {
    let fail = |reason: crate::RuleKind| FiggyError::InvalidSeriesConfig {
        series_id: item.series_id.clone(),
        kind: reason,
    };
    let z = config
        .drawn_z_column(item)
        .ok_or_else(|| fail(crate::RuleKind::MoleculeWithoutZColumn))?;
    let mut atoms = u64::MAX;
    for id in [item.x_column.as_str(), item.y_column.as_str(), z]
        .into_iter()
        .chain(
            [
                Some(&molecule.elements),
                molecule.radius.as_ref(),
                molecule.chain.as_ref(),
                molecule.residue.as_ref(),
                molecule.value.as_ref(),
            ]
            .into_iter()
            .flatten()
            .map(String::as_str),
        )
    {
        validate_registered_column(pool, id)?;
        if pool.value_range(id).is_none() {
            return Err(fail(crate::RuleKind::StreamedMolecule));
        }
        atoms = atoms.min(pool.column_len(id).unwrap_or(0));
    }
    if let Some(bonds) = &molecule.bonds {
        for id in bonds.columns() {
            validate_registered_column(pool, id)?;
            let Some((min, max)) = pool.value_range(id) else {
                return Err(fail(crate::RuleKind::StreamedMolecule));
            };
            let endpoint = id == &bonds.from || id == &bonds.to;
            // An empty range (no finite value) names no atom.
            if endpoint && min <= max && (min < 0.0 || max >= atoms as f64) {
                return Err(fail(crate::RuleKind::MoleculeBondIndex));
            }
        }
    }
    Ok(())
}

/// A cartoon series' registration rules (#562): every column it names is
/// registered and resident (rule 8: a streamed one is refused). Only the
/// statistics are read, never a value.
pub(in crate::renderer) fn validate_cartoon_series(
    pool: &impl ColumnRegistration,
    config: &Config,
    item: &SeriesConfig,
    cartoon: &crate::CartoonSeries,
) -> Result<()> {
    let fail = |reason: crate::RuleKind| FiggyError::InvalidSeriesConfig {
        series_id: item.series_id.clone(),
        kind: reason,
    };
    let z = config
        .drawn_z_column(item)
        .ok_or_else(|| fail(crate::RuleKind::CartoonWithoutZColumn))?;
    for id in [item.x_column.as_str(), item.y_column.as_str(), z]
        .into_iter()
        .chain(cartoon.columns().map(String::as_str))
    {
        validate_registered_column(pool, id)?;
        if pool.value_range(id).is_none() {
            return Err(fail(crate::RuleKind::StreamedCartoon));
        }
    }
    Ok(())
}

/// A streamline series' rules: its own (`data_config::validate_streamline_series`:
/// a linear line without a fill and valid arrows), a registered colour
/// column, and the colourbar a colour map maps through.
pub(in crate::renderer) fn validate_streamline_series(
    pool: &impl ColumnRegistration,
    config: &Config,
    item: &SeriesConfig,
) -> Result<()> {
    let Some(streamlines) = item.render_type.streamlines() else {
        return Ok(());
    };
    let invalid = |reason: crate::RuleKind| FiggyError::InvalidSeriesConfig {
        series_id: item.series_id.clone(),
        kind: reason,
    };
    crate::data_config::validate_streamline_series(item)
        .map_err(|error| invalid(error.into_kind()))?;
    if let Some(map) = &streamlines.color_map {
        validate_registered_column(pool, &map.column)?;
        if config.series_chart(&item.series_id).colorbar.is_none() {
            return Err(invalid(crate::RuleKind::StreamlineColorMapNeedsColorbar));
        }
    }
    Ok(())
}

/// The polar and ternary coordinate systems of the chart against its own
/// axes.
pub(in crate::renderer) fn validate_polar_config(config: &Config) -> Result<()> {
    config
        .validate_polar()
        .map_err(|reason| FiggyError::InvalidConfig {
            field: "polar",
            kind: reason.into_kind(),
        })?;
    config
        .validate_ternary()
        .map_err(|reason| FiggyError::InvalidConfig {
            field: "ternary",
            kind: reason.into_kind(),
        })?;
    config
        .validate_view_3d()
        .map_err(|reason| FiggyError::InvalidConfig {
            field: "view_3d",
            kind: reason.into_kind(),
        })?;
    config
        .validate_parallel()
        .map_err(|reason| FiggyError::InvalidConfig {
            field: "parallel",
            kind: reason.into_kind(),
        })
}

/// A model rule's refusal as the renderer's error: a series rule names its
/// series; a chart-wide rule that names none reports its field
/// (`InvalidConfig`), as the line offset group always did, or an empty series
/// id for the other kinds' rules.
pub(in crate::renderer) fn config_error(error: crate::ConfigError) -> FiggyError {
    match error.series_id {
        Some(series_id) => FiggyError::InvalidSeriesConfig {
            series_id,
            kind: error.kind,
        },
        None if error.field == "line_offsets" => FiggyError::InvalidConfig {
            field: error.field,
            kind: error.kind,
        },
        None => FiggyError::InvalidSeriesConfig {
            series_id: String::new(),
            kind: error.kind,
        },
    }
}

/// A vector series' own rules: a valid style, registered component columns,
/// grids that agree on orientation and layout, a colour map in the same form
/// as the components, and the colourbar it maps through.
pub(in crate::renderer) fn validate_vector_series(
    pool: &impl ColumnRegistration,
    config: &Config,
    item: &SeriesConfig,
    components: &crate::data_config::VectorComponents,
    style: &crate::data_config::VectorStyle,
) -> Result<()> {
    use crate::data_config::{VectorColorMap, VectorComponents};
    let invalid = |reason: crate::RuleKind| FiggyError::InvalidSeriesConfig {
        series_id: item.series_id.clone(),
        kind: reason,
    };
    style
        .validate()
        .map_err(|reason| invalid(reason.into_kind()))?;
    let grid = match components {
        VectorComponents::Points { u, v, w } => {
            validate_registered_column(pool, u)?;
            validate_registered_column(pool, v)?;
            // The z component is read only where the arrow is drawn in 3D;
            // on a flat chart it is kept and unused (#211).
            if let Some(w) = w
                .as_deref()
                .filter(|_| config.drawn_z_column(item).is_some())
            {
                validate_registered_column(pool, w)?;
            }
            None
        }
        VectorComponents::Grid { u, v } => {
            for column in u.columns.iter().chain(&v.columns) {
                validate_registered_column(pool, column)?;
            }
            if u.orientation != v.orientation || u.grid_layout != v.grid_layout {
                return Err(invalid(crate::RuleKind::VectorGridLayout));
            }
            Some(u)
        }
        // #551: a variant this renderer does not know; covered by
        // `VectorComponents::ALL`.
        _ => {
            return Err(FiggyError::internal(
                "vector components this renderer does not know",
            ));
        }
    };
    match (style.color_map.as_ref(), grid) {
        (None, _) => {}
        (Some(VectorColorMap::Column(column)), None) => {
            validate_registered_column(pool, column)?;
        }
        (Some(VectorColorMap::Grid(matrix)), Some(u)) => {
            for column in &matrix.columns {
                validate_registered_column(pool, column)?;
            }
            if matrix.orientation != u.orientation || matrix.grid_layout != u.grid_layout {
                return Err(invalid(crate::RuleKind::VectorColorGridLayout));
            }
        }
        (Some(_), _) => {
            return Err(invalid(crate::RuleKind::VectorColorMapForm));
        }
    }
    if style.color_map.is_some() && config.series_chart(&item.series_id).colorbar.is_none() {
        return Err(invalid(crate::RuleKind::VectorColorMapNeedsColorbar));
    }
    Ok(())
}

/// A line fill's declaration must resolve before any GPU work: a finite
/// baseline, or a referenced series that exists in the same chart, is not the
/// series itself, shares its x column and has a registered y column. A
/// different x column would need resampling — renderer-derived data — so it
/// is an error, not a fallback.
pub(in crate::renderer) fn validate_line_fill<'s>(
    pool: &impl ColumnRegistration,
    series: impl IntoIterator<Item = &'s SeriesConfig>,
    item: &SeriesConfig,
) -> Result<()> {
    let Some(line) = extract_line(&item.render_type) else {
        return Ok(());
    };
    let invalid = |reason: crate::RuleKind| FiggyError::InvalidSeriesConfig {
        series_id: item.series_id.clone(),
        kind: reason,
    };
    match line.fill.as_ref() {
        None => {}
        Some(LineFill::ToBaseline(baseline)) => {
            if !baseline.is_finite() {
                return Err(invalid(crate::RuleKind::LineFillBaseline));
            }
        }
        Some(LineFill::ToSeries(target)) => {
            if *target == item.series_id {
                return Err(invalid(crate::RuleKind::LineFillSelf));
            }
            let target = series
                .into_iter()
                .find(|other| other.series_id == *target)
                .ok_or_else(|| {
                    invalid(crate::RuleKind::LineFillTargetMissing {
                        target: target.to_string(),
                    })
                })?;
            if target.x_column != item.x_column {
                return Err(invalid(crate::RuleKind::LineFillXColumn {
                    target: target.series_id.clone(),
                    x_column: item.x_column.clone(),
                    target_x_column: target.x_column.clone(),
                }));
            }
            validate_registered_column(pool, &target.y_column)?;
        }
        // #551: a variant this renderer does not know; covered by
        // `LineFill::ALL`.
        Some(_) => {
            return Err(FiggyError::internal(
                "a line fill this renderer does not know",
            ));
        }
    }
    Ok(())
}

//! Vector field preparation: signatures, scratch and the ensure_vector_scratch path.

use super::*;

/// Per-series vector scratch cache limit, mirroring `FIELD_SCRATCH_CACHE_LIMIT`.
pub(in crate::renderer) const VECTOR_SCRATCH_CACHE_LIMIT: usize = 256;

/// Everything a vector series' group-2 state depends on. Compared before any
/// upload, so a steady frame builds nothing.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::renderer) struct VectorSignature {
    pub(in crate::renderer) pool_layout_generation: u64,
    /// Which input fragment the module is assembled with.
    pub(in crate::renderer) input: data_render::vector::VectorInput,
    pub(in crate::renderer) params: data_render::vector::VectorParamsGpu,
    pub(in crate::renderer) grid: Vec<data_render::GridColumnGpu>,
    pub(in crate::renderer) epochs: Vec<u64>,
    pub(in crate::renderer) stops: Vec<[f32; 4]>,
    /// Series colour bits: the group-1 style is built here too.
    pub(in crate::renderer) color: [u32; 4],
}

/// One vector series' resolved GPU state.
pub(in crate::renderer) struct VectorScratch {
    pub(in crate::renderer) signature: VectorSignature,
    pub(in crate::renderer) input: data_render::vector::VectorInput,
    pub(in crate::renderer) style_bg: wgpu::BindGroup,
    pub(in crate::renderer) vector_bg: wgpu::BindGroup,
    pub(in crate::renderer) charge: crate::gpu_memory::SharedCharge,
    /// Grid form only: the `u` grid as a field's group 2, so the selected
    /// cell highlight runs the field pipeline unchanged. The grid's arrow
    /// pick binds `vector_bg` (`pick_vector_cell`).
    pub(in crate::renderer) field: Option<(wgpu::BindGroup, crate::gpu_memory::SharedCharge)>,
    pub(in crate::renderer) sources: Arc<GridSources>,
    /// Arrows the draw issues; zero draws nothing.
    pub(in crate::renderer) count: u32,
}

impl PrepareContext<'_> {
    /// Prepare every vector series' group-2 state, returning the column
    /// receipts for the token the way `ensure_field_scratches` does.
    /// `scale` is the export's scale; `None` (the screen) builds each series
    /// at the display scale its style was built at, as its pick does
    /// (#381: the screen's 2x arrows were drawn at 1x pixel sizes).
    pub(in crate::renderer) fn ensure_vector_scratches(
        &mut self,
        items: &[PanelDraw<'_>],
        scale: Option<f32>,
    ) -> Result<Vec<Arc<GridSources>>> {
        self.frame_batch(|ctx| ctx.ensure_vector_scratches_in_frame(items, scale))
    }

    fn ensure_vector_scratches_in_frame(
        &mut self,
        items: &[PanelDraw<'_>],
        scale: Option<f32>,
    ) -> Result<Vec<Arc<GridSources>>> {
        retain_frame_series(&mut self.vector_cache, items, VECTOR_SCRATCH_CACHE_LIMIT);
        let mut receipts = Vec::new();
        for item in items {
            for series in item.series {
                let cfg = series.config;
                let primitives =
                    effective_series_primitives(&item.chart_config.draw_style, &cfg.render_type);
                // A streamline series' arrowheads draw with its line.
                let heads = primitives.line
                    && cfg
                        .render_type
                        .streamlines()
                        .is_some_and(|streamlines| streamlines.arrows.is_some());
                if !primitives.vector && !heads {
                    continue;
                }
                let scale = scale.unwrap_or(series.style.display_scale);
                let nodes = edge_nodes(cfg, item.series.iter().map(|series| series.config));
                let Some(sources) =
                    self.ensure_vector_scratch(item.chart_config, cfg, nodes, scale)?
                else {
                    continue;
                };
                receipts
                    .try_reserve(1)
                    .map_err(|error| FiggyError::StateAllocationFailed {
                        resource: "vector source receipts",
                        reason: error.to_string(),
                    })?;
                receipts.push(sources);
            }
        }
        Ok(receipts)
    }

    /// Build or reuse one vector series' group-2 bind group (and, for the grid
    /// form, the field bind group its cell highlight uses).
    ///
    /// Same contract as `ensure_field_scratch`: the signature is compared
    /// before anything is created, so a steady frame uploads nothing, and a
    /// live token holds its own refcounted clones. `scale` is the export DPI
    /// multiplier applied to every pixel size, like `point_radius_px`.
    ///
    /// `nodes` is an edge series' node series (#669), found by name in the
    /// panel's series; other forms read none.
    pub(in crate::renderer) fn ensure_vector_scratch(
        &mut self,
        chart_config: &Config,
        cfg: &SeriesConfig,
        nodes: Option<&SeriesConfig>,
        scale: f32,
    ) -> Result<Option<Arc<GridSources>>> {
        use crate::data_config::{VectorColorMap, VectorComponents, VectorPivot, VectorScale};
        use data_render::vector as vector_render;
        // A vector series, or the arrowheads along a streamline series'
        // drawn path (the path form: heads only, pixel-scaled to one head
        // length, centred on their arc slots).
        let vector = extract_vector(&cfg.render_type);
        let streamline = cfg
            .render_type
            .streamlines()
            .and_then(|streamlines| streamlines.arrows.map(|arrows| (streamlines, arrows)));
        let edges = cfg.render_type.edges();
        #[cfg(not(feature = "network"))]
        let _ = nodes;
        if vector.is_none() && streamline.is_none() && edges.is_none() {
            return Ok(None);
        }
        let invalid = |reason: crate::RuleKind| FiggyError::InvalidSeriesConfig {
            series_id: cfg.series_id.clone(),
            kind: reason,
        };
        if let Some((_, style)) = vector {
            style
                .validate()
                .map_err(|reason| invalid(reason.into_kind()))?;
        }
        if let Some((_, arrows)) = streamline {
            arrows
                .validate()
                .map_err(|reason| invalid(reason.into_kind()))?;
        }
        if let Some(edges) = edges {
            edges
                .validate()
                .map_err(|reason| invalid(reason.into_kind()))?;
        }
        let alloc = |resource: &'static str| {
            move |error: std::collections::TryReserveError| FiggyError::StateAllocationFailed {
                resource,
                reason: error.to_string(),
            }
        };
        let handle = |id: &str| {
            self.pool
                .handle_for(id)
                .ok_or_else(|| FiggyError::UnknownColumn { id: id.to_string() })
        };
        let epoch = |id: &str| {
            self.pool
                .allocation_epoch(id)
                .ok_or_else(|| FiggyError::UnknownColumn { id: id.to_string() })
        };
        let lane = |handle: &ColumnHandle| {
            u32::try_from(handle.offset / 4)
                .map_err(|_| invalid(crate::RuleKind::ColumnOffsetLaneOverflow))
        };
        let len32 = |handle: &ColumnHandle| u32::try_from(handle.len_values).unwrap_or(u32::MAX);

        let x = handle(&cfg.x_column)?;
        let y = handle(&cfg.y_column)?;
        let mut params = vector_render::VectorParamsGpu {
            x_base: lane(&x)?,
            y_base: lane(&y)?,
            x_len: len32(&x),
            y_len: len32(&y),
            u_base: 0,
            u_len: 0,
            v_base: 0,
            v_len: 0,
            c_base: 0,
            c_len: 0,
            cols: 0,
            rows: 0,
            flags: 0,
            count: 0,
            stop_count: 0,
            pivot: vector_render::VECTOR_PIVOT_MIDDLE,
            scale: 0.0,
            width_px: 0.0,
            head_length_px: 0.0,
            head_width_px: 0.0,
            min_length_px: 0.0,
            aa_px: scale,
            spacing_px: 0.0,
            pad1: 0.0,
            height_base: 0,
            height_len: 0,
            w_base: 0,
            w_len: 0,
            z_min: [0.0; 2],
            z_max: [0.0; 2],
            nan_color_premul: [0.0; 4],
        };
        if let Some((_, style)) = vector {
            params.pivot = match style.pivot {
                VectorPivot::Tail => vector_render::VECTOR_PIVOT_TAIL,
                VectorPivot::Middle => vector_render::VECTOR_PIVOT_MIDDLE,
                VectorPivot::Tip => vector_render::VECTOR_PIVOT_TIP,
            };
            params.width_px = style.width_px * scale;
            params.head_length_px = style.head_length_px * scale;
            params.head_width_px = style.head_width_px * scale;
            params.min_length_px = style.min_length_px * scale;
            match style.scale {
                VectorScale::Data { factor } => params.scale = factor as f32,
                VectorScale::Pixels { px_per_unit } => {
                    params.scale = px_per_unit as f32 * scale;
                    params.flags |= vector_render::VECTOR_FLAG_SCALE_PIXELS;
                }
                // #551: a variant this renderer does not know; covered by
                // `VectorScale::ALL`. Zero-length arrows.
                _ => params.scale = 0.0,
            }
        }
        if let Some((_, arrows)) = streamline {
            // A head with no shaft: the arrow is one head length long along
            // the unit tangent, centred on its slot.
            params.head_length_px = arrows.head_length_px * scale;
            params.head_width_px = arrows.head_width_px * scale;
            params.scale = params.head_length_px;
            params.spacing_px = arrows.spacing_px * scale;
            params.flags |= vector_render::VECTOR_FLAG_SCALE_PIXELS;
        }
        let color_map = match (vector, streamline) {
            (Some((_, style)), _) => style.color_map.is_some(),
            (None, Some((streamlines, _))) => streamlines.color_map.is_some(),
            (None, None) => edges.is_some_and(|edges| edges.color_map.is_some()),
        };

        let mut grid = Vec::new();
        let mut ids = Vec::new();
        let mut epochs = Vec::new();
        let input = match vector {
            // Edges (#669): the series' x and y columns are the source and
            // target node rows; the ends are the node series' points.
            #[cfg(feature = "network")]
            None if edges.is_some() => {
                let edges = edges.ok_or(FiggyError::internal("edges were matched"))?;
                let nodes = nodes.ok_or_else(|| invalid(crate::RuleKind::EdgeNodes))?;
                let scatter = extract_scatter(&nodes.render_type)
                    .ok_or_else(|| invalid(crate::RuleKind::EdgeNodes))?;
                self.edge_params(
                    (cfg, edges, nodes, &scatter),
                    (x, y),
                    scale,
                    &mut params,
                    &mut grid,
                    (&mut ids, &mut epochs),
                )?;
                vector_render::VectorInput::Edges
            }
            // The arrowheads read the coordinates and the colour column
            // index-aligned; the arc slot data (group 3) is the line's arc
            // scan, bound at draw time.
            None => {
                let mut count = x.len_values.min(y.len_values);
                ids.try_reserve_exact(1)
                    .map_err(alloc("vector source ids"))?;
                epochs
                    .try_reserve_exact(1)
                    .map_err(alloc("vector source epochs"))?;
                if let Some(map) =
                    streamline.and_then(|(streamlines, _)| streamlines.color_map.as_ref())
                {
                    let c_h = handle(&map.column)?;
                    params.c_base = lane(&c_h)?;
                    params.c_len = len32(&c_h);
                    count = count.min(c_h.len_values);
                    ids.push(map.column.clone());
                    epochs.push(epoch(&map.column)?);
                }
                params.count = u32::try_from(count).unwrap_or(u32::MAX);
                // A storage binding cannot be zero-sized: one padding entry.
                grid.push(data_render::GridColumnGpu { base: 0, len: 0 });
                vector_render::VectorInput::Path
            }
            Some((VectorComponents::Points { u, v, w }, style)) => {
                let u_h = handle(u)?;
                let v_h = handle(v)?;
                params.u_base = lane(&u_h)?;
                params.u_len = len32(&u_h);
                params.v_base = lane(&v_h)?;
                params.v_len = len32(&v_h);
                let mut count = x
                    .len_values
                    .min(y.len_values)
                    .min(u_h.len_values)
                    .min(v_h.len_values);
                // On a 3D chart (#211) the anchor height and the z
                // component are read too, and the camera projects the arrow.
                let three_d = chart_config.drawn_z_column(cfg).zip(w.as_deref());
                ids.try_reserve_exact(5)
                    .map_err(alloc("vector source ids"))?;
                epochs
                    .try_reserve_exact(5)
                    .map_err(alloc("vector source epochs"))?;
                ids.push(u.clone());
                epochs.push(epoch(u)?);
                ids.push(v.clone());
                epochs.push(epoch(v)?);
                if let Some((z, w)) = three_d {
                    let z_h = handle(z)?;
                    let w_h = handle(w)?;
                    params.height_base = lane(&z_h)?;
                    params.height_len = len32(&z_h);
                    params.w_base = lane(&w_h)?;
                    params.w_len = len32(&w_h);
                    params.flags |= vector_render::VECTOR_FLAG_THREE_D;
                    count = count.min(z_h.len_values).min(w_h.len_values);
                    ids.push(z.to_string());
                    epochs.push(epoch(z)?);
                    ids.push(w.to_string());
                    epochs.push(epoch(w)?);
                }
                if let Some(VectorColorMap::Column(column)) = style.color_map.as_ref() {
                    let c_h = handle(column)?;
                    params.c_base = lane(&c_h)?;
                    params.c_len = len32(&c_h);
                    count = count.min(c_h.len_values);
                    ids.push(column.clone());
                    epochs.push(epoch(column)?);
                }
                params.count = u32::try_from(count).unwrap_or(u32::MAX);
                // A storage binding cannot be zero-sized: one padding entry.
                grid.push(data_render::GridColumnGpu { base: 0, len: 0 });
                if three_d.is_some() {
                    vector_render::VectorInput::Points3d
                } else {
                    vector_render::VectorInput::Points
                }
            }
            Some((VectorComponents::Grid { u, v }, style)) => {
                let mut extent: Option<(usize, usize)> = None;
                let mut append = |matrix: &crate::data_config::MatrixRef,
                                  grid: &mut Vec<data_render::GridColumnGpu>,
                                  ids: &mut Vec<ColumnId>,
                                  epochs: &mut Vec<u64>|
                 -> Result<(u32, u32, ResolvedGrid)> {
                    let resolved = self.resolve_grid(cfg, matrix)?;
                    let base = u32::try_from(grid.len()).unwrap_or(u32::MAX);
                    let entries = u32::try_from(resolved.grid.len()).unwrap_or(u32::MAX);
                    grid.try_reserve(resolved.grid.len())
                        .map_err(alloc("vector grid table"))?;
                    grid.extend_from_slice(&resolved.grid);
                    ids.try_reserve(matrix.columns.len())
                        .map_err(alloc("vector source ids"))?;
                    ids.extend(matrix.columns.iter().cloned());
                    epochs
                        .try_reserve(resolved.epochs.len())
                        .map_err(alloc("vector source epochs"))?;
                    epochs.extend_from_slice(&resolved.epochs);
                    let cells = (resolved.extent.cols, resolved.extent.rows);
                    extent = Some(match extent {
                        None => cells,
                        Some((cols, rows)) => (cols.min(cells.0), rows.min(cells.1)),
                    });
                    Ok((base, entries, resolved))
                };
                let (u_base, u_len, u_grid) = append(u, &mut grid, &mut ids, &mut epochs)?;
                params.u_base = u_base;
                params.u_len = u_len;
                let (v_base, v_len, _) = append(v, &mut grid, &mut ids, &mut epochs)?;
                params.v_base = v_base;
                params.v_len = v_len;
                if let Some(VectorColorMap::Grid(matrix)) = style.color_map.as_ref() {
                    let (c_base, c_len, _) = append(matrix, &mut grid, &mut ids, &mut epochs)?;
                    params.c_base = c_base;
                    params.c_len = c_len;
                }
                let (cols, rows) = extent.unwrap_or((0, 0));
                params.cols = u32::try_from(cols).unwrap_or(u32::MAX);
                params.rows = u32::try_from(rows).unwrap_or(u32::MAX);
                params.count = cols
                    .checked_mul(rows)
                    .and_then(|count| u32::try_from(count).ok())
                    .ok_or_else(|| invalid(crate::RuleKind::VectorGridCellsOverflow))?;
                params.flags |= vector_render::VECTOR_FLAG_GRID;
                if u_grid.columns_are_y {
                    params.flags |= vector_render::VECTOR_FLAG_COLUMNS_ARE_Y;
                }
                if u_grid.centers {
                    params.flags |= vector_render::VECTOR_FLAG_CENTERS;
                }
                vector_render::VectorInput::Grid
            }
            // #551: a variant this renderer does not know; covered by
            // `VectorComponents::ALL`. Nothing is drawn.
            Some(_) => return Ok(None),
        };

        let mut stops = Vec::new();
        if color_map {
            let bar = chart_config
                .colorbar
                .as_ref()
                .ok_or_else(|| invalid(crate::RuleKind::VectorColorMapColorbar))?;
            let colorbar = colorbar_gpu(bar);
            params.z_min = colorbar.z_min;
            params.z_max = colorbar.z_max;
            params.flags |= vector_render::VECTOR_FLAG_COLOR_MAP;
            if colorbar.log_z {
                params.flags |= vector_render::VECTOR_FLAG_LOG_Z;
            }
            params.nan_color_premul = colorbar.nan_color_premul;
            let table = colorbar_stops("vector colourmap stops", bar)?;
            stops = table.stops;
            params.stop_count = table.stop_count;
        }
        if stops.is_empty() {
            // No colour map: one padding entry keeps the binding non-empty.
            stops.push([0.0; 4]);
        }

        // The heads take the line colour without a colour map.
        let color = match (vector, streamline) {
            (Some((_, style)), _) => style.color,
            (None, Some((streamlines, _))) => streamlines.line.line_color,
            (None, None) => edges.map_or(Color::BLACK, |edges| edges.color),
        };
        let signature = VectorSignature {
            pool_layout_generation: self.pool.layout_generation(),
            input,
            params,
            grid,
            epochs,
            stops,
            color: [
                color.r.to_bits(),
                color.g.to_bits(),
                color.b.to_bits(),
                color.a.to_bits(),
            ],
        };
        if let Some(scratch) = self.vector_cache.get(cfg.series_id.as_str())
            && scratch.signature == signature
        {
            return Ok(Some(Arc::clone(&scratch.sources)));
        }

        let sources = Arc::new(GridSources {
            ids,
            epochs: signature.epochs.clone(),
        });
        let scratch = self.build_vector_scratch(signature, sources)?;

        if !self.in_frame {
            evict_if_full(
                &mut self.vector_cache,
                cfg.series_id.as_str(),
                VECTOR_SCRATCH_CACHE_LIMIT,
            );
        }
        self.vector_cache
            .try_reserve(1)
            .map_err(|error| FiggyError::StateAllocationFailed {
                resource: "vector scratch cache",
                reason: error.to_string(),
            })?;
        let receipt = Arc::clone(&scratch.sources);
        self.vector_cache.insert(cfg.series_id.clone(), scratch);
        Ok(Some(receipt))
    }

    /// An edge series' params and table (#669): `x` and `y` are its source
    /// and target index columns. The node series lends its coordinate
    /// columns and its marker size (borrowed from its config, the SSOT); the
    /// table carries the node count, the size map, the head, the bend and
    /// the gap (`vector_input_edges.wgsl`).
    #[cfg(feature = "network")]
    #[allow(clippy::too_many_arguments)]
    fn edge_params(
        &self,
        (cfg, edges, nodes, scatter): (
            &SeriesConfig,
            &model::EdgeSeries,
            &SeriesConfig,
            &crate::data_config::DataScatterStyleConfig,
        ),
        (source, target): (ColumnHandle, ColumnHandle),
        scale: f32,
        params: &mut data_render::vector::VectorParamsGpu,
        grid: &mut Vec<data_render::GridColumnGpu>,
        (ids, epochs): (&mut Vec<ColumnId>, &mut Vec<u64>),
    ) -> Result<()> {
        use data_render::vector as vector_render;
        let invalid = |reason: crate::RuleKind| FiggyError::InvalidSeriesConfig {
            series_id: cfg.series_id.clone(),
            kind: reason,
        };
        let alloc = |error: std::collections::TryReserveError| FiggyError::StateAllocationFailed {
            resource: "edge source ids",
            reason: error.to_string(),
        };
        let handle = |id: &str| {
            self.pool
                .handle_for(id)
                .ok_or_else(|| FiggyError::UnknownColumn { id: id.to_string() })
        };
        let epoch = |id: &str| {
            self.pool
                .allocation_epoch(id)
                .ok_or_else(|| FiggyError::UnknownColumn { id: id.to_string() })
        };
        let lane = |handle: &ColumnHandle| {
            u32::try_from(handle.offset / 4)
                .map_err(|_| invalid(crate::RuleKind::ColumnOffsetLaneOverflow))
        };
        let len32 = |handle: &ColumnHandle| u32::try_from(handle.len_values).unwrap_or(u32::MAX);
        // The ends: the node series' columns, read on every draw.
        let node_x = handle(&nodes.x_column)?;
        let node_y = handle(&nodes.y_column)?;
        params.u_base = lane(&source)?;
        params.u_len = len32(&source);
        params.v_base = lane(&target)?;
        params.v_len = len32(&target);
        params.x_base = lane(&node_x)?;
        params.y_base = lane(&node_y)?;
        params.x_len = len32(&node_x);
        params.y_len = len32(&node_y);
        let mut count = source.len_values.min(target.len_values);
        ids.try_reserve_exact(7).map_err(alloc)?;
        epochs.try_reserve_exact(7).map_err(alloc)?;
        for id in [
            &cfg.x_column,
            &cfg.y_column,
            &nodes.x_column,
            &nodes.y_column,
        ] {
            ids.push(id.clone());
            epochs.push(epoch(id)?);
        }
        let pair = |value: f64| {
            let (hi, lo) = crate::data::split_f64_to_f32_pair(value);
            [hi.to_bits(), lo.to_bits()]
        };
        let mut words = [0u32; vector_render::EDGE_TABLE_WORDS];
        words[0] = u32::try_from(node_x.len_values.min(node_y.len_values)).unwrap_or(u32::MAX);
        words[4] = (scatter.point_size * scale).to_bits();
        words[5] = (edges.gap_px * scale).to_bits();
        words[6] = edges.bend.to_bits();
        let mut flags = 0;
        if let Some(map) = scatter.point_size_map.as_ref() {
            let size = handle(&map.column)?;
            words[1] = lane(&size)?;
            words[2] = len32(&size);
            [words[8], words[9]] = pair(map.domain_min);
            [words[10], words[11]] = pair(map.domain_max);
            words[12] = (map.min_px * scale).to_bits();
            words[13] = (map.max_px * scale).to_bits();
            flags |= vector_render::EDGE_FLAG_SIZE_MAP;
            if matches!(map.scale, crate::data_config::SizeScale::Area) {
                flags |= vector_render::EDGE_FLAG_SIZE_AREA;
            }
            // A node past its size column is not drawn, so it has no end.
            words[0] = words[0].min(len32(&size));
            ids.push(map.column.clone());
            epochs.push(epoch(&map.column)?);
        }
        if let Some(map) = edges.width_map.as_ref() {
            let width = handle(&map.column)?;
            params.w_base = lane(&width)?;
            params.w_len = len32(&width);
            [words[14], words[15]] = pair(map.domain_min);
            [words[16], words[17]] = pair(map.domain_max);
            words[18] = (map.min_px * scale).to_bits();
            words[19] = (map.max_px * scale).to_bits();
            flags |= vector_render::EDGE_FLAG_WIDTH_MAP;
            if matches!(map.scale, crate::data_config::SizeScale::Area) {
                flags |= vector_render::EDGE_FLAG_WIDTH_AREA;
            }
            count = count.min(width.len_values);
            ids.push(map.column.clone());
            epochs.push(epoch(&map.column)?);
        }
        if let Some(map) = edges.color_map.as_ref() {
            let color = handle(&map.column)?;
            params.c_base = lane(&color)?;
            params.c_len = len32(&color);
            count = count.min(color.len_values);
            ids.push(map.column.clone());
            epochs.push(epoch(&map.column)?);
        }
        match edges.head {
            model::EdgeHead::Arrow => flags |= vector_render::EDGE_FLAG_HEAD_ARROW,
            model::EdgeHead::Bar => flags |= vector_render::EDGE_FLAG_HEAD_BAR,
            _ => {}
        }
        words[3] = flags;
        // A straight edge without a head is one instance. A straight edge
        // with a head is two, its shaft and its head, so the shaft's quad
        // is as wide as the stroke rather than the head along the whole
        // edge. A bent edge is its pieces.
        let pieces = if edges.bend != 0.0 {
            vector_render::EDGE_BEND_PIECES
        } else if flags & (vector_render::EDGE_FLAG_HEAD_ARROW | vector_render::EDGE_FLAG_HEAD_BAR)
            != 0
        {
            2
        } else {
            1
        };
        words[7] = pieces;
        params.width_px = edges.width_px * scale;
        params.head_length_px = edges.head_length_px * scale;
        params.head_width_px = edges.head_width_px * scale;
        params.count = u32::try_from(count)
            .ok()
            .and_then(|count| count.checked_mul(pieces))
            .ok_or(FiggyError::GpuResourceLimit {
                resource: "edge instances",
                requested: (count as u64).saturating_mul(u64::from(pieces)),
                limit: u64::from(u32::MAX),
            })?;
        grid.try_reserve_exact(vector_render::EDGE_TABLE_WORDS / 2)
            .map_err(|error| FiggyError::StateAllocationFailed {
                resource: "edge table",
                reason: error.to_string(),
            })?;
        grid.extend(
            words
                .chunks_exact(2)
                .map(|pair| data_render::GridColumnGpu {
                    base: pair[0],
                    len: pair[1],
                }),
        );
        Ok(())
    }

    /// Build the group-1 and group-2 state a signature describes.
    ///
    /// The signature (and the column receipt, which names the same columns
    /// the signature's epochs stamp) is this function's only input besides
    /// the device: the cache compares signatures, so whatever the build could
    /// read beyond one would be a change the compare cannot see. Keeping the
    /// build to the signature makes the compare complete by construction.
    fn build_vector_scratch(
        &self,
        signature: VectorSignature,
        sources: Arc<GridSources>,
    ) -> Result<VectorScratch> {
        use data_render::vector as vector_render;
        let params = &signature.params;
        let [r, g, b, a] = signature.color;
        let color = Color::new(
            f32::from_bits(r),
            f32::from_bits(g),
            f32::from_bits(b),
            f32::from_bits(a),
        );
        let style_buf = data_render::create_style_uniform_buffer(
            &self.device,
            &PrimitiveStyle::from_color_with_width(color, params.width_px),
        );
        let style_bg =
            data_render::create_style_bind_group(&self.device, &self.style_bgl, &style_buf);
        let vector_render::VectorDataBindGroup {
            bind_group: vector_bg,
            grid: grid_buffer,
            charge,
        } = vector_render::create_vector_data_bind_group(
            &self.device,
            &self.gpu_ledger,
            &self.vector_bgl,
            self.pool.buffer(),
            vector_render::VectorTables {
                grid: &signature.grid,
                stops: &signature.stops,
                params,
            },
        )?;
        // Grid form only: the `u` grid's lattice as a field, for the selected
        // cell outline; that pass reads only the lattice. The grid table
        // starts with the `u` grid's columns, which is all the field lattice
        // indexes; the same buffer serves both groups.
        let field = (signature.input == vector_render::VectorInput::Grid)
            .then(|| {
                let mut field_flags = 0u32;
                if params.flags & vector_render::VECTOR_FLAG_COLUMNS_ARE_Y != 0 {
                    field_flags |= data_render::FIELD_FLAG_COLUMNS_ARE_Y;
                }
                if params.flags & vector_render::VECTOR_FLAG_CENTERS != 0 {
                    field_flags |= data_render::FIELD_FLAG_CENTERS;
                }
                let field_params = data_render::FieldParamsGpu::cell_geometry(
                    params.x_base,
                    params.y_base,
                    params.x_len,
                    params.y_len,
                    params.cols,
                    params.rows,
                    field_flags,
                );
                data_render::create_field_cell_bind_group(
                    &self.device,
                    &self.gpu_ledger,
                    &self.field_bgl,
                    self.pool.buffer(),
                    &grid_buffer,
                    self.field_cell_tables,
                    &field_params,
                )
            })
            .transpose()?;
        let input = signature.input;
        let count = params.count;
        Ok(VectorScratch {
            signature,
            input,
            style_bg,
            vector_bg,
            charge,
            field,
            sources,
            count,
        })
    }
}

impl Renderer {
    pub(in crate::renderer) fn ensure_vector_scratches(
        &mut self,
        items: &[PanelDraw<'_>],
        scale: Option<f32>,
    ) -> Result<Vec<Arc<GridSources>>> {
        self.preparation_parts()
            .1
            .ensure_vector_scratches(items, scale)
    }

    pub(in crate::renderer) fn ensure_vector_scratch(
        &mut self,
        chart_config: &Config,
        cfg: &SeriesConfig,
        nodes: Option<&SeriesConfig>,
        scale: f32,
    ) -> Result<Option<Arc<GridSources>>> {
        self.preparation_parts()
            .1
            .ensure_vector_scratch(chart_config, cfg, nodes, scale)
    }
}

/// An edge series' node series (#669): the scatter series of its panel
/// that its `nodes` names. `None` for any other series.
pub(in crate::renderer) fn edge_nodes<'a>(
    cfg: &SeriesConfig,
    mut series: impl Iterator<Item = &'a SeriesConfig>,
) -> Option<&'a SeriesConfig> {
    let edges = cfg.render_type.edges()?;
    series.find(|s| s.series_id == edges.nodes && extract_scatter(&s.render_type).is_some())
}

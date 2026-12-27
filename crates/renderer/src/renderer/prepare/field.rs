//! Field preparation: the resolved grid, field signatures and scratch, and
//! the ensure_field_scratch path.

use super::*;

/// A grid declaration resolved against the pool — see `Renderer::resolve_grid`.
pub(in crate::renderer) struct ResolvedGrid {
    pub(in crate::renderer) x: ColumnHandle,
    pub(in crate::renderer) y: ColumnHandle,
    pub(in crate::renderer) grid: Vec<data_render::GridColumnGpu>,
    pub(in crate::renderer) epochs: Vec<u64>,
    pub(in crate::renderer) extent: MatrixExtent,
    pub(in crate::renderer) columns_are_y: bool,
    /// The coordinates are centres (`Centers` or `Hexagonal`), not edges.
    pub(in crate::renderer) centers: bool,
    /// The grid is a hexagonal lattice (#134).
    pub(in crate::renderer) hexagonal: bool,
}

/// Per-series field scratch cache limit, mirroring `ARC_PREFIX_CACHE_LIMIT`.
pub(in crate::renderer) const FIELD_SCRATCH_CACHE_LIMIT: usize = 256;

/// The grid columns a prepared field or contour read, and the allocation epochs
/// they had.
///
/// Shared with the `PreparedFrame` by `Arc`, so validating a token walks it
/// without allocating and a matrix' thousands of columns cost one pointer in the
/// token rather than a `HashMap` entry each.
#[derive(Debug)]
pub(in crate::renderer) struct GridSources {
    pub(in crate::renderer) ids: Vec<ColumnId>,
    pub(in crate::renderer) epochs: Vec<u64>,
}

/// What a cached field bind group was built from.
///
/// Everything the group-2 buffers hold, plus the pool layout it was resolved
/// against. Equality means the cached bind group is still exactly right, so a
/// prepare that changes nothing uploads nothing — which is the difference
/// between a 40 KB grid table per frame and one per change.
#[derive(Debug, PartialEq)]
pub(in crate::renderer) struct FieldSignature {
    pub(in crate::renderer) pool_layout_generation: u64,
    pub(in crate::renderer) params: data_render::FieldParamsGpu,
    pub(in crate::renderer) grid: Vec<data_render::GridColumnGpu>,
    pub(in crate::renderer) epochs: Vec<u64>,
    pub(in crate::renderer) levels: Vec<f32>,
    pub(in crate::renderer) stops: Vec<[f32; 4]>,
    pub(in crate::renderer) nan_color: [u32; 4],
    /// The premultiplied contour stroke colour per level: a triangle mesh's
    /// one group serves its fill and its contours (#210). Empty for a
    /// heatmap fill, whose group carries the padding entry.
    pub(in crate::renderer) level_colors: Vec<[f32; 4]>,
    /// A hexagonal grid's coordinate columns' allocation epochs (#692):
    /// the group is rebuilt, and its lattice checked again, when either
    /// column is replaced. `None` for every other grid.
    pub(in crate::renderer) lattice_epochs: Option<[u64; 2]>,
}

/// One field series' resolved GPU state.
pub(in crate::renderer) struct FieldScratch {
    pub(in crate::renderer) signature: FieldSignature,
    pub(in crate::renderer) style_bg: wgpu::BindGroup,
    pub(in crate::renderer) field_bg: wgpu::BindGroup,
    pub(in crate::renderer) charge: crate::gpu_memory::SharedCharge,
    pub(in crate::renderer) sources: Arc<GridSources>,
    pub(in crate::renderer) drawable: bool,
    /// A hexagonal grid's lattice check (#692), submitted when the group
    /// was built; `None` for every other grid.
    pub(in crate::renderer) lattice: Option<data_render::hex_lattice::HexLatticeCheck>,
}

/// The contour levels a render type declares, as the f32s both the fill's band
/// quantization and the implicit contour shader compare against.
///
/// Padded to one entry when there are none: a storage binding cannot be
/// zero-sized, and the real count travels in the params uniform.
/// What every colour-mapped primitive's GPU params take from the chart
/// colourbar: the z bounds as hi/lo pairs, already log10 under a logarithmic
/// bar, and the premultiplied `nan_color`.
///
/// The log bounds are taken here, in f64: doing it in the shader would lose
/// the precision the bounds were written with, and `validate_renderer_config`
/// has already refused a log colourbar whose lower bound is not positive. One
/// place for the field, the point colour map and the vector colour map, so
/// their shaders (which share the ramp, SHADER_COMMON.md §5.4) read bounds
/// computed the same way.
pub(in crate::renderer) struct ColorbarGpu {
    pub(in crate::renderer) log_z: bool,
    pub(in crate::renderer) z_min: [f32; 2],
    pub(in crate::renderer) z_max: [f32; 2],
    pub(in crate::renderer) nan_color_premul: [f32; 4],
}

pub(in crate::renderer) fn colorbar_gpu(bar: &crate::config::ColorBarOptions) -> ColorbarGpu {
    let log_z = matches!(bar.axis.scale, AxisScale::Logarithmic);
    let bound = |value: f64| {
        let transformed = if log_z { value.log10() } else { value };
        let (hi, lo) = crate::data::split_f64_to_f32_pair(transformed);
        [hi, lo]
    };
    let nan = bar.nan_color;
    let alpha = nan.a.clamp(0.0, 1.0);
    ColorbarGpu {
        log_z,
        z_min: bound(bar.axis.min),
        z_max: bound(bar.axis.max),
        nan_color_premul: [nan.r * alpha, nan.g * alpha, nan.b * alpha, alpha],
    }
}

/// The colourbar's ramp control points as straight RGBA for a storage
/// binding. `stop_count` is the real count; the table keeps one padding entry
/// when the map has none, because a storage binding cannot be zero-sized.
pub(in crate::renderer) struct ColorbarStops {
    pub(in crate::renderer) stops: Vec<[f32; 4]>,
    pub(in crate::renderer) stop_count: u32,
}

pub(in crate::renderer) fn colorbar_stops(
    label: &'static str,
    bar: &crate::config::ColorBarOptions,
) -> Result<ColorbarStops> {
    let mut stops = crate::gpu_contour::try_collect(
        label,
        bar.colormap
            .stops()
            .iter()
            .map(|color| [color.r, color.g, color.b, color.a]),
    )?;
    let stop_count = u32::try_from(stops.len()).unwrap_or(u32::MAX);
    if stops.is_empty() {
        stops.push([0.0; 4]);
    }
    Ok(ColorbarStops { stops, stop_count })
}

/// An image's channel table (#139, #662): for each drawn channel (an RGB
/// image's three, a channel image's visible ones, in order) its window as
/// the f32 pairs of its two ends, `[lo.hi, lo.lo, hi.hi, hi.lo]`, and its
/// colour with its gamma in place of alpha; then the drawn channel count.
/// Sized by the channel count, which nothing caps (rule 10).
fn image_tables(rt: &DataRenderType) -> Result<(Vec<f32>, Vec<[f32; 4]>, u32)> {
    let pair = |v: f64| crate::data::split_f64_to_f32_pair(v);
    let count = rt.image_grid_count();
    let mut levels = Vec::new();
    let mut colors = Vec::new();
    levels
        .try_reserve_exact(count.max(1) * 4)
        .and_then(|()| colors.try_reserve_exact(count.max(1)))
        .map_err(|error| FiggyError::StateAllocationFailed {
            resource: "image channel table",
            reason: error.to_string(),
        })?;
    let mut push = |window: [f64; 2], color: [f32; 3], gamma: f32| {
        let (lo_hi, lo_lo) = pair(window[0]);
        let (hi_hi, hi_lo) = pair(window[1]);
        levels.extend_from_slice(&[lo_hi, lo_lo, hi_hi, hi_lo]);
        colors.push([color[0], color[1], color[2], gamma]);
    };
    match rt {
        DataRenderType::RgbImage(RgbImageSeries { range, .. }) => {
            push(*range, [1.0, 0.0, 0.0], 1.0);
            push(*range, [0.0, 1.0, 0.0], 1.0);
            push(*range, [0.0, 0.0, 1.0], 1.0);
        }
        DataRenderType::ChannelImage(series) => {
            for channel in series.channels.iter().filter(|c| c.visible) {
                let c = channel.color;
                push(channel.window, [c.r, c.g, c.b], channel.gamma);
            }
        }
        _ => return Err(FiggyError::internal("an image series has channels")),
    }
    let drawn = u32::try_from(colors.len()).unwrap_or(u32::MAX);
    // A storage binding is never empty: an image with no visible channel
    // binds one padding entry and draws nothing.
    if colors.is_empty() {
        levels.extend_from_slice(&[0.0; 4]);
        colors.push([0.0; 4]);
    }
    Ok((levels, colors, drawn))
}

impl PrepareContext<'_> {
    pub(in crate::renderer) fn ensure_field_scratches(
        &mut self,
        items: &[PanelDraw<'_>],
    ) -> Result<Vec<Arc<GridSources>>> {
        self.frame_batch(|ctx| ctx.ensure_field_scratches_in_frame(items))
    }

    fn ensure_field_scratches_in_frame(
        &mut self,
        items: &[PanelDraw<'_>],
    ) -> Result<Vec<Arc<GridSources>>> {
        retain_frame_series(&mut self.field_cache, items, FIELD_SCRATCH_CACHE_LIMIT);
        let mut receipts = Vec::new();
        for item in items {
            for series in item.series {
                let cfg = series.config;
                if !effective_series_primitives(&item.chart_config.draw_style, &cfg.render_type)
                    .field
                {
                    continue;
                }
                let sources =
                    self.ensure_field_scratch(item.chart_config, cfg, series.style.display_scale)?;
                receipts
                    .try_reserve(1)
                    .map_err(|error| FiggyError::StateAllocationFailed {
                        resource: "field source receipts",
                        reason: error.to_string(),
                    })?;
                receipts.push(sources);
            }
        }
        Ok(receipts)
    }

    /// Resolve every triangle mesh series' group 2 (#210), reusing what has
    /// not changed: one group per mesh serves its fill and its contours.
    /// `scale` is the export multiplier the contour stroke width takes, as
    /// `ensure_contour_scratches`' is.
    pub(in crate::renderer) fn ensure_mesh_scratches(
        &mut self,
        items: &[PanelDraw<'_>],
        scale: f32,
    ) -> Result<Vec<Arc<GridSources>>> {
        self.frame_batch(|ctx| ctx.ensure_mesh_scratches_in_frame(items, scale))
    }

    fn ensure_mesh_scratches_in_frame(
        &mut self,
        items: &[PanelDraw<'_>],
        scale: f32,
    ) -> Result<Vec<Arc<GridSources>>> {
        retain_frame_series(&mut self.field_cache, items, FIELD_SCRATCH_CACHE_LIMIT);
        let mut receipts = Vec::new();
        for item in items {
            for series in item.series {
                let cfg = series.config;
                let primitives =
                    effective_series_primitives(&item.chart_config.draw_style, &cfg.render_type);
                if !(primitives.mesh || primitives.mesh_contour) {
                    continue;
                }
                let sources = self.ensure_mesh_scratch(item.chart_config, cfg, scale)?;
                receipts
                    .try_reserve(1)
                    .map_err(|error| FiggyError::StateAllocationFailed {
                        resource: "mesh source receipts",
                        reason: error.to_string(),
                    })?;
                receipts.push(sources);
            }
        }
        Ok(receipts)
    }

    /// Build or reuse one triangle mesh series' group 2 (#210, SHADER_COMMON.md
    /// §5.25): the field's layout under `FIELD_FLAG_MESH`, the vertex
    /// coordinate columns in the coordinate slots, the triangle count in
    /// `rows`, and a table of the value column, the triangle index column
    /// and, on a 3D chart, the height column. The fill's colourbar and bands
    /// and the contours' levels, stroke width and colours share the one
    /// group, cached in `field_cache` under the series id and compared by
    /// its signature like a heatmap's.
    pub(in crate::renderer) fn ensure_mesh_scratch(
        &mut self,
        chart_config: &Config,
        cfg: &SeriesConfig,
        scale: f32,
    ) -> Result<Arc<GridSources>> {
        let mesh = cfg
            .render_type
            .tri_mesh()
            .ok_or(FiggyError::internal("a mesh series has a mesh"))?;
        let bar =
            chart_config
                .colorbar
                .as_ref()
                .ok_or_else(|| FiggyError::InvalidSeriesConfig {
                    series_id: cfg.series_id.clone(),
                    kind: crate::RuleKind::TriMeshColorbar,
                })?;
        let unknown = |id: &str| FiggyError::UnknownColumn { id: id.to_owned() };
        let x = self
            .pool
            .handle_for(&cfg.x_column)
            .ok_or_else(|| unknown(&cfg.x_column))?;
        let y = self
            .pool
            .handle_for(&cfg.y_column)
            .ok_or_else(|| unknown(&cfg.y_column))?;
        let values_id = mesh.values.column.as_str();
        let values = self
            .pool
            .handle_for(values_id)
            .ok_or_else(|| unknown(values_id))?;
        let triangles = self
            .pool
            .triangles(&mesh.triangles)
            .ok_or_else(|| unknown(&mesh.triangles))?;
        let member = triangles.slot().indices.as_str();
        let indices = triangles.indices().ok_or_else(|| unknown(member))?;
        let triangle_count = triangles.stats().triangles;
        // On a 3D chart the height column (`z_column`) is the table's third
        // entry (`MESH_HEIGHTS` in `surface_input_mesh.wgsl`): the surface reads it, and its epoch
        // stamps the signature, so a new upload rebuilds the group.
        let height_id = chart_config.drawn_z_column(cfg);
        let height = height_id
            .map(|id| self.pool.handle_for(id).ok_or_else(|| unknown(id)))
            .transpose()?;
        let epoch = |id: &str| self.pool.allocation_epoch(id).ok_or_else(|| unknown(id));
        let epochs = [epoch(values_id)?, epoch(member)?];
        let height_epoch = height_id.map(epoch).transpose()?;
        let column = |handle: &ColumnHandle, resource| -> Result<data_render::GridColumnGpu> {
            Ok(data_render::GridColumnGpu {
                base: lane_u32(handle.offset / 4, resource)?,
                len: u32::try_from(handle.len_values).unwrap_or(u32::MAX),
            })
        };
        // Fixed tables: the value and index columns, then the height column
        // on a 3D chart; `entries` of them are live.
        let mut grid = [
            column(&values, "mesh value column lane")?,
            column(&indices, "mesh index column lane")?,
            data_render::GridColumnGpu { base: 0, len: 0 },
        ];
        let mut epoch_table = [epochs[0], epochs[1], 0];
        if let Some(handle) = height.as_ref() {
            grid[2] = column(handle, "mesh height column lane")?;
        }
        if let Some(height_epoch) = height_epoch {
            epoch_table[2] = height_epoch;
        }
        let entries = 2 + usize::from(height.is_some());
        let grid = &grid[..entries];
        let epoch_table = &epoch_table[..entries];

        let mut flags = data_render::FIELD_FLAG_MESH;
        if mesh.values.at == crate::MeshValueLocation::Faces {
            flags |= data_render::FIELD_FLAG_FACE_VALUES;
        }
        let opacity = match &mesh.fill {
            Some(fill) => {
                if matches!(fill.shading, crate::data_config::Shading::Interpolated) {
                    flags |= data_render::FIELD_FLAG_INTERPOLATED;
                }
                if matches!(fill.mode, crate::data_config::FillMode::Bands) {
                    flags |= data_render::FIELD_FLAG_BANDS;
                }
                fill.opacity.clamp(0.0, 1.0)
            }
            None => 1.0,
        };
        let colorbar = colorbar_gpu(bar);
        if colorbar.log_z {
            flags |= data_render::FIELD_FLAG_LOG_Z;
        }
        let declared: &[f64] = mesh.contour.as_ref().map_or(&[], |c| &c.levels);
        if declared.len() > crate::data_config::MAX_CONTOUR_LEVELS {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: cfg.series_id.clone(),
                kind: crate::RuleKind::ContourLevelCount {
                    count: declared.len() as u64,
                    max: crate::data_config::MAX_CONTOUR_LEVELS as u64,
                },
            });
        }
        let level_count = u32::try_from(declared.len()).unwrap_or(u32::MAX);
        let level_color = |contour: &crate::data_config::ContourConfig, index: usize| {
            let color = contour
                .per_level_color
                .as_ref()
                .and_then(|colors| colors.get(index))
                .copied()
                .unwrap_or(contour.line.line_color);
            let a = color.a.clamp(0.0, 1.0);
            [color.r * a, color.g * a, color.b * a, a]
        };
        let level_color_count = match &mesh.contour {
            Some(_) => declared.len(),
            None => 0,
        };
        let colormap = bar.colormap.stops();
        let params = data_render::FieldParamsGpu {
            x_base: lane_u32(x.offset / 4, "mesh x column lane")?,
            y_base: lane_u32(y.offset / 4, "mesh y column lane")?,
            x_len: u32::try_from(x.len_values).unwrap_or(u32::MAX),
            y_len: u32::try_from(y.len_values).unwrap_or(u32::MAX),
            cols: u32::try_from(entries).unwrap_or(u32::MAX),
            rows: triangle_count,
            level_count,
            stop_count: u32::try_from(colormap.len()).unwrap_or(u32::MAX),
            flags,
            opacity,
            line_width_px: mesh
                .contour
                .as_ref()
                .map_or(0.0, |contour| contour.line.line_width * scale),
            level_color_count: u32::try_from(level_color_count).unwrap_or(u32::MAX),
            z_min: colorbar.z_min,
            z_max: colorbar.z_max,
            image: [0; 4],
            cell: [0; 4],
            cell_px: [0.0; 4],
            border_color: [0.0; 4],
            outline_color: [0.0; 4],
        };
        let nan = bar.nan_color;
        let nan_color = [
            nan.r.to_bits(),
            nan.g.to_bits(),
            nan.b.to_bits(),
            nan.a.to_bits(),
        ];
        let pool_layout_generation = self.pool.layout_generation();
        // Compare against the config before building anything: a frame that
        // changes nothing allocates nothing.
        if let Some(scratch) = self.field_cache.get(cfg.series_id.as_str()) {
            let cached = &scratch.signature;
            let levels_match = if declared.is_empty() {
                cached.levels.as_slice() == [0.0]
            } else {
                cached.levels.len() == declared.len()
                    && cached
                        .levels
                        .iter()
                        .zip(declared)
                        .all(|(cached, level)| *cached == *level as f32)
            };
            let stops_match = if colormap.is_empty() {
                cached.stops.as_slice() == [[0.0; 4]]
            } else {
                cached.stops.len() == colormap.len()
                    && cached
                        .stops
                        .iter()
                        .zip(colormap)
                        .all(|(cached, color)| *cached == [color.r, color.g, color.b, color.a])
            };
            let level_colors_match = match &mesh.contour {
                Some(contour) => {
                    cached.level_colors.len() == declared.len()
                        && cached
                            .level_colors
                            .iter()
                            .enumerate()
                            .all(|(index, cached)| *cached == level_color(contour, index))
                }
                None => cached.level_colors.is_empty(),
            };
            if cached.pool_layout_generation == pool_layout_generation
                && cached.params == params
                && cached.grid.as_slice() == grid
                && cached.epochs.as_slice() == epoch_table
                && levels_match
                && stops_match
                && cached.nan_color == nan_color
                && level_colors_match
            {
                return Ok(Arc::clone(&scratch.sources));
            }
        }
        let ColorbarStops { stops, .. } = colorbar_stops("mesh colourmap stops", bar)?;
        let mut levels = crate::gpu_contour::try_collect(
            "mesh contour levels",
            declared.iter().map(|l| *l as f32),
        )?;
        if levels.is_empty() {
            levels.push(0.0);
        }
        let level_colors = match &mesh.contour {
            Some(contour) => crate::gpu_contour::try_collect(
                "mesh contour level colours",
                (0..declared.len()).map(|index| level_color(contour, index)),
            )?,
            None => Vec::new(),
        };
        let alloc = |resource: &'static str| {
            move |error: std::collections::TryReserveError| FiggyError::StateAllocationFailed {
                resource,
                reason: error.to_string(),
            }
        };
        let mut grid_table = Vec::new();
        grid_table
            .try_reserve_exact(entries)
            .map_err(alloc("mesh grid table"))?;
        grid_table.extend_from_slice(grid);
        let mut epoch_list = Vec::new();
        epoch_list
            .try_reserve_exact(entries)
            .map_err(alloc("mesh grid epochs"))?;
        epoch_list.extend_from_slice(epoch_table);
        let signature = FieldSignature {
            pool_layout_generation,
            params,
            grid: grid_table,
            epochs: epoch_list,
            levels,
            stops,
            nan_color,
            level_colors,
            lattice_epochs: None,
        };
        let mut ids = Vec::new();
        ids.try_reserve_exact(entries)
            .map_err(alloc("mesh source ids"))?;
        ids.push(values_id.to_owned());
        ids.push(member.to_owned());
        ids.extend(height_id.map(str::to_owned));
        let mut owned = Vec::new();
        owned
            .try_reserve_exact(entries)
            .map_err(alloc("mesh source epochs"))?;
        owned.extend_from_slice(epoch_table);
        let sources = Arc::new(GridSources { ids, epochs: owned });
        let scratch = self.build_field_scratch(signature, sources)?;
        if !self.in_frame {
            evict_if_full(
                &mut self.field_cache,
                cfg.series_id.as_str(),
                FIELD_SCRATCH_CACHE_LIMIT,
            );
        }
        self.field_cache
            .try_reserve(1)
            .map_err(alloc("field scratch cache"))?;
        let receipt = Arc::clone(&scratch.sources);
        self.field_cache.insert(cfg.series_id.clone(), scratch);
        Ok(receipt)
    }

    /// A grid declaration resolved against the pool: the coordinate handles, the
    /// `(base, len)` table, the per-column allocation epochs, and the extent.
    ///
    /// Shared by the field and the contour paths so that "what does this
    /// declaration point at right now" has one answer. Both need every part of
    /// it, and a second copy of the resolution is a second place for the two to
    /// disagree about which cell holds which value.
    pub(in crate::renderer) fn resolve_grid(
        &self,
        cfg: &SeriesConfig,
        matrix: &crate::data_config::MatrixRef,
    ) -> Result<ResolvedGrid> {
        let alloc = |resource: &'static str| {
            move |error: std::collections::TryReserveError| FiggyError::StateAllocationFailed {
                resource,
                reason: error.to_string(),
            }
        };
        let x = self
            .pool
            .handle_for(&cfg.x_column)
            .ok_or_else(|| FiggyError::UnknownColumn {
                id: cfg.x_column.clone(),
            })?;
        let y = self
            .pool
            .handle_for(&cfg.y_column)
            .ok_or_else(|| FiggyError::UnknownColumn {
                id: cfg.y_column.clone(),
            })?;

        let mut grid = Vec::new();
        grid.try_reserve_exact(matrix.columns.len().max(1))
            .map_err(alloc("field grid table"))?;
        let mut epochs = Vec::new();
        epochs
            .try_reserve_exact(matrix.columns.len())
            .map_err(alloc("field grid epochs"))?;
        let mut lengths = Vec::new();
        lengths
            .try_reserve_exact(matrix.columns.len())
            .map_err(alloc("field grid column lengths"))?;
        for id in &matrix.columns {
            let handle = self
                .pool
                .handle_for(id)
                .ok_or_else(|| FiggyError::UnknownColumn { id: id.clone() })?;
            let epoch = self
                .pool
                .allocation_epoch(id)
                .ok_or_else(|| FiggyError::UnknownColumn { id: id.clone() })?;
            lengths.push(handle.len_values);
            epochs.push(epoch);
            grid.push(data_render::GridColumnGpu {
                base: u32::try_from(handle.offset / 4).map_err(|_| {
                    FiggyError::InvalidSeriesConfig {
                        series_id: cfg.series_id.clone(),
                        kind: crate::RuleKind::GridColumnOffsetOverflow,
                    }
                })?,
                len: u32::try_from(handle.len_values).unwrap_or(u32::MAX),
            });
        }
        let mut index = 0usize;
        let extent = matrix_extent(matrix, x.len_values, y.len_values, |_| {
            let len = lengths.get(index).copied().unwrap_or(0);
            index += 1;
            len
        });
        // A storage binding cannot be zero-sized, so an empty table is padded.
        // The real count travels in the params uniform.
        if grid.is_empty() {
            grid.push(data_render::GridColumnGpu { base: 0, len: 0 });
        }
        Ok(ResolvedGrid {
            x,
            y,
            grid,
            epochs,
            extent,
            columns_are_y: matches!(
                matrix.orientation,
                crate::data_config::MatrixOrientation::ColumnsAreY
            ),
            centers: !matches!(matrix.grid_layout, crate::data_config::GridLayout::Edges),
            hexagonal: matches!(
                matrix.grid_layout,
                crate::data_config::GridLayout::Hexagonal
            ),
        })
    }

    /// The grid columns a resolved declaration read, as a shared receipt.
    pub(in crate::renderer) fn grid_receipt(
        matrix: &crate::data_config::MatrixRef,
        epochs: &[u64],
    ) -> Result<Arc<GridSources>> {
        let alloc = |resource: &'static str| {
            move |error: std::collections::TryReserveError| FiggyError::StateAllocationFailed {
                resource,
                reason: error.to_string(),
            }
        };
        let mut ids = Vec::new();
        ids.try_reserve_exact(matrix.columns.len())
            .map_err(alloc("grid source ids"))?;
        ids.extend(matrix.columns.iter().cloned());
        let mut owned = Vec::new();
        owned
            .try_reserve_exact(epochs.len())
            .map_err(alloc("grid source epochs"))?;
        owned.extend_from_slice(epochs);
        Ok(Arc::new(GridSources { ids, epochs: owned }))
    }

    /// Build or reuse one field series' group-2 bind group.
    ///
    /// The signature is compared before anything is created, so a steady frame
    /// uploads nothing at all. When it does differ, the new buffers replace the
    /// old ones outright — a live `PreparedFrame` holds its own refcounted clone
    /// of the bind group, so nothing it can still draw with is disturbed. That is
    /// why this needs none of `arc_cache`'s immutable keyed results: the field
    /// buffers themselves are already immutable snapshots.
    ///
    /// `scale` is the render scale the cell style's widths (#827) are drawn
    /// at, as a contour's stroke width.
    pub(in crate::renderer) fn ensure_field_scratch(
        &mut self,
        chart_config: &Config,
        cfg: &SeriesConfig,
        scale: f32,
    ) -> Result<Arc<GridSources>> {
        let rt = &cfg.render_type;
        let matrix =
            extract_matrix(rt).ok_or(FiggyError::internal("a field series has a matrix"))?;
        // An image (#139, #662) has no fill config: its shading and opacity
        // are its own fields, its mode continuous.
        let image = rt.image_grid_count() > 0;
        let image_fill;
        let fill = match (extract_field_fill(rt), rt) {
            (Some(fill), _) => fill,
            (
                None,
                DataRenderType::RgbImage(RgbImageSeries {
                    shading, opacity, ..
                }),
            ) => {
                image_fill = crate::data_config::FieldFillConfig::new()
                    .with_mode(crate::data_config::FillMode::Continuous)
                    .with_shading(shading.clone())
                    .with_opacity(*opacity);
                &image_fill
            }
            (None, DataRenderType::ChannelImage(series)) => {
                image_fill = crate::data_config::FieldFillConfig::new()
                    .with_mode(crate::data_config::FillMode::Continuous)
                    .with_shading(series.shading.clone())
                    .with_opacity(series.opacity);
                &image_fill
            }
            (None, _) => return Err(FiggyError::internal("a field series has a fill config")),
        };
        validate_contour_level_count(cfg.series_id.as_str(), rt)?;
        // A field reads its z range and colours from the colourbar; an image
        // reads none (its colours are its data).
        let bar = match image {
            true => None,
            false => Some(chart_config.colorbar.as_ref().ok_or_else(|| {
                FiggyError::InvalidSeriesConfig {
                    series_id: cfg.series_id.clone(),
                    kind: crate::RuleKind::FieldColorbarRequired,
                }
            })?),
        };
        // An image's drawn channels (#139, #662): an RGB image's three, a
        // channel image's visible ones. Their tables follow each other in
        // one table, `stride` entries apart, the first at the start; the
        // drawn extent is the smallest of them.
        let drawn = |k: usize| match rt {
            DataRenderType::ChannelImage(series) => series.channels[k].visible,
            _ => true,
        };
        let mut image_grids = (0..rt.image_grid_count())
            .filter(|&k| drawn(k))
            .filter_map(|k| rt.image_grid(k));
        let first = match image {
            true => image_grids.next().unwrap_or(matrix),
            false => matrix,
        };
        let mut resolved = self.resolve_grid(cfg, first)?;
        let mut image_stride = 0u32;
        if image {
            if !first.columns.is_empty() {
                resolved.grid.truncate(first.columns.len());
            }
            image_stride = u32::try_from(first.columns.len()).unwrap_or(u32::MAX);
            for channel in image_grids {
                let other = self.resolve_grid(cfg, channel)?;
                resolved.extent.cols = resolved.extent.cols.min(other.extent.cols);
                resolved.extent.rows = resolved.extent.rows.min(other.extent.rows);
                resolved.extent.truncated |= other.extent.truncated;
                resolved
                    .grid
                    .try_reserve(channel.columns.len())
                    .and_then(|()| resolved.epochs.try_reserve(channel.columns.len()))
                    .map_err(|error| FiggyError::StateAllocationFailed {
                        resource: "image channel grid table",
                        reason: error.to_string(),
                    })?;
                resolved
                    .grid
                    .extend(other.grid.iter().take(channel.columns.len()).copied());
                resolved.epochs.extend_from_slice(&other.epochs);
            }
        }
        // A surface coloured by a second grid on a 3D chart: its columns
        // follow the height columns in the same table (`color_base` is the
        // height column count), so the surface reads both through one group.
        let color_matrix = chart_config
            .view_3d()
            .and(rt.surface_style())
            .and_then(|style| style.color_matrix.as_ref());
        if let Some(color) = color_matrix {
            let colors = self.resolve_grid(cfg, color)?;
            if !matrix.columns.is_empty() {
                resolved.grid.truncate(matrix.columns.len());
            }
            resolved
                .grid
                .try_reserve(color.columns.len())
                .and_then(|()| resolved.epochs.try_reserve(color.columns.len()))
                .map_err(|error| FiggyError::StateAllocationFailed {
                    resource: "surface colour grid table",
                    reason: error.to_string(),
                })?;
            resolved
                .grid
                .extend(colors.grid.iter().take(color.columns.len()).copied());
            resolved.epochs.extend_from_slice(&colors.epochs);
        }

        // The cell style's lists follow the grid's columns in the table
        // (#827): SSOT configuration, copied into the table it is drawn from.
        let cell_style = cell_style_params(chart_config, cfg, fill, &mut resolved.grid, scale)?;

        let mut flags = 0u32;
        if cell_style.is_some() {
            flags |= data_render::FIELD_FLAG_CELL_STYLE;
        }
        if resolved.columns_are_y {
            flags |= data_render::FIELD_FLAG_COLUMNS_ARE_Y;
        }
        if resolved.centers {
            flags |= data_render::FIELD_FLAG_CENTERS;
        }
        if resolved.hexagonal {
            flags |= data_render::FIELD_FLAG_HEXAGONAL;
        }
        if crate::data_render::field_is_diagonal(rt) {
            flags |= data_render::FIELD_FLAG_DIAGONAL;
        }
        let interpolated = matches!(fill.shading, crate::data_config::Shading::Interpolated);
        if interpolated {
            flags |= data_render::FIELD_FLAG_INTERPOLATED;
        }
        if matches!(fill.mode, crate::data_config::FillMode::Bands) {
            flags |= data_render::FIELD_FLAG_BANDS;
        }
        // The z range: the colourbar's, or an image's channel range (the
        // pairs of its two ends; never logarithmic). An image's stop table
        // is the one padding entry a storage binding needs.
        let (z_min, z_max, stops, stop_count, nan) = match (bar, rt) {
            (Some(bar), _) => {
                let colorbar = colorbar_gpu(bar);
                if colorbar.log_z {
                    flags |= data_render::FIELD_FLAG_LOG_Z;
                }
                let ColorbarStops { stops, stop_count } =
                    colorbar_stops("field colourmap stops", bar)?;
                (
                    colorbar.z_min,
                    colorbar.z_max,
                    stops,
                    stop_count,
                    bar.nan_color,
                )
            }
            (None, DataRenderType::RgbImage(_) | DataRenderType::ChannelImage(_)) => {
                flags |= data_render::FIELD_FLAG_RGB;
                let pair = |v: f64| {
                    let (hi, lo) = crate::data::split_f64_to_f32_pair(v);
                    [hi, lo]
                };
                let mut stops = Vec::new();
                stops
                    .try_reserve_exact(1)
                    .map_err(|error| FiggyError::StateAllocationFailed {
                        resource: "image stop padding",
                        reason: error.to_string(),
                    })?;
                stops.push([0.0; 4]);
                // The windows are the channel table's (`image_tables`); the
                // z range is unread.
                (
                    pair(0.0),
                    pair(0.0),
                    stops,
                    0,
                    Color::new(0.0, 0.0, 0.0, 0.0),
                )
            }
            (None, _) => {
                return Err(FiggyError::internal(
                    "a field without a colourbar is an image",
                ));
            }
        };

        // An image's channel table (#139, #662): each drawn channel's
        // window as two f32 pairs in `levels` and its colour, with its gamma
        // in place of alpha, in `level_colors`.
        let (levels, level_colors, image_channels) = if image {
            image_tables(rt)?
        } else {
            (contour_levels(rt)?, Vec::new(), 0)
        };
        let level_count = u32::try_from(declared_level_count(rt)).unwrap_or(u32::MAX);
        // A hexagonal grid's lattice is checked again when a coordinate
        // column is replaced (#692): the "allocation identity" pattern.
        let lattice_epochs = if resolved.hexagonal {
            let epoch = |id: &str| {
                self.pool
                    .allocation_epoch(id)
                    .ok_or_else(|| FiggyError::UnknownColumn { id: id.to_owned() })
            };
            Some([epoch(&cfg.x_column)?, epoch(&cfg.y_column)?])
        } else {
            None
        };

        let params = data_render::FieldParamsGpu {
            x_base: lane_u32(resolved.x.offset / 4, "field x column lane")?,
            y_base: lane_u32(resolved.y.offset / 4, "field y column lane")?,
            x_len: u32::try_from(resolved.x.len_values).unwrap_or(u32::MAX),
            y_len: u32::try_from(resolved.y.len_values).unwrap_or(u32::MAX),
            cols: u32::try_from(resolved.extent.cols).unwrap_or(u32::MAX),
            rows: u32::try_from(resolved.extent.rows).unwrap_or(u32::MAX),
            level_count,
            stop_count,
            flags,
            opacity: fill.opacity.clamp(0.0, 1.0),
            // Contour-only; a fill draws no strokes and reads no level colours.
            line_width_px: 0.0,
            level_color_count: 0,
            z_min,
            z_max,
            // An RGB image paints only where all three channels have a
            // value; a channel image's missing value adds nothing.
            image: [
                image_stride,
                0,
                image_channels,
                u32::from(matches!(rt, DataRenderType::RgbImage(_))),
            ],
            cell: [0; 4],
            cell_px: [0.0; 4],
            border_color: [0.0; 4],
            outline_color: [0.0; 4],
        };
        let mut params = params;
        if let Some(style) = cell_style {
            params.cell = style.cell;
            params.cell_px = style.cell_px;
            params.border_color = style.border_color;
            params.outline_color = style.outline_color;
        }
        let signature = FieldSignature {
            pool_layout_generation: self.pool.layout_generation(),
            params,
            grid: resolved.grid,
            epochs: resolved.epochs,
            levels,
            stops,
            // Bits, not floats: the signature has to be comparable, and two
            // NaN alphas that differ in bits are two different configs.
            nan_color: [
                nan.r.to_bits(),
                nan.g.to_bits(),
                nan.b.to_bits(),
                nan.a.to_bits(),
            ],
            level_colors,
            lattice_epochs,
        };

        if let Some(scratch) = self.field_cache.get(cfg.series_id.as_str())
            && scratch.signature == signature
        {
            return Ok(Arc::clone(&scratch.sources));
        }

        // The receipt names every column the table reads, in its order: a
        // surface's colour grid after the matrix, or an image's drawn
        // channels.
        let extra = color_matrix.into_iter();
        let image_receipt = (0..rt.image_grid_count())
            .filter(|&k| drawn(k))
            .filter_map(|k| rt.image_grid(k))
            .skip(1);
        let mut all;
        let receipt_matrix = if color_matrix.is_none() && image_receipt.clone().next().is_none() {
            first
        } else {
            all = first.clone();
            let added: usize = extra
                .clone()
                .chain(image_receipt.clone())
                .map(|m| m.columns.len())
                .sum();
            all.columns
                .try_reserve(added)
                .map_err(|error| FiggyError::StateAllocationFailed {
                    resource: "field grid receipt",
                    reason: error.to_string(),
                })?;
            for m in extra.chain(image_receipt) {
                all.columns.extend(m.columns.iter().cloned());
            }
            &all
        };
        let sources = Self::grid_receipt(receipt_matrix, &signature.epochs)?;
        let scratch = self.build_field_scratch(signature, sources)?;

        // Bounded like `arc_cache`: a host cycling through thousands of series
        // ids must not grow this without limit. A frame's batch bounded it
        // before it began and evicts nothing while it runs.
        if !self.in_frame {
            evict_if_full(
                &mut self.field_cache,
                cfg.series_id.as_str(),
                FIELD_SCRATCH_CACHE_LIMIT,
            );
        }
        self.field_cache
            .try_reserve(1)
            .map_err(|error| FiggyError::StateAllocationFailed {
                resource: "field scratch cache",
                reason: error.to_string(),
            })?;
        let receipt = Arc::clone(&scratch.sources);
        self.field_cache.insert(cfg.series_id.clone(), scratch);
        Ok(receipt)
    }

    /// Build the group-2 state a signature describes.
    ///
    /// The signature (and the column receipt, which names the same columns
    /// the signature's epochs stamp) is this function's only input besides
    /// the device: the cache compares signatures, so whatever the build could
    /// read beyond one would be a change the compare cannot see. Keeping the
    /// build to the signature makes the compare complete by construction.
    fn build_field_scratch(
        &mut self,
        signature: FieldSignature,
        sources: Arc<GridSources>,
    ) -> Result<FieldScratch> {
        let params = &signature.params;
        // Interpolated shading spans point-to-point, so it needs two samples
        // along each axis before it has a quad to draw. A mesh draws when it
        // has a triangle (#210).
        let interpolated = params.flags & data_render::FIELD_FLAG_INTERPOLATED != 0;
        let minimum = if interpolated { 2 } else { 1 };
        let drawable = if params.flags & data_render::FIELD_FLAG_MESH != 0 {
            params.rows >= 1
        } else {
            params.cols >= minimum && params.rows >= minimum
        };

        let [r, g, b, a] = signature.nan_color;
        let nan_color = Color::new(
            f32::from_bits(r),
            f32::from_bits(g),
            f32::from_bits(b),
            f32::from_bits(a),
        );
        let nan_buf = data_render::create_style_uniform_buffer(
            &self.device,
            &PrimitiveStyle::from_color(nan_color),
        );
        let style_bg =
            data_render::create_style_bind_group(&self.device, &self.style_bgl, &nan_buf);
        let lookup_tables = data_render::build_field_lookup_tables(
            &signature.stops,
            &signature.levels[..params.level_count as usize],
        )?;
        let (field_bg, charge, params_buffer) = data_render::create_field_data_bind_group(
            &self.device,
            &self.gpu_ledger,
            &self.field_bgl,
            self.pool.buffer(),
            data_render::FieldTables {
                grid: &signature.grid,
                levels: &signature.levels,
                stops: &lookup_tables.stops,
                // A heatmap fill's stroke colour table is padding; a mesh's
                // holds its contour colours.
                level_colors: if signature.level_colors.is_empty() {
                    &[[0.0; 4]]
                } else {
                    &signature.level_colors
                },
                lookup_metadata: &lookup_tables.metadata,
                params,
            },
        )?;
        // A hexagonal grid's lattice is checked before anything draws it
        // (#692): the verdict is copied into the params the draw reads.
        let lattice = if signature.lattice_epochs.is_some() {
            if self.hex_lattice_pipeline.is_none() {
                *self.hex_lattice_pipeline =
                    Some(data_render::hex_lattice::HexLatticePipeline::new(
                        self.device,
                        self.pipeline_cache.as_ref(),
                    )?);
            }
            let pipeline = self
                .hex_lattice_pipeline
                .as_ref()
                .ok_or(FiggyError::internal(
                    "the hex lattice pipeline was just created",
                ))?;
            Some(pipeline.check(
                self.device,
                self.queue,
                self.health,
                self.gpu_ledger,
                self.pool.buffer(),
                &params_buffer,
                (params.x_len, params.y_len),
            )?)
        } else {
            None
        };
        Ok(FieldScratch {
            signature,
            style_bg,
            field_bg,
            charge,
            sources,
            drawable,
            lattice,
        })
    }
}

impl Renderer {
    /// Per-item body of the prepare phase (also reused by export). For each
    /// panel: computes ONE transform snapshot from `item.chart_config`,
    /// writes it to the panel's transform uniform, dispatches the arc-length
    /// scan of every line series that needs one with that same snapshot —
    /// dashed lines (dash phase) and every line of a style with
    /// `needs_arc_prefix` (sketch: the wobble is parameterized by arc
    /// length, so solid sketch lines need the prefix too). The immutable draw
    /// phase later reads the owned result, never the live `arc_cache`.
    /// Resolve every field series' group-2 state, reusing what has not changed.
    ///
    /// The prepare-phase `&mut self` half of the field path, next to
    /// `prepare_arc_items` and for the same reason: `build_series_layers` is
    /// `&self`, so anything that has to be built has to be built here. Returns
    /// the per-field source receipts in `items` order for the token to hold.
    pub(in crate::renderer) fn ensure_field_scratches(
        &mut self,
        items: &[PanelDraw<'_>],
    ) -> Result<Vec<Arc<GridSources>>> {
        self.preparation_parts().1.ensure_field_scratches(items)
    }

    /// Resolve every triangle mesh series' group 2 (#210), as
    /// [`Self::ensure_field_scratches`] does every field's.
    pub(in crate::renderer) fn ensure_mesh_scratches(
        &mut self,
        items: &[PanelDraw<'_>],
        scale: f32,
    ) -> Result<Vec<Arc<GridSources>>> {
        self.preparation_parts()
            .1
            .ensure_mesh_scratches(items, scale)
    }

    /// Build or reuse one field series' group-2 bind group.
    ///
    /// The signature is compared before anything is created, so a steady frame
    /// uploads nothing at all. When it does differ, the new buffers replace the
    /// old ones outright — a live `PreparedFrame` holds its own refcounted clone
    /// of the bind group, so nothing it can still draw with is disturbed. That is
    /// why this needs none of `arc_cache`'s immutable keyed results: the field
    /// buffers themselves are already immutable snapshots.
    pub(in crate::renderer) fn ensure_field_scratch(
        &mut self,
        chart_config: &Config,
        cfg: &SeriesConfig,
        scale: f32,
    ) -> Result<Arc<GridSources>> {
        self.preparation_parts()
            .1
            .ensure_field_scratch(chart_config, cfg, scale)
    }

    /// Build or reuse one triangle mesh series' group 2 at `scale` (#210),
    /// as [`Self::ensure_field_scratch`] does a field's: the pick reads the
    /// group the draw does.
    pub(in crate::renderer) fn ensure_mesh_scratch(
        &mut self,
        chart_config: &Config,
        cfg: &SeriesConfig,
        scale: f32,
    ) -> Result<Arc<GridSources>> {
        self.preparation_parts()
            .1
            .ensure_mesh_scratch(chart_config, cfg, scale)
    }
}

/// A heat map's cell style (#827) as `FieldParams` words.
struct CellStyleParams {
    cell: [u32; 4],
    cell_px: [f32; 4],
    border_color: [f32; 4],
    outline_color: [f32; 4],
}

/// The cell style of `fill` at render `scale`, its lists appended to the
/// grid table `grid` (gap indices along x and along y in `base`, then the
/// outlined cells as `(x, y)`), or `None` without one. A cell style draws on
/// a flat-shaded rectangular heat map of a flat, rectangular chart: the
/// model refuses the rest of the series' shapes, this the chart's (a polar
/// or 3D chart).
fn cell_style_params(
    chart_config: &Config,
    cfg: &SeriesConfig,
    fill: &crate::data_config::FieldFillConfig,
    grid: &mut Vec<data_render::GridColumnGpu>,
    scale: f32,
) -> Result<Option<CellStyleParams>> {
    if !fill.has_cell_style() {
        return Ok(None);
    }
    if chart_config.polar().is_some() || chart_config.view_3d().is_some() {
        return Err(FiggyError::InvalidSeriesConfig {
            series_id: cfg.series_id.clone(),
            kind: crate::RuleKind::HeatmapCellStyleLattice,
        });
    }
    let premul = |c: &Color| {
        let a = c.a.clamp(0.0, 1.0);
        [c.r * a, c.g * a, c.b * a, a]
    };
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    let gaps = fill.cell_gaps.as_ref();
    let (gx, gy) = gaps.map_or((&[][..], &[][..]), |g| {
        (g.after_x.as_slice(), g.after_y.as_slice())
    });
    // Each gap entry's `len` word is its width in render pixels, as f32
    // bits (#922): its own from `widths_x` / `widths_y`, else `width`.
    let gap_width = |widths: Option<&Vec<f32>>, i: usize| {
        let all = gaps.map_or(0.0, |g| g.width);
        widths.and_then(|w| w.get(i).copied()).unwrap_or(all) * scale
    };
    let widths_x = gaps.and_then(|g| g.widths_x.as_ref());
    let widths_y = gaps.and_then(|g| g.widths_y.as_ref());
    let outlined = fill.outlined_cells.as_ref();
    let cells = outlined.map_or(&[][..], |o| o.cells.as_slice());
    let first = count(grid.len());
    grid.try_reserve(gx.len() + gy.len() + cells.len())
        .map_err(|error| FiggyError::StateAllocationFailed {
            resource: "heat map cell style table",
            reason: error.to_string(),
        })?;
    grid.extend(
        gx.iter()
            .enumerate()
            .map(|(i, &base)| data_render::GridColumnGpu {
                base,
                len: gap_width(widths_x, i).to_bits(),
            }),
    );
    grid.extend(
        gy.iter()
            .enumerate()
            .map(|(i, &base)| data_render::GridColumnGpu {
                base,
                len: gap_width(widths_y, i).to_bits(),
            }),
    );
    // The widest gap gates the shader's search: none is wider.
    let widest = (0..gx.len())
        .map(|i| gap_width(widths_x, i))
        .chain((0..gy.len()).map(|i| gap_width(widths_y, i)))
        .fold(0.0f32, f32::max);
    grid.extend(
        cells
            .iter()
            .map(|&[x, y]| data_render::GridColumnGpu { base: x, len: y }),
    );
    let border = fill.cell_border.as_ref();
    Ok(Some(CellStyleParams {
        cell: [first, count(gx.len()), count(gy.len()), count(cells.len())],
        cell_px: [
            border.map_or(0.0, |b| b.width * scale),
            widest,
            outlined.map_or(0.0, |o| o.width * scale),
            0.0,
        ],
        border_color: border.map_or([0.0; 4], |b| premul(&b.color)),
        outline_color: outlined.map_or([0.0; 4], |o| premul(&o.color)),
    }))
}

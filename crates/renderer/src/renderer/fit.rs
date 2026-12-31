//! Auto-fit on the renderer: fit commit tokens and their column stamps,
//! series and error-bar extent jobs from the column pool, matrix and vector
//! grid extents, and the fit commit entry points.

use super::*;

/// Invocation identity for an atomic two-axis auto-fit commit.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FitCommitToken {
    pub(super) renderer_identity: u64,
    pub(super) chart_id: ChartId,
    pub(super) axes: FitAxisStamp,
    pub(super) series: Vec<FitSeriesStamp>,
}

/// The axes a fit reads or writes: the parent's four, each overlay's axes
/// and links and each subplot's cell. A range edit on any of them between `begin` and
/// `commit` retires the token, so a concurrent user edit is never overwritten
/// by a fit computed before it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct FitAxisStamp {
    pub(super) top_x: (u8, u64, u64),
    pub(super) bottom_x: (u8, u64, u64),
    pub(super) left_y: (u8, u64, u64),
    pub(super) right_y: (u8, u64, u64),
    pub(super) overlays: Vec<FitOverlayStamp>,
    pub(super) subplots: Vec<FitSubplotStamp>,
}

/// One overlay as the fit sees it: its own axes and its links, which decide
/// which axis a series fits through `Config::series_fit_roles`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct FitOverlayStamp {
    pub(super) y_axis: (u8, u64, u64),
    pub(super) x_axis: (u8, u64, u64),
    pub(super) link_x: bool,
    pub(super) link_y: bool,
}

/// One subplot cell as the fit sees it: its axes, its links (which decide
/// whose range a series fits through `Config::series_fit_roles`) and its own
/// overlays.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct FitSubplotStamp {
    pub(super) top_x: (u8, u64, u64),
    pub(super) bottom_x: (u8, u64, u64),
    pub(super) left_y: (u8, u64, u64),
    pub(super) right_y: (u8, u64, u64),
    pub(super) link_x: Option<model::layer::CellRef>,
    pub(super) link_y: Option<model::layer::CellRef>,
    pub(super) overlays: Vec<FitOverlayStamp>,
}

/// The parameters of a series' extent that are not column content: what the
/// host folds into the extent besides the columns' values.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum FitExtentParams {
    /// The extent is the columns' values alone.
    Columns,
    /// A `Data`-scaled point vector: each arrow runs from
    /// `anchor + tail * (u, v)` to `anchor + tip * (u, v)`, the factors of
    /// its scale and pivot (`vector_arrow_factors`, #712).
    VectorTips { tail_bits: u64, tip_bits: u64 },
    /// A histogram: the counts' extent includes the baseline, and the
    /// orientation decides which column is edges and which is counts.
    Histogram { baseline_bits: u64, orientation: u8 },
    /// A stem series (#206): the value axis' extent includes the baseline
    /// (y for a vertical stem, x for a horizontal one), before a line
    /// offset member's shift.
    Stem {
        baseline_bits: u64,
        horizontal: bool,
    },
    /// A Feynman diagram (#234): its extent is read from the SSOT, its
    /// vertices' positions, committed or laid out; the stamp holds that box
    /// (`[x0, y0, x1, y1]`'s bits, `None` without vertices), so moving a
    /// vertex retires the token as a column edit does.
    Diagram { extent_bits: Option<[u64; 4]> },
    /// A tile matrix (#648): it fits a numeric axis to its cells and leaves
    /// a categorical one alone (`chart::tile_matrix_extents`). The stamp
    /// holds what decides that beyond its columns: the dense column count
    /// (`None` for sparse entries) and whether its x and y scaling axes are
    /// categorical, so setting or clearing an axis' categories, or turning
    /// a series into a tile matrix with the same columns, retires the token.
    TileMatrix {
        dense_columns: Option<u32>,
        categorical: [bool; 2],
    },
    /// A diagonal field (#663): the extent of the cells as measured is
    /// turned into the diamonds' (`chart::diagonal_fit_extents`).
    Diagonal,
}

impl FitExtentParams {
    /// The baseline a stem series adds to its value axis' extent, as
    /// `(x part, y part)`; empty for every other kind.
    pub(super) fn stem_extents(&self) -> (crate::chart::FitExtent, crate::chart::FitExtent) {
        let Self::Stem {
            baseline_bits,
            horizontal,
        } = self
        else {
            return (
                crate::chart::FitExtent::EMPTY,
                crate::chart::FitExtent::EMPTY,
            );
        };
        let baseline = crate::chart::FitExtent::point(f64::from_bits(*baseline_bits));
        if *horizontal {
            (baseline, crate::chart::FitExtent::EMPTY)
        } else {
            (crate::chart::FitExtent::EMPTY, baseline)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct FitSeriesStamp {
    pub(super) series_id: String,
    /// The layer that owns the series, which with the subplot links decides
    /// which axes it fits (`Config::series_fit_roles`).
    pub(super) layer: model::layer::LayerRef,
    pub(super) params: FitExtentParams,
    /// `None` for a render type whose extent is metadata-only (histogram). The
    /// stamp is still
    /// recorded with its column stamps, so a content change in one of those
    /// columns still invalidates the token — dropping the series from the token
    /// entirely would have quietly stopped detecting that.
    pub(super) mode: Option<crate::gpu_extent::GpuSeriesFitMode>,
    /// Matrix orientation changes which resolved dimension belongs to x/y even
    /// when the same columns and lattice mode remain selected.
    pub(super) field_orientation: Option<u8>,
    pub(super) columns: Vec<FitColumnStamp>,
}

/// The role slots of a series' fit stamps (`FitColumnStamp::role`): which
/// declared column a stamp describes, so a token can tell a replaced x column
/// from a replaced error column. Fixed roles come first; a matrix's
/// constituent columns take `FIT_ROLE_MATRIX_BASE + index`. A series never
/// carries both vector components and a matrix under the same role space:
/// the points form has components, the grid form has matrices.
pub(super) const FIT_ROLE_X: u32 = 0;

pub(super) const FIT_ROLE_Y: u32 = 1;

pub(super) const FIT_ROLE_ERR_X_LOWER: u32 = 2;

pub(super) const FIT_ROLE_ERR_X_UPPER: u32 = 3;

pub(super) const FIT_ROLE_ERR_Y_LOWER: u32 = 4;

pub(super) const FIT_ROLE_ERR_Y_UPPER: u32 = 5;

pub(super) const FIT_ROLE_VECTOR_U: u32 = 6;

pub(super) const FIT_ROLE_VECTOR_V: u32 = 7;

pub(super) const FIT_ROLE_MATRIX_BASE: u32 = 8;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct FitColumnStamp {
    pub(super) role: u32,
    pub(super) id: ColumnId,
    pub(super) source: FitColumnSourceStamp,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum FitColumnSourceStamp {
    ResidentAllocation(u64),
    StreamedRegistration { revision: u64, fit_epoch: u64 },
}

pub(super) fn axis_fit_stamp(axis: &AxisOptions) -> (u8, u64, u64) {
    let scale = match axis.scale {
        AxisScale::Linear => 0,
        AxisScale::Logarithmic => 1,
        AxisScale::Probability(crate::config::ProbabilityScale::Normal) => 2,
        AxisScale::Probability(crate::config::ProbabilityScale::Weibull) => 3,
        AxisScale::Probability(crate::config::ProbabilityScale::Logistic) => 4,
        AxisScale::WebMercator => 5,
        // #551: a variant this renderer does not know; covered by
        // `AxisScale::ALL`. Its own stamp, so it never
        // matches a known scale's.
        _ => u8::MAX,
    };
    (scale, axis.min.to_bits(), axis.max.to_bits())
}

pub(super) fn push_fit_column_stamp(
    pool: &ColumnPool,
    streaming_sources: &HashMap<ColumnId, RegisteredStreamColumn>,
    columns: &mut Vec<FitColumnStamp>,
    role: u32,
    id: &str,
) -> Result<()> {
    let source = streaming_sources
        .get(id)
        .map(|streamed| FitColumnSourceStamp::StreamedRegistration {
            revision: streamed.column.revision,
            fit_epoch: streamed.fit_epoch,
        })
        .or_else(|| {
            pool.allocation_epoch(id)
                .map(FitColumnSourceStamp::ResidentAllocation)
        })
        // A record, ragged or triangle column (a box plot's `y_column`,
        // #570): stamped by its upload's allocation epoch, a generation
        // (ARCHITECTURE "Identity and staleness checks"), so a re-upload
        // invalidates the fit as a column's does.
        .or_else(|| {
            pool.composite_allocation_epoch(id)
                .map(FitColumnSourceStamp::ResidentAllocation)
        })
        .ok_or_else(|| FiggyError::UnknownColumn { id: id.to_string() })?;
    columns.push(FitColumnStamp {
        role,
        id: id.to_string(),
        source,
    });
    Ok(())
}

pub(super) fn push_fit_error_stamps(
    pool: &ColumnPool,
    streaming_sources: &HashMap<ColumnId, RegisteredStreamColumn>,
    columns: &mut Vec<FitColumnStamp>,
    error: &ErrorRef,
    lower_role: u32,
    upper_role: u32,
) -> Result<()> {
    match error {
        ErrorRef::Symmetric { column } => {
            push_fit_column_stamp(pool, streaming_sources, columns, lower_role, column)?;
            push_fit_column_stamp(pool, streaming_sources, columns, upper_role, column)
        }
        ErrorRef::Asymmetric { lower, upper } => {
            push_fit_column_stamp(pool, streaming_sources, columns, lower_role, lower)?;
            push_fit_column_stamp(pool, streaming_sources, columns, upper_role, upper)
        }
        // #551: a variant this renderer does not know; covered by
        // `ErrorRef::ALL`.
        _ => Err(FiggyError::internal(
            "an error bar reference this renderer does not know",
        )),
    }
}

#[cfg_attr(not(feature = "feynman"), allow(unused_variables))]
pub(super) fn build_fit_token_from_state(
    pool: &ColumnPool,
    streaming_sources: &HashMap<ColumnId, RegisteredStreamColumn>,
    renderer_identity: u64,
    chart_id: ChartId,
    state: &ChartRenderState,
) -> Result<FitCommitToken> {
    let mut series = Vec::new();
    series
        .try_reserve(state.series.len())
        .map_err(|error| FiggyError::StateAllocationFailed {
            resource: "fit series stamps",
            reason: error.to_string(),
        })?;
    for item in &state.series {
        let mut columns = Vec::new();
        columns
            .try_reserve(6)
            .map_err(|error| FiggyError::StateAllocationFailed {
                resource: "fit role-column stamps",
                reason: error.to_string(),
            })?;
        // A DataLess series reads no column (#203, #234): it fits from its
        // SSOT at commit, so it stamps none.
        // Range links read no column either (#357).
        if let Some(boxes) = item.render_type.box_plot() {
            // A box plot reads its positions, its record (absent for a
            // violin without boxes), its ragged outliers and violin curves
            // and its plain columns (#570): each stamps the token, so a
            // re-upload of any invalidates the fit.
            push_fit_column_stamp(
                pool,
                streaming_sources,
                &mut columns,
                FIT_ROLE_X,
                &item.x_column,
            )?;
            let read = std::iter::once(item.y_column.as_str())
                .filter(|id| !id.is_empty())
                .chain(boxes.ragged_columns())
                .chain(boxes.plain_columns());
            for id in read {
                push_fit_column_stamp(pool, streaming_sources, &mut columns, FIT_ROLE_Y, id)?;
            }
        } else if let Some(ribbon) = item.render_type.ribbon() {
            // A ribbon reads only its ends' columns and its weight (#649):
            // each stamps the token, as a box plot's members do.
            columns
                .try_reserve(ribbon.columns().count())
                .map_err(|error| FiggyError::StateAllocationFailed {
                    resource: "fit role-column stamps",
                    reason: error.to_string(),
                })?;
            for id in ribbon.columns() {
                push_fit_column_stamp(pool, streaming_sources, &mut columns, FIT_ROLE_Y, id)?;
            }
        } else if let Some(tree) = item.render_type.tree() {
            // A tree reads its tree column and, unless it is a cladogram,
            // its distance column (#646): each stamps the token.
            push_fit_column_stamp(
                pool,
                streaming_sources,
                &mut columns,
                FIT_ROLE_Y,
                tree.tree_column(item),
            )?;
            if let Some(distance) = tree.distance_column(item) {
                push_fit_column_stamp(pool, streaming_sources, &mut columns, FIT_ROLE_X, distance)?;
            }
        } else if let Some(tiles) = item.render_type.tile_matrix() {
            // A tile matrix reads its entries' column and row indices, or in
            // dense form only the length of its first value column, which
            // stamps under the y role (#648).
            match tiles.dense_columns {
                None => {
                    push_fit_column_stamp(
                        pool,
                        streaming_sources,
                        &mut columns,
                        FIT_ROLE_X,
                        &item.x_column,
                    )?;
                    push_fit_column_stamp(
                        pool,
                        streaming_sources,
                        &mut columns,
                        FIT_ROLE_Y,
                        &item.y_column,
                    )?;
                }
                Some(_) => {
                    if let Some(id) = tiles.extra_columns().next() {
                        push_fit_column_stamp(
                            pool,
                            streaming_sources,
                            &mut columns,
                            FIT_ROLE_Y,
                            id,
                        )?;
                    }
                }
            }
        } else if !item.is_dataless()
            && item.render_type.range_links().is_none()
            && item.render_type.edges().is_none()
        {
            push_fit_column_stamp(
                pool,
                streaming_sources,
                &mut columns,
                FIT_ROLE_X,
                &item.x_column,
            )?;
            push_fit_column_stamp(
                pool,
                streaming_sources,
                &mut columns,
                FIT_ROLE_Y,
                &item.y_column,
            )?;
        }
        if let Some(error) = extract_err_x(&item.render_type) {
            push_fit_error_stamps(
                pool,
                streaming_sources,
                &mut columns,
                error,
                FIT_ROLE_ERR_X_LOWER,
                FIT_ROLE_ERR_X_UPPER,
            )?;
        }
        if let Some(error) = extract_err_y(&item.render_type) {
            push_fit_error_stamps(
                pool,
                streaming_sources,
                &mut columns,
                error,
                FIT_ROLE_ERR_Y_LOWER,
                FIT_ROLE_ERR_Y_UPPER,
            )?;
        }
        if let Some(matrix) = fit_matrix(&item.render_type) {
            columns.try_reserve(matrix.columns.len()).map_err(|error| {
                FiggyError::StateAllocationFailed {
                    resource: "fit matrix-column stamps",
                    reason: error.to_string(),
                }
            })?;
            for (index, id) in matrix.columns.iter().enumerate() {
                push_fit_column_stamp(
                    pool,
                    streaming_sources,
                    &mut columns,
                    FIT_ROLE_MATRIX_BASE.saturating_add(u32::try_from(index).unwrap_or(u32::MAX)),
                    id,
                )?;
            }
        }
        // A `Data`-scaled point vector's tips depend on its components, so
        // they stamp the token too.
        if let Some((crate::data_config::VectorComponents::Points { u, v, .. }, style)) =
            extract_vector(&item.render_type)
            && matches!(style.scale, crate::data_config::VectorScale::Data { .. })
        {
            push_fit_column_stamp(pool, streaming_sources, &mut columns, FIT_ROLE_VECTOR_U, u)?;
            push_fit_column_stamp(pool, streaming_sources, &mut columns, FIT_ROLE_VECTOR_V, v)?;
        }
        let params = match &item.render_type {
            DataRenderType::Vector(VectorSeries {
                components: crate::data_config::VectorComponents::Points { .. },
                style,
                ..
            }) => match style.scale {
                crate::data_config::VectorScale::Data { factor } => {
                    let (tail, tip) = vector_arrow_factors(factor, style.pivot);
                    FitExtentParams::VectorTips {
                        tail_bits: tail.to_bits(),
                        tip_bits: tip.to_bits(),
                    }
                }
                crate::data_config::VectorScale::Pixels { .. } => FitExtentParams::Columns,
                // #551: a variant this renderer does not know; covered by
                // `VectorScale::ALL`. The extent is the columns'.
                _ => FitExtentParams::Columns,
            },
            DataRenderType::Histogram(HistogramSeries { bar, .. }) => FitExtentParams::Histogram {
                baseline_bits: bar.baseline.to_bits(),
                orientation: match bar.orientation {
                    crate::data_config::BarOrientation::Vertical => 0,
                    crate::data_config::BarOrientation::Horizontal => 1,
                },
            },
            DataRenderType::Xy(crate::data_config::XySeries {
                stem: Some(stem), ..
            }) => FitExtentParams::Stem {
                baseline_bits: stem.baseline.to_bits(),
                horizontal: stem.direction == crate::data_config::CategoryBarDirection::Horizontal,
            },
            DataRenderType::Feynman(diagram) => FitExtentParams::Diagram {
                extent_bits: crate::kind_call!("feynman", Option<[[f64; 2]; 2]>, diagram.extent())
                    .map_err(|error| crate::renderer::feynman_error(&item.series_id, error))?
                    .map(|[lo, hi]| [lo[0], lo[1], hi[0], hi[1]].map(f64::to_bits)),
            },
            DataRenderType::TileMatrix(tiles) => {
                let overlay = match state.config.layer_of_series(&item.series_id) {
                    crate::LayerRef::Overlay(index) | crate::LayerRef::SubplotOverlay(_, index) => {
                        Some(index)
                    }
                    _ => None,
                };
                let (x_axis, y_axis) = state
                    .config
                    .series_chart(&item.series_id)
                    .scaling_axes(overlay);
                FitExtentParams::TileMatrix {
                    dense_columns: tiles.dense_columns,
                    categorical: [x_axis.categories.is_some(), y_axis.categories.is_some()],
                }
            }
            render_type if crate::data_render::field_is_diagonal(render_type) => {
                FitExtentParams::Diagonal
            }
            _ => FitExtentParams::Columns,
        };
        series.push(FitSeriesStamp {
            series_id: item.series_id.clone(),
            layer: state.config.layer_of_series(&item.series_id),
            params,
            mode: crate::gpu_extent::GpuSeriesFitMode::from_render_type(&item.render_type),
            field_orientation: fit_matrix(&item.render_type).map(|matrix| {
                match matrix.orientation {
                    crate::data_config::MatrixOrientation::ColumnsAreX => 0,
                    crate::data_config::MatrixOrientation::ColumnsAreY => 1,
                }
            }),
            columns,
        });
    }

    let overlay_stamps = |overlays: &[model::layer::OverlayLayer]| -> Result<Vec<_>> {
        let mut stamps = Vec::new();
        stamps.try_reserve_exact(overlays.len()).map_err(|error| {
            FiggyError::StateAllocationFailed {
                resource: "fit overlay axis stamps",
                reason: error.to_string(),
            }
        })?;
        stamps.extend(overlays.iter().map(|overlay| FitOverlayStamp {
            y_axis: axis_fit_stamp(&overlay.y_axis),
            x_axis: axis_fit_stamp(&overlay.x_axis),
            link_x: overlay.link_x,
            link_y: overlay.link_y,
        }));
        Ok(stamps)
    };
    let mut subplots = Vec::new();
    subplots
        .try_reserve_exact(state.config.subplots.len())
        .map_err(|error| FiggyError::StateAllocationFailed {
            resource: "fit subplot stamps",
            reason: error.to_string(),
        })?;
    for subplot in &state.config.subplots {
        subplots.push(FitSubplotStamp {
            top_x: axis_fit_stamp(&subplot.config.top_x),
            bottom_x: axis_fit_stamp(&subplot.config.bottom_x),
            left_y: axis_fit_stamp(&subplot.config.left_y),
            right_y: axis_fit_stamp(&subplot.config.right_y),
            link_x: subplot.link_x,
            link_y: subplot.link_y,
            overlays: overlay_stamps(&subplot.config.overlays)?,
        });
    }

    Ok(FitCommitToken {
        renderer_identity,
        chart_id,
        axes: FitAxisStamp {
            top_x: axis_fit_stamp(&state.config.top_x),
            bottom_x: axis_fit_stamp(&state.config.bottom_x),
            left_y: axis_fit_stamp(&state.config.left_y),
            right_y: axis_fit_stamp(&state.config.right_y),
            overlays: overlay_stamps(&state.config.overlays)?,
            subplots,
        },
        series,
    })
}

pub(super) fn current_extent_handle(
    pool: &ColumnPool,
    role: &'static str,
    id: &str,
) -> std::result::Result<ColumnHandle, crate::gpu_extent::GpuExtentError> {
    let handle =
        pool.handle_for(id)
            .ok_or_else(|| crate::gpu_extent::GpuExtentError::UnknownColumn {
                role,
                id: id.to_string(),
            })?;
    if !pool.is_valid_handle(&handle) {
        return Err(crate::gpu_extent::GpuExtentError::StaleHandle {
            role,
            id: id.to_string(),
            generation: handle.generation,
            current: pool.generation(),
        });
    }
    Ok(handle)
}

pub(super) fn prepared_errorbar_extent_engine(
    engine: Option<&crate::gpu_extent::GpuErrorbarExtentEngine>,
) -> std::result::Result<
    &crate::gpu_extent::GpuErrorbarExtentEngine,
    crate::gpu_extent::GpuExtentError,
> {
    engine.ok_or(crate::gpu_extent::GpuExtentError::EngineNotReady)
}

pub(super) fn begin_errorbar_extent_from_pool(
    engine: &crate::gpu_extent::GpuErrorbarExtentEngine,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pool: &ColumnPool,
    value_id: &str,
    lower_id: &str,
    upper_id: &str,
) -> std::result::Result<
    crate::gpu_extent::GpuErrorbarExtentTicket,
    crate::gpu_extent::GpuExtentError,
> {
    engine.begin(
        device,
        queue,
        pool.buffer(),
        current_extent_handle(pool, "value", value_id)?,
        current_extent_handle(pool, "lower error", lower_id)?,
        current_extent_handle(pool, "upper error", upper_id)?,
    )
}

pub(super) fn begin_series_extent_from_pool(
    engine: &crate::gpu_extent::GpuErrorbarExtentEngine,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pool: &ColumnPool,
    mode: crate::gpu_extent::GpuSeriesExtentMode,
    ids: crate::gpu_extent::GpuSeriesExtentColumnIds<'_>,
) -> std::result::Result<crate::gpu_extent::GpuSeriesExtentTicket, crate::gpu_extent::GpuExtentError>
{
    let optional_handle = |role, id: Option<&str>| {
        id.map(|id| current_extent_handle(pool, role, id))
            .transpose()
    };
    engine.begin_series(
        device,
        queue,
        pool.buffer(),
        mode,
        crate::gpu_extent::GpuSeriesExtentColumns {
            x: current_extent_handle(pool, "x", ids.x)?,
            y: current_extent_handle(pool, "y", ids.y)?,
            x_lower: optional_handle("x lower error", ids.x_lower)?,
            x_upper: optional_handle("x upper error", ids.x_upper)?,
            y_lower: optional_handle("y lower error", ids.y_lower)?,
            y_upper: optional_handle("y upper error", ids.y_upper)?,
        },
    )
}

pub(super) fn begin_series_fit_extent_from_pool(
    engine: &crate::gpu_extent::GpuErrorbarExtentEngine,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pool: &ColumnPool,
    series: &SeriesConfig,
) -> std::result::Result<
    Option<crate::gpu_extent::GpuSeriesExtentTicket>,
    crate::gpu_extent::GpuExtentError,
> {
    use crate::gpu_extent::{GpuFieldExtentColumns, GpuSeriesFitMode};

    let Some(mode) = GpuSeriesFitMode::from_render_type(&series.render_type) else {
        // Histogram bounds are still available synchronously from its edge and
        // value-column upload metadata.
        return Ok(None);
    };
    match mode {
        GpuSeriesFitMode::Paired(crate::gpu_extent::GpuSeriesExtentMode::VectorTips) => {
            const TIPS: crate::gpu_extent::GpuExtentError =
                crate::gpu_extent::GpuExtentError::Internal {
                    invariant: "the tips mode comes from a Data-scaled point vector",
                };
            let Some((crate::data_config::VectorComponents::Points { u, v, .. }, style)) =
                extract_vector(&series.render_type)
            else {
                return Err(TIPS);
            };
            let crate::data_config::VectorScale::Data { factor } = style.scale else {
                return Err(TIPS);
            };
            engine
                .begin_vector_tips(
                    device,
                    queue,
                    pool.buffer(),
                    [
                        current_extent_handle(pool, "x", &series.x_column)?,
                        current_extent_handle(pool, "y", &series.y_column)?,
                        current_extent_handle(pool, "vector u", u)?,
                        current_extent_handle(pool, "vector v", v)?,
                    ],
                    {
                        let (tail, tip) = vector_arrow_factors(factor, style.pivot);
                        (tail as f32, tip as f32)
                    },
                )
                .map(Some)
        }
        GpuSeriesFitMode::Paired(mode) => {
            fn ids(errors: Option<&ErrorRef>) -> (Option<&str>, Option<&str>) {
                match errors {
                    None => (None, None),
                    Some(ErrorRef::Symmetric { column }) => {
                        (Some(column.as_str()), Some(column.as_str()))
                    }
                    Some(ErrorRef::Asymmetric { lower, upper }) => {
                        (Some(lower.as_str()), Some(upper.as_str()))
                    }
                    // #551: a variant this renderer does not know; covered by
                    // `ErrorRef::ALL`. No error extent.
                    Some(_) => (None, None),
                }
            }
            let (x_lower, x_upper) = ids(extract_err_x(&series.render_type));
            let (y_lower, y_upper) = ids(extract_err_y(&series.render_type));
            begin_series_extent_from_pool(
                engine,
                device,
                queue,
                pool,
                mode,
                crate::gpu_extent::GpuSeriesExtentColumnIds {
                    x: &series.x_column,
                    y: &series.y_column,
                    x_lower,
                    x_upper,
                    y_lower,
                    y_upper,
                },
            )
            .map(Some)
        }
        GpuSeriesFitMode::Field(mode) => {
            let matrix = fit_matrix(&series.render_type).ok_or(
                crate::gpu_extent::GpuExtentError::Internal {
                    invariant: "field fit mode comes from a matrix render type",
                },
            )?;
            let x = current_extent_handle(pool, "field x", &series.x_column)?;
            let y = current_extent_handle(pool, "field y", &series.y_column)?;
            let extent = matrix_extent(matrix, x.len_values, y.len_values, |id| {
                pool.handle_for(id).map_or(0, |handle| handle.len_values)
            });
            let (x_cells, y_cells) = match matrix.orientation {
                crate::data_config::MatrixOrientation::ColumnsAreX => (extent.cols, extent.rows),
                crate::data_config::MatrixOrientation::ColumnsAreY => (extent.rows, extent.cols),
            };
            let checked_cells = |role: &'static str, cells: usize| {
                u32::try_from(cells).map_err(|_| {
                    crate::gpu_extent::GpuExtentError::ValueCountTooLarge { role, len: cells }
                })
            };
            // A hexagonal grid's hexagons reach past the centres-cells
            // bounds (#134); the ticket reads its steps with the extent.
            let hexagonal = matches!(
                matrix.grid_layout,
                crate::data_config::GridLayout::Hexagonal
            );
            engine
                .begin_field(
                    device,
                    queue,
                    pool.buffer(),
                    mode,
                    GpuFieldExtentColumns {
                        x,
                        y,
                        x_cells: checked_cells("field x cells", x_cells)?,
                        y_cells: checked_cells("field y cells", y_cells)?,
                    },
                    hexagonal,
                )
                .map(Some)
        }
    }
}

/// The grid whose coordinate lattice a series' auto-fit and fit stamps read:
/// a field's matrix, or a grid vector's `u` grid (`v` and a colour grid share
/// its orientation and layout by validation).
pub(super) fn fit_matrix(rt: &DataRenderType) -> Option<&crate::data_config::MatrixRef> {
    extract_matrix(rt).or_else(|| {
        extract_vector(rt).and_then(|(components, _)| components.grid().map(|(u, _)| u))
    })
}

/// The extent a grid vector series draws: the smallest common extent of its
/// `u`, `v` and colour grids, each resolved like a field's matrix.
pub(super) fn vector_grid_extent(
    u: &crate::data_config::MatrixRef,
    v: &crate::data_config::MatrixRef,
    style: &crate::data_config::VectorStyle,
    x_len: usize,
    y_len: usize,
    mut column_len: impl FnMut(&str) -> usize,
) -> MatrixExtent {
    let mut extent = matrix_extent(u, x_len, y_len, &mut column_len);
    let mut narrow = |other: &crate::data_config::MatrixRef| {
        let e = matrix_extent(other, x_len, y_len, &mut column_len);
        extent.truncated |= e.truncated || e.cols != extent.cols || e.rows != extent.rows;
        extent.cols = extent.cols.min(e.cols);
        extent.rows = extent.rows.min(e.rows);
    };
    narrow(v);
    if let Some(crate::data_config::VectorColorMap::Grid(matrix)) = style.color_map.as_ref() {
        narrow(matrix);
    }
    extent
}

/// What a matrix declaration resolves to against the pool's current column
/// lengths.
///
/// The declaration is SSoT; the lengths are facts that arrive with the data. A
/// mismatch is never an error — the smallest common extent is drawn and the
/// surplus is reported — so both halves come out of one place and
/// `series_draw_info_from_pool` and the draw path cannot disagree about the
/// extent they respectively report and paint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct MatrixExtent {
    pub(super) cols: usize,
    pub(super) rows: usize,
    pub(super) truncated: bool,
}

/// Resolve a grid declaration against the pool.
///
/// `column_len` reports a constituent column's length, or 0 for one the pool
/// does not hold. A missing column contributes 0 and collapses the grid rather
/// than raising — registration is `validate_renderer_series`' job, and by the
/// time a series is drawn it has already passed.
pub(super) fn matrix_extent(
    matrix: &crate::data_config::MatrixRef,
    x_len: usize,
    y_len: usize,
    mut column_len: impl FnMut(&str) -> usize,
) -> MatrixExtent {
    let (coord_along, coord_across) = matrix.coordinate_cells(x_len, y_len);
    // Columns past what the coordinates can bound are surplus, and their
    // lengths must not shrink the rows the drawn ones support.
    let usable = matrix.columns.len().min(coord_along);
    let mut shortest = usize::MAX;
    let mut longest = 0usize;
    for id in &matrix.columns[..usable] {
        let len = column_len(id);
        shortest = shortest.min(len);
        longest = longest.max(len);
    }
    if usable == 0 {
        shortest = 0;
    }
    let (cols, rows) = matrix.effective_extent(x_len, y_len, shortest);
    // Truncated means some role offered more than was drawn — declared columns,
    // coordinate cells, or values inside a column.
    let truncated =
        matrix.columns.len() > cols || coord_along > cols || coord_across > rows || longest > rows;
    MatrixExtent {
        cols,
        rows,
        truncated,
    }
}

impl Renderer {
    pub(crate) fn begin_fit_commit(&self, id: ChartId) -> Result<FitCommitToken> {
        let state = self
            .chart_states
            .get(&id)
            .ok_or(FiggyError::UnknownChart { id })?;
        build_fit_token_from_state(
            &self.pool,
            &self.streaming_sources,
            self.renderer_identity,
            id,
            state,
        )
    }

    /// Request progressive axis fitting for the next automatic streaming
    /// execution. The request is renderer-owned and does not affect explicit
    /// streaming or resident drawing.
    pub fn request_stream_auto_fit(&mut self, id: ChartId, padding: f64) -> Result<()> {
        let result = self.request_stream_auto_fit_unreported(id, padding);
        self.reported(result)
    }

    fn request_stream_auto_fit_unreported(&mut self, id: ChartId, padding: f64) -> Result<()> {
        if !padding.is_finite() || padding < 0.0 {
            return Err(FiggyError::InvalidConfig {
                field: "stream auto-fit padding",
                kind: crate::RuleKind::FitPadding,
            });
        }
        if self.try_cached_stream_auto_fit(id, padding)? {
            return Ok(());
        }
        let state = self
            .chart_states
            .get(&id)
            .ok_or(FiggyError::UnknownChart { id })?;
        if state.stream_auto_fit_padding == Some(padding) {
            return Ok(());
        }
        let desired = state
            .revisions
            .desired
            .successor("chart desired revision")?;
        let state = self
            .chart_states
            .get_mut(&id)
            .ok_or(FiggyError::UnknownChart { id })?;
        state.stream_auto_fit_padding = Some(padding);
        state.revisions.desired = desired;
        Ok(())
    }

    /// Refuse a fit token that no longer describes its chart: another
    /// renderer's, a removed chart's, or one whose ranges, fit geometry or
    /// source columns changed since it was taken.
    fn require_current_fit(&self, token: &FitCommitToken) -> Result<()> {
        if token.renderer_identity != self.renderer_identity
            || !self.chart_states.contains_key(&token.chart_id)
        {
            return Err(FiggyError::StaleStateToken {
                reason: "fit token belongs to another renderer or a removed chart".to_string(),
            });
        }
        let state = self
            .chart_states
            .get(&token.chart_id)
            .ok_or(FiggyError::UnknownChart { id: token.chart_id })?;
        let current_fit = build_fit_token_from_state(
            &self.pool,
            &self.streaming_sources,
            self.renderer_identity,
            token.chart_id,
            state,
        )?;
        if current_fit != *token {
            return Err(FiggyError::StaleStateToken {
                reason: "axis range/scale, ordered fit geometry, or source column content changed"
                    .to_string(),
            });
        }
        Ok(())
    }

    /// Commits extents a host measured itself to the chart `token` was taken
    /// from ([`ChartRef::begin_fit_commit`]), padded by `commit.padding`,
    /// only while the chart's axes, fit geometry and source columns are the
    /// ones the token saw: otherwise refused with `StaleStateToken`.
    pub fn commit_auto_fit_all_if_current(
        &mut self,
        token: &FitCommitToken,
        commit: AutoFitCommit<'_>,
    ) -> Result<()> {
        let result = self.commit_auto_fit_all_if_current_unreported(
            token,
            commit.x_extent,
            commit.y_extent,
            commit.padding,
        );
        self.reported(result)
    }

    fn commit_auto_fit_all_if_current_unreported(
        &mut self,
        token: &FitCommitToken,
        x_extent: &crate::chart::FitExtent,
        y_extent: &crate::chart::FitExtent,
        padding: f64,
    ) -> Result<()> {
        self.require_current_fit(token)?;

        let state = self
            .chart_states
            .get(&token.chart_id)
            .ok_or(FiggyError::UnknownChart { id: token.chart_id })?;
        let desired = state
            .revisions
            .desired
            .successor("chart desired revision")?;
        let config = state.revisions.config.successor("chart config revision")?;
        let view = state.revisions.view.successor("chart view revision")?;
        let raster = state.revisions.raster.successor("chart raster revision")?;
        let visual = self.visual_revision.successor("renderer visual revision")?;

        let state = self
            .chart_states
            .get_mut(&token.chart_id)
            .ok_or(FiggyError::UnknownChart { id: token.chart_id })?;
        crate::chart::apply_auto_fit_all(&mut state.config, x_extent, y_extent, padding);
        // Subplots linked to the parent's axes follow the fitted range.
        state.config.sync_subplot_links(None);
        // New ranges are new tick labels: a layout the chart keeps fitted is
        // fitted to them as part of the fit (#357).
        state.config = super::registry::kept_layout(state.config.clone());
        state.revisions.desired = desired;
        state.revisions.config = config;
        state.revisions.view = view;
        state.revisions.raster = raster;
        self.visual_revision = visual;
        Ok(())
    }

    /// True after explicit fit-bound preparation has published the compute
    /// engine. Construction and ordinary frame preparation leave it uncreated.
    pub fn errorbar_extent_engine_ready(&self) -> bool {
        self.errorbar_extent_engine.is_some()
    }

    /// Prepare and publish the drawable-series fit-bound engine if needed,
    /// and the stacked category-bar fit's reduction (#466) when a
    /// registered chart draws a stacked group and it is missing: the bar
    /// module's `reduce_category_stacks` entry, compiled by the first fit
    /// that needs it and never by a draw.
    ///
    /// This is the only creation boundary. All hosts must complete it through
    /// exclusive mutable renderer access before shared extent submission. On
    /// wasm it first awaits `GPUDevice.createComputePipelineAsync`; a failed
    /// warmup leaves the engine unpublished.
    pub async fn ensure_errorbar_extent_engine(&mut self) -> crate::Result<()> {
        let result = self.ensure_errorbar_extent_engine_unreported().await;
        self.reported_as(result.map_err(FiggyError::from), std::convert::identity)
    }

    async fn ensure_errorbar_extent_engine_unreported(
        &mut self,
    ) -> std::result::Result<(), crate::gpu_extent::GpuExtentError> {
        if self.errorbar_extent_engine.is_none() {
            let warm_result =
                crate::gpu_extent::GpuErrorbarExtentEngine::warm_device_async(&self.device).await;
            self.finish_errorbar_extent_engine_preparation(warm_result)?;
        }
        if self.category_stack_fit_missing() {
            #[cfg(target_arch = "wasm32")]
            {
                let mut observer = |_| {};
                crate::init::prewarm_compute_entries_js(
                    &self.device,
                    "renderer.category_stack",
                    &data_render::BAR_SHADER_BY_SET
                        .of(self.pipelines.shaders.set)
                        .source(),
                    &[(
                        data_render::CATEGORY_STACK_FIT_LABEL,
                        data_render::CategoryStackFit::ENTRY,
                    )],
                    &mut observer,
                )
                .await
                .map_err(crate::gpu_extent::GpuExtentError::AsyncCompileFailed)?;
            }
            self.pipelines
                .ensure_category_stack_fit(&self.device, self.pipeline_cache.as_ref());
        }
        Ok(())
    }

    /// Whether a registered chart's fit needs the stacked category-bar
    /// reduction and it is not created yet (#466).
    pub(in crate::renderer) fn category_stack_fit_missing(&self) -> bool {
        self.pipelines.category_stack_fit.is_none() && self.any_chart_draws_stacked_bars()
    }

    /// [`Self::ensure_errorbar_extent_engine`], without waiting: a native
    /// device compiles the pipelines when they are created.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn ensure_errorbar_extent_engine_blocking(&mut self) -> crate::Result<()> {
        let result = if self.errorbar_extent_engine.is_some() {
            Ok(())
        } else {
            self.finish_errorbar_extent_engine_preparation(Ok(()))
        };
        if result.is_ok() && self.category_stack_fit_missing() {
            self.pipelines
                .ensure_category_stack_fit(&self.device, self.pipeline_cache.as_ref());
        }
        self.reported_as(result.map_err(FiggyError::from), std::convert::identity)
    }

    pub(super) fn finish_errorbar_extent_engine_preparation(
        &mut self,
        warm_result: std::result::Result<(), crate::gpu_extent::GpuExtentError>,
    ) -> std::result::Result<(), crate::gpu_extent::GpuExtentError> {
        warm_result?;
        self.errorbar_extent_engine = Some(
            crate::gpu_extent::GpuErrorbarExtentEngine::new_tracked(
                &self.device,
                self.pipeline_cache.as_ref(),
                Arc::clone(&self.gpu_ledger),
            )
            .with_health(self.health.clone()),
        );
        Ok(())
    }

    /// Submit one errorbar-inclusive fit-bound reduction from the current
    /// GPU column-pool mappings. The returned ticket owns its readback and
    /// does not borrow this renderer.
    pub fn begin_errorbar_extent(
        &self,
        value_id: &str,
        lower_id: &str,
        upper_id: &str,
    ) -> crate::Result<crate::gpu_extent::GpuErrorbarExtentTicket> {
        for id in [value_id, lower_id, upper_id] {
            if self.streaming_sources.contains_key(id) {
                return Err(crate::gpu_extent::GpuExtentError::ColumnNotResident {
                    id: id.to_owned(),
                }
                .into());
            }
        }
        Ok(begin_errorbar_extent_from_pool(
            prepared_errorbar_extent_engine(self.errorbar_extent_engine.as_ref())?,
            &self.device,
            &self.queue,
            &self.pool,
            value_id,
            lower_id,
            upper_id,
        )?)
    }

    /// Submit one x/y fit-bound reduction over the primitive rows that
    /// the current series mode can draw. The returned ticket owns its
    /// readback and does not borrow this renderer.
    pub fn begin_series_extent(
        &self,
        mode: crate::gpu_extent::GpuSeriesExtentMode,
        columns: crate::gpu_extent::GpuSeriesExtentColumnIds<'_>,
    ) -> crate::Result<crate::gpu_extent::GpuSeriesExtentTicket> {
        for id in [
            Some(columns.x),
            Some(columns.y),
            columns.x_lower,
            columns.x_upper,
            columns.y_lower,
            columns.y_upper,
        ]
        .into_iter()
        .flatten()
        {
            if self.streaming_sources.contains_key(id) {
                return Err(crate::gpu_extent::GpuExtentError::ColumnNotResident {
                    id: id.to_owned(),
                }
                .into());
            }
        }
        Ok(begin_series_extent_from_pool(
            prepared_errorbar_extent_engine(self.errorbar_extent_engine.as_ref())?,
            &self.device,
            &self.queue,
            &self.pool,
            mode,
            columns,
        )?)
    }

    /// Begin the normalized drawable fit domain for a series. Histograms remain
    /// metadata-only and return `None`; every paired or matrix-backed primitive
    /// returns an owned GPU ticket.
    pub fn begin_series_fit_extent(
        &self,
        series: &SeriesConfig,
    ) -> crate::Result<Option<crate::gpu_extent::GpuSeriesExtentTicket>> {
        if let Err(FiggyError::ColumnNotResident { id }) = self.require_resident_series(series) {
            return Err(crate::gpu_extent::GpuExtentError::ColumnNotResident { id }.into());
        }
        Ok(begin_series_fit_extent_from_pool(
            prepared_errorbar_extent_engine(self.errorbar_extent_engine.as_ref())?,
            &self.device,
            &self.queue,
            &self.pool,
            series,
        )?)
    }
}

/// What a whole-chart auto-fit does with the active layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AutoFitAllKind {
    /// A ternary layer: its axes span the triangle, not a data extent.
    Skip,
    /// A parallel chart: each axis fits its columns' statistics (#141).
    Parallel,
    /// Every other layer: the union of its series' drawn extents.
    Extents,
}

/// One series' extent for a whole-chart fit.
pub(super) enum AutoFitSeriesExtent {
    /// A reduction submitted for this fit.
    Pending(crate::gpu_extent::GpuSeriesExtentTicket),
    /// The extent the last committed fit found for the same stamp.
    Known(Option<crate::gpu_extent::GpuSeriesExtent>),
    /// The actual stacks of the stacked category-bar group this series
    /// leads (#466), measured for this fit and never kept: they read the
    /// other members' columns too.
    Stacks(crate::gpu_extent::GpuCategoryStackTicket),
    /// The error ends of a bar series with error bars (#902) along its
    /// value axis, measured for this fit and never kept.
    BarErrors(crate::gpu_extent::GpuErrorbarExtentTicket),
}

/// One series' resolved extent for a whole-chart fit.
pub(super) enum ResolvedSeriesExtent {
    /// A drawn extent, remembered for the next fit.
    Drawn(Option<crate::gpu_extent::GpuSeriesExtent>),
    /// The `[min, max]` stacks of the group the series leads (#466).
    Stacks([f64; 2]),
    /// The span of a bar series' error ends along its value axis (#902).
    BarErrors(Option<crate::gpu_extent::GpuErrorbarExtent>),
}

pub(super) struct AutoFitSeries {
    pub(super) stamp: FitSeriesStamp,
    pub(super) x: bool,
    pub(super) y: bool,
    pub(super) extent: AutoFitSeriesExtent,
}

/// A whole-chart auto-fit in flight. [`ChartRef::begin_auto_fit_all`] takes
/// it; [`Self::resolve`] waits for its reductions without borrowing the
/// renderer; [`Renderer::commit_auto_fit_all`] applies it, unless the chart
/// changed in between.
pub struct AutoFitAllTicket {
    token: FitCommitToken,
    layer: crate::LayerRef,
    padding: f64,
    kind: AutoFitAllKind,
    /// One entry per series the fitted layer draws (#160).
    pub(super) series: Vec<AutoFitSeries>,
}

/// A whole-chart auto-fit whose reductions have completed, ready for
/// [`Renderer::commit_auto_fit_all`].
pub struct ResolvedAutoFitAll {
    token: FitCommitToken,
    layer: crate::LayerRef,
    padding: f64,
    kind: AutoFitAllKind,
    /// One entry per series the fitted layer draws, with its extent.
    series: Vec<(FitSeriesStamp, bool, bool, ResolvedSeriesExtent)>,
}

impl AutoFitAllTicket {
    /// Wait for every reduction this fit submitted: the bundle's poll thread
    /// completes the waits on native (see [`crate::RendererDevice::new`]).
    pub async fn resolve(
        mut self,
    ) -> std::result::Result<ResolvedAutoFitAll, crate::gpu_extent::GpuExtentError> {
        for job in &mut self.series {
            match &mut job.extent {
                AutoFitSeriesExtent::Pending(ticket) => ticket.wait().await?,
                AutoFitSeriesExtent::Stacks(ticket) => ticket.wait().await?,
                AutoFitSeriesExtent::BarErrors(ticket) => ticket.wait().await?,
                AutoFitSeriesExtent::Known(_) => {}
            }
        }
        self.finish()
    }

    /// [`Self::resolve`], polling the device on this thread until every
    /// reduction completes.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn resolve_blocking(
        mut self,
    ) -> std::result::Result<ResolvedAutoFitAll, crate::gpu_extent::GpuExtentError> {
        for job in &mut self.series {
            match &mut job.extent {
                AutoFitSeriesExtent::Pending(ticket) => ticket.wait_blocking()?,
                AutoFitSeriesExtent::Stacks(ticket) => ticket.wait_blocking()?,
                AutoFitSeriesExtent::BarErrors(ticket) => ticket.wait_blocking()?,
                AutoFitSeriesExtent::Known(_) => {}
            }
        }
        self.finish()
    }

    /// The fit if every reduction has completed, or the ticket back, without
    /// blocking.
    pub fn try_resolve(
        mut self,
    ) -> std::result::Result<
        crate::TryResolve<ResolvedAutoFitAll, Self>,
        crate::gpu_extent::GpuExtentError,
    > {
        let mut ready = true;
        for job in &mut self.series {
            // Every one, so the first call hands every wait to the poll
            // thread.
            match &mut job.extent {
                AutoFitSeriesExtent::Pending(ticket) => ready &= ticket.poll_ready()?,
                AutoFitSeriesExtent::Stacks(ticket) => ready &= ticket.poll_ready()?,
                AutoFitSeriesExtent::BarErrors(ticket) => ready &= ticket.poll_ready()?,
                AutoFitSeriesExtent::Known(_) => {}
            }
        }
        if !ready {
            return Ok(crate::TryResolve::Pending(self));
        }
        self.finish().map(crate::TryResolve::Ready)
    }

    /// After every wait: the extents, for [`Renderer::commit_auto_fit_all`].
    fn finish(self) -> std::result::Result<ResolvedAutoFitAll, crate::gpu_extent::GpuExtentError> {
        let mut series = Vec::new();
        series.try_reserve(self.series.len()).map_err(|error| {
            crate::gpu_extent::GpuExtentError::from_figgy(FiggyError::StateAllocationFailed {
                resource: "auto-fit series extents",
                reason: error.to_string(),
            })
        })?;
        for job in self.series {
            let extent = match job.extent {
                AutoFitSeriesExtent::Pending(mut ticket) => {
                    ResolvedSeriesExtent::Drawn(ticket.finish()?)
                }
                AutoFitSeriesExtent::Known(extent) => ResolvedSeriesExtent::Drawn(extent),
                AutoFitSeriesExtent::Stacks(mut ticket) => {
                    ResolvedSeriesExtent::Stacks(ticket.finish()?)
                }
                AutoFitSeriesExtent::BarErrors(mut ticket) => {
                    ResolvedSeriesExtent::BarErrors(ticket.finish()?)
                }
            };
            series.push((job.stamp, job.x, job.y, extent));
        }
        Ok(ResolvedAutoFitAll {
            token: self.token,
            layer: self.layer,
            padding: self.padding,
            kind: self.kind,
            series,
        })
    }
}

fn fit_extent_of(extent: crate::gpu_extent::GpuErrorbarExtent) -> crate::chart::FitExtent {
    crate::chart::FitExtent {
        min: extent.min,
        max: extent.max,
        min_positive: extent.min_positive,
    }
}

/// The columns a histogram's fit reads, as (edges, counts): the edge column
/// lies along the bars' run, the count column along their length.
pub(super) fn histogram_fit_columns<'a>(
    series: &'a SeriesConfig,
    orientation: &crate::data_config::BarOrientation,
) -> (&'a str, &'a str) {
    if matches!(orientation, crate::data_config::BarOrientation::Vertical) {
        (&series.x_column, &series.y_column)
    } else {
        (&series.y_column, &series.x_column)
    }
}

/// The config a layer's axes live in: the chart's, or a subplot cell's.
fn layer_config(config: &Config, layer: crate::LayerRef) -> Option<&Config> {
    match layer {
        crate::LayerRef::Subplot(index) | crate::LayerRef::SubplotOverlay(index, _) => {
            config.subplots.get(index).map(|subplot| &subplot.config)
        }
        _ => Some(config),
    }
}

impl Renderer {
    /// Begin fitting the active layer's axes to the data it draws: a ternary
    /// layer is left as it is, a parallel chart fits each axis to its columns,
    /// and every other layer fits the x and y axes it scales by (an overlay
    /// follows its links) to the union of its series'
    /// drawn extents (histograms from their columns' statistics, everything
    /// else from a GPU reduction, reused when the series' columns are
    /// unchanged since the last fit), and a 3D layer's z axis to its height
    /// columns. Category bars fit their value axis: grouped bars and percent
    /// stacks from their columns' statistics, and a stacked group to its
    /// actual per-category stacks (#466), which a GPU reduction measures for
    /// every fit (read at the group's first member, two values read back).
    /// The annotation layer fits the base axes.
    ///
    /// The ticket owns its reductions and does not borrow the renderer; await
    /// [`AutoFitAllTicket::resolve`] and pass the result to
    /// [`Self::commit_auto_fit_all`]. A series that needs a reduction requires
    /// the extent engine, and a stacked group the stack reduction (both
    /// `EngineNotReady` while missing): await
    /// [`Self::ensure_errorbar_extent_engine`] first.
    /// A streamed source is refused with `ColumnNotResident`.
    pub(crate) fn begin_auto_fit_all(
        &self,
        id: ChartId,
        padding: f64,
    ) -> crate::Result<AutoFitAllTicket> {
        let result = self.begin_auto_fit_all_unreported(id, padding);
        self.reported_as(result.map_err(FiggyError::from), std::convert::identity)
    }

    fn begin_auto_fit_all_unreported(
        &self,
        id: ChartId,
        padding: f64,
    ) -> crate::Result<AutoFitAllTicket> {
        use crate::gpu_extent::GpuExtentError;
        if !padding.is_finite() || padding < 0.0 {
            return Err(FiggyError::InvalidConfig {
                field: "auto-fit padding",
                kind: crate::RuleKind::FitPadding,
            });
        }
        let state = self
            .chart_states
            .get(&id)
            .ok_or(FiggyError::UnknownChart { id })?;
        let layer = match self.active_layer(id)? {
            crate::LayerRef::Annotations => crate::LayerRef::Base,
            layer => layer,
        };
        let token = build_fit_token_from_state(
            &self.pool,
            &self.streaming_sources,
            self.renderer_identity,
            id,
            state,
        )?;
        let kind = if layer_config(&state.config, layer).is_some_and(|c| c.ternary().is_some()) {
            AutoFitAllKind::Skip
        } else if state.config.parallel().is_some() {
            AutoFitAllKind::Parallel
        } else {
            AutoFitAllKind::Extents
        };
        let mut series = Vec::new();
        if kind == AutoFitAllKind::Extents {
            series.try_reserve(state.series.len()).map_err(|error| {
                FiggyError::StateAllocationFailed {
                    resource: "auto-fit series extents",
                    reason: error.to_string(),
                }
            })?;
            for (item, stamp) in state.series.iter().zip(&token.series) {
                let (x, y) = state.config.series_fit_roles(layer, &item.series_id);
                // A stacked category-bar group fits its actual stacks
                // (#466), measured at its first member; its other modes fit
                // from their columns' statistics at commit.
                if (x || y)
                    && let Some(own) = leads_category_bar_group(&state.config, &state.series, item)
                    && draws_stacked_bars(&state.config, own, &state.series)
                {
                    let fit = self
                        .pipelines
                        .category_stack_fit
                        .as_ref()
                        .ok_or(GpuExtentError::EngineNotReady)?;
                    if let Some(ticket) =
                        self.begin_category_stacks(fit, &state.config, own, &state.series)?
                    {
                        series.push(AutoFitSeries {
                            stamp: stamp.clone(),
                            x,
                            y,
                            extent: AutoFitSeriesExtent::Stacks(ticket),
                        });
                    }
                    continue;
                }
                // A bar series' error bars (#902) widen its value axis to
                // their ends, which a reduction over its value and error
                // columns measures; its bars fit from their columns'
                // statistics at commit.
                if (x || y)
                    && let Some((value, lower, upper, _)) =
                        crate::chart::bar_error_fit_columns(&state.config, item)
                {
                    if let Err(FiggyError::ColumnNotResident { id }) =
                        self.require_resident_series(item)
                    {
                        return Err(GpuExtentError::ColumnNotResident { id }.into());
                    }
                    let ticket = begin_errorbar_extent_from_pool(
                        prepared_errorbar_extent_engine(self.errorbar_extent_engine.as_ref())?,
                        &self.device,
                        &self.queue,
                        &self.pool,
                        value,
                        lower,
                        upper,
                    )?;
                    series.push(AutoFitSeries {
                        stamp: stamp.clone(),
                        x,
                        y,
                        extent: AutoFitSeriesExtent::BarErrors(ticket),
                    });
                    continue;
                }
                // A histogram fits from its columns' statistics at commit.
                if !(x || y) || stamp.mode.is_none() {
                    continue;
                }
                let extent = match state.fit_extents.get(stamp) {
                    Some(known) => AutoFitSeriesExtent::Known(*known),
                    None => match self.begin_series_fit_extent(item)? {
                        Some(ticket) => AutoFitSeriesExtent::Pending(ticket),
                        None => AutoFitSeriesExtent::Known(None),
                    },
                };
                series.push(AutoFitSeries {
                    stamp: stamp.clone(),
                    x,
                    y,
                    extent,
                });
            }
        }
        Ok(AutoFitAllTicket {
            token,
            layer,
            padding,
            kind,
            series,
        })
    }

    /// Apply a resolved whole-chart auto-fit, unless an axis range or scale,
    /// the fit geometry or a source column changed since it began
    /// (`StaleStateToken`). Remembers each series' extent for the next fit.
    pub fn commit_auto_fit_all(&mut self, resolved: ResolvedAutoFitAll) -> Result<()> {
        let result = self.commit_auto_fit_all_unreported(resolved);
        self.reported(result)
    }

    fn commit_auto_fit_all_unreported(&mut self, resolved: ResolvedAutoFitAll) -> Result<()> {
        self.require_current_fit(&resolved.token)?;
        let id = resolved.token.chart_id;
        let state = self
            .chart_states
            .get(&id)
            .ok_or(FiggyError::UnknownChart { id })?;
        let padding = resolved.padding;
        let mut chart = crate::chart::Chart::stored(state.config.clone());
        match resolved.kind {
            AutoFitAllKind::Skip => return Ok(()),
            AutoFitAllKind::Parallel => {
                chart.auto_fit_parallel_axes(&self.pool, &state.series, padding)?;
            }
            AutoFitAllKind::Extents => {
                let layer = resolved.layer;
                let mut x_extent = crate::chart::FitExtent::EMPTY;
                let mut y_extent = crate::chart::FitExtent::EMPTY;
                for (stamp, x, y, extent) in &resolved.series {
                    let ResolvedSeriesExtent::Drawn(Some(extent)) = extent else {
                        continue;
                    };
                    // A stem's baseline joins its value axis (#206), before
                    // a line offset member's shift.
                    let (stem_x, stem_y) = stamp.params.stem_extents();
                    let (mut x_own, mut y_own) = (fit_extent_of(extent.x), fit_extent_of(extent.y));
                    if stamp.params == FitExtentParams::Diagonal {
                        (x_own, y_own) = crate::chart::diagonal_fit_extents(x_own, y_own);
                    }
                    x_own.union(&stem_x);
                    y_own.union(&stem_y);
                    // A line offset member fits where it is drawn.
                    let (x_part, y_part) = crate::chart::Chart::line_offset_fit_extents(
                        &state.config,
                        &stamp.series_id,
                        x_own,
                        y_own,
                    );
                    if *x {
                        x_extent.union(&x_part);
                    }
                    if *y {
                        y_extent.union(&y_part);
                    }
                }
                for item in &state.series {
                    let DataRenderType::Histogram(HistogramSeries { bar, .. }) = &item.render_type
                    else {
                        continue;
                    };
                    if !cfg!(feature = "bar") {
                        continue;
                    }
                    let (x, y) = state.config.series_fit_roles(layer, &item.series_id);
                    if !(x || y) {
                        continue;
                    }
                    let (edge_column, count_column) = histogram_fit_columns(item, &bar.orientation);
                    let edge = crate::chart::Chart::slot_extent(&self.pool, edge_column)?;
                    let mut count = crate::chart::Chart::slot_extent(&self.pool, count_column)?;
                    count.union(&crate::chart::FitExtent {
                        min: bar.baseline,
                        max: bar.baseline,
                        min_positive: (bar.baseline > 0.0).then_some(bar.baseline),
                    });
                    let (x_part, y_part) = match &bar.orientation {
                        crate::data_config::BarOrientation::Vertical => (edge, count),
                        crate::data_config::BarOrientation::Horizontal => (count, edge),
                    };
                    if x {
                        x_extent.union(&x_part);
                    }
                    if y {
                        y_extent.union(&y_part);
                    }
                }
                // Category bars fit their value axis to their group's bars,
                // read at the group's first member: a stacked group to the
                // stacks this fit measured (#466), the other modes to their
                // columns' statistics, as `Chart::auto_fit_layer_union`
                // fits them. Their categorical axis does not move.
                for item in &state.series {
                    let (x, y) = state.config.series_fit_roles(layer, &item.series_id);
                    if !(x || y) {
                        continue;
                    }
                    let Some(own) = leads_category_bar_group(&state.config, &state.series, item)
                    else {
                        continue;
                    };
                    let measured =
                        resolved
                            .series
                            .iter()
                            .find_map(|(stamp, _, _, extent)| match extent {
                                ResolvedSeriesExtent::Stacks(stacks)
                                    if stamp.series_id == item.series_id =>
                                {
                                    Some(*stacks)
                                }
                                _ => None,
                            });
                    let (extent, direction) = crate::chart::category_bar_value_extent_measured(
                        &self.pool,
                        &state.config,
                        own,
                        &state.series,
                        measured,
                    )?;
                    match direction {
                        crate::data_config::CategoryBarDirection::Vertical if y => {
                            y_extent.union(&extent)
                        }
                        crate::data_config::CategoryBarDirection::Horizontal if x => {
                            x_extent.union(&extent)
                        }
                        _ => {}
                    }
                }
                // A bar series' error ends (#902) along its value axis.
                for (stamp, x, y, extent) in &resolved.series {
                    let ResolvedSeriesExtent::BarErrors(Some(extent)) = extent else {
                        continue;
                    };
                    let Some((.., direction)) = state
                        .series
                        .iter()
                        .find(|item| item.series_id == stamp.series_id)
                        .and_then(|item| crate::chart::bar_error_fit_columns(&state.config, item))
                    else {
                        continue;
                    };
                    let own = fit_extent_of(*extent);
                    match direction {
                        crate::data_config::CategoryBarDirection::Vertical if *y => {
                            y_extent.union(&own)
                        }
                        crate::data_config::CategoryBarDirection::Horizontal if *x => {
                            x_extent.union(&own)
                        }
                        _ => {}
                    }
                }
                // A range bar series fits its value axis to its ends and
                // whiskers, and a numeric position axis to its slots, from
                // its columns' statistics, as `Chart::auto_fit_layer_union`
                // fits it.
                for item in &state.series {
                    if !cfg!(feature = "bar") || item.render_type.range_bars().is_none() {
                        continue;
                    }
                    let (x, y) = state.config.series_fit_roles(layer, &item.series_id);
                    if !(x || y) {
                        continue;
                    }
                    let (value, position, direction) =
                        crate::chart::range_bar_extents(&self.pool, &state.config, item)?;
                    let (along_x, along_y) = match direction {
                        crate::data_config::CategoryBarDirection::Vertical => (position, value),
                        crate::data_config::CategoryBarDirection::Horizontal => (value, position),
                    };
                    if x {
                        x_extent.union(&along_x);
                    }
                    if y {
                        y_extent.union(&along_y);
                    }
                }
                // A ribbon fits its along axis to its ends' bounds and its
                // lane axis to its lanes, as `Chart::auto_fit_layer_union`
                // fits it (#649).
                #[cfg(feature = "ribbon")]
                for item in &state.series {
                    if item.render_type.ribbon().is_none() {
                        continue;
                    }
                    let (x, y) = state.config.series_fit_roles(layer, &item.series_id);
                    if !(x || y) {
                        continue;
                    }
                    let (along_x, along_y) =
                        crate::chart::ribbon_extents(&self.pool, &state.config, item)?;
                    if x {
                        x_extent.union(&along_x);
                    }
                    if y {
                        y_extent.union(&along_y);
                    }
                }
                // A box plot fits its value axis to its record's, outliers'
                // and points' statistics, as `Chart::auto_fit_layer_union`
                // fits it (#570), and a numeric position axis to its slots
                // (#900).
                for item in &state.series {
                    let Some(boxes) = item
                        .render_type
                        .box_plot()
                        .filter(|_| cfg!(feature = "bar"))
                    else {
                        continue;
                    };
                    let (x, y) = state.config.series_fit_roles(layer, &item.series_id);
                    if !(x || y) {
                        continue;
                    }
                    let own = state.config.layer_of_series(&item.series_id);
                    let (extent, direction) = crate::chart::box_plot_value_extent(
                        &self.pool,
                        &state.config,
                        own,
                        std::slice::from_ref(item),
                    )?;
                    let position = crate::chart::slot_position_extent(
                        &self.pool,
                        item.box_plot_columns().0,
                        boxes.slot_width,
                        boxes.slot_decades,
                    )?;
                    let (along_x, along_y) = match direction {
                        crate::data_config::CategoryBarDirection::Vertical => (position, extent),
                        crate::data_config::CategoryBarDirection::Horizontal => (extent, position),
                    };
                    if x {
                        x_extent.union(&along_x);
                    }
                    if y {
                        y_extent.union(&along_y);
                    }
                }
                // A Feynman diagram fits its vertices' positions, committed
                // or laid out: a display parameter read from the SSOT
                // (#234).
                for item in &state.series {
                    let Some((own_x, own_y)) = crate::chart::feynman_fit_extents(item)? else {
                        continue;
                    };
                    let (x, y) = state.config.series_fit_roles(layer, &item.series_id);
                    if x {
                        x_extent.union(&own_x);
                    }
                    if y {
                        y_extent.union(&own_y);
                    }
                }
                // An energy-level series fits its value axis to the
                // energies it draws, read from the SSOT (#203, #500).
                for item in &state.series {
                    let Some(own_y) =
                        crate::chart::energy_level_fit_extent(&state.config, item, &state.series)
                    else {
                        continue;
                    };
                    if state.config.series_fit_roles(layer, &item.series_id).1 {
                        y_extent.union(&own_y);
                    }
                }
                // A fish series fits its time column and, from 0, its fish
                // column's shared band (#674).
                for item in &state.series {
                    if item.render_type.fish().is_none() {
                        continue;
                    }
                    let (x, y) = state.config.series_fit_roles(layer, &item.series_id);
                    if x {
                        x_extent.union(&crate::chart::Chart::slot_extent(
                            &self.pool,
                            &item.x_column,
                        )?);
                    }
                    if y {
                        y_extent.union(&crate::chart::Chart::fish_extent(
                            &self.pool,
                            &item.y_column,
                        )?);
                    }
                }
                // A polygon series fits from its vertex columns' statistics
                // (#650): its ragged column's finite x values and its y
                // column's, every registered vertex.
                for item in &state.series {
                    if item.render_type.polygons().is_none() {
                        continue;
                    }
                    let (x, y) = state.config.series_fit_roles(layer, &item.series_id);
                    if x {
                        x_extent.union(&crate::chart::Chart::ragged_extent(
                            &self.pool,
                            &item.x_column,
                        )?);
                    }
                    if y {
                        y_extent.union(&crate::chart::Chart::slot_extent(
                            &self.pool,
                            &item.y_column,
                        )?);
                    }
                }
                // A triangle mesh fits from its vertex columns' statistics
                // (#210): every registered vertex, referenced or not; so
                // does a molecule from its atom columns' (#560) and a
                // cartoon from its trace columns' (#562).
                for item in &state.series {
                    if item.render_type.tri_mesh().is_none()
                        && item.render_type.molecule().is_none()
                        && item.render_type.cartoon().is_none()
                    {
                        continue;
                    }
                    let (x, y) = state.config.series_fit_roles(layer, &item.series_id);
                    if x {
                        x_extent.union(&crate::chart::Chart::slot_extent(
                            &self.pool,
                            &item.x_column,
                        )?);
                    }
                    if y {
                        y_extent.union(&crate::chart::Chart::slot_extent(
                            &self.pool,
                            &item.y_column,
                        )?);
                    }
                }
                // A tile matrix fits a numeric axis to its cells (#648), as
                // `Chart::auto_fit_layer_union` fits it.
                #[cfg(feature = "tile_matrix")]
                for item in &state.series {
                    if item.render_type.tile_matrix().is_none() {
                        continue;
                    }
                    let (x, y) = state.config.series_fit_roles(layer, &item.series_id);
                    let (own_x, own_y) =
                        crate::chart::tile_matrix_extents(&self.pool, &state.config, item)?;
                    if x {
                        x_extent.union(&own_x);
                    }
                    if y {
                        y_extent.union(&own_y);
                    }
                }
                chart.auto_fit_layer_extent(layer, &x_extent, &y_extent, padding);
                // A Feynman diagram's labels keep inside the fitted plot
                // (#517), as `Chart::auto_fit_layer_union` keeps them.
                chart.fit_feynman_labels(
                    layer,
                    &state.series,
                    &|_| true,
                    crate::chart::FitAxes::ALL,
                )?;
                if layer_config(chart.config(), layer).is_some_and(|c| c.view_3d().is_some()) {
                    chart.auto_fit_view_3d_z(&self.pool, layer, &state.series, padding)?;
                }
            }
        }
        let mut fit_extents = HashMap::new();
        fit_extents
            .try_reserve(resolved.series.len())
            .map_err(|error| FiggyError::StateAllocationFailed {
                resource: "auto-fit extent cache",
                reason: error.to_string(),
            })?;
        // Measured stacks are not kept: they read every member's columns.
        fit_extents.extend(
            resolved
                .series
                .into_iter()
                .filter_map(|(stamp, _, _, extent)| match extent {
                    ResolvedSeriesExtent::Drawn(extent) => Some((stamp, extent)),
                    ResolvedSeriesExtent::Stacks(_) | ResolvedSeriesExtent::BarErrors(_) => None,
                }),
        );
        // Auto-scaled arrows fit their spacing in the fitted chart (#357):
        // the series are cloned only when a scale moves.
        let rescaled = if state
            .series
            .iter()
            .any(|item| auto_scaled_components(item).is_some())
        {
            let mut series = state.series.clone();
            self.fit_vector_scales_unreported(chart.config(), &mut series)?
                .then_some(series)
        } else {
            None
        };
        self.set_chart_config(id, chart.config().clone())?;
        if let Some(series) = rescaled {
            self.set_chart_series_unreported(id, series)?;
        }
        let state = self
            .chart_states
            .get_mut(&id)
            .ok_or(FiggyError::UnknownChart { id })?;
        state.fit_extents = fit_extents;
        // The links' exits in the fitted layout (#357).
        self.fit_chart_link_exits_unreported(id)?;
        // The radius labels' ray over polar bars (#417).
        self.fit_chart_radial_labels_unreported(id)
    }
}

/// The padding [`Renderer::fit_ranges`] leaves on each side of the fitted
/// data: 5% of the span, the padding the guides' `auto_fit_*` calls use.
pub const FIT_RANGES_PADDING: f64 = 0.05;

/// The extents [`Renderer::commit_auto_fit_all_if_current`] commits (#498):
/// the x and y extents and the padding. [`Self::new`] pads by
/// [`FIT_RANGES_PADDING`].
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct AutoFitCommit<'a> {
    /// The extent of the x axis.
    pub x_extent: &'a crate::chart::FitExtent,
    /// The extent of the y axis.
    pub y_extent: &'a crate::chart::FitExtent,
    /// The padding, as a fraction of each extent's span.
    pub padding: f64,
}

impl<'a> AutoFitCommit<'a> {
    /// `x_extent` and `y_extent`, padded by [`FIT_RANGES_PADDING`].
    pub fn new(
        x_extent: &'a crate::chart::FitExtent,
        y_extent: &'a crate::chart::FitExtent,
    ) -> Self {
        Self {
            x_extent,
            y_extent,
            padding: FIT_RANGES_PADDING,
        }
    }

    /// These extents padded by `padding`.
    pub fn with_padding(self, padding: f64) -> Self {
        Self { padding, ..self }
    }
}

impl Renderer {
    /// Fit every axis `series` use to their registered columns, in one
    /// call (#297): the x and y axes of the base chart, of each overlay
    /// layer and of each subplot and its overlays, and the z axis of a 3D
    /// chart. A chart starts at a `0..1` placeholder range; this is the
    /// call that replaces it for a first plot. Then, from the fitted data
    /// area, the scale of every auto-scaled vector series
    /// ([`Self::fit_vector_scales`], #357), which consumes its
    /// `VectorStyle::auto_scale`: the series are written, so the SSOT says
    /// how long the arrows draw. Then the stroke share of every
    /// energy-level series' column slots (`LevelStrokeStyle::slot_fraction`,
    /// #357): narrowed, never widened, to the share whose level labels fit
    /// their own lane best, and kept on a second fit.
    /// [`Self::register_chart`] runs this fit once on a new chart.
    ///
    /// Each layer is fitted with
    /// [`Chart::auto_fit_layer_union`](crate::chart::Chart::auto_fit_layer_union)
    /// at [`FIT_RANGES_PADDING`], so its rules are the ones documented
    /// there: the fit reads the columns' cached statistics (nothing is read
    /// back or rescanned) apart from a stacked category-bar group, whose
    /// actual stacks a GPU reduction measures and reads back as two values
    /// (#466; on native the fit waits for them, a browser keeps the
    /// statistics bound), a linked axis fits its whole link group, a
    /// parallel chart fits each of its axes, a ternary chart and a
    /// categorical axis are left as they are, a Feynman diagram fits its
    /// vertices and keeps its labels inside the plot (#517), and an
    /// energy-level series moves no axis (its host chose the energy
    /// range; [`Self::fit_config`] and
    /// [`ChartRef::begin_auto_fit_all`] fit it to the levels it draws, #500).
    /// Error bars reach their ends (#1039): XY error bars along x and y, and
    /// a category or range bar series' error bars along its value axis. On
    /// native the fit measures the ends with the reductions
    /// [`ChartRef::begin_auto_fit_all`] runs and waits for them; a browser,
    /// which cannot wait, fits their statistics bound, the values' span
    /// widened by the largest error on each side. Heatmap cell half-widths
    /// and arrow tips are not in the column statistics;
    /// [`ChartRef::begin_auto_fit_all`] measures a registered chart's drawn
    /// extents. For another padding, or one layer, call
    /// `auto_fit_layer_union` with [`Self::pool`].
    ///
    /// A layer without series, and an axis whose columns have no finite
    /// span, keep their ranges; a chart nothing moves is not marked
    /// changed. A fitted linear axis on `Decimal` or `Power` gets the
    /// automatic label format; any other format (`Percent`, for one) is
    /// kept with its significant digits while the range and the spacing
    /// move (#417). On an error the chart and the series are left as they
    /// were: a column that is not registered is `UnknownColumn`, a streamed
    /// source is refused with `ColumnNotResident` (rule 8), and a monotonic
    /// series with `MonotonicMappingEdit`, since its x range is set by
    /// `set_monotonic`.
    pub fn fit_ranges(
        &self,
        chart: &mut crate::chart::Chart,
        series: &mut [SeriesConfig],
    ) -> Result<()> {
        let result = self.fit_ranges_unreported(chart, series);
        self.reported(result)
    }

    pub(in crate::renderer) fn fit_ranges_unreported(
        &self,
        chart: &mut crate::chart::Chart,
        series: &mut [SeriesConfig],
    ) -> Result<()> {
        self.require_fit_series(series)?;
        // Every refusal comes before the first write.
        for item in series.iter() {
            if let Some(components) = auto_scaled_components(item) {
                self.vector_arrow_count(components)?;
            }
        }
        // An energy-level series keeps the energy range its host chose
        // (and derived its break from), so the level slots fitted below
        // are kept on a second fit; the candidate fits and the whole-chart
        // auto-fit move it (#500).
        // An extent engine this fit makes, when the renderer has none, is
        // made once for all of its series (#1039).
        let made_engine = std::cell::OnceCell::new();
        chart.auto_fit_every_layer(
            &self.pool,
            series,
            &|item| item.render_type.energy_levels().is_none(),
            FIT_RANGES_PADDING,
            &|config, layer, series| self.fit_category_stacks(config, layer, series),
            &|config, item| self.fit_error_ends(config, item, &made_engine),
        )?;
        self.fit_vector_scales_unreported(chart.config(), series)?;
        fit_level_slots(chart.config(), series);
        // The links' exits in the fitted layout (#357). A browser cannot
        // wait for the gather: its registered charts fit them with
        // `fit_chart_link_exits`.
        #[cfg(not(target_arch = "wasm32"))]
        self.fit_link_exits_unreported(chart.config(), series)?;
        // The radius labels' ray over polar bars (#417), the same way:
        // a browser's registered charts fit it with
        // `fit_chart_radial_labels`.
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut config = chart.config().clone();
            if self.fit_radial_labels_unreported(&mut config, series)? {
                *chart.config_mut() = config;
            }
        }
        Ok(())
    }

    /// The series rules every whole-chart fit holds to: each series reads
    /// resident columns (a streamed source is `ColumnNotResident`, rule 8)
    /// and none is monotonic (`MonotonicMappingEdit`).
    fn require_fit_series(&self, series: &[SeriesConfig]) -> Result<()> {
        for item in series {
            self.require_resident_series(item)?;
            if item.monotonic().is_some() {
                return Err(FiggyError::InvalidSeriesConfig {
                    series_id: item.series_id.clone(),
                    kind: crate::RuleKind::MonotonicMappingEdit,
                });
            }
        }
        Ok(())
    }

    /// A candidate configuration with its ranges fitted, without
    /// installing it anywhere (#312): `config` with every axis `series`
    /// use fitted to their registered columns, as [`Self::fit_ranges`]
    /// fits an installed chart (the base chart, each overlay, each subplot
    /// and its overlays, and the z axis of a 3D chart, by the same code
    /// path), but with `padding` instead of [`FIT_RANGES_PADDING`], and an
    /// energy-level series fits its value axis to the energies of the
    /// levels it draws, read from its SSOT (#500). No chart, view or
    /// column changes; the fit reads the columns' cached
    /// statistics only, apart from a stacked category-bar group's actual
    /// stacks (#466) and the error-bar ends (#1039), which GPU reductions
    /// measure on native as [`Self::fit_ranges`] does.
    ///
    /// `padding` is the fraction of the data span left on each side and
    /// must be finite and at least 0 (`InvalidConfig { field: "padding",
    /// kind: FitPadding }`). The candidate is refused when one of its
    /// layers or line offsets names a series that is not in `series`
    /// (`InvalidSeriesConfig { kind: LayerSeriesUnknown }` or
    /// `InvalidConfig { field: "line_offsets", .. }`), when its overlays or
    /// subplots break their rules, when a series reads a column that is not
    /// registered (`UnknownColumn`) or a streamed source
    /// (`ColumnNotResident`), and when a series is monotonic. An axis no
    /// series moves keeps its range, as in [`Self::fit_ranges`].
    pub fn fit_config(
        &self,
        config: &crate::Config,
        series: &[SeriesConfig],
        padding: f64,
    ) -> Result<crate::Config> {
        let result = self.fit_config_unreported(config, series, padding);
        self.reported(result)
    }

    /// [`Self::fit_config`] that moves only Y axes (#312): every X axis of
    /// the candidate (`bottom_x`, `top_x`, each overlay's `x_axis` and the
    /// same in each subplot) comes back exactly as it was given, ticks and
    /// label format included. The Y axes (`left_y`, `right_y`, which is
    /// the z axis of a 3D chart, overlay `y_axis` and the parallel axes)
    /// are fitted, and an axis the fit never moves (a categorical axis, a
    /// ternary chart's) keeps its range. The refusals are those of
    /// [`Self::fit_config`].
    pub fn fit_y_axes_config(
        &self,
        config: &crate::Config,
        series: &[SeriesConfig],
        padding: f64,
    ) -> Result<crate::Config> {
        let result = self
            .fit_config_unreported(config, series, padding)
            .map(|mut fitted| {
                keep_x_axes(&mut fitted, config);
                fitted
            });
        self.reported(result)
    }

    /// [`Self::fit_config`] for one layer's chosen axes (#334): a copy of
    /// `config` in which only the axes `scope` selects move, fitted from
    /// the registered columns' cached statistics with `padding`. No chart,
    /// view or column changes, and `config` is not changed.
    ///
    /// The target is `scope.layer`'s `x`, `y` and `z` axes as
    /// `scope.axes` selects them: `x` and `y` are the axes the layer's
    /// series are drawn against (an overlay's own, or with its link on its
    /// chart's), `z` is the z axis of a 3D chart (the cell's `right_y`),
    /// and on a parallel chart the parallel axes are `y`. Every other axis
    /// of every layer comes back exactly as given. A moved axis that is
    /// linked moves its whole link group, as in [`Self::fit_config`].
    ///
    /// `scope.linked` chooses the series read: [`LinkedFitData::Group`]
    /// reads every series drawn against the axis' link group, as
    /// [`Self::fit_config`] does; [`LinkedFitData::Target`] reads only the
    /// series drawn in the target's panel (the parent chart, or the
    /// target's subplot cell, its overlays included), and the link group
    /// still shares the resulting range. `scope.keep` names axes that hold
    /// their range: a target axis linked to a kept axis (the same axis
    /// after following overlay and subplot links) is not moved either,
    /// since a link group has one range.
    ///
    /// Statistics only, as in [`Self::fit_config`] (a stacked category-bar
    /// group's stacks, #466, and the error-bar ends, #1039, measured on
    /// native): heatmap cell half-widths and arrow tips are not in the
    /// column statistics and are not included;
    /// [`Self::begin_series_fit_extent`] measures drawn extents. An axis
    /// whose series have no finite span keeps its range.
    ///
    /// The refusals are those of [`Self::fit_config`] (padding, layer
    /// series, overlay and subplot rules, line offsets, unregistered or
    /// streamed columns, monotonic series), and a `scope.layer` or a
    /// `scope.keep` entry naming an overlay or subplot the candidate does
    /// not have (`InvalidConfig { field: "fit_scope", kind: FitScopeLayer
    /// }`).
    ///
    /// [`LinkedFitData::Group`]: crate::LinkedFitData::Group
    /// [`LinkedFitData::Target`]: crate::LinkedFitData::Target
    pub fn fit_config_scoped(
        &self,
        config: &crate::Config,
        series: &[SeriesConfig],
        padding: f64,
        scope: &crate::FitScope<'_>,
    ) -> Result<crate::Config> {
        let result = self.fit_config_scoped_unreported(config, series, padding, scope);
        self.reported(result)
    }

    fn fit_config_scoped_unreported(
        &self,
        config: &crate::Config,
        series: &[SeriesConfig],
        padding: f64,
        scope: &crate::FitScope<'_>,
    ) -> Result<crate::Config> {
        self.require_fit_candidate(config, series, padding)?;
        if !fit_layer_exists(config, scope.layer)
            || scope
                .keep
                .iter()
                .any(|kept| !fit_layer_exists(config, kept.layer))
        {
            return Err(FiggyError::InvalidConfig {
                field: "fit_scope",
                kind: crate::RuleKind::FitScopeLayer,
            });
        }
        // A selected axis moves unless it is one of the kept axes' link
        // groups.
        let moved = |selected: bool, axis: crate::FitAxis| {
            let identity = fit_axis_identity(config, scope.layer, axis);
            (selected
                && !scope
                    .keep
                    .iter()
                    .any(|kept| fit_axis_identity(config, kept.layer, kept.axis) == identity))
            .then_some(identity)
        };
        let moved = [
            moved(scope.axes.x, crate::FitAxis::X),
            moved(scope.axes.y, crate::FitAxis::Y),
            moved(scope.axes.z, crate::FitAxis::Z),
        ];
        let axes = crate::FitAxes {
            x: moved[0].is_some(),
            y: moved[1].is_some(),
            z: moved[2].is_some(),
        };
        let panel = fit_cell(scope.layer);
        let include = |item: &SeriesConfig| match scope.linked {
            crate::LinkedFitData::Group => true,
            crate::LinkedFitData::Target => {
                fit_cell(config.layer_of_series(&item.series_id)) == panel
            }
        };
        let made_engine = std::cell::OnceCell::new();
        let mut fitted = crate::chart::Chart::fitted_layer_where(
            config,
            &self.pool,
            scope.layer,
            series,
            include,
            axes,
            padding,
            &|config, layer, series| self.fit_category_stacks(config, layer, series),
            &|config, item| self.fit_error_ends(config, item, &made_engine),
        )?;
        // A fit also keeps link groups in step and gives a 3D chart's z axis
        // the y range before fitting it; put back every axis outside the
        // moved link groups, so only the scope moves.
        keep_unmoved_axes(&mut fitted, config, |identity| {
            moved.contains(&Some(identity))
        });
        Ok(fitted)
    }

    fn fit_config_unreported(
        &self,
        config: &crate::Config,
        series: &[SeriesConfig],
        padding: f64,
    ) -> Result<crate::Config> {
        self.require_fit_candidate(config, series, padding)?;
        let made_engine = std::cell::OnceCell::new();
        crate::chart::Chart::fitted_every_layer(
            config,
            &self.pool,
            series,
            &|_| true,
            padding,
            &|config, layer, series| self.fit_category_stacks(config, layer, series),
            &|config, item| self.fit_error_ends(config, item, &made_engine),
        )
    }

    /// The rules every candidate fit holds `config`, `series` and
    /// `padding` to ([`Self::fit_config`], [`Self::fit_config_scoped`]).
    fn require_fit_candidate(
        &self,
        config: &crate::Config,
        series: &[SeriesConfig],
        padding: f64,
    ) -> Result<()> {
        if !padding.is_finite() || padding < 0.0 {
            return Err(FiggyError::InvalidConfig {
                field: "padding",
                kind: crate::RuleKind::FitPadding,
            });
        }
        config
            .validate_overlays()
            .map_err(|kind| FiggyError::InvalidConfig {
                field: "overlays",
                kind,
            })?;
        config
            .validate_subplots()
            .map_err(|kind| FiggyError::InvalidConfig {
                field: "subplots",
                kind,
            })?;
        require_layer_series(config, series)?;
        model::internal::validate::line_offsets(config, series).map_err(|kind| {
            FiggyError::InvalidConfig {
                field: "line_offsets",
                kind,
            }
        })?;
        self.require_fit_series(series)
    }

    /// Fit `series`' point size map domain to its size column's native
    /// extent, the cached statistics of the resident column
    /// (`PointSizeMap::fit_domain`, #312). Only `series` changes, and only
    /// its map's `domain_min` and `domain_max`; nothing is read back.
    ///
    /// Refused, leaving `series` unchanged: a series without a point size
    /// map (`InvalidSeriesConfig { kind: PointSizeFitNoMap }`), a size
    /// column that is not registered (`UnknownColumn`) or streamed
    /// (`ColumnNotResident`, rule 8), and an extent that is empty,
    /// non-finite or a single value (`PointSizeFitExtent`).
    pub fn fit_point_size_domain(&self, series: &mut SeriesConfig) -> Result<()> {
        let result = self.fit_point_size_domain_unreported(series);
        self.reported(result)
    }

    fn fit_point_size_domain_unreported(&self, series: &mut SeriesConfig) -> Result<()> {
        let refuse = |series_id: &str, kind| FiggyError::InvalidSeriesConfig {
            series_id: series_id.to_owned(),
            kind,
        };
        let Some(map) = point_size_map_mut(series) else {
            return Err(refuse(
                &series.series_id,
                crate::RuleKind::PointSizeFitNoMap,
            ));
        };
        let extent = self.resident_extent(&map.column)?;
        // `fit_domain` writes nothing when it refuses the extent.
        if map.fit_domain(extent.min, extent.max) {
            return Ok(());
        }
        Err(refuse(
            &series.series_id,
            crate::RuleKind::PointSizeFitExtent,
        ))
    }

    /// Fit `series`' vector scale so the longest vector its component
    /// columns' extents allow draws `target` long
    /// (`VectorStyle::fit_scale`, #312): logical pixels for
    /// `VectorScale::Pixels`, data units for `VectorScale::Data`. Point and
    /// grid components both fit, a grid from the union of its columns'
    /// statistics. A point field with a `w` column that `config` draws in
    /// 3D fits with `VectorStyle::fit_scale_3d`. Only the scale value of
    /// `series` changes; nothing is read back.
    ///
    /// Refused, leaving `series` unchanged: a series that is not a vector
    /// field (`VectorFitNotVector`), a `target` that is not finite and
    /// positive (`VectorFitTarget`), a component column that is not
    /// registered (`UnknownColumn`) or streamed (`ColumnNotResident`), and
    /// components whose extent is empty, non-finite or all zero
    /// (`VectorFitExtent`).
    pub fn fit_vector_scale(
        &self,
        config: &crate::Config,
        series: &mut SeriesConfig,
        target: f64,
    ) -> Result<()> {
        let result = self.fit_vector_scale_unreported(config, series, target);
        self.reported(result)
    }

    fn fit_vector_scale_unreported(
        &self,
        config: &crate::Config,
        series: &mut SeriesConfig,
        target: f64,
    ) -> Result<()> {
        let refuse = |series: &SeriesConfig, kind| FiggyError::InvalidSeriesConfig {
            series_id: series.series_id.clone(),
            kind,
        };
        let three_d = config.drawn_z_column(series).is_some();
        let DataRenderType::Vector(VectorSeries {
            components, style, ..
        }) = &series.render_type
        else {
            return Err(refuse(series, crate::RuleKind::VectorFitNotVector));
        };
        if !target.is_finite() || target <= 0.0 {
            return Err(refuse(series, crate::RuleKind::VectorFitTarget));
        }
        let bounds = |extent: crate::chart::FitExtent| (extent.min, extent.max);
        let mut fitted = style.clone();
        let fits = match components {
            crate::data_config::VectorComponents::Points { u, v, w } => {
                let (u, v) = (self.resident_extent(u)?, self.resident_extent(v)?);
                match w.as_deref().filter(|_| three_d) {
                    Some(w) => {
                        let w = self.resident_extent(w)?;
                        fitted.fit_scale_3d(bounds(u), bounds(v), bounds(w), target)
                    }
                    None => fitted.fit_scale(bounds(u), bounds(v), target),
                }
            }
            crate::data_config::VectorComponents::Grid { u, v } => {
                let grid = |matrix: &crate::data_config::MatrixRef| {
                    let mut extent = crate::chart::FitExtent::EMPTY;
                    for column in &matrix.columns {
                        extent.union(&self.resident_extent(column)?);
                    }
                    Ok::<_, FiggyError>(extent)
                };
                fitted.fit_scale(bounds(grid(u)?), bounds(grid(v)?), target)
            }
            // #551: a variant this renderer does not know; covered by
            // `VectorComponents::ALL`.
            _ => return Err(refuse(series, crate::RuleKind::VectorFitNotVector)),
        };
        if !fits {
            return Err(refuse(series, crate::RuleKind::VectorFitExtent));
        }
        if let DataRenderType::Vector(VectorSeries { style, .. }) = &mut series.render_type {
            *style = fitted;
        }
        Ok(())
    }

    /// Fit every auto-scaled vector series in `series` to the spacing of
    /// its arrows (#357): each vector series with
    /// `VectorStyle::auto_scale` on and a `VectorScale::Pixels` scale gets
    /// the scale [`Self::fit_vector_scale`] writes for the target
    /// `VectorStyle::auto_scale_target_px` chooses from its arrow count
    /// (its `u` columns' registered length) and `config`'s data area, and
    /// turns `auto_scale` off: the flag asks for one fit, and the first fit
    /// consumes it, so the stored scale stays through later fits. Only
    /// those values change; the arrows draw at the written scale, so the
    /// SSOT always says how long they are. A `Data` scale is an explicit
    /// unit choice and stays, as does a series whose components are all
    /// zero (it keeps the flag: it had nothing to fit) or a config whose
    /// layout is infeasible. [`Self::register_chart`],
    /// [`Self::fit_ranges`] and [`Self::commit_auto_fit_all`] run it.
    ///
    /// Refused, leaving every series unchanged: a component column that is
    /// not registered (`UnknownColumn`) or streamed (`ColumnNotResident`,
    /// rule 8).
    pub fn fit_vector_scales(
        &self,
        config: &crate::Config,
        series: &mut [SeriesConfig],
    ) -> Result<()> {
        let result = self
            .fit_vector_scales_unreported(config, series)
            .map(|_| ());
        self.reported(result)
    }

    /// [`Self::fit_vector_scales`], reporting whether a scale changed.
    fn fit_vector_scales_unreported(
        &self,
        config: &crate::Config,
        series: &mut [SeriesConfig],
    ) -> Result<bool> {
        // Every refusal comes before the first write.
        for item in series.iter() {
            if let Some(components) = auto_scaled_components(item) {
                self.vector_arrow_count(components)?;
            }
        }
        let Ok(area) = config.data_area() else {
            return Ok(false);
        };
        let (width, height) = (f64::from(area.0.width), f64::from(area.0.height));
        let mut changed = false;
        for item in series.iter_mut() {
            let Some(components) = auto_scaled_components(item) else {
                continue;
            };
            let arrows = self.vector_arrow_count(components)?;
            let DataRenderType::Vector(VectorSeries { style, .. }) = &item.render_type else {
                continue;
            };
            let Some(target) = style.auto_scale_target_px(arrows, width, height) else {
                continue;
            };
            match self.fit_vector_scale_unreported(config, item, target) {
                Ok(()) => {}
                // A field of zero vectors has no scale to fit.
                Err(FiggyError::InvalidSeriesConfig {
                    kind: crate::RuleKind::VectorFitExtent,
                    ..
                }) => continue,
                Err(error) => return Err(error),
            }
            // The fit wrote the scale and turned `auto_scale` off: the
            // flag is consumed (#357).
            changed = true;
        }
        Ok(changed)
    }

    /// The number of arrows `components` draw: the registered length of
    /// the `u` column, or of every column of a `u` grid.
    fn vector_arrow_count(
        &self,
        components: &crate::data_config::VectorComponents,
    ) -> Result<usize> {
        let len = |id: &str| {
            if self.streaming_sources.contains_key(id) {
                return Err(FiggyError::ColumnNotResident { id: id.to_owned() });
            }
            self.pool
                .slot(id)
                .map(|slot| slot.len_values)
                .ok_or_else(|| FiggyError::UnknownColumn { id: id.to_owned() })
        };
        match components {
            crate::data_config::VectorComponents::Points { u, .. } => len(u),
            crate::data_config::VectorComponents::Grid { u, .. } => u
                .columns
                .iter()
                .try_fold(0usize, |sum, id| Ok(sum + len(id)?)),
            // #551: a variant this renderer does not know; covered by
            // `VectorComponents::ALL`. No arrows.
            _ => Ok(0),
        }
    }

    /// A resident column's cached statistics as a fit extent: a streamed
    /// source is `ColumnNotResident` (rule 8) and an unknown id
    /// `UnknownColumn`. Nothing is read back.
    fn resident_extent(&self, id: &str) -> Result<crate::chart::FitExtent> {
        if self.streaming_sources.contains_key(id) {
            return Err(FiggyError::ColumnNotResident { id: id.to_owned() });
        }
        crate::chart::Chart::slot_extent(&self.pool, id)
    }
}

/// Narrows each energy-level series' stroke share of its column slots so
/// its level labels fit before the next column's strokes (#357), over the
/// panel `config` draws the series in: a display parameter chosen once by
/// the fit and written to the SSOT (`style.level.slot_fraction`). A second
/// fit over the same document keeps the value. A series whose records or
/// panel cannot be placed keeps its own.
/// Without the `energy_levels` feature there are no levels to fit: the
/// model refuses such a series (#620).
#[cfg(not(feature = "energy_levels"))]
fn fit_level_slots(_config: &crate::Config, _series: &mut [SeriesConfig]) {}

#[cfg(feature = "energy_levels")]
fn fit_level_slots(config: &crate::Config, series: &mut [SeriesConfig]) {
    if !series
        .iter()
        .any(|item| item.render_type.energy_levels().is_some())
    {
        return;
    }
    let Ok(expansion) = config.expand() else {
        return;
    };
    for index in 0..series.len() {
        let fitted = {
            let item = &series[index];
            let Some(levels) = item.render_type.energy_levels() else {
                continue;
            };
            let Some(records) = crate::renderer::energy_level_records(levels, series) else {
                continue;
            };
            let layer = config.layer_of_series(&item.series_id);
            let Some(panel) = expansion.panels.iter().find(|panel| panel.layer == layer) else {
                continue;
            };
            let panel = &panel.config;
            let space = crate::annotation::pixel_space_for_config(panel);
            let placement = model::internal::energy_levels::LevelPlacement {
                space: &space,
                categories: panel.bottom_x.categories.as_deref().unwrap_or(&[]),
                view: levels.show,
                colorbar: panel.colorbar.as_ref(),
                picked: None,
            };
            let policy = crate::text_render::FontPolicy::for_style(&panel.draw_style);
            let measure = crate::text_render::CpuTextMeasure::with_policy(policy);
            placement.fitted_slot_fraction(records, &levels.style, &measure)
        };
        if let DataRenderType::EnergyLevels(levels) = &mut series[index].render_type {
            levels.style.level.slot_fraction = fitted;
        }
    }
}

/// The components of an auto-scaled vector series with a pixel scale, the
/// series [`Renderer::fit_vector_scales`] fits (#357).
fn auto_scaled_components(series: &SeriesConfig) -> Option<&crate::data_config::VectorComponents> {
    match &series.render_type {
        DataRenderType::Vector(VectorSeries {
            components, style, ..
        }) if style.auto_scale
            && matches!(style.scale, crate::data_config::VectorScale::Pixels { .. }) =>
        {
            Some(components)
        }
        _ => None,
    }
}

/// The point size map a series' markers draw with: an XY or ternary
/// scatter's `point_size_map`.
fn point_size_map_mut(series: &mut SeriesConfig) -> Option<&mut crate::data_config::PointSizeMap> {
    match &mut series.render_type {
        DataRenderType::Xy(crate::data_config::XySeries {
            scatter: Some(scatter),
            ..
        })
        | DataRenderType::Ternary(TernarySeries {
            scatter: Some(scatter),
            ..
        }) => scatter.point_size_map.as_mut(),
        _ => None,
    }
}

/// Refuse a candidate whose overlays or subplots, at any depth, name a
/// series `series` does not declare: the model allows such ids while a
/// document is edited, but a fit of them would silently fit nothing.
fn require_layer_series(config: &crate::Config, series: &[SeriesConfig]) -> Result<()> {
    let unknown = |ids: &[String]| {
        ids.iter()
            .find(|id| !series.iter().any(|item| item.series_id == **id))
            .map(|id| FiggyError::InvalidSeriesConfig {
                series_id: id.clone(),
                kind: crate::RuleKind::LayerSeriesUnknown,
            })
    };
    for overlay in &config.overlays {
        if let Some(error) = unknown(&overlay.series) {
            return Err(error);
        }
    }
    for subplot in &config.subplots {
        if let Some(error) = unknown(&subplot.series) {
            return Err(error);
        }
        require_layer_series(&subplot.config, series)?;
    }
    Ok(())
}

/// Put every X axis of `original` back into `fitted`: the parent's and each
/// subplot's `bottom_x` and `top_x`, and each overlay's `x_axis`. Both
/// configurations have the same layers, since a fit changes ranges only.
fn keep_x_axes(fitted: &mut crate::Config, original: &crate::Config) {
    fitted.bottom_x = original.bottom_x.clone();
    fitted.top_x = original.top_x.clone();
    for (overlay, kept) in fitted.overlays.iter_mut().zip(&original.overlays) {
        overlay.x_axis = kept.x_axis.clone();
    }
    for (subplot, kept) in fitted.subplots.iter_mut().zip(&original.subplots) {
        keep_x_axes(&mut subplot.config, &kept.config);
    }
}

/// One axis as a link group: every axis a scoped fit (#334) cannot move
/// without the others. A chart's X or Y is the root of its subplot link
/// chain (`Config::subplot_link_root`); an overlay's own axis is its own;
/// an overlay's linked axis is its chart's; the z axis (`right_y` of a 3D
/// chart) is its cell's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FitAxisIdentity {
    ChartX(crate::CellRef),
    ChartY(crate::CellRef),
    Z(crate::CellRef),
    OverlayX(crate::LayerRef),
    OverlayY(crate::LayerRef),
}

/// The panel `layer` draws in: the parent chart, or a subplot cell (its
/// overlays included), as `Config::series_fit_roles` groups them.
fn fit_cell(layer: crate::LayerRef) -> crate::CellRef {
    match layer {
        crate::LayerRef::Subplot(index) | crate::LayerRef::SubplotOverlay(index, _) => {
            crate::CellRef::Subplot(index)
        }
        crate::LayerRef::Base | crate::LayerRef::Overlay(_) | crate::LayerRef::Annotations => {
            crate::CellRef::Parent
        }
        // #551: a variant this renderer does not know; covered by
        // `LayerRef::ALL`. `fit_layer_exists`
        // refuses it before a fit reads its cell.
        _ => crate::CellRef::Parent,
    }
}

/// The link group of `axis` of `layer` in `config` ([`FitAxisIdentity`]).
fn fit_axis_identity(
    config: &crate::Config,
    layer: crate::LayerRef,
    axis: crate::FitAxis,
) -> FitAxisIdentity {
    let cell = fit_cell(layer);
    let root = |x: bool| match cell {
        crate::CellRef::Parent => crate::CellRef::Parent,
        crate::CellRef::Subplot(index) => config.subplot_link_root(index, x),
        // #551: a variant this renderer does not know; covered by
        // `CellRef::ALL`.
        _ => crate::CellRef::Parent,
    };
    let overlay = config.overlay_of_layer(layer);
    match axis {
        crate::FitAxis::X if overlay.is_some_and(|overlay| !overlay.link_x) => {
            FitAxisIdentity::OverlayX(layer)
        }
        crate::FitAxis::X => FitAxisIdentity::ChartX(root(true)),
        crate::FitAxis::Y if overlay.is_some_and(|overlay| !overlay.link_y) => {
            FitAxisIdentity::OverlayY(layer)
        }
        crate::FitAxis::Y => FitAxisIdentity::ChartY(root(false)),
        crate::FitAxis::Z => FitAxisIdentity::Z(cell),
    }
}

/// Whether `config` has `layer`: the base and annotation layers always,
/// an overlay or subplot only inside its list.
fn fit_layer_exists(config: &crate::Config, layer: crate::LayerRef) -> bool {
    match layer {
        crate::LayerRef::Base | crate::LayerRef::Annotations => true,
        crate::LayerRef::Overlay(index) => index < config.overlays.len(),
        crate::LayerRef::Subplot(index) => index < config.subplots.len(),
        crate::LayerRef::SubplotOverlay(index, overlay) => config
            .subplots
            .get(index)
            .is_some_and(|subplot| overlay < subplot.config.overlays.len()),
        // #551: a variant this renderer does not know; covered by
        // `LayerRef::ALL`. Nothing is fitted.
        _ => false,
    }
}

/// Put every axis of `original` whose link group `moved` does not accept
/// back into `fitted`: the parent's, each overlay's and each subplot's and
/// its overlays'. Both configurations have the same layers, since a fit
/// changes ranges only.
fn keep_unmoved_axes(
    fitted: &mut crate::Config,
    original: &crate::Config,
    moved: impl Fn(FitAxisIdentity) -> bool,
) {
    let parent = crate::CellRef::Parent;
    keep_unmoved_chart_axes(
        fitted,
        original,
        [
            FitAxisIdentity::ChartX(parent),
            FitAxisIdentity::ChartY(parent),
            FitAxisIdentity::Z(parent),
        ],
        crate::LayerRef::Overlay,
        &moved,
    );
    for (index, (subplot, kept)) in fitted
        .subplots
        .iter_mut()
        .zip(&original.subplots)
        .enumerate()
    {
        keep_unmoved_chart_axes(
            &mut subplot.config,
            &kept.config,
            [
                FitAxisIdentity::ChartX(original.subplot_link_root(index, true)),
                FitAxisIdentity::ChartY(original.subplot_link_root(index, false)),
                FitAxisIdentity::Z(crate::CellRef::Subplot(index)),
            ],
            |overlay| crate::LayerRef::SubplotOverlay(index, overlay),
            &moved,
        );
    }
}

/// [`keep_unmoved_axes`] for one chart, whose X, Y and z axes are
/// `[x, y, z]` and whose overlay `n` is `overlay(n)`. `right_y` is the z
/// axis on a 3D chart and the Y axis' partner otherwise; the parallel axes
/// are Y.
fn keep_unmoved_chart_axes(
    fitted: &mut crate::Config,
    original: &crate::Config,
    [x, y, z]: [FitAxisIdentity; 3],
    overlay: impl Fn(usize) -> crate::LayerRef,
    moved: &impl Fn(FitAxisIdentity) -> bool,
) {
    if !moved(x) {
        fitted.bottom_x = original.bottom_x.clone();
        fitted.top_x = original.top_x.clone();
    }
    if !moved(y) {
        fitted.left_y = original.left_y.clone();
        if let (Some(parallel), Some(kept)) = (fitted.parallel_mut(), original.parallel()) {
            for (axis, kept) in parallel.axes.iter_mut().zip(&kept.axes) {
                axis.min = kept.min;
                axis.max = kept.max;
            }
        }
    }
    let right = if original.view_3d().is_some() { z } else { y };
    if !moved(right) {
        fitted.right_y = original.right_y.clone();
    }
    for (index, (layer, kept)) in fitted
        .overlays
        .iter_mut()
        .zip(&original.overlays)
        .enumerate()
    {
        if !moved(FitAxisIdentity::OverlayX(overlay(index))) {
            layer.x_axis = kept.x_axis.clone();
        }
        if !moved(FitAxisIdentity::OverlayY(overlay(index))) {
            layer.y_axis = kept.y_axis.clone();
        }
    }
}

// ───── Range link exits (#357) ─────
//
// The layout chooses the exit of every range link that has none
// (`RangeLink::exit_fraction` is `None`) and writes it into the document: a
// display parameter chosen once from the two bars as they are drawn (rule
// 1), toward the predecessor's end. The bars' ends are gathered on the GPU
// from the column pool by the extent engine (`gpu_extent::begin_link_ends`)
// and read back once; the CPU keeps no row values (rule 2). There is no cap
// on links (rule 10): a layout with more links than one gather holds runs
// several gathers in turn. An exit that is `Some` is never rewritten.

/// The links of `series` without an exit, as `(series index, link index)`
/// in series and link order: the order a gather's records follow.
fn unset_link_exits(series: &[SeriesConfig]) -> impl Iterator<Item = (usize, usize)> + '_ {
    series.iter().enumerate().flat_map(|(k, item)| {
        item.render_type
            .range_links()
            .filter(|_| cfg!(feature = "bar"))
            .into_iter()
            .flat_map(move |links| {
                links
                    .links
                    .iter()
                    .enumerate()
                    .filter(|(_, link)| link.exit_fraction.is_none())
                    .map(move |(j, _)| (k, j))
            })
    })
}

/// A range link exit fit's GPU failure as the renderer's error.
fn link_exit_error(error: crate::gpu_extent::GpuExtentError) -> FiggyError {
    use crate::gpu_extent::GpuExtentError as E;
    match error {
        E::ColumnNotResident { id } => FiggyError::ColumnNotResident { id },
        E::UnknownColumn { id, .. } => FiggyError::UnknownColumn { id },
        E::Internal { invariant } => FiggyError::Internal { invariant },
        other => FiggyError::GpuValidation {
            resource: "range link exit fit",
            reason: other.to_string(),
        },
    }
}

/// A layout's range link exit fit in flight (#357):
/// [`Renderer::begin_link_exit_fit`] submits the gather of the bars' drawn
/// ends of up to one gather's worth of links without an exit;
/// [`Self::resolve`] waits for it without borrowing the renderer, and
/// [`ResolvedLinkExitFit::write`] writes the exits.
pub struct LinkExitFitTicket {
    ends: crate::gpu_extent::GpuLinkEndsTicket,
    skip: u64,
}

/// A range link exit fit whose gather has completed (#357).
pub struct ResolvedLinkExitFit {
    ends: crate::gpu_extent::GpuLinkEndsTicket,
    skip: u64,
}

/// What [`ResolvedLinkExitFit::write`] wrote (#357).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct LinkExitWrite {
    /// The links whose exit was written.
    pub written: u64,
    /// The gathered links left without one: a row past the bars, a bar
    /// that draws nothing, or a link edited since the gather.
    pub unset: u64,
}

impl LinkExitFitTicket {
    /// The number of links the gather reads.
    pub fn links(&self) -> u32 {
        self.ends.count()
    }

    /// Wait for the gather: the bundle's poll thread completes the wait on
    /// native (see [`crate::RendererDevice::new`]).
    pub async fn resolve(
        mut self,
    ) -> std::result::Result<ResolvedLinkExitFit, crate::gpu_extent::GpuExtentError> {
        self.ends.wait().await?;
        Ok(ResolvedLinkExitFit {
            ends: self.ends,
            skip: self.skip,
        })
    }

    /// [`Self::resolve`], polling the device on this thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn resolve_blocking(
        mut self,
    ) -> std::result::Result<ResolvedLinkExitFit, crate::gpu_extent::GpuExtentError> {
        self.ends.wait_blocking()?;
        Ok(ResolvedLinkExitFit {
            ends: self.ends,
            skip: self.skip,
        })
    }

    /// The fit once the gather has completed, or the ticket back, without
    /// blocking.
    pub fn try_resolve(
        mut self,
    ) -> std::result::Result<
        crate::TryResolve<ResolvedLinkExitFit, Self>,
        crate::gpu_extent::GpuExtentError,
    > {
        if !self.ends.poll_ready()? {
            return Ok(crate::TryResolve::Pending(self));
        }
        Ok(crate::TryResolve::Ready(ResolvedLinkExitFit {
            ends: self.ends,
            skip: self.skip,
        }))
    }
}

/// The drawn geometry one range link series' exits are chosen in: its
/// bars' value axis in the panel that draws them, in document logical
/// pixels.
struct LinkExitSpace {
    axis: model::annotation::AxisSpace,
    plot: crate::layout::RectF,
    horizontal: bool,
}

impl LinkExitSpace {
    fn of(panels: &[Config], config: &Config, bars: &str) -> Self {
        let index = super::series_panel_index(config, panels.len(), bars);
        let panel = &panels[index];
        let space = crate::annotation::pixel_space_for_config(panel);
        let horizontal = panel.effective_bar_groups().direction
            == crate::data_config::CategoryBarDirection::Horizontal;
        Self {
            axis: if horizontal { space.x } else { space.y },
            plot: space.plot,
            horizontal,
        }
    }

    /// Where `value` is drawn along the value axis, in logical pixels.
    fn along(&self, value: f64) -> Option<f32> {
        let t = self.axis.fraction(value)? as f32;
        let p = self.plot;
        Some(if self.horizontal {
            p.x + t * p.width
        } else {
            p.y + p.height - t * p.height
        })
    }
}

/// The series a link exit fit writes into: read throughout, edited only
/// where an exit is written.
pub(in crate::renderer) trait LinkExitSeries {
    fn read(&self) -> &[SeriesConfig];
    fn edit(&mut self, index: usize) -> &mut SeriesConfig;
}

impl LinkExitSeries for [SeriesConfig] {
    fn read(&self) -> &[SeriesConfig] {
        self
    }

    fn edit(&mut self, index: usize) -> &mut SeriesConfig {
        &mut self[index]
    }
}

impl LinkExitSeries for std::borrow::Cow<'_, [SeriesConfig]> {
    fn read(&self) -> &[SeriesConfig] {
        self
    }

    fn edit(&mut self, index: usize) -> &mut SeriesConfig {
        &mut self.to_mut()[index]
    }
}

impl ResolvedLinkExitFit {
    /// Write the exit the layout chooses
    /// ([`crate::data_config::RangeLinkSeries::chosen_exit_offset`]) into
    /// every gathered link of `series` that still has none, from its bars'
    /// ends as `config` draws them. `config` and `series` are the ones the
    /// gather was begun with, or the same document laid out again: a link
    /// whose rows changed since, or that has an exit now, is left as it is.
    pub fn write(self, config: &Config, series: &mut [SeriesConfig]) -> Result<LinkExitWrite> {
        self.write_into(config, series)
    }

    /// [`Self::write`] into `series`, which is edited only where an exit is
    /// written: a borrowed list is copied on its first write.
    pub(in crate::renderer) fn write_into<S: LinkExitSeries + ?Sized>(
        self,
        config: &Config,
        series: &mut S,
    ) -> Result<LinkExitWrite> {
        let panels = super::expand_for_render(config)?;
        let mut out = LinkExitWrite::default();
        // The links the gather holds, in its record order: the unset links
        // after the first `skip`, found again as the records are read.
        let mut position = (0usize, 0usize);
        let mut skip = self.skip;
        let mut space: Option<(usize, LinkExitSpace)> = None;
        let next_unset = |series: &[SeriesConfig], (mut k, mut j): (usize, usize)| loop {
            let item = series.get(k)?;
            match item.render_type.range_links() {
                Some(links) if j < links.links.len() => {
                    if links.links[j].exit_fraction.is_none() {
                        return Some((k, j));
                    }
                    j += 1;
                }
                _ => {
                    k += 1;
                    j = 0;
                }
            }
        };
        let mut read = |pred: u32, succ: u32, ends: Option<crate::gpu_extent::LinkEnds>| {
            let found = loop {
                let Some(found) = next_unset(series.read(), position) else {
                    break None;
                };
                position = (found.0, found.1 + 1);
                if skip == 0 {
                    break Some(found);
                }
                skip -= 1;
            };
            let Some((k, j)) = found else {
                out.unset += 1;
                return;
            };
            let Some(links) = series.read()[k].render_type.range_links() else {
                return;
            };
            let link = links.links[j];
            let geometry = match &space {
                Some((cached, geometry)) if *cached == k => geometry,
                _ => {
                    &space
                        .insert((k, LinkExitSpace::of(&panels, config, &links.bars)))
                        .1
                }
            };
            let px = |ends: [f64; 2]| Some([geometry.along(ends[0])?, geometry.along(ends[1])?]);
            let offset = (link.from == pred && link.to == succ)
                .then_some(ends)
                .flatten()
                .and_then(|ends| Some((px(ends.pred)?, px(ends.succ)?)))
                .and_then(|(a, b)| links.chosen_exit_offset(a, b));
            let writes = offset.is_some() && series.read()[k].render_type.range_links().is_some();
            match (offset, writes) {
                (Some(offset), true) => {
                    if let Some(links) = series.edit(k).render_type.range_links_mut() {
                        links.links[j].exit_fraction = Some(offset);
                    }
                    out.written += 1;
                }
                _ => out.unset += 1,
            }
        };
        self.ends.read(&mut read).map_err(link_exit_error)?;
        Ok(out)
    }
}

impl Renderer {
    /// Begin the layout's range link exit fit over `series` (#357): the
    /// gather of the drawn ends of the bars of the links
    /// without an exit, after the first `skip` of them, up to as many as
    /// one gather holds on this device. `None` when no link is left. The
    /// extent engine is created here when it is missing.
    ///
    /// Refused, changing nothing: a bars column that is not registered
    /// (`UnknownColumn`) or is streamed (`ColumnNotResident`, rule 8).
    pub fn begin_link_exit_fit(
        &self,
        series: &[SeriesConfig],
        skip: u64,
    ) -> Result<Option<LinkExitFitTicket>> {
        let result = self.begin_link_exit_fit_unreported(series, skip);
        self.reported(result)
    }

    pub(in crate::renderer) fn begin_link_exit_fit_unreported(
        &self,
        series: &[SeriesConfig],
        skip: u64,
    ) -> Result<Option<LinkExitFitTicket>> {
        let total = unset_link_exits(series).count() as u64;
        if skip >= total {
            return Ok(None);
        }
        // A renderer whose extent engine is not prepared gathers with an
        // engine made for this fit: its pipelines are created on any
        // platform without waiting (a browser compiles them at their first
        // submit), and the ticket does not borrow it.
        let made;
        let engine = match self.errorbar_extent_engine.as_ref() {
            Some(engine) => engine,
            None => {
                made = crate::gpu_extent::GpuErrorbarExtentEngine::new_tracked(
                    &self.device,
                    self.pipeline_cache.as_ref(),
                    Arc::clone(&self.gpu_ledger),
                )
                .with_health(self.health.clone());
                &made
            }
        };
        let capacity = crate::gpu_extent::GpuErrorbarExtentEngine::link_ends_capacity(&self.device);
        let count = (total - skip).min(u64::from(capacity));
        // Each link series' bars columns, resolved and checked before
        // anything is submitted.
        let bars_columns = |k: usize| -> Result<([u32; 2], u32)> {
            let links = series[k]
                .render_type
                .range_links()
                .ok_or(FiggyError::Internal {
                    invariant: "an unset link exit belongs to a link series",
                })?;
            let bars = series
                .iter()
                .find(|s| s.series_id == links.bars && s.render_type.range_bars().is_some())
                .ok_or_else(|| FiggyError::InvalidSeriesConfig {
                    series_id: series[k].series_id.clone(),
                    kind: crate::RuleKind::RangeLinkBars,
                })?;
            let ranges = bars.render_type.range_bars().ok_or(FiggyError::Internal {
                invariant: "a link's bars are range bars",
            })?;
            for id in [ranges.start.as_str(), bars.y_column.as_str()] {
                if self.streaming_sources.contains_key(id) {
                    return Err(FiggyError::ColumnNotResident { id: id.to_owned() });
                }
            }
            let start = current_extent_handle(&self.pool, "range start", &ranges.start)
                .map_err(link_exit_error)?;
            let end = current_extent_handle(&self.pool, "range end", &bars.y_column)
                .map_err(link_exit_error)?;
            crate::gpu_extent::link_end_columns(self.pool.buffer(), &start, &end)
                .map_err(link_exit_error)
        };
        let mut checked = None;
        for (k, _) in unset_link_exits(series) {
            if checked != Some(k) {
                bars_columns(k)?;
                checked = Some(k);
            }
        }
        let mut cache: Option<(usize, ([u32; 2], u32))> = None;
        let records = unset_link_exits(series)
            .skip(skip as usize)
            .take(count as usize)
            .map(|(k, j)| {
                let (columns, len) = match cache {
                    Some((cached, columns)) if cached == k => columns,
                    _ => {
                        // Checked above: every bars series resolves.
                        let columns = bars_columns(k).unwrap_or(([0, 0], 0));
                        cache = Some((k, columns));
                        columns
                    }
                };
                let link = series[k]
                    .render_type
                    .range_links()
                    .and_then(|links| links.links.get(j))
                    .copied()
                    .unwrap_or_else(|| crate::data_config::RangeLink::new(u32::MAX, u32::MAX));
                let row = |row: u32| {
                    if row < len {
                        row
                    } else {
                        crate::gpu_extent::LinkEndsRecord::NO_ROW
                    }
                };
                // The rows the CPU reads back are the link's own; a row
                // past the bars reads nothing on the GPU.
                let (pred, succ) = if link.from < len && link.to < len {
                    (link.from, link.to)
                } else {
                    (row(link.from), row(link.to))
                };
                crate::gpu_extent::LinkEndsRecord {
                    pred,
                    succ,
                    start: columns[0],
                    end: columns[1],
                }
            });
        let ends = engine
            .begin_link_ends(
                &self.device,
                &self.queue,
                self.pool.buffer(),
                records,
                count as u32,
            )
            .map_err(link_exit_error)?;
        self.check_device()?;
        Ok(Some(LinkExitFitTicket { ends, skip }))
    }

    /// The layout's range link exit fit over `config` and `series`, waiting
    /// for each gather on this thread (#357): every link of `series` whose
    /// exit is `None` gets the exit the layout chooses
    /// ([`crate::data_config::RangeLinkSeries::chosen_exit_offset`]) from
    /// its bars as `config` draws them; an exit that is `Some` is kept,
    /// whoever wrote it. A link whose rows are past its bars, or whose bar
    /// draws nothing, keeps `None`. Returns whether an exit was written.
    /// [`Self::register_chart`] (a `Fitted` chart's first fit),
    /// [`Self::fit_ranges`] and [`Self::commit_auto_fit_all`] run it; a host
    /// that lays a chart out with [`crate::chart::Chart::fit_layout`] calls
    /// it afterwards (the chart object holds no series). The cost grows
    /// with the links: one gather of 48 bytes each, read back once.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn fit_link_exits(&self, config: &Config, series: &mut [SeriesConfig]) -> Result<bool> {
        let result = self.fit_link_exits_unreported(config, series);
        self.reported(result)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(in crate::renderer) fn fit_link_exits_unreported(
        &self,
        config: &Config,
        series: &mut [SeriesConfig],
    ) -> Result<bool> {
        let mut skip = 0;
        let mut changed = false;
        while let Some(ticket) = self.begin_link_exit_fit_unreported(series, skip)? {
            let resolved = ticket.resolve_blocking().map_err(link_exit_error)?;
            let write = resolved.write(config, series)?;
            skip += write.unset;
            changed |= write.written > 0;
        }
        Ok(changed)
    }

    /// The range link exit fit of registered chart `id` (#357), over its
    /// stored config and series: on native it runs to the end here
    /// (`Self::fit_link_exits`) and the written series are committed as
    /// a series edit; in the browser, which cannot wait, the gather is
    /// submitted here and its exits are written by the frame that finds it
    /// complete ([`Self::service_link_exit_fits`]), which commits them the
    /// same way. A chart without links without an exit is left as it is.
    pub(crate) fn fit_chart_link_exits(&mut self, id: ChartId) -> Result<()> {
        let result = self.fit_chart_link_exits_unreported(id);
        self.reported(result)
    }

    pub(in crate::renderer) fn fit_chart_link_exits_unreported(
        &mut self,
        id: ChartId,
    ) -> Result<()> {
        let state = self
            .chart_states
            .get(&id)
            .ok_or(FiggyError::UnknownChart { id })?;
        if unset_link_exits(&state.series).next().is_none() {
            return Ok(());
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let config = state.config.clone();
            let mut series = state.series.clone();
            if self.fit_link_exits_unreported(&config, &mut series)? {
                self.set_chart_series_unreported(id, series)?;
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.schedule_link_exit_fit(id, 0)?;
        }
        Ok(())
    }

    /// Submit the next gather of chart `id`'s link exit fit, after the
    /// first `skip` links without an exit, and keep it with the chart.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    fn schedule_link_exit_fit(&mut self, id: ChartId, skip: u64) -> Result<()> {
        let state = self
            .chart_states
            .get(&id)
            .ok_or(FiggyError::UnknownChart { id })?;
        let revision = state.revisions.series;
        let ticket = self.begin_link_exit_fit_unreported(&state.series, skip)?;
        let state = self
            .chart_states
            .get_mut(&id)
            .ok_or(FiggyError::UnknownChart { id })?;
        state.link_exit_fit =
            ticket.map(|ticket| super::registry::PendingLinkExitFit { ticket, revision });
        Ok(())
    }

    /// Write the exits of every registered chart's link exit fit whose
    /// gather has completed (#357), without blocking: the frame calls it
    /// before it prepares. A chart whose series changed since the gather
    /// was submitted fits again from its new series. Returns whether a
    /// chart's series changed.
    pub fn service_link_exit_fits(&mut self) -> Result<bool> {
        let result = self.service_link_exit_fits_unreported();
        self.reported(result)
    }

    pub(in crate::renderer) fn service_link_exit_fits_unreported(&mut self) -> Result<bool> {
        let mut changed = false;
        // By index: committing a chart's series leaves the chart order as
        // it is.
        for index in 0..self.chart_order.len() {
            let Some(&id) = self.chart_order.get(index) else {
                break;
            };
            let state = self
                .chart_states
                .get_mut(&id)
                .ok_or(FiggyError::UnknownChart { id })?;
            let Some(pending) = state.link_exit_fit.take() else {
                continue;
            };
            if pending.revision != state.revisions.series {
                // The series changed under the gather: fit them again.
                self.schedule_link_exit_fit(id, 0)?;
                continue;
            }
            let skip = pending.ticket.skip;
            let resolved = match pending.ticket.try_resolve().map_err(link_exit_error)? {
                crate::TryResolve::Ready(resolved) => resolved,
                crate::TryResolve::Pending(ticket) => {
                    if let Some(state) = self.chart_states.get_mut(&id) {
                        state.link_exit_fit = Some(super::registry::PendingLinkExitFit {
                            ticket,
                            revision: pending.revision,
                        });
                    }
                    continue;
                }
            };
            // The series are copied only when an exit is written.
            let mut series = std::borrow::Cow::Borrowed(state.series.as_slice());
            let write = resolved.write_into(&state.config, &mut series)?;
            if write.written > 0 {
                let series = series.into_owned();
                self.set_chart_series_unreported(id, series)?;
                changed = true;
            }
            // The next gather, when the links outnumber one.
            self.schedule_link_exit_fit(id, skip + write.unset)?;
        }
        Ok(changed)
    }
}

// ───── The radius labels' ray over polar bars (#417) ─────
//
// The layout chooses the ray of every polar cell (the chart, each subplot)
// whose `radial_label_angle_degrees` or `radius_labels_skipped` is `None`
// and that draws category bars, and writes the two into the document: a
// display parameter chosen once from the bars as they are drawn (rule 1).
// Each row's drawn stack is gathered on the GPU from the column pool by the
// extent engine (`gpu_extent::begin_polar_bar_rows`) and read back once by
// `chrome::choose_radial_label_ray`; the CPU keeps no row values (rule 2).
// A stored angle or count is never rewritten.

/// The polar cells of `config` (0 the chart, `1 + i` subplot `i`).
fn radial_label_cells(config: &Config) -> usize {
    1 + config.subplots.len()
}

/// The config cell `cell` of `config` draws with, as its chrome measures
/// it: the chart itself, or a subplot with its links and text scale.
fn radial_label_cell_config(config: &Config, cell: usize) -> Option<std::borrow::Cow<'_, Config>> {
    match cell {
        0 => Some(std::borrow::Cow::Borrowed(config)),
        _ => config.subplot_config(cell - 1).map(std::borrow::Cow::Owned),
    }
}

/// The base layer of cell `cell`: the layer its category bars belong to.
fn radial_label_cell_layer(cell: usize) -> crate::LayerRef {
    match cell {
        0 => crate::LayerRef::Base,
        _ => crate::LayerRef::Subplot(cell - 1),
    }
}

/// The polar options of cell `cell`, to write.
fn radial_label_cell_polar(config: &mut Config, cell: usize) -> Option<&mut crate::PolarOptions> {
    match cell {
        0 => config.polar_mut(),
        _ => config.subplots.get_mut(cell - 1)?.config.polar_mut(),
    }
}

/// Whether cell `cell` of `config` is a polar chart whose ray or skip
/// count the layout still chooses, with category bars in `series`.
fn radial_label_unset(config: &Config, series: &[SeriesConfig], cell: usize) -> bool {
    let polar = match cell {
        0 => config.polar(),
        _ => config.subplots.get(cell - 1).and_then(|s| s.config.polar()),
    };
    let Some(polar) = polar else {
        return false;
    };
    if !cfg!(feature = "bar") {
        return false;
    }
    if polar.radial_label_angle_degrees.is_some() && polar.radius_labels_skipped.is_some() {
        return false;
    }
    let layer = radial_label_cell_layer(cell);
    series.iter().any(|item| {
        item.render_type.category_bars().is_some()
            && config.layer_of_series(&item.series_id) == layer
    })
}

/// A radius label fit's GPU failure as the renderer's error.
fn radial_label_error(error: crate::gpu_extent::GpuExtentError) -> FiggyError {
    use crate::gpu_extent::GpuExtentError as E;
    match error {
        E::ColumnNotResident { id } => FiggyError::ColumnNotResident { id },
        E::UnknownColumn { id, .. } => FiggyError::UnknownColumn { id },
        E::Internal { invariant } => FiggyError::Internal { invariant },
        other => FiggyError::GpuValidation {
            resource: "radius label fit",
            reason: other.to_string(),
        },
    }
}

/// One polar cell's radius label fit in flight (#417):
/// [`Renderer::begin_radial_label_fit`] submits the gather of its bars'
/// drawn rows; [`Self::resolve`] waits for it without borrowing the
/// renderer, and [`ResolvedRadialLabelFit::write`] writes the ray.
pub struct RadialLabelFitTicket {
    rows: crate::gpu_extent::GpuPolarBarRowsTicket,
    cell: usize,
    width_ratio: f32,
}

/// A radius label fit whose gather has completed (#417).
pub struct ResolvedRadialLabelFit {
    rows: crate::gpu_extent::GpuPolarBarRowsTicket,
    cell: usize,
    width_ratio: f32,
}

impl RadialLabelFitTicket {
    /// The cell it fits: 0 the chart, `1 + i` subplot `i`.
    pub fn cell(&self) -> usize {
        self.cell
    }

    fn resolved(self) -> ResolvedRadialLabelFit {
        ResolvedRadialLabelFit {
            rows: self.rows,
            cell: self.cell,
            width_ratio: self.width_ratio,
        }
    }

    /// Wait for the gather: the bundle's poll thread completes the wait on
    /// native (see [`crate::RendererDevice::new`]).
    pub async fn resolve(
        mut self,
    ) -> std::result::Result<ResolvedRadialLabelFit, crate::gpu_extent::GpuExtentError> {
        self.rows.wait().await?;
        Ok(self.resolved())
    }

    /// [`Self::resolve`], polling the device on this thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn resolve_blocking(
        mut self,
    ) -> std::result::Result<ResolvedRadialLabelFit, crate::gpu_extent::GpuExtentError> {
        self.rows.wait_blocking()?;
        Ok(self.resolved())
    }

    /// The fit once the gather has completed, or the ticket back, without
    /// blocking.
    pub fn try_resolve(
        mut self,
    ) -> std::result::Result<
        crate::TryResolve<ResolvedRadialLabelFit, Self>,
        crate::gpu_extent::GpuExtentError,
    > {
        if !self.rows.poll_ready()? {
            return Ok(crate::TryResolve::Pending(self));
        }
        Ok(crate::TryResolve::Ready(self.resolved()))
    }
}

impl ResolvedRadialLabelFit {
    /// Write the ray and the skipped count
    /// ([`crate::chrome::choose_radial_label_ray`]) into the fitted cell of
    /// `config` where they are still `None`, from its bars' rows as the
    /// gather read them and its labels as its draw style measures them.
    /// Returns whether `config` changed. A cell that has both now, or no
    /// row that draws a wedge, is left as it is.
    pub fn write(self, config: &mut Config) -> Result<bool> {
        let cell = self.cell;
        let width_ratio = self.width_ratio;
        let choice = {
            let Some(drawn) = radial_label_cell_config(config, cell) else {
                return Ok(false);
            };
            let measure = crate::CpuTextMeasure::for_style(&drawn.draw_style);
            self.rows
                .read(|rows| {
                    crate::chrome::choose_radial_label_ray(&drawn, &measure, width_ratio, rows)
                })
                .map_err(radial_label_error)?
        };
        let Some(choice) = choice else {
            return Ok(false);
        };
        let Some(polar) = radial_label_cell_polar(config, cell) else {
            return Ok(false);
        };
        let mut changed = false;
        if polar.radial_label_angle_degrees.is_none() {
            polar.radial_label_angle_degrees = Some(choice.angle_degrees);
            changed = true;
        }
        if polar.radius_labels_skipped.is_none() {
            polar.radius_labels_skipped = Some(choice.skipped);
            changed = true;
        }
        Ok(changed)
    }
}

impl Renderer {
    /// Begin the radius label fit of the first polar cell of `config` at
    /// or after `cell` that still needs one (#417): the gather of the drawn
    /// rows of its category bars in `series`. `None` when no cell is left.
    /// The extent engine is created here when it is missing.
    ///
    /// Refused, changing nothing: a bars column that is not registered
    /// (`UnknownColumn`) or is streamed (`ColumnNotResident`, rule 8).
    pub fn begin_radial_label_fit(
        &self,
        config: &Config,
        series: &[SeriesConfig],
        cell: usize,
    ) -> Result<Option<RadialLabelFitTicket>> {
        let result = self.begin_radial_label_fit_unreported(config, series, cell);
        self.reported(result)
    }

    pub(in crate::renderer) fn begin_radial_label_fit_unreported(
        &self,
        config: &Config,
        series: &[SeriesConfig],
        cell: usize,
    ) -> Result<Option<RadialLabelFitTicket>> {
        let Some(cell) =
            (cell..radial_label_cells(config)).find(|&k| radial_label_unset(config, series, k))
        else {
            return Ok(None);
        };
        let layer = radial_label_cell_layer(cell);
        let groups = config.bar_groups_of(layer);
        let members = || {
            series.iter().filter(move |item| {
                item.render_type.category_bars().is_some()
                    && config.layer_of_series(&item.series_id) == layer
            })
        };
        // Every member's columns, resolved and checked before anything is
        // submitted; a streamed source is refused (rule 8).
        let member = |item: &SeriesConfig| -> Result<crate::gpu_extent::PolarBarMember> {
            let (positions, values) = item.category_bar_columns(groups.direction);
            for id in [positions, values] {
                if self.streaming_sources.contains_key(id) {
                    return Err(FiggyError::ColumnNotResident { id: id.to_owned() });
                }
            }
            let positions = current_extent_handle(&self.pool, "bar positions", positions)
                .map_err(radial_label_error)?;
            let values = current_extent_handle(&self.pool, "bar values", values)
                .map_err(radial_label_error)?;
            crate::gpu_extent::PolarBarMember::new(self.pool.buffer(), &positions, &values)
                .map_err(radial_label_error)
        };
        let mut rows = 0u32;
        for item in members() {
            rows = rows.max(member(item)?.rows());
        }
        if rows == 0 {
            // Nothing is drawn yet: the next fit tries again.
            return self.begin_radial_label_fit_unreported(config, series, cell + 1);
        }
        let fold = match groups.mode {
            // Superimposed wedges reach their own values, as grouped ones.
            crate::data_config::CategoryBarMode::Grouped
            | crate::data_config::CategoryBarMode::Superimposed => {
                crate::gpu_extent::PolarBarFold::Grouped
            }
            crate::data_config::CategoryBarMode::Stacked => {
                crate::gpu_extent::PolarBarFold::Stacked
            }
            crate::data_config::CategoryBarMode::PercentStacked => {
                crate::gpu_extent::PolarBarFold::Percent
            }
            // #551: a variant this renderer does not know; covered by
            // `CategoryBarMode::ALL`. This cell's labels are
            // not fitted; the next cell's are.
            _ => return self.begin_radial_label_fit_unreported(config, series, cell + 1),
        };
        let made;
        let engine = match self.errorbar_extent_engine.as_ref() {
            Some(engine) => engine,
            None => {
                made = crate::gpu_extent::GpuErrorbarExtentEngine::new_tracked(
                    &self.device,
                    self.pipeline_cache.as_ref(),
                    Arc::clone(&self.gpu_ledger),
                )
                .with_health(self.health.clone());
                &made
            }
        };
        // Checked above: every member resolves.
        let checked = members().filter_map(|item| member(item).ok());
        let gathered = engine
            .begin_polar_bar_rows(
                &self.device,
                &self.queue,
                self.pool.buffer(),
                checked,
                fold,
                rows,
            )
            .map_err(radial_label_error)?;
        self.check_device()?;
        Ok(Some(RadialLabelFitTicket {
            rows: gathered,
            cell,
            width_ratio: groups.group_width.clamp(0.0, 1.0),
        }))
    }

    /// The radius label fit of `config` over `series`, waiting for each
    /// gather on this thread (#417): every polar cell that draws category
    /// bars and whose `radial_label_angle_degrees` or
    /// `radius_labels_skipped` is `None` gets the ray and the skip count
    /// the layout chooses ([`crate::chrome::choose_radial_label_ray`]); a
    /// stored value is kept, whoever wrote it. Returns whether `config`
    /// changed. [`Self::register_chart`] (a `Fitted` chart's first fit),
    /// [`Self::fit_ranges`] and [`Self::commit_auto_fit_all`] run it; a
    /// host that lays a chart out with [`crate::chart::Chart::fit_layout`]
    /// calls it afterwards. The cost is one gather of 16 bytes per row and
    /// the choice's walk, which grows with the square of the categories.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn fit_radial_labels(&self, config: &mut Config, series: &[SeriesConfig]) -> Result<bool> {
        let result = self.fit_radial_labels_unreported(config, series);
        self.reported(result)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(in crate::renderer) fn fit_radial_labels_unreported(
        &self,
        config: &mut Config,
        series: &[SeriesConfig],
    ) -> Result<bool> {
        let mut cell = 0;
        let mut changed = false;
        while let Some(ticket) = self.begin_radial_label_fit_unreported(config, series, cell)? {
            cell = ticket.cell() + 1;
            let resolved = ticket.resolve_blocking().map_err(radial_label_error)?;
            changed |= resolved.write(config)?;
        }
        Ok(changed)
    }

    /// The radius label fit of registered chart `id` (#417), over its
    /// stored config and series: on native it runs to the end here
    /// (`Self::fit_radial_labels`) and the written config is committed as a
    /// config edit; in the browser, which cannot wait, the gather is
    /// submitted here and the ray is written by the frame that finds it
    /// complete ([`Self::service_radial_label_fits`]), which commits it the
    /// same way. A chart with nothing to choose is left as it is.
    pub(crate) fn fit_chart_radial_labels(&mut self, id: ChartId) -> Result<()> {
        let result = self.fit_chart_radial_labels_unreported(id);
        self.reported(result)
    }

    pub(in crate::renderer) fn fit_chart_radial_labels_unreported(
        &mut self,
        id: ChartId,
    ) -> Result<()> {
        let state = self
            .chart_states
            .get(&id)
            .ok_or(FiggyError::UnknownChart { id })?;
        if !(0..radial_label_cells(&state.config))
            .any(|cell| radial_label_unset(&state.config, &state.series, cell))
        {
            return Ok(());
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut config = state.config.clone();
            let series = state.series.clone();
            if self.fit_radial_labels_unreported(&mut config, &series)? {
                self.set_chart_config_unreported(id, config)?;
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.schedule_radial_label_fit(id, 0)?;
        }
        Ok(())
    }

    /// Submit the gather of chart `id`'s next radius label fit, from cell
    /// `cell` on, and keep it with the chart.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    fn schedule_radial_label_fit(&mut self, id: ChartId, cell: usize) -> Result<()> {
        let state = self
            .chart_states
            .get(&id)
            .ok_or(FiggyError::UnknownChart { id })?;
        let revision = (state.revisions.config, state.revisions.series);
        let ticket = self.begin_radial_label_fit_unreported(&state.config, &state.series, cell)?;
        let state = self
            .chart_states
            .get_mut(&id)
            .ok_or(FiggyError::UnknownChart { id })?;
        state.radial_label_fit =
            ticket.map(|ticket| super::registry::PendingRadialLabelFit { ticket, revision });
        Ok(())
    }

    /// Write the ray of every registered chart's radius label fit whose
    /// gather has completed (#417), without blocking: the frame calls it
    /// before it prepares. A chart whose config or series changed since the
    /// gather was submitted fits again from its new document. Returns
    /// whether a chart's config changed.
    pub fn service_radial_label_fits(&mut self) -> Result<bool> {
        let result = self.service_radial_label_fits_unreported();
        self.reported(result)
    }

    pub(in crate::renderer) fn service_radial_label_fits_unreported(&mut self) -> Result<bool> {
        let mut changed = false;
        for index in 0..self.chart_order.len() {
            let Some(&id) = self.chart_order.get(index) else {
                break;
            };
            let state = self
                .chart_states
                .get_mut(&id)
                .ok_or(FiggyError::UnknownChart { id })?;
            let Some(pending) = state.radial_label_fit.take() else {
                continue;
            };
            if pending.revision != (state.revisions.config, state.revisions.series) {
                // The document changed under the gather: fit it again.
                self.schedule_radial_label_fit(id, 0)?;
                continue;
            }
            let cell = pending.ticket.cell();
            let resolved = match pending.ticket.try_resolve().map_err(radial_label_error)? {
                crate::TryResolve::Ready(resolved) => resolved,
                crate::TryResolve::Pending(ticket) => {
                    if let Some(state) = self.chart_states.get_mut(&id) {
                        state.radial_label_fit = Some(super::registry::PendingRadialLabelFit {
                            ticket,
                            revision: pending.revision,
                        });
                    }
                    continue;
                }
            };
            let mut config = state.config.clone();
            if resolved.write(&mut config)? {
                self.set_chart_config_unreported(id, config)?;
                changed = true;
            }
            // The next polar cell, when the document has subplots.
            self.schedule_radial_label_fit(id, cell + 1)?;
        }
        Ok(changed)
    }
}

/// Whether `layer` of `config` draws a stacked (not percent) category-bar
/// group in `series`: the group a fit measures on the GPU (#466).
pub(super) fn draws_stacked_bars(
    config: &Config,
    layer: crate::LayerRef,
    series: &[SeriesConfig],
) -> bool {
    cfg!(feature = "bar")
        && config.bar_groups_of(layer).mode == crate::data_config::CategoryBarMode::Stacked
        && series.iter().any(|item| {
            item.render_type.category_bars().is_some()
                && config.layer_of_series(&item.series_id) == layer
        })
}

/// Whether a layer of `config` draws a stacked category-bar group in
/// `series` (#466).
fn draws_any_stacked_bars(config: &Config, series: &[SeriesConfig]) -> bool {
    series.iter().any(|item| {
        item.render_type.category_bars().is_some()
            && draws_stacked_bars(config, config.layer_of_series(&item.series_id), series)
    })
}

/// A stacked category-bar fit's GPU failure as the renderer's error (#466).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn category_stack_error(error: crate::gpu_extent::GpuExtentError) -> FiggyError {
    fit_readback_error("stacked category bar fit", error)
}

/// A synchronous fit's readback failure as the fit's error: a missing or
/// streamed column as the statistics fit reports it, anything else as a
/// GPU failure of `resource`.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn fit_readback_error(
    resource: &'static str,
    error: crate::gpu_extent::GpuExtentError,
) -> FiggyError {
    use crate::gpu_extent::GpuExtentError as E;
    match error {
        E::ColumnNotResident { id } => FiggyError::ColumnNotResident { id },
        E::UnknownColumn { id, .. } => FiggyError::UnknownColumn { id },
        E::Internal { invariant } => FiggyError::Internal { invariant },
        other => FiggyError::GpuValidation {
            resource,
            reason: other.to_string(),
        },
    }
}

/// An error-bar fit's GPU failure as the renderer's error (#1039).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn error_ends_error(error: crate::gpu_extent::GpuExtentError) -> FiggyError {
    fit_readback_error("error bar fit", error)
}

impl Renderer {
    /// Submit the stacked category-bar fit of `layer` of `config` over
    /// `series` with `fit` (#466): one dispatch over the group's
    /// categories that stacks each one as the draw does and reduces the
    /// largest positive and the smallest negative sum, of which only those
    /// two values are read back. `None` when the layer draws no stacked
    /// group (grouped bars and percent stacks dispatch nothing) or its
    /// columns hold no category yet. The group's categories are the rows
    /// every member's value column holds (the draw refuses members of
    /// different lengths). A streamed source is refused with
    /// `ColumnNotResident` (rule 8), before anything is submitted.
    pub(super) fn begin_category_stacks(
        &self,
        fit: &data_render::CategoryStackFit,
        config: &Config,
        layer: crate::LayerRef,
        series: &[SeriesConfig],
    ) -> std::result::Result<
        Option<crate::gpu_extent::GpuCategoryStackTicket>,
        crate::gpu_extent::GpuExtentError,
    > {
        use crate::gpu_extent::GpuExtentError;
        if !draws_stacked_bars(config, layer, series) {
            return Ok(None);
        }
        let direction = config.bar_groups_of(layer).direction;
        let members = || {
            series.iter().filter(move |item| {
                item.render_type.category_bars().is_some()
                    && config.layer_of_series(&item.series_id) == layer
            })
        };
        let handle = |item: &SeriesConfig| {
            let (_, values) = item.category_bar_columns(direction);
            if self.streaming_sources.contains_key(values) {
                return Err(GpuExtentError::ColumnNotResident {
                    id: values.to_owned(),
                });
            }
            current_extent_handle(&self.pool, "stacked bar values", values)
        };
        let mut rows = usize::MAX;
        let mut count = 0usize;
        for item in members() {
            rows = rows.min(handle(item)?.len_values);
            count += 1;
        }
        if count == 0 || rows == 0 {
            return Ok(None);
        }
        // Every lane is checked before anything is submitted.
        for item in members() {
            crate::gpu_extent::category_stack_lane(self.pool.buffer(), &handle(item)?, rows)?;
        }
        let mut params: data_render::CategoryBarParamsGpu = bytemuck::Zeroable::zeroed();
        params.count = u32::try_from(rows).map_err(|_| GpuExtentError::ValueCountTooLarge {
            role: "stacked bar categories",
            len: rows,
        })?;
        params.members = u32::try_from(count).map_err(|_| GpuExtentError::ValueCountTooLarge {
            role: "stacked bar members",
            len: count,
        })?;
        params.mode = data_render::CATEGORY_BAR_MODE_STACKED;
        // Checked above: every member resolves.
        let lanes = members().filter_map(|item| {
            crate::gpu_extent::category_stack_lane(self.pool.buffer(), &handle(item).ok()?, rows)
                .ok()
        });
        let ticket = crate::gpu_extent::begin_category_stacks(
            &self.device,
            &self.queue,
            &self.gpu_ledger,
            &self.health,
            fit,
            self.pool.buffer(),
            &params,
            lanes,
        )?;
        self.check_device().map_err(GpuExtentError::from_figgy)?;
        Ok(Some(ticket))
    }

    /// The actual stacks of the stacked category-bar group of `layer` of
    /// `config` over `series` (#466), `[min, max]`, for a synchronous fit:
    /// on native the fit waits for the readback on this thread; with no
    /// stacked group, or in a browser, which cannot wait, `None` (the
    /// statistics bound of `chart::category_bar_value_extent`; a browser
    /// fits the actual stacks with `begin_auto_fit_all`). The reduction is
    /// the one [`Self::ensure_errorbar_extent_engine`] creates; a fit that
    /// finds it missing creates it for this fit only, as the radius label
    /// fit does its engine.
    pub(super) fn fit_category_stacks(
        &self,
        config: &Config,
        layer: crate::LayerRef,
        series: &[SeriesConfig],
    ) -> Result<Option<[f64; 2]>> {
        if !draws_stacked_bars(config, layer, series) {
            return Ok(None);
        }
        #[cfg(target_arch = "wasm32")]
        {
            Ok(None)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let made;
            let fit = match self.pipelines.category_stack_fit.as_ref() {
                Some(fit) => fit,
                None => {
                    made = data_render::CategoryStackFit::new(
                        &self.device,
                        self.pipeline_cache.as_ref(),
                        &self.pipelines.shaders.bar_shared(),
                    );
                    &made
                }
            };
            let Some(mut ticket) = self
                .begin_category_stacks(fit, config, layer, series)
                .map_err(category_stack_error)?
            else {
                return Ok(None);
            };
            ticket.wait_blocking().map_err(category_stack_error)?;
            ticket.finish().map(Some).map_err(category_stack_error)
        }
    }

    /// The error-bar ends of `item`, a series of `config` that draws error
    /// bars, for a synchronous fit (#1039), `(x, y)`: on native the fit
    /// measures them with the reductions [`Self::begin_auto_fit_all`] runs
    /// (a bar series' ends along its value axis, an XY series' extent with
    /// its error bars) and waits for the readback on this thread; in a
    /// browser, which cannot wait, `None` (the statistics bound of
    /// `chart::error_ends_bound`; a browser measures the ends with
    /// `begin_auto_fit_all`). A fit that finds the extent engine missing
    /// creates it in `made`, once for the whole fit and for this fit only,
    /// as the stacked-bar fit does its reduction. Nothing is kept: the ends
    /// serve this fit.
    pub(super) fn fit_error_ends(
        &self,
        config: &Config,
        item: &SeriesConfig,
        made: &std::cell::OnceCell<crate::gpu_extent::GpuErrorbarExtentEngine>,
    ) -> Result<Option<(crate::chart::FitExtent, crate::chart::FitExtent)>> {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (config, item, made);
            Ok(None)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            use crate::chart::FitExtent;
            let engine = match self.errorbar_extent_engine.as_ref() {
                Some(engine) => engine,
                None => made.get_or_init(|| {
                    crate::gpu_extent::GpuErrorbarExtentEngine::new_tracked(
                        &self.device,
                        self.pipeline_cache.as_ref(),
                        Arc::clone(&self.gpu_ledger),
                    )
                    .with_health(self.health.clone())
                }),
            };
            if let Some((value, lower, upper, direction)) =
                crate::chart::bar_error_fit_columns(config, item)
            {
                let own = begin_errorbar_extent_from_pool(
                    engine,
                    &self.device,
                    &self.queue,
                    &self.pool,
                    value,
                    lower,
                    upper,
                )
                .and_then(|ticket| ticket.resolve_blocking())
                .map_err(error_ends_error)?
                .map_or(FitExtent::EMPTY, fit_extent_of);
                return Ok(Some(match direction {
                    crate::data_config::CategoryBarDirection::Horizontal => (own, FitExtent::EMPTY),
                    _ => (FitExtent::EMPTY, own),
                }));
            }
            if crate::chart::xy_error_fit_columns(item).is_none() {
                return Ok(None);
            }
            let Some(ticket) = begin_series_fit_extent_from_pool(
                engine,
                &self.device,
                &self.queue,
                &self.pool,
                item,
            )
            .map_err(error_ends_error)?
            else {
                return Ok(None);
            };
            Ok(Some(
                match ticket.resolve_blocking().map_err(error_ends_error)? {
                    Some(extent) => (fit_extent_of(extent.x), fit_extent_of(extent.y)),
                    None => (FitExtent::EMPTY, FitExtent::EMPTY),
                },
            ))
        }
    }

    /// Create the stacked category-bar fit's reduction when a fit of
    /// `config` over `series` needs it and it is missing (#466): a fit's
    /// lazy creation, never a draw's.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(in crate::renderer) fn ensure_category_stack_fit_for(
        &mut self,
        config: &Config,
        series: &[SeriesConfig],
    ) {
        if self.pipelines.category_stack_fit.is_none() && draws_any_stacked_bars(config, series) {
            self.pipelines
                .ensure_category_stack_fit(&self.device, self.pipeline_cache.as_ref());
        }
    }

    /// Create the error-bar extent engine when a fit of `config` over
    /// `series` measures error-bar ends and it is missing (#1039): a fit's
    /// lazy creation, kept for later fits, as the stacked-bar reduction is.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(in crate::renderer) fn ensure_errorbar_extent_engine_for(
        &mut self,
        config: &Config,
        series: &[SeriesConfig],
    ) -> Result<()> {
        let draws_errors = series.iter().any(|item| {
            crate::chart::bar_error_fit_columns(config, item).is_some()
                || crate::chart::xy_error_fit_columns(item).is_some()
        });
        if self.errorbar_extent_engine.is_none() && draws_errors {
            self.finish_errorbar_extent_engine_preparation(Ok(()))?;
        }
        Ok(())
    }

    /// Whether a registered chart draws a stacked category-bar group, whose
    /// fit needs the reduction (#466).
    fn any_chart_draws_stacked_bars(&self) -> bool {
        self.chart_states
            .values()
            .any(|state| draws_any_stacked_bars(&state.config, &state.series))
    }
}

/// The layer of the category-bar group `item` is the first member of, in
/// `series` (#466): a group's value-axis extent is one for all its
/// members, read at its first. `None` for any other series.
fn leads_category_bar_group(
    config: &Config,
    series: &[SeriesConfig],
    item: &SeriesConfig,
) -> Option<crate::LayerRef> {
    if !cfg!(feature = "bar") {
        return None;
    }
    item.render_type.category_bars()?;
    let own = config.layer_of_series(&item.series_id);
    let leader = series.iter().find(|other| {
        other.render_type.category_bars().is_some()
            && config.layer_of_series(&other.series_id) == own
    })?;
    std::ptr::eq(leader, item).then_some(own)
}

/// The factors of a `Data`-scaled point vector's tail and tip along its
/// components (#712): the arrow `factor * (u, v)` long, shifted by its
/// pivot so the tail, the middle or the tip sits on the anchor, as the
/// arrow fragment places it (`arrow.wgsl`).
pub(crate) fn vector_arrow_factors(
    factor: f64,
    pivot: crate::data_config::VectorPivot,
) -> (f64, f64) {
    use crate::data_config::VectorPivot;
    match pivot {
        VectorPivot::Tail => (0.0, factor),
        VectorPivot::Middle => (-0.5 * factor, 0.5 * factor),
        VectorPivot::Tip => (-factor, 0.0),
    }
}

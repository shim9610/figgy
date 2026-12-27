//! Reading a series declaration: which primitives it draws, its columns and
//! error references, the pick geometry it implies, and the draw info reported
//! from the column pool.

use super::*;

// Which primitives a render type draws.
//
// Derived from the extractors rather than listed again, following `has_errorbar`
// below. An exhaustive `match` in each predicate would make the compiler stop on
// a new variant — but it would only force the arms to be *written*, not to agree
// with the config lookup. Someone answering `Bar { .. } => true` in `has_scatter`
// while `extract_scatter` correctly says `None` reproduces the original bug
// exactly, past a compiler that saw nothing wrong. Asking the extractor makes the
// two impossible to disagree, and leaves exactly one exhaustive match per
// primitive as the place a new variant has to be decided.
//
// The bug this shape closes: `has_scatter` was
// `!matches!(rt, Line { .. })` — "anything that is not a bare line has points" —
// which answers *yes* for a variant that draws bars or a filled field. Nothing
// panics on that answer, which is what makes it dangerous:
// `ensure_precise_variants_for_items` and `build_series_layers` read this same
// predicate, so they agree, compile the scatter pipeline, and draw a
// `ColumnScatterLayer` for the series. With no scatter config to read,
// `create_style_for_series` at a display scale falls back to
// `PrimitiveStyle::from_color(BLACK)` — a 4 px filled circle — so the new series
// silently gains black dots at every data point instead of crashing.
pub(super) fn has_line(rt: &DataRenderType) -> bool {
    extract_line(rt).is_some()
}

pub(super) fn has_scatter(rt: &DataRenderType) -> bool {
    extract_scatter(rt).is_some()
}

pub(super) fn has_errorbar(rt: &DataRenderType) -> bool {
    extract_err_x(rt).is_some() || extract_err_y(rt).is_some()
}

/// Whether an xy series draws stems (#206).
pub(super) fn has_stem(rt: &DataRenderType) -> bool {
    matches!(
        rt,
        DataRenderType::Xy(crate::data_config::XySeries { stem: Some(_), .. })
    )
}

/// The line a render type draws through `(x_column, y_column)`, borrowed
/// from its config or, for a radar series, the polar line its outline and
/// fill are drawn as ([`crate::data_config::RadarPolygonSeries::line_style`]): a
/// display mapping of the series' style, never of its data.
pub(super) fn extract_line(rt: &DataRenderType) -> Option<Cow<'_, DataLineStyleConfig>> {
    match rt {
        DataRenderType::Xy(crate::data_config::XySeries { line: Some(line), .. }) => Some(Cow::Borrowed(line)),
        DataRenderType::Radar(_) => rt.radar().map(|radar| Cow::Owned(radar.line_style())),
        // Streamlines are drawn by the line path: their polylines, NaN rows
        // breaking them, are this line.
        DataRenderType::Streamlines(StreamlineSeries { line, .. }) => Some(Cow::Borrowed(line)),
        // A ternary line, placed by its three components.
        DataRenderType::Ternary(TernarySeries { line, .. }) => line.as_ref().map(Cow::Borrowed),
        // A monotonic channel's envelope is drawn as this line through its
        // envelope columns (#271).
        DataRenderType::MonotonicLine(series) => Some(Cow::Borrowed(&series.line)),
        // A parallel series' line is not this line: its rows are drawn by
        // the parallel entries through every axis column, never as the
        // polyline through `(x_column, y_column)`. Its style is read
        // through `ParallelSeries::line` where the parallel layer is built.
        DataRenderType::Parallel(_)

        | DataRenderType::EnergyLevels(_)

        | DataRenderType::TriMesh(_)
        | DataRenderType::Molecule(_)
        | DataRenderType::Cartoon(_)
        | DataRenderType::Feynman(_) => None,
        DataRenderType::Xy(crate::data_config::XySeries { line: None, .. })
        // A contour's `contour.line` is not this line. This one is the polyline
        // through `(x_column, y_column)`; a contour is an implicit level set
        // drawn directly from the matrix. Returning its style here would make `has_line`
        // true and draw a polyline through the grid's coordinate columns.
        | DataRenderType::Histogram(_)
        | DataRenderType::Field(_)
        | DataRenderType::RgbImage(_)
        | DataRenderType::ChannelImage(_)
        | DataRenderType::Vector(_)
        | DataRenderType::CategoryBars(_)
        | DataRenderType::BoxPlot(_)
        | DataRenderType::RangeBars(_)
        | DataRenderType::RangeLinks(_)
        | DataRenderType::Ribbon(_) => None,
        _ => None,
    }
}

/// The markers a render type draws at `(x_column, y_column)`, borrowed from
/// its config or, for a radar series with a marker, its vertex markers
/// ([`crate::data_config::RadarPolygonSeries::scatter_style`]).
pub(super) fn extract_scatter(rt: &DataRenderType) -> Option<Cow<'_, DataScatterStyleConfig>> {
    match rt {
        DataRenderType::Xy(crate::data_config::XySeries { scatter: Some(scatter), .. }) => Some(Cow::Borrowed(scatter)),
        DataRenderType::Radar(_) => rt
            .radar()
            .and_then(|radar| radar.scatter_style())
            .map(Cow::Owned),
        // Ternary markers, placed by their three components.
        DataRenderType::Ternary(TernarySeries { scatter, .. }) => scatter.as_ref().map(Cow::Borrowed),
        // A parallel series draws no markers; nor does a monotonic one,
        // whose kept points are not every sample (#271).
        DataRenderType::Parallel(_)
        | DataRenderType::MonotonicLine(_)

        | DataRenderType::EnergyLevels(_)

        | DataRenderType::TriMesh(_)
        | DataRenderType::Molecule(_)
        | DataRenderType::Cartoon(_)
        | DataRenderType::Feynman(_) => None,
        // None of these draw points. This is the predicate `has_scatter` is
        // derived from, so answering otherwise is what put black 4 px dots at
        // every data point — see the note above.
        DataRenderType::Xy(crate::data_config::XySeries { scatter: None, .. })
        | DataRenderType::Histogram(_)
        | DataRenderType::Field(_)
        | DataRenderType::RgbImage(_)
        | DataRenderType::ChannelImage(_)
        // Arrows are not markers: they have their own pipeline, pick radius
        // and legend mark (`extract_vector`).
        | DataRenderType::Vector(_)
        | DataRenderType::CategoryBars(_)
        | DataRenderType::BoxPlot(_)
        | DataRenderType::RangeBars(_)
        | DataRenderType::RangeLinks(_)
        | DataRenderType::Ribbon(_)
        // Arrowheads are not markers either; they are drawn along the line
        // by the vector glyph (`DataRenderType::streamlines`).
        | DataRenderType::Streamlines(_) => None,
        _ => None,
    }
}

/// What one series would draw right now, and whether the data forced a smaller
/// extent than the declaration asked for.
///
/// Column lengths are facts that arrive with the data, not SSoT — so a mismatch
/// never errors and never stops the draw: the smallest common extent is drawn
/// and reported here. This is the **series-common** window onto
/// that: a histogram's `edges` / `counts` truncation, a line's `min(x, y)`, and
/// (from W6) a matrix' grid extent all come out of the same query, so no
/// primitive ends up without a reporting path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SeriesDrawInfo {
    /// Primitive instances the paint phase issues for this series: points,
    /// line segments, errorbars, or bars.
    pub drawn_count: u64,
    /// Grid columns actually used, for a matrix-backed series. `None` for every
    /// other render type.
    pub cols: Option<u64>,
    /// Grid rows actually used, for a matrix-backed series. `None` otherwise.
    pub rows: Option<u64>,
    /// True when some role column carries more values than `drawn_count` can
    /// consume — the declaration asked for more than the data supports, and the
    /// surplus is not drawn.
    pub truncated: bool,
}

/// The bar appearance of a bar-backed render type.
///
/// The single exhaustive match that decides whether a variant draws bars;
/// `has_bar` is derived from it so the predicate and the config lookup cannot
/// disagree, following `has_line` / `has_scatter`.
pub(super) fn extract_bar(rt: &DataRenderType) -> Option<&crate::data_config::DataBarStyleConfig> {
    match rt {
        DataRenderType::Histogram(HistogramSeries { bar, .. }) => Some(bar),
        DataRenderType::Xy(_)
        | DataRenderType::Field(_)
        | DataRenderType::RgbImage(_)
        | DataRenderType::ChannelImage(_)
        | DataRenderType::Vector(_)
        | DataRenderType::CategoryBars(_)
        | DataRenderType::BoxPlot(_)
        | DataRenderType::RangeBars(_)
        | DataRenderType::RangeLinks(_)
        | DataRenderType::Ribbon(_)
        | DataRenderType::Radar(_)
        | DataRenderType::Streamlines(_)
        | DataRenderType::Ternary(_)
        | DataRenderType::Parallel(_)
        | DataRenderType::EnergyLevels(_)
        | DataRenderType::TriMesh(_)
        | DataRenderType::Molecule(_)
        | DataRenderType::Cartoon(_)
        | DataRenderType::Feynman(_)
        | DataRenderType::MonotonicLine(_) => None,
        _ => None,
    }
}

pub(super) fn has_bar(rt: &DataRenderType) -> bool {
    extract_bar(rt).is_some()
}

/// The fill appearance of a field-backed render type.
///
/// `Contour` is deliberately absent: contour lines over an unfilled field is a
/// distinct look, and giving it a default fill would paint something the config
/// does not ask for. The single exhaustive match that decides whether a variant
/// paints cells; `has_field` is derived from it.
pub(super) fn extract_field_fill(
    rt: &DataRenderType,
) -> Option<&crate::data_config::FieldFillConfig> {
    match rt {
        // Without the `field` feature no field is drawn (#620).
        DataRenderType::Field(crate::data_config::FieldSeries {
            fill: Some(fill),
            surface: _,
            ..
        }) if cfg!(feature = "field") => Some(fill),
        // An image paints cells but has no fill config: `has_field` names
        // it beside this match.
        DataRenderType::RgbImage(_)
        | DataRenderType::ChannelImage(_)
        | DataRenderType::Field(crate::data_config::FieldSeries { fill: None, .. })
        | DataRenderType::Xy(_)
        | DataRenderType::Histogram(_)
        | DataRenderType::Vector(_)
        | DataRenderType::CategoryBars(_)
        | DataRenderType::BoxPlot(_)
        | DataRenderType::RangeBars(_)
        | DataRenderType::RangeLinks(_)
        | DataRenderType::Ribbon(_)
        | DataRenderType::Radar(_)
        | DataRenderType::Streamlines(_)
        | DataRenderType::Ternary(_)
        | DataRenderType::Parallel(_)
        | DataRenderType::EnergyLevels(_)
        | DataRenderType::TriMesh(_)
        | DataRenderType::Molecule(_)
        | DataRenderType::Cartoon(_)
        | DataRenderType::Feynman(_)
        | DataRenderType::MonotonicLine(_) => None,
        _ => None,
    }
}

pub(super) fn has_field(rt: &DataRenderType) -> bool {
    extract_field_fill(rt).is_some() || (cfg!(feature = "field") && rt.image_grid_count() > 0)
}

/// Whether this render type draws implicit contour lines. A `Heatmap` with no contour
/// declaration does not, even though its banded fill can quantize into levels.
pub(super) fn has_contour(rt: &DataRenderType) -> bool {
    extract_contour(rt).is_some()
}

/// The contour declaration of a render type that draws contour lines. Its levels
/// also divide the bands of a quantized fill.
pub(crate) fn extract_contour(rt: &DataRenderType) -> Option<&crate::data_config::ContourConfig> {
    match rt {
        // Without the `field` feature no contour is drawn (#620).
        DataRenderType::Field(crate::data_config::FieldSeries {
            contour: Some(contour),
            ..
        }) if cfg!(feature = "field") => Some(contour),
        DataRenderType::Field(crate::data_config::FieldSeries { contour: None, .. })
        | DataRenderType::RgbImage(_)
        | DataRenderType::ChannelImage(_)
        | DataRenderType::Xy(_)
        | DataRenderType::Histogram(_)
        | DataRenderType::Vector(_)
        | DataRenderType::CategoryBars(_)
        | DataRenderType::BoxPlot(_)
        | DataRenderType::RangeBars(_)
        | DataRenderType::RangeLinks(_)
        | DataRenderType::Ribbon(_)
        | DataRenderType::Radar(_)
        | DataRenderType::Streamlines(_)
        | DataRenderType::Ternary(_)
        | DataRenderType::Parallel(_)
        | DataRenderType::EnergyLevels(_)
        | DataRenderType::TriMesh(_)
        | DataRenderType::Molecule(_)
        | DataRenderType::Cartoon(_)
        | DataRenderType::Feynman(_)
        | DataRenderType::MonotonicLine(_) => None,
        _ => None,
    }
}

/// The components and style of a vector series.
///
/// The single exhaustive match that decides whether a variant draws arrows;
/// `has_vector` is derived from it, following `extract_bar` / `extract_scatter`.
pub(super) fn extract_vector(
    rt: &DataRenderType,
) -> Option<(
    &crate::data_config::VectorComponents,
    &crate::data_config::VectorStyle,
)> {
    match rt {
        // Without the `vector` feature no vector is drawn (#620).
        DataRenderType::Vector(VectorSeries {
            components, style, ..
        }) if cfg!(feature = "vector") => Some((components, style)),
        DataRenderType::Xy(_)
        | DataRenderType::Histogram(_)
        | DataRenderType::Field(_)
        | DataRenderType::RgbImage(_)
        | DataRenderType::ChannelImage(_)
        | DataRenderType::CategoryBars(_)
        | DataRenderType::BoxPlot(_)
        | DataRenderType::RangeBars(_)
        | DataRenderType::RangeLinks(_)
        | DataRenderType::Ribbon(_)
        | DataRenderType::Radar(_)
        | DataRenderType::Streamlines(_)
        | DataRenderType::Ternary(_)
        | DataRenderType::Parallel(_)
        | DataRenderType::EnergyLevels(_)
        | DataRenderType::TriMesh(_)
        | DataRenderType::Molecule(_)
        | DataRenderType::Cartoon(_)
        | DataRenderType::Feynman(_)
        | DataRenderType::MonotonicLine(_) => None,
        _ => None,
    }
}

pub(super) fn has_vector(rt: &DataRenderType) -> bool {
    extract_vector(rt).is_some() || rt.edges().is_some()
}

/// `SeriesDrawInfo` for one series against current logical column lengths.
///
/// Exhaustive over the render types so a new primitive cannot ship without
/// deciding how its extent is reported. An unregistered column counts
/// as zero: nothing draws, and that is reported rather than raised — checking
/// registration is `validate_renderer_series`' job.
///
/// `drawn_z` is the height column that bounds the draw on a 3D panel
/// (`Config::drawn_z_column`, #207): a 3D point needs its height too.
pub(super) fn series_draw_info_from_pool(
    pool: &impl ColumnRegistration,
    series: &SeriesConfig,
    drawn_z: Option<&str>,
) -> SeriesDrawInfo {
    let len = |id: &str| -> u64 { pool.column_len(id).unwrap_or(0) };
    let x = len(&series.x_column);
    let y = len(&series.y_column);
    // The coordinate columns of an xy series: x, y and, on a 3D panel, z.
    let xyz = [x, y, drawn_z.map_or(0, len)];
    let xyz = &xyz[..if drawn_z.is_some() { 3 } else { 2 }];
    // Index-aligned roles: the shortest decides, and anything longer is surplus.
    let paired = |lengths: &[u64]| -> (u64, bool) {
        let low = lengths.iter().copied().min().unwrap_or(0);
        (low, lengths.iter().any(|value| *value > low))
    };

    let field_info = |matrix: &crate::data_config::MatrixRef| {
        let extent = matrix_extent(matrix, x as usize, y as usize, |id| len(id) as usize);
        SeriesDrawInfo {
            drawn_count: (extent.cols as u64).saturating_mul(extent.rows as u64),
            cols: Some(extent.cols as u64),
            rows: Some(extent.rows as u64),
            truncated: extent.truncated,
        }
    };

    match &series.render_type {
        // A DataLess energy-level series draws its own records, one stroke,
        // line or arrow each (#203); a view of another series draws its
        // source's, counted where the source is drawn.
        DataRenderType::EnergyLevels(levels) => SeriesDrawInfo {
            drawn_count: (levels.levels.len() + levels.limits.len() + levels.transitions.len())
                as u64,
            cols: None,
            rows: None,
            truncated: false,
        },
        // A triangle mesh counts its triangles (#210), face values bounding
        // them. It is truncated when the shortest vertex column (on a 3D
        // panel the height column too) no longer reaches the largest index:
        // the draw then drops every triangle that names a vertex past the
        // end, which this does not count (no index is read on the CPU).
        DataRenderType::TriMesh(mesh) => {
            let faces = mesh.values.at == crate::MeshValueLocation::Faces;
            let stats = pool.triangle_stats(&mesh.triangles);
            let triangles = stats.map_or(0, |stats| u64::from(stats.triangles));
            let values = len(&mesh.values.column);
            let mut vertices = if faces {
                x.min(y)
            } else {
                x.min(y).min(values)
            };
            if let Some(z) = drawn_z {
                vertices = vertices.min(len(z));
            }
            let drawn = if faces {
                triangles.min(values)
            } else {
                triangles
            };
            SeriesDrawInfo {
                drawn_count: drawn,
                cols: None,
                rows: None,
                truncated: drawn < triangles
                    || stats.is_some_and(|stats| u64::from(stats.max_index) >= vertices),
            }
        }
        // A polygon series counts its polygons (#650). It is truncated when
        // its y column or its colour column no longer holds what its ragged
        // vertex column names: the draw reads only the vertices both
        // columns hold, and colours a polygon past the colour column as a
        // value that cannot be placed.
        DataRenderType::Polygons(polygons) => {
            let stats = pool.ragged_stats(&series.x_column);
            let groups = stats.map_or(0, |stats| u64::from(stats.groups));
            let total = stats.map_or(0, |stats| u64::from(stats.total));
            let short_color = polygons
                .polygon_column()
                .is_some_and(|column| len(column) < groups);
            SeriesDrawInfo {
                drawn_count: groups,
                cols: None,
                rows: None,
                truncated: y < total || short_color,
            }
        }
        // A fish series counts its clones (#674). It is truncated when its
        // time column or its colour column no longer holds what its fish
        // column names: the draw then draws nothing, or colours a clone
        // past the colour column as a value that cannot be placed.
        DataRenderType::Fish(fish) => {
            let stats = pool.fish_stats(&series.y_column);
            let clones = stats.map_or(0, |stats| u64::from(stats.clones));
            let times = stats.map_or(0, |stats| u64::from(stats.times));
            let short_color = fish
                .clone_column()
                .is_some_and(|column| len(column) < clones);
            SeriesDrawInfo {
                drawn_count: if x < times { 0 } else { clones },
                cols: None,
                rows: None,
                truncated: x < times || short_color,
            }
        }
        // An edge series counts its edges (#669): its source and target
        // columns and the colour and width columns it maps, index-aligned,
        // so the shortest decides. An edge naming a node the node series
        // does not draw is dropped by the draw.
        DataRenderType::Edges(edges) => {
            let lengths = || [x, y].into_iter().chain(edges.edge_columns().map(len));
            let count = lengths().min().unwrap_or(0);
            let truncated = lengths().any(|value| value > count);
            SeriesDrawInfo {
                drawn_count: count,
                cols: None,
                rows: None,
                truncated,
            }
        }
        // A molecule counts its atoms (#560): every per-atom column it
        // names bounds them, the coordinates (with the height on a 3D
        // panel) first. Its bonds are drawn where both atoms are; a bond
        // naming an atom past the end is dropped by the draw.
        DataRenderType::Molecule(molecule) => {
            let mut lengths = [0u64; 8];
            let mut used = 0;
            for value in xyz.iter().copied().chain(
                [
                    Some(&molecule.elements),
                    molecule.radius.as_ref(),
                    molecule.chain.as_ref(),
                    molecule.residue.as_ref(),
                    molecule.value.as_ref(),
                ]
                .into_iter()
                .flatten()
                .map(|id| len(id)),
            ) {
                lengths[used] = value;
                used += 1;
            }
            let (count, truncated) = paired(&lengths[..used]);
            SeriesDrawInfo {
                drawn_count: count,
                cols: None,
                rows: None,
                truncated,
            }
        }
        // A cartoon counts its residues (#562): every per-residue column
        // it names bounds them, the coordinates (with the height on a 3D
        // panel) first.
        DataRenderType::Cartoon(cartoon) => {
            let mut lengths = [0u64; 7];
            let mut used = 0;
            for value in xyz
                .iter()
                .copied()
                .chain(cartoon.columns().map(|id| len(id)))
            {
                lengths[used] = value;
                used += 1;
            }
            let (count, truncated) = paired(&lengths[..used]);
            SeriesDrawInfo {
                drawn_count: count,
                cols: None,
                rows: None,
                truncated,
            }
        }
        // A DataLess Feynman series draws its vertices and propagators
        // (#234).
        DataRenderType::Feynman(diagram) => SeriesDrawInfo {
            drawn_count: (diagram.vertices.len() + diagram.propagators.len()) as u64,
            cols: None,
            rows: None,
            truncated: false,
        },
        // A monotonic series draws its envelope (#271): one segment
        // between adjacent rows of its two envelope columns, sized by the
        // plot width, never by the sample count. Its group's own
        // truncation is reported by `ChartRef::series_draw_info`.
        DataRenderType::MonotonicLine(_) => SeriesDrawInfo {
            drawn_count: x.min(y).saturating_sub(1),
            cols: None,
            rows: None,
            truncated: false,
        },
        // A polyline draws one segment between adjacent points.
        DataRenderType::Xy(crate::data_config::XySeries { scatter: None, .. }) => {
            let (count, truncated) = paired(xyz);
            SeriesDrawInfo {
                drawn_count: count.saturating_sub(1),
                cols: None,
                rows: None,
                truncated,
            }
        }
        // Streamlines are a polyline too, NaN separators included; a colour
        // column is index-aligned with the coordinates and bounds them.
        DataRenderType::Streamlines(StreamlineSeries { color_map, .. }) => {
            let mut lengths = [x, y, 0];
            let used = match color_map {
                Some(map) => {
                    lengths[2] = len(&map.column);
                    3
                }
                None => 2,
            };
            let (count, truncated) = paired(&lengths[..used]);
            SeriesDrawInfo {
                drawn_count: count.saturating_sub(1),
                cols: None,
                rows: None,
                truncated,
            }
        }
        DataRenderType::Xy(crate::data_config::XySeries {
            scatter: Some(_),
            errors: None,
            ..
        }) => {
            let (count, truncated) = paired(xyz);
            SeriesDrawInfo {
                drawn_count: count,
                cols: None,
                rows: None,
                truncated,
            }
        }
        // One sample per row where all three components have a value.
        DataRenderType::Ternary(TernarySeries { c_column, .. }) => {
            let (count, truncated) = paired(&[x, y, len(c_column)]);
            SeriesDrawInfo {
                drawn_count: count,
                cols: None,
                rows: None,
                truncated,
            }
        }
        // One polyline per row where every axis column (and the colour
        // column) has a value: `axes - 1` segments each, the shortest column
        // deciding, so the row count is folded over the columns rather than
        // gathered (rule 3).
        DataRenderType::Parallel(ParallelSeries {
            columns,
            color_column,
            ..
        }) => {
            let lengths = columns
                .iter()
                .map(|id| len(id))
                .chain(color_column.iter().map(|id| len(id)));
            let (rows, truncated) = lengths.fold((u64::MAX, false), |(low, _), value| {
                let low = low.min(value);
                (low, false)
            });
            let rows = if columns.is_empty() { 0 } else { rows };
            let truncated = truncated
                || columns
                    .iter()
                    .chain(color_column.iter())
                    .any(|id| len(id) > rows);
            SeriesDrawInfo {
                drawn_count: rows.saturating_mul(columns.len().saturating_sub(1) as u64),
                cols: None,
                rows: None,
                truncated,
            }
        }
        DataRenderType::Xy(crate::data_config::XySeries {
            scatter: Some(_),
            errors: Some(_),
            ..
        }) => {
            // x, y, and up to two lo/hi pairs — the same six roles the
            // errorbar draw call minimizes over, on the stack.
            let mut lengths = [x, y, 0, 0, 0, 0];
            let mut used = 2;
            for error in [
                extract_err_x(&series.render_type),
                extract_err_y(&series.render_type),
            ]
            .into_iter()
            .flatten()
            {
                match error {
                    ErrorRef::Symmetric { column } => {
                        lengths[used] = len(column);
                        used += 1;
                    }
                    ErrorRef::Asymmetric { lower, upper } => {
                        lengths[used] = len(lower);
                        lengths[used + 1] = len(upper);
                        used += 2;
                    }
                    // #551: a variant this renderer does not know; covered by
                    // `ErrorRef::ALL`. Nothing is drawn.
                    _ => {
                        lengths[used] = 0;
                        used += 1;
                    }
                }
            }
            let (count, truncated) = paired(&lengths[..used]);
            SeriesDrawInfo {
                drawn_count: count,
                cols: None,
                rows: None,
                truncated,
            }
        }
        // `n` bars need `n + 1` edges. Orientation decides which column is
        // which — never the lengths.
        DataRenderType::Histogram(HistogramSeries { bar, .. }) => {
            let (edges, values) = match bar.orientation {
                crate::data_config::BarOrientation::Vertical => (x, y),
                crate::data_config::BarOrientation::Horizontal => (y, x),
            };
            let bins = edges.saturating_sub(1);
            SeriesDrawInfo {
                drawn_count: bins.min(values),
                cols: None,
                rows: None,
                truncated: bins != values,
            }
        }
        // A field's primitive count is its cells. `cols` / `rows` report the
        // grid the declaration and the data agreed on, which is the only way a
        // host can tell a 10x10 grid drawn as 10x9 from one drawn whole.
        DataRenderType::Field(crate::data_config::FieldSeries { matrix, .. })
        | DataRenderType::RgbImage(RgbImageSeries { red: matrix, .. }) => field_info(matrix),
        // A channel image's lattice is its first channel's (#662); one
        // without channels is refused by rule and draws nothing.
        DataRenderType::ChannelImage(image) => match image.channels.first() {
            Some(channel) => field_info(&channel.matrix),
            None => SeriesDrawInfo {
                drawn_count: 0,
                cols: Some(0),
                rows: Some(0),
                truncated: false,
            },
        },
        // One box per row of the position column; the record holds one row
        // per category (checked when the boxes are prepared).
        DataRenderType::BoxPlot(_) => {
            let (count, truncated) = paired(&[x]);
            SeriesDrawInfo {
                drawn_count: count,
                cols: None,
                rows: None,
                truncated,
            }
        }
        // One bar per row where every column of the series has a value:
        // the positions, the ends and the referenced columns are
        // index-aligned, so the shortest decides.
        // One instance per SSOT link (#357); whether a link names a row
        // past its bars is decided against the bars series by the caller.
        DataRenderType::RangeLinks(links) => SeriesDrawInfo {
            drawn_count: links.links.len() as u64,
            cols: None,
            rows: None,
            truncated: false,
        },
        // One link per row where every column the ribbon reads has a
        // value: its columns are index-aligned, so the shortest decides.
        DataRenderType::Ribbon(ribbon) => {
            let lengths = || ribbon.columns().map(|id| len(id));
            let count = lengths().min().unwrap_or(0);
            let truncated = lengths().any(|value| value > count);
            SeriesDrawInfo {
                drawn_count: count,
                cols: None,
                rows: None,
                truncated,
            }
        }
        DataRenderType::RangeBars(_) => {
            let bars = series.render_type.range_bars();
            let lengths = || {
                [x, y]
                    .into_iter()
                    .chain(bars.iter().flat_map(|b| b.extra_columns().map(len)))
            };
            let count = lengths().min().unwrap_or(0);
            let truncated = lengths().any(|value| value > count);
            SeriesDrawInfo {
                drawn_count: count,
                cols: None,
                rows: None,
                truncated,
            }
        }
        // A radar polygon: one closed segment and one marker per vertex of
        // the category index and value columns, which hold one value per
        // category (checked when the polygon is prepared).
        DataRenderType::Radar(_) => {
            let (count, truncated) = paired(&[x, y]);
            SeriesDrawInfo {
                drawn_count: count,
                cols: None,
                rows: None,
                truncated,
            }
        }
        // One bar per row of the position and value columns; both hold one
        // value per category (checked when the bars are prepared).
        DataRenderType::CategoryBars(_) => {
            let (count, truncated) = paired(&[x, y]);
            SeriesDrawInfo {
                drawn_count: count,
                cols: None,
                rows: None,
                truncated,
            }
        }
        // Point vectors: one arrow per index-aligned row of x, y, u, v, on a
        // 3D panel z and w, and the colour column. Grid vectors: one arrow
        // per cell of the smallest common extent of the u, v and colour
        // grids.
        DataRenderType::Vector(VectorSeries {
            components, style, ..
        }) => {
            let color_column = match style.color_map.as_ref() {
                Some(crate::data_config::VectorColorMap::Column(column)) => Some(len(column)),
                _ => None,
            };
            match components {
                crate::data_config::VectorComponents::Points { u, v, w } => {
                    // On a 3D panel the anchor height and the z component
                    // bound the draw too (#211).
                    let three_d = drawn_z.map(|z| (len(z), w.as_deref().map_or(0, len)));
                    let mut lengths = [x, y, len(u), len(v), 0, 0, 0];
                    let mut used = 4;
                    for value in three_d
                        .into_iter()
                        .flat_map(|(z, w)| [z, w])
                        .chain(color_column)
                    {
                        lengths[used] = value;
                        used += 1;
                    }
                    let (count, truncated) = paired(&lengths[..used]);
                    SeriesDrawInfo {
                        drawn_count: count,
                        cols: None,
                        rows: None,
                        truncated,
                    }
                }
                crate::data_config::VectorComponents::Grid { u, v } => {
                    let extent = vector_grid_extent(u, v, style, x as usize, y as usize, |id| {
                        len(id) as usize
                    });
                    SeriesDrawInfo {
                        drawn_count: (extent.cols as u64).saturating_mul(extent.rows as u64),
                        cols: Some(extent.cols as u64),
                        rows: Some(extent.rows as u64),
                        truncated: extent.truncated,
                    }
                }
                // #551: a variant this renderer does not know; covered by
                // `VectorComponents::ALL`. Nothing is drawn.
                _ => SeriesDrawInfo {
                    drawn_count: 0,
                    cols: None,
                    rows: None,
                    truncated: false,
                },
            }
        }
        // A kind this renderer does not know draws nothing.
        _ => SeriesDrawInfo {
            drawn_count: 0,
            cols: None,
            rows: None,
            truncated: false,
        },
    }
}

/// The grid declaration of a matrix-backed render type.
///
/// The single exhaustive match that decides whether a variant is a field: both
/// "which columns does it reference" and "does it need a z scale" are derived
/// from this one answer instead of being listed again, so they cannot disagree
/// about a variant.
pub(super) fn extract_matrix(rt: &DataRenderType) -> Option<&crate::data_config::MatrixRef> {
    match rt {
        DataRenderType::Field(crate::data_config::FieldSeries { matrix, .. })
        // An image's lattice is its red grid's; the others match it.
        | DataRenderType::RgbImage(RgbImageSeries { red: matrix, .. })
            // Without the `field` feature no field is drawn (#620).
            if cfg!(feature = "field") =>
        {
            Some(matrix)
        }
        // A channel image's is its first channel's (#662).
        DataRenderType::ChannelImage(image) if cfg!(feature = "field") => {
            image.channels.first().map(|channel| &channel.matrix)
        }
        DataRenderType::Xy(_)
        | DataRenderType::Histogram(_)
        // A vector's grids are not "the matrix": they are components, not z.
        // `fit_matrix` reaches the `u` grid for the coordinate lattice.
        | DataRenderType::Vector(_)
        | DataRenderType::CategoryBars(_)
        | DataRenderType::BoxPlot(_)
        | DataRenderType::RangeBars(_)
        | DataRenderType::RangeLinks(_)
        | DataRenderType::Ribbon(_)
        | DataRenderType::Radar(_)
        | DataRenderType::Streamlines(_)
        | DataRenderType::Ternary(_)
        | DataRenderType::Parallel(_)

        | DataRenderType::EnergyLevels(_)

        | DataRenderType::TriMesh(_)
        | DataRenderType::Molecule(_)
        | DataRenderType::Cartoon(_)
        | DataRenderType::Feynman(_)
        | DataRenderType::MonotonicLine(_) => None,
        _ => None,
    }
}

/// Whether this render type cannot be drawn without `Config.colorbar`.
///
/// A field's z range and colormap live nowhere else, so without the colourbar
/// there is no value to paint — not a missing decoration, a missing input.
/// Derived from `extract_matrix` rather than matched again; an image's
/// colours are its data, so it reads no colourbar.
pub(super) fn requires_colorbar(rt: &DataRenderType) -> bool {
    extract_matrix(rt).is_some() && rt.image_grid_count() == 0
}

pub(super) fn extract_errorbar_style(rt: &DataRenderType) -> Option<&DataErrorBarStyleConfig> {
    match rt {
        DataRenderType::Xy(xy) => xy.errors.as_ref().map(|errors| &errors.style),
        DataRenderType::Histogram(_)
        | DataRenderType::Field(_)
        | DataRenderType::RgbImage(_)
        | DataRenderType::ChannelImage(_)
        | DataRenderType::Vector(_)
        | DataRenderType::CategoryBars(_)
        | DataRenderType::BoxPlot(_)
        | DataRenderType::RangeBars(_)
        | DataRenderType::RangeLinks(_)
        | DataRenderType::Ribbon(_)
        | DataRenderType::Radar(_)
        | DataRenderType::Streamlines(_)
        | DataRenderType::Ternary(_)
        | DataRenderType::Parallel(_)
        | DataRenderType::EnergyLevels(_)
        | DataRenderType::TriMesh(_)
        | DataRenderType::Molecule(_)
        | DataRenderType::Cartoon(_)
        | DataRenderType::Feynman(_)
        | DataRenderType::MonotonicLine(_) => None,
        _ => None,
    }
}

pub(super) fn extract_err_y(rt: &DataRenderType) -> Option<&ErrorRef> {
    match rt {
        DataRenderType::Xy(xy) if cfg!(feature = "errorbar") => {
            xy.errors.as_ref().and_then(|errors| errors.y.as_ref())
        }
        DataRenderType::Histogram(_)
        | DataRenderType::Field(_)
        | DataRenderType::RgbImage(_)
        | DataRenderType::ChannelImage(_)
        | DataRenderType::Vector(_)
        | DataRenderType::CategoryBars(_)
        | DataRenderType::BoxPlot(_)
        | DataRenderType::RangeBars(_)
        | DataRenderType::RangeLinks(_)
        | DataRenderType::Ribbon(_)
        | DataRenderType::Radar(_)
        | DataRenderType::Streamlines(_)
        | DataRenderType::Ternary(_)
        | DataRenderType::Parallel(_)
        | DataRenderType::EnergyLevels(_)
        | DataRenderType::TriMesh(_)
        | DataRenderType::Molecule(_)
        | DataRenderType::Cartoon(_)
        | DataRenderType::Feynman(_)
        | DataRenderType::MonotonicLine(_) => None,
        _ => None,
    }
}

pub(super) fn extract_err_x(rt: &DataRenderType) -> Option<&ErrorRef> {
    match rt {
        DataRenderType::Xy(xy) if cfg!(feature = "errorbar") => {
            xy.errors.as_ref().and_then(|errors| errors.x.as_ref())
        }
        DataRenderType::Histogram(_)
        | DataRenderType::Field(_)
        | DataRenderType::RgbImage(_)
        | DataRenderType::ChannelImage(_)
        | DataRenderType::Vector(_)
        | DataRenderType::CategoryBars(_)
        | DataRenderType::BoxPlot(_)
        | DataRenderType::RangeBars(_)
        | DataRenderType::RangeLinks(_)
        | DataRenderType::Ribbon(_)
        | DataRenderType::Radar(_)
        | DataRenderType::Streamlines(_)
        | DataRenderType::Ternary(_)
        | DataRenderType::Parallel(_)
        | DataRenderType::EnergyLevels(_)
        | DataRenderType::TriMesh(_)
        | DataRenderType::Molecule(_)
        | DataRenderType::Cartoon(_)
        | DataRenderType::Feynman(_)
        | DataRenderType::MonotonicLine(_) => None,
        _ => None,
    }
}

pub(super) fn errorbar_direction_flags(rt: &DataRenderType) -> u32 {
    (u32::from(extract_err_y(rt).is_some()) * ERRORBAR_HAS_Y)
        | (u32::from(extract_err_x(rt).is_some()) * ERRORBAR_HAS_X)
}

pub(super) fn picked_data_ref_matches_series(
    series: &SeriesConfig,
    picked: &PickedDataRef,
) -> bool {
    if picked.series_id() != series.series_id {
        return false;
    }
    match picked.source_id() {
        Some(source_id) => series.source_id.as_deref() == Some(source_id),
        None => true,
    }
}

/// Check that a radar series of the panel `config` holds one value per
/// category of the angle axis in both its category index column (`x_len`
/// values) and its value column (`y_len`): the column lengths are data, so
/// they are checked when the polygon is prepared.
pub(super) fn radar_columns_fit(
    config: &Config,
    series: &SeriesConfig,
    x_len: usize,
    y_len: usize,
) -> Result<()> {
    let n = config.bottom_x.category_count().unwrap_or(0);
    if x_len != n || y_len != n {
        return Err(FiggyError::InvalidSeriesConfig {
            series_id: series.series_id.clone(),
            kind: crate::RuleKind::RadarValueCount {
                categories: n as u64,
                index_column: series.x_column.clone(),
                index_len: x_len as u64,
                value_column: series.y_column.clone(),
                value_len: y_len as u64,
            },
        });
    }
    Ok(())
}

/// Whether a radar series of `config` (one panel) closes its fill with the
/// segment from its last vertex back to the first: on a full circle. In a
/// sector the closing trapezoid would cover the others, so the fill is the
/// region between the open outline and the inner ring there, while the
/// outline still closes. The draw (`ColumnAreaLayer::closed`) and the pick
/// (the filled segment count) read this one answer.
pub(super) fn polar_fill_closes(config: &Config) -> bool {
    config.polar().is_some_and(|polar| polar.sector.is_none())
}

/// The categories a category bar series of `config` (one panel) draws
/// against: the categorical axis of the panel's bar direction.
pub(super) fn category_bar_categories(config: &Config) -> Option<&[crate::config::Category]> {
    let groups = config.effective_bar_groups();
    match groups.direction {
        crate::data_config::CategoryBarDirection::Vertical => config.bottom_x.categories.as_deref(),
        crate::data_config::CategoryBarDirection::Horizontal => config.left_y.categories.as_deref(),
    }
}

/// The categories of `series`' bar axis, or the error a category bar series
/// without a categorical axis fails with.
#[cfg(feature = "bar")]
fn category_bar_count(config: &Config, series: &SeriesConfig) -> Result<usize> {
    category_bar_categories(config)
        .map(<[_]>::len)
        .ok_or_else(|| FiggyError::InvalidSeriesConfig {
            series_id: series.series_id.clone(),
            kind: crate::RuleKind::CategoryBarsAxis,
        })
}

/// The pool lane of a category bar column of `series` over `n` categories:
/// checked to hold one value per category.
#[cfg(feature = "bar")]
fn category_bar_lane(
    series: &SeriesConfig,
    handle: &ColumnHandle,
    id: &str,
    n: usize,
) -> Result<u32> {
    if handle.len_values != n {
        return Err(FiggyError::InvalidSeriesConfig {
            series_id: series.series_id.clone(),
            kind: crate::RuleKind::CategoryBarColumnLength {
                column: id.to_string(),
                len: handle.len_values as u64,
                categories: n as u64,
            },
        });
    }
    u32::try_from(handle.offset / 4).map_err(|_| FiggyError::GpuResourceLimit {
        resource: "category bar column lane",
        requested: handle.offset / 4,
        limit: u64::from(u32::MAX),
    })
}

/// Walk the members of `series`' bar group `group` (its category bar series,
/// in order): `visit(index, member, value column id, value column lane)`
/// for each, the lane checked by [`category_bar_lane`]. Any number of
/// members (#107 R3). Returns the member count.
#[cfg(feature = "bar")]
fn visit_category_bar_members<'c>(
    config: &Config,
    group: impl IntoIterator<Item = &'c SeriesConfig>,
    series: &SeriesConfig,
    lookup: &mut impl FnMut(&str) -> Result<ColumnHandle>,
    mut visit: impl FnMut(usize, &'c SeriesConfig, &str, u32) -> Result<()>,
) -> Result<usize> {
    let groups = config.effective_bar_groups();
    let n = category_bar_count(config, series)?;
    let mut members = 0usize;
    for item in group {
        if item.render_type.category_bars().is_none() {
            continue;
        }
        let (_, values) = item.category_bar_columns(groups.direction);
        let lane = category_bar_lane(series, &lookup(values)?, values, n)?;
        visit(members, item, values, lane)?;
        members += 1;
    }
    Ok(members)
}

/// Push the lane table of `series`, a category bar series of the panel
/// `config` whose bar group is `group`: every member's value column lane in
/// group order, `params.members` entries
/// ([`data_render::create_category_bar_data_bind_group`] writes them into
/// the table's mapping). [`category_bar_params`] has checked the same
/// members.
/// The group 3 of a parallel coordinates series (#141): its params (the
/// rows drawn, the axis count and the colour lane), its axis lane table
/// and its axis range table over the chart's `parallel` axes, bound with
/// `value_map` (the series' colourbar map when a colour column is named,
/// the renderer's neutral map otherwise). The rows are the shortest axis
/// column (and colour column): a row with a value missing in one column
/// is not drawn past the shortest, as a line's `min(x, y)` is. The columns
/// are data, so they are resolved through `lookup` and read on the GPU;
/// nothing per row is here.
#[allow(clippy::too_many_arguments)]
pub(super) fn build_parallel_data(
    device: &wgpu::Device,
    ledger: &Arc<GpuLedger>,
    layout: &wgpu::BindGroupLayout,
    pool_buffer: &wgpu::Buffer,
    value_map: &data_render::PointValueMapBuffers,
    config: &Config,
    series: &SeriesConfig,
    mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
) -> Result<data_render::ParallelData> {
    let invalid = |reason: crate::RuleKind| FiggyError::InvalidSeriesConfig {
        series_id: series.series_id.clone(),
        kind: reason,
    };
    let (Some(parallel), Some(options)) = (series.render_type.parallel(), config.parallel()) else {
        return Err(invalid(crate::RuleKind::ParallelSeriesNotParallel));
    };
    if parallel.columns.len() != options.axes.len() || parallel.columns.len() < 2 {
        return Err(invalid(crate::RuleKind::ParallelSeriesColumnCount));
    }
    let lane = |handle: ColumnHandle| -> Result<u32> {
        if !handle.offset.is_multiple_of(4) {
            return Err(invalid(crate::RuleKind::ParallelColumnAlignment));
        }
        u32::try_from(handle.offset / 4)
            .map_err(|_| invalid(crate::RuleKind::ParallelColumnLaneOverflow))
    };
    let mut rows = usize::MAX;
    for column in &parallel.columns {
        rows = rows.min(lookup(column)?.len_values);
    }
    let (color_lane, flags) = match parallel.color_column.as_deref() {
        Some(column) => {
            let handle = lookup(column)?;
            rows = rows.min(handle.len_values);
            (lane(handle)?, data_render::PARALLEL_COLOR)
        }
        None => (0, 0),
    };
    let params = data_render::ParallelParamsGpu {
        rows: u32::try_from(rows)
            .map_err(|_| invalid(crate::RuleKind::ParallelRowCountOverflow))?,
        axes: u32::try_from(parallel.columns.len())
            .map_err(|_| invalid(crate::RuleKind::ParallelAxisCountOverflow))?,
        color_lane,
        flags,
    };
    data_render::create_parallel_data_bind_group(
        device,
        ledger,
        layout,
        pool_buffer,
        value_map,
        &params,
        |push| {
            for (column, axis) in parallel.columns.iter().zip(&options.axes) {
                push(
                    lane(lookup(column)?)?,
                    data_render::ParallelAxisGpu::from_axis(axis),
                );
            }
            Ok(())
        },
    )
}

/// A tree series' group 3 (#646): its tree column's record, its distance
/// column, its params at display `scale` and its collapsed rows, with the
/// picked node `selected`.
#[allow(clippy::too_many_arguments)]
pub(super) fn build_tree_data(
    device: &wgpu::Device,
    ledger: &Arc<GpuLedger>,
    layout: &wgpu::BindGroupLayout,
    pool_buffer: &wgpu::Buffer,
    pool: &ColumnPool,
    series: &SeriesConfig,
    tree: &model::hierarchy::TreeSeries,
    scale: f32,
    selected: Option<u32>,
    mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
) -> Result<data_render::TreeData> {
    use model::hierarchy::{TreeDepth, TreeNodeSet, TreeShape};
    let invalid = |reason: crate::RuleKind| FiggyError::InvalidSeriesConfig {
        series_id: series.series_id.clone(),
        kind: reason,
    };
    let lane = |handle: &ColumnHandle| -> Result<u32> {
        u32::try_from(handle.offset / 4).map_err(|_| FiggyError::GpuResourceLimit {
            resource: "tree column lane",
            requested: handle.offset / 4,
            limit: u64::from(u32::MAX),
        })
    };
    let tree_id = tree.tree_column(series);
    let resident = pool
        .tree(tree_id)
        .ok_or_else(|| invalid(crate::RuleKind::TreeMissing))?;
    let stats = resident.stats();
    let record = resident
        .record()
        .ok_or_else(|| invalid(crate::RuleKind::TreeMissing))?;
    let mut nodes = stats.nodes;
    let mut flags = 0;
    let mut distance_base = 0;
    let mut tip_depth = [stats.max_depth as f32, 0.0];
    if tree.depth == TreeDepth::Distance {
        let column = tree
            .distance_column(series)
            .ok_or_else(|| invalid(crate::RuleKind::TreeDistanceColumn))?;
        let handle = lookup(column)?;
        nodes = nodes.min(u32::try_from(handle.len_values).unwrap_or(u32::MAX));
        distance_base = lane(&handle)?;
        flags |= data_render::TREE_DISTANCE;
        // The deepest tip is the column's largest finite value: a display
        // parameter from the column's statistics (rule 1).
        let max = pool.slot(column).map_or(0.0, |slot| slot.max);
        let (hi, lo) = crate::data::split_f64_to_f32_pair(if max.is_finite() { max } else { 0.0 });
        tip_depth = [hi, lo];
    }
    if tree.shape == TreeShape::Slanted {
        flags |= data_render::TREE_SLANTED;
    }
    if tree.depth_axis == model::hierarchy::TreeAxis::Y {
        flags |= data_render::TREE_DEPTH_ON_Y;
    }
    if tree.align_tips {
        flags |= data_render::TREE_ALIGN_TIPS;
    }
    if tree.tip_leaders.is_some() {
        flags |= data_render::TREE_LEADERS;
    }
    let line_color = tree.line.line_color;
    let (node_radius_px, node_color) = match &tree.nodes {
        Some(dots) => {
            flags |= match dots.on {
                TreeNodeSet::Leaves => data_render::TREE_NODES_LEAVES,
                TreeNodeSet::Internal => data_render::TREE_NODES_INTERNAL,
                _ => data_render::TREE_NODES_LEAVES | data_render::TREE_NODES_INTERNAL,
            };
            (
                dots.radius_px * scale,
                super::style::premul_rgba(dots.color.unwrap_or(line_color)),
            )
        }
        None => (0.0, [0.0; 4]),
    };
    let collapsed: &[u32] = tree.collapsed.as_deref().unwrap_or(&[]);
    // Colours by node (#664): the index column's lane and rows, the table
    // after the collapsed rows. The wedge is its node's colour times the
    // fill alpha unless the series sets its own.
    let mut wedge_color = super::style::premul_rgba(tree.effective_wedge_color());
    let (mut color_base, mut color_rows) = (0, 0);
    let palette: &[crate::Color] = match &tree.node_colors {
        Some(colors) => {
            let handle = lookup(&colors.column)?;
            color_base = lane(&handle)?;
            color_rows = u32::try_from(handle.len_values).unwrap_or(u32::MAX);
            flags |= data_render::TREE_NODE_COLORS;
            if tree.nodes.as_ref().is_some_and(|dots| dots.color.is_none()) {
                flags |= data_render::TREE_DOTS_BY_NODE;
            }
            if tree.wedge_color.is_none() {
                flags |= data_render::TREE_WEDGE_BY_NODE;
                wedge_color = [model::data_config::DataLineStyleConfig::DEFAULT_FILL_ALPHA; 4];
            }
            &colors.table
        }
        None => &[],
    };
    let params = data_render::TreeParamsGpu {
        nodes,
        record_base: lane(&record)?,
        distance_base,
        flags,
        collapsed: u32::try_from(collapsed.len()).map_err(|_| FiggyError::GpuResourceLimit {
            resource: "tree collapsed table",
            requested: collapsed.len() as u64,
            limit: u64::from(u32::MAX),
        })?,
        selected: selected.unwrap_or(u32::MAX),
        max_depth: stats.max_depth,
        node_radius_px,
        tip_depth,
        color_base,
        colors: u32::try_from(palette.len()).map_err(|_| FiggyError::GpuResourceLimit {
            resource: "tree colour table",
            requested: palette.len() as u64,
            limit: u64::from(u32::MAX),
        })?,
        node_color,
        wedge_color,
        color_rows,
        _pad: [0; 3],
    };
    data_render::create_tree_data_bind_group(
        device,
        ledger,
        layout,
        pool_buffer,
        &params,
        collapsed,
        palette
            .iter()
            .map(|&color| super::style::premul_rgba(color)),
    )
}

#[cfg(feature = "bar")]
pub(super) fn category_bar_lanes<'c>(
    config: &Config,
    group: impl IntoIterator<Item = &'c SeriesConfig>,
    series: &SeriesConfig,
    mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
    push: &mut dyn FnMut(u32),
) -> Result<()> {
    visit_category_bar_members(config, group, series, &mut lookup, |_, _, _, lane| {
        push(lane);
        Ok(())
    })
    .map(|_| ())
}

/// The params `series`, a category bar series of the panel `config` whose
/// bar group is `group` (the panel's category bar series in order), draws
/// with: its place in the group and the group's size, its own position
/// column lane, the group layout of `config.bar_groups` (already in render
/// pixels) and its corner radius and emphasis at `display_scale`. The
/// members' value column lanes are the series' lane table
/// ([`category_bar_lanes`]), sized by the group: a group holds any number
/// of series (#107 R3).
///
/// The columns are data, so they are checked here against the pool's
/// statistics: every column holds one value per category, and a percent
/// stack's value columns hold no negative value (`min_of`, the pool's
/// minimum; the error names the member series that has one, whichever
/// member is being prepared). `lookup` resolves a column to its handle.
#[cfg(feature = "bar")]
pub(super) fn category_bar_params<'c>(
    config: &Config,
    group: impl IntoIterator<Item = &'c SeriesConfig>,
    series: &SeriesConfig,
    slots: crate::renderer::BarSlotScope<'_>,
    display_scale: f32,
    mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
    pool: &ColumnPool,
) -> Result<data_render::CategoryBarParamsGpu> {
    let min_of = |id: &str| pool.slot(id).map(|slot| slot.min);
    use crate::data_config::{CategoryBarDirection, CategoryBarMode};
    let invalid = |reason: crate::RuleKind| FiggyError::InvalidSeriesConfig {
        series_id: series.series_id.clone(),
        kind: reason,
    };
    let bars = series
        .render_type
        .category_bars()
        .ok_or_else(|| invalid(crate::RuleKind::NotCategoryBars))?;
    let groups = config.effective_bar_groups();
    let n = category_bar_count(config, series)?;
    let mut params: data_render::CategoryBarParamsGpu = bytemuck::Zeroable::zeroed();
    let mut member = None;
    let members = visit_category_bar_members(
        config,
        group,
        series,
        &mut lookup,
        |index, item, values, _| {
            // The shader stacks a category's positive shares of its total; a
            // negative value would enter the total but not the stack and push
            // the shares past 100, so the pool's minimum refuses it here.
            if groups.mode == CategoryBarMode::PercentStacked
                && min_of(values).is_some_and(|min| min < 0.0)
            {
                return Err(FiggyError::InvalidSeriesConfig {
                    series_id: item.series_id.clone(),
                    kind: crate::RuleKind::PercentStackedNegative {
                        column: values.to_string(),
                        series_id: item.series_id.clone(),
                    },
                });
            }
            if item.series_id == series.series_id {
                member = Some(index);
            }
            Ok(())
        },
    )?;
    let member = member.ok_or_else(|| invalid(crate::RuleKind::NotInBarGroup))?;
    let members = u32::try_from(members).map_err(|_| FiggyError::GpuResourceLimit {
        resource: "category bar group members",
        requested: members as u64,
        limit: u64::from(u32::MAX),
    })?;
    let (positions, _) = series.category_bar_columns(groups.direction);
    params.positions = category_bar_lane(series, &lookup(positions)?, positions, n)?;
    params.count = n as u32;
    params.member = member as u32;
    params.members = members;
    params.mode = match groups.mode {
        CategoryBarMode::Grouped => data_render::CATEGORY_BAR_MODE_GROUPED,
        CategoryBarMode::Stacked => data_render::CATEGORY_BAR_MODE_STACKED,
        CategoryBarMode::PercentStacked => data_render::CATEGORY_BAR_MODE_PERCENT,
        CategoryBarMode::Superimposed => data_render::CATEGORY_BAR_MODE_SUPERIMPOSED,
        // #551: a variant this renderer does not know; covered by
        // `CategoryBarMode::ALL`.
        _ => {
            return Err(FiggyError::internal(
                "a category bar mode this renderer does not know",
            ));
        }
    };
    params.horizontal = u32::from(groups.direction == CategoryBarDirection::Horizontal);
    params.gap_px = groups.bar_gap.max(0.0);
    if let Some(fraction) = groups.bar_gap_fraction {
        params.gap_fraction = fraction;
        params.flags |= data_render::CATEGORY_FLAG_GAP_FRACTION;
    }
    let (hi, lo) = crate::data::split_f64_to_f32_pair(groups.effective_baseline());
    params.baseline = [hi, lo];
    params.group_width = groups.group_width.clamp(0.0, 1.0);
    params.corner_radius_px = bars.style.corner_radius.max(0.0) * display_scale;
    params.emphasis = bars.style.emphasis_brightness;
    [params.pattern, params.pattern_color] =
        data_render::fill_pattern_lanes(bars.style.pattern.as_ref());
    params.scale = display_scale;
    params.seed = crate::sketch::fnv1a(&series.series_id);
    params.slot_half = data_render::CATEGORY_SLOT_HALF;
    params.wedge = u32::from(config.polar().is_some());
    // The category axis' shared inverse order table (#647); 0 for none.
    let category_axis = match groups.direction {
        CategoryBarDirection::Vertical => &config.bottom_x,
        CategoryBarDirection::Horizontal => &config.left_y,
    };
    params.category_order = category_order_lane(pool, category_axis)?.unwrap_or(0);
    params.stack_order = match groups.stack_order {
        crate::data_config::StackOrder::Series => data_render::CATEGORY_STACK_SERIES,
        crate::data_config::StackOrder::Ascending => data_render::CATEGORY_STACK_ASCENDING,
        // #551: an order this renderer does not know; covered by
        // `StackOrder::ALL`.
        _ => {
            return Err(FiggyError::internal(
                "a stack order this renderer does not know",
            ));
        }
    };
    params.place(slots.of(&series.series_id))?;
    Ok(params)
}

/// The error record (`bar_errors.wgsl`, #902) a category or range bar
/// series with error bars appends to its lane table, last: the lower and
/// the upper error column's lanes (`lane` checks each against the series'
/// rows), the stem width, the cap half length and the cap stroke width at
/// `display_scale`, and the premultiplied colour, as `f32` bits. `None`
/// for a series without error bars, which appends nothing. The style is
/// configuration (one record per series); the error values stay in the
/// pool.
#[cfg(feature = "bar")]
pub(super) fn bar_error_record(
    errors: Option<&crate::data_config::BarErrors>,
    display_scale: f32,
    mut lane: impl FnMut(&str) -> Result<u32>,
) -> Result<Option<[u32; data_render::BAR_ERROR_RECORD]>> {
    let Some(errors) = errors else {
        return Ok(None);
    };
    let (lower, upper) = errors.columns();
    let model::internal::fields::DataErrorBarStyleConfigFields {
        error_bar_color,
        error_bar_width,
        error_bar_cap_size,
        cap_width,
        // The model refuses per-point styles on bar error bars.
        error_bar_style_table: _,
        error_bar_style_index_column: _,
        error_bar_style_overrides: _,
    } = model::internal::fields::data_error_bar_style_config(&errors.style);
    let a = error_bar_color.a.clamp(0.0, 1.0);
    let px = |v: f32| (v.max(0.0) * display_scale).to_bits();
    Ok(Some([
        lane(lower)?,
        lane(upper)?,
        px(*error_bar_width),
        px(*error_bar_cap_size),
        px(*cap_width),
        (error_bar_color.r * a).to_bits(),
        (error_bar_color.g * a).to_bits(),
        (error_bar_color.b * a).to_bits(),
        a.to_bits(),
    ]))
}

/// [`bar_error_record`] of category bar series `series`, its columns
/// checked against its categories.
#[cfg(feature = "bar")]
pub(super) fn category_bar_error_record(
    config: &Config,
    series: &SeriesConfig,
    display_scale: f32,
    mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
) -> Result<Option<[u32; data_render::BAR_ERROR_RECORD]>> {
    let errors = series
        .render_type
        .category_bars()
        .and_then(|bars| bars.errors.as_ref());
    if errors.is_none() {
        return Ok(None);
    }
    let n = category_bar_count(config, series)?;
    bar_error_record(errors, display_scale, |id| {
        category_bar_lane(series, &lookup(id)?, id, n)
    })
}

/// The lane table words a category bar series with a letter (#671) adds
/// after its group's value lanes: its segment count, then four `f32` words
/// per segment of the letter's outline (`bar_letter_entry.wgsl`). 0 for a
/// series without a letter. A letter the bundled face has no outline for
/// is refused.
#[cfg(feature = "bar")]
pub(super) fn category_bar_letter_words(series: &SeriesConfig) -> Result<usize> {
    let Some(_letter) = series.render_type.category_bars().and_then(|b| b.letter) else {
        return Ok(0);
    };
    #[cfg(feature = "sequence")]
    {
        let (count, _) =
            crate::text_render::letter_outline(_letter, &mut |_| {}).ok_or_else(|| {
                FiggyError::InvalidSeriesConfig {
                    series_id: series.series_id.clone(),
                    kind: crate::RuleKind::CategoryBarLetter,
                }
            })?;
        Ok(1 + count.saturating_mul(4))
    }
    // The model refuses a letter without the `sequence` feature.
    #[cfg(not(feature = "sequence"))]
    Err(FiggyError::InvalidSeriesConfig {
        series_id: series.series_id.clone(),
        kind: crate::RuleKind::FeatureDisabled {
            feature: "sequence".into(),
        },
    })
}

/// Pushes the words [`category_bar_letter_words`] counts.
#[cfg(feature = "bar")]
pub(super) fn push_category_bar_letter(series: &SeriesConfig, push: &mut dyn FnMut(u32)) {
    #[cfg(feature = "sequence")]
    if let Some(letter) = series.render_type.category_bars().and_then(|b| b.letter) {
        let mut segments = 0u32;
        let _ = crate::text_render::letter_outline(letter, &mut |_| segments += 1);
        push(segments);
        crate::text_render::letter_outline(letter, &mut |segment| {
            segment.iter().for_each(|v| push(v.to_bits()));
        });
    }
    #[cfg(not(feature = "sequence"))]
    let _ = (series, push);
}

/// The params, the lane table and the vertex count a box plot series of the
/// panel `config` draws with: `group` is the panel's box plot series in order, `pool` the
/// column pool its record and outlier column live in, `lookup` resolves a
/// member column to its handle (so the panel's column fingerprint covers
/// them).
///
/// The record is data, so it is checked here against the pool: it is a
/// box plot record with one row per category, and the outlier column, when
/// the series names one, is a ragged column with one group per category.
/// The lane table is the record's field lanes in schema order
/// (`BOX_LANE_ABSENT` for an absent optional field), the outlier values and
/// offsets lanes, the group count and the longest group
/// (SHADER_COMMON.md §5.15); the box group holds any number of series
/// (#107 R3), each reading only its own record; the group layout of `config.bar_groups` is
/// already in render pixels (the display config is scaled) and the corner
/// radius is scaled to `display_scale`.
#[cfg(feature = "bar")]
pub(super) fn box_plot_params<'c>(
    config: &Config,
    group: impl IntoIterator<Item = &'c SeriesConfig>,
    series: &SeriesConfig,
    slots: crate::renderer::BarSlotScope<'_>,
    display_scale: f32,
    pool: &ColumnPool,
    mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
) -> Result<(
    data_render::CategoryBarParamsGpu,
    [u32; data_render::BOX_PLOT_LANES],
    u32,
)> {
    use crate::data_config::CategoryBarDirection;
    use data_render::{
        BOX_LANE_ABSENT, BOX_LANE_MAX_GROUP, BOX_LANE_OUTLIER_GROUPS, BOX_LANE_OUTLIER_OFFSETS,
        BOX_LANE_OUTLIER_VALUES, BOX_PLOT_BASE_VERTICES, BOX_PLOT_LANES, BOX_PLOT_QUAD_VERTICES,
    };
    let invalid = |reason: crate::RuleKind| FiggyError::InvalidSeriesConfig {
        series_id: series.series_id.clone(),
        kind: reason,
    };
    let boxes = series
        .render_type
        .box_plot()
        .ok_or_else(|| invalid(crate::RuleKind::NotBoxPlot))?;
    let groups = config.effective_bar_groups();
    let (positions, record_id) = series.box_plot_columns();
    // On a numeric position axis (#900) the boxes are the rows of the
    // positions column; on a categorical one, the categories.
    let positions = lookup(positions)?;
    let n = match category_bar_categories(config) {
        Some(categories) => categories.len(),
        None if boxes.slot_width.is_some() || boxes.slot_decades.is_some() => positions.len_values,
        None => return Err(invalid(crate::RuleKind::BoxPlotsAxis)),
    };
    let lane = |handle: &ColumnHandle| -> Result<u32> {
        u32::try_from(handle.offset / 4).map_err(|_| FiggyError::GpuResourceLimit {
            resource: "box plot column lane",
            requested: handle.offset / 4,
            limit: u64::from(u32::MAX),
        })
    };
    let mut params: data_render::CategoryBarParamsGpu = bytemuck::Zeroable::zeroed();
    let mut lanes = [0u32; BOX_PLOT_LANES];
    fn set(lanes: &mut [u32; BOX_PLOT_LANES], k: u32, value: u32) {
        lanes[k as usize] = value;
    }
    if record_id.is_empty() {
        // A violin without boxes: every record field is absent, so no box
        // draws or picks.
        for k in 0..data_render::BOX_PLOT_RECORD.len() {
            set(&mut lanes, k as u32, BOX_LANE_ABSENT);
        }
    } else {
        let record = pool.record(record_id).ok_or_else(|| {
            invalid(crate::RuleKind::BoxPlotRecordNotResident {
                id: record_id.to_string(),
            })
        })?;
        if record.slot().schema != data_render::BOX_PLOT_RECORD {
            return Err(invalid(crate::RuleKind::NotBoxPlotRecord {
                id: record_id.to_string(),
            }));
        }
        if record.slot().len as usize != n {
            return Err(invalid(crate::RuleKind::BoxPlotRecordRows {
                id: record_id.to_string(),
                rows: u64::from(record.slot().len),
                categories: n as u64,
            }));
        }
        for k in 0..data_render::BOX_PLOT_RECORD.len() {
            let value = match record.slot().fields[k].as_deref() {
                Some(member) => lane(&lookup(member)?)?,
                None => BOX_LANE_ABSENT,
            };
            set(&mut lanes, k as u32, value);
        }
    }
    // A violin narrows the box to its share of the slot and its curves
    // lift the value label past them.
    let width = boxes.violin.as_ref().map_or(1.0, |violin| violin.box_width);
    set(&mut lanes, data_render::BOX_LANE_BOX_WIDTH, width.to_bits());
    for k in 0..4 {
        set(
            &mut lanes,
            data_render::BOX_LANE_VIOLIN_CURVES + k,
            BOX_LANE_ABSENT,
        );
    }
    for (h, (_, half)) in boxes.violin.iter().flat_map(|v| v.halves()).enumerate() {
        let ragged = violin_curve(series, pool, &half.curve, n)?;
        let base = data_render::BOX_LANE_VIOLIN_CURVES + 2 * h as u32;
        set(&mut lanes, base, lane(&lookup(&ragged.slot().values)?)?);
        set(
            &mut lanes,
            base + 1,
            lane(&lookup(&ragged.slot().offsets)?)?,
        );
    }
    let mut max_group = 0u32;
    match boxes.outliers.as_deref() {
        Some(id) => {
            let ragged = pool.ragged(id).ok_or_else(|| {
                invalid(crate::RuleKind::BoxPlotOutliersNotResident { id: id.to_string() })
            })?;
            if ragged.slot().groups as usize != n {
                return Err(invalid(crate::RuleKind::BoxPlotOutlierGroups {
                    id: id.to_string(),
                    groups: u64::from(ragged.slot().groups),
                    categories: n as u64,
                }));
            }
            set(
                &mut lanes,
                BOX_LANE_OUTLIER_VALUES,
                lane(&lookup(&ragged.slot().values)?)?,
            );
            set(
                &mut lanes,
                BOX_LANE_OUTLIER_OFFSETS,
                lane(&lookup(&ragged.slot().offsets)?)?,
            );
            set(&mut lanes, BOX_LANE_OUTLIER_GROUPS, ragged.slot().groups);
            max_group = ragged.stats().max_group;
            set(&mut lanes, BOX_LANE_MAX_GROUP, max_group);
        }
        None => {
            set(&mut lanes, BOX_LANE_OUTLIER_VALUES, BOX_LANE_ABSENT);
            set(&mut lanes, BOX_LANE_OUTLIER_OFFSETS, BOX_LANE_ABSENT);
        }
    }
    let mut member = None;
    let mut members = 0usize;
    for item in group {
        if item.render_type.box_plot().is_none() {
            continue;
        }
        if item.series_id == series.series_id {
            member = Some(members);
        }
        members += 1;
    }
    let member = member.ok_or_else(|| invalid(crate::RuleKind::NotInBoxGroup))?;
    if positions.len_values != n {
        return Err(invalid(crate::RuleKind::BoxPlotPositions {
            column: series.x_column.clone(),
            len: positions.len_values as u64,
            categories: n as u64,
        }));
    }
    params.positions = lane(&positions)?;
    params.count = n as u32;
    params.member = member as u32;
    params.members = members as u32;
    params.mode = data_render::CATEGORY_BAR_MODE_GROUPED;
    params.horizontal = u32::from(groups.direction == CategoryBarDirection::Horizontal);
    // The box gap is already in render pixels: `Config::scaled` scales
    // `bar_groups.bar_gap` with the display config, as for category bars.
    params.gap_px = groups.bar_gap.max(0.0);
    params.group_width = groups.group_width.clamp(0.0, 1.0);
    params.corner_radius_px = boxes.style.corner_radius.max(0.0) * display_scale;
    params.emphasis = boxes.style.emphasis_brightness;
    params.scale = display_scale;
    params.seed = crate::sketch::fnv1a(&series.series_id);
    set_position_slot(&mut params, boxes.slot_width, boxes.slot_decades);
    params.place(slots.of(&series.series_id))?;
    let vertices = max_group
        .checked_mul(BOX_PLOT_QUAD_VERTICES)
        .and_then(|v| v.checked_add(BOX_PLOT_BASE_VERTICES))
        .ok_or_else(|| invalid(crate::RuleKind::BoxOutlierGroupTooLong))?;
    Ok((params, lanes, vertices))
}

/// The ragged curve `id` of a violin half of `series`: resident, with one
/// group per category of the `n`.
#[cfg(feature = "bar")]
fn violin_curve<'p>(
    series: &SeriesConfig,
    pool: &'p ColumnPool,
    id: &str,
    n: usize,
) -> Result<crate::data_render::column_pool::RaggedRef<'p>> {
    let invalid = |reason: crate::RuleKind| FiggyError::InvalidSeriesConfig {
        series_id: series.series_id.clone(),
        kind: reason,
    };
    let ragged = pool
        .ragged(id)
        .ok_or_else(|| invalid(crate::RuleKind::ViolinCurveNotResident { id: id.to_string() }))?;
    if ragged.slot().groups as usize != n {
        return Err(invalid(crate::RuleKind::ViolinCurveGroups {
            id: id.to_string(),
            groups: u64::from(ragged.slot().groups),
            categories: n as u64,
        }));
    }
    Ok(ragged)
}

/// The params, the lane table and the segment count a box plot series'
/// violin draws, picks and highlights with: the box group's layout (its
/// params, with the series' category position column), the half count,
/// the first half's segment count and, per half, its side, its curve's
/// values and offsets lanes, its group and value counts, its density lane
/// and its density scale (SHADER_COMMON.md §5.19). One instance per curve
/// value: an instance at a group's last value draws nothing.
///
/// The columns are data, so they are checked here against the pool: each
/// curve is a ragged column with one group per category, and its density
/// column holds one value per curve value.
#[cfg(feature = "bar")]
pub(super) fn violin_params<'c>(
    config: &Config,
    group: impl IntoIterator<Item = &'c SeriesConfig>,
    series: &SeriesConfig,
    slots: crate::renderer::BarSlotScope<'_>,
    display_scale: f32,
    pool: &ColumnPool,
    mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
) -> Result<(
    data_render::CategoryBarParamsGpu,
    [u32; data_render::VIOLIN_LANES],
    u32,
)> {
    use crate::data_config::ViolinSide;
    use data_render::{
        VIOLIN_HALF_BASE, VIOLIN_HALF_LANES, VIOLIN_LANE_FIRST_SEGMENTS, VIOLIN_LANE_HALVES,
        VIOLIN_LANES, VIOLIN_SIDE_BOTH, VIOLIN_SIDE_HIGH, VIOLIN_SIDE_LOW,
    };
    let invalid = |reason: crate::RuleKind| FiggyError::InvalidSeriesConfig {
        series_id: series.series_id.clone(),
        kind: reason,
    };
    let boxes = series
        .render_type
        .box_plot()
        .ok_or_else(|| invalid(crate::RuleKind::NotBoxPlot))?;
    let violin = boxes
        .violin
        .as_ref()
        .ok_or_else(|| invalid(crate::RuleKind::NoViolin))?;
    let (mut params, _, _) = box_plot_params(
        config,
        group,
        series,
        slots,
        display_scale,
        pool,
        &mut lookup,
    )?;
    let n = params.count as usize;
    let lane = |handle: &ColumnHandle| -> Result<u32> {
        u32::try_from(handle.offset / 4).map_err(|_| FiggyError::GpuResourceLimit {
            resource: "violin column lane",
            requested: handle.offset / 4,
            limit: u64::from(u32::MAX),
        })
    };
    let mut lanes = [0u32; VIOLIN_LANES];
    let mut segments = 0u32;
    for (h, (side, half)) in violin.halves().enumerate() {
        let ragged = violin_curve(series, pool, &half.curve, n)?;
        let values = ragged.stats().total;
        let density = lookup(&half.density)?;
        if density.len_values != values as usize {
            return Err(invalid(crate::RuleKind::ViolinDensityLength {
                column: half.density.clone(),
                len: density.len_values as u64,
                values: u64::from(values),
                curve: half.curve.clone(),
            }));
        }
        let count = values;
        let base = VIOLIN_HALF_BASE + h * VIOLIN_HALF_LANES;
        lanes[base] = match side {
            ViolinSide::Both => VIOLIN_SIDE_BOTH,
            ViolinSide::Low => VIOLIN_SIDE_LOW,
            ViolinSide::High => VIOLIN_SIDE_HIGH,
        };
        lanes[base + 1] = lane(&lookup(&ragged.slot().values)?)?;
        lanes[base + 2] = lane(&lookup(&ragged.slot().offsets)?)?;
        lanes[base + 3] = ragged.slot().groups;
        lanes[base + 4] = count;
        lanes[base + 5] = lane(&density)?;
        lanes[base + 6] = (half.density_scale as f32).to_bits();
        if h == 0 {
            lanes[VIOLIN_LANE_FIRST_SEGMENTS] = count;
        }
        segments = segments
            .checked_add(count)
            .ok_or_else(|| invalid(crate::RuleKind::ViolinCurvesTooLong))?;
        lanes[VIOLIN_LANE_HALVES] = h as u32 + 1;
    }
    // Every instance reads its category through the curve, not the params.
    params.count = n as u32;
    Ok((params, lanes, segments))
}

/// The params and the point count a box plot series' raw points draw with:
/// the box group's layout with `positions` the points' category position
/// column and `count` its rows where both point columns have a value, and
/// a lane table holding the values lane.
#[cfg(feature = "bar")]
pub(super) fn box_points_params<'c>(
    config: &Config,
    group: impl IntoIterator<Item = &'c SeriesConfig>,
    series: &SeriesConfig,
    slots: crate::renderer::BarSlotScope<'_>,
    display_scale: f32,
    pool: &ColumnPool,
    mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
) -> Result<(data_render::CategoryBarParamsGpu, [u32; 1])> {
    let invalid = |reason: crate::RuleKind| FiggyError::InvalidSeriesConfig {
        series_id: series.series_id.clone(),
        kind: reason,
    };
    let points = series
        .render_type
        .box_plot()
        .and_then(|b| b.points.as_ref())
        .ok_or_else(|| invalid(crate::RuleKind::NoBoxPoints))?;
    let (mut params, _, _) = box_plot_params(
        config,
        group,
        series,
        slots,
        display_scale,
        pool,
        &mut lookup,
    )?;
    let positions = lookup(&points.positions)?;
    let values = lookup(&points.values)?;
    let lane = |handle: &ColumnHandle| -> Result<u32> {
        u32::try_from(handle.offset / 4).map_err(|_| FiggyError::GpuResourceLimit {
            resource: "box points column lane",
            requested: handle.offset / 4,
            limit: u64::from(u32::MAX),
        })
    };
    let count = positions.len_values.min(values.len_values);
    params.positions = lane(&positions)?;
    params.count = u32::try_from(count).map_err(|_| FiggyError::GpuResourceLimit {
        resource: "box points",
        requested: count as u64,
        limit: u64::from(u32::MAX),
    })?;
    Ok((params, [lane(&values)?]))
}

/// The group 3 and style map a box plot series' violin (`points` false) or
/// raw points (`points` true) of the panel `config` are drawn, picked and
/// highlighted with at `display_scale`, their instance count (curve
/// segments, or points) and their category count, which the violin pick
/// tests one by one (#445). Every pass builds it here, so they all see the
/// same bodies and points.
#[allow(clippy::too_many_arguments)]
#[cfg(feature = "bar")]
pub(super) fn box_extras_data<'c>(
    device: &wgpu::Device,
    ledger: &std::sync::Arc<crate::gpu_memory::GpuLedger>,
    data_bgl: &wgpu::BindGroupLayout,
    style_map_bgl: &wgpu::BindGroupLayout,
    pool_buffer: &wgpu::Buffer,
    pool: &ColumnPool,
    config: &Config,
    group: impl IntoIterator<Item = &'c SeriesConfig>,
    series: &SeriesConfig,
    slots: crate::renderer::BarSlotScope<'_>,
    display_scale: f32,
    lookup: impl FnMut(&str) -> Result<ColumnHandle>,
    points: bool,
) -> Result<(data_render::CategoryBarData, u32, u32)> {
    let boxes = series
        .render_type
        .box_plot()
        .ok_or_else(|| FiggyError::InvalidSeriesConfig {
            series_id: series.series_id.clone(),
            kind: crate::RuleKind::NotBoxPlot,
        })?;
    let create = |params: &data_render::CategoryBarParamsGpu, lanes: &[u32], style_map| {
        data_render::create_category_bar_data_bind_group(
            device,
            ledger,
            data_bgl,
            pool_buffer,
            params,
            lanes.len(),
            |push| {
                lanes.iter().for_each(|&lane| push(lane));
                Ok(())
            },
            style_map,
        )
    };
    if points {
        let (params, lanes) =
            box_points_params(config, group, series, slots, display_scale, pool, lookup)?;
        let style = boxes
            .points
            .as_ref()
            .ok_or(FiggyError::internal("checked by box_points_params"))?;
        let style_map = crate::renderer::style::box_points_style_map(
            device,
            style_map_bgl,
            style,
            display_scale,
        )?;
        Ok((
            create(&params, &lanes, style_map)?,
            params.count,
            params.count,
        ))
    } else {
        let (params, lanes, segments) =
            violin_params(config, group, series, slots, display_scale, pool, lookup)?;
        let violin = boxes
            .violin
            .as_ref()
            .ok_or(FiggyError::internal("checked by violin_params"))?;
        let style_map = crate::renderer::style::violin_style_map(
            device,
            style_map_bgl,
            category_bar_categories(config).unwrap_or(&[]),
            boxes,
            violin,
            display_scale,
        )?;
        Ok((create(&params, &lanes, style_map)?, segments, params.count))
    }
}

/// The params and the lane table a range bar series of the panel `config`
/// draws with: `group` is the panel's range bar series in order, `lookup`
/// resolves a column to its handle (so the panel's column fingerprint
/// covers them).
///
/// The columns are data, so they are checked here against the pool: every
/// column of the series holds one value per row of its positions. The lane
/// table is the end, start, low, high, colour and progress column lanes
/// (`BOX_LANE_ABSENT` for an absent one), the colour mode and the state
/// style count (SHADER_COMMON.md §5.18); the range group holds any number
/// of series, each reading only its own columns, and any number of rows.
/// The group layout of `config.bar_groups` is already in render pixels and
/// the corner radius is scaled to `display_scale`; the slot is one category
/// on a categorical position axis and the series' `slot_width` on a
/// numeric one.
#[cfg(feature = "bar")]
pub(super) fn range_bar_params<'c>(
    config: &Config,
    group: impl IntoIterator<Item = &'c SeriesConfig>,
    series: &SeriesConfig,
    slots: crate::renderer::BarSlotScope<'_>,
    display_scale: f32,
    mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
) -> Result<(
    data_render::CategoryBarParamsGpu,
    [u32; data_render::RANGE_BAR_LANES],
    Option<[u32; data_render::BAR_ERROR_RECORD]>,
)> {
    use crate::data_config::{CategoryBarDirection, RangeColor};
    use data_render::{
        BOX_LANE_ABSENT, RANGE_BAR_LANES, RANGE_COLOR_DIRECTION, RANGE_COLOR_ROW,
        RANGE_COLOR_SINGLE, RANGE_COLOR_STATE, RANGE_LANE_COLOR, RANGE_LANE_COLOR_MODE,
        RANGE_LANE_END, RANGE_LANE_HIGH, RANGE_LANE_LOW, RANGE_LANE_PROGRESS, RANGE_LANE_START,
        RANGE_LANE_STATES,
    };
    let invalid = |reason: crate::RuleKind| FiggyError::InvalidSeriesConfig {
        series_id: series.series_id.clone(),
        kind: reason,
    };
    let bars = series
        .render_type
        .range_bars()
        .ok_or_else(|| invalid(crate::RuleKind::NotRangeBars))?;
    let groups = config.effective_bar_groups();
    let positions = lookup(&series.x_column)?;
    let n = positions.len_values;
    let mut lane = |id: &str| -> Result<u32> {
        let handle = lookup(id)?;
        if handle.len_values != n {
            return Err(FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::RangeBarColumnLength {
                    column: id.to_string(),
                    len: handle.len_values as u64,
                    positions: n as u64,
                    position_column: series.x_column.clone(),
                },
            });
        }
        u32::try_from(handle.offset / 4).map_err(|_| FiggyError::GpuResourceLimit {
            resource: "range bar column lane",
            requested: handle.offset / 4,
            limit: u64::from(u32::MAX),
        })
    };
    let mut lanes = [BOX_LANE_ABSENT; RANGE_BAR_LANES];
    lanes[RANGE_LANE_END as usize] = lane(&series.y_column)?;
    lanes[RANGE_LANE_START as usize] = lane(&bars.start)?;
    if let Some(w) = &bars.whiskers {
        lanes[RANGE_LANE_LOW as usize] = lane(&w.low)?;
        lanes[RANGE_LANE_HIGH as usize] = lane(&w.high)?;
    }
    let (mode, colour, states) = match &bars.color_by {
        RangeColor::Single => (RANGE_COLOR_SINGLE, None, 0),
        RangeColor::Direction { total, .. } => (
            RANGE_COLOR_DIRECTION,
            total.as_ref().map(|t| t.column.as_str()),
            0,
        ),
        RangeColor::State { column, styles } => {
            (RANGE_COLOR_STATE, Some(column.as_str()), styles.len())
        }
        RangeColor::ByRow { colors } => (RANGE_COLOR_ROW, None, colors.len()),
        // #551: a variant this renderer does not know; covered by
        // `RangeColor::ALL`.
        _ => {
            return Err(FiggyError::internal(
                "a range bar colouring this renderer does not know",
            ));
        }
    };
    if let Some(id) = colour {
        lanes[RANGE_LANE_COLOR as usize] = lane(id)?;
    }
    if let Some(p) = &bars.progress {
        lanes[RANGE_LANE_PROGRESS as usize] = lane(&p.column)?;
    }
    lanes[RANGE_LANE_COLOR_MODE as usize] = mode;
    lanes[RANGE_LANE_STATES as usize] =
        u32::try_from(states).map_err(|_| FiggyError::GpuResourceLimit {
            resource: "range bar state styles or row colours",
            requested: states as u64,
            limit: u64::from(u32::MAX),
        })?;
    let mut member = None;
    let mut members = 0usize;
    for item in group {
        if item.render_type.range_bars().is_none() {
            continue;
        }
        if item.series_id == series.series_id {
            member = Some(members);
        }
        members += 1;
    }
    let member = member.ok_or_else(|| invalid(crate::RuleKind::NotInRangeGroup))?;
    let count = u32::try_from(n).map_err(|_| FiggyError::GpuResourceLimit {
        resource: "range bar rows",
        requested: n as u64,
        limit: u64::from(u32::MAX),
    })?;
    let mut params: data_render::CategoryBarParamsGpu = bytemuck::Zeroable::zeroed();
    params.positions =
        u32::try_from(positions.offset / 4).map_err(|_| FiggyError::GpuResourceLimit {
            resource: "range bar column lane",
            requested: positions.offset / 4,
            limit: u64::from(u32::MAX),
        })?;
    params.count = count;
    params.member = member as u32;
    params.members = members as u32;
    params.mode = data_render::CATEGORY_BAR_MODE_GROUPED;
    params.horizontal = u32::from(groups.direction == CategoryBarDirection::Horizontal);
    params.gap_px = groups.bar_gap.max(0.0);
    params.group_width = groups.group_width.clamp(0.0, 1.0);
    params.corner_radius_px = bars.style.corner_radius.max(0.0) * display_scale;
    params.emphasis = bars.style.emphasis_brightness;
    [params.pattern, params.pattern_color] =
        data_render::fill_pattern_lanes(bars.style.pattern.as_ref());
    params.scale = display_scale;
    params.seed = crate::sketch::fnv1a(&series.series_id);
    // A genomic value axis (#645): the segment column of the axis the
    // values run along, x for horizontal bars, read beside the values.
    let segment = if params.horizontal != 0 {
        &series.x_segment_column
    } else {
        &series.y_segment_column
    };
    if let Some(segment) = segment {
        params.genomic_segment = lane(segment)?;
    }
    set_position_slot(&mut params, bars.slot_width, bars.slot_decades);
    params.place(slots.of(&series.series_id))?;
    let errors = bar_error_record(bars.errors.as_ref(), display_scale, &mut lane)?;
    Ok((params, lanes, errors))
}

/// Sets the slot of a range bar or box series (#900) in `params`: one
/// category without a slot; half of `width` (data units, on a linear
/// numeric axis) as a `(hi, lo)` pair, so a time axis keeps the slot's
/// edges at the positions' precision; or, with `decades` (a logarithmic
/// axis), half the slot in log2 units under `CATEGORY_FLAG_LOG_SLOT`.
#[cfg(feature = "bar")]
fn set_position_slot(
    params: &mut data_render::CategoryBarParamsGpu,
    width: Option<f64>,
    decades: Option<f64>,
) {
    params.slot_half = match (width, decades) {
        (_, Some(decades)) => {
            params.flags |= data_render::CATEGORY_FLAG_LOG_SLOT;
            [(decades * 0.5 * std::f64::consts::LOG2_10) as f32, 0.0]
        }
        (Some(width), None) => {
            let half = width * 0.5;
            let hi = half as f32;
            [hi, (half - f64::from(hi)) as f32]
        }
        (None, None) => data_render::CATEGORY_SLOT_HALF,
    };
}

/// The group 3 and style map a range bar series of the panel `config` is
/// drawn, picked, highlighted and labelled with at `display_scale`
/// ([`range_bar_params`] and [`crate::renderer::style::range_bar_style_map`]
/// bound into the category bar data layout), and its row count. Every pass
/// builds it here, so they all see the same bars.
#[allow(clippy::too_many_arguments)]
#[cfg(feature = "bar")]
pub(super) fn range_bar_data<'c>(
    device: &wgpu::Device,
    ledger: &std::sync::Arc<crate::gpu_memory::GpuLedger>,
    data_bgl: &wgpu::BindGroupLayout,
    style_map_bgl: &wgpu::BindGroupLayout,
    pool_buffer: &wgpu::Buffer,
    config: &Config,
    group: impl IntoIterator<Item = &'c SeriesConfig>,
    series: &SeriesConfig,
    slots: crate::renderer::BarSlotScope<'_>,
    display_scale: f32,
    lookup: impl FnMut(&str) -> Result<ColumnHandle>,
) -> Result<(data_render::CategoryBarData, u32)> {
    let ranges =
        series
            .render_type
            .range_bars()
            .ok_or_else(|| FiggyError::InvalidSeriesConfig {
                series_id: series.series_id.clone(),
                kind: crate::RuleKind::NotRangeBars,
            })?;
    let (params, lanes, errors) =
        range_bar_params(config, group, series, slots, display_scale, lookup)?;
    let style_map =
        crate::renderer::style::range_bar_style_map(device, style_map_bgl, ranges, display_scale)?;
    // An error record goes last (`bar_errors.wgsl`, #902).
    let record = errors.as_ref().map_or(&[][..], |r| &r[..]);
    let data = data_render::create_category_bar_data_bind_group(
        device,
        ledger,
        data_bgl,
        pool_buffer,
        &params,
        lanes.len() + record.len(),
        |push| {
            lanes.iter().chain(record).for_each(|&lane| push(lane));
            Ok(())
        },
        style_map,
    )?;
    Ok((data, params.count))
}

/// The group 3 and style map a range link series `links` of the panel
/// `config` is drawn, picked and highlighted with at `display_scale`
/// (#357), and its link count. A link series reads its bars through the
/// group 3 of the range bar series it names (`range_bar_params` of that
/// series in its `group`), so its routes join exactly the drawn bars; the
/// lane table adds its link count, its stroke width, head length and exit
/// inset in render pixels, and then its SSOT links (`from`, `to`, exit
/// offset), written straight into the mapped buffer. The table is rebuilt
/// only when the series is prepared, on an SSOT change.
#[allow(clippy::too_many_arguments)]
#[cfg(feature = "bar")]
pub(super) fn range_link_data<'c>(
    device: &wgpu::Device,
    ledger: &std::sync::Arc<crate::gpu_memory::GpuLedger>,
    data_bgl: &wgpu::BindGroupLayout,
    style_map_bgl: &wgpu::BindGroupLayout,
    pool_buffer: &wgpu::Buffer,
    config: &Config,
    group: impl IntoIterator<Item = &'c SeriesConfig> + Clone,
    links: &SeriesConfig,
    slots: crate::renderer::BarSlotScope<'_>,
    display_scale: f32,
    mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
) -> Result<(data_render::CategoryBarData, u32)> {
    use data_render::{
        RANGE_LANE_LINK_COUNT, RANGE_LANE_LINK_HEAD, RANGE_LANE_LINK_INSET, RANGE_LANE_LINK_WIDTH,
        RANGE_LINK_LANES, RANGE_LINK_STRIDE,
    };
    let invalid = |kind: crate::RuleKind| FiggyError::InvalidSeriesConfig {
        series_id: links.series_id.clone(),
        kind,
    };
    let style = links
        .render_type
        .range_links()
        .ok_or_else(|| invalid(crate::RuleKind::RangeLinkBars))?;
    let bars = group
        .clone()
        .into_iter()
        .find(|s| s.series_id == style.bars && s.render_type.range_bars().is_some())
        .ok_or_else(|| invalid(crate::RuleKind::RangeLinkBars))?;
    let ranges = bars
        .render_type
        .range_bars()
        .ok_or_else(|| invalid(crate::RuleKind::RangeLinkBars))?;
    // A link reads its bars' lanes only, not their error record.
    let (params, bar_lanes, _) =
        range_bar_params(config, group, bars, slots, display_scale, &mut lookup)?;
    let count = style.links.len();
    let too_many = || FiggyError::GpuResourceLimit {
        resource: "range links",
        requested: count as u64,
        limit: u64::from(u32::MAX),
    };
    let lane_count = count
        .checked_mul(RANGE_LINK_STRIDE)
        .and_then(|n| n.checked_add(RANGE_LINK_LANES))
        .ok_or_else(too_many)?;
    let count = u32::try_from(count).map_err(|_| too_many())?;
    let mut lanes = [0u32; RANGE_LINK_LANES];
    lanes[..bar_lanes.len()].copy_from_slice(&bar_lanes);
    lanes[RANGE_LANE_LINK_COUNT as usize] = count;
    lanes[RANGE_LANE_LINK_WIDTH as usize] = (style.width * display_scale).to_bits();
    lanes[RANGE_LANE_LINK_HEAD as usize] = (style.head * display_scale).to_bits();
    lanes[RANGE_LANE_LINK_INSET as usize] = (style.inset * display_scale).to_bits();
    let style_map =
        crate::renderer::style::range_bar_style_map(device, style_map_bgl, ranges, display_scale)?;
    let data = data_render::create_category_bar_data_bind_group(
        device,
        ledger,
        data_bgl,
        pool_buffer,
        &params,
        lane_count,
        |push| {
            lanes.iter().for_each(|&lane| push(lane));
            for link in &style.links {
                push(link.from);
                push(link.to);
                // A fraction of the predecessor's drawn length (#357): the
                // same at every scale.
                let offset = link.exit_fraction.map_or(f32::NAN, |o| o);
                push(offset.to_bits());
            }
            Ok(())
        },
        style_map,
    )?;
    Ok((data, count))
}

/// The pool lane base of `axis`' inverse category order table (#647), or
/// `None` when the axis has no order. The
/// table is made resident before anything draws or picks
/// (`Renderer::ensure_category_orders`); a missing one is an internal
/// error, never a draw in data order.
#[cfg(any(feature = "bar", feature = "tile_matrix"))]
pub(super) fn category_order_lane(
    pool: &ColumnPool,
    axis: &crate::config::AxisOptions,
) -> Result<Option<u32>> {
    let Some(order) = axis
        .category_order
        .as_ref()
        .filter(|order| !order.is_empty() && axis.categories.is_some())
    else {
        return Ok(None);
    };
    let handle = pool.order_table(order).ok_or(FiggyError::internal(
        "a category order's table is resident before it is read",
    ))?;
    crate::renderer::prepare::lane_u32(handle.offset / 4, "category order table lane").map(Some)
}

/// The counts a tile matrix series draws: its entries and the background
/// cells drawn before them.
#[cfg(feature = "tile_matrix")]
#[derive(Clone, Copy, Debug)]
pub(super) struct TileMatrixCounts {
    pub(super) entries: u32,
    pub(super) background: u32,
}

#[cfg(feature = "tile_matrix")]
impl TileMatrixCounts {
    /// The instances of its draw: the background cells, then the entries.
    pub(super) fn instances(self) -> u32 {
        self.background.saturating_add(self.entries)
    }
}

/// The group 3 and glyph table a tile matrix series of the panel `config`
/// is drawn, picked and highlighted with at `display_scale` (#648,
/// SHADER_COMMON.md §5.32), and its counts. Every pass builds it here, so
/// they all see the same cells.
///
/// The lane table is its header: the lane bases of the series' columns,
/// each checked to hold one value per entry, the colour bar's bounds and
/// the size map's domain, the gap, the categorical axes' category counts
/// and the pool lane bases of their inverse order tables (#647), the one
/// table per `category_order` the pool shares between every series and
/// track drawn on it, so reordering an axis moves the cells without
/// touching a column. The table is written straight into its mapped
/// buffer.
#[allow(clippy::too_many_arguments)]
#[cfg(feature = "tile_matrix")]
pub(super) fn tile_matrix_data(
    device: &wgpu::Device,
    ledger: &std::sync::Arc<crate::gpu_memory::GpuLedger>,
    data_bgl: &wgpu::BindGroupLayout,
    style_map_bgl: &wgpu::BindGroupLayout,
    pool_buffer: &wgpu::Buffer,
    pool: &ColumnPool,
    config: &Config,
    series: &SeriesConfig,
    display_scale: f32,
    mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
) -> Result<(data_render::CategoryBarData, TileMatrixCounts)> {
    use data_render::tile_matrix::*;
    let invalid = |kind: crate::RuleKind| FiggyError::InvalidSeriesConfig {
        series_id: series.series_id.clone(),
        kind,
    };
    let tiles = series
        .render_type
        .tile_matrix()
        .ok_or_else(|| invalid(crate::RuleKind::TileMatrixColumns))?;
    let lane_of = |handle: &ColumnHandle| {
        crate::renderer::prepare::lane_u32(handle.offset / 4, "tile matrix column lane")
    };
    let mut header = [0u32; TILE_HEADER];
    for word in [
        TILE_LANE_X,
        TILE_LANE_Y,
        TILE_LANE_GLYPH,
        TILE_LANE_COLOR,
        TILE_LANE_SIZE,
        TILE_LANE_X_ORDER,
        TILE_LANE_Y_ORDER,
    ] {
        header[word] = TILE_ABSENT;
    }
    // The entries: the index columns' length, or the first value column's
    // in the dense layout; every other column must match it.
    let mut entries: Option<usize> = None;
    let mut column = |id: &str| -> Result<u32> {
        let handle = lookup(id)?;
        match entries {
            None => entries = Some(handle.len_values),
            Some(n) if n != handle.len_values => {
                return Err(invalid(crate::RuleKind::TileMatrixColumnLength {
                    column: id.to_string(),
                    len: handle.len_values as u64,
                    entries: n as u64,
                }));
            }
            Some(_) => {}
        }
        lane_of(&handle)
    };
    let dense = tiles.dense_columns;
    if dense.is_none() {
        header[TILE_LANE_X] = column(&series.x_column)?;
        header[TILE_LANE_Y] = column(&series.y_column)?;
    }
    if let Some(id) = &tiles.glyph_column {
        header[TILE_LANE_GLYPH] = column(id)?;
    }
    let mut stops: &[Color] = &[];
    if let Some(map) = &tiles.color_map {
        header[TILE_LANE_COLOR] = column(&map.column)?;
        let bar = config
            .colorbar
            .as_ref()
            .ok_or_else(|| invalid(crate::RuleKind::TileMatrixColorMap))?;
        let colorbar = crate::renderer::prepare::colorbar_gpu(bar);
        header[TILE_LANE_FLAGS] |= TILE_FLAG_COLOR;
        if colorbar.log_z {
            header[TILE_LANE_FLAGS] |= TILE_FLAG_LOG_Z;
        }
        header[TILE_LANE_Z_MIN] = colorbar.z_min[0].to_bits();
        header[TILE_LANE_Z_MIN + 1] = colorbar.z_min[1].to_bits();
        header[TILE_LANE_Z_MAX] = colorbar.z_max[0].to_bits();
        header[TILE_LANE_Z_MAX + 1] = colorbar.z_max[1].to_bits();
        for (k, c) in colorbar.nan_color_premul.iter().enumerate() {
            header[TILE_LANE_NAN + k] = c.to_bits();
        }
        stops = bar.colormap.stops();
    }
    if let Some(map) = &tiles.size_map {
        header[TILE_LANE_SIZE] = column(&map.column)?;
        let pair = |value: f64| {
            let (hi, lo) = crate::data::split_f64_to_f32_pair(value);
            [hi.to_bits(), lo.to_bits()]
        };
        header[TILE_LANE_FLAGS] |= TILE_FLAG_SIZE;
        if matches!(map.scale, crate::data_config::SizeScale::Area) {
            header[TILE_LANE_FLAGS] |= TILE_FLAG_SIZE_AREA;
        }
        header[TILE_LANE_SIZE_MIN..TILE_LANE_SIZE_MIN + 2].copy_from_slice(&pair(map.domain_min));
        header[TILE_LANE_SIZE_MAX..TILE_LANE_SIZE_MAX + 2].copy_from_slice(&pair(map.domain_max));
        header[TILE_LANE_SIZE_FRACTIONS] = map.min_fraction.to_bits();
        header[TILE_LANE_SIZE_FRACTIONS + 1] = map.max_fraction.to_bits();
    }
    let n = entries.ok_or_else(|| invalid(crate::RuleKind::TileMatrixColumns))?;
    let too_many = |resource: &'static str, requested: u64| FiggyError::GpuResourceLimit {
        resource,
        requested,
        limit: u64::from(u32::MAX),
    };
    let count = u32::try_from(n).map_err(|_| too_many("tile matrix entries", n as u64))?;
    header[TILE_LANE_GLYPHS] = u32::try_from(tiles.glyphs.len())
        .map_err(|_| too_many("tile matrix glyphs", tiles.glyphs.len() as u64))?;
    header[TILE_LANE_STOPS] =
        u32::try_from(stops.len()).map_err(|_| too_many("colour bar stops", stops.len() as u64))?;
    if let Some(columns) = dense {
        header[TILE_LANE_FLAGS] |= TILE_FLAG_DENSE;
        header[TILE_LANE_DENSE] = columns;
    }
    header[TILE_LANE_GAP] = (tiles.cell_gap[0].max(0.0) * display_scale).to_bits();
    header[TILE_LANE_GAP + 1] = (tiles.cell_gap[1].max(0.0) * display_scale).to_bits();
    // The categorical axes: their category counts and the lane bases of
    // their shared inverse order tables in the pool (#647).
    // An overlay's series reads the axes it scales by: its own or, linked,
    // its chart's; a subplot's series its subplot's.
    let overlay = match config.layer_of_series(&series.series_id) {
        crate::LayerRef::Overlay(index) | crate::LayerRef::SubplotOverlay(_, index) => Some(index),
        _ => None,
    };
    let (x_axis, y_axis) = config.series_chart(&series.series_id).scaling_axes(overlay);
    let mut categories = [0u32; 2];
    for (k, axis) in [x_axis, y_axis].into_iter().enumerate() {
        let Some(names) = axis.categories.as_deref() else {
            continue;
        };
        categories[k] = u32::try_from(names.len())
            .map_err(|_| too_many("tile matrix axis categories", names.len() as u64))?;
        header[[TILE_LANE_X_ORDER, TILE_LANE_Y_ORDER][k]] =
            category_order_lane(pool, axis)?.unwrap_or(TILE_ABSENT);
    }
    header[TILE_LANE_X_CATEGORIES] = categories[0];
    header[TILE_LANE_Y_CATEGORIES] = categories[1];
    // The background grid: the categories of each axis, or the dense
    // layout's columns and rows.
    let mut background = 0u32;
    if let Some(color) = tiles.background {
        let columns = dense.unwrap_or(1).max(1);
        let nx = if categories[0] > 0 {
            categories[0]
        } else {
            columns
        };
        let ny = if categories[1] > 0 {
            categories[1]
        } else {
            count.div_ceil(columns)
        };
        background = nx
            .checked_mul(ny)
            .filter(|cells| cells.checked_add(count).is_some())
            .ok_or_else(|| {
                too_many(
                    "tile matrix background cells",
                    u64::from(nx) * u64::from(ny),
                )
            })?;
        header[TILE_LANE_X_CELLS] = nx;
        header[TILE_LANE_Y_CELLS] = ny;
        for (k, c) in premul_rgba(color).iter().enumerate() {
            header[TILE_LANE_BACKGROUND_COLOR + k] = c.to_bits();
        }
    }
    header[TILE_LANE_BACKGROUND] = background;
    header[TILE_LANE_LETTER_MIN] = tiles.letter_min_px.max(0.0).to_bits();
    // Each letter glyph's outline follows the header, in glyph order, four
    // words per segment (#672); a letter the bundled face has no outline
    // for is refused.
    #[allow(unused_mut)]
    let mut outline_words = 0usize;
    #[cfg(feature = "sequence")]
    for glyph in tiles.glyphs.iter() {
        if let crate::data_config::TileShape::Letter(letter) = glyph.shape {
            let (count, _) = crate::text_render::letter_outline(letter, &mut |_| {})
                .ok_or_else(|| invalid(crate::RuleKind::TileGlyphStyle))?;
            outline_words = outline_words.saturating_add(count.saturating_mul(4));
        }
    }
    let mut params: data_render::CategoryBarParamsGpu = bytemuck::Zeroable::zeroed();
    params.count = count;
    params.scale = display_scale;
    params.seed = crate::sketch::fnv1a(&series.series_id);
    let style_map = crate::renderer::style::tile_matrix_style_map(
        device,
        style_map_bgl,
        tiles,
        stops,
        display_scale,
    )?;
    let data = data_render::create_category_bar_data_bind_group(
        device,
        ledger,
        data_bgl,
        pool_buffer,
        &params,
        TILE_HEADER.saturating_add(outline_words),
        |push| {
            header.iter().for_each(|&word| push(word));
            #[cfg(feature = "sequence")]
            for glyph in tiles.glyphs.iter() {
                if let crate::data_config::TileShape::Letter(letter) = glyph.shape {
                    crate::text_render::letter_outline(letter, &mut |segment| {
                        segment.iter().for_each(|v| push(v.to_bits()));
                    });
                }
            }
            Ok(())
        },
        style_map,
    )?;
    Ok((
        data,
        TileMatrixCounts {
            entries: count,
            background,
        },
    ))
}

/// What a ribbon series draws with (#649): its group 3, its link count and
/// its vertices per link.
#[cfg(feature = "ribbon")]
pub(super) struct RibbonData {
    pub(super) data: data_render::CategoryBarData,
    pub(super) count: u32,
    pub(super) vertices: u32,
}

/// A ribbon series' group 3 (#649, SHADER_COMMON.md §5.36): the pool, a
/// params uniform holding its link count and scale, and its lane table,
/// written straight into the table's mapped buffer (`ribbon.wgsl`'s
/// `RIBBON_LANE_*`): each end's column lane bases, the colour and size map
/// columns, the flags, the pieces per curve, the curvature, the fixed
/// lanes, the widths and outline in render pixels at `display_scale`, the
/// colourbar's bounds and NaN colour, the size map, then the colourbar's
/// stops (any number). Nothing per link is written: every link is rebuilt
/// from the columns on every draw and pick. The links are the rows every
/// column of the series has; a column past them is drawn only as far.
///
/// The pieces per curve are a display parameter chosen from the chart
/// area at `display_scale` (`data_render::ribbon::ribbon_pieces`), the
/// same for the draw, its highlight and its pick.
#[cfg(feature = "ribbon")]
#[allow(clippy::too_many_arguments)]
pub(super) fn ribbon_data<'s>(
    device: &wgpu::Device,
    ledger: &std::sync::Arc<crate::gpu_memory::GpuLedger>,
    data_bgl: &wgpu::BindGroupLayout,
    style_map_bgl: &wgpu::BindGroupLayout,
    pool_buffer: &wgpu::Buffer,
    pool: &ColumnPool,
    config: &Config,
    series: &'s SeriesConfig,
    chart_series: &dyn Fn(&str) -> Option<&'s SeriesConfig>,
    display_scale: f32,
    mut lookup: impl FnMut(&str) -> Result<ColumnHandle>,
) -> Result<RibbonData> {
    use data_render::ribbon::*;
    let invalid = |kind: crate::RuleKind| FiggyError::InvalidSeriesConfig {
        series_id: series.series_id.clone(),
        kind,
    };
    let ribbon = series
        .render_type
        .ribbon()
        .ok_or_else(|| invalid(crate::RuleKind::RibbonStartColumns))?;
    ribbon
        .validate()
        .map_err(|reason| invalid(reason.into_kind()))?;
    let mut count = usize::MAX;
    let mut lane = |id: &str| -> Result<u32> {
        let handle = lookup(id)?;
        count = count.min(handle.len_values);
        u32::try_from(handle.offset / 4).map_err(|_| FiggyError::GpuResourceLimit {
            resource: "ribbon column lane",
            requested: handle.offset / 4,
            limit: u64::from(u32::MAX),
        })
    };
    let mut lanes = [0u32; RIBBON_LANES];
    // A flow series (#678, #677): its ends come from the flow column's
    // record and the node series' places.
    let flow = match &ribbon.flow {
        Some(flow) => Some(flow_input(pool, series, flow, chart_series)?),
        None => None,
    };
    let ends = match flow {
        Some(_) => None,
        None => Some(ribbon.ends()),
    };
    for (k, end) in ends.into_iter().flatten().enumerate() {
        let base = if k == 0 {
            RIBBON_LANE_SOURCE
        } else {
            RIBBON_LANE_TARGET
        };
        lanes[base + RIBBON_END_START] = lane(&end.start)?;
        lanes[base + RIBBON_END_END] = match &end.end {
            Some(id) => lane(id)?,
            None => RIBBON_LANE_ABSENT,
        };
        lanes[base + RIBBON_END_SEGMENT] = match &end.segment {
            Some(id) => lane(id)?,
            None => RIBBON_LANE_ABSENT,
        };
        let fixed = RIBBON_LANE_FIXED + 2 * k;
        lanes[base + RIBBON_END_LANE] = match &end.lane {
            model::ribbon::RibbonLane::Column(id) => lane(id)?,
            model::ribbon::RibbonLane::Fixed(value) => {
                let (hi, lo) = crate::data::split_f64_to_f32_pair(*value);
                lanes[fixed] = hi.to_bits();
                lanes[fixed + 1] = lo.to_bits();
                RIBBON_LANE_ABSENT
            }
            // #551: a lane this renderer does not know.
            _ => {
                return Err(FiggyError::internal(
                    "a ribbon lane this renderer does not know",
                ));
            }
        };
    }
    // The weight is read by the hover only, but it bounds the links too:
    // every column of the series is index-aligned.
    if let Some(weight) = &ribbon.weight {
        lane(weight)?;
    }
    let polar = config.polar().is_some();
    // One turn of a polar angle axis, in its unit: what a chord fills.
    let turn = crate::data_render::ribbon::polar_turn(config);
    let mut flags = 0;
    if ribbon.mode == model::ribbon::RibbonMode::Stroke {
        flags |= RIBBON_FLAG_STROKE;
    }
    let along_y = match &flow {
        Some(flow) => matches!(flow.layout, model::ribbon::FlowLayout::Sankey(_)),
        None => ribbon.along == model::ribbon::RibbonAxis::Y,
    };
    if along_y {
        flags |= RIBBON_FLAG_ALONG_Y;
    }
    if flow.as_ref().is_some_and(|flow| flow.draws_nodes) {
        flags |= RIBBON_FLAG_FLOW_NODES;
    }
    if ribbon.arc_side == model::ribbon::ArcSide::Negative {
        flags |= RIBBON_FLAG_ARC_NEGATIVE;
    }
    if polar {
        flags |= RIBBON_FLAG_POLAR;
    }
    let mut stops: &[Color] = &[];
    lanes[RIBBON_LANE_COLOR] = RIBBON_LANE_ABSENT;
    lanes[RIBBON_LANE_SIZE] = RIBBON_LANE_ABSENT;
    if let Some(map) = &ribbon.color_map {
        let bar = config
            .colorbar
            .as_ref()
            .ok_or_else(|| invalid(crate::RuleKind::RibbonColorbar))?;
        let colorbar = crate::renderer::prepare::colorbar_gpu(bar);
        lanes[RIBBON_LANE_COLOR] = lane(&map.column)?;
        flags |= RIBBON_FLAG_COLOR_MAP;
        if colorbar.log_z {
            flags |= RIBBON_FLAG_LOG_Z;
        }
        for (base, pair) in [
            (RIBBON_LANE_Z_MIN, colorbar.z_min),
            (RIBBON_LANE_Z_MAX, colorbar.z_max),
        ] {
            for (k, v) in pair.into_iter().enumerate() {
                lanes[base + k] = v.to_bits();
            }
        }
        for (k, v) in colorbar.nan_color_premul.into_iter().enumerate() {
            lanes[RIBBON_LANE_NAN_COLOR + k] = v.to_bits();
        }
        stops = bar.colormap.stops();
    }
    if let Some(map) = &ribbon.size_map {
        lanes[RIBBON_LANE_SIZE] = lane(&map.column)?;
        flags |= RIBBON_FLAG_SIZE_MAP;
        if matches!(map.scale, SizeScale::Area) {
            flags |= RIBBON_FLAG_SIZE_AREA;
        }
        for (base, value) in [
            (RIBBON_LANE_SIZE_MIN, map.domain_min),
            (RIBBON_LANE_SIZE_MAX, map.domain_max),
        ] {
            let (hi, lo) = crate::data::split_f64_to_f32_pair(value);
            lanes[base] = hi.to_bits();
            lanes[base + 1] = lo.to_bits();
        }
        lanes[RIBBON_LANE_SIZE_PX] = (map.min_px * display_scale).to_bits();
        lanes[RIBBON_LANE_SIZE_PX + 1] = (map.max_px * display_scale).to_bits();
    }
    if let Some(outline) = &ribbon.outline {
        flags |= RIBBON_FLAG_OUTLINE;
        lanes[RIBBON_LANE_OUTLINE_WIDTH] = (outline.width * display_scale).to_bits();
        let color = crate::renderer::style::premul_rgba(outline.color);
        for (k, v) in color.into_iter().enumerate() {
            lanes[RIBBON_LANE_OUTLINE_COLOR + k] = v.to_bits();
        }
    }
    let (pieces, vertices) = ribbon_tessellation(config, ribbon, display_scale);
    lanes[RIBBON_LANE_FLAGS] = flags;
    lanes[RIBBON_LANE_PIECES] = pieces;
    lanes[RIBBON_LANE_CURVATURE] = ribbon.effective_curvature(polar).to_bits();
    lanes[RIBBON_LANE_WIDTH] = (ribbon.width * display_scale).to_bits();
    let too_many = |requested: u64| FiggyError::GpuResourceLimit {
        resource: "ribbon colour map stops",
        requested,
        limit: u64::from(u32::MAX),
    };
    lanes[RIBBON_LANE_STOP_COUNT] =
        u32::try_from(stops.len()).map_err(|_| too_many(stops.len() as u64))?;
    let stop_lanes = stops
        .len()
        .checked_mul(4)
        .and_then(|n| n.checked_add(RIBBON_LANES))
        .ok_or_else(|| too_many(u64::MAX))?;
    let mut lane_count = stop_lanes;
    if let Some(flow) = &flow {
        let node_lanes = flow
            .nodes
            .len()
            .checked_mul(RIBBON_FLOW_NODE_WORDS)
            .ok_or_else(|| too_many(u64::MAX))?;
        lane_count = lane_count
            .checked_add(node_lanes)
            .ok_or_else(|| too_many(u64::MAX))?;
        let words = |value: usize, resource: &'static str| {
            u32::try_from(value).map_err(|_| FiggyError::GpuResourceLimit {
                resource,
                requested: value as u64,
                limit: u64::from(u32::MAX),
            })
        };
        lanes[RIBBON_LANE_FLOW_RECORD] =
            u32::try_from(flow.record.offset / 4).map_err(|_| FiggyError::GpuResourceLimit {
                resource: "ribbon column lane",
                requested: flow.record.offset / 4,
                limit: u64::from(u32::MAX),
            })?;
        lanes[RIBBON_LANE_FLOW_NODES] = words(stop_lanes, "ribbon flow node table")?;
        lanes[RIBBON_LANE_FLOW_NODE_COUNT] = words(flow.nodes.len(), "ribbon flow nodes")?;
        lanes[RIBBON_LANE_FLOW_COLOR] = flow.color;
        lanes[RIBBON_LANE_FLOW_SCALE] =
            (FlowPlaces::new(&flow.stats, flow.nodes, flow.layout, turn).scale() as f32).to_bits();
        // A node series draws one box per node; a links series as many
        // links as the record holds, bounded by its other columns.
        count = if flow.draws_nodes {
            flow.nodes.len()
        } else {
            count.min(flow.links)
        };
    }
    let count = if count == usize::MAX { 0 } else { count };
    let count = u32::try_from(count).map_err(|_| FiggyError::GpuResourceLimit {
        resource: "ribbon links",
        requested: count as u64,
        limit: u64::from(u32::MAX),
    })?;
    let params = data_render::CategoryBarParamsGpu {
        count,
        scale: display_scale,
        ..bytemuck::Zeroable::zeroed()
    };
    let style_map = data_render::create_bar_style_map_with_slots(device, style_map_bgl, &[], &[])?;
    let data = data_render::create_category_bar_data_bind_group(
        device,
        ledger,
        data_bgl,
        pool_buffer,
        &params,
        lane_count,
        |push| {
            lanes.iter().for_each(|&lane| push(lane));
            for stop in stops {
                [stop.r, stop.g, stop.b, stop.a]
                    .into_iter()
                    .for_each(|v| push(v.to_bits()));
            }
            if let Some(flow) = &flow {
                let places = FlowPlaces::new(&flow.stats, flow.nodes, flow.layout, turn);
                for (place, node) in places.places().zip(flow.nodes.iter()) {
                    let color = crate::renderer::style::premul_rgba(node.color);
                    push_flow_node(&place, color, &mut |v| push(v));
                }
            }
            Ok(())
        },
        style_map,
    )?;
    Ok(RibbonData {
        data,
        count,
        vertices,
    })
}

/// What a flow series draws from (#678, #677): its column's stats and
/// record, and the node series' nodes and layout (its own for a node
/// series, the named node series' for a links series).
#[cfg(feature = "ribbon")]
struct FlowInput<'a> {
    stats: data_render::column_pool::FlowStats,
    links: usize,
    record: ColumnHandle,
    nodes: &'a [model::ribbon::FlowNode],
    layout: &'a model::ribbon::FlowLayout,
    draws_nodes: bool,
    color: u32,
}

#[cfg(feature = "ribbon")]
fn flow_input<'a>(
    pool: &ColumnPool,
    series: &'a SeriesConfig,
    flow: &'a model::ribbon::RibbonFlow,
    chart_series: &dyn Fn(&str) -> Option<&'a SeriesConfig>,
) -> Result<FlowInput<'a>> {
    use model::ribbon::{FlowColor, FlowPart};
    let invalid = |kind: crate::RuleKind| FiggyError::InvalidSeriesConfig {
        series_id: series.series_id.clone(),
        kind,
    };
    let resident = pool
        .flow(&flow.column)
        .ok_or_else(|| FiggyError::UnknownColumn {
            id: flow.column.clone(),
        })?;
    let record = resident.record().ok_or_else(|| FiggyError::UnknownColumn {
        id: flow.column.clone(),
    })?;
    let stats = resident.stats().clone();
    let (nodes, layout, draws_nodes, color) = match &flow.part {
        FlowPart::Nodes { nodes, layout, .. } => (nodes, layout, true, 0),
        FlowPart::Links { nodes, color } => {
            let (nodes, layout) = chart_series(nodes)
                .and_then(|node_series| node_series.render_type.ribbon())
                .and_then(|ribbon| ribbon.flow_node_part())
                .ok_or_else(|| invalid(crate::RuleKind::FlowNodesSeries))?;
            let color = match color {
                FlowColor::Source => data_render::ribbon::RIBBON_FLOW_COLOR_SOURCE,
                FlowColor::Target => data_render::ribbon::RIBBON_FLOW_COLOR_TARGET,
                _ => 0,
            };
            (nodes, layout, false, color)
        }
        // #551: a part this renderer does not know.
        #[allow(unreachable_patterns)]
        _ => return Err(invalid(crate::RuleKind::FlowParts)),
    };
    if nodes.len() < stats.nodes as usize {
        return Err(invalid(crate::RuleKind::FlowNodeCount {
            nodes: nodes.len() as u64,
            needed: u64::from(stats.nodes),
        }));
    }
    Ok(FlowInput {
        links: stats.links as usize,
        stats,
        record,
        nodes,
        layout,
        draws_nodes,
        color,
    })
}

/// A ribbon's pieces per curve and vertices per link on a chart of
/// `config` at `display_scale` (#649): one answer for its draw, its
/// highlight and its pick.
#[cfg(feature = "ribbon")]
pub(super) fn ribbon_tessellation(
    config: &Config,
    ribbon: &model::ribbon::RibbonSeries,
    display_scale: f32,
) -> (u32, u32) {
    let area = &config.chart_area;
    let pieces = data_render::ribbon::ribbon_pieces(
        area.width as f32 * display_scale,
        area.height as f32 * display_scale,
    );
    // A flow node's box has no caps (#678).
    let polar_band = config.polar().is_some()
        && ribbon.mode == model::ribbon::RibbonMode::Band
        && ribbon.flow_node_part().is_none();
    (
        pieces,
        data_render::ribbon::ribbon_vertices(pieces, polar_band),
    )
}

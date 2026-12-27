//! Matrix fields: heatmaps, contours, hexagonal grids and RGB images ([`FieldSeries`]).

use super::*;

/// A field over a matrix: the composed form of what were the heatmap,
/// contour and heatmap-contour render types (#160).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct FieldSeries {
    /// The columns that make up z; `x_column` / `y_column` are the grid
    /// coordinates.
    pub matrix: MatrixRef,
    /// The fill, or none.
    pub fill: Option<FieldFillConfig>,
    /// The contour lines, or none. Drawn over the fill, or on the box floor
    /// of a 3D chart.
    pub contour: Option<ContourConfig>,
    /// The look of the filled field drawn as a surface on a 3D chart
    /// (`Config.view_3d`); kept and unused on a flat chart. `None` draws the
    /// surface with [`SurfaceStyle::default`].
    pub surface: Option<SurfaceStyle>,
    /// Where the cells are drawn: on the grid they are declared on (the
    /// default), or turned 45° with the diagonal along x
    /// ([`FieldProjection::Diagonal`], a Hi-C contact map, #663).
    pub projection: FieldProjection,
}

impl FieldSeries {
    /// A field over `matrix` with no fill, contours or surface style yet: set
    /// a fill or contours ([`Self::validate`]).
    pub fn new(matrix: MatrixRef) -> Self {
        Self {
            matrix,
            fill: None,
            contour: None,
            surface: None,
            projection: FieldProjection::Grid,
        }
    }

    /// Sets [`Self::matrix`], for chained construction.
    pub fn with_matrix(mut self, matrix: MatrixRef) -> Self {
        self.matrix = matrix;
        self
    }

    /// Sets [`Self::fill`], for chained construction.
    pub fn with_fill(mut self, fill: Option<FieldFillConfig>) -> Self {
        self.fill = fill;
        self
    }

    /// Sets [`Self::contour`], for chained construction.
    pub fn with_contour(mut self, contour: Option<ContourConfig>) -> Self {
        self.contour = contour;
        self
    }

    /// Sets [`Self::surface`], for chained construction.
    pub fn with_surface(mut self, surface: Option<SurfaceStyle>) -> Self {
        self.surface = surface;
        self
    }

    /// Sets [`Self::projection`], for chained construction.
    pub fn with_projection(mut self, projection: FieldProjection) -> Self {
        self.projection = projection;
        self
    }
}

/// Where a field's cells are drawn (#663).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum FieldProjection {
    /// Cell `(i, j)` covers its x cell by its y cell, as declared.
    #[default]
    Grid,
    /// The upper triangle of a matrix whose x and y coordinates are positions
    /// on one axis, turned 45° (a Hi-C contact map, #663): cell `(i, j)` is
    /// the diamond whose corners are the cell's corners `(a, b)` drawn at
    /// `((a + b) / 2, b − a)`. The chart's x axis is the position, its y axis
    /// the distance `y_j − x_i`; cells with a negative distance (the mirror
    /// half) are not drawn. A `Heatmap` on linear, unbroken x and y axes of
    /// a flat rectangular chart only: contours, a hexagonal grid, a 3D or
    /// polar chart and streamed sources are refused. The host uploads the
    /// matrix as it is; nothing is resampled or copied.
    Diagonal,
}

impl FieldProjection {
    /// Whether this is the default, [`Self::Grid`].
    pub fn is_grid(&self) -> bool {
        *self == Self::Grid
    }

    /// One value of every variant, in declaration order: the list the
    /// renderer's tests drive through each `match` that takes a wildcard arm
    /// outside this crate. Not a host API (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[Self::Grid, Self::Diagonal];
}

/// [`FieldProjection::ALL`] lists every variant once, in declaration order
/// (#551).
#[cfg(test)]
#[test]
fn field_projection_all_lists_every_variant() {
    const ARMS: usize = 2;
    let position = |value: &FieldProjection| match value {
        FieldProjection::Grid => 0,
        FieldProjection::Diagonal => 1,
    };
    let positions: Vec<usize> = FieldProjection::ALL.iter().map(position).collect();
    assert_eq!(positions, (0..ARMS).collect::<Vec<_>>());
}

impl FieldSeries {
    /// The combinations a field can draw: a fill or contours (or both), and
    /// a surface look only with a fill.
    pub fn validate(&self) -> Result<(), crate::ConfigError> {
        self.validate_rule()
            .map_err(|kind| crate::ConfigError::chart("render_type", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        if self.fill.is_none() && self.contour.is_none() {
            return Err(crate::RuleKind::FieldNothingDrawn);
        }
        if self.fill.is_none() && self.surface.is_some() {
            return Err(crate::RuleKind::FieldSurfaceWithoutFill);
        }
        if self.projection == FieldProjection::Diagonal {
            if self.contour.is_some() {
                return Err(crate::RuleKind::DiagonalContours);
            }
            if self.matrix.grid_layout == GridLayout::Hexagonal {
                return Err(crate::RuleKind::DiagonalHexagonalGrid);
            }
        }
        if let Some(fill) = &self.fill
            && fill.has_cell_style()
        {
            // Cell borders, gaps and outlines follow rectangular cells on
            // the chart's axes (#827).
            if matches!(self.matrix.grid_layout, GridLayout::Hexagonal)
                || matches!(fill.shading, Shading::Interpolated)
                || self.projection == FieldProjection::Diagonal
            {
                return Err(crate::RuleKind::HeatmapCellStyleLattice);
            }
            fill.validate_cell_style()?;
        }
        Ok(())
    }
}

/// A 2-D grid declared as a bundle of column ids — and nothing more.
///
/// There is no separate matrix container, no renderer-side registry, and no new
/// data trait. The grid *is* those columns in the pool; this says which ones and
/// how to read them. Keeping the declaration inline in the render type is what
/// lets `Config` + `series` fully define the picture: an id pointing at
/// something the renderer holds privately would not.
///
/// z statistics come from the constituent columns' own cached `min` / `max` /
/// `min_positive`, combined. No GPU round trip, no second extent engine.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct MatrixRef {
    /// The grid's constituent columns, in grid order.
    pub columns: Vec<ColumnId>,
    /// Whether each constituent column is a slice along x or along y.
    pub orientation: MatrixOrientation,
    /// Whether the coordinate columns hold cell boundaries (n + 1 values) or
    /// cell centres (n). Never inferred from the lengths.
    pub grid_layout: GridLayout,
}

impl MatrixRef {
    /// A matrix of `columns` in `orientation`, on cell centers
    /// ([`GridLayout::Centers`]).
    pub fn new(columns: Vec<ColumnId>, orientation: MatrixOrientation) -> Self {
        Self {
            columns,
            orientation,
            grid_layout: GridLayout::Centers,
        }
    }

    /// Sets [`Self::columns`], for chained construction.
    pub fn with_columns(mut self, columns: Vec<ColumnId>) -> Self {
        self.columns = columns;
        self
    }

    /// Sets [`Self::orientation`], for chained construction.
    pub fn with_orientation(mut self, orientation: MatrixOrientation) -> Self {
        self.orientation = orientation;
        self
    }

    /// Sets [`Self::grid_layout`], for chained construction.
    pub fn with_grid_layout(mut self, grid_layout: GridLayout) -> Self {
        self.grid_layout = grid_layout;
        self
    }
}

/// Which axis a constituent column runs along.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum MatrixOrientation {
    /// Each column is one x position, holding that position's y values.
    ColumnsAreX,
    /// Each column is one y position, holding that position's x values.
    ColumnsAreY,
}

/// Whether coordinate columns give cell edges, cell centres or the centres
/// of a hexagonal lattice.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum GridLayout {
    /// `n + 1` coordinates bounding `n` cells.
    Edges,
    /// `n` coordinates at the middle of `n` cells.
    Centers,
    /// `n` columns by `m` rows of flat-topped hexagons (a hexbin, #134): the
    /// cell of column `c`, row `r` is centred at `(x[c], y[r] + (c mod 2) ·
    /// (y[1] − y[0]) / 2)`, so the odd columns are raised by half the row
    /// pitch. Both coordinate columns are uniform (every step equal to the
    /// first within 1e-6 relative, at least two coordinates each); the cells
    /// are regular when the column pitch is `√3 / 2` of the row pitch and
    /// stretched otherwise. The host bins its samples; the renderer draws
    /// the grid it is given, shaded flat, as a `Heatmap` on linear axes of a
    /// flat chart: a contour, an interpolated fill, a grid vector and a 3D
    /// view read a rectangular lattice and are rejected
    /// (`Config::validate_hexagonal_series`).
    Hexagonal,
}

impl GridLayout {
    /// One value of every variant, in declaration order, with placeholder
    /// payloads: the list the renderer's tests drive through each `match`
    /// that takes a wildcard arm outside this crate. Not a host API (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[Self::Edges, Self::Centers, Self::Hexagonal];
}

/// [`GridLayout::ALL`] lists every variant once, in declaration order. A new
/// variant fails to compile here until it is added to `ALL` and given the
/// next position, and `ARMS` counts the arms (#551).
#[cfg(test)]
#[test]
fn grid_layout_all_lists_every_variant() {
    const ARMS: usize = 3;
    let position = |value: &GridLayout| match value {
        GridLayout::Edges => 0,
        GridLayout::Centers => 1,
        GridLayout::Hexagonal => 2,
    };
    let positions: Vec<usize> = GridLayout::ALL.iter().map(position).collect();
    assert_eq!(positions, (0..ARMS).collect::<Vec<_>>());
}

impl MatrixRef {
    /// Cells along each axis, given the coordinate column lengths.
    ///
    /// Returns `(cols, rows)` in constituent-column order: `cols` is how many
    /// constituent columns are usable, `rows` how deep into each of them to
    /// read. A declaration that does not line up with the data is **not an
    /// error** — the smallest common extent is drawn and the caller reports the
    /// truncation. Refusing to draw would turn a data-shape surprise into a
    /// blank chart.
    pub fn effective_extent(
        &self,
        x_len: usize,
        y_len: usize,
        shortest_column_len: usize,
    ) -> (usize, usize) {
        let (along, across) = self.coordinate_cells(x_len, y_len);
        (
            self.columns.len().min(along),
            shortest_column_len.min(across),
        )
    }

    /// Cells the **coordinate columns alone** can bound, in constituent-column
    /// order: `(along, across)`.
    ///
    /// The half of [`Self::effective_extent`] that does not depend on the data,
    /// split out because a caller reporting truncation has to know what the
    /// coordinates offered before the grid columns capped it.
    pub fn coordinate_cells(&self, x_len: usize, y_len: usize) -> (usize, usize) {
        let (along, across) = match self.orientation {
            MatrixOrientation::ColumnsAreX => (x_len, y_len),
            MatrixOrientation::ColumnsAreY => (y_len, x_len),
        };
        let cells = |coordinates: usize| match self.grid_layout {
            GridLayout::Edges => coordinates.saturating_sub(1),
            GridLayout::Centers | GridLayout::Hexagonal => coordinates,
        };
        (cells(along), cells(across))
    }
}

/// How a field's cells are painted.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct FieldFillConfig {
    pub mode: FillMode,
    pub shading: Shading,
    /// Multiplied into the colormap's alpha — the way to put contour lines over
    /// a muted field without editing the ramp.
    pub opacity: f32,
    /// A line along every cell edge (#827), or none. The cell style draws on
    /// a flat-shaded heat map of rectangular cells on a flat, rectangular
    /// chart only.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub cell_border: Option<CellBorder>,
    /// Gaps after chosen columns and rows of cells (#827), or none. A heat
    /// map on a rectangular lattice only.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub cell_gaps: Option<CellGaps>,
    /// An outline around chosen cells (#827), or none. A heat map on a
    /// rectangular lattice only.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub outlined_cells: Option<CellOutlines>,
}

/// A line along every edge of a heat map's cells (#827): `width` logical
/// pixels centred on the edge, the outer edges included, in `color` over
/// the cells' colour. Scaled with the export like every logical width.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct CellBorder {
    pub color: Color,
    /// Logical pixels, in `0..=`[`MAX_CELL_LINE_PX`].
    pub width: f32,
}

impl CellBorder {
    /// A border `width` logical pixels wide in `color`.
    pub fn new(color: Color, width: f32) -> Self {
        Self { color, width }
    }
}

/// Gaps in a heat map (#827): after each listed cell index along x and
/// along y, a band `width` logical pixels wide, centred on the edge between
/// that cell and the next, leaves the cells undrawn. The cells keep their
/// places on the axes: a gap takes its width from the two cells beside it,
/// and a pointer in a gap picks nothing. Indices count cells from the
/// first coordinate in its column's order, as a pick reports them; an
/// index past the grid draws nothing. Each list is strictly increasing and may hold any number of
/// indices.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct CellGaps {
    /// Cell indices along x after which a gap follows.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub after_x: Vec<u32>,
    /// Cell indices along y after which a gap follows.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub after_y: Vec<u32>,
    /// Logical pixels, in `0..=`[`MAX_CELL_GAP_PX`]: every gap's width
    /// along an axis without its own list.
    pub width: f32,
    /// One width per entry of `after_x`, in logical pixels in
    /// `0..=`[`MAX_CELL_GAP_PX`] (#922): entry `i` is the gap after
    /// `after_x[i]`. `None` gives every gap along x `width`.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub widths_x: Option<Vec<f32>>,
    /// One width per entry of `after_y`, as `widths_x` (#922).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub widths_y: Option<Vec<f32>>,
}

impl CellGaps {
    /// Gaps `width` logical pixels wide after the cells `after_x` along x
    /// and `after_y` along y.
    pub fn new(after_x: Vec<u32>, after_y: Vec<u32>, width: f32) -> Self {
        Self {
            after_x,
            after_y,
            width,
            widths_x: None,
            widths_y: None,
        }
    }

    /// The gaps with a width for each entry of `after_x` and `after_y`
    /// (#922); `None` keeps `width` for that axis.
    pub fn with_widths(mut self, widths_x: Option<Vec<f32>>, widths_y: Option<Vec<f32>>) -> Self {
        self.widths_x = widths_x;
        self.widths_y = widths_y;
        self
    }
}

/// An outline around chosen cells of a heat map (#827): `width` logical
/// pixels inside each cell's edges, in `color`, over the cells' colour and
/// border. Cells are `[x index, y index]`, as a pick reports them, in
/// strictly increasing order of x then y, any number of them; a cell past
/// the grid draws nothing.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct CellOutlines {
    pub cells: Vec<[u32; 2]>,
    pub color: Color,
    /// Logical pixels, in `0..=`[`MAX_CELL_LINE_PX`].
    pub width: f32,
}

impl CellOutlines {
    /// Outlines `width` logical pixels wide in `color` around `cells`.
    pub fn new(cells: Vec<[u32; 2]>, color: Color, width: f32) -> Self {
        Self {
            cells,
            color,
            width,
        }
    }
}

/// The widest cell border or outline, in logical pixels (#827): a style
/// bound, not a data count.
pub const MAX_CELL_LINE_PX: f32 = 64.0;

/// The widest gap between cells, in logical pixels (#827): a style bound,
/// as the tile matrix's `cell_gap`.
pub const MAX_CELL_GAP_PX: f32 = 64.0;

impl FieldFillConfig {
    /// Whether the fill draws any cell decoration (#827).
    pub fn has_cell_style(&self) -> bool {
        self.cell_border.is_some() || self.cell_gaps.is_some() || self.outlined_cells.is_some()
    }

    /// The decorations' own rule (#827): finite widths in range, colours
    /// with every channel in `0..=1`, and strictly increasing index lists.
    pub(crate) fn validate_cell_style(&self) -> Result<(), crate::RuleKind> {
        let bad = || Err(crate::RuleKind::HeatmapCellStyle);
        let width = |w: f32, max: f32| w.is_finite() && (0.0..=max).contains(&w);
        let color = |c: &Color| {
            [c.r, c.g, c.b, c.a]
                .iter()
                .all(|v| v.is_finite() && (0.0..=1.0).contains(v))
        };
        if let Some(border) = &self.cell_border
            && !(width(border.width, MAX_CELL_LINE_PX) && color(&border.color))
        {
            return bad();
        }
        if let Some(gaps) = &self.cell_gaps {
            // A width list holds one width per gap of its axis (#922).
            let matches = |widths: &Option<Vec<f32>>, after: &[u32]| {
                widths.as_ref().is_none_or(|w| w.len() == after.len())
            };
            if !(matches(&gaps.widths_x, &gaps.after_x) && matches(&gaps.widths_y, &gaps.after_y)) {
                return Err(crate::RuleKind::HeatmapCellGapWidths);
            }
        }
        if let Some(gaps) = &self.cell_gaps
            && !(width(gaps.width, MAX_CELL_GAP_PX)
                && [&gaps.widths_x, &gaps.widths_y]
                    .into_iter()
                    .flatten()
                    .flatten()
                    .all(|&w| width(w, MAX_CELL_GAP_PX))
                && gaps.after_x.windows(2).all(|w| w[0] < w[1])
                && gaps.after_y.windows(2).all(|w| w[0] < w[1]))
        {
            return bad();
        }
        if let Some(outlines) = &self.outlined_cells
            && !(width(outlines.width, MAX_CELL_LINE_PX)
                && color(&outlines.color)
                && outlines.cells.windows(2).all(|w| w[0] < w[1]))
        {
            return bad();
        }
        Ok(())
    }

    /// The documented default, built without the `helpers` feature: the
    /// value `FieldFillConfig::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::field_fill_config()
    }

    /// Sets [`Self::mode`], for chained construction.
    pub fn with_mode(mut self, mode: FillMode) -> Self {
        self.mode = mode;
        self
    }

    /// Sets [`Self::shading`], for chained construction.
    pub fn with_shading(mut self, shading: Shading) -> Self {
        self.shading = shading;
        self
    }

    /// Sets [`Self::opacity`], for chained construction.
    pub fn with_opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    /// Sets [`Self::cell_border`], for chained construction.
    pub fn with_cell_border(mut self, cell_border: Option<CellBorder>) -> Self {
        self.cell_border = cell_border;
        self
    }

    /// Sets [`Self::cell_gaps`], for chained construction.
    pub fn with_cell_gaps(mut self, cell_gaps: Option<CellGaps>) -> Self {
        self.cell_gaps = cell_gaps;
        self
    }

    /// Sets [`Self::outlined_cells`], for chained construction.
    pub fn with_outlined_cells(mut self, outlined_cells: Option<CellOutlines>) -> Self {
        self.outlined_cells = outlined_cells;
        self
    }
}

/// Continuous ramp, or quantized into the contour levels' bands.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum FillMode {
    Continuous,
    /// One flat colour per interval between contour levels. With no levels this
    /// is a single band, i.e. a flat field.
    Bands,
}

#[cfg(feature = "serde")]
pub(super) fn is_default_image_range(range: &[f64; 2]) -> bool {
    *range == crate::defaults::image_range()
}

#[cfg(feature = "serde")]
pub(super) fn is_default_image_shading(shading: &Shading) -> bool {
    *shading == crate::defaults::image_shading()
}

#[cfg(feature = "serde")]
pub(super) fn is_default_image_opacity(opacity: &f32) -> bool {
    *opacity == crate::defaults::image_opacity()
}

/// Whether a cell is one colour or interpolated across its corners.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum Shading {
    /// One colour per cell, from that cell's own z.
    Flat,
    /// Bilinear across the cell's corner values.
    Interpolated,
}

/// Maximum number of contour levels accepted by one series.
///
/// Explicit level lists and levels produced by [`ContourConfig::nice_levels`]
/// share this limit. Renderers reject longer explicit lists rather than
/// truncating them.
pub const MAX_CONTOUR_LEVELS: usize = 1024;

/// Maximum number of explicit label anchors one series accepts
/// ([`ContourLabelConfig::anchors`]). A longer list is rejected by
/// [`ContourLabelConfig::validate`] rather than truncated. Automatic
/// placement keeps at most this many labels too: both share the renderer's
/// label buffer.
pub const MAX_CONTOUR_LABEL_ANCHORS: usize = 1024;

// `ContourLabelConfig::TOO_MANY_ANCHORS_REASON` names the number.
const _: () = assert!(MAX_CONTOUR_LABEL_ANCHORS == 1024);

pub(super) fn push_contour_level(levels: &mut Vec<f64>, value: f64) -> Result<(), TickError> {
    if levels.len() == MAX_CONTOUR_LEVELS {
        return Err(TickError::InvalidRange);
    }
    levels.push(value);
    Ok(())
}

/// Contour lines over a field.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct ContourConfig {
    /// The levels to draw, in data units, with at most
    /// [`MAX_CONTOUR_LEVELS`] entries. An explicit list only — there is no
    /// "auto" variant, because a level set inferred at draw time is a value the
    /// config does not contain. A helper computes levels and writes them here.
    pub levels: Vec<f64>,
    pub line: DataLineStyleConfig,
    /// Per-level colours, indexed by level. `None` means **every level is
    /// `line.line_color`** — colours are not derived from the colormap here. A
    /// helper that wants colormap colours computes them and writes them in.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub per_level_color: Option<Vec<Color>>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub labels: Option<ContourLabelConfig>,
}

impl ContourConfig {
    /// Contour lines at `levels`, drawn with `line`, without per-level colours
    /// or labels.
    pub fn new(levels: Vec<f64>, line: DataLineStyleConfig) -> Self {
        Self {
            levels,
            line,
            per_level_color: None,
            labels: None,
        }
    }

    /// Sets [`Self::levels`], for chained construction.
    pub fn with_levels(mut self, levels: Vec<f64>) -> Self {
        self.levels = levels;
        self
    }

    /// Sets [`Self::line`], for chained construction.
    pub fn with_line(mut self, line: DataLineStyleConfig) -> Self {
        self.line = line;
        self
    }

    /// Sets [`Self::per_level_color`], for chained construction.
    pub fn with_per_level_color(mut self, per_level_color: Option<Vec<Color>>) -> Self {
        self.per_level_color = per_level_color;
        self
    }

    /// Sets [`Self::labels`], for chained construction.
    pub fn with_labels(mut self, labels: Option<ContourLabelConfig>) -> Self {
        self.labels = labels;
        self
    }
}

impl ContourConfig {
    /// About `target_count` round levels inside a colourbar's z range.
    ///
    /// There is no `Auto` level variant, and this is why there does not need to
    /// be one: the levels a chart draws are always the ones in
    /// [`Self::levels`], and a caller who wants them chosen for it calls this and
    /// stores the answer. What is drawn is then still exactly what the config
    /// says.
    ///
    /// Levels are **strictly inside** the range. One sitting exactly on
    /// `axis.min` or `axis.max` coincides with the field's outer boundary or has
    /// no visible coverage at
    /// all, and it would also make the banded fill's `n + 1` bands come out
    /// wrong by one.
    ///
    /// The spacing is the axis machinery's own: `compute_nice_ticks` picks it,
    /// and the walk is the axes' [`crate::tick::LinearGrid`], anchored to
    /// absolute multiples of it, so the levels are round numbers even when the
    /// range ends are not. A logarithmic colourbar gets every step-th decade
    /// from [`crate::tick::LogDecades`], with no separate rule here.
    pub fn nice_levels(axis: &AxisOptions, target_count: usize) -> Result<Vec<f64>, TickError> {
        // `compute_nice_ticks` widens min/max to nice bounds; a level outside the
        // colourbar's range has no colour, so only its spacing is used.
        let plan = AxisOptions::compute_nice_ticks(
            axis.scale.clone(),
            axis.min,
            axis.max,
            target_count.max(1),
        )?;
        let mut out = Vec::new();
        // Half a step of slack keeps a level that lands on the boundary through
        // floating-point noise from being kept as an interior one.
        let inside = |v: f64| v > axis.min && v < axis.max;
        match axis.scale {
            AxisScale::Linear => {
                let step = plan.major_spacing;
                if !(step.is_finite() && step > 0.0) {
                    return Err(TickError::InvalidRange);
                }
                // No interval cap: `MAX_CONTOUR_LEVELS` bounds the walk.
                let Some(grid) = crate::tick::LinearGrid::new(axis.min, axis.max, step, usize::MAX)
                else {
                    // No multiple of the step lies inside, or the step is too
                    // small to move the range ends at `f64` precision; then
                    // the range holds more levels than the limit when it
                    // holds more steps.
                    let steps = axis.max / step - axis.min / step;
                    return if steps > MAX_CONTOUR_LEVELS as f64 {
                        Err(TickError::InvalidRange)
                    } else {
                        Ok(out)
                    };
                };
                for (_, value) in grid.iter() {
                    if inside(value) {
                        push_contour_level(&mut out, value)?;
                    }
                }
            }
            AxisScale::Logarithmic => {
                let step = plan.major_spacing.max(1.0);
                let start = axis.min.log10().ceil();
                let end = axis.max.log10().floor();
                if !(step.is_finite()
                    && step <= i32::MAX as f64
                    && start.is_finite()
                    && start >= i32::MIN as f64
                    && start <= i32::MAX as f64
                    && end.is_finite()
                    && end >= i32::MIN as f64
                    && end <= i32::MAX as f64)
                {
                    return Err(TickError::InvalidRange);
                }
                let decades = crate::tick::LogDecades::new(start as i32, end as i32, step as i32)
                    .ok_or(TickError::InvalidRange)?;
                for (_, value) in decades {
                    if inside(value) {
                        push_contour_level(&mut out, value)?;
                    }
                }
            }
            // The probability (#209) or Web Mercator (#699) axis's own
            // majors; a colourbar refuses both scales, so this serves
            // another caller's axis.
            AxisScale::Probability(_) | AxisScale::WebMercator => {
                for value in crate::tick::major_ticks(axis) {
                    if inside(value) {
                        push_contour_level(&mut out, value)?;
                    }
                }
            }
        }
        Ok(out)
    }

    /// Replace [`Self::levels`] with [`Self::nice_levels`].
    ///
    /// [`Self::per_level_color`] is left alone: a colour list that no longer
    /// lines up with the new levels falls back to [`Self::line`]'s colour per
    /// level rather than being silently thrown away. Call
    /// [`Self::set_colormap_colors`] after this to re-derive it.
    pub fn set_nice_levels(
        &mut self,
        axis: &AxisOptions,
        target_count: usize,
    ) -> Result<(), TickError> {
        self.levels = Self::nice_levels(axis, target_count)?;
        Ok(())
    }

    /// Colour every level by where it sits on the colourbar's ramp.
    ///
    /// The helper the `per_level_color` doc means by "a helper that wants
    /// colormap colours computes them and writes them in" — the field's fill and
    /// the lines over it then agree about what a value looks like, because both
    /// go through `ColorBarOptions::color_for_z`. A level the ramp cannot place
    /// takes `nan_color`, the same as a cell with that value.
    pub fn set_colormap_colors(&mut self, bar: &crate::config::ColorBarOptions) {
        self.per_level_color = Some(
            self.levels
                .iter()
                .map(|level| bar.color_for_z(*level))
                .collect(),
        );
    }
}

/// Inline level labels on contour lines.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct ContourLabelConfig {
    pub visible: bool,
    pub font_size: f32,
    /// Text colour, independent of the contour stroke and any per-level ramp
    /// colours. Labels are annotations; changing a line palette must not make
    /// their typography unreadable.
    #[cfg_attr(
        feature = "serde",
        serde(default = "crate::defaults::contour_label_color")
    )]
    pub color: Color,
    pub format: LabelFormat,
    pub significant_digits: u8,
    /// Target minimum screen distance between labels selected by the normal
    /// automatic sweep. Must be finite and greater than zero even when labels
    /// are hidden or explicit anchors override automatic placement.
    ///
    /// Read by the anchor pass, which seeds a lattice at this pitch over the data
    /// area, projects each seed onto its level's isoline, and keeps the ones that
    /// stay this far apart. A per-level fallback may keep a closer candidate
    /// rather than omit that level. Labels are not arc-length-even: the seed
    /// lattice is even, the curve is not. Ignored when the resolved override is
    /// non-empty.
    #[cfg_attr(
        feature = "serde",
        serde(deserialize_with = "deserialize_contour_label_spacing_px")
    )]
    pub spacing_px: f32,
    /// Where the labels go — an **override**.
    ///
    /// Empty is the normal case: the GPU projects a seed lattice onto each
    /// level's isoline and selects a separated subset. An explicit list holds at
    /// most [`MAX_CONTOUR_LABEL_ANCHORS`] anchors; a longer one fails
    /// [`ContourLabelConfig::validate`]. The renderer removes anchors whose
    /// `level_index` is outside `levels` and uses the rest, in input order, as
    /// the override. If that leaves it empty, automatic placement remains
    /// active. Automatic and explicit placement share the same 1024-label draw
    /// capacity. Either way the same anchor record reaches the same draw.
    pub anchors: Vec<ContourLabelAnchor>,
    /// Fill painted behind the text, so a label over a line stays readable.
    ///
    /// `None` draws the text alone. This is a property of the *label*, not of the
    /// chart — which is why it can live here at all: the renderer composites the
    /// chrome over the data and does not know what colour is behind it, but the
    /// label knows what it wants behind *itself*.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub bg_color: Option<Color>,
    /// Space around the text. This pads `bg_color` when one is present and is
    /// also the contour-line gap around a transparent label.
    #[cfg_attr(feature = "serde", serde(default))]
    pub bg_padding_px: f32,
}

impl ContourLabelConfig {
    /// The documented default, built without the `helpers` feature: the
    /// value `ContourLabelConfig::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::contour_label_config()
    }

    /// Sets [`Self::visible`], for chained construction.
    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// Sets [`Self::font_size`], for chained construction.
    pub fn with_font_size(mut self, font_size: f32) -> Self {
        self.font_size = font_size;
        self
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::format`], for chained construction.
    pub fn with_format(mut self, format: LabelFormat) -> Self {
        self.format = format;
        self
    }

    /// Sets [`Self::significant_digits`], for chained construction.
    pub fn with_significant_digits(mut self, significant_digits: u8) -> Self {
        self.significant_digits = significant_digits;
        self
    }

    /// Sets [`Self::spacing_px`], for chained construction.
    pub fn with_spacing_px(mut self, spacing_px: f32) -> Self {
        self.spacing_px = spacing_px;
        self
    }

    /// Sets [`Self::anchors`], for chained construction.
    pub fn with_anchors(mut self, anchors: Vec<ContourLabelAnchor>) -> Self {
        self.anchors = anchors;
        self
    }

    /// Sets [`Self::bg_color`], for chained construction.
    pub fn with_bg_color(mut self, bg_color: Option<Color>) -> Self {
        self.bg_color = bg_color;
        self
    }

    /// Sets [`Self::bg_padding_px`], for chained construction.
    pub fn with_bg_padding_px(mut self, bg_padding_px: f32) -> Self {
        self.bg_padding_px = bg_padding_px;
        self
    }
}

impl ContourLabelConfig {
    pub const INVALID_SPACING_REASON: crate::RuleKind = crate::RuleKind::ContourLabelSpacing;
    pub const TOO_MANY_ANCHORS_REASON: crate::RuleKind = crate::RuleKind::ContourLabelAnchors;

    /// Validate invariants owned by the label configuration itself.
    pub fn validate(&self) -> Result<(), crate::ConfigError> {
        self.validate_rule()
            .map_err(|kind| crate::ConfigError::chart("contour.labels", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        if !self.spacing_px.is_finite() || self.spacing_px <= 0.0 {
            return Err(Self::INVALID_SPACING_REASON);
        }
        if self.anchors.len() > MAX_CONTOUR_LABEL_ANCHORS {
            return Err(Self::TOO_MANY_ANCHORS_REASON);
        }
        Ok(())
    }
}

#[cfg(feature = "serde")]
pub(super) fn deserialize_contour_label_spacing_px<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let spacing_px = <f32 as serde::Deserialize>::deserialize(deserializer)?;
    if !spacing_px.is_finite() || spacing_px <= 0.0 {
        return Err(serde::de::Error::custom(
            ContourLabelConfig::INVALID_SPACING_REASON,
        ));
    }
    Ok(spacing_px)
}

/// One label placement, in data space.
///
/// Data coordinates and a data-space tangent, not screen values: the draw
/// re-projects them, so the same record works whether the GPU projected it from
/// the implicit field or a host wrote it by hand. The screen angle is this tangent
/// projected through the current transform — exact on a linear axis, the local
/// direction on a logarithmic one.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ContourLabelAnchor {
    /// Index into [`ContourConfig::levels`].
    pub level_index: u32,
    pub x: f64,
    pub y: f64,
    /// Tangent direction in data space; the label's screen angle is this
    /// projected through the current transform.
    pub tx: f64,
    pub ty: f64,
}

/// The fields of a [`DataRenderType::RgbImage`] series.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct RgbImageSeries {
    pub red: MatrixRef,
    pub green: MatrixRef,
    pub blue: MatrixRef,
    /// The channel values that map to 0 and 1 (`[0, 1]` by default;
    /// `[0, 255]` for bytes).
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::defaults::image_range",
            skip_serializing_if = "is_default_image_range"
        )
    )]
    pub range: [f64; 2],
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::defaults::image_shading",
            skip_serializing_if = "is_default_image_shading"
        )
    )]
    pub shading: Shading,
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::defaults::image_opacity",
            skip_serializing_if = "is_default_image_opacity"
        )
    )]
    pub opacity: f32,
}

impl RgbImageSeries {
    /// An image of the `red`, `green` and `blue` matrices with the documented
    /// range, shading and opacity.
    pub fn new(red: MatrixRef, green: MatrixRef, blue: MatrixRef) -> Self {
        Self {
            red,
            green,
            blue,
            range: crate::defaults::image_range(),
            shading: crate::defaults::image_shading(),
            opacity: crate::defaults::image_opacity(),
        }
    }

    /// Sets [`Self::red`], for chained construction.
    pub fn with_red(mut self, red: MatrixRef) -> Self {
        self.red = red;
        self
    }

    /// Sets [`Self::green`], for chained construction.
    pub fn with_green(mut self, green: MatrixRef) -> Self {
        self.green = green;
        self
    }

    /// Sets [`Self::blue`], for chained construction.
    pub fn with_blue(mut self, blue: MatrixRef) -> Self {
        self.blue = blue;
        self
    }

    /// Sets [`Self::range`], for chained construction.
    pub fn with_range(mut self, range: [f64; 2]) -> Self {
        self.range = range;
        self
    }

    /// Sets [`Self::shading`], for chained construction.
    pub fn with_shading(mut self, shading: Shading) -> Self {
        self.shading = shading;
        self
    }

    /// Sets [`Self::opacity`], for chained construction.
    pub fn with_opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }
}

/// The fields of a [`DataRenderType::ChannelImage`] series (#662): one
/// grayscale matrix per channel, each coloured and added.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct ChannelImageSeries {
    /// The channels, drawn in any order (they add). At least one; no upper
    /// count.
    pub channels: Vec<ImageChannel>,
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::defaults::image_shading",
            skip_serializing_if = "is_default_image_shading"
        )
    )]
    pub shading: Shading,
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::defaults::image_opacity",
            skip_serializing_if = "is_default_image_opacity"
        )
    )]
    pub opacity: f32,
}

impl ChannelImageSeries {
    /// An image of `channels` with the documented shading and opacity.
    pub fn new(channels: Vec<ImageChannel>) -> Self {
        Self {
            channels,
            shading: crate::defaults::image_shading(),
            opacity: crate::defaults::image_opacity(),
        }
    }

    /// Sets [`Self::shading`], for chained construction.
    pub fn with_shading(mut self, shading: Shading) -> Self {
        self.shading = shading;
        self
    }

    /// Sets [`Self::opacity`], for chained construction.
    pub fn with_opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }
}

/// One channel of a [`ChannelImageSeries`]: a grayscale matrix, the colour
/// it is shown in and its contrast window.
///
/// At each pixel a visible channel adds
/// `color · clamp((v − window[0]) / (window[1] − window[0]), 0, 1)^gamma`;
/// the sum is clamped to 1. A non-finite value adds nothing.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct ImageChannel {
    /// The channel's name, for its legend entry (for example `"DAPI"`).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "String::is_empty")
    )]
    pub name: String,
    pub matrix: MatrixRef,
    /// The colour full intensity adds (its alpha is not read).
    pub color: Color,
    /// The values shown as black and as full colour; finite, low end first.
    pub window: [f64; 2],
    /// The exponent applied to the windowed value; finite and positive
    /// (1, a straight ramp, by default).
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::defaults::channel_gamma",
            skip_serializing_if = "is_default_channel_gamma"
        )
    )]
    pub gamma: f32,
    /// Whether the channel adds to the image (true by default); a hidden
    /// channel keeps its matrix and settings.
    #[cfg_attr(
        feature = "serde",
        serde(default = "yes", skip_serializing_if = "is_true")
    )]
    pub visible: bool,
}

impl ImageChannel {
    /// A visible channel of `matrix` in `color`, `window[0]` black and
    /// `window[1]` full colour, with a straight ramp and no name.
    pub fn new(matrix: MatrixRef, color: Color, window: [f64; 2]) -> Self {
        Self {
            name: String::new(),
            matrix,
            color,
            window,
            gamma: crate::defaults::channel_gamma(),
            visible: true,
        }
    }

    /// Sets [`Self::name`], for chained construction.
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    /// Sets [`Self::gamma`], for chained construction.
    pub fn with_gamma(mut self, gamma: f32) -> Self {
        self.gamma = gamma;
        self
    }

    /// Sets [`Self::visible`], for chained construction.
    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }
}

#[cfg(feature = "serde")]
fn is_default_channel_gamma(gamma: &f32) -> bool {
    *gamma == crate::defaults::channel_gamma()
}

#[cfg(feature = "serde")]
fn yes() -> bool {
    true
}

#[cfg(feature = "serde")]
fn is_true(value: &bool) -> bool {
    *value
}

/// Without the `field` feature a heatmap, contours, a hexbin and an RGB
/// image are refused by name (#620).
#[cfg(all(test, feature = "helpers", not(feature = "field")))]
#[test]
fn a_field_series_is_refused_without_the_feature() {
    let grid = |prefix: &str| MatrixRef::columns_are_x((0..3).map(|i| format!("{prefix}{i}")));
    let config = crate::defaults::config();
    for item in [
        SeriesConfig::heatmap("h", "x", "y", grid("z")),
        SeriesConfig::contours("c", "x", "y", grid("z"), vec![0.5]),
        SeriesConfig::hexbin("b", "x", "y", grid("z")),
        SeriesConfig::rgb_image("i", "x", "y", grid("r"), grid("g"), grid("b")),
    ] {
        let error = config
            .validate_series(std::slice::from_ref(&item))
            .unwrap_err();
        assert_eq!(error.series_id.as_deref(), Some(item.series_id.as_str()));
        assert_eq!(
            error.kind,
            crate::RuleKind::FeatureDisabled {
                feature: "field".into()
            }
        );
    }
}

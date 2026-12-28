//! Tile matrices (#648): oncoprints, comutation plots, UpSet matrices,
//! alignment views and dot plots.
//!
//! A [`DataRenderType::TileMatrix`] series draws one glyph per entry in the
//! cell of a row and a column. The host gives the entries (rule 1): the row
//! (`y_column`), the column (`x_column`) and optionally the glyph
//! ([`TileMatrixSeries::glyph_column`]) of each, as `u32` index columns, or
//! no index columns at all in the dense layout
//! ([`TileMatrixSeries::dense_columns`]). The renderer places each glyph in
//! its cell, colours it and draws it: it counts, sorts and clusters
//! nothing. Frequencies, intersection sizes and dendrograms are host data or
//! other series.

use std::sync::Arc;

use super::*;

/// The shape of a [`TileGlyph`] inside its box.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum TileShape {
    /// The box itself, filled: a full tile, a half tile or a bar.
    Rect,
    /// A marker shape inscribed in the box, drawn as a scatter marker of
    /// that shape is: a dot, a triangle, a cross.
    Marker(ScatterShape),
    /// A letter (a residue of an alignment, #672): the bundled sans
    /// face's outline of the character, as tall as the box and centred in
    /// it, with its own proportions unless that makes it wider than the
    /// box, which narrows it; filled with the glyph's colour.
    /// Drawn only where the box is at least
    /// [`TileMatrixSeries::letter_min_px`] tall; a smaller one draws
    /// nothing, so a zoomed-out alignment shows its colours alone. Needs
    /// the `sequence` feature; any character but whitespace and control
    /// characters (one the face cannot draw is refused when the series is
    /// drawn).
    Letter(char),
}

impl TileShape {
    /// One value of every variant, in declaration order, with placeholder
    /// payloads: the list the renderer's tests drive through each `match`
    /// that takes a wildcard arm outside this crate. Not a host API (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[
        Self::Rect,
        Self::Marker(ScatterShape::CircleFilled),
        Self::Letter('A'),
    ];
}

/// [`TileShape::ALL`] lists every variant once, in declaration order (#551).
#[cfg(test)]
#[test]
fn tile_shape_all_lists_every_variant() {
    const ARMS: usize = 3;
    let position = |value: &TileShape| match value {
        TileShape::Rect => 0,
        TileShape::Marker(_) => 1,
        TileShape::Letter(_) => 2,
    };
    let positions: Vec<usize> = TileShape::ALL.iter().map(position).collect();
    assert_eq!(positions, (0..ARMS).collect::<Vec<_>>());
}

/// The outline of a [`TileGlyph`]: a stroke centred on its edge.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct TileOutline {
    pub color: Color,
    /// The stroke width in logical pixels, `0..=24`.
    pub width: f32,
}

impl TileOutline {
    /// An outline in `color`, `width` logical pixels wide.
    pub fn new(color: Color, width: f32) -> Self {
        Self { color, width }
    }
}

/// One glyph of a tile matrix series' glyph table
/// ([`TileMatrixSeries::glyphs`]): what an entry of that glyph draws in
/// its cell, and its legend name.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct TileGlyph {
    /// The legend and hover name, such as `Amplification` or `Missense`.
    /// At most 160 characters, one line.
    pub name: String,
    pub shape: TileShape,
    /// The glyph's box inside its cell as fractions `[x0, y0, x1, y1]`, each
    /// in `0..=1` with `x0 < x1` and `y0 < y1`, `y` measured upwards:
    /// `[0, 0, 1, 1]` is the whole cell, `[0, 1/3, 1, 2/3]` the middle third
    /// (a mutation bar over an amplification tile).
    pub bounds: [f32; 4],
    /// The fill colour. A colour map ([`TileMatrixSeries::color_map`])
    /// replaces it per entry.
    pub color: Color,
    /// The glyph's outline; `None` (omitted from JSON) draws none.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub outline: Option<TileOutline>,
}

impl TileGlyph {
    /// A glyph named `name` filling its whole cell in `color`.
    pub fn new(name: impl Into<String>, color: Color) -> Self {
        Self {
            name: name.into(),
            shape: TileShape::Rect,
            bounds: [0.0, 0.0, 1.0, 1.0],
            color,
            outline: None,
        }
    }

    /// Sets [`Self::shape`], for chained construction.
    pub fn with_shape(mut self, shape: TileShape) -> Self {
        self.shape = shape;
        self
    }

    /// Sets [`Self::bounds`], for chained construction.
    pub fn with_bounds(mut self, bounds: [f32; 4]) -> Self {
        self.bounds = bounds;
        self
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::outline`], for chained construction.
    pub fn with_outline(mut self, outline: Option<TileOutline>) -> Self {
        self.outline = outline;
        self
    }
}

/// A value column mapped to the size of each entry's glyph box (a dot
/// plot's fraction of cells expressing).
///
/// `domain_min..domain_max` maps onto `min_fraction..max_fraction` of the
/// glyph's box, scaled about its centre; values outside the domain clamp to
/// the ends and a NaN draws nothing. The domain is explicit: the renderer
/// never infers it from the column.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct TileSizeMap {
    /// Index-aligned with the series' entries.
    pub column: ColumnId,
    /// The value mapped to `min_fraction`.
    pub domain_min: f64,
    /// The value mapped to `max_fraction`.
    pub domain_max: f64,
    /// The box fraction at `domain_min`, in `0..=1`.
    pub min_fraction: f32,
    /// The box fraction at `domain_max`, in `0..=1`.
    pub max_fraction: f32,
    /// Whether the value is proportional to the glyph's area or its side.
    #[cfg_attr(feature = "serde", serde(default = "crate::defaults::size_scale"))]
    pub scale: SizeScale,
}

impl TileSizeMap {
    /// Size glyphs by `column`, mapping `domain_min..domain_max` onto
    /// `min_fraction..max_fraction` of their box in proportion to area.
    pub fn new(
        column: impl Into<ColumnId>,
        domain_min: f64,
        domain_max: f64,
        min_fraction: f32,
        max_fraction: f32,
    ) -> Self {
        Self {
            column: column.into(),
            domain_min,
            domain_max,
            min_fraction,
            max_fraction,
            scale: crate::defaults::size_scale(),
        }
    }

    /// Sets [`Self::scale`], for chained construction.
    pub fn with_scale(mut self, scale: SizeScale) -> Self {
        self.scale = scale;
        self
    }
}

/// The fields of a [`DataRenderType::TileMatrix`] series (#648).
///
/// **Entries.** Row `i` of the series' columns is one entry: its cell's
/// row is `y_column[i]` and its column `x_column[i]`, both `u32` index
/// columns: a category index on a categorical axis, an integer position on
/// a linear numeric one (cell `p` spans `p - 0.5..p + 0.5`). Several entries
/// may share a cell; they draw in entry order, so an amplification tile
/// under a mutation bar is two entries in that order. An index past the
/// axis' categories, or a NaN, draws nothing and picks nothing.
///
/// **Dense layout.** With [`Self::dense_columns`] set, `x_column` and
/// `y_column` are empty and entry `i` sits at row `i / n`, column `i % n`:
/// a clustered heatmap uploads only its value column.
///
/// The columns must be GPU resident; a streamed source is rejected with an
/// error. Drawn on a rectangular chart only. See
/// `Config::validate_tile_matrix_series`.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct TileMatrixSeries {
    /// The glyph table: shared storage, like a categorical axis' list. Any
    /// number of glyphs (rule 10); at least one.
    pub glyphs: Arc<[TileGlyph]>,
    /// Each entry's glyph, as a `u32` index into [`Self::glyphs`]; `None`
    /// (omitted from JSON) draws every entry with glyph 0. An index past
    /// the table draws nothing.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub glyph_column: Option<ColumnId>,
    /// The dense layout's column count, at least 1: `x_column` and
    /// `y_column` must then be empty. `None` (omitted from JSON) reads the
    /// index columns.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub dense_columns: Option<u32>,
    /// Colour each entry by a value column through `Config.colorbar`, which
    /// is the only authority on the range, scale, ramp and `nan_color`, as
    /// for a heatmap. Required in the dense layout's usual use, a heatmap,
    /// but not refused without it.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub color_map: Option<PointColorMap>,
    /// Size each entry's glyph box by a value column.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub size_map: Option<TileSizeMap>,
    /// A fill under every cell of the grid, drawn before the entries from
    /// the axes alone (the grey cells of an oncoprint); `None` (omitted from
    /// JSON) draws none. Needs categorical axes, or a dense layout.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub background: Option<Color>,
    /// The gap between neighbouring cells, `[across x, across y]`, in
    /// logical pixels, each `0..=64`: a glyph box is laid inside its cell
    /// shrunk by half the gap on each side. Default `[0, 0]`.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_zero_gap"))]
    pub cell_gap: [f32; 2],
    /// The smallest glyph box height, in device pixels (logical pixels
    /// times the export scale), at which a [`TileShape::Letter`] glyph
    /// draws its letter, `0..=256`. A smaller box draws nothing: which
    /// letters show is appearance, chosen on every draw from the cell size.
    /// Default 8 (omitted from JSON).
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "default_letter_min_px",
            skip_serializing_if = "is_default_letter_min_px"
        )
    )]
    pub letter_min_px: f32,
}

#[cfg(feature = "serde")]
fn is_zero_gap(gap: &[f32; 2]) -> bool {
    *gap == [0.0, 0.0]
}

/// [`TileMatrixSeries::letter_min_px`]'s default.
pub(crate) const DEFAULT_LETTER_MIN_PX: f32 = 8.0;

#[cfg(feature = "serde")]
fn default_letter_min_px() -> f32 {
    DEFAULT_LETTER_MIN_PX
}

#[cfg(feature = "serde")]
fn is_default_letter_min_px(v: &f32) -> bool {
    *v == DEFAULT_LETTER_MIN_PX
}

impl TileMatrixSeries {
    /// A tile matrix drawing every entry with the glyph table `glyphs`'
    /// first glyph: sparse, without maps, background or gap.
    pub fn new(glyphs: impl Into<Arc<[TileGlyph]>>) -> Self {
        Self {
            glyphs: glyphs.into(),
            glyph_column: None,
            dense_columns: None,
            color_map: None,
            size_map: None,
            background: None,
            cell_gap: [0.0, 0.0],
            letter_min_px: DEFAULT_LETTER_MIN_PX,
        }
    }

    /// Sets [`Self::glyphs`], for chained construction.
    pub fn with_glyphs(mut self, glyphs: impl Into<Arc<[TileGlyph]>>) -> Self {
        self.glyphs = glyphs.into();
        self
    }

    /// Sets [`Self::glyph_column`], for chained construction.
    pub fn with_glyph_column(mut self, column: Option<ColumnId>) -> Self {
        self.glyph_column = column;
        self
    }

    /// Sets [`Self::dense_columns`], for chained construction.
    pub fn with_dense_columns(mut self, columns: Option<u32>) -> Self {
        self.dense_columns = columns;
        self
    }

    /// Sets [`Self::color_map`], for chained construction.
    pub fn with_color_map(mut self, map: Option<PointColorMap>) -> Self {
        self.color_map = map;
        self
    }

    /// Sets [`Self::size_map`], for chained construction.
    pub fn with_size_map(mut self, map: Option<TileSizeMap>) -> Self {
        self.size_map = map;
        self
    }

    /// Sets [`Self::background`], for chained construction.
    pub fn with_background(mut self, color: Option<Color>) -> Self {
        self.background = color;
        self
    }

    /// Sets [`Self::cell_gap`], for chained construction.
    pub fn with_cell_gap(mut self, gap: [f32; 2]) -> Self {
        self.cell_gap = gap;
        self
    }

    /// Sets [`Self::letter_min_px`], for chained construction.
    pub fn with_letter_min_px(mut self, px: f32) -> Self {
        self.letter_min_px = px;
        self
    }

    /// Every column the series reads besides `x_column` and `y_column`: the
    /// glyph column and the colour and size maps' value columns, in that
    /// order.
    pub fn extra_columns(&self) -> impl Iterator<Item = &str> + '_ {
        self.glyph_column
            .as_deref()
            .into_iter()
            .chain(self.color_map.as_ref().map(|m| m.column.as_str()))
            .chain(self.size_map.as_ref().map(|m| m.column.as_str()))
    }

    /// The rules of the series on its own, as a bare [`crate::RuleKind`]:
    /// a glyph table of valid glyphs (a letter glyph needs the `sequence`
    /// feature and a drawable character), a letter threshold in range, a positive dense column count, a gap
    /// in range and a size map with a finite domain and fractions in range.
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        use crate::RuleKind;
        if self.glyphs.is_empty() {
            return Err(RuleKind::TileMatrixGlyphs);
        }
        let unit = |v: f32| (0.0..=1.0).contains(&v);
        for glyph in self.glyphs.iter() {
            let [x0, y0, x1, y1] = glyph.bounds;
            if !(unit(x0) && unit(y0) && unit(x1) && unit(y1) && x0 < x1 && y0 < y1) {
                return Err(RuleKind::TileGlyphBounds);
            }
            if glyph.name.chars().count() > 160 || glyph.name.contains(['\n', '\r']) {
                return Err(RuleKind::TileGlyphName);
            }
            if let TileShape::Letter(letter) = glyph.shape {
                if cfg!(not(feature = "sequence")) {
                    return Err(RuleKind::FeatureDisabled {
                        feature: "sequence".into(),
                    });
                }
                if letter.is_whitespace() || letter.is_control() {
                    return Err(RuleKind::TileGlyphStyle);
                }
            }
            if !color_ok(glyph.color)
                || glyph
                    .outline
                    .is_some_and(|o| !color_ok(o.color) || !(0.0..=24.0).contains(&o.width))
            {
                return Err(RuleKind::TileGlyphStyle);
            }
        }
        if self.dense_columns == Some(0) {
            return Err(RuleKind::TileMatrixDenseColumns);
        }
        if !self.cell_gap.iter().all(|g| (0.0..=64.0).contains(g)) {
            return Err(RuleKind::TileMatrixCellGap);
        }
        if !(0.0..=256.0).contains(&self.letter_min_px) {
            return Err(RuleKind::TileGlyphStyle);
        }
        if self.background.is_some_and(|c| !color_ok(c)) {
            return Err(RuleKind::TileGlyphStyle);
        }
        if let Some(map) = &self.size_map {
            let ok = map.domain_min.is_finite()
                && map.domain_max.is_finite()
                && map.domain_min != map.domain_max
                && unit(map.min_fraction)
                && unit(map.max_fraction);
            if !ok {
                return Err(RuleKind::TileMatrixSizeMap);
            }
        }
        Ok(())
    }
}

/// Whether every channel of `color` is finite and within 0..=1.
fn color_ok(color: Color) -> bool {
    [color.r, color.g, color.b, color.a]
        .iter()
        .all(|c| c.is_finite() && (0.0..=1.0).contains(c))
}

impl DataRenderType {
    /// The fields of a tile matrix series, or `None` for every other kind.
    pub fn tile_matrix(&self) -> Option<&TileMatrixSeries> {
        match self {
            DataRenderType::TileMatrix(tiles) => Some(tiles),
            _ => None,
        }
    }

    /// Whether this kind is gated by the `tile_matrix` feature (#620, #648).
    pub(crate) fn is_tile_matrix_kind(&self) -> bool {
        matches!(self, Self::TileMatrix(_))
    }
}

impl crate::config::Config {
    /// The chart rules of tile matrix series (#648): each is valid on its
    /// own ([`TileMatrixSeries`]), is drawn on a rectangular chart (not
    /// polar, ternary, parallel or 3D) whose scaling x and y axes are each
    /// categorical or linear numeric, unbroken and not genomic; a sparse
    /// series names both index columns and a dense one neither; and a
    /// background needs categorical axes or the dense layout.
    pub(crate) fn validate_tile_matrix_series(
        &self,
        series: &[SeriesConfig],
    ) -> Result<(), crate::RuleKind> {
        use crate::RuleKind;
        for item in series {
            let Some(tiles) = item.render_type.tile_matrix() else {
                continue;
            };
            if cfg!(not(feature = "tile_matrix")) {
                return Err(RuleKind::FeatureDisabled {
                    feature: "tile_matrix".into(),
                });
            }
            tiles.validate_rule()?;
            // Each series against the panel that draws it, as the 3D rules
            // read it (#522).
            let chart = self.series_chart(&item.series_id);
            if chart.polar().is_some()
                || chart.ternary().is_some()
                || chart.view_3d().is_some()
                || chart.parallel().is_some()
            {
                return Err(RuleKind::TileMatrixChart);
            }
            let dense = tiles.dense_columns.is_some();
            let named = !item.x_column.is_empty() && !item.y_column.is_empty();
            let empty = item.x_column.is_empty() && item.y_column.is_empty();
            // A dense series counts its entries by its value columns.
            let valued = tiles.extra_columns().next().is_some();
            if (dense && (!empty || !valued)) || (!dense && !named) {
                return Err(RuleKind::TileMatrixColumns);
            }
            if item.z_column.is_some()
                || item.x_segment_column.is_some()
                || item.y_segment_column.is_some()
            {
                return Err(RuleKind::TileMatrixColumns);
            }
            // The axes the series is scaled by: an overlay's own or, linked,
            // its chart's.
            let overlay = match self.layer_of_series(&item.series_id) {
                crate::layer::LayerRef::Overlay(index)
                | crate::layer::LayerRef::SubplotOverlay(_, index) => Some(index),
                _ => None,
            };
            let (x_axis, y_axis) = chart.scaling_axes(overlay);
            for axis in [x_axis, y_axis] {
                if axis.genomic.is_some()
                    || axis.breaks.is_some()
                    || (axis.categories.is_none() && axis.scale != AxisScale::Linear)
                {
                    return Err(RuleKind::TileMatrixAxes);
                }
            }
            if tiles.background.is_some()
                && !dense
                && (x_axis.categories.is_none() || y_axis.categories.is_none())
            {
                return Err(RuleKind::TileMatrixBackground);
            }
            if tiles.color_map.is_some() && chart.colorbar.is_none() {
                return Err(RuleKind::TileMatrixColorMap);
            }
        }
        Ok(())
    }
}

impl crate::config::Config {
    /// The category order rule (#648, #647): only the families that read a
    /// [`crate::config::AxisOptions::category_order`] are drawn on an axis
    /// with one: tile matrices and category bars. A line or a scatter
    /// joins or places its points in data order, which a reorder would
    /// scramble. A rule over every series, on the axes each is scaled by.
    pub(crate) fn validate_category_order_series(
        &self,
        series: &[SeriesConfig],
    ) -> Result<(), crate::RuleKind> {
        for item in series {
            if item.render_type.tile_matrix().is_some()
                || item.render_type.category_bars().is_some()
            {
                continue;
            }
            let chart = self.series_chart(&item.series_id);
            let overlay = match self.layer_of_series(&item.series_id) {
                crate::layer::LayerRef::Overlay(index)
                | crate::layer::LayerRef::SubplotOverlay(_, index) => Some(index),
                _ => None,
            };
            let (x_axis, y_axis) = chart.scaling_axes(overlay);
            let (x_axis, y_axis) = (Some(x_axis), Some(y_axis));
            // A tree's leaf `r` stands in slot `r` (#647): its leaf axis may
            // carry the order its leaves were clustered into, read by the
            // tile matrix and bars beside it; the renderer holds the leaf
            // count to the category count. Its depth axis may not.
            let (x_axis, y_axis) = match item.render_type.tree().map(|tree| tree.depth_axis) {
                Some(crate::hierarchy::TreeAxis::X) => (x_axis, None),
                Some(crate::hierarchy::TreeAxis::Y) => (None, y_axis),
                _ => (x_axis, y_axis),
            };
            if x_axis.is_some_and(|axis| axis.category_order.is_some())
                || y_axis.is_some_and(|axis| axis.category_order.is_some())
            {
                return Err(crate::RuleKind::CategoryOrderSeries);
            }
        }
        Ok(())
    }
}

// The rules these tests read are the `tile_matrix` feature's.
#[cfg(all(test, feature = "tile_matrix"))]
mod tests {
    use super::*;
    use crate::config::{Category, Config};

    fn categories(n: usize) -> Option<Arc<[Category]>> {
        Some(
            (0..n)
                .map(|i| Category::new(format!("c{i}"), format!("C{i}")))
                .collect(),
        )
    }

    fn chart(rows: usize, columns: usize) -> Config {
        let mut config = crate::defaults::config();
        config.bottom_x.categories = categories(columns);
        config.left_y.categories = categories(rows);
        config
    }

    fn glyphs() -> Arc<[TileGlyph]> {
        vec![
            TileGlyph::new("Amplification", Color::rgb(0.9, 0.1, 0.1)),
            TileGlyph::new("Missense", Color::rgb(0.1, 0.6, 0.1)).with_bounds([
                0.0,
                1.0 / 3.0,
                1.0,
                2.0 / 3.0,
            ]),
            TileGlyph::new("Germline", Color::BLACK)
                .with_shape(TileShape::Marker(ScatterShape::TriangleFilled))
                .with_bounds([0.25, 0.25, 0.75, 0.75])
                .with_outline(Some(TileOutline::new(Color::WHITE, 1.0))),
        ]
        .into()
    }

    fn sparse(id: &str) -> SeriesConfig {
        SeriesConfig::new(
            id,
            "col",
            "row",
            DataRenderType::TileMatrix(
                TileMatrixSeries::new(glyphs()).with_glyph_column(Some("kind".into())),
            ),
        )
    }

    fn reason(config: &Config, series: &[SeriesConfig]) -> Option<crate::RuleKind> {
        config.validate_series(series).err().map(|e| e.kind)
    }

    #[test]
    fn a_sparse_and_a_dense_tile_matrix_validate() {
        let mut config = chart(3, 4);
        config.colorbar = Some(crate::defaults::color_bar_options());
        assert_eq!(reason(&config, &[sparse("t")]), None);
        let dense = SeriesConfig::new(
            "d",
            "",
            "",
            DataRenderType::TileMatrix(
                TileMatrixSeries::new(glyphs())
                    .with_dense_columns(Some(4))
                    .with_color_map(Some(crate::data_config::PointColorMap::new("v")))
                    .with_background(Some(Color::rgb(0.9, 0.9, 0.9))),
            ),
        );
        assert_eq!(reason(&config, &[dense.clone()]), None);
        // A dense series reads its entries from a value column: with none
        // it has no entries to count.
        let mut empty = dense.clone();
        if let DataRenderType::TileMatrix(tiles) = &mut empty.render_type {
            tiles.color_map = None;
        }
        assert_eq!(
            reason(&config, &[empty]),
            Some(crate::RuleKind::TileMatrixColumns)
        );
        // A numeric axis takes integer positions; a background then needs
        // categories or the dense layout.
        let mut numeric = config.clone();
        numeric.bottom_x.categories = None;
        assert_eq!(reason(&numeric, &[sparse("t")]), None);
        assert_eq!(reason(&numeric, &[dense]), None);
        let mut back = sparse("t");
        if let DataRenderType::TileMatrix(t) = &mut back.render_type {
            t.background = Some(Color::WHITE);
        }
        assert_eq!(
            reason(&numeric, &[back]),
            Some(crate::RuleKind::TileMatrixBackground)
        );
    }

    #[test]
    fn tile_matrix_rules_name_each_broken_field() {
        let config = chart(3, 4);
        let with = |edit: &dyn Fn(&mut SeriesConfig)| {
            let mut series = sparse("t");
            edit(&mut series);
            reason(&config, &[series])
        };
        fn edit_tiles(s: &mut SeriesConfig, f: impl FnOnce(&mut TileMatrixSeries)) {
            if let DataRenderType::TileMatrix(t) = &mut s.render_type {
                f(t);
            }
        }
        use crate::RuleKind::*;
        assert_eq!(
            with(&|s| edit_tiles(s, |t| t.glyphs = Vec::new().into())),
            Some(TileMatrixGlyphs)
        );
        assert_eq!(
            with(&|s| edit_tiles(s, |t| {
                t.glyphs =
                    vec![TileGlyph::new("a", Color::BLACK).with_bounds([0.5, 0.0, 0.5, 1.0])].into()
            })),
            Some(TileGlyphBounds)
        );
        assert_eq!(
            with(&|s| edit_tiles(s, |t| {
                t.glyphs = vec![TileGlyph::new("two\nlines", Color::BLACK)].into()
            })),
            Some(TileGlyphName)
        );
        assert_eq!(
            with(&|s| edit_tiles(s, |t| {
                t.glyphs = vec![TileGlyph::new("a", Color::new(2.0, 0.0, 0.0, 1.0))].into()
            })),
            Some(TileGlyphStyle)
        );
        assert_eq!(
            with(&|s| edit_tiles(s, |t| t.cell_gap = [65.0, 0.0])),
            Some(TileMatrixCellGap)
        );
        assert_eq!(
            with(&|s| edit_tiles(s, |t| {
                t.size_map = Some(TileSizeMap::new("v", 1.0, 1.0, 0.2, 1.0))
            })),
            Some(TileMatrixSizeMap)
        );
        assert_eq!(
            with(&|s| edit_tiles(s, |t| t.color_map = Some(PointColorMap::new("v")))),
            Some(TileMatrixColorMap)
        );
        // A sparse series names both index columns, a dense one neither.
        assert_eq!(with(&|s| s.x_column.clear()), Some(TileMatrixColumns));
        assert_eq!(
            with(&|s| edit_tiles(s, |t| t.dense_columns = Some(4))),
            Some(TileMatrixColumns)
        );
        assert_eq!(
            with(&|s| edit_tiles(s, |t| t.dense_columns = Some(0))),
            Some(TileMatrixDenseColumns)
        );
        assert_eq!(
            with(&|s| s.z_column = Some("z".into())),
            Some(TileMatrixColumns)
        );
        let mut log = chart(3, 4);
        log.bottom_x.categories = None;
        log.bottom_x.scale = AxisScale::Logarithmic;
        log.bottom_x.min = 1.0;
        assert_eq!(reason(&log, &[sparse("t")]), Some(TileMatrixAxes));
        let mut polar = chart(3, 4);
        polar.set_polar(Some(crate::defaults::polar_options()));
        assert!(polar.validate_series(&[sparse("t")]).is_err());
    }

    #[test]
    fn a_category_order_is_a_permutation_read_by_tile_matrices_and_bars() {
        let mut config = chart(3, 4);
        config.left_y.category_order = Some(vec![2, 0, 1].into());
        assert_eq!(config.left_y.validate_categories(), Ok(()));
        assert_eq!(reason(&config, &[sparse("t")]), None);
        assert_eq!(config.left_y.category_in_slot(0), 2);
        assert_eq!(config.left_y.category_in_slot(2), 1);
        // Another family on the ordered axis is refused.
        let markers = SeriesConfig::new(
            "m",
            "col",
            "row",
            DataRenderType::Xy(XySeries::new(Some(DataScatterStyleConfig::new()), None)),
        );
        assert_eq!(
            reason(&config, &[sparse("t"), markers]),
            Some(crate::RuleKind::CategoryOrderSeries)
        );
        // Category bars read the order (#647): horizontal bars over the
        // ordered rows, the value along a numeric x.
        let mut bar_chart = config.clone().with_bar_groups(Some(
            crate::data_config::BarGroups::new()
                .with_direction(crate::data_config::CategoryBarDirection::Horizontal),
        ));
        bar_chart.bottom_x.categories = None;
        let bars = SeriesConfig::new(
            "b",
            "row",
            "value",
            DataRenderType::CategoryBars(crate::data_config::CategoryBarSeries::new(Color::rgb(
                0.2, 0.4, 0.8,
            ))),
        );
        assert_eq!(reason(&bar_chart, &[bars]), None);
        // A tree reads the order on its leaf axis only (#647): depth along
        // x puts its leaves on the ordered y.
        #[cfg(feature = "hierarchy")]
        {
            use crate::hierarchy::{TreeAxis, TreeSeries};
            let tree = |depth_axis| {
                let tree = TreeSeries::new(crate::data_config::DataLineStyleConfig::new())
                    .with_depth_axis(depth_axis);
                let (x, y) = match depth_axis {
                    TreeAxis::Y => ("tree", "distance"),
                    _ => ("distance", "tree"),
                };
                SeriesConfig::new("tree", x, y, DataRenderType::Tree(tree))
            };
            let mut tree_chart = config.clone();
            tree_chart.bottom_x.categories = None;
            assert_eq!(reason(&tree_chart, &[tree(TreeAxis::X)]), None);
            assert_eq!(
                reason(&tree_chart, &[tree(TreeAxis::Y)]),
                Some(crate::RuleKind::CategoryOrderSeries)
            );
        }
        for bad in [vec![0, 1], vec![0, 1, 1], vec![0, 1, 3]] {
            config.left_y.category_order = Some(bad.into());
            assert_eq!(
                config.left_y.validate_categories_rule(),
                Err(crate::RuleKind::CategoryOrderLength)
            );
        }
        let mut uncategorized = crate::defaults::config();
        uncategorized.left_y.category_order = Some(vec![0].into());
        assert_eq!(
            uncategorized.left_y.validate_categories_rule(),
            Err(crate::RuleKind::CategoryOrderLength)
        );
    }

    #[test]
    fn a_tile_matrix_visits_its_columns_and_steps_its_entries() {
        let mut series = sparse("t");
        if let DataRenderType::TileMatrix(t) = &mut series.render_type {
            t.color_map = Some(PointColorMap::new("value"));
            t.size_map = Some(TileSizeMap::new("frac", 0.0, 1.0, 0.1, 1.0));
        }
        let mut seen = Vec::new();
        series.visit_columns(&mut |c| seen.push(c.to_owned()));
        assert_eq!(seen, ["col", "row", "kind", "value", "frac"]);
        let dense = SeriesConfig::new(
            "d",
            "",
            "",
            DataRenderType::TileMatrix(
                TileMatrixSeries::new(glyphs())
                    .with_dense_columns(Some(2))
                    .with_color_map(Some(PointColorMap::new("value"))),
            ),
        );
        let mut seen = Vec::new();
        dense.visit_columns(&mut |c| seen.push(c.to_owned()));
        assert_eq!(seen, ["value"]);
        let mut config = chart(3, 4);
        config.picked_data = Some(crate::config::DataSelectionsConfig::new().with_refs(vec![
            crate::config::PickedDataRef::Point {
                source_id: None,
                series_id: "t".into(),
                point_index: 1,
            },
        ]));
        let len = |_: &str| Some(5);
        assert_eq!(config.step_selection(&[sparse("t")], 2, 0, len), Ok(true));
        assert!(matches!(
            config.picked_data.as_ref().and_then(|p| p.refs.first()),
            Some(crate::config::PickedDataRef::Point { point_index: 3, .. })
        ));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn a_tile_matrix_and_a_category_order_round_trip() {
        let mut config = chart(3, 4);
        config.left_y.category_order = Some(vec![1, 2, 0].into());
        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("\"category_order\":[1,2,0]"), "{json}");
        let back: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(back, config);
        let plain = serde_json::to_string(&crate::defaults::config()).unwrap();
        assert!(!plain.contains("category_order"));
        let series = sparse("t");
        let json = serde_json::to_string(&series).unwrap();
        assert!(json.contains("\"TileMatrix\""), "{json}");
        assert!(!json.contains("cell_gap") && !json.contains("dense_columns"));
        let back: SeriesConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back, series);
        assert_eq!(serde_json::to_string(&back).unwrap(), json);
        assert!(!json.contains("letter_min_px"), "{json}");
        // A letter glyph and a threshold that is not the default (#672).
        let mut letters = sparse("letters");
        if let DataRenderType::TileMatrix(t) = &mut letters.render_type {
            t.glyphs =
                vec![TileGlyph::new("Ala", Color::BLACK).with_shape(TileShape::Letter('A'))].into();
            t.letter_min_px = 12.0;
        }
        let json = serde_json::to_string(&letters).unwrap();
        assert!(
            json.contains("{\"Letter\":\"A\"}") && json.contains("\"letter_min_px\":12.0"),
            "{json}"
        );
        let back: SeriesConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back, letters);
        assert_eq!(serde_json::to_string(&back).unwrap(), json);
    }

    /// A letter glyph validates with the `sequence` feature; whitespace, a
    /// control character and a threshold outside `0..=256` do not (#672).
    #[cfg(feature = "sequence")]
    #[test]
    fn letter_glyphs_and_their_threshold_validate() {
        let config = chart(3, 4);
        let with = |ch: char, min: f32| {
            let mut series = sparse("t");
            if let DataRenderType::TileMatrix(t) = &mut series.render_type {
                t.glyphs =
                    vec![TileGlyph::new("x", Color::BLACK).with_shape(TileShape::Letter(ch))]
                        .into();
                t.letter_min_px = min;
            }
            reason(&config, &[series])
        };
        use crate::RuleKind::TileGlyphStyle;
        assert_eq!(with('W', 8.0), None);
        assert_eq!(with('W', 0.0), None);
        assert_eq!(with('W', 256.0), None);
        assert_eq!(with(' ', 8.0), Some(TileGlyphStyle));
        assert_eq!(with('\n', 8.0), Some(TileGlyphStyle));
        assert_eq!(with('W', -1.0), Some(TileGlyphStyle));
        assert_eq!(with('W', 300.0), Some(TileGlyphStyle));
        assert_eq!(with('W', f32::NAN), Some(TileGlyphStyle));
    }
}

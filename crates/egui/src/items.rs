//! The plot items: [`Line`], [`Points`], [`BarChart`] and [`Heatmap`].
//!
//! An item borrows the host's data as [`ColumnSource`]s for one frame. The
//! plot uploads a column to the renderer's GPU pool the first time it sees
//! it, and again only when the item's revision or the column's length
//! changes; the pool holds the only copy (rules 2 and 5).

use std::hash::{Hash, Hasher};

use renderer::data_config::{MatrixOrientation, MatrixRef, ScatterShape};
use renderer::line::LineStylePreset;
use renderer::{Color, ColorCycle, ColorMap, ColumnPairWriter, ColumnSource, SeriesConfig};

/// A column of `0, 1, …, n - 1`: a bar chart's category positions, written
/// straight into the upload without a list.
pub(crate) struct Positions(pub(crate) usize);

impl ColumnSource for Positions {
    fn len(&self) -> usize {
        self.0
    }

    fn write_pairs(&self, dst: &mut ColumnPairWriter<'_>) {
        for index in 0..self.0 {
            dst.write_value(index, index as f64);
        }
    }
}

/// A borrowed source, sized so it can be stored behind `dyn`.
struct Borrowed<'a, S: ColumnSource + ?Sized>(&'a S);

impl<S: ColumnSource + ?Sized> ColumnSource for Borrowed<'_, S> {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn write_pairs(&self, dst: &mut ColumnPairWriter<'_>) {
        self.0.write_pairs(dst);
    }

    fn lanes(&self) -> renderer::ColumnLanes {
        self.0.lanes()
    }

    fn write_pair_range(
        &self,
        start: u64,
        dst: &mut ColumnPairWriter<'_>,
    ) -> Result<(), renderer::ColumnRangeWriteError> {
        self.0.write_pair_range(start, dst)
    }
}

type Source<'a> = Box<dyn ColumnSource + 'a>;

fn borrow<'a, S: ColumnSource + ?Sized>(source: &'a S) -> Source<'a> {
    Box::new(Borrowed(source))
}

/// How a [`Line`] is stroked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LineStyle {
    /// A solid line.
    #[default]
    Solid,
    /// Dashes.
    Dashed,
    /// Dots.
    Dotted,
    /// Dashes and dots.
    DashDot,
}

impl LineStyle {
    pub(crate) fn preset(self) -> LineStylePreset {
        match self {
            Self::Solid => LineStylePreset::Solid,
            Self::Dashed => LineStylePreset::Dash,
            Self::Dotted => LineStylePreset::Dot,
            Self::DashDot => LineStylePreset::DashDot,
        }
    }
}

/// The shape of a [`Points`] marker.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MarkerShape {
    /// A circle.
    #[default]
    Circle,
    /// A square.
    Square,
    /// A diamond.
    Diamond,
    /// A cross (×).
    Cross,
    /// A plus (+).
    Plus,
    /// A triangle pointing up.
    Up,
    /// A triangle pointing down.
    Down,
    /// A triangle pointing left.
    Left,
    /// A triangle pointing right.
    Right,
}

impl MarkerShape {
    fn shape(self, filled: bool) -> ScatterShape {
        match (self, filled) {
            (Self::Circle, true) => ScatterShape::CircleFilled,
            (Self::Circle, false) => ScatterShape::Circle,
            (Self::Square, true) => ScatterShape::SquareFilled,
            (Self::Square, false) => ScatterShape::Square,
            (Self::Diamond, true) => ScatterShape::DiamondFilled,
            (Self::Diamond, false) => ScatterShape::Diamond,
            (Self::Cross, _) => ScatterShape::Cross,
            (Self::Plus, _) => ScatterShape::Plus,
            (Self::Up, true) => ScatterShape::TriangleFilled,
            (Self::Up, false) => ScatterShape::Triangle,
            (Self::Down, _) => ScatterShape::TriangleDown,
            (Self::Left, _) => ScatterShape::TriangleLeft,
            (Self::Right, _) => ScatterShape::TriangleRight,
        }
    }
}

/// egui's colour as a figgy colour.
pub(crate) fn color(color: egui::Color32) -> Color {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    Color::from_rgba8(r, g, b, a)
}

/// Colour `index` of figgy's default palette, for an item that sets none.
fn palette(index: usize) -> Color {
    ColorCycle::DEFAULT.color(index)
}

/// A line through `(x[i], y[i])`.
pub struct Line<'a> {
    pub(crate) name: String,
    x: Source<'a>,
    y: Source<'a>,
    color: Option<egui::Color32>,
    width: f32,
    style: LineStyle,
    fill: Option<f32>,
    revision: u64,
}

impl<'a> Line<'a> {
    /// A line named `name` (its legend entry) through the host's `x` and `y`
    /// columns: slices such as `&[f64]` or `&[f32]`, or any type that
    /// implements [`ColumnSource`].
    pub fn new<X, Y>(name: impl Into<String>, x: &'a X, y: &'a Y) -> Self
    where
        X: ColumnSource + ?Sized,
        Y: ColumnSource + ?Sized,
    {
        Self {
            name: name.into(),
            x: borrow(x),
            y: borrow(y),
            color: None,
            width: 1.5,
            style: LineStyle::Solid,
            fill: None,
            revision: 0,
        }
    }

    /// The line's colour (default: the next palette colour).
    pub fn color(mut self, color: impl Into<egui::Color32>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// The line's width, in points.
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// How the line is stroked.
    pub fn style(mut self, style: LineStyle) -> Self {
        self.style = style;
        self
    }

    /// Fills between the line and `y = y_reference`.
    pub fn fill(mut self, y_reference: f32) -> Self {
        self.fill = Some(y_reference);
        self
    }

    /// The data's revision: change it when the values change in place. A
    /// changed revision or length uploads the columns again; an unchanged
    /// one uploads nothing.
    pub fn revision(mut self, revision: u64) -> Self {
        self.revision = revision;
        self
    }
}

/// Markers at `(x[i], y[i])`.
pub struct Points<'a> {
    pub(crate) name: String,
    x: Source<'a>,
    y: Source<'a>,
    x_errors: Option<Source<'a>>,
    y_errors: Option<Source<'a>>,
    color: Option<egui::Color32>,
    radius: f32,
    shape: MarkerShape,
    filled: bool,
    revision: u64,
}

impl<'a> Points<'a> {
    /// Markers named `name` at the host's `x` and `y` columns.
    pub fn new<X, Y>(name: impl Into<String>, x: &'a X, y: &'a Y) -> Self
    where
        X: ColumnSource + ?Sized,
        Y: ColumnSource + ?Sized,
    {
        Self {
            name: name.into(),
            x: borrow(x),
            y: borrow(y),
            x_errors: None,
            y_errors: None,
            color: None,
            radius: 3.0,
            shape: MarkerShape::Circle,
            filled: true,
            revision: 0,
        }
    }

    /// The markers' colour (default: the next palette colour).
    pub fn color(mut self, color: impl Into<egui::Color32>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// The markers' radius, in points.
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    /// The markers' shape.
    pub fn shape(mut self, shape: MarkerShape) -> Self {
        self.shape = shape;
        self
    }

    /// Symmetric error bars along y: `±errors[i]` at each point, from the
    /// host's column.
    pub fn y_errors<E: ColumnSource + ?Sized>(mut self, errors: &'a E) -> Self {
        self.y_errors = Some(borrow(errors));
        self
    }

    /// Symmetric error bars along x: `±errors[i]` at each point.
    pub fn x_errors<E: ColumnSource + ?Sized>(mut self, errors: &'a E) -> Self {
        self.x_errors = Some(borrow(errors));
        self
    }

    /// Filled (the default) or outlined markers.
    pub fn filled(mut self, filled: bool) -> Self {
        self.filled = filled;
        self
    }

    /// The data's revision ([`Line::revision`]).
    pub fn revision(mut self, revision: u64) -> Self {
        self.revision = revision;
        self
    }
}

/// One bar per category, `values[i]` high.
pub struct BarChart<'a> {
    pub(crate) name: String,
    pub(crate) values: Source<'a>,
    pub(crate) categories: Option<Vec<String>>,
    color: Option<egui::Color32>,
    pub(crate) width: Option<f32>,
    revision: u64,
}

impl<'a> BarChart<'a> {
    /// Bars named `name` of the host's `values` column, one per category.
    pub fn new<V: ColumnSource + ?Sized>(name: impl Into<String>, values: &'a V) -> Self {
        Self {
            name: name.into(),
            values: borrow(values),
            categories: None,
            color: None,
            width: None,
            revision: 0,
        }
    }

    /// The category names, one per bar (default: `0`, `1`, …). The first
    /// bar chart of a plot names the plot's categories.
    pub fn categories<S: AsRef<str>>(mut self, names: impl IntoIterator<Item = S>) -> Self {
        self.categories = Some(
            names
                .into_iter()
                .map(|name| name.as_ref().to_owned())
                .collect(),
        );
        self
    }

    /// The bars' colour (default: the next palette colour).
    pub fn color(mut self, color: impl Into<egui::Color32>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// The share of a category's slot the bars fill, `0..=1`.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// The data's revision ([`Line::revision`]).
    pub fn revision(mut self, revision: u64) -> Self {
        self.revision = revision;
        self
    }
}

/// A histogram of host-binned data: bin `i` spans `edges[i]..edges[i + 1]`
/// and is `counts[i]` high. The host bins the data (rule 1); the plot draws
/// the bins.
pub struct Histogram<'a> {
    pub(crate) name: String,
    edges: Source<'a>,
    counts: Source<'a>,
    color: Option<egui::Color32>,
    revision: u64,
}

impl<'a> Histogram<'a> {
    /// A histogram named `name` over the host's bin `edges` (one more than
    /// the bins) and `counts`.
    pub fn new<E, C>(name: impl Into<String>, edges: &'a E, counts: &'a C) -> Self
    where
        E: ColumnSource + ?Sized,
        C: ColumnSource + ?Sized,
    {
        Self {
            name: name.into(),
            edges: borrow(edges),
            counts: borrow(counts),
            color: None,
            revision: 0,
        }
    }

    /// The bins' colour (default: the next palette colour).
    pub fn color(mut self, color: impl Into<egui::Color32>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// The data's revision ([`Line::revision`]).
    pub fn revision(mut self, revision: u64) -> Self {
        self.revision = revision;
        self
    }
}

/// A heatmap: cell `(i, j)` at `(x[i], y[j])`, coloured by `columns[i][j]`
/// through a colour map.
pub struct Heatmap<'a> {
    pub(crate) name: String,
    x: Source<'a>,
    y: Source<'a>,
    columns: Vec<Source<'a>>,
    pub(crate) colormap: Option<ColorMap>,
    revision: u64,
}

impl<'a> Heatmap<'a> {
    /// A heatmap named `name` over the cell centres `x` and `y`, with one
    /// host column per x position holding that column's values along y.
    pub fn new<X, Y, C>(
        name: impl Into<String>,
        x: &'a X,
        y: &'a Y,
        columns: impl IntoIterator<Item = &'a C>,
    ) -> Self
    where
        X: ColumnSource + ?Sized,
        Y: ColumnSource + ?Sized,
        C: ColumnSource + ?Sized + 'a,
    {
        Self {
            name: name.into(),
            x: borrow(x),
            y: borrow(y),
            columns: columns.into_iter().map(|column| borrow(column)).collect(),
            colormap: None,
            revision: 0,
        }
    }

    /// The colour map (default: the colour bar's).
    pub fn colormap(mut self, colormap: ColorMap) -> Self {
        self.colormap = Some(colormap);
        self
    }

    /// The data's revision ([`Line::revision`]).
    pub fn revision(mut self, revision: u64) -> Self {
        self.revision = revision;
        self
    }
}

/// An item as the plot collects it.
pub(crate) enum Item<'a> {
    Line(Line<'a>),
    Points(Points<'a>),
    Bars(BarChart<'a>),
    Histogram(Histogram<'a>),
    Heatmap(Heatmap<'a>),
}

impl<'a> Item<'a> {
    pub(crate) fn name(&self) -> &str {
        match self {
            Self::Line(item) => &item.name,
            Self::Points(item) => &item.name,
            Self::Bars(item) => &item.name,
            Self::Histogram(item) => &item.name,
            Self::Heatmap(item) => &item.name,
        }
    }

    pub(crate) fn revision(&self) -> u64 {
        match self {
            Self::Line(item) => item.revision,
            Self::Points(item) => item.revision,
            Self::Bars(item) => item.revision,
            Self::Histogram(item) => item.revision,
            Self::Heatmap(item) => item.revision,
        }
    }

    /// Visits each column of the item with its role.
    pub(crate) fn for_each_column(&self, mut visit: impl FnMut(Role, &dyn ColumnSource)) {
        match self {
            Self::Line(Line { x, y, .. }) => {
                visit(Role::X, x.as_ref());
                visit(Role::Y, y.as_ref());
            }
            Self::Points(points) => {
                visit(Role::X, points.x.as_ref());
                visit(Role::Y, points.y.as_ref());
                if let Some(errors) = &points.x_errors {
                    visit(Role::XErrors, errors.as_ref());
                }
                if let Some(errors) = &points.y_errors {
                    visit(Role::YErrors, errors.as_ref());
                }
            }
            Self::Histogram(histogram) => {
                visit(Role::X, histogram.edges.as_ref());
                visit(Role::Y, histogram.counts.as_ref());
            }
            Self::Bars(bars) => {
                visit(Role::X, &Positions(bars.values.len()));
                visit(Role::Y, bars.values.as_ref());
            }
            Self::Heatmap(heatmap) => {
                visit(Role::X, heatmap.x.as_ref());
                visit(Role::Y, heatmap.y.as_ref());
                for (index, column) in heatmap.columns.iter().enumerate() {
                    visit(Role::Matrix(index), column.as_ref());
                }
            }
        }
    }

    /// The fingerprint of the item's appearance (not its data).
    pub(crate) fn hash_style(&self, hasher: &mut impl Hasher) {
        self.name().hash(hasher);
        match self {
            Self::Line(line) => {
                0_u8.hash(hasher);
                line.color.hash(hasher);
                line.width.to_bits().hash(hasher);
                line.style.hash(hasher);
                line.fill.map(f32::to_bits).hash(hasher);
            }
            Self::Points(points) => {
                1_u8.hash(hasher);
                points.color.hash(hasher);
                points.radius.to_bits().hash(hasher);
                points.shape.hash(hasher);
                points.filled.hash(hasher);
                points.x_errors.is_some().hash(hasher);
                points.y_errors.is_some().hash(hasher);
            }
            Self::Bars(bars) => {
                2_u8.hash(hasher);
                bars.color.hash(hasher);
                bars.categories.hash(hasher);
                bars.width.map(f32::to_bits).hash(hasher);
            }
            Self::Histogram(histogram) => {
                4_u8.hash(hasher);
                histogram.color.hash(hasher);
            }
            Self::Heatmap(heatmap) => {
                3_u8.hash(hasher);
                heatmap.columns.len().hash(hasher);
                heatmap
                    .colormap
                    .as_ref()
                    .map(|map| format!("{map:?}"))
                    .hash(hasher);
            }
        }
    }

    /// The item's series over the columns `id` names, styled for a
    /// document drawn at `pixels_per_point`. `index` picks the default
    /// palette colour.
    pub(crate) fn series(
        &self,
        index: usize,
        pixels_per_point: f32,
        id: impl Fn(Role) -> String,
    ) -> SeriesConfig {
        let series_id = format!("item{index}");
        let paint =
            |explicit: Option<egui::Color32>| explicit.map_or_else(|| palette(index), color);
        match self {
            Self::Line(line) => {
                let mut series = SeriesConfig::line(series_id, id(Role::X), id(Role::Y))
                    .label(&line.name)
                    .color(paint(line.color))
                    .width(line.width * pixels_per_point)
                    .dash(line.style.preset());
                if let Some(y) = line.fill {
                    series = series.fill_to(f64::from(y));
                }
                series
            }
            Self::Points(points) => {
                let mut series = SeriesConfig::scatter(series_id, id(Role::X), id(Role::Y))
                    .label(&points.name)
                    .color(paint(points.color))
                    .marker(
                        points.shape.shape(points.filled),
                        2.0 * points.radius * pixels_per_point,
                    );
                if points.x_errors.is_some() {
                    series = series.x_errors(id(Role::XErrors));
                }
                if points.y_errors.is_some() {
                    series = series.y_errors(id(Role::YErrors));
                }
                series
            }
            Self::Histogram(histogram) => {
                SeriesConfig::histogram(series_id, id(Role::X), id(Role::Y))
                    .label(&histogram.name)
                    .color(paint(histogram.color))
            }
            Self::Bars(bars) => SeriesConfig::category_bars(series_id, id(Role::X), id(Role::Y))
                .label(&bars.name)
                .color(paint(bars.color)),
            Self::Heatmap(heatmap) => SeriesConfig::heatmap(
                series_id,
                id(Role::X),
                id(Role::Y),
                MatrixRef::new(
                    (0..heatmap.columns.len())
                        .map(|index| id(Role::Matrix(index)))
                        .collect(),
                    MatrixOrientation::ColumnsAreX,
                ),
            )
            .label(&heatmap.name),
        }
    }
}

/// What a column is to its item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Role {
    X,
    Y,
    XErrors,
    YErrors,
    Matrix(usize),
}

impl std::fmt::Display for Role {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::X => f.write_str("x"),
            Self::Y => f.write_str("y"),
            Self::XErrors => f.write_str("xe"),
            Self::YErrors => f.write_str("ye"),
            Self::Matrix(index) => write!(f, "m{index}"),
        }
    }
}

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

/// An item's id ([`Line::id`] and the others): an [`egui::Id`] as given,
/// or a string or integer, hashed once (`.id("sig1")`, `.id(3)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IdSource(pub(crate) egui::Id);

impl From<egui::Id> for IdSource {
    fn from(id: egui::Id) -> Self {
        Self(id)
    }
}

macro_rules! hashed_id {
    ($($t:ty),*) => {$(
        impl From<$t> for IdSource {
            fn from(source: $t) -> Self {
                Self(egui::Id::unique(source))
            }
        }
    )*};
}

hashed_id!(
    &str, String, &String, u8, u16, u32, u64, usize, i8, i16, i32, i64, isize
);

#[cfg(test)]
mod id_source_tests {
    use super::IdSource;

    #[test]
    fn an_egui_id_is_used_as_given_and_a_string_is_hashed_once() {
        let id = egui::Id::unique("given");
        assert_eq!(IdSource::from(id).0, id);
        assert_eq!(IdSource::from("given").0, id);
    }
}

/// `PlotData` is implemented here only: its upload methods are not part of
/// the crate's API (a host lends its own source through [`HostColumn`]).
mod sealed {
    pub trait Sealed {}
}

/// The data a plot item draws: a column the renderer uploads, and the one
/// value the hover tooltip reads back from it. An item takes it by
/// reference (`&xs`); a host's own [`ColumnSource`] goes in a [`HostColumn`].
///
/// Implemented for the slices a host holds (`[f64]`, `[f32]`, `[u32]`,
/// `[Option<f64>]`) and for `Vec`s, arrays, `Box<[T]>`, `Arc<[T]>` and
/// `Rc<[T]>` of them. The data enters the renderer
/// only as a `ColumnSource`, borrowed for the frame: nothing is
/// copied or kept. The upload methods forward to the data's
/// `ColumnSource`; a host lends its own source through [`HostColumn`] rather
/// than implementing them.
pub trait PlotData: sealed::Sealed {
    #[doc(hidden)]
    fn column_len(&self) -> usize;

    #[doc(hidden)]
    fn write_column(&self, dst: &mut ColumnPairWriter<'_>);

    #[doc(hidden)]
    fn column_lanes(&self) -> renderer::ColumnLanes {
        renderer::ColumnLanes::Pair
    }

    #[doc(hidden)]
    fn write_column_range(
        &self,
        start: u64,
        dst: &mut ColumnPairWriter<'_>,
    ) -> Result<(), renderer::ColumnRangeWriteError> {
        let _ = (start, dst);
        Err(renderer::ColumnRangeWriteError::Unsupported)
    }

    /// The value at `index` as the host holds it, for the hover tooltip;
    /// `None` past the end or for a null.
    fn value_at(&self, index: usize) -> Option<f64> {
        let _ = index;
        None
    }
}

/// `PlotData` for a slice type: its `ColumnSource`, and `value_at` from
/// the slice.
macro_rules! slice_data {
    ($t:ty, $value:expr) => {
        impl sealed::Sealed for [$t] {}

        impl PlotData for [$t] {
            fn column_len(&self) -> usize {
                ColumnSource::len(self)
            }

            fn write_column(&self, dst: &mut ColumnPairWriter<'_>) {
                ColumnSource::write_pairs(self, dst);
            }

            fn column_lanes(&self) -> renderer::ColumnLanes {
                ColumnSource::lanes(self)
            }

            fn write_column_range(
                &self,
                start: u64,
                dst: &mut ColumnPairWriter<'_>,
            ) -> Result<(), renderer::ColumnRangeWriteError> {
                ColumnSource::write_pair_range(self, start, dst)
            }

            fn value_at(&self, index: usize) -> Option<f64> {
                self.get(index).copied().and_then($value)
            }
        }
    };
}

slice_data!(f64, Some);
slice_data!(f32, |value: f32| Some(f64::from(value)));
slice_data!(u32, |value: u32| Some(f64::from(value)));
slice_data!(Option<f64>, |value: Option<f64>| value);

/// `PlotData` for a container of a slice type: the slice's.
macro_rules! container_data {
    ($($container:ty),*) => {$(
        impl<T> sealed::Sealed for $container where [T]: PlotData {}

        impl<T> PlotData for $container
        where
            [T]: PlotData,
        {
            fn column_len(&self) -> usize {
                AsRef::<[T]>::as_ref(self).column_len()
            }

            fn write_column(&self, dst: &mut ColumnPairWriter<'_>) {
                AsRef::<[T]>::as_ref(self).write_column(dst);
            }

            fn column_lanes(&self) -> renderer::ColumnLanes {
                AsRef::<[T]>::as_ref(self).column_lanes()
            }

            fn write_column_range(
                &self,
                start: u64,
                dst: &mut ColumnPairWriter<'_>,
            ) -> Result<(), renderer::ColumnRangeWriteError> {
                AsRef::<[T]>::as_ref(self).write_column_range(start, dst)
            }

            fn value_at(&self, index: usize) -> Option<f64> {
                AsRef::<[T]>::as_ref(self).value_at(index)
            }
        }
    )*};
}

container_data!(Vec<T>, Box<[T]>, std::sync::Arc<[T]>, std::rc::Rc<[T]>);

impl<T, const N: usize> sealed::Sealed for [T; N] where [T]: PlotData {}

impl<T, const N: usize> PlotData for [T; N]
where
    [T]: PlotData,
{
    fn column_len(&self) -> usize {
        self.as_slice().column_len()
    }

    fn write_column(&self, dst: &mut ColumnPairWriter<'_>) {
        self.as_slice().write_column(dst);
    }

    fn column_lanes(&self) -> renderer::ColumnLanes {
        self.as_slice().column_lanes()
    }

    fn write_column_range(
        &self,
        start: u64,
        dst: &mut ColumnPairWriter<'_>,
    ) -> Result<(), renderer::ColumnRangeWriteError> {
        self.as_slice().write_column_range(start, dst)
    }

    fn value_at(&self, index: usize) -> Option<f64> {
        self.as_slice().value_at(index)
    }
}

/// Lends a host's own [`ColumnSource`] to a plot item:
/// `Line::new("a", HostColumn(&my_x), HostColumn(&my_y))`. The renderer uploads it
/// as it is; the hover tooltip names the datum without its values, as a
/// `ColumnSource` cannot read one value back.
pub struct HostColumn<'a, T: ?Sized>(pub &'a T);

/// A column an item holds for the frame: what the renderer uploads, and
/// the value the tooltip reads.
pub(crate) trait Lent: ColumnSource {
    fn value(&self, index: usize) -> Option<f64>;
}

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

impl Lent for Positions {
    fn value(&self, index: usize) -> Option<f64> {
        (index < self.0).then_some(index as f64)
    }
}

/// The host's data, borrowed for the frame and sized so it can be stored
/// behind `dyn`.
struct Borrowed<'a, S: PlotData + ?Sized>(&'a S);

impl<S: PlotData + ?Sized> ColumnSource for Borrowed<'_, S> {
    fn len(&self) -> usize {
        self.0.column_len()
    }

    fn write_pairs(&self, dst: &mut ColumnPairWriter<'_>) {
        self.0.write_column(dst);
    }

    fn lanes(&self) -> renderer::ColumnLanes {
        self.0.column_lanes()
    }

    fn write_pair_range(
        &self,
        start: u64,
        dst: &mut ColumnPairWriter<'_>,
    ) -> Result<(), renderer::ColumnRangeWriteError> {
        self.0.write_column_range(start, dst)
    }
}

impl<S: PlotData + ?Sized> Lent for Borrowed<'_, S> {
    fn value(&self, index: usize) -> Option<f64> {
        self.0.value_at(index)
    }
}

pub(crate) type Column<'a> = Box<dyn Lent + 'a>;

/// The column an item constructor takes: `&data` of any [`PlotData`]
/// (`&xs`, `xs.as_slice()`, `&[1.0, 2.0]`), or [`HostColumn`] for a host's
/// own [`ColumnSource`]. Borrowed for the frame; nothing is copied.
pub struct PlotColumn<'a>(Column<'a>);

impl<'a, T: PlotData + ?Sized> From<&'a T> for PlotColumn<'a> {
    fn from(data: &'a T) -> Self {
        Self(Box::new(Borrowed(data)))
    }
}

impl<'a, T: ColumnSource + ?Sized> From<HostColumn<'a, T>> for PlotColumn<'a> {
    fn from(source: HostColumn<'a, T>) -> Self {
        Self(Box::new(Hosted(source.0)))
    }
}

/// A host's own source: uploaded as it is, with no value to read back.
struct Hosted<'a, T: ?Sized>(&'a T);

impl<T: ColumnSource + ?Sized> ColumnSource for Hosted<'_, T> {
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

impl<T: ColumnSource + ?Sized> Lent for Hosted<'_, T> {
    fn value(&self, _index: usize) -> Option<f64> {
        None
    }
}

pub(crate) fn lend<'a>(data: impl Into<PlotColumn<'a>>) -> Column<'a> {
    data.into().0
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
    pub(crate) fn shape(self, filled: bool) -> ScatterShape {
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
    /// The host's edit of the item's series (`configure`).
    pub(crate) edit: Option<crate::options::Edit<'a, renderer::SeriesConfig>>,
    pub(crate) name: String,
    pub(crate) id: Option<egui::Id>,
    x: Column<'a>,
    y: Column<'a>,
    color: Option<egui::Color32>,
    width: f32,
    style: LineStyle,
    fill: Option<f32>,
    revision: u64,
}

impl<'a> Line<'a> {
    /// A line named `name` (its legend entry) through the host's `x` and `y`
    /// columns: `&data` of any [`PlotData`] (`&xs`, `xs.as_slice()`,
    /// `&[1.0, 2.0]`), or a host's own [`ColumnSource`] wrapped in
    /// [`HostColumn`] (see [`PlotColumn`]).
    pub fn new<X, Y>(name: impl Into<String>, x: X, y: Y) -> Self
    where
        X: Into<PlotColumn<'a>>,
        Y: Into<PlotColumn<'a>>,
    {
        Self {
            edit: None,
            name: name.into(),
            id: None,
            x: lend(x),
            y: lend(y),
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

    /// The item's identity in the plot, as egui_plot's `Line::id`: its
    /// columns, candle summary and selection follow it wherever the item
    /// is in the list and whatever its name. Without one, an item is told
    /// apart by its kind, its name and its order among same-named items of
    /// its kind, and a renamed item is a new one that uploads its data
    /// again. Set an id for a label carrying a live value (`"signal (60
    /// fps)"`), and when the host reorders same-named items.
    ///
    /// An `egui::Id` is used as given; a string or an integer is hashed
    /// once (`.id("sig1")`), as [`IdSource`] says.
    pub fn id(mut self, id: impl Into<IdSource>) -> Self {
        self.id = Some(id.into().0);
        self
    }
}

/// Markers at `(x[i], y[i])`.
pub struct Points<'a> {
    /// The host's edit of the item's series (`configure`).
    pub(crate) edit: Option<crate::options::Edit<'a, renderer::SeriesConfig>>,
    pub(crate) name: String,
    pub(crate) id: Option<egui::Id>,
    x: Column<'a>,
    y: Column<'a>,
    x_errors: Option<Column<'a>>,
    y_errors: Option<Column<'a>>,
    color: Option<egui::Color32>,
    radius: f32,
    shape: MarkerShape,
    filled: bool,
    revision: u64,
}

impl<'a> Points<'a> {
    /// Markers named `name` at the host's `x` and `y` columns.
    pub fn new<X, Y>(name: impl Into<String>, x: X, y: Y) -> Self
    where
        X: Into<PlotColumn<'a>>,
        Y: Into<PlotColumn<'a>>,
    {
        Self {
            edit: None,
            name: name.into(),
            id: None,
            x: lend(x),
            y: lend(y),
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
    pub fn y_errors<E: Into<PlotColumn<'a>>>(mut self, errors: E) -> Self {
        self.y_errors = Some(lend(errors));
        self
    }

    /// Symmetric error bars along x: `±errors[i]` at each point.
    pub fn x_errors<E: Into<PlotColumn<'a>>>(mut self, errors: E) -> Self {
        self.x_errors = Some(lend(errors));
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

    /// The item's identity in the plot, as egui_plot's `Line::id`: its
    /// columns, candle summary and selection follow it wherever the item
    /// is in the list and whatever its name. Without one, an item is told
    /// apart by its kind, its name and its order among same-named items of
    /// its kind, and a renamed item is a new one that uploads its data
    /// again. Set an id for a label carrying a live value (`"signal (60
    /// fps)"`), and when the host reorders same-named items.
    ///
    /// An `egui::Id` is used as given; a string or an integer is hashed
    /// once (`.id("sig1")`), as [`IdSource`] says.
    pub fn id(mut self, id: impl Into<IdSource>) -> Self {
        self.id = Some(id.into().0);
        self
    }
}

/// One bar per category, `values[i]` high.
pub struct BarChart<'a> {
    /// The host's edit of the item's series (`configure`).
    pub(crate) edit: Option<crate::options::Edit<'a, renderer::SeriesConfig>>,
    pub(crate) name: String,
    pub(crate) id: Option<egui::Id>,
    pub(crate) values: Column<'a>,
    pub(crate) categories: Option<Vec<String>>,
    color: Option<egui::Color32>,
    pub(crate) width: Option<f32>,
    revision: u64,
}

impl<'a> BarChart<'a> {
    /// Bars named `name` of the host's `values` column, one per category.
    pub fn new<V: Into<PlotColumn<'a>>>(name: impl Into<String>, values: V) -> Self {
        Self {
            edit: None,
            name: name.into(),
            id: None,
            values: lend(values),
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

    /// The item's identity in the plot, as egui_plot's `Line::id`: its
    /// columns, candle summary and selection follow it wherever the item
    /// is in the list and whatever its name. Without one, an item is told
    /// apart by its kind, its name and its order among same-named items of
    /// its kind, and a renamed item is a new one that uploads its data
    /// again. Set an id for a label carrying a live value (`"signal (60
    /// fps)"`), and when the host reorders same-named items.
    ///
    /// An `egui::Id` is used as given; a string or an integer is hashed
    /// once (`.id("sig1")`), as [`IdSource`] says.
    pub fn id(mut self, id: impl Into<IdSource>) -> Self {
        self.id = Some(id.into().0);
        self
    }
}

/// A histogram of host-binned data: bin `i` spans `edges[i]..edges[i + 1]`
/// and is `counts[i]` high. The host bins the data; the plot draws
/// the bins.
pub struct Histogram<'a> {
    /// The host's edit of the item's series (`configure`).
    pub(crate) edit: Option<crate::options::Edit<'a, renderer::SeriesConfig>>,
    pub(crate) name: String,
    pub(crate) id: Option<egui::Id>,
    edges: Column<'a>,
    counts: Column<'a>,
    color: Option<egui::Color32>,
    revision: u64,
}

impl<'a> Histogram<'a> {
    /// A histogram named `name` over the host's bin `edges` (one more than
    /// the bins) and `counts`.
    pub fn new<E, C>(name: impl Into<String>, edges: E, counts: C) -> Self
    where
        E: Into<PlotColumn<'a>>,
        C: Into<PlotColumn<'a>>,
    {
        Self {
            edit: None,
            name: name.into(),
            id: None,
            edges: lend(edges),
            counts: lend(counts),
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

    /// The item's identity in the plot, as egui_plot's `Line::id`: its
    /// columns, candle summary and selection follow it wherever the item
    /// is in the list and whatever its name. Without one, an item is told
    /// apart by its kind, its name and its order among same-named items of
    /// its kind, and a renamed item is a new one that uploads its data
    /// again. Set an id for a label carrying a live value (`"signal (60
    /// fps)"`), and when the host reorders same-named items.
    ///
    /// An `egui::Id` is used as given; a string or an integer is hashed
    /// once (`.id("sig1")`), as [`IdSource`] says.
    pub fn id(mut self, id: impl Into<IdSource>) -> Self {
        self.id = Some(id.into().0);
        self
    }
}

/// A heatmap: cell `(i, j)` at `(x[i], y[j])`, coloured by `columns[i][j]`
/// through a colour map.
pub struct Heatmap<'a> {
    /// The host's edit of the item's series (`configure`).
    pub(crate) edit: Option<crate::options::Edit<'a, renderer::SeriesConfig>>,
    pub(crate) name: String,
    pub(crate) id: Option<egui::Id>,
    x: Column<'a>,
    y: Column<'a>,
    columns: Vec<Column<'a>>,
    pub(crate) colormap: Option<ColorMap>,
    revision: u64,
}

impl Heatmap<'_> {
    /// The cells along x and y: a cell selection's bounds.
    pub(crate) fn grid(&self) -> [usize; 2] {
        [self.columns.len(), self.y.len()]
    }
}

impl<'a> Heatmap<'a> {
    /// A heatmap named `name` over the cell centres `x` and `y`, with one
    /// host column per x position holding that column's values along y.
    pub fn new<X, Y, C>(
        name: impl Into<String>,
        x: X,
        y: Y,
        columns: impl IntoIterator<Item = C>,
    ) -> Self
    where
        X: Into<PlotColumn<'a>>,
        Y: Into<PlotColumn<'a>>,
        C: Into<PlotColumn<'a>>,
    {
        Self {
            edit: None,
            name: name.into(),
            id: None,
            x: lend(x),
            y: lend(y),
            columns: columns.into_iter().map(|column| lend(column)).collect(),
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

    /// The item's identity in the plot, as egui_plot's `Line::id`: its
    /// columns, candle summary and selection follow it wherever the item
    /// is in the list and whatever its name. Without one, an item is told
    /// apart by its kind, its name and its order among same-named items of
    /// its kind, and a renamed item is a new one that uploads its data
    /// again. Set an id for a label carrying a live value (`"signal (60
    /// fps)"`), and when the host reorders same-named items.
    ///
    /// An `egui::Id` is used as given; a string or an integer is hashed
    /// once (`.id("sig1")`), as [`IdSource`] says.
    pub fn id(mut self, id: impl Into<IdSource>) -> Self {
        self.id = Some(id.into().0);
        self
    }
}

/// Box plots of the host's five-number summaries, one box per category,
/// in egui_plot's `BoxSpread` order. The host computes the summaries;
/// the plot draws them.
pub struct BoxPlot<'a> {
    /// The host's edit of the item's series (`configure`).
    pub(crate) edit: Option<crate::options::Edit<'a, renderer::SeriesConfig>>,
    pub(crate) name: String,
    pub(crate) id: Option<egui::Id>,
    lower_whisker: Column<'a>,
    q1: Column<'a>,
    median: Column<'a>,
    q3: Column<'a>,
    upper_whisker: Column<'a>,
    mean: Option<Column<'a>>,
    /// The violin drawn behind the boxes.
    violin: Option<Violin<'a>>,
    /// The raw points beside the boxes: positions and values.
    points: Option<(Column<'a>, Column<'a>)>,
    pub(crate) categories: Option<Vec<String>>,
    color: Option<egui::Color32>,
    revision: u64,
}

impl<'a> BoxPlot<'a> {
    /// Boxes named `name`: box `i` spans `q1[i]..q3[i]` with its median at
    /// `median[i]` and whiskers to `lower_whisker[i]` and
    /// `upper_whisker[i]`.
    pub fn new<L, Q1, M, Q3, U>(
        name: impl Into<String>,
        lower_whisker: L,
        q1: Q1,
        median: M,
        q3: Q3,
        upper_whisker: U,
    ) -> Self
    where
        L: Into<PlotColumn<'a>>,
        Q1: Into<PlotColumn<'a>>,
        M: Into<PlotColumn<'a>>,
        Q3: Into<PlotColumn<'a>>,
        U: Into<PlotColumn<'a>>,
    {
        Self {
            edit: None,
            name: name.into(),
            id: None,
            lower_whisker: lend(lower_whisker),
            q1: lend(q1),
            median: lend(median),
            q3: lend(q3),
            upper_whisker: lend(upper_whisker),
            mean: None,
            violin: None,
            points: None,
            categories: None,
            color: None,
            revision: 0,
        }
    }

    /// A violin behind each box, from the host's density curves
    /// ([`Violin`]). The boxes narrow to the violin's box width; its
    /// look (fill, outline, pattern) is the series' `configure`
    /// (`BoxSeries::violin`'s style).
    pub fn violin(mut self, violin: Violin<'a>) -> Self {
        self.violin = Some(violin);
        self
    }

    /// The raw points beside the boxes, jittered across each box's slot
    /// by the renderer (the same on every draw, pick and export): point
    /// `i` belongs to the box at `positions[i]` (`0`, `1`, … as the boxes
    /// are numbered) and has the value `values[i]`. With a one-sided
    /// violin this draws a raincloud. Their look (size, shape, jitter,
    /// offset) is the series' `configure` (`BoxSeries::points`'s
    /// style). A pick of a point reports [`DataIndex::Point`] with its row
    /// in these columns; with raw points a hover or click selects the
    /// nearest point, also over a box (the renderer's rule).
    ///
    /// [`DataIndex::Point`]: crate::DataIndex::Point
    pub fn points<P, V>(mut self, positions: P, values: V) -> Self
    where
        P: Into<PlotColumn<'a>>,
        V: Into<PlotColumn<'a>>,
    {
        self.points = Some((lend(positions), lend(values)));
        self
    }

    /// The host's mean of each box, drawn as a marker.
    pub fn means<V: Into<PlotColumn<'a>>>(mut self, means: V) -> Self {
        self.mean = Some(lend(means));
        self
    }

    /// The category names, one per box (default: `0`, `1`, …).
    pub fn categories<S: AsRef<str>>(mut self, names: impl IntoIterator<Item = S>) -> Self {
        self.categories = Some(
            names
                .into_iter()
                .map(|name| name.as_ref().to_owned())
                .collect(),
        );
        self
    }

    /// The boxes' colour (default: the next palette colour).
    pub fn color(mut self, color: impl Into<egui::Color32>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// The data's revision ([`Line::revision`]).
    pub fn revision(mut self, revision: u64) -> Self {
        self.revision = revision;
        self
    }

    /// The item's identity in the plot, as egui_plot's `Line::id`: its
    /// columns, candle summary and selection follow it wherever the item
    /// is in the list and whatever its name. Without one, an item is told
    /// apart by its kind, its name and its order among same-named items of
    /// its kind, and a renamed item is a new one that uploads its data
    /// again. Set an id for a label carrying a live value (`"signal (60
    /// fps)"`), and when the host reorders same-named items.
    ///
    /// An `egui::Id` is used as given; a string or an integer is hashed
    /// once (`.id("sig1")`), as [`IdSource`] says.
    pub fn id(mut self, id: impl Into<IdSource>) -> Self {
        self.id = Some(id.into().0);
        self
    }

    pub(crate) fn len(&self) -> usize {
        self.median.len()
    }
}

/// The violin of a [`BoxPlot`]: one body per box, drawn from the host's
/// density curves. The host evaluates its density (a KDE on its own grid);
/// the plot draws the curve it is given and estimates nothing.
///
/// ```no_run
/// # fn show<'a>(plot_ui: &mut egui_figure::PlotUi<'a>, lo: &'a [f64], q1: &'a [f64],
/// #     med: &'a [f64], q3: &'a [f64], hi: &'a [f64], grid: &'a [f64], offsets: &'a [f64],
/// #     density: &'a [f64]) {
/// use egui_figure::{BoxPlot, Violin, ViolinCurve};
///
/// // `grid[offsets[i]..offsets[i + 1]]` are box i's positions on the value
/// // axis, ascending; `density` the host's density at each of them.
/// plot_ui.box_plot(
///     BoxPlot::new("dose", lo, q1, med, q3, hi)
///         .violin(Violin::symmetric(ViolinCurve::new(grid, offsets, density))),
/// );
/// # }
/// ```
pub struct Violin<'a> {
    body: ViolinBody<'a>,
    box_width: Option<f32>,
}

enum ViolinBody<'a> {
    Symmetric(ViolinCurve<'a>),
    Split {
        low: Option<ViolinCurve<'a>>,
        high: Option<ViolinCurve<'a>>,
    },
}

impl<'a> Violin<'a> {
    /// One curve per box, mirrored on both sides.
    pub fn symmetric(curve: ViolinCurve<'a>) -> Self {
        Self {
            body: ViolinBody::Symmetric(curve),
            box_width: None,
        }
    }

    /// A curve per side: `low` below (left of) each box's position, `high`
    /// above it, as for comparing two groups. One side may be `None`: a
    /// half violin.
    pub fn split(low: Option<ViolinCurve<'a>>, high: Option<ViolinCurve<'a>>) -> Self {
        Self {
            body: ViolinBody::Split { low, high },
            box_width: None,
        }
    }

    /// The share of the slot the box keeps, `0..=1` (default a quarter);
    /// 0 hides the box.
    pub fn box_width(mut self, share: f32) -> Self {
        self.box_width = Some(share);
        self
    }

    /// The halves present, with the role index each uploads under.
    fn halves(&self) -> impl Iterator<Item = (u8, &ViolinCurve<'a>)> {
        let (first, second) = match &self.body {
            ViolinBody::Symmetric(curve) => (Some(curve), None),
            ViolinBody::Split { low, high } => (low.as_ref(), high.as_ref()),
        };
        first
            .map(|curve| (0, curve))
            .into_iter()
            .chain(second.map(|curve| (1, curve)))
    }
}

/// One density curve of a [`Violin`], as a ragged column: box `i`'s
/// positions along the value axis are `values[offsets[i]..offsets[i + 1]]`,
/// ascending, and `density[j]` is the host's density at `values[j]`,
/// drawn as the half width. `offsets` starts at 0, never decreases and ends
/// at the number of values. The widest point of the curve fills the half
/// slot (the density column's maximum, a statistic the upload keeps).
pub struct ViolinCurve<'a> {
    values: Column<'a>,
    offsets: Column<'a>,
    density: Column<'a>,
}

impl<'a> ViolinCurve<'a> {
    /// The curve of `values` grouped by `offsets`, with `density` at each
    /// value.
    pub fn new<V, O, D>(values: V, offsets: O, density: D) -> Self
    where
        V: Into<PlotColumn<'a>>,
        O: Into<PlotColumn<'a>>,
        D: Into<PlotColumn<'a>>,
    {
        Self {
            values: lend(values),
            offsets: lend(offsets),
            density: lend(density),
        }
    }
}

/// Candlesticks (OHLC): at each `x`, a body from `open` to `close` and a
/// wick from `low` to `high`, coloured by direction. Drawn as figgy's range
/// bars.
///
/// When the candles would draw narrower than about 3 physical pixels, the
/// widget summarises them ([`Self::summarize`], default on): it resamples
/// the host's slices into periods of a power of two of the spacing (first
/// open, highest high, lowest low, last close), aligned to the first
/// candle, and uploads only those. The level follows the zoom; a pan keeps
/// it. A pick of a summary candle reports [`DataIndex::Range`] of the host
/// rows it covers.
///
/// [`DataIndex::Range`]: crate::DataIndex::Range
pub struct Candles<'a> {
    /// The host's edit of the item's series (`configure`).
    pub(crate) edit: Option<crate::options::Edit<'a, renderer::SeriesConfig>>,
    pub(crate) name: String,
    pub(crate) id: Option<egui::Id>,
    pub(crate) x: &'a [f64],
    pub(crate) open: &'a [f64],
    pub(crate) high: &'a [f64],
    pub(crate) low: &'a [f64],
    pub(crate) close: &'a [f64],
    pub(crate) summarize: bool,
    /// The summary the plot drew this frame with, when it summarises.
    pub(crate) summary: Option<std::sync::Arc<crate::summary::Summary>>,
    pub(crate) slot: f64,
    pub(crate) width: f32,
    up: egui::Color32,
    down: egui::Color32,
    pub(crate) revision: u64,
}

impl<'a> Candles<'a> {
    /// Candles named `name` over the host's `x` (ascending), `open`,
    /// `high`, `low` and `close`. The widget reads them to summarise; they
    /// are lent for the frame and never kept.
    pub fn new(
        name: impl Into<String>,
        x: &'a [f64],
        open: &'a [f64],
        high: &'a [f64],
        low: &'a [f64],
        close: &'a [f64],
    ) -> Self {
        Self {
            edit: None,
            name: name.into(),
            id: None,
            x,
            open,
            high,
            low,
            close,
            summarize: true,
            summary: None,
            slot: 1.0,
            width: 0.7,
            up: egui::Color32::from_rgb(38, 166, 91),
            down: egui::Color32::from_rgb(234, 57, 67),
            revision: 0,
        }
    }

    /// The x distance between neighbouring candles, in data units
    /// (default 1): one candle's slot.
    pub fn spacing(mut self, spacing: f64) -> Self {
        self.slot = spacing;
        self
    }

    /// The share of its slot a body fills, `0..=1` (default 0.7).
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Whether candles narrower than about 3 px are summarised into coarser
    /// periods (default on). Off, every host candle is drawn.
    pub fn summarize(mut self, on: bool) -> Self {
        self.summarize = on;
        self
    }

    /// The host's slices as one OHLC view.
    pub(crate) fn ohlc(&self) -> crate::summary::Ohlc<'a> {
        crate::summary::Ohlc {
            x: self.x,
            open: self.open,
            high: self.high,
            low: self.low,
            close: self.close,
        }
    }

    /// The x spacing of a drawn candle: the period while summarised.
    pub(crate) fn drawn_slot(&self) -> f64 {
        self.summary
            .as_ref()
            .map_or(self.slot, |summary| summary.period)
    }

    /// The colour of a candle that closes at or above its open.
    pub fn up_color(mut self, color: impl Into<egui::Color32>) -> Self {
        self.up = color.into();
        self
    }

    /// The colour of a candle that closes below its open.
    pub fn down_color(mut self, color: impl Into<egui::Color32>) -> Self {
        self.down = color.into();
        self
    }

    /// The data's revision ([`Line::revision`]).
    pub fn revision(mut self, revision: u64) -> Self {
        self.revision = revision;
        self
    }

    /// The item's identity in the plot, as egui_plot's `Line::id`: its
    /// columns, candle summary and selection follow it wherever the item
    /// is in the list and whatever its name. Without one, an item is told
    /// apart by its kind, its name and its order among same-named items of
    /// its kind, and a renamed item is a new one that uploads its data
    /// again. Set an id for a label carrying a live value (`"signal (60
    /// fps)"`), and when the host reorders same-named items.
    ///
    /// An `egui::Id` is used as given; a string or an integer is hashed
    /// once (`.id("sig1")`), as [`IdSource`] says.
    pub fn id(mut self, id: impl Into<IdSource>) -> Self {
        self.id = Some(id.into().0);
        self
    }
}

/// The area between two lines over the same `x`: egui_plot's
/// `FilledArea`, as a band.
pub struct Band<'a> {
    /// The host's edit of the item's series (`configure`).
    pub(crate) edit: Option<crate::options::Edit<'a, renderer::SeriesConfig>>,
    pub(crate) name: String,
    pub(crate) id: Option<egui::Id>,
    x: Column<'a>,
    lower: Column<'a>,
    upper: Column<'a>,
    color: Option<egui::Color32>,
    edge: f32,
    revision: u64,
}

impl<'a> Band<'a> {
    /// The band named `name` from `lower` to `upper` at each `x`.
    pub fn new<X, L, U>(name: impl Into<String>, x: X, lower: L, upper: U) -> Self
    where
        X: Into<PlotColumn<'a>>,
        L: Into<PlotColumn<'a>>,
        U: Into<PlotColumn<'a>>,
    {
        Self {
            edit: None,
            name: name.into(),
            id: None,
            x: lend(x),
            lower: lend(lower),
            upper: lend(upper),
            color: None,
            edge: 1.0,
            revision: 0,
        }
    }

    /// The band's colour; the fill is the colour at a quarter of its alpha
    /// (default: the next palette colour).
    pub fn color(mut self, color: impl Into<egui::Color32>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// The width of the band's two edge lines in points (default 1).
    pub fn edge_width(mut self, width: f32) -> Self {
        self.edge = width;
        self
    }

    /// The data's revision ([`Line::revision`]).
    pub fn revision(mut self, revision: u64) -> Self {
        self.revision = revision;
        self
    }

    /// The item's identity in the plot, as egui_plot's `Line::id`: its
    /// columns, candle summary and selection follow it wherever the item
    /// is in the list and whatever its name. Without one, an item is told
    /// apart by its kind, its name and its order among same-named items of
    /// its kind, and a renamed item is a new one that uploads its data
    /// again. Set an id for a label carrying a live value (`"signal (60
    /// fps)"`), and when the host reorders same-named items.
    ///
    /// An `egui::Id` is used as given; a string or an integer is hashed
    /// once (`.id("sig1")`), as [`IdSource`] says.
    pub fn id(mut self, id: impl Into<IdSource>) -> Self {
        self.id = Some(id.into().0);
        self
    }
}

/// A radar polygon: `values[i]` on the radius at category `i` of its
/// [`RadarChart`](crate::RadarChart).
pub struct RadarPolygon<'a> {
    /// The host's edit of the item's series (`configure`).
    pub(crate) edit: Option<crate::options::Edit<'a, renderer::SeriesConfig>>,
    pub(crate) name: String,
    pub(crate) id: Option<egui::Id>,
    pub(crate) values: Column<'a>,
    color: Option<egui::Color32>,
    width: f32,
    fill: bool,
    marker: Option<renderer::RadarMarker>,
    marker_size: f32,
    labels: Option<(Vec<String>, bool)>,
    revision: u64,
}

impl<'a> RadarPolygon<'a> {
    /// A polygon named `name` over the host's `values`, one per category.
    pub fn new<V: Into<PlotColumn<'a>>>(name: impl Into<String>, values: V) -> Self {
        Self {
            edit: None,
            name: name.into(),
            id: None,
            values: lend(values),
            color: None,
            width: 2.0,
            fill: true,
            marker: Some(renderer::RadarMarker::Circle),
            marker_size: 7.0,
            labels: None,
            revision: 0,
        }
    }

    /// The polygon's colour (default: the next palette colour).
    pub fn color(mut self, color: impl Into<egui::Color32>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// The outline width in points (default 2; 0 draws none).
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Fills the polygon with its colour, faint (default on).
    pub fn fill(mut self, fill: bool) -> Self {
        self.fill = fill;
        self
    }

    /// The marker at each vertex (default: circles; `None` draws none).
    pub fn marker(mut self, marker: Option<renderer::RadarMarker>) -> Self {
        self.marker = marker;
        self
    }

    /// The marker size in points (default 7).
    pub fn marker_size(mut self, size: f32) -> Self {
        self.marker_size = size;
        self
    }

    /// A value label at each vertex, reading the host's text (one per
    /// category, drawn as given). With `only_selected`, a polygon shows its
    /// labels only while one of its vertices is selected.
    pub fn value_labels<S: AsRef<str>>(
        mut self,
        text: impl IntoIterator<Item = S>,
        only_selected: bool,
    ) -> Self {
        let text = text.into_iter().map(|t| t.as_ref().to_owned()).collect();
        self.labels = Some((text, only_selected));
        self
    }

    /// The data's revision ([`Line::revision`]).
    pub fn revision(mut self, revision: u64) -> Self {
        self.revision = revision;
        self
    }

    /// The item's identity in the plot, as egui_plot's `Line::id`: its
    /// columns, candle summary and selection follow it wherever the item
    /// is in the list and whatever its name. Without one, an item is told
    /// apart by its kind, its name and its order among same-named items of
    /// its kind, and a renamed item is a new one that uploads its data
    /// again. Set an id for a label carrying a live value (`"signal (60
    /// fps)"`), and when the host reorders same-named items.
    ///
    /// An `egui::Id` is used as given; a string or an integer is hashed
    /// once (`.id("sig1")`), as [`IdSource`] says.
    pub fn id(mut self, id: impl Into<IdSource>) -> Self {
        self.id = Some(id.into().0);
        self
    }
}

/// What an item uploads under one id: a column, or a record of named
/// columns (a box plot's summaries).
pub(crate) enum Upload<'s> {
    Column(&'s dyn ColumnSource),
    Record(&'s renderer::RecordSource<'s>),
    /// A ragged column: a violin's curve, one group per category.
    Ragged(&'s renderer::RaggedSource<'s>),
    /// A tree column: a parent per node (a figure's hierarchy).
    Tree(&'s renderer::TreeSource<'s>),
}

impl Upload<'_> {
    /// The rows the upload holds (a ragged column's values).
    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Column(source) => source.len(),
            Self::Record(record) => record.fields.first().map_or(0, |(_, field)| field.len()),
            Self::Ragged(ragged) => ragged.values.len(),
            Self::Tree(tree) => tree.parent.len(),
        }
    }

    /// What the upload stores in the pool.
    pub(crate) fn stored(&self) -> crate::slot::Stored {
        match self {
            Self::Column(_) => crate::slot::Stored::Column,
            Self::Record(_) => crate::slot::Stored::Record,
            Self::Ragged(_) => crate::slot::Stored::Ragged,
            Self::Tree(_) => crate::slot::Stored::Tree,
        }
    }
}

/// An item as the plot collects it.
pub(crate) enum Item<'a> {
    Line(Line<'a>),
    Points(Points<'a>),
    Bars(BarChart<'a>),
    Histogram(Histogram<'a>),
    Heatmap(Heatmap<'a>),
    BoxPlot(BoxPlot<'a>),
    Candles(Candles<'a>),
    Band(Band<'a>),
    Radar(RadarPolygon<'a>),
    Surface(crate::plot3d::Surface<'a>),
    Line3D(crate::plot3d::Line3D<'a>),
    Points3D(crate::plot3d::Points3D<'a>),
}

/// A value for a readout, to six significant digits: whole numbers below
/// 1e7 as they are, an exponent below 1e-4 or from 1e7, trailing zeros
/// trimmed. `3e-8` reads `3e-8`, not `0`.
pub(crate) fn shown_value(value: f64) -> String {
    if !value.is_finite() {
        return format!("{value}");
    }
    let magnitude = value.abs();
    if value == 0.0 {
        return "0".to_owned();
    }
    if !(1e-4..1e7).contains(&magnitude) {
        let text = format!("{value:.5e}");
        let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
        let mantissa = if mantissa.contains('.') {
            mantissa.trim_end_matches('0').trim_end_matches('.')
        } else {
            mantissa
        };
        return format!("{mantissa}e{exponent}");
    }
    if value.fract() == 0.0 {
        return format!("{value:.0}");
    }
    // Six significant digits: as many decimals as the magnitude leaves.
    let digits = 5 - magnitude.log10().floor() as i32;
    let decimals = digits.clamp(0, 20) as usize;
    let text = format!("{value:.decimals$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

#[cfg(test)]
mod violin_readout_tests {
    use super::{BoxPlot, Item};
    use crate::DataIndex;

    #[test]
    fn a_raw_point_reads_its_box_and_value_and_a_half_its_side() {
        let (lo, q1, med, q3, hi) = ([1.0, 2.0], [2.0, 3.0], [3.0, 4.0], [4.0, 5.0], [5.0, 6.0]);
        let (positions, values) = ([0.0, 1.0, 1.0], [2.5, 3.5, 7.25]);
        let item = Item::BoxPlot(
            BoxPlot::new("b", &lo, &q1, &med, &q3, &hi)
                .categories(["ctrl", "dose"])
                .points(&positions, &values),
        );
        let point = DataIndex::Point {
            series_id: "item0".into(),
            index: 2,
        };
        assert_eq!(
            item.readout(&point, false).as_deref(),
            Some("dose\nvalue = 7.25")
        );
        let half = DataIndex::ViolinHalf {
            series_id: "item0".into(),
            index: 1,
            high: true,
        };
        let text = item.readout(&half, false).expect("readout");
        assert!(text.starts_with("high half\ndose\n"), "{text}");
        assert!(text.contains("median = 4"), "{text}");
    }
}

#[cfg(test)]
mod shown_value_tests {
    use super::shown_value;

    #[test]
    fn a_readout_keeps_six_significant_digits() {
        assert_eq!(shown_value(3e-8), "3e-8");
        assert_eq!(shown_value(-3e-8), "-3e-8");
        assert_eq!(shown_value(0.0), "0");
        assert_eq!(shown_value(20.0), "20");
        assert_eq!(shown_value(7.5), "7.5");
        assert_eq!(shown_value(1.0 / 3.0), "0.333333");
        assert_eq!(shown_value(1234.56789), "1234.57");
        assert_eq!(shown_value(0.000123456), "0.000123456");
        assert_eq!(shown_value(1.5e9), "1.5e9");
        assert_eq!(shown_value(12345678.0), "1.23457e7");
    }
}

impl<'a> Item<'a> {
    /// The values of the datum `index` names, read from the sources the
    /// host lent this frame (`ColumnSource::value_at`, nothing kept): the
    /// hover tooltip's lines. `None` where a source cannot read one value.
    /// On a polar plot (`polar`) a point's coordinates are its angle and
    /// radius.
    pub(crate) fn readout(&self, index: &crate::DataIndex, polar: bool) -> Option<String> {
        use crate::DataIndex;
        let (first, second) = if polar {
            ("angle", "radius")
        } else {
            ("x", "y")
        };
        let at = |source: &Column<'_>, i: usize| source.value(i).map(shown_value);
        match (self, index) {
            (Self::Line(item), DataIndex::Point { index, .. }) => Some(format!(
                "{first} = {}\n{second} = {}",
                at(&item.x, *index)?,
                at(&item.y, *index)?
            )),
            (Self::Points(item), DataIndex::Point { index, .. }) => Some(format!(
                "{first} = {}\n{second} = {}",
                at(&item.x, *index)?,
                at(&item.y, *index)?
            )),
            (Self::Bars(item), DataIndex::Point { index, .. } | DataIndex::Bin { index, .. }) => {
                let value = at(&item.values, *index)?;
                Some(
                    match item.categories.as_ref().and_then(|names| names.get(*index)) {
                        Some(category) => format!("{category}\nvalue = {value}"),
                        None => format!("value = {value}"),
                    },
                )
            }
            (
                Self::Histogram(item),
                DataIndex::Point { index, .. } | DataIndex::Bin { index, .. },
            ) => Some(format!(
                "[{}, {})\ncount = {}",
                at(&item.edges, *index)?,
                at(&item.edges, index + 1)?,
                at(&item.counts, *index)?
            )),
            (Self::Heatmap(item), DataIndex::Cell { x, y, .. }) => {
                let value = item.columns.get(*x)?.value(*y).map(shown_value)?;
                Some(format!(
                    "x = {}\ny = {}\nvalue = {value}",
                    at(&item.x, *x)?,
                    at(&item.y, *y)?
                ))
            }
            // A raw point: its box and its value, from the points' columns.
            (
                Self::BoxPlot(BoxPlot {
                    points: Some((positions, values)),
                    categories,
                    ..
                }),
                DataIndex::Point { index, .. },
            ) => {
                let position = positions.value(*index)?;
                let value = at(values, *index)?;
                let category = (position >= 0.0 && position.fract() == 0.0)
                    .then(|| categories.as_ref()?.get(position as usize))
                    .flatten();
                Some(match category {
                    Some(category) => format!("{category}\nvalue = {value}"),
                    None => format!("box = {}\nvalue = {value}", shown_value(position)),
                })
            }
            (
                Self::BoxPlot(item),
                datum @ (DataIndex::Point { index, .. }
                | DataIndex::Bin { index, .. }
                | DataIndex::ViolinHalf { index, .. }),
            ) => {
                let mut text = String::new();
                if let DataIndex::ViolinHalf { high, .. } = datum {
                    text.push_str(if *high { "high half\n" } else { "low half\n" });
                }
                if let Some(category) = item.categories.as_ref().and_then(|names| names.get(*index))
                {
                    text.push_str(category);
                    text.push('\n');
                }
                text.push_str(&format!(
                    "upper whisker = {}\nq3 = {}\nmedian = {}\nq1 = {}\nlower whisker = {}",
                    at(&item.upper_whisker, *index)?,
                    at(&item.q3, *index)?,
                    at(&item.median, *index)?,
                    at(&item.q1, *index)?,
                    at(&item.lower_whisker, *index)?
                ));
                Some(text)
            }
            (
                Self::Candles(item),
                DataIndex::Point { index, .. } | DataIndex::Bin { index, .. },
            ) if item.summary.is_none() => Some(format!(
                "x = {}\nopen = {}\nhigh = {}\nlow = {}\nclose = {}",
                shown_value(*item.x.get(*index)?),
                shown_value(*item.open.get(*index)?),
                shown_value(*item.high.get(*index)?),
                shown_value(*item.low.get(*index)?),
                shown_value(*item.close.get(*index)?)
            )),
            (Self::Band(item), DataIndex::Point { index, .. }) => Some(format!(
                "x = {}\nlower = {}\nupper = {}",
                at(&item.x, *index)?,
                at(&item.lower, *index)?,
                at(&item.upper, *index)?
            )),
            _ => None,
        }
    }

    pub(crate) fn name(&self) -> &str {
        match self {
            Self::Line(item) => &item.name,
            Self::Points(item) => &item.name,
            Self::Bars(item) => &item.name,
            Self::Histogram(item) => &item.name,
            Self::Heatmap(item) => &item.name,
            Self::BoxPlot(item) => &item.name,
            Self::Candles(item) => &item.name,
            Self::Band(item) => &item.name,
            Self::Radar(item) => &item.name,
            Self::Surface(item) => &item.name,
            Self::Line3D(item) => &item.name,
            Self::Points3D(item) => &item.name,
        }
    }

    /// The colour the host gave the item with `.color`, if any: a named
    /// theme keeps it.
    pub(crate) fn explicit_color(&self) -> Option<egui::Color32> {
        match self {
            Self::Line(item) => item.color,
            Self::Points(item) => item.color,
            Self::Bars(item) => item.color,
            Self::Histogram(item) => item.color,
            Self::BoxPlot(item) => item.color,
            Self::Band(item) => item.color,
            Self::Radar(item) => item.color,
            Self::Line3D(item) => item.explicit_color(),
            Self::Points3D(item) => item.explicit_color(),
            // Coloured by their colour map, or by up and down colours.
            Self::Heatmap(_) | Self::Candles(_) | Self::Surface(_) => None,
        }
    }

    /// The id the host gave the item with `.id`, if any.
    pub(crate) fn explicit_id(&self) -> Option<egui::Id> {
        match self {
            Self::Line(item) => item.id,
            Self::Points(item) => item.id,
            Self::Bars(item) => item.id,
            Self::Histogram(item) => item.id,
            Self::Heatmap(item) => item.id,
            Self::BoxPlot(item) => item.id,
            Self::Candles(item) => item.id,
            Self::Band(item) => item.id,
            Self::Radar(item) => item.id,
            Self::Surface(item) => item.id,
            Self::Line3D(item) => item.id,
            Self::Points3D(item) => item.id,
        }
    }

    pub(crate) fn revision(&self) -> u64 {
        match self {
            Self::Line(item) => item.revision,
            Self::Points(item) => item.revision,
            Self::Bars(item) => item.revision,
            Self::Histogram(item) => item.revision,
            Self::Heatmap(item) => item.revision,
            Self::BoxPlot(item) => item.revision,
            // A summary at another level is other data.
            Self::Candles(item) => match &item.summary {
                None => item.revision,
                // Hashed with the level, not packed into its top bits: a
                // large host revision cannot meet another level's.
                Some(summary) => crate::shell::fingerprint(|hasher| {
                    item.revision.hash(hasher);
                    summary.level.hash(hasher);
                }),
            },
            Self::Band(item) => item.revision,
            Self::Radar(item) => item.revision,
            Self::Surface(item) => item.revision,
            Self::Line3D(item) => item.revision,
            Self::Points3D(item) => item.revision,
        }
    }

    /// The data revision the item's series reads a scale from (a violin's
    /// density maximum), so a new revision writes the series again; `None`
    /// for an item whose series reads none.
    pub(crate) fn scale_revision(&self) -> Option<u64> {
        match self {
            Self::BoxPlot(boxes) if boxes.violin.is_some() => Some(boxes.revision),
            _ => None,
        }
    }

    /// Visits each upload of the item with its role.
    pub(crate) fn for_each_upload(&self, mut visit: impl FnMut(Role, Upload<'_>)) {
        let mut column = |role, source: &dyn ColumnSource| visit(role, Upload::Column(source));
        match self {
            Self::Line(Line { x, y, .. }) => {
                column(Role::X, x.as_ref());
                column(Role::Y, y.as_ref());
            }
            Self::Points(points) => {
                column(Role::X, points.x.as_ref());
                column(Role::Y, points.y.as_ref());
                if let Some(errors) = &points.x_errors {
                    column(Role::XErrors, errors.as_ref());
                }
                if let Some(errors) = &points.y_errors {
                    column(Role::YErrors, errors.as_ref());
                }
            }
            Self::Histogram(histogram) => {
                column(Role::X, histogram.edges.as_ref());
                column(Role::Y, histogram.counts.as_ref());
            }
            Self::Bars(bars) => {
                column(Role::X, &Positions(bars.values.len()));
                column(Role::Y, bars.values.as_ref());
            }
            Self::Heatmap(heatmap) => {
                column(Role::X, heatmap.x.as_ref());
                column(Role::Y, heatmap.y.as_ref());
                for (index, matrix) in heatmap.columns.iter().enumerate() {
                    column(Role::Matrix(index), matrix.as_ref());
                }
            }
            Self::Candles(candles) => match &candles.summary {
                Some(summary) => {
                    column(Role::X, &Borrowed(summary.x.as_slice()));
                    column(Role::Y, &Borrowed(summary.close.as_slice()));
                    column(Role::Open, &Borrowed(summary.open.as_slice()));
                    column(Role::Low, &Borrowed(summary.low.as_slice()));
                    column(Role::High, &Borrowed(summary.high.as_slice()));
                }
                None => {
                    let ohlc = candles.ohlc();
                    let n = ohlc.len();
                    column(Role::X, &Borrowed(&ohlc.x[..n]));
                    column(Role::Y, &Borrowed(&ohlc.close[..n]));
                    column(Role::Open, &Borrowed(&ohlc.open[..n]));
                    column(Role::Low, &Borrowed(&ohlc.low[..n]));
                    column(Role::High, &Borrowed(&ohlc.high[..n]));
                }
            },
            Self::Radar(polygon) => {
                column(Role::X, &Positions(polygon.values.len()));
                column(Role::Y, polygon.values.as_ref());
            }
            Self::Surface(surface) => surface.visit(&mut column),
            Self::Line3D(line) => line.visit(&mut column),
            Self::Points3D(points) => points.visit(&mut column),
            Self::Band(band) => {
                column(Role::X, band.x.as_ref());
                column(Role::Y, band.upper.as_ref());
                column(Role::Lower, band.lower.as_ref());
            }
            Self::BoxPlot(boxes) => {
                column(Role::X, &Positions(boxes.len()));
                let summary: [(&str, &dyn ColumnSource); 5] = [
                    ("median", boxes.median.as_ref()),
                    ("q1", boxes.q1.as_ref()),
                    ("q3", boxes.q3.as_ref()),
                    ("whisker_low", boxes.lower_whisker.as_ref()),
                    ("whisker_high", boxes.upper_whisker.as_ref()),
                ];
                let with_mean: [(&str, &dyn ColumnSource); 6];
                let fields: &[(&str, &dyn ColumnSource)] = match &boxes.mean {
                    Some(mean) => {
                        with_mean = [
                            summary[0],
                            summary[1],
                            summary[2],
                            summary[3],
                            summary[4],
                            ("mean", mean.as_ref()),
                        ];
                        &with_mean
                    }
                    None => &summary,
                };
                let record = renderer::RecordSource {
                    schema: renderer::BOX_PLOT_RECORD,
                    fields,
                };
                visit(Role::Record, Upload::Record(&record));
                if let Some(violin) = &boxes.violin {
                    for (half, curve) in violin.halves() {
                        let ragged = renderer::RaggedSource {
                            values: curve.values.as_ref(),
                            offsets: curve.offsets.as_ref(),
                        };
                        visit(Role::Curve(half), Upload::Ragged(&ragged));
                        visit(Role::Density(half), Upload::Column(curve.density.as_ref()));
                    }
                }
                if let Some((positions, values)) = &boxes.points {
                    visit(Role::PointPositions, Upload::Column(positions.as_ref()));
                    visit(Role::PointValues, Upload::Column(values.as_ref()));
                }
            }
        }
    }

    /// The fingerprint of the item's appearance (not its data).
    /// A cell item's columns and rows; `None` for an item without cells.
    pub(crate) fn grid(&self) -> Option<[usize; 2]> {
        match self {
            Self::Heatmap(heatmap) => Some(heatmap.grid()),
            Self::Surface(surface) => Some(surface.grid()),
            _ => None,
        }
    }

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
            Self::BoxPlot(boxes) => {
                5_u8.hash(hasher);
                boxes.color.hash(hasher);
                boxes.categories.hash(hasher);
                boxes.mean.is_some().hash(hasher);
                boxes
                    .violin
                    .as_ref()
                    .map(|violin| {
                        let halves: [bool; 2] = match &violin.body {
                            ViolinBody::Symmetric(_) => [true, false],
                            ViolinBody::Split { low, high } => [low.is_some(), high.is_some()],
                        };
                        (
                            matches!(violin.body, ViolinBody::Symmetric(_)),
                            halves,
                            violin.box_width.map(f32::to_bits),
                        )
                    })
                    .hash(hasher);
                boxes.points.is_some().hash(hasher);
            }
            Self::Candles(candles) => {
                6_u8.hash(hasher);
                candles.drawn_slot().to_bits().hash(hasher);
                candles.width.to_bits().hash(hasher);
                candles.up.hash(hasher);
                candles.down.hash(hasher);
            }
            Self::Surface(surface) => {
                9_u8.hash(hasher);
                surface.hash_style(hasher);
            }
            Self::Line3D(line) => {
                10_u8.hash(hasher);
                line.hash_style(hasher);
            }
            Self::Points3D(points) => {
                11_u8.hash(hasher);
                points.hash_style(hasher);
            }
            Self::Radar(polygon) => {
                8_u8.hash(hasher);
                polygon.color.hash(hasher);
                polygon.width.to_bits().hash(hasher);
                polygon.fill.hash(hasher);
                polygon.marker.map(|m| format!("{m:?}")).hash(hasher);
                polygon.marker_size.to_bits().hash(hasher);
                polygon.labels.hash(hasher);
            }
            Self::Band(band) => {
                7_u8.hash(hasher);
                band.color.hash(hasher);
                band.edge.to_bits().hash(hasher);
            }
            Self::Heatmap(heatmap) => {
                3_u8.hash(hasher);
                heatmap.columns.len().hash(hasher);
                hash_colormap(heatmap.colormap.as_ref(), hasher);
            }
        }
    }

    /// The item's series over the columns `id` names, styled for a
    /// document drawn at `pixels_per_point`, appended to `out`: the item's
    /// own series first (its legend entry), then any it draws with (a
    /// band's lower edge). `index` picks the default palette colour.
    pub(crate) fn write_series(
        &self,
        index: usize,
        pixels_per_point: f32,
        id: impl Fn(Role) -> String,
        max: impl Fn(Role) -> Option<f64>,
        out: &mut Vec<SeriesConfig>,
    ) {
        let series_id = format!("item{index}");
        let paint =
            |explicit: Option<egui::Color32>| explicit.map_or_else(|| palette(index), color);
        let series = match self {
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
            Self::BoxPlot(boxes) => {
                let mut series = SeriesConfig::box_plot(series_id, id(Role::X), id(Role::Record))
                    .label(&boxes.name)
                    .color(paint(boxes.color));
                if let renderer::data_config::DataRenderType::BoxPlot(written) =
                    &mut series.render_type
                {
                    written.violin = boxes.violin.as_ref().map(|violin| {
                        // Each half at its density's maximum, so its widest
                        // point fills the half slot: a display scale from
                        // the column's statistics (1 until it has one).
                        let half = |role: u8| {
                            let mut half = renderer::data_config::ViolinHalf::new(
                                id(Role::Curve(role)),
                                id(Role::Density(role)),
                                1.0,
                            );
                            if let Some(max) = max(Role::Density(role)) {
                                half.fit_density_scale(max);
                            }
                            half
                        };
                        let body = match &violin.body {
                            ViolinBody::Symmetric(_) => {
                                renderer::data_config::ViolinBody::Symmetric(half(0))
                            }
                            ViolinBody::Split { low, high } => {
                                renderer::data_config::ViolinBody::Split {
                                    low: low.as_ref().map(|_| half(0)),
                                    high: high.as_ref().map(|_| half(1)),
                                }
                            }
                        };
                        let written = renderer::data_config::Violin::new(body);
                        match violin.box_width {
                            Some(share) => written.with_box_width(share),
                            None => written,
                        }
                    });
                    written.points = boxes.points.as_ref().map(|_| {
                        renderer::data_config::BoxPoints::new(
                            id(Role::PointPositions),
                            id(Role::PointValues),
                        )
                    });
                }
                series
            }
            Self::Candles(candles) => {
                // A summary names its period: host candles per drawn one.
                let label = match &candles.summary {
                    Some(summary) => format!("{} ({}:1)", candles.name, 1_u64 << summary.level),
                    None => candles.name.clone(),
                };
                let mut series =
                    SeriesConfig::range_bars(series_id, id(Role::X), id(Role::Open), id(Role::Y))
                        .label(&label)
                        .color(color(candles.up));
                if let renderer::data_config::DataRenderType::RangeBars(bars) =
                    &mut series.render_type
                {
                    bars.whiskers = Some(renderer::data_config::RangeWhiskers::new(
                        id(Role::Low),
                        id(Role::High),
                        pixels_per_point,
                    ));
                    bars.color_by = renderer::data_config::RangeColor::Direction {
                        up: color(candles.up),
                        down: color(candles.down),
                        total: None,
                    };
                    bars.slot_width = Some(candles.drawn_slot());
                }
                series
            }
            Self::Surface(surface) => surface.series(series_id, &id),
            Self::Line3D(line) => line.series(series_id, &id, paint(None), pixels_per_point),
            Self::Points3D(points) => points.series(series_id, &id, paint(None), pixels_per_point),
            Self::Radar(polygon) => {
                let ink = paint(polygon.color);
                let mut series = SeriesConfig::radar(series_id, id(Role::X), id(Role::Y))
                    .label(&polygon.name)
                    .color(ink);
                if let renderer::data_config::DataRenderType::Radar(radar) = &mut series.render_type
                {
                    radar.style = renderer::RadarSeriesStyle::new()
                        .with_line_width_px(Some(
                            (polygon.width * pixels_per_point).clamp(0.0, 12.0),
                        ))
                        .with_fill(if polygon.fill {
                            None
                        } else {
                            Some(Color::from_rgba8(0, 0, 0, 0))
                        })
                        .with_marker(Some(polygon.marker.unwrap_or(renderer::RadarMarker::None)))
                        .with_marker_size_px(Some(
                            (polygon.marker_size * pixels_per_point).clamp(1.0, 24.0),
                        ));
                    if let Some((text, only_selected)) = &polygon.labels {
                        radar.labels.placement = if *only_selected {
                            renderer::RadarLabels::Emphasized
                        } else {
                            renderer::RadarLabels::Values
                        };
                        radar.labels.text = text.clone();
                    }
                }
                series
            }
            Self::Band(band) => {
                let ink = paint(band.color);
                let lower_id = format!("item{index}.lower");
                let upper = SeriesConfig::line(series_id, id(Role::X), id(Role::Y))
                    .label(&band.name)
                    .color(ink)
                    .width(band.edge * pixels_per_point);
                let mut upper = upper;
                if let renderer::data_config::DataRenderType::Xy(xy) = &mut upper.render_type
                    && let Some(line) = xy.line.as_mut()
                {
                    line.fill = Some(renderer::data_config::LineFill::ToSeries(lower_id.clone()));
                }
                out.push(upper);
                out.push(
                    SeriesConfig::line(lower_id, id(Role::X), id(Role::Lower))
                        .label(&band.name)
                        .color(ink)
                        .width(band.edge * pixels_per_point),
                );
                return;
            }
        };
        out.push(series);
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
    Open,
    Low,
    High,
    Lower,
    Record,
    Z,
    /// A violin half's curve (ragged): `0` the symmetric or low half, `1`
    /// the high half.
    Curve(u8),
    /// A violin half's density, as [`Self::Curve`].
    Density(u8),
    /// A box plot's raw points: each point's category position.
    PointPositions,
    /// A box plot's raw points: each point's value.
    PointValues,
}

impl std::fmt::Display for Role {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::X => f.write_str("x"),
            Self::Y => f.write_str("y"),
            Self::XErrors => f.write_str("xe"),
            Self::YErrors => f.write_str("ye"),
            Self::Matrix(index) => write!(f, "m{index}"),
            Self::Open => f.write_str("open"),
            Self::Low => f.write_str("low"),
            Self::High => f.write_str("high"),
            Self::Lower => f.write_str("lower"),
            Self::Record => f.write_str("record"),
            Self::Z => f.write_str("z"),
            Self::Curve(half) => write!(f, "curve{half}"),
            Self::Density(half) => write!(f, "density{half}"),
            Self::PointPositions => f.write_str("points_x"),
            Self::PointValues => f.write_str("points_y"),
        }
    }
}

/// Hashes a colour map by its debug form, written straight into `hasher`
/// without building a string.
pub(crate) fn hash_colormap(map: Option<&ColorMap>, hasher: &mut impl Hasher) {
    struct Feed<'h, H: Hasher>(&'h mut H);
    impl<H: Hasher> std::fmt::Write for Feed<'_, H> {
        fn write_str(&mut self, text: &str) -> std::fmt::Result {
            self.0.write(text.as_bytes());
            Ok(())
        }
    }
    map.is_some().hash(hasher);
    if let Some(map) = map {
        // Writing into a hasher cannot fail; the result is hashed too.
        let written = std::fmt::Write::write_fmt(&mut Feed(hasher), format_args!("{map:?}"));
        written.is_ok().hash(hasher);
    }
}

/// Each item's `configure`: the door to its series in the renderer's
/// document (`SeriesConfig`), for what the item's builders do not set.
macro_rules! item_configure {
    ($($item:ty),* $(,)?) => {$(
        impl<'a> $item {
            /// Edits the item's series in the document the plot builds, after
            /// the plot has written it: a setting of the renderer's
            /// [`SeriesConfig`](renderer::SeriesConfig) the item's builders do
            /// not offer (a fill pattern, a heat map's cell borders and gaps,
            /// a marker outline, a pixel offset). `edit` runs on the frame the
            /// plot writes its document (the first show, a change of the
            /// plot's builders or items, or of `revision`) and not otherwise:
            /// change `revision` when what it writes changes. Nothing of it is
            /// kept: it writes into the one document the renderer holds.
            ///
            /// The plot owns the series' id (an edit of it is undone), and the
            /// readout and the fit read the item's own columns: keep the
            /// series' kind and columns. An edit the renderer refuses is
            /// the plot's error ([`Error::Renderer`](crate::Error::Renderer)),
            /// and the plot draws without it.
            pub fn configure(
                mut self,
                revision: u64,
                edit: impl FnOnce(&mut renderer::SeriesConfig) + 'a,
            ) -> Self {
                self.edit = Some(crate::options::Edit::new(revision, edit));
                self
            }
        }
    )*};
}

item_configure!(
    Line<'a>,
    Points<'a>,
    BarChart<'a>,
    Histogram<'a>,
    Heatmap<'a>,
    BoxPlot<'a>,
    Candles<'a>,
    Band<'a>,
    RadarPolygon<'a>,
    crate::plot3d::Surface<'a>,
    crate::plot3d::Line3D<'a>,
    crate::plot3d::Points3D<'a>,
);

impl<'a> Item<'a> {
    /// The host's edit of the item's series.
    pub(crate) fn edit(&self) -> Option<&crate::options::Edit<'a, renderer::SeriesConfig>> {
        match self {
            Self::Line(item) => item.edit.as_ref(),
            Self::Points(item) => item.edit.as_ref(),
            Self::Bars(item) => item.edit.as_ref(),
            Self::Histogram(item) => item.edit.as_ref(),
            Self::Heatmap(item) => item.edit.as_ref(),
            Self::BoxPlot(item) => item.edit.as_ref(),
            Self::Candles(item) => item.edit.as_ref(),
            Self::Band(item) => item.edit.as_ref(),
            Self::Radar(item) => item.edit.as_ref(),
            Self::Surface(item) => item.edit.as_ref(),
            Self::Line3D(item) => item.edit.as_ref(),
            Self::Points3D(item) => item.edit.as_ref(),
        }
    }

    /// Takes the host's edit of the item's series, to run it.
    pub(crate) fn take_edit(&mut self) -> Option<crate::options::Edit<'a, renderer::SeriesConfig>> {
        match self {
            Self::Line(item) => item.edit.take(),
            Self::Points(item) => item.edit.take(),
            Self::Bars(item) => item.edit.take(),
            Self::Histogram(item) => item.edit.take(),
            Self::Heatmap(item) => item.edit.take(),
            Self::BoxPlot(item) => item.edit.take(),
            Self::Candles(item) => item.edit.take(),
            Self::Band(item) => item.edit.take(),
            Self::Radar(item) => item.edit.take(),
            Self::Surface(item) => item.edit.take(),
            Self::Line3D(item) => item.edit.take(),
            Self::Points3D(item) => item.edit.take(),
        }
    }
}

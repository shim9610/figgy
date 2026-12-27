//! Range bars: waterfalls, candlesticks, intervals and Gantt charts.

use super::*;

/// The whiskers of a [`DataRenderType::RangeBars`] series: a stroke from
/// the low to the high value at the middle of each bar, under the bar (a
/// candle's wick).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct RangeWhiskers {
    /// The column of the low values.
    pub low: ColumnId,
    /// The column of the high values.
    pub high: ColumnId,
    /// The stroke width in logical pixels, `0..=24`.
    pub width: f32,
    /// The stroke colour, opaque; when `None`, each whisker takes its own
    /// bar's fill (under [`RangeColor::Direction`], a candle's wick takes
    /// its direction's colour).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub color: Option<Color>,
}

impl RangeWhiskers {
    /// Whiskers from the `low` to the `high` column, `width` wide, in the
    /// bar's colour.
    pub fn new(low: impl Into<ColumnId>, high: impl Into<ColumnId>, width: f32) -> Self {
        Self {
            low: low.into(),
            high: high.into(),
            width,
            color: None,
        }
    }

    /// Sets [`Self::low`], for chained construction.
    pub fn with_low(mut self, low: ColumnId) -> Self {
        self.low = low;
        self
    }

    /// Sets [`Self::high`], for chained construction.
    pub fn with_high(mut self, high: ColumnId) -> Self {
        self.high = high;
        self
    }

    /// Sets [`Self::width`], for chained construction.
    pub fn with_width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Option<Color>) -> Self {
        self.color = color;
        self
    }
}

/// How the bars of a [`DataRenderType::RangeBars`] series are filled.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum RangeColor {
    /// Every bar in the series colour.
    Single,
    /// By the direction of the bar's given ends: `up` when end ≥ start,
    /// else `down`; a bar whose `total` flag column reads 1 takes the total
    /// colour (a waterfall's subtotals). The renderer compares the two
    /// values it was given; it computes no change.
    Direction {
        up: Color,
        down: Color,
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        total: Option<RangeTotal>,
    },
    /// By a host state index per bar: the bar of state `k` (the column's
    /// value rounded) takes `styles[k]`; a state with no style takes the
    /// series colour.
    State {
        /// The column of the state indices.
        column: ColumnId,
        styles: Vec<RangeStateStyle>,
    },
    /// By the bar's row: the bar of row `i` (its row in the series'
    /// columns, as a pick reports it) takes `colors[i % colors.len()]`, a
    /// timeline's one colour per task. Empty draws every bar in the series
    /// colour. A colour mapping by row index: it reads no column and
    /// computes no value, and the list cycles, so every row draws.
    ByRow {
        /// The fill colours, alpha allowed (#823).
        colors: Vec<Color>,
    },
}

impl RangeColor {
    /// One value of every variant, in declaration order, with placeholder
    /// payloads: the list the renderer's tests drive through each `match`
    /// that takes a wildcard arm outside this crate. Not a host API (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[
        Self::Single,
        Self::Direction {
            up: crate::color::Color::BLACK,
            down: crate::color::Color::BLACK,
            total: None,
        },
        Self::State {
            column: String::new(),
            styles: Vec::new(),
        },
        Self::ByRow { colors: Vec::new() },
    ];
}

/// [`RangeColor::ALL`] lists every variant once, in declaration order. A new
/// variant fails to compile here until it is added to `ALL` and given the
/// next position, and `ARMS` counts the arms (#551).
#[cfg(test)]
#[test]
fn range_color_all_lists_every_variant() {
    const ARMS: usize = 4;
    let position = |value: &RangeColor| match value {
        RangeColor::Single => 0,
        RangeColor::Direction { .. } => 1,
        RangeColor::State { .. } => 2,
        RangeColor::ByRow { .. } => 3,
    };
    let positions: Vec<usize> = RangeColor::ALL.iter().map(position).collect();
    assert_eq!(positions, (0..ARMS).collect::<Vec<_>>());
}

impl RangeColor {
    /// Whether this is [`RangeColor::Single`], which a document omits.
    pub fn is_single(&self) -> bool {
        matches!(self, RangeColor::Single)
    }
}

/// The total flag of [`RangeColor::Direction`]: a column that reads 1 for a
/// total or subtotal bar (any other value is a step), and its colour.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct RangeTotal {
    pub column: ColumnId,
    pub color: Color,
}

impl RangeTotal {
    /// A total from `column`, drawn in `color`.
    pub fn new(column: impl Into<ColumnId>, color: Color) -> Self {
        Self {
            column: column.into(),
            color,
        }
    }

    /// Sets [`Self::column`], for chained construction.
    pub fn with_column(mut self, column: ColumnId) -> Self {
        self.column = column;
        self
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }
}

/// The look of one state of [`RangeColor::State`].
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct RangeStateStyle {
    /// The fill colour, alpha allowed (#823).
    pub color: Color,
}

impl RangeStateStyle {
    /// A state drawn in `color`.
    pub fn new(color: Color) -> Self {
        Self { color }
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }
}

/// The progress of a [`DataRenderType::RangeBars`] series: each bar is drawn
/// whole from its start to `start + p · (end − start)`, `p` the bar's value
/// in `column` clamped to `0..=1`, and past that at `remaining_opacity`. A
/// NaN progress draws the bar whole.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct RangeProgress {
    pub column: ColumnId,
    /// The opacity of the unfinished part, `0..=1`.
    pub remaining_opacity: f32,
}

impl RangeProgress {
    /// Progress from `column`, the remaining part at `remaining_opacity`.
    pub fn new(column: impl Into<ColumnId>, remaining_opacity: f32) -> Self {
        Self {
            column: column.into(),
            remaining_opacity,
        }
    }

    /// Sets [`Self::column`], for chained construction.
    pub fn with_column(mut self, column: ColumnId) -> Self {
        self.column = column;
        self
    }

    /// Sets [`Self::remaining_opacity`], for chained construction.
    pub fn with_remaining_opacity(mut self, remaining_opacity: f32) -> Self {
        self.remaining_opacity = remaining_opacity;
        self
    }
}

/// The connector of a [`DataRenderType::RangeBars`] series: a line at each
/// bar's end value, from the bar's edge to the next bar's (by row), as a
/// waterfall joins its steps. The last bar and a bar next to a missing one
/// have none.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct RangeConnector {
    /// The line colour; channels in `0..=1`.
    pub color: Color,
    /// The line width in logical pixels, `0..=24`.
    pub width: f32,
}

impl RangeConnector {
    /// The documented default, built without the `helpers` feature: the
    /// value `RangeConnector::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::range_connector()
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::width`], for chained construction.
    pub fn with_width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }
}

/// One dependency link of a [`RangeLinkSeries`] (#357): from the bar of
/// row `from` to the bar of row `to` of the series' bars, finish to start.
/// A row at or past the bars' row count draws and picks nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct RangeLink {
    /// The predecessor's row.
    pub from: u32,
    /// The successor's row.
    pub to: u32,
    /// Where the link leaves the predecessor's edge, as a fraction `0..=1`
    /// of the predecessor's drawn length from its start (0) to its end (1),
    /// so the exit keeps its place on the bar through a zoom, a resize or
    /// an export at another scale. The layout writes it into a link that
    /// has none ([`RangeLinkSeries::chosen_exit_offset`], #357) and a
    /// user's drag moves it; a layout never rewrites a `Some` value. `None`
    /// until a layout runs, drawn `inset` logical pixels from the
    /// predecessor's start.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub exit_fraction: Option<f32>,
}

impl RangeLink {
    /// Sets [`Self::from`], for chained construction.
    pub fn with_from(mut self, from: u32) -> Self {
        self.from = from;
        self
    }

    /// Sets [`Self::to`], for chained construction.
    pub fn with_to(mut self, to: u32) -> Self {
        self.to = to;
        self
    }

    /// Sets [`Self::exit_fraction`], for chained construction.
    pub fn with_exit_fraction(mut self, exit_fraction: Option<f32>) -> Self {
        self.exit_fraction = exit_fraction;
        self
    }
}

impl RangeLink {
    /// A link from row `from` to row `to` at the default exit.
    pub fn new(from: u32, to: u32) -> Self {
        Self {
            from,
            to,
            exit_fraction: None,
        }
    }
}

/// How close to the default exit, in logical pixels, a dragged exit snaps
/// back to it ([`RangeLinkSeries::drag_link_exit`]).
pub(crate) const RANGE_LINK_EXIT_SNAP: f32 = 3.0;

/// The fields of a [`DataRenderType::RangeLinks`] series (#357): the
/// dependency links between the bars of the range bar series `bars`, drawn
/// in `color`, `width` logical pixels wide, under the bars: out of the
/// predecessor's edge facing the successor at each link's exit, down to the
/// successor's centre line and into its start, ending in an open chevron
/// `head` pixels long. The series is DataLess: its links are SSOT
/// (`links`), and it reads no column (`x_column` and `y_column` empty).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct RangeLinkSeries {
    /// The `series_id` of the range bar series whose rows the links join,
    /// in the same layer.
    pub bars: String,
    /// The stroke and head colour; channels in `0..=1`.
    pub color: Color,
    /// The stroke width in logical pixels, `0..=``MAX_RANGE_STROKE_WIDTH`.
    pub width: f32,
    /// The open chevron's length in logical pixels, `0..=32`.
    pub head: f32,
    /// How far short of the predecessor's end the layout puts a link's
    /// exit, and how far from its start a link without an exit leaves its
    /// edge, in logical pixels, `0..=64`.
    pub inset: f32,
    /// The links, any number of them.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub links: Vec<RangeLink>,
}

impl RangeLinkSeries {
    /// Links between the bars of the series `bars`, drawn in `color`, `width`
    /// wide with heads of `head` and an `inset`, holding no link yet.
    pub fn new(bars: impl Into<String>, color: Color, width: f32, head: f32, inset: f32) -> Self {
        Self {
            bars: bars.into(),
            color,
            width,
            head,
            inset,
            links: Vec::new(),
        }
    }

    /// Sets [`Self::bars`], for chained construction.
    pub fn with_bars(mut self, bars: String) -> Self {
        self.bars = bars;
        self
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::width`], for chained construction.
    pub fn with_width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Sets [`Self::head`], for chained construction.
    pub fn with_head(mut self, head: f32) -> Self {
        self.head = head;
        self
    }

    /// Sets [`Self::inset`], for chained construction.
    pub fn with_inset(mut self, inset: f32) -> Self {
        self.inset = inset;
        self
    }

    /// Sets [`Self::links`], for chained construction.
    pub fn with_links(mut self, links: Vec<RangeLink>) -> Self {
        self.links = links;
        self
    }
}

impl RangeLinkSeries {
    /// Set link `index`'s exit, a fraction `0..=1` of the predecessor's
    /// drawn length from its start: `None` and a non-finite value clear it,
    /// so the next layout chooses. Returns `false`, changing nothing, for
    /// an index past the links or a fraction outside `0..=1`.
    pub fn set_link_exit_offset(&mut self, index: usize, offset: Option<f32>) -> bool {
        let offset = offset.filter(|o| o.is_finite());
        if offset.is_some_and(|o| !(0.0..=1.0).contains(&o)) {
            return false;
        }
        let Some(link) = self.links.get_mut(index) else {
            return false;
        };
        link.exit_fraction = offset;
        true
    }

    /// Drag link `index`'s exit by `along` logical pixels along the
    /// predecessor's edge (toward its end when positive), on a predecessor
    /// drawn `length` logical pixels long: the drag moves the stored
    /// fraction by `along / length`, between 0 (the bar's start) and 1 (its
    /// end). Every link that leaves the same bar at the same exit moves
    /// with it, so a shared trunk moves as one; an exit dragged within
    /// `RANGE_LINK_EXIT_SNAP` pixels of `inset` snaps back to `None`,
    /// which the next layout chooses again.
    ///
    /// The renderer holds no row values on the CPU, so the length comes
    /// from the link's pick (`PickedData::HistogramBin::extent_px`, in
    /// display pixels, divided by the display scale). Without a finite,
    /// positive length the drag cannot be converted and is rejected.
    pub fn drag_link_exit(
        &mut self,
        index: usize,
        along: f32,
        length: Option<f32>,
    ) -> crate::layout::NudgeResult {
        use crate::layout::{NudgeReject, NudgeResult};
        let Some(&picked) = self.links.get(index) else {
            return NudgeResult::Rejected(NudgeReject::OutOfBounds);
        };
        let Some(length) = length.filter(|l| l.is_finite() && *l > 0.0) else {
            return NudgeResult::Rejected(NudgeReject::OutOfBounds);
        };
        if !along.is_finite() {
            return NudgeResult::Rejected(NudgeReject::OutOfBounds);
        }
        let inset = (self.inset / length).clamp(0.0, 1.0);
        let current = picked.exit_fraction.unwrap_or(inset);
        let moved = (current.clamp(0.0, 1.0) + along / length).clamp(0.0, 1.0);
        let offset = ((moved - inset).abs() * length > RANGE_LINK_EXIT_SNAP).then_some(moved);
        for link in &mut self.links {
            if link.from == picked.from && link.exit_fraction.unwrap_or(inset) == current {
                link.exit_fraction = offset;
            }
        }
        NudgeResult::Moved
    }

    /// The exit the layout chooses for a link (#357), as a fraction `0..=1`
    /// of the predecessor's drawn length from its start, from the two bars'
    /// drawn ends along the value axis in logical pixels (`pred` and
    /// `succ`, each `[start, end]`): toward the predecessor's end, `inset`
    /// short of it (half the bar when it is shorter than two insets),
    /// pulled back only as far as the successor's start needs room for the
    /// last leg and the head (the route's room rule:
    /// [`RANGE_LINK_TIP_GAP_PX`], [`RANGE_LINK_LEAD_PX`] and `head`), and
    /// kept on the bar. `None` when an end is not finite or the bar has no
    /// length: such a link draws nothing.
    ///
    /// A display parameter chosen once by the layout and stored in the
    /// SSOT (rule 1): it reads the drawn ends and produces no value the user
    /// reads as data.
    pub fn chosen_exit_offset(&self, pred: [f32; 2], succ: [f32; 2]) -> Option<f32> {
        if !pred.iter().chain(&succ).all(|v| v.is_finite()) || pred[0] == pred[1] {
            return None;
        }
        // `u` runs from the successor's start to its end, as the route's
        // does (`range_links.wgsl`).
        let s = if succ[1] >= succ[0] { 1.0 } else { -1.0 };
        let tip = succ[0] * s - RANGE_LINK_TIP_GAP_PX;
        let first = (pred[0] * s).min(pred[1] * s);
        let last = (pred[0] * s).max(pred[1] * s);
        let back = self.inset.max(0.0).min((last - first) * 0.5);
        let room = tip - self.head.max(0.0) - RANGE_LINK_LEAD_PX;
        let exit = (last - back).min(room).max(first);
        Some(((exit - first) / (last - first)).clamp(0.0, 1.0))
    }
}

/// The gap between a link's chevron tip and its successor's start, in
/// logical pixels. Must match `range_links.wgsl`'s `RANGE_LINK_TIP_GAP_PX`.
pub const RANGE_LINK_TIP_GAP_PX: f32 = 1.5;

/// The least last leg between a link's exit and its chevron's base, in
/// logical pixels. Must match `range_links.wgsl`'s `RANGE_LINK_LEAD_PX`.
pub const RANGE_LINK_LEAD_PX: f32 = 4.0;

/// The order series draw in (#357): the list's order, except that a
/// [`DataRenderType::RangeLinks`] series listed after its bars draws just
/// before them, so the bars cover the link ends whatever the list's order.
/// Links before their bars keep their place; several link series of one
/// bars series keep their order. `series(i)` is the `i`-th of `count`
/// series; every index is yielded once. The draw, the ink mask's owners,
/// the pick's paint order and the export read this one order.
pub fn series_draw_order<'a, F>(count: usize, series: F) -> impl Iterator<Item = usize> + Clone
where
    F: Fn(usize) -> &'a SeriesConfig + Clone,
{
    let bars_of = {
        let series = series.clone();
        move |i: usize| {
            series(i)
                .render_type
                .range_links()
                .map(|links| links.bars.as_str())
        }
    };
    // A link series is moved when its bars are listed before it.
    let moved = {
        let series = series.clone();
        let bars_of = bars_of.clone();
        move |i: usize| bars_of(i).is_some_and(|bars| (0..i).any(|j| series(j).series_id == bars))
    };
    (0..count).flat_map(move |i| {
        let bars = series(i);
        let is_bars = bars.render_type.range_bars().is_some();
        let bars_of = bars_of.clone();
        let moved = moved.clone();
        let own = (!moved(i)).then_some(i);
        // The link series after these bars, then the bars themselves.
        // Each of them lists its bars, `i`, before itself: it is moved.
        ((i + 1)..count)
            .filter(move |&j| is_bars && bars_of(j) == Some(bars.series_id.as_str()))
            .chain(own)
    })
}

/// The fields of a [`DataRenderType::RangeBars`] series.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct RangeBarSeries {
    /// The fill colour of the series' bars under [`RangeColor::Single`]
    /// (alpha allowed, #823), and the legend swatch.
    pub color: Color,
    /// The look of the bars: material, corner radius, outline, texture,
    /// gloss and the brightness of a picked bar.
    #[cfg_attr(
        feature = "serde",
        serde(default = "crate::defaults::category_bar_style")
    )]
    pub style: CategoryBarStyle,
    /// The column of the start values.
    pub start: ColumnId,
    /// The whiskers from a low to a high value (a candle's wick).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub whiskers: Option<RangeWhiskers>,
    /// How each bar's fill is chosen.
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::defaults::range_color",
            skip_serializing_if = "RangeColor::is_single"
        )
    )]
    pub color_by: RangeColor,
    /// The finished share of each bar (a Gantt task's progress).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub progress: Option<RangeProgress>,
    /// The line from each bar's end to the next bar (a waterfall).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub connector: Option<RangeConnector>,
    /// The slot of one row along a linear numeric position axis, in data
    /// units; `None` on a categorical axis, where the slot is one category,
    /// and on a logarithmic one, which takes [`Self::slot_decades`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub slot_width: Option<f64>,
    /// The slot of one row along a logarithmic position axis, in decades
    /// (#900): a bar at `x` spans `x·10^(−d/2)..x·10^(d/2)`, so every slot
    /// is equally wide on screen. A slot given as a ratio `r` of its edges
    /// is `log10(r)` decades. `None` on any other axis.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub slot_decades: Option<f64>,
    /// Where the value labels go and the drawn text of each bar. The
    /// renderer never writes the text; `decimals` and `value_suffix` are
    /// not read.
    #[cfg_attr(
        feature = "serde",
        serde(default = "crate::defaults::category_bar_series_labels")
    )]
    pub labels: CategoryBarSeriesLabels,
    /// Sparse per-bar overrides (#796), each naming a bar by its row in the
    /// series' columns. `None` (omitted from JSON) styles every bar alike.
    /// Later overrides of one row layer over earlier ones; a row past the
    /// data draws nothing. Any number of them.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub overrides: Option<Vec<RangeBarOverride>>,
    /// Error bars on the bars (#902), at the middle of each bar along its
    /// value axis, from its end value. `None` (the default, omitted from
    /// JSON) draws none. Not on a polar chart or a genomic value axis.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub errors: Option<BarErrors>,
}

/// One range bar's own look (#796). `None` fields keep the series' value;
/// `style` replaces the series' style whole for this bar: material (a
/// [`crate::Material::Hatch`] pattern for print), corner radius, outline,
/// texture, gloss and the brightness of a picked bar.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct RangeBarOverride {
    /// The bar's row in the series' columns.
    pub row: u64,
    /// The bar's fill, alpha allowed (#823), under [`RangeColor::Single`]; the series is
    /// refused with it under another mode, whose direction, state and row
    /// colours read as data. A whisker without its own colour takes it.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub color: Option<Color>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub style: Option<CategoryBarStyle>,
}

impl RangeBarOverride {
    /// An override of the bar on `row` that changes nothing yet.
    pub fn new(row: u64) -> Self {
        Self {
            row,
            color: None,
            style: None,
        }
    }

    /// Sets [`Self::row`], for chained construction.
    pub fn with_row(mut self, row: u64) -> Self {
        self.row = row;
        self
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Option<Color>) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::style`], for chained construction.
    pub fn with_style(mut self, style: Option<CategoryBarStyle>) -> Self {
        self.style = style;
        self
    }
}

impl RangeBarSeries {
    /// Range bars in `color` from the `start` column, with the default style,
    /// colouring and labels and no whiskers, progress, connector or slot width.
    pub fn new(color: Color, start: impl Into<ColumnId>) -> Self {
        Self {
            color,
            start: start.into(),
            style: crate::defaults::category_bar_style(),
            whiskers: None,
            color_by: crate::defaults::range_color(),
            progress: None,
            connector: None,
            slot_width: None,
            slot_decades: None,
            labels: crate::defaults::category_bar_series_labels(),
            overrides: None,
            errors: None,
        }
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::style`], for chained construction.
    pub fn with_style(mut self, style: CategoryBarStyle) -> Self {
        self.style = style;
        self
    }

    /// Sets [`Self::start`], for chained construction.
    pub fn with_start(mut self, start: ColumnId) -> Self {
        self.start = start;
        self
    }

    /// Sets [`Self::whiskers`], for chained construction.
    pub fn with_whiskers(mut self, whiskers: Option<RangeWhiskers>) -> Self {
        self.whiskers = whiskers;
        self
    }

    /// Sets [`Self::color_by`], for chained construction.
    pub fn with_color_by(mut self, color_by: RangeColor) -> Self {
        self.color_by = color_by;
        self
    }

    /// Sets [`Self::progress`], for chained construction.
    pub fn with_progress(mut self, progress: Option<RangeProgress>) -> Self {
        self.progress = progress;
        self
    }

    /// Sets [`Self::connector`], for chained construction.
    pub fn with_connector(mut self, connector: Option<RangeConnector>) -> Self {
        self.connector = connector;
        self
    }

    /// Sets [`Self::slot_width`], for chained construction.
    pub fn with_slot_width(mut self, slot_width: Option<f64>) -> Self {
        self.slot_width = slot_width;
        self
    }

    /// Sets [`Self::slot_decades`], for chained construction.
    pub fn with_slot_decades(mut self, slot_decades: Option<f64>) -> Self {
        self.slot_decades = slot_decades;
        self
    }

    /// Sets [`Self::labels`], for chained construction.
    pub fn with_labels(mut self, labels: CategoryBarSeriesLabels) -> Self {
        self.labels = labels;
        self
    }

    /// Sets [`Self::overrides`], for chained construction.
    pub fn with_overrides(mut self, overrides: Option<Vec<RangeBarOverride>>) -> Self {
        self.overrides = overrides;
        self
    }

    /// Sets [`Self::errors`], for chained construction.
    pub fn with_errors(mut self, errors: Option<BarErrors>) -> Self {
        self.errors = errors;
        self
    }
}

impl DataRenderType {
    /// The fields of a range bar series, or `None` for every other kind.
    pub fn range_bars(&self) -> Option<&RangeBarSeries> {
        match self {
            DataRenderType::RangeBars(bars) => Some(bars),
            _ => None,
        }
    }

    /// The fields of a range link series, or `None` for every other kind.
    pub fn range_links(&self) -> Option<&RangeLinkSeries> {
        match self {
            DataRenderType::RangeLinks(links) => Some(links),
            _ => None,
        }
    }

    /// The fields of a range link series to edit, or `None` for every
    /// other kind.
    pub fn range_links_mut(&mut self) -> Option<&mut RangeLinkSeries> {
        match self {
            DataRenderType::RangeLinks(links) => Some(links),
            _ => None,
        }
    }
}

/// The most a range link's arrowhead is long and wide, in logical pixels.
pub(crate) const MAX_RANGE_LINK_HEAD: f32 = 32.0;
/// The largest exit inset of a range link, in logical pixels.
pub(crate) const MAX_RANGE_LINK_INSET: f32 = 64.0;

/// The rules one range link series is held to among the chart's `series`
/// (#357): its bars series is a range bar series of the same layer, it
/// reads no column, its width, head and inset are in range, its colour's
/// channels in `0..=1`, and every exit is a fraction in `0..=1`.
/// A link's rows are checked against the bars when drawn: one past them
/// draws nothing, and `series_draw_info` reports it as `truncated`.
pub(crate) fn validate_range_link_series(
    config: &crate::config::Config,
    series: &[SeriesConfig],
    item: &SeriesConfig,
) -> Result<(), crate::RuleKind> {
    let Some(links) = item.render_type.range_links() else {
        return Ok(());
    };
    let bars = series
        .iter()
        .find(|s| s.series_id == links.bars && s.render_type.range_bars().is_some());
    match bars {
        Some(bars)
            if config.layer_of_series(&bars.series_id)
                == config.layer_of_series(&item.series_id) => {}
        _ => return Err(crate::RuleKind::RangeLinkBars),
    }
    if !item.x_column.is_empty() || !item.y_column.is_empty() || item.z_column.is_some() {
        return Err(crate::RuleKind::RangeLinkColumns);
    }
    let offset_ok = |o: Option<f32>| o.is_none_or(|o| (0.0..=1.0).contains(&o));
    if !finite_in(links.width, 0.0, MAX_RANGE_STROKE_WIDTH)
        || !finite_in(links.head, 0.0, MAX_RANGE_LINK_HEAD)
        || !finite_in(links.inset, 0.0, MAX_RANGE_LINK_INSET)
        || !valid_bar_color(links.color, false)
        || !links.links.iter().all(|l| offset_ok(l.exit_fraction))
    {
        return Err(crate::RuleKind::RangeLinkStyle);
    }
    Ok(())
}

impl RangeBarSeries {
    /// Every column the series reads besides its positions and end values
    /// (`x_column`, `y_column`): the start, the whiskers' low and high, the
    /// total flag or the state index, and the progress, in that order.
    pub fn extra_columns(&self) -> impl Iterator<Item = &str> + '_ {
        let colour = match &self.color_by {
            RangeColor::Single => None,
            RangeColor::Direction { total, .. } => total.as_ref().map(|t| t.column.as_str()),
            RangeColor::State { column, .. } => Some(column.as_str()),
            RangeColor::ByRow { .. } => None,
        };
        let whiskers = self.whiskers.as_ref();
        std::iter::once(self.start.as_str())
            .chain(whiskers.map(|w| w.low.as_str()))
            .chain(whiskers.map(|w| w.high.as_str()))
            .chain(colour)
            .chain(self.progress.as_ref().map(|p| p.column.as_str()))
    }
}

/// The most a range bar's whisker or connector is wide, in logical pixels.
pub(crate) const MAX_RANGE_STROKE_WIDTH: f32 = 24.0;

/// The rules one range bar series is held to: a colour (fills may be translucent, #823) and valid
/// style, every column id not empty and distinct, whisker and connector
/// widths in `0..=`[`MAX_RANGE_STROKE_WIDTH`], an opaque whisker colour,
/// direction, state and row colours (alpha allowed), a connector colour with channels in `0..=1`, a
/// remaining opacity in `0..=1`, label decimals `0..=6` and a one-line
/// value suffix of at most 24 characters, `labels.text` of one-line strings
/// of at most [`MAX_CATEGORY_BAR_LABEL_CHARS`] characters, and
/// `labels.offsets` empty or one per string of `labels.text`, and opaque
/// `labels.contrast_ink` colours.
pub(crate) fn validate_range_bar_series(series: &SeriesConfig) -> Result<(), crate::RuleKind> {
    let Some(bars) = series.render_type.range_bars() else {
        return Ok(());
    };
    // Fills may be translucent (#823); strokes and inks stay opaque.
    if !valid_bar_color(bars.color, false) {
        return Err(crate::RuleKind::RangeBarColor);
    }
    bars.style.validate_rule()?;
    let columns = || {
        [series.x_column.as_str(), series.y_column.as_str()]
            .into_iter()
            .chain(bars.extra_columns())
    };
    if columns().any(str::is_empty) {
        return Err(crate::RuleKind::RangeBarColumns);
    }
    if columns()
        .enumerate()
        .any(|(k, id)| columns().take(k).any(|earlier| earlier == id))
    {
        return Err(crate::RuleKind::RangeBarColumnsDistinct);
    }
    if bars.whiskers.as_ref().is_some_and(|w| {
        !finite_in(w.width, 0.0, MAX_RANGE_STROKE_WIDTH)
            || w.color.is_some_and(|c| !valid_bar_color(c, true))
    }) {
        return Err(crate::RuleKind::RangeBarWhiskers);
    }
    if bars.connector.as_ref().is_some_and(|c| {
        !finite_in(c.width, 0.0, MAX_RANGE_STROKE_WIDTH) || !valid_bar_color(c.color, false)
    }) {
        return Err(crate::RuleKind::RangeBarConnector);
    }
    let opaque = match &bars.color_by {
        RangeColor::Single => true,
        RangeColor::Direction { up, down, total } => {
            valid_bar_color(*up, false)
                && valid_bar_color(*down, false)
                && total
                    .as_ref()
                    .is_none_or(|t| valid_bar_color(t.color, false))
        }
        RangeColor::State { styles, .. } => styles.iter().all(|s| valid_bar_color(s.color, false)),
        RangeColor::ByRow { colors } => colors.iter().all(|c| valid_bar_color(*c, false)),
    };
    if !opaque {
        return Err(crate::RuleKind::RangeBarStateColors);
    }
    if bars
        .progress
        .as_ref()
        .is_some_and(|p| !finite_in(p.remaining_opacity, 0.0, 1.0))
    {
        return Err(crate::RuleKind::RangeBarRemainingOpacity);
    }
    if [bars.slot_width, bars.slot_decades]
        .into_iter()
        .flatten()
        .any(|w| !(w.is_finite() && w > 0.0))
    {
        return Err(crate::RuleKind::RangeBarSlotWidth);
    }
    if let Some(errors) = &bars.errors {
        errors.validate_rule()?;
        // A genomic value axis places each end by its segment (#645),
        // which the error bars' module does not read.
        if series.x_segment_column.is_some() || series.y_segment_column.is_some() {
            return Err(crate::RuleKind::BarErrorsGenomic);
        }
    }
    let labels = &bars.labels;
    if labels.decimals > 6 || !single_line_within(&labels.value_suffix, 24) {
        return Err(crate::RuleKind::RangeBarLabelFormat);
    }
    if labels
        .text
        .iter()
        .any(|text| !single_line_within(text, MAX_CATEGORY_BAR_LABEL_CHARS))
    {
        return Err(crate::RuleKind::RangeBarLabel);
    }
    if labels
        .contrast_ink
        .is_some_and(|inks| !inks.iter().all(|c| valid_bar_color(*c, true)))
    {
        return Err(crate::RuleKind::RangeBarContrastInk);
    }
    validate_value_label_offsets(&labels.offsets, labels.text.len())?;
    for o in bars.overrides.as_deref().unwrap_or_default() {
        if let Some(color) = o.color {
            if !valid_bar_color(color, false) {
                return Err(crate::RuleKind::RangeBarColor);
            }
            // The other modes' colours read as data (#796).
            if !matches!(bars.color_by, RangeColor::Single) {
                return Err(crate::RuleKind::RangeBarOverrideColor);
            }
        }
        if let Some(style) = &o.style {
            style.validate_rule()?;
        }
    }
    Ok(())
}

impl crate::config::Config {
    /// The rules the range bar series of a chart are held to, with the
    /// series list it draws.
    ///
    /// The [`DataRenderType::RangeBars`] series of one layer are its range
    /// group: any number of them, side by side in series order, laid out by
    /// the layer's `bar_groups` ([`crate::config::Config::bar_groups_of`]),
    /// whose mode must be [`CategoryBarMode::Grouped`]. A layer draws
    /// either category bars, box plots or range bars. The position axis
    /// (`bottom_x` for vertical bars, `left_y` for horizontal ones) is
    /// categorical, with no slot, linear numeric, with a `slot_width`, or
    /// logarithmic, with a `slot_decades` (#900); the value axis is
    /// numeric, linear or logarithmic. A
    /// connector needs its series to be the only range bar series of its
    /// layer (it would cross its neighbours). Each series passes
    /// [`validate_range_bar_series`]. Horizontal range bars cannot sit on an
    /// overlay layer, and a polar chart draws no range bars. Whether every
    /// column holds one value per row is data: the renderer checks it
    /// against the pool when it prepares.
    pub(crate) fn validate_range_bars(
        &self,
        series: &[SeriesConfig],
    ) -> Result<(), crate::RuleKind> {
        use crate::layer::LayerRef;
        let ranges = || {
            series
                .iter()
                .filter(|s| s.render_type.range_bars().is_some())
        };
        // Without the `bar` feature `validate_series` has refused every
        // range bar already (#620).
        if !cfg!(feature = "bar") || ranges().next().is_none() {
            return Ok(());
        }
        for layer in self.panel_layers() {
            let members = || ranges().filter(|s| self.layer_of_series(&s.series_id) == layer);
            if members().next().is_none() {
                continue;
            }
            if series.iter().any(|s| {
                (s.render_type.category_bars().is_some() || s.render_type.box_plot().is_some())
                    && self.layer_of_series(&s.series_id) == layer
            }) {
                return Err(crate::RuleKind::RangeBarsWithOtherBars);
            }
            let groups = self.bar_groups_of(layer);
            if groups.mode != CategoryBarMode::Grouped {
                return Err(crate::RuleKind::RangeBarsStacked);
            }
            let horizontal = groups.direction == CategoryBarDirection::Horizontal;
            let overlay = matches!(layer, LayerRef::Overlay(_) | LayerRef::SubplotOverlay(..));
            if horizontal && overlay {
                return Err(crate::RuleKind::HorizontalRangeBarsOnOverlay);
            }
            let subplot = match layer {
                LayerRef::Subplot(index) | LayerRef::SubplotOverlay(index, _) => {
                    self.subplot_config(index)
                }
                LayerRef::Base | LayerRef::Overlay(_) | LayerRef::Annotations => None,
            };
            let chart = subplot.as_ref().unwrap_or(self);
            // The axes the layer's series are scaled by: an overlay's own
            // or, linked, its chart's.
            let (x_axis, y_axis) = chart.scaling_axes(match layer {
                LayerRef::Overlay(index) | LayerRef::SubplotOverlay(_, index) => Some(index),
                _ => None,
            });
            let (position_axis, value_axis) = if horizontal {
                (y_axis, x_axis)
            } else {
                (x_axis, y_axis)
            };
            if value_axis.categories.is_some() {
                return Err(crate::RuleKind::RangeBarsValueAxis);
            }
            let slot =
                PositionSlot::of(position_axis).ok_or(crate::RuleKind::RangeBarsPositionAxis)?;
            let connectors = members().any(|s| {
                s.render_type
                    .range_bars()
                    .is_some_and(|b| b.connector.is_some())
            });
            if connectors && members().nth(1).is_some() {
                return Err(crate::RuleKind::RangeBarConnectorLayer);
            }
            for item in members() {
                validate_range_bar_series(item)?;
                let bars = item.render_type.range_bars();
                if !slot.fits(
                    bars.and_then(|b| b.slot_width),
                    bars.and_then(|b| b.slot_decades),
                ) {
                    return Err(crate::RuleKind::RangeBarSlotWidthAxis);
                }
            }
        }
        Ok(())
    }
}

impl crate::config::Config {
    /// The rules the range link series of a chart are held to, with the
    /// series list it draws: each passes [`validate_range_link_series`].
    pub(crate) fn validate_range_links(
        &self,
        series: &[SeriesConfig],
    ) -> Result<(), crate::RuleKind> {
        // Without the `bar` feature `validate_series` has refused every
        // range link already (#620).
        if !cfg!(feature = "bar") {
            return Ok(());
        }
        for item in series {
            validate_range_link_series(self, series, item)?;
        }
        Ok(())
    }
}

/// The slot a box or range bar position axis takes (#900): one category,
/// a `slot_width` on a linear numeric axis, or a `slot_decades` on a
/// logarithmic one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PositionSlot {
    Category,
    Width,
    Decades,
}

impl PositionSlot {
    /// The slot `axis` takes as a position axis, or `None` for a scale no
    /// box or range bar stands on (probability, Web Mercator).
    pub(crate) fn of(axis: &crate::config::AxisOptions) -> Option<Self> {
        if axis.categories.is_some() {
            return Some(Self::Category);
        }
        match axis.scale {
            AxisScale::Linear => Some(Self::Width),
            AxisScale::Logarithmic => Some(Self::Decades),
            _ => None,
        }
    }

    /// Whether a series with `width` and `decades` set names exactly the
    /// slot this axis takes.
    pub(crate) fn fits(self, width: Option<f64>, decades: Option<f64>) -> bool {
        match self {
            Self::Category => width.is_none() && decades.is_none(),
            Self::Width => width.is_some() && decades.is_none(),
            Self::Decades => width.is_none() && decades.is_some(),
        }
    }
}

//! The size legend (#798): a box that explains the marker sizes of one
//! series' `point_size_map` with a few sample markers and their values.
//!
//! The legend names its series and reads the series' size map where it is
//! drawn, hit or dragged ([`crate::chrome::emit_size_legend`]): the map is
//! stored once, on the series, and nothing here repeats it.

/// The calls that draw, measure, hit and select the size legend: each
/// borrows the chart's series and reads the named one's size map.
pub use crate::internal::chrome::{
    MARKER_SHAPE_SCALE, MARKER_STAR_SCALE, emit_size_legend, size_legend_bounds, size_legend_hit,
    size_legend_markers, size_legend_selection_box,
};

use crate::color::Color;
use crate::config::LabelStyle;
use crate::legend::LegendCorner;
use crate::text::RichText;

/// How the size legend lines up its sample markers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum SizeLegendDirection {
    /// One row per value, the markers in a column with their labels right
    /// of them (the default).
    #[default]
    Vertical,
    /// One column per value, the markers on a common bottom line with
    /// their labels under them.
    Horizontal,
}

/// A part of the size legend a pointer can grab: the box with its markers
/// and labels, or its title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SizeLegendPart {
    /// The box, its sample markers and their value labels. A drag moves
    /// the whole legend through [`SizeLegend::offset_x`] and `offset_y`.
    Box,
    /// The title. A drag moves it alone through
    /// [`SizeLegend::title_offset_x`] and `title_offset_y`.
    Title,
}

impl SizeLegendPart {
    /// The stable name hosts key hover and selection on.
    pub fn element_id(&self) -> &'static str {
        match self {
            SizeLegendPart::Box => "size_legend",
            SizeLegendPart::Title => "size_legend_title",
        }
    }

    /// The part whose [`Self::element_id`] is `id`.
    pub fn from_element_id(id: &str) -> Option<Self> {
        [SizeLegendPart::Box, SizeLegendPart::Title]
            .into_iter()
            .find(|part| part.element_id() == id)
    }
}

/// One size legend's part, in the chart or in one of its subplots: what a
/// pointer grabs, a host selects and a drag moves. Each subplot is a chart
/// of its own and draws its own size legend, for its series.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct SizeLegendRef {
    /// The subplot whose size legend it is (`Config::subplots` index), or
    /// `None` for the chart's own.
    pub subplot: Option<usize>,
    /// The part grabbed.
    pub part: SizeLegendPart,
}

impl SizeLegendRef {
    /// The chart's own size legend's `part`.
    pub fn chart(part: SizeLegendPart) -> Self {
        Self {
            subplot: None,
            part,
        }
    }

    /// Subplot `subplot`'s size legend's `part`.
    pub fn subplot(subplot: usize, part: SizeLegendPart) -> Self {
        Self {
            subplot: Some(subplot),
            part,
        }
    }

    /// The stable name hosts key hover and selection on: the part's
    /// [`SizeLegendPart::element_id`], prefixed with `subplot_<n>:` in a
    /// subplot, as every subplot element's id is.
    pub fn element_id(&self) -> String {
        match self.subplot {
            Some(index) => format!("subplot_{index}:{}", self.part.element_id()),
            None => self.part.element_id().to_owned(),
        }
    }

    /// The size legend part whose [`Self::element_id`] is `id`.
    pub fn from_element_id(id: &str) -> Option<Self> {
        match id
            .strip_prefix("subplot_")
            .and_then(|rest| rest.split_once(':'))
        {
            Some((index, inner)) => Some(Self::subplot(
                index.parse().ok()?,
                SizeLegendPart::from_element_id(inner)?,
            )),
            None => SizeLegendPart::from_element_id(id).map(Self::chart),
        }
    }
}

/// The size legend of a chart (#798): sample markers drawn with the radius
/// the series `series_id`'s `point_size_map` gives their values, in its
/// marker shape, each with its value. A series that is missing, or has no
/// size map, draws no legend; the legend is not refused for it, so a host
/// may set the series later.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct SizeLegend {
    #[cfg_attr(
        feature = "serde",
        serde(default = "crate::defaults::size_legend_visible")
    )]
    pub visible: bool,
    /// The series whose `point_size_map` the legend explains, of any layer.
    pub series_id: String,
    /// Drawn above the markers; an empty text draws none.
    #[cfg_attr(
        feature = "serde",
        serde(default = "crate::defaults::size_legend_title")
    )]
    pub title: RichText,
    /// The values drawn, in this order and as given; a value outside the
    /// map's domain is drawn at the size the map clamps it to. `None` lets
    /// the legend choose [`Self::count`] round values inside the domain.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub values: Option<Vec<f64>>,
    /// How many values the legend chooses without [`Self::values`]: 2 to 5
    /// (default 3), a display limit, not a data count.
    #[cfg_attr(
        feature = "serde",
        serde(default = "crate::defaults::size_legend_count")
    )]
    pub count: u8,
    #[cfg_attr(feature = "serde", serde(default))]
    pub direction: SizeLegendDirection,
    /// The data-area corner the box stands in. When the ordinary legend is
    /// shown in the same corner, the box stands right after it (below it
    /// in a top corner, above it in a bottom one), so both show.
    #[cfg_attr(
        feature = "serde",
        serde(default = "crate::defaults::size_legend_corner")
    )]
    pub corner: LegendCorner,
    /// The box's offset from its place, where a drag puts it.
    #[cfg_attr(feature = "serde", serde(default))]
    pub offset_x: f32,
    #[cfg_attr(feature = "serde", serde(default))]
    pub offset_y: f32,
    /// The title's offset from its place in the box, where a drag puts it.
    #[cfg_attr(feature = "serde", serde(default))]
    pub title_offset_x: f32,
    #[cfg_attr(feature = "serde", serde(default))]
    pub title_offset_y: f32,
    /// Space inside the box around its content.
    #[cfg_attr(
        feature = "serde",
        serde(default = "crate::defaults::size_legend_padding")
    )]
    pub padding: f32,
    #[cfg_attr(feature = "serde", serde(default = "crate::defaults::size_legend_bg"))]
    pub bg_color: Color,
    #[cfg_attr(
        feature = "serde",
        serde(default = "crate::defaults::size_legend_border")
    )]
    pub border_color: Color,
    /// The markers' colour; `None` takes the series' point colour.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub color: Option<Color>,
    /// The value labels: font, size, colour and number format, read as a
    /// tick label's.
    #[cfg_attr(
        feature = "serde",
        serde(default = "crate::defaults::size_legend_label_style")
    )]
    pub label_style: LabelStyle,
}

impl SizeLegend {
    /// A shown size legend for series `series_id`, with the documented
    /// defaults.
    pub fn new(series_id: impl Into<String>) -> Self {
        crate::defaults::size_legend(series_id.into())
    }

    /// Sets [`Self::visible`], for chained construction.
    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// Sets [`Self::title`], for chained construction.
    pub fn with_title(mut self, title: RichText) -> Self {
        self.title = title;
        self
    }

    /// Sets [`Self::values`], for chained construction.
    pub fn with_values(mut self, values: Option<Vec<f64>>) -> Self {
        self.values = values;
        self
    }

    /// Sets [`Self::count`], for chained construction.
    pub fn with_count(mut self, count: u8) -> Self {
        self.count = count;
        self
    }

    /// Sets [`Self::direction`], for chained construction.
    pub fn with_direction(mut self, direction: SizeLegendDirection) -> Self {
        self.direction = direction;
        self
    }

    /// Sets [`Self::corner`], for chained construction.
    pub fn with_corner(mut self, corner: LegendCorner) -> Self {
        self.corner = corner;
        self
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Option<Color>) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::label_style`], for chained construction.
    pub fn with_label_style(mut self, label_style: LabelStyle) -> Self {
        self.label_style = label_style;
        self
    }

    /// The most values the legend chooses by itself.
    pub const MAX_COUNT: u8 = 5;
    /// The fewest values the legend chooses by itself.
    pub const MIN_COUNT: u8 = 2;

    /// The rules the legend holds by itself: a count of 2 to 5
    /// (`SizeLegendCount`), host values that are finite and not empty
    /// (`SizeLegendValues`), and a finite, non-negative padding and finite
    /// offsets (`SizeLegendGeometry`).
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        if !(Self::MIN_COUNT..=Self::MAX_COUNT).contains(&self.count) {
            return Err(crate::RuleKind::SizeLegendCount);
        }
        if let Some(values) = &self.values
            && (values.is_empty() || values.iter().any(|v| !v.is_finite()))
        {
            return Err(crate::RuleKind::SizeLegendValues);
        }
        let finite = [
            self.offset_x,
            self.offset_y,
            self.title_offset_x,
            self.title_offset_y,
            self.label_style.font_size,
        ]
        .iter()
        .all(|v| v.is_finite());
        if !finite
            || !self.padding.is_finite()
            || self.padding < 0.0
            || self.label_style.font_size <= 0.0
        {
            return Err(crate::RuleKind::SizeLegendGeometry);
        }
        Ok(())
    }
}

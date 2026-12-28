//! Annotation items and their chart-family-agnostic interaction policy.
//!
//! An [`Annotation`] is a reference line, a shaded span, a text box or an
//! arrow. Its position is stored as axis values or as [`Anchor`]s; the only
//! contact point with a chart family is an [`AnnotationSpace`], the anchor ↔
//! pixel conversion that each renderer derives from its own layout. The
//! renderer builds a [`PixelSpace`] per frame, measures text with its own
//! glyph stack and registers one [`AnnotationElement`] per drawn item in a
//! `HitMap<AnnotationLayer>`. Selection, dragging and the per-item handles
//! then ride the shared `Selectable` / `Draggable` / `Resizable` contracts,
//! exactly as the radial chart's decorations do through `DecorationLayout`.
//!
//! Drags write anchors back through the same space, so the stored document
//! keeps data coordinates where the user placed them: a data-anchored item
//! follows zoom and range changes, a ratio-anchored item stays put.

use crate::color::Color;
use crate::config::AxisScale;
use crate::decoration::DecorationId;
use crate::drag::{DragConfig, Draggable};
use crate::layer::AnnotationLayer;
use crate::layout::{BreakMap, NudgeReject, NudgeResult, RectF, span_fraction};
use crate::line::LineStylePreset;
use crate::resize::{HANDLE_SIZE, Resizable, ResizeHandle};
use crate::select::{SELECTION_PADDING, Selectable};
use crate::sink::{Border, DrawnPart, Parts, PlacedText, Sink, Slot, StrokeStyle, TextRef, union};
use crate::text::{MeasureText, RichText, TextExtents};

/// The most items one annotation layer accepts.
pub(crate) const MAX_ANNOTATIONS: usize = 1024;

/// A document axis. `X` is horizontal on screen and `Y` vertical in every
/// chart family: rectangular Cartesian charts map them to `bottom_x` /
/// `left_y` (on a chart of category bars or boxes the categorical axis maps
/// category indices), and pie, donut and polar charts (radar charts
/// included) have neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AnnotationAxis {
    X,
    Y,
}

/// Where a text box or an arrow endpoint sits.
///
/// `Data` is a coordinate on the chart's value axes (a category index on the
/// category axis of a bar or box chart); it follows zoom and range changes.
/// `Ratio` is a fraction of the plot area, `(0, 0)` at its top-left corner
/// and `(1, 1)` at its bottom-right corner, and stays fixed on screen. Values
/// outside `0..1` are allowed and place the item outside the plot area but
/// inside the panel ([`AnnotationSpace::panel_rect`]: on a Cartesian chart
/// the document area, so over sibling subplots too, #418).
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum Anchor {
    Data { x: f64, y: f64 },
    Ratio { x: f32, y: f32 },
}

impl Anchor {
    /// One value of every variant, in declaration order, with placeholder
    /// payloads: the list the renderer's tests drive through each `match`
    /// that takes a wildcard arm outside this crate. Not a host API (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[
        Self::Data { x: 0.0, y: 0.0 },
        Self::Ratio { x: 0.0, y: 0.0 },
    ];
}

/// [`Anchor::ALL`] lists every variant once, in declaration order. A new
/// variant fails to compile here until it is added to `ALL` and given the
/// next position, and `ARMS` counts the arms (#551).
#[cfg(test)]
#[test]
fn anchor_all_lists_every_variant() {
    const ARMS: usize = 2;
    let position = |value: &Anchor| match value {
        Anchor::Data { .. } => 0,
        Anchor::Ratio { .. } => 1,
    };
    let positions: Vec<usize> = Anchor::ALL.iter().map(position).collect();
    assert_eq!(positions, (0..ARMS).collect::<Vec<_>>());
}

/// The kind of an [`Anchor`], for conversions that keep the screen position.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum AnchorKind {
    Data,
    Ratio,
}

impl Anchor {
    pub fn kind(&self) -> AnchorKind {
        match self {
            Self::Data { .. } => AnchorKind::Data,
            Self::Ratio { .. } => AnchorKind::Ratio,
        }
    }

    /// The same screen position expressed in another anchor kind. `None`
    /// when the anchor cannot be placed in `space` (a data anchor on a chart
    /// without value axes, a non-finite coordinate, a non-positive value on
    /// a logarithmic axis).
    pub fn converted(&self, space: &dyn AnnotationSpace, kind: AnchorKind) -> Option<Anchor> {
        if self.kind() == kind {
            return Some(*self);
        }
        space.px_to_anchor(space.anchor_to_px(self)?, kind)
    }
}

/// Stroke of a reference line or an arrow shaft, in logical pixels.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::annotation_line_style")
)]
#[non_exhaustive]
pub struct AnnotationLineStyle {
    pub color: Color,
    pub width: f32,
    pub style: LineStylePreset,
}

impl AnnotationLineStyle {
    /// The documented default, built without the `helpers` feature: the
    /// value `AnnotationLineStyle::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::annotation_line_style()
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

    /// Sets [`Self::style`], for chained construction.
    pub fn with_style(mut self, style: LineStylePreset) -> Self {
        self.style = style;
        self
    }
}

/// The frame drawn behind a text box: fill, border and the padding between
/// the border and the text, in logical pixels.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::box_style")
)]
#[non_exhaustive]
pub struct BoxStyle {
    pub fill: Color,
    pub border_color: Color,
    pub border_width: f32,
    pub padding: f32,
}

impl BoxStyle {
    /// The documented default, built without the `helpers` feature: the
    /// value `BoxStyle::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::box_style()
    }

    /// Sets [`Self::fill`], for chained construction.
    pub fn with_fill(mut self, fill: Color) -> Self {
        self.fill = fill;
        self
    }

    /// Sets [`Self::border_color`], for chained construction.
    pub fn with_border_color(mut self, border_color: Color) -> Self {
        self.border_color = border_color;
        self
    }

    /// Sets [`Self::border_width`], for chained construction.
    pub fn with_border_width(mut self, border_width: f32) -> Self {
        self.border_width = border_width;
        self
    }

    /// Sets [`Self::padding`], for chained construction.
    pub fn with_padding(mut self, padding: f32) -> Self {
        self.padding = padding;
        self
    }
}

/// The end of an arrow annotation (#830): what is drawn where the shaft
/// meets `to` ([`ArrowStyle::head`]) or `from` ([`ArrowStyle::tail`]).
/// Every kind is `head_length` deep along the shaft and `head_width` across
/// it, in the shaft's colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum ArrowHead {
    /// A filled triangle whose tip is the end (the default head).
    #[default]
    Filled,
    /// Two strokes from the end back to the triangle's corners; the shaft
    /// runs to the end.
    Open,
    /// A filled barbed point: the triangle with its base notched in to
    /// 60 % of its depth.
    Barbed,
    /// A filled disc `head_width` across, centred on the end.
    Round,
    /// A bar across the shaft at the end, `head_width` long, stroked at the
    /// shaft's width (an inhibition arrow).
    Flat,
    /// Nothing: the shaft runs to the end.
    None,
}

impl ArrowHead {
    /// Every variant, for exhaustiveness tests.
    pub const ALL: [ArrowHead; 6] = [
        ArrowHead::Filled,
        ArrowHead::Open,
        ArrowHead::Barbed,
        ArrowHead::Round,
        ArrowHead::Flat,
        ArrowHead::None,
    ];

    #[cfg(feature = "serde")]
    pub(crate) fn is_filled(&self) -> bool {
        *self == ArrowHead::Filled
    }

    pub(crate) fn is_none(&self) -> bool {
        *self == ArrowHead::None
    }
}

/// Shaft stroke plus the head at the arrow's `to` end and the tail at its
/// `from` end, in logical pixels.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::arrow_style")
)]
#[non_exhaustive]
pub struct ArrowStyle {
    pub line: AnnotationLineStyle,
    pub head_length: f32,
    pub head_width: f32,
    /// The end at `to` (#830). `Filled` (the default) is omitted from
    /// JSON.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "ArrowHead::is_filled")
    )]
    pub head: ArrowHead,
    /// The end at `from` (#830), drawn with the same length and width.
    /// `None` (the default) is omitted from JSON.
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::annotation::no_head",
            skip_serializing_if = "ArrowHead::is_none"
        )
    )]
    pub tail: ArrowHead,
}

#[cfg(feature = "serde")]
pub(crate) fn no_head() -> ArrowHead {
    ArrowHead::None
}

impl ArrowStyle {
    /// The documented default, built without the `helpers` feature: the
    /// value `ArrowStyle::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::arrow_style()
    }

    /// Sets [`Self::line`], for chained construction.
    pub fn with_line(mut self, line: AnnotationLineStyle) -> Self {
        self.line = line;
        self
    }

    /// Sets [`Self::head_length`], for chained construction.
    pub fn with_head_length(mut self, head_length: f32) -> Self {
        self.head_length = head_length;
        self
    }

    /// Sets [`Self::head_width`], for chained construction.
    pub fn with_head_width(mut self, head_width: f32) -> Self {
        self.head_width = head_width;
        self
    }

    /// Sets [`Self::head`], for chained construction.
    pub fn with_head(mut self, head: ArrowHead) -> Self {
        self.head = head;
        self
    }

    /// Sets [`Self::tail`], for chained construction.
    pub fn with_tail(mut self, tail: ArrowHead) -> Self {
        self.tail = tail;
        self
    }
}

/// The chords an ellipse annotation is drawn with, in the raster and the
/// vector export alike: a geometry constant, not a data count.
pub const ELLIPSE_SEGMENTS: usize = 64;

/// The fill and border of a shape annotation (a rectangle, an ellipse, a
/// polygon), the border in logical pixels.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::shape_style")
)]
#[non_exhaustive]
pub struct ShapeStyle {
    /// The fill; `None` draws the outline only.
    pub fill: Option<Color>,
    /// The border stroke; a zero width or a transparent colour draws none.
    pub border: AnnotationLineStyle,
    /// Draw the shape below the data (the underlay, as a span is) instead
    /// of above every decoration.
    pub below: bool,
    /// The area the shape is clipped to (#799): the plot area (the
    /// default), or the whole panel, so a frame can go round an axis label
    /// or a shape can run from the plot into the margin. `Plot` is omitted
    /// from JSON.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "ShapeArea::is_plot")
    )]
    pub area: ShapeArea,
    /// A line or dot pattern over the fill (#830), the patterns of bars
    /// (#790): drawn inside the shape, over the fill when there is one,
    /// in the pattern's colour or, without one, in a contrast of the fill
    /// (dark grey over no fill). The pattern's lines keep their places on
    /// the chart, so a shape moved by a drag slides over them. `None` (the
    /// default) is omitted from JSON.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub pattern: Option<crate::FillPattern>,
}

/// The area a shape annotation is clipped to (#799).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum ShapeArea {
    /// The plot area, where the data is drawn.
    #[default]
    Plot,
    /// The chart panel: the plot area and its margins, where texts and
    /// arrows may also be placed.
    Panel,
}

impl ShapeArea {
    /// Whether this is the default, [`ShapeArea::Plot`].
    pub fn is_plot(&self) -> bool {
        *self == Self::Plot
    }
}

impl ShapeStyle {
    /// The documented default, built without the `helpers` feature: the
    /// value `ShapeStyle::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::shape_style()
    }

    /// Sets [`Self::fill`], for chained construction.
    pub fn with_fill(mut self, fill: Option<Color>) -> Self {
        self.fill = fill;
        self
    }

    /// Sets [`Self::border`], for chained construction.
    pub fn with_border(mut self, border: AnnotationLineStyle) -> Self {
        self.border = border;
        self
    }

    /// Sets [`Self::below`], for chained construction.
    pub fn with_below(mut self, below: bool) -> Self {
        self.below = below;
        self
    }

    /// Sets [`Self::area`], for chained construction.
    pub fn with_area(mut self, area: ShapeArea) -> Self {
        self.area = area;
        self
    }

    /// Sets [`Self::pattern`], for chained construction.
    pub fn with_pattern(mut self, pattern: Option<crate::FillPattern>) -> Self {
        self.pattern = pattern;
        self
    }
}

/// `skip_serializing_if` of a `false`-by-default flag.
#[cfg(feature = "serde")]
pub(crate) fn is_false(value: &bool) -> bool {
    !*value
}

/// The geometry and content of one annotation.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum AnnotationKind {
    /// A line across the whole plot area at `value` on `axis`: a vertical
    /// line for `X`, a horizontal line for `Y`. Drawn on the overlay, or
    /// below the data with `below`. The optional label sits at the line's
    /// top (`X`) or left (`Y`) end, always above the data.
    ReferenceLine {
        axis: AnnotationAxis,
        value: f64,
        style: AnnotationLineStyle,
        label: Option<RichText>,
        /// Draw the line below the data, on the underlay a span is drawn
        /// on, instead of above every decoration (#771). The label stays
        /// above the data, so it stays readable over a bar or a symbol.
        /// `false` (the default) is omitted from JSON.
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "crate::annotation::is_false")
        )]
        below: bool,
    },
    /// A filled band between `from` and `to` on `axis`, spanning the whole
    /// plot area in the other direction. Drawn on the underlay, below the
    /// data, so a translucent fill never tints it.
    Span {
        axis: AnnotationAxis,
        from: f64,
        to: f64,
        fill: Color,
    },
    /// A text block whose point `align` (by default its top-left corner)
    /// sits at `anchor`. With a box style the block is padded and framed;
    /// the anchor is then that point of the frame. Drawn on the overlay,
    /// anywhere in the panel. [`AnnotationLayer::add_corner_note`] puts one
    /// in a corner of the plot, such as the unit of a chart's values (#258).
    Text {
        anchor: Anchor,
        text: RichText,
        box_style: Option<BoxStyle>,
        /// Which point of the block sits on the anchor (#258). The default,
        /// `TopLeft`, is omitted.
        #[cfg_attr(
            feature = "serde",
            serde(
                default = "crate::defaults::note_align",
                skip_serializing_if = "NoteAlign::is_top_left"
            )
        )]
        align: NoteAlign,
        /// The block's angle in degrees, clockwise on screen, `-90..=90`
        /// (#819). The block, its box included, turns about the anchor;
        /// picking and dragging follow the turned block. `None` (the
        /// default, omitted from JSON) keeps it level.
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        angle_degrees: Option<f32>,
    },
    /// A shaft from `from` to `to` with a head at `to`, and an optional
    /// label centred beside the shaft's midpoint. Drawn on the overlay.
    Arrow {
        from: Anchor,
        to: Anchor,
        style: ArrowStyle,
        text: Option<RichText>,
    },
    /// The axis-aligned rectangle between two anchors, clipped to the plot
    /// area. Drawn on the overlay, or below the data with `style.below`.
    Rect {
        from: Anchor,
        to: Anchor,
        #[cfg_attr(feature = "serde", serde(default = "crate::defaults::shape_style"))]
        style: ShapeStyle,
    },
    /// The ellipse inscribed in the rectangle between two anchors, drawn
    /// as [`ELLIPSE_SEGMENTS`] chords and clipped to the plot area.
    Ellipse {
        from: Anchor,
        to: Anchor,
        #[cfg_attr(feature = "serde", serde(default = "crate::defaults::shape_style"))]
        style: ShapeStyle,
    },
    /// A closed polygon through at least three anchors, clipped to the
    /// plot area.
    Polygon {
        vertices: Vec<Anchor>,
        #[cfg_attr(feature = "serde", serde(default = "crate::defaults::shape_style"))]
        style: ShapeStyle,
    },
    /// A picture between two anchors (#830): the PNG file `image`, kept in
    /// the document (serialized as base64) and stretched over the
    /// rectangle between `from` and `to`, clipped to `area` as a shape is.
    /// Dragged, resized and picked as a [`Self::Rect`]. Needs the
    /// `annotation-image` feature to draw.
    Image {
        from: Anchor,
        to: Anchor,
        #[cfg_attr(feature = "serde", serde(with = "png_base64"))]
        image: std::sync::Arc<[u8]>,
        /// The area the picture is clipped to (#925): the plot (the
        /// default) or the panel with its margins. The default is omitted
        /// from JSON.
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "ShapeArea::is_plot")
        )]
        area: ShapeArea,
        /// Draw the picture under the data instead of over it (#925), as
        /// a shape's `below`. `false` (the default) is omitted from JSON.
        #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_false"))]
        below: bool,
    },
    /// A table of text cells beside the plot whose cells follow one axis
    /// (#655, #676): a Kaplan-Meier number-at-risk table under the time
    /// axis, or a forest plot's columns beside its study rows. One item
    /// whatever its size; drawn on the overlay.
    Table(TableAnnotation),
}

/// A table of text cells laid along one axis, outside the plot
/// ([`AnnotationKind::Table`], #655, #676).
///
/// For [`AnnotationAxis::X`] each [`TableLine`] is a row under (`Bottom`)
/// or over (`Top`) the plot, its cells centred on their positions along x
/// and its label right-aligned left of the plot. For
/// [`AnnotationAxis::Y`] each line is a column right (`Right`) or left
/// (`Left`) of the plot, its cells left-aligned on their positions' rows
/// and its label as the column header above the plot. The table sits
/// `offset` logical pixels from the plot edge, so it keeps its place when
/// the plot is resized or zoomed; a cell whose position is outside the
/// plot's span, or has none (a non-positive value on a logarithmic axis),
/// is not drawn. The host writes every string; nothing is formatted.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct TableAnnotation {
    /// The axis the cells follow.
    pub axis: AnnotationAxis,
    /// The plot side the table sits on: `Bottom` or `Top` for an `X`
    /// table, `Left` or `Right` for a `Y` table.
    pub side: crate::layer::DockSide,
    /// Logical pixels between the plot edge and the table, at least 0.
    pub offset: f32,
    /// The axis values the cells sit at, one per cell of every line.
    pub positions: Vec<f64>,
    /// The rows (`X`) or columns (`Y`) of the table.
    pub lines: Vec<TableLine>,
    /// A heading over the table, such as "Number at risk". `None` (the
    /// default) is omitted from JSON.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub title: Option<RichText>,
    pub style: TableStyle,
}

/// One row (`X`) or column (`Y`) of a [`TableAnnotation`].
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct TableLine {
    /// The row's name or the column's header; empty for none (omitted
    /// from JSON).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "String::is_empty")
    )]
    pub label: String,
    /// One single-line string per position of the table, in the order of
    /// [`TableAnnotation::positions`].
    pub cells: Vec<String>,
}

/// The text of a [`TableAnnotation`]'s cells and labels.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct TableStyle {
    /// Font family; empty for the bundled font (omitted from JSON).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "String::is_empty")
    )]
    pub font: String,
    pub font_size: f32,
    pub color: Color,
    /// Logical pixels between lines: between rows of an `X` table, between
    /// columns of a `Y` table.
    pub line_gap: f32,
}

impl TableLine {
    pub fn new(label: impl Into<String>, cells: Vec<String>) -> Self {
        Self {
            label: label.into(),
            cells,
        }
    }
}

impl TableStyle {
    /// Dark grey text at 12 px in the bundled font, lines 6 px apart.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self {
            font: String::new(),
            font_size: 12.0,
            color: Color::from_rgb8(40, 40, 40),
            line_gap: 6.0,
        }
    }

    /// Sets [`Self::font`], for chained construction.
    pub fn with_font(mut self, font: impl Into<String>) -> Self {
        self.font = font.into();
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

    /// Sets [`Self::line_gap`], for chained construction.
    pub fn with_line_gap(mut self, line_gap: f32) -> Self {
        self.line_gap = line_gap;
        self
    }
}

impl TableAnnotation {
    /// A table on `side` of the plot whose cells follow `axis`, `offset`
    /// pixels from the plot edge, with no title and the default style.
    pub fn new(
        axis: AnnotationAxis,
        side: crate::layer::DockSide,
        offset: f32,
        positions: Vec<f64>,
        lines: Vec<TableLine>,
    ) -> Self {
        Self {
            axis,
            side,
            offset,
            positions,
            lines,
            title: None,
            style: TableStyle::new(),
        }
    }

    /// Sets [`Self::title`], for chained construction.
    pub fn with_title(mut self, title: Option<RichText>) -> Self {
        self.title = title;
        self
    }

    /// Sets [`Self::style`], for chained construction.
    pub fn with_style(mut self, style: TableStyle) -> Self {
        self.style = style;
        self
    }
}

/// Which point of a text block sits on its anchor (#258): a corner, the
/// middle of an edge or the centre. A ratio anchor of `(1, 1)` with
/// `BottomRight` puts the block in the plot's lower-right corner, `(0.5, 0)`
/// with `Top` at the middle of its top edge, and so on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum NoteAlign {
    TopLeft,
    Top,
    TopRight,
    Left,
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl NoteAlign {
    /// The point of the block on the anchor, as fractions of its width and
    /// height from its top-left corner: `[0, 0]` for `TopLeft`, `[1, 1]`
    /// for `BottomRight`. The same fractions of the plot are the ratio
    /// anchor of the matching corner or edge.
    pub fn fractions(self) -> [f32; 2] {
        let x = match self {
            Self::TopLeft | Self::Left | Self::BottomLeft => 0.0,
            Self::Top | Self::Center | Self::Bottom => 0.5,
            Self::TopRight | Self::Right | Self::BottomRight => 1.0,
        };
        let y = match self {
            Self::TopLeft | Self::Top | Self::TopRight => 0.0,
            Self::Left | Self::Center | Self::Right => 0.5,
            Self::BottomLeft | Self::Bottom | Self::BottomRight => 1.0,
        };
        [x, y]
    }

    #[cfg(feature = "serde")]
    fn is_top_left(&self) -> bool {
        *self == Self::TopLeft
    }
}

impl AnnotationLayer {
    /// Add a text note at the plot's `corner` (#258), such as the unit of
    /// the chart's values: a [`AnnotationKind::Text`] whose ratio anchor is
    /// that corner or edge of the plot ([`NoteAlign::fractions`]) and whose
    /// block sits inside it, with no box and the item visible. The note
    /// owns its text; it is an ordinary text item and is moved, selected,
    /// hidden and edited as one. Returns its index in `items`.
    pub fn add_corner_note(&mut self, text: RichText, corner: NoteAlign) -> usize {
        let [x, y] = corner.fractions();
        self.items.push(Annotation::new(AnnotationKind::Text {
            anchor: Anchor::Ratio { x, y },
            text,
            box_style: None,
            align: corner,
            angle_degrees: None,
        }));
        self.items.len() - 1
    }
}

impl AnnotationKind {
    /// The style of a shape kind, `None` for the other kinds.
    pub fn shape_style(&self) -> Option<&ShapeStyle> {
        match self {
            Self::Rect { style, .. }
            | Self::Ellipse { style, .. }
            | Self::Polygon { style, .. } => Some(style),
            _ => None,
        }
    }
}

/// One item of the annotation layer. Addressed as
/// `DecorationId::Annotation(index)` by its position in
/// [`AnnotationLayer::items`]; `id` is a free host label that survives
/// reordering.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct Annotation {
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "String::is_empty")
    )]
    pub id: String,
    /// A hidden item is neither drawn nor registered in the hit map; its
    /// geometry is kept.
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::defaults::annotation_visible",
            skip_serializing_if = "is_visible"
        )
    )]
    pub visible: bool,
    pub kind: AnnotationKind,
}

impl Annotation {
    /// Sets [`Self::id`], for chained construction.
    pub fn with_id(mut self, id: String) -> Self {
        self.id = id;
        self
    }

    /// Sets [`Self::visible`], for chained construction.
    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// Sets [`Self::kind`], for chained construction.
    pub fn with_kind(mut self, kind: AnnotationKind) -> Self {
        self.kind = kind;
        self
    }
}

#[cfg(feature = "serde")]
fn is_visible(visible: &bool) -> bool {
    *visible
}

impl Annotation {
    pub fn new(kind: AnnotationKind) -> Self {
        Self {
            id: String::new(),
            visible: true,
            kind,
        }
    }

    /// Whether this item is drawn wholly below the data (`Span`, a shape
    /// with `style.below`, a reference line with `below` and no label) or
    /// has a part above every decoration (everything else: a below
    /// reference line's label is drawn above, #771).
    pub fn is_underlay(&self) -> bool {
        match &self.kind {
            AnnotationKind::Span { .. } => true,
            AnnotationKind::ReferenceLine { below, label, .. } => *below && label.is_none(),
            AnnotationKind::Image { below, .. } => *below,
            kind => kind.shape_style().is_some_and(|s| s.below),
        }
    }

    fn texts(&self) -> impl Iterator<Item = &RichText> {
        let (a, b) = match &self.kind {
            AnnotationKind::ReferenceLine { label, .. } => (label.as_ref(), None),
            AnnotationKind::Span { .. }
            | AnnotationKind::Rect { .. }
            | AnnotationKind::Ellipse { .. }
            | AnnotationKind::Polygon { .. }
            | AnnotationKind::Image { .. } => (None, None),
            AnnotationKind::Text { text, .. } => (Some(text), None),
            AnnotationKind::Arrow { text, .. } => (text.as_ref(), None),
            AnnotationKind::Table(table) => (table.title.as_ref(), None),
        };
        a.into_iter().chain(b)
    }

    /// The rules [`AnnotationLayer::validate`] checks for one item: its id,
    /// its texts and its styles.
    pub fn validate(&self) -> Result<(), crate::ConfigError> {
        self.validate_rule()
            .map_err(|kind| crate::ConfigError::chart("annotations", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        if self.id.chars().count() > 160 || self.id.chars().any(char::is_control) {
            return Err(crate::RuleKind::AnnotationId);
        }
        for text in self.texts() {
            validate_rich_text(text)?;
        }
        match &self.kind {
            AnnotationKind::ReferenceLine { style, .. } => style.validate(),
            AnnotationKind::Span { fill, .. } => validate_color(*fill),
            AnnotationKind::Text {
                angle_degrees: Some(angle),
                ..
            } if !crate::validate::text_angle_in_range(*angle) => Err(crate::RuleKind::TextAngle),
            AnnotationKind::Text { box_style, .. } => match box_style {
                Some(b) => {
                    validate_color(b.fill)?;
                    validate_color(b.border_color)?;
                    if !range(b.border_width, 0., 64.) || !range(b.padding, 0., 64.) {
                        return Err(crate::RuleKind::AnnotationBox);
                    }
                    Ok(())
                }
                None => Ok(()),
            },
            AnnotationKind::Arrow { style, .. } => {
                style.line.validate()?;
                if !range(style.head_length, 0., 256.) || !range(style.head_width, 0., 256.) {
                    return Err(crate::RuleKind::AnnotationArrowHead);
                }
                Ok(())
            }
            AnnotationKind::Rect { style, .. } | AnnotationKind::Ellipse { style, .. } => {
                style.validate()
            }
            AnnotationKind::Polygon { vertices, style } => {
                if vertices.len() < 3 {
                    return Err(crate::RuleKind::AnnotationPolygon);
                }
                style.validate()
            }
            AnnotationKind::Image { image, .. } => validate_image(image),
            AnnotationKind::Table(table) => table.validate(),
        }
    }

    /// Multiply every pixel-based dimension by `s`; anchors and values are
    /// untouched. Used by `Config::scale_in_place` for high-DPI export.
    pub fn scale_in_place(&mut self, s: f32) {
        match &mut self.kind {
            AnnotationKind::ReferenceLine { style, label, .. } => {
                style.width *= s;
                if let Some(label) = label {
                    scale_rich_text(label, s);
                }
            }
            AnnotationKind::Span { .. } | AnnotationKind::Image { .. } => {}
            AnnotationKind::Text {
                text, box_style, ..
            } => {
                scale_rich_text(text, s);
                if let Some(b) = box_style {
                    b.border_width *= s;
                    b.padding *= s;
                }
            }
            AnnotationKind::Arrow { style, text, .. } => {
                style.line.width *= s;
                style.head_length *= s;
                style.head_width *= s;
                if let Some(text) = text {
                    scale_rich_text(text, s);
                }
            }
            AnnotationKind::Rect { style, .. }
            | AnnotationKind::Ellipse { style, .. }
            | AnnotationKind::Polygon { style, .. } => {
                style.border.width *= s;
                if let Some(pattern) = &mut style.pattern {
                    pattern.spacing *= s;
                    pattern.line_width *= s;
                }
            }
            AnnotationKind::Table(table) => {
                table.offset *= s;
                table.style.font_size *= s;
                table.style.line_gap *= s;
                if let Some(title) = &mut table.title {
                    scale_rich_text(title, s);
                }
            }
        }
    }

    /// The same item with every anchor expressed as `kind`, each kept at
    /// the screen position it has in `space` ([`Anchor::converted`]): a text
    /// box's anchor, an arrow's and a box shape's two ends, a polygon's
    /// vertices. A reference line or a span has no anchor and is returned
    /// unchanged. `None` when an anchor cannot be placed in `space` (a data
    /// anchor on a chart without value axes, a non-finite coordinate, a
    /// non-positive value on a logarithmic axis) or has no position in
    /// `kind` there. A ratio anchor is an `f32` fraction, so a round trip
    /// through it keeps the pixel, not every digit of a data value.
    pub fn converted_anchors(
        &self,
        space: &dyn AnnotationSpace,
        kind: AnchorKind,
    ) -> Option<Annotation> {
        let mut item = self.clone();
        let convert = |anchor: &mut Anchor| -> Option<()> {
            *anchor = anchor.converted(space, kind)?;
            Some(())
        };
        match &mut item.kind {
            AnnotationKind::ReferenceLine { .. }
            | AnnotationKind::Span { .. }
            | AnnotationKind::Table(_) => {}
            AnnotationKind::Text { anchor, .. } => convert(anchor)?,
            AnnotationKind::Arrow { from, to, .. }
            | AnnotationKind::Rect { from, to, .. }
            | AnnotationKind::Ellipse { from, to, .. }
            | AnnotationKind::Image { from, to, .. } => {
                convert(from)?;
                convert(to)?;
            }
            AnnotationKind::Polygon { vertices, .. } => {
                for vertex in vertices.iter_mut() {
                    convert(vertex)?;
                }
            }
        }
        Some(item)
    }
}

impl TableAnnotation {
    /// [`AnnotationKind::Table`]'s rule: a side on its axis, finite sizes
    /// in range, one cell per position and single-line strings of at most
    /// 160 characters. The counts of positions and lines are not limited
    /// (rule 10); a non-finite position is accepted and its cells are not
    /// drawn, as a non-finite anchor's item is not.
    fn validate(&self) -> Result<(), crate::RuleKind> {
        use crate::layer::DockSide;
        let reject = Err(crate::RuleKind::AnnotationTable);
        let side_fits = match self.axis {
            AnnotationAxis::X => matches!(self.side, DockSide::Bottom | DockSide::Top),
            AnnotationAxis::Y => matches!(self.side, DockSide::Left | DockSide::Right),
        };
        let style = &self.style;
        if !side_fits
            || !range(self.offset, 0., 4096.)
            || !range(style.font_size, 6., 160.)
            || !range(style.line_gap, 0., 1024.)
            || validate_color(style.color).is_err()
            || !single_line_within(&style.font, 160)
        {
            return reject;
        }
        for line in &self.lines {
            if line.cells.len() != self.positions.len()
                || !single_line_within(&line.label, 160)
                || !line.cells.iter().all(|cell| single_line_within(cell, 160))
            {
                return reject;
            }
        }
        Ok(())
    }
}

/// Whether `text` is one line of at most `max` characters with no control
/// characters.
fn single_line_within(text: &str, max: usize) -> bool {
    text.chars().count() <= max && !text.chars().any(char::is_control)
}

impl ShapeStyle {
    fn validate(&self) -> Result<(), crate::RuleKind> {
        self.border.validate()?;
        if self.pattern.as_ref().is_some_and(|p| !p.is_valid()) {
            return Err(crate::RuleKind::AnnotationPattern);
        }
        match self.fill {
            Some(fill) => validate_color(fill),
            None => Ok(()),
        }
    }
}

fn scale_rich_text(text: &mut RichText, s: f32) {
    text.font_size *= s;
    for segment in &mut text.segments {
        if let Some(size) = &mut segment.font_size {
            *size *= s;
        }
    }
}

fn range(v: f32, lo: f32, hi: f32) -> bool {
    v.is_finite() && (lo..=hi).contains(&v)
}

/// [`AnnotationKind::Image`]'s rule: the bytes start as a PNG file does,
/// and the build draws images. The picture's size is not limited here
/// (rule 10); the renderer refuses one the device cannot hold.
fn validate_image(png: &[u8]) -> Result<(), crate::RuleKind> {
    if cfg!(not(feature = "annotation-image")) {
        return Err(crate::RuleKind::FeatureDisabled {
            feature: "annotation-image".into(),
        });
    }
    if !png.starts_with(PNG_SIGNATURE) {
        return Err(crate::RuleKind::AnnotationImage);
    }
    Ok(())
}

/// The eight bytes every PNG file starts with.
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// An image annotation's PNG bytes as a standard base64 string (RFC 4648,
/// padded), the form a JSON document carries them in (#830).
#[cfg(feature = "serde")]
mod png_base64 {
    use std::sync::Arc;

    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    pub(super) fn serialize<S: serde::Serializer>(
        bytes: &Arc<[u8]>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
        for chunk in bytes.chunks(3) {
            let b = [
                chunk[0],
                chunk.get(1).copied().unwrap_or(0),
                chunk.get(2).copied().unwrap_or(0),
            ];
            let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
            for k in 0..4 {
                if k <= chunk.len() {
                    out.push(ALPHABET[((n >> (18 - 6 * k)) & 63) as usize] as char);
                } else {
                    out.push('=');
                }
            }
        }
        serializer.serialize_str(&out)
    }

    pub(super) fn deserialize<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Arc<[u8]>, D::Error> {
        let text = <std::borrow::Cow<'de, str> as serde::Deserialize>::deserialize(deserializer)?;
        decode(&text)
            .map(Arc::from)
            .ok_or_else(|| serde::de::Error::custom("an image must be a base64 PNG file"))
    }

    /// The bytes of a padded base64 string, `None` for a malformed one.
    pub(super) fn decode(text: &str) -> Option<Vec<u8>> {
        let text = text.as_bytes();
        if text.len() % 4 != 0 {
            return None;
        }
        let value = |c: u8| -> Option<u32> {
            Some(match c {
                b'A'..=b'Z' => c - b'A',
                b'a'..=b'z' => c - b'a' + 26,
                b'0'..=b'9' => c - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => return None,
            } as u32)
        };
        let mut out = Vec::with_capacity(text.len() / 4 * 3);
        let quads = text.len() / 4;
        for (i, quad) in text.chunks(4).enumerate() {
            let pad = quad.iter().rev().take_while(|&&c| c == b'=').count();
            if pad > 2 || (pad > 0 && i + 1 != quads) {
                return None;
            }
            let mut n = 0u32;
            for &c in &quad[..4 - pad] {
                n = (n << 6) | value(c)?;
            }
            n <<= 6 * pad as u32;
            let bytes = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
            out.extend_from_slice(&bytes[..3 - pad]);
        }
        Some(out)
    }

    #[cfg(test)]
    #[test]
    fn base64_reads_and_writes_the_rfc_vectors() {
        for (bytes, text) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            let json = serde_json::to_string(&Wrap(Arc::from(bytes.as_bytes()))).unwrap();
            assert_eq!(json, format!("\"{text}\""));
            assert_eq!(decode(text).as_deref(), Some(bytes.as_bytes()));
        }
        for bad in ["Zg=", "Z===", "Zg==Zg==", "Zm9*"] {
            assert_eq!(decode(bad), None, "{bad}");
        }
    }

    #[cfg(test)]
    #[derive(serde::Serialize)]
    struct Wrap(#[serde(serialize_with = "serialize")] Arc<[u8]>);
}

fn validate_color(c: Color) -> Result<(), crate::RuleKind> {
    if [c.r, c.g, c.b, c.a].into_iter().all(|v| range(v, 0., 1.)) {
        Ok(())
    } else {
        Err(crate::RuleKind::AnnotationColor)
    }
}

impl AnnotationLineStyle {
    fn validate(&self) -> Result<(), crate::RuleKind> {
        validate_color(self.color)?;
        if !range(self.width, 0., 64.) {
            return Err(crate::RuleKind::AnnotationLineWidth);
        }
        Ok(())
    }
}

/// The rich text limits of [`RichText::within_limits`], shared with chart
/// titles.
fn validate_rich_text(t: &RichText) -> Result<(), crate::RuleKind> {
    t.validate_math()
        .map_err(|error| crate::RuleKind::InvalidMath { error })?;
    if !t.within_limits() {
        return Err(crate::RuleKind::AnnotationText);
    }
    Ok(())
}

impl AnnotationLayer {
    /// Reject malformed styles and texts. Non-finite values and anchors are
    /// accepted: the renderer reports them as warnings and skips the item,
    /// so a document keeps serializing while a host edits it.
    ///
    /// Sizes are checked on paper, in the document's own pixels: a display
    /// or export scale applies after this check, so a 9 px text drawn at
    /// 0.3x is not refused (#799).
    pub fn validate(&self) -> Result<(), crate::ConfigError> {
        self.validate_rule()
            .map_err(|kind| crate::ConfigError::chart("annotations", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        if self.items.len() > MAX_ANNOTATIONS {
            return Err(crate::RuleKind::AnnotationCount);
        }
        self.items.iter().try_for_each(Annotation::validate_rule)
    }

    /// Multiply every pixel-based dimension of every item by `s`.
    pub fn scale_in_place(&mut self, s: f32) {
        for item in &mut self.items {
            item.scale_in_place(s);
        }
    }

    /// The index named by a decoration selection, when it is an annotation.
    pub fn selected_index(selected: Option<&DecorationId>) -> Option<usize> {
        match selected {
            Some(DecorationId::Annotation(index)) => Some(*index),
            _ => None,
        }
    }
}

// Anchor space.

/// How one document axis maps values to a fraction of the plot area.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum AxisMap {
    /// A linear value axis over `min..max`.
    Linear { min: f64, max: f64 },
    /// A logarithmic value axis over `min..max` (both positive). Non-positive
    /// values have no position, as on line and scatter series.
    Log { min: f64, max: f64 },
    /// A probability axis over `min..max` (both in `(0, 1)`, #209), placed at
    /// `F⁻¹(p)` of `scale`. Values outside `(0, 1)` have no position.
    Probability {
        scale: crate::config::ProbabilityScale,
        min: f64,
        max: f64,
    },
    /// A Web Mercator axis over `min..max`, latitudes in degrees (#699),
    /// placed at `atanh(sin φ)`. Values at or past a pole have no position.
    Mercator { min: f64, max: f64 },
    /// The category axis of a bar or box chart: category `i` is centred at
    /// coordinate `i`, so `-0.5..0.5` is the first category's slot.
    Index { count: usize },
    /// No value axis (pie, donut, radar and polar charts): data anchors,
    /// reference lines and spans have no position, so only ratio anchors can
    /// be placed.
    None,
}

/// One axis of a [`PixelSpace`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisSpace {
    pub map: AxisMap,
    /// Whether the axis runs against the screen convention: for `X` from
    /// right to left, for `Y` from top to bottom. A horizontal bar chart's
    /// category axis is inverted because its first category is at the top.
    pub inverted: bool,
    /// The axis' cut ranges (#200), applied to a linear or logarithmic map:
    /// a value inside a cut has no position and a fraction inside a gap no
    /// value. [`BreakMap::IDENTITY`] on an unbroken axis.
    pub breaks: BreakMap,
}

impl AxisSpace {
    pub const NONE: Self = Self {
        map: AxisMap::None,
        inverted: false,
        breaks: BreakMap::IDENTITY,
    };

    /// Where `value` falls along the axis, as a fraction measured from the
    /// axis' visual start (left or bottom). Not clamped.
    pub fn fraction(&self, value: f64) -> Option<f64> {
        let t = self.raw_t(value)?;
        if self
            .breaks
            .knots()
            .iter()
            .any(|knot| t > knot.from && t < knot.to)
        {
            return None;
        }
        self.drawn(t)
    }

    /// [`Self::fraction`] through the gaps of a broken axis (#200): a value
    /// inside a cut lands inside its gap, where the cut is mapped linearly.
    /// For a span, whose drawn parts are then clipped to the pieces.
    pub fn fraction_across_gaps(&self, value: f64) -> Option<f64> {
        self.drawn(self.raw_t(value)?)
    }

    /// Raw `t` along the axis' unbroken map, before the break remap.
    fn raw_t(&self, value: f64) -> Option<f64> {
        if !value.is_finite() {
            return None;
        }
        let t = match self.map {
            AxisMap::Linear { min, max } => span_fraction(value, min, max, &AxisScale::Linear)?,
            AxisMap::Log { min, max } => span_fraction(value, min, max, &AxisScale::Logarithmic)?,
            AxisMap::Probability { scale, min, max } => {
                span_fraction(value, min, max, &AxisScale::Probability(scale))?
            }
            AxisMap::Mercator { min, max } => {
                span_fraction(value, min, max, &AxisScale::WebMercator)?
            }
            AxisMap::Index { count } => {
                if count == 0 {
                    return None;
                }
                (value + 0.5) / count as f64
            }
            AxisMap::None => return None,
        };
        Some(t)
    }

    /// The visual fraction raw `t` is drawn at.
    fn drawn(&self, t: f64) -> Option<f64> {
        let t = self.breaks.remap(t);
        Some(if self.inverted { 1.0 - t } else { t })
    }

    /// The axis' pieces as visual fractions in ascending order: the whole
    /// axis when it is unbroken (#200).
    fn visual_pieces(&self) -> ([(f64, f64); crate::config::MAX_AXIS_BREAKS + 1], usize) {
        let mut out = [(0.0, 1.0); crate::config::MAX_AXIS_BREAKS + 1];
        let mut count = 0;
        for ((a, b), slot) in self.breaks.pieces().zip(out.iter_mut()) {
            *slot = if self.inverted {
                (1.0 - b, 1.0 - a)
            } else {
                (a, b)
            };
            count += 1;
        }
        out[..count].sort_by(|p, q| p.0.total_cmp(&q.0));
        (out, count.max(1))
    }

    /// The value at `fraction` of the axis, the inverse of [`Self::fraction`].
    pub fn value(&self, fraction: f64) -> Option<f64> {
        if !fraction.is_finite() {
            return None;
        }
        let t = if self.inverted {
            1.0 - fraction
        } else {
            fraction
        };
        let t = self.breaks.unmap(t)?;
        let v = match self.map {
            AxisMap::Linear { min, max } => min + t * (max - min),
            AxisMap::Log { min, max } => {
                if min <= 0.0 || max <= 0.0 {
                    return None;
                }
                10f64.powf(min.log10() + t * (max.log10() - min.log10()))
            }
            AxisMap::Probability { scale, min, max } => {
                let scale = AxisScale::Probability(scale);
                let (low, high) = (scale.forward(min)?, scale.forward(max)?);
                scale.inverse(low + t * (high - low))?
            }
            AxisMap::Mercator { min, max } => {
                let scale = AxisScale::WebMercator;
                let (low, high) = (scale.forward(min)?, scale.forward(max)?);
                scale.inverse(low + t * (high - low))?
            }
            AxisMap::Index { count } => {
                if count == 0 {
                    return None;
                }
                t * count as f64 - 0.5
            }
            AxisMap::None => return None,
        };
        v.is_finite().then_some(v)
    }

    pub fn has_values(&self) -> bool {
        !matches!(self.map, AxisMap::None)
    }
}

/// The anchor ↔ pixel conversion of one chart frame: the only thing the
/// annotation layer needs from a chart family. Pixels are logical,
/// chart-local for the radial chart and in the chart area's frame for
/// Cartesian charts, so hit maps and drag deltas use the same units as the
/// rest of the interaction contracts.
pub trait AnnotationSpace {
    /// The data area; reference lines and spans are clipped to it and ratio
    /// anchors are fractions of it.
    fn plot_rect(&self) -> RectF;
    /// The area the layer draws in; text boxes and arrows may sit anywhere
    /// in it. On a Cartesian chart it is the document area, the union of the
    /// chart area and every subplot's (#418); elsewhere the chart panel.
    fn panel_rect(&self) -> RectF;
    /// Whether the `X` and `Y` axes carry values (data anchors are placeable).
    fn value_axes(&self) -> [bool; 2];
    /// Where `value` on `axis` falls, as a screen coordinate along that axis.
    fn value_to_px(&self, axis: AnnotationAxis, value: f64) -> Option<f32>;
    /// The value on `axis` at screen coordinate `px`.
    fn px_to_value(&self, axis: AnnotationAxis, px: f32) -> Option<f64>;
    fn anchor_to_px(&self, anchor: &Anchor) -> Option<[f32; 2]>;
    fn px_to_anchor(&self, px: [f32; 2], kind: AnchorKind) -> Option<Anchor>;
}

/// The concrete [`AnnotationSpace`] every renderer family produces from its
/// layout; small enough to be copied into each hit-map element so drags can
/// convert deltas without the renderer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PixelSpace {
    /// Where text boxes and arrows may sit ([`AnnotationSpace::panel_rect`]).
    pub panel: RectF,
    pub plot: RectF,
    pub x: AxisSpace,
    pub y: AxisSpace,
}

impl PixelSpace {
    fn axis(&self, axis: AnnotationAxis) -> &AxisSpace {
        match axis {
            AnnotationAxis::X => &self.x,
            AnnotationAxis::Y => &self.y,
        }
    }

    fn fraction_to_px(&self, axis: AnnotationAxis, t: f64) -> f32 {
        match axis {
            AnnotationAxis::X => self.plot.x + t as f32 * self.plot.width,
            AnnotationAxis::Y => self.plot.y + self.plot.height - t as f32 * self.plot.height,
        }
    }

    /// Whether either axis is broken (#200).
    fn is_broken(&self) -> bool {
        self.x.breaks.is_broken() || self.y.breaks.is_broken()
    }

    /// Each piece of the plot a broken axis leaves (#200), in pixels: the
    /// bands of `x` across times the bands of `y` down.
    fn each_piece_rect(&self, mut each: impl FnMut(RectF)) {
        let (xs, nx) = self.x.visual_pieces();
        let (ys, ny) = self.y.visual_pieces();
        for &(x0, x1) in &xs[..nx] {
            for &(y0, y1) in &ys[..ny] {
                let (left, right) = (
                    self.fraction_to_px(AnnotationAxis::X, x0),
                    self.fraction_to_px(AnnotationAxis::X, x1),
                );
                let (bottom, top) = (
                    self.fraction_to_px(AnnotationAxis::Y, y0),
                    self.fraction_to_px(AnnotationAxis::Y, y1),
                );
                each(RectF {
                    x: left,
                    y: top,
                    width: right - left,
                    height: bottom - top,
                });
            }
        }
    }

    fn px_to_fraction(&self, axis: AnnotationAxis, px: f32) -> Option<f64> {
        if !px.is_finite() {
            return None;
        }
        Some(match axis {
            AnnotationAxis::X => {
                if self.plot.width <= 0.0 {
                    return None;
                }
                f64::from((px - self.plot.x) / self.plot.width)
            }
            AnnotationAxis::Y => {
                if self.plot.height <= 0.0 {
                    return None;
                }
                f64::from((self.plot.y + self.plot.height - px) / self.plot.height)
            }
        })
    }

    /// Where `value` falls along `axis`, as a fraction of the plot measured
    /// from the left or bottom edge; `None` when it has no position.
    pub fn fraction(&self, axis: AnnotationAxis, value: f64) -> Option<f64> {
        self.axis(axis).fraction(value)
    }
}

impl AnnotationSpace for PixelSpace {
    fn plot_rect(&self) -> RectF {
        self.plot
    }

    fn panel_rect(&self) -> RectF {
        self.panel
    }

    fn value_axes(&self) -> [bool; 2] {
        [self.x.has_values(), self.y.has_values()]
    }

    fn value_to_px(&self, axis: AnnotationAxis, value: f64) -> Option<f32> {
        let t = self.axis(axis).fraction(value)?;
        let px = self.fraction_to_px(axis, t);
        px.is_finite().then_some(px)
    }

    fn px_to_value(&self, axis: AnnotationAxis, px: f32) -> Option<f64> {
        self.axis(axis).value(self.px_to_fraction(axis, px)?)
    }

    fn anchor_to_px(&self, anchor: &Anchor) -> Option<[f32; 2]> {
        let px = match *anchor {
            Anchor::Data { x, y } => [
                self.value_to_px(AnnotationAxis::X, x)?,
                self.value_to_px(AnnotationAxis::Y, y)?,
            ],
            Anchor::Ratio { x, y } => [
                self.plot.x + x * self.plot.width,
                self.plot.y + y * self.plot.height,
            ],
        };
        px.iter().all(|v| v.is_finite()).then_some(px)
    }

    fn px_to_anchor(&self, px: [f32; 2], kind: AnchorKind) -> Option<Anchor> {
        if px.iter().any(|v| !v.is_finite()) {
            return None;
        }
        Some(match kind {
            AnchorKind::Data => Anchor::Data {
                x: self.px_to_value(AnnotationAxis::X, px[0])?,
                y: self.px_to_value(AnnotationAxis::Y, px[1])?,
            },
            AnchorKind::Ratio => {
                if self.plot.width <= 0.0 || self.plot.height <= 0.0 {
                    return None;
                }
                Anchor::Ratio {
                    x: (px[0] - self.plot.x) / self.plot.width,
                    y: (px[1] - self.plot.y) / self.plot.height,
                }
            }
        })
    }
}

// Interaction.

/// The part of an annotation a handle drags. `Start` and `End` are a span's
/// edges in screen order (left/top and right/bottom), whichever of `from`
/// and `to` currently sits there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AnnotationHandle {
    /// A span's edge at the smaller screen coordinate.
    Start,
    /// A span's edge at the larger screen coordinate.
    End,
    /// A reference line's value.
    Value,
    /// An arrow's `from` endpoint.
    From,
    /// An arrow's `to` endpoint.
    To,
    /// A rectangle's or an ellipse's box edge or corner, by its compass
    /// handle: `W` / `E` the side at the smaller / larger screen x, `N` /
    /// `S` the same in y, a corner both.
    Box(ResizeHandle),
    /// One vertex of a polygon, by its index.
    Vertex(usize),
}

/// The renderer-measured text block of an annotation item, in logical
/// pixels: its size including box padding, the first line's ascent, the
/// padding and the font size the label gaps are relative to. The renderer
/// measures once when it registers the element, so hit bounds and the raster
/// use the same metrics.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeasuredText {
    /// `[width, height]` of the block, padding included.
    pub size: [f32; 2],
    /// The first line's rise above its baseline.
    pub ascent: f32,
    /// The box padding on every side (zero without a box).
    pub padding: f32,
    /// The text's font size: the em the label gaps are measured in.
    pub em: f32,
}

impl MeasuredText {
    /// Every field, for the renderer and the web crate that build this
    /// result; hosts read it. Not a host API (#551).
    #[doc(hidden)]
    #[allow(clippy::too_many_arguments)]
    pub fn new(size: [f32; 2], ascent: f32, padding: f32, em: f32) -> Self {
        Self {
            size,
            ascent,
            padding,
            em,
        }
    }
}

impl MeasuredText {
    /// The text extents without the padding.
    fn extents(&self) -> TextExtents {
        TextExtents {
            width: (self.size[0] - self.padding * 2.0).max(0.0),
            ascent: self.ascent,
            descent: (self.size[1] - self.padding * 2.0 - self.ascent).max(0.0),
        }
    }
}

/// A registered annotation: the item index, the frame's anchor space and the
/// renderer-measured text block of the item ([`MeasuredText`]), so hit
/// bounds use the same metrics as the raster at every output scale.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq)]
pub struct AnnotationElement {
    pub index: usize,
    pub space: PixelSpace,
    /// The measured text block, `None` without text.
    pub text: Option<MeasuredText>,
    /// Set on the nudge-path copies a handle drag produces; `None` moves the
    /// whole item.
    pub handle: Option<AnnotationHandle>,
    /// A table's measured cells ([`AnnotationKind::Table`]), `None` for
    /// every other kind.
    pub table: Option<TableMetrics>,
}

impl AnnotationElement {
    /// Every field, for the renderer and the web crate that build this
    /// result; hosts read it. Not a host API (#551).
    #[doc(hidden)]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        index: usize,
        space: PixelSpace,
        text: Option<MeasuredText>,
        handle: Option<AnnotationHandle>,
    ) -> Self {
        Self {
            index,
            space,
            text,
            handle,
            table: None,
        }
    }

    /// Sets [`Self::table`]: a table item's measured cells. Not a host API
    /// (#551).
    #[doc(hidden)]
    pub fn with_table(mut self, table: Option<TableMetrics>) -> Self {
        self.table = table;
        self
    }
}

/// Gap between an arrow's shaft and its label, in em of the label's font.
pub(crate) const ARROW_LABEL_GAP_EM: f32 = 0.5;
/// Inset of a reference-line label from the plot edge and the line, in em
/// of the label's font.
pub(crate) const LINE_LABEL_INSET_EM: f32 = 1.0 / 3.0;

/// Screen-space geometry of one item under a layer state, shared by the
/// hit bounds and the raster so they cannot disagree.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum AnnotationGeometry {
    /// A reference line from `a` to `b` (axis-aligned, clipped to the plot).
    Line { a: [f32; 2], b: [f32; 2] },
    /// A span's filled rectangle, clipped to the plot.
    Span(RectF),
    /// A text block's rectangle (padded when boxed).
    Text(RectF),
    /// An arrow's endpoints.
    Arrow { from: [f32; 2], to: [f32; 2] },
    /// A shape's closed polygon, clipped to the plot: a rectangle's four
    /// corners, an ellipse's chords, a polygon's vertices, in drawing
    /// order (one list per rasterized shape).
    Polygon(Vec<[f32; 2]>),
    /// A table's block ([`table_geometry`]).
    Table(RectF),
    /// An image's whole rectangle between its anchors and the rectangle it
    /// is clipped to (the plot area); only their overlap is drawn.
    Image { rect: RectF, clip: RectF },
}

impl AnnotationGeometry {
    /// One value of every variant, in declaration order, with placeholder
    /// payloads: the list the renderer's tests drive through each `match`
    /// that takes a wildcard arm outside this crate. Not a host API (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[
        Self::Line {
            a: [0.0; 2],
            b: [0.0; 2],
        },
        Self::Span(crate::layout::RectF {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
        }),
        Self::Text(crate::layout::RectF {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
        }),
        Self::Arrow {
            from: [0.0; 2],
            to: [0.0; 2],
        },
        Self::Polygon(Vec::new()),
        Self::Table(crate::layout::RectF {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
        }),
        Self::Image {
            rect: crate::layout::RectF {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
            },
            clip: crate::layout::RectF {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
            },
        },
    ];
}

/// [`AnnotationGeometry::ALL`] lists every variant once, in declaration order. A new
/// variant fails to compile here until it is added to `ALL` and given the
/// next position, and `ARMS` counts the arms (#551).
#[cfg(test)]
#[test]
fn annotation_geometry_all_lists_every_variant() {
    const ARMS: usize = 7;
    let position = |value: &AnnotationGeometry| match value {
        AnnotationGeometry::Line { .. } => 0,
        AnnotationGeometry::Span(_) => 1,
        AnnotationGeometry::Text(_) => 2,
        AnnotationGeometry::Arrow { .. } => 3,
        AnnotationGeometry::Polygon(_) => 4,
        AnnotationGeometry::Table(_) => 5,
        AnnotationGeometry::Image { .. } => 6,
    };
    let positions: Vec<usize> = AnnotationGeometry::ALL.iter().map(position).collect();
    assert_eq!(positions, (0..ARMS).collect::<Vec<_>>());
}

impl AnnotationElement {
    pub fn id(&self) -> DecorationId {
        DecorationId::Annotation(self.index)
    }

    fn with_handle(&self, handle: AnnotationHandle) -> Self {
        Self {
            handle: Some(handle),
            ..self.clone()
        }
    }

    /// `[width, height]` of the text block, `None` without text.
    pub fn text_size(&self) -> Option<[f32; 2]> {
        self.text.map(|t| t.size)
    }

    /// Where the item of `cfg` at this element's index is drawn, or `None`
    /// when it is hidden, absent, outside the plot or unplaceable.
    pub fn geometry(&self, cfg: &AnnotationLayer) -> Option<AnnotationGeometry> {
        let item = cfg.items.get(self.index)?;
        if !item.visible {
            return None;
        }
        if let AnnotationKind::Table(table) = &item.kind {
            return table_geometry(table, &self.space, self.table.as_ref()?);
        }
        geometry(&item.kind, &self.space, self.text_size())
    }

    /// The parts of this item that are its own, not its label: the union of
    /// everything but the text of a line or an arrow. An item that paints
    /// only its label keeps the label's box.
    fn own_extent(&self, cfg: &AnnotationLayer) -> Option<RectF> {
        let mut own: Option<RectF> = None;
        let mut all: Option<RectF> = None;
        let text_only = matches!(
            cfg.items.get(self.index).map(|item| &item.kind),
            Some(AnnotationKind::Text { .. } | AnnotationKind::Table(_))
        );
        AnnotationElement::emit(
            self,
            cfg,
            &mut Parts(&mut |part| {
                let r = part.extent();
                all = Some(all.map_or(r, |u| union(u, r)));
                if text_only || !matches!(part, DrawnPart::Text(_)) {
                    own = Some(own.map_or(r, |u| union(u, r)));
                }
            }),
        );
        own.or(all)
    }

    /// The handles this item exposes, as compass names on its selection box
    /// and the part each one drags, with the square's centre.
    fn handles(
        &self,
        cfg: &AnnotationLayer,
        mut each: impl FnMut(ResizeHandle, AnnotationHandle, [f32; 2]),
    ) {
        let Some(geometry) = self.geometry(cfg) else {
            return;
        };
        // The handles sit on the selection box around the item's own
        // shapes, not on its label.
        let Some(rect) = self.own_extent(cfg).map(|r| r.expanded(SELECTION_PADDING)) else {
            return;
        };
        let (x0, y0) = (rect.x, rect.y);
        let (x1, y1) = (rect.x + rect.width, rect.y + rect.height);
        let (cx, cy) = (rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
        match geometry {
            AnnotationGeometry::Line { a, b } => {
                if a[0] == b[0] {
                    each(ResizeHandle::W, AnnotationHandle::Value, [x0, cy]);
                    each(ResizeHandle::E, AnnotationHandle::Value, [x1, cy]);
                } else {
                    each(ResizeHandle::N, AnnotationHandle::Value, [cx, y0]);
                    each(ResizeHandle::S, AnnotationHandle::Value, [cx, y1]);
                }
            }
            AnnotationGeometry::Span(_) => {
                let Some(Annotation {
                    kind: AnnotationKind::Span { axis, .. },
                    ..
                }) = cfg.items.get(self.index)
                else {
                    return;
                };
                match axis {
                    AnnotationAxis::X => {
                        each(ResizeHandle::W, AnnotationHandle::Start, [x0, cy]);
                        each(ResizeHandle::E, AnnotationHandle::End, [x1, cy]);
                    }
                    AnnotationAxis::Y => {
                        each(ResizeHandle::N, AnnotationHandle::Start, [cx, y0]);
                        each(ResizeHandle::S, AnnotationHandle::End, [cx, y1]);
                    }
                }
            }
            AnnotationGeometry::Text(_) | AnnotationGeometry::Table(_) => {}
            AnnotationGeometry::Arrow { from, to } => {
                let (from_name, to_name) = arrow_handle_names(from, to);
                each(from_name, AnnotationHandle::From, from);
                each(to_name, AnnotationHandle::To, to);
            }
            AnnotationGeometry::Polygon(_) | AnnotationGeometry::Image { .. } => {
                match cfg.items.get(self.index).map(|item| &item.kind) {
                    // A box shape or an image takes the eight compass
                    // handles of its selection box.
                    Some(
                        AnnotationKind::Rect { .. }
                        | AnnotationKind::Ellipse { .. }
                        | AnnotationKind::Image { .. },
                    ) => {
                        use ResizeHandle::*;
                        for (name, centre) in [
                            (NW, [x0, y0]),
                            (N, [cx, y0]),
                            (NE, [x1, y0]),
                            (E, [x1, cy]),
                            (SE, [x1, y1]),
                            (S, [cx, y1]),
                            (SW, [x0, y1]),
                            (W, [x0, cy]),
                        ] {
                            each(name, AnnotationHandle::Box(name), centre);
                        }
                    }
                    // A polygon's handles are its vertices; the compass
                    // name is a placeholder the square ignores
                    // (`hit_resize_handle` never answers one).
                    Some(AnnotationKind::Polygon { vertices, .. }) => {
                        for (i, v) in vertices.iter().enumerate() {
                            if let Some(p) = self.space.anchor_to_px(v) {
                                each(ResizeHandle::NW, AnnotationHandle::Vertex(i), p);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// The polygon vertex whose handle square covers `(x, y)`, for a
    /// polygon item.
    pub fn hit_vertex(&self, cfg: &AnnotationLayer, x: f32, y: f32) -> Option<usize> {
        let mut hit = None;
        self.handles(cfg, |_, part, centre| {
            if let AnnotationHandle::Vertex(i) = part
                && handle_square(centre).contains(x, y)
            {
                hit = Some(i);
            }
        });
        hit
    }

    /// Place every part the raster paints for this item into `sink`: the
    /// one placement its bounds, hit test, selection box and pixels share.
    /// A hidden, absent or unplaceable item places nothing.
    pub fn emit(&self, cfg: &AnnotationLayer, sink: &mut dyn Sink) -> bool {
        let (Some(item), Some(geometry)) = (cfg.items.get(self.index), self.geometry(cfg)) else {
            return true;
        };
        if let (AnnotationKind::Table(table), AnnotationGeometry::Table(block), Some(metrics)) =
            (&item.kind, &geometry, &self.table)
        {
            emit_table(table, *block, &self.space, metrics, sink);
            return true;
        }
        // A span or reference line across a broken axis' gap is drawn per
        // piece and never inside a gap, like the data (#200); a line's
        // label once, on its first part.
        if self.space.is_broken()
            && matches!(
                geometry,
                AnnotationGeometry::Span(_) | AnnotationGeometry::Line { .. }
            )
        {
            let mut text = self.text.as_ref();
            self.space.each_piece_rect(|piece| {
                if let Some(part) = clip_to_piece(&geometry, &piece) {
                    emit_annotation(&item.kind, &part, text.take(), sink);
                }
            });
            return true;
        }
        emit_annotation(&item.kind, &geometry, self.text.as_ref(), sink);
        true
    }
}

/// The part of a span's rectangle or an axis-aligned reference line inside
/// `piece`, or `None` when nothing of it is (#200).
fn clip_to_piece(geometry: &AnnotationGeometry, piece: &RectF) -> Option<AnnotationGeometry> {
    let (px0, px1) = (piece.x, piece.x + piece.width);
    let (py0, py1) = (piece.y, piece.y + piece.height);
    match geometry {
        AnnotationGeometry::Span(rect) => {
            let x0 = rect.x.max(px0);
            let x1 = (rect.x + rect.width).min(px1);
            let y0 = rect.y.max(py0);
            let y1 = (rect.y + rect.height).min(py1);
            (x1 > x0 && y1 > y0).then_some(AnnotationGeometry::Span(RectF {
                x: x0,
                y: y0,
                width: x1 - x0,
                height: y1 - y0,
            }))
        }
        AnnotationGeometry::Line { a, b } if a[1] == b[1] => {
            let (x0, x1) = (a[0].min(b[0]).max(px0), a[0].max(b[0]).min(px1));
            (x1 > x0 && a[1] >= py0 && a[1] <= py1).then_some(AnnotationGeometry::Line {
                a: [x0, a[1]],
                b: [x1, a[1]],
            })
        }
        AnnotationGeometry::Line { a, b } => {
            let (y0, y1) = (a[1].min(b[1]).max(py0), a[1].max(b[1]).min(py1));
            (y1 > y0 && a[0] >= px0 && a[0] <= px1).then_some(AnnotationGeometry::Line {
                a: [a[0], y0],
                b: [a[0], y1],
            })
        }
        _ => Some(geometry.clone()),
    }
}

/// Compass names for an arrow's endpoints: the endpoint further left is
/// `W` and the other `E`; for a vertical arrow the upper one is `N`.
fn arrow_handle_names(from: [f32; 2], to: [f32; 2]) -> (ResizeHandle, ResizeHandle) {
    if from[0] < to[0] {
        (ResizeHandle::W, ResizeHandle::E)
    } else if from[0] > to[0] {
        (ResizeHandle::E, ResizeHandle::W)
    } else if from[1] <= to[1] {
        (ResizeHandle::N, ResizeHandle::S)
    } else {
        (ResizeHandle::S, ResizeHandle::N)
    }
}

fn handle_square(center: [f32; 2]) -> RectF {
    RectF {
        x: center[0] - HANDLE_SIZE * 0.5,
        y: center[1] - HANDLE_SIZE * 0.5,
        width: HANDLE_SIZE,
        height: HANDLE_SIZE,
    }
}

/// The label of a reference line: inset by `inset` from the line's top
/// (vertical) or left (horizontal) end, on the line's right or upper side.
pub(crate) fn line_label_rect(a: [f32; 2], b: [f32; 2], size: [f32; 2], inset: f32) -> RectF {
    if a[0] == b[0] {
        RectF {
            x: a[0] + inset,
            y: a[1].min(b[1]) + inset,
            width: size[0],
            height: size[1],
        }
    } else {
        RectF {
            x: a[0].min(b[0]) + inset,
            y: a[1] - inset - size[1],
            width: size[0],
            height: size[1],
        }
    }
}

/// The label of an arrow: centred on the shaft's midpoint, pushed off the
/// shaft towards the top of the screen by `gap`.
pub(crate) fn arrow_label_rect(from: [f32; 2], to: [f32; 2], size: [f32; 2], gap: f32) -> RectF {
    let mid = [(from[0] + to[0]) * 0.5, (from[1] + to[1]) * 0.5];
    let d = [to[0] - from[0], to[1] - from[1]];
    let len = (d[0] * d[0] + d[1] * d[1]).sqrt();
    let mut n = if len > 0.0 {
        [-d[1] / len, d[0] / len]
    } else {
        [0.0, -1.0]
    };
    if n[1] > 0.0 || (n[1] == 0.0 && n[0] < 0.0) {
        n = [-n[0], -n[1]];
    }
    let reach = gap + size[0].abs() * 0.5 * n[0].abs() + size[1] * 0.5 * n[1].abs();
    RectF {
        x: mid[0] + n[0] * reach - size[0] * 0.5,
        y: mid[1] + n[1] * reach - size[1] * 0.5,
        width: size[0],
        height: size[1],
    }
}

fn clamp01(t: f64) -> f64 {
    t.clamp(0.0, 1.0)
}

/// Screen geometry of `kind` in `space`. Reference lines and spans are
/// clipped to the plot and vanish entirely outside it; text and arrows are
/// placed wherever their anchors fall and vanish when an anchor cannot be
/// placed or lies outside the panel; shapes are clipped to the plot or, with
/// [`ShapeArea::Panel`], to the panel (#799).
pub fn geometry(
    kind: &AnnotationKind,
    space: &PixelSpace,
    text_size: Option<[f32; 2]>,
) -> Option<AnnotationGeometry> {
    let plot = space.plot;
    match kind {
        AnnotationKind::ReferenceLine { axis, value, .. } => {
            let t = space.fraction(*axis, *value)?;
            if !(0.0..=1.0).contains(&t) {
                return None;
            }
            let px = space.fraction_to_px(*axis, t);
            Some(match axis {
                AnnotationAxis::X => AnnotationGeometry::Line {
                    a: [px, plot.y],
                    b: [px, plot.y + plot.height],
                },
                AnnotationAxis::Y => AnnotationGeometry::Line {
                    a: [plot.x, px],
                    b: [plot.x + plot.width, px],
                },
            })
        }
        AnnotationKind::Span { axis, from, to, .. } => {
            // An end inside a cut lands in its gap; the drawn parts are
            // clipped to the pieces (`AnnotationElement::emit`).
            let (ta, tb) = (
                space.axis(*axis).fraction_across_gaps(*from)?,
                space.axis(*axis).fraction_across_gaps(*to)?,
            );
            let (lo, hi) = (ta.min(tb), ta.max(tb));
            if hi < 0.0 || lo > 1.0 {
                return None;
            }
            let (lo, hi) = (clamp01(lo), clamp01(hi));
            let (p0, p1) = (
                space.fraction_to_px(*axis, lo),
                space.fraction_to_px(*axis, hi),
            );
            let (p0, p1) = (p0.min(p1), p0.max(p1));
            Some(AnnotationGeometry::Span(match axis {
                AnnotationAxis::X => RectF {
                    x: p0,
                    y: plot.y,
                    width: p1 - p0,
                    height: plot.height,
                },
                AnnotationAxis::Y => RectF {
                    x: plot.x,
                    y: p0,
                    width: plot.width,
                    height: p1 - p0,
                },
            }))
        }
        AnnotationKind::Text {
            anchor,
            align,
            angle_degrees,
            ..
        } => {
            let p = space.anchor_to_px(anchor)?;
            let size = text_size?;
            let [fx, fy] = align.fractions();
            let rect = RectF {
                x: p[0] - fx * size[0],
                y: p[1] - fy * size[1],
                width: size[0],
                height: size[1],
            };
            // A turned block (#819) stays when its turned box is on the
            // panel (#896): it turns about the anchor.
            let drawn = match angle_degrees.filter(|a| *a != 0.0 && a.is_finite()) {
                Some(angle) => quad_bounds(&turned_quad(rect, p, angle)),
                None => rect,
            };
            inside_panel(space, &drawn).then_some(AnnotationGeometry::Text(rect))
        }
        AnnotationKind::Arrow { from, to, .. } => {
            let (from, to) = (space.anchor_to_px(from)?, space.anchor_to_px(to)?);
            let panel = space.panel;
            (panel.contains(from[0], from[1]) && panel.contains(to[0], to[1]))
                .then_some(AnnotationGeometry::Arrow { from, to })
        }
        AnnotationKind::Rect { from, to, style } => {
            let (a, b) = (space.anchor_to_px(from)?, space.anchor_to_px(to)?);
            let (x0, x1) = (a[0].min(b[0]), a[0].max(b[0]));
            let (y0, y1) = (a[1].min(b[1]), a[1].max(b[1]));
            shape_geometry(
                vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]],
                shape_clip(space, style),
            )
        }
        AnnotationKind::Ellipse { from, to, style } => {
            let (a, b) = (space.anchor_to_px(from)?, space.anchor_to_px(to)?);
            let centre = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
            let radii = [(a[0] - b[0]).abs() * 0.5, (a[1] - b[1]).abs() * 0.5];
            let points = (0..ELLIPSE_SEGMENTS)
                .map(|k| {
                    let angle = std::f32::consts::TAU * k as f32 / ELLIPSE_SEGMENTS as f32;
                    [
                        centre[0] + radii[0] * angle.cos(),
                        centre[1] + radii[1] * angle.sin(),
                    ]
                })
                .collect();
            shape_geometry(points, shape_clip(space, style))
        }
        AnnotationKind::Polygon { vertices, style } => {
            let points = vertices
                .iter()
                .map(|v| space.anchor_to_px(v))
                .collect::<Option<Vec<_>>>()?;
            shape_geometry(points, shape_clip(space, style))
        }
        AnnotationKind::Image { from, to, area, .. } => {
            let (a, b) = (space.anchor_to_px(from)?, space.anchor_to_px(to)?);
            let rect = RectF {
                x: a[0].min(b[0]),
                y: a[1].min(b[1]),
                width: (a[0] - b[0]).abs(),
                height: (a[1] - b[1]).abs(),
            };
            let clip = area_clip(space, *area);
            let shown = intersection(rect, clip)?;
            (shown.width > 1e-3 && shown.height > 1e-3)
                .then_some(AnnotationGeometry::Image { rect, clip })
        }
        // A table is placed from its measured cells ([`table_geometry`]).
        AnnotationKind::Table(_) => None,
    }
}

/// The overlap of two rectangles, `None` when they do not overlap or a
/// coordinate is not finite.
pub(crate) fn intersection(a: RectF, b: RectF) -> Option<RectF> {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.width).min(b.x + b.width);
    let y1 = (a.y + a.height).min(b.y + b.height);
    (x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite() && x1 > x0 && y1 > y0)
        .then_some(RectF {
            x: x0,
            y: y0,
            width: x1 - x0,
            height: y1 - y0,
        })
}

/// The rectangle a shape of `style` is clipped to in `space` (#799).
fn shape_clip(space: &PixelSpace, style: &ShapeStyle) -> RectF {
    area_clip(space, style.area)
}

/// The rectangle `area` stands for in `space`: the plot or the panel.
fn area_clip(space: &PixelSpace, area: ShapeArea) -> RectF {
    match area {
        ShapeArea::Plot => space.plot,
        ShapeArea::Panel => space.panel,
    }
}

/// A shape's screen polygon clipped to `plot` (the plot area or the
/// panel), or `None` when nothing with an area is left inside it.
fn shape_geometry(points: Vec<[f32; 2]>, plot: RectF) -> Option<AnnotationGeometry> {
    let clipped = clip_polygon(points, plot);
    (clipped.len() >= 3 && polygon_area(&clipped).abs() > 1e-3)
        .then_some(AnnotationGeometry::Polygon(clipped))
}

/// `points` clipped to `rect` (Sutherland–Hodgman against its four edges),
/// consecutive duplicates dropped. A polygon entirely outside is empty.
pub(crate) fn clip_polygon(points: Vec<[f32; 2]>, rect: RectF) -> Vec<[f32; 2]> {
    let (x0, y0) = (rect.x, rect.y);
    let (x1, y1) = (rect.x + rect.width, rect.y + rect.height);
    // Each edge as (inside test, intersection with the edge line).
    let edges: [ClipEdge; 4] = [
        (|p, v| p[0] >= v, cross_x, x0),
        (|p, v| p[0] <= v, cross_x, x1),
        (|p, v| p[1] >= v, cross_y, y0),
        (|p, v| p[1] <= v, cross_y, y1),
    ];
    let mut input = points;
    for (inside, cross, value) in edges {
        if input.is_empty() {
            break;
        }
        let mut output = Vec::with_capacity(input.len() + 4);
        let mut prev = input[input.len() - 1];
        for &current in &input {
            let (prev_in, current_in) = (inside(prev, value), inside(current, value));
            if current_in {
                if !prev_in {
                    output.push(cross(prev, current, value));
                }
                output.push(current);
            } else if prev_in {
                output.push(cross(prev, current, value));
            }
            prev = current;
        }
        input = output;
    }
    input.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6);
    if input.len() > 1
        && (input[0][0] - input[input.len() - 1][0]).abs() < 1e-6
        && (input[0][1] - input[input.len() - 1][1]).abs() < 1e-6
    {
        input.pop();
    }
    input
}

/// One clip edge: the inside test of a point against the edge's
/// coordinate, the crossing of a segment with the edge's line, and the
/// coordinate.
type ClipEdge = (
    fn([f32; 2], f32) -> bool,
    fn([f32; 2], [f32; 2], f32) -> [f32; 2],
    f32,
);

/// Where the segment `a`..`b` crosses the vertical line `x = v`.
fn cross_x(a: [f32; 2], b: [f32; 2], v: f32) -> [f32; 2] {
    let t = if (b[0] - a[0]).abs() > 0.0 {
        (v - a[0]) / (b[0] - a[0])
    } else {
        0.0
    };
    [v, a[1] + (b[1] - a[1]) * t]
}

/// Where the segment `a`..`b` crosses the horizontal line `y = v`.
fn cross_y(a: [f32; 2], b: [f32; 2], v: f32) -> [f32; 2] {
    let t = if (b[1] - a[1]).abs() > 0.0 {
        (v - a[1]) / (b[1] - a[1])
    } else {
        0.0
    };
    [a[0] + (b[0] - a[0]) * t, v]
}

/// The signed area of a closed polygon (the shoelace sum), positive when
/// its vertices turn clockwise on screen (y down).
pub(crate) fn polygon_area(points: &[[f32; 2]]) -> f32 {
    let mut twice = 0.0;
    for i in 0..points.len() {
        let (a, b) = (points[i], points[(i + 1) % points.len()]);
        twice += a[0] * b[1] - b[0] * a[1];
    }
    twice * 0.5
}

/// The measured text of a [`TableAnnotation`] at one output scale: the
/// renderer measures it with its glyph stack when it places the item, so
/// the hit bounds, the selection box and the raster share one layout.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq)]
pub struct TableMetrics {
    /// The width of every cell, line after line: cell `i` of line `k` at
    /// `k * positions + i`.
    pub cells: Vec<f32>,
    /// The width of every line's label (0 for an empty one).
    pub labels: Vec<f32>,
    /// The cell font's line ascent and descent.
    pub ascent: f32,
    pub descent: f32,
    /// The measured title.
    pub title: Option<MeasuredText>,
}

impl TableAnnotation {
    /// Measure every cell, label and the title with `measure`, in the
    /// units it measures in.
    pub fn measure(&self, measure: &dyn MeasureText) -> TableMetrics {
        let style = &self.style;
        let width = |text: &str| {
            if text.is_empty() {
                0.0
            } else {
                measure
                    .measure_plain(text, &style.font, style.font_size)
                    .width
            }
        };
        let line = measure.font_line(&style.font, style.font_size);
        TableMetrics {
            cells: self
                .lines
                .iter()
                .flat_map(|line| line.cells.iter().map(|cell| width(cell)))
                .collect(),
            labels: self.lines.iter().map(|line| width(&line.label)).collect(),
            ascent: line.ascent,
            descent: line.descent,
            title: self
                .title
                .as_ref()
                .filter(|title| !title.segments.is_empty())
                .map(|title| {
                    let m = measure.measure_rich(title);
                    MeasuredText::new(
                        [m.width, m.ascent + m.descent],
                        m.ascent,
                        0.0,
                        title.font_size,
                    )
                }),
        }
    }

    /// The room the table takes beyond each plot edge, in the units of
    /// `metrics`, `[top, bottom, left, right]`: what a fitted layout keeps
    /// free for it.
    pub fn room(&self, metrics: &TableMetrics) -> [f32; 4] {
        use crate::layer::DockSide;
        let shape = TableShape::of(self, metrics);
        let mut room = [0.0; 4];
        let side = match self.side {
            DockSide::Top => 0,
            DockSide::Bottom => 1,
            DockSide::Left => 2,
            DockSide::Right => 3,
            // A ring side (#666) is refused by the table's rule.
            DockSide::Outer | DockSide::Inner => return room,
        };
        room[side] = self.offset + shape.thickness;
        match self.axis {
            // The row labels sit left of the plot.
            AnnotationAxis::X => {
                room[2] = room[2].max(shape.label_column);
                room[3] = room[3].max(shape.overhang);
            }
            // The column headers and the title sit over the plot.
            AnnotationAxis::Y => room[0] = room[0].max(shape.head),
        }
        room
    }
}

/// The extents of a laid-out [`TableAnnotation`].
struct TableShape {
    /// The height of one line of cells.
    line: f32,
    /// The gap between a label and the plot edge or its cells.
    label_gap: f32,
    /// How far an `X` table's cells reach past the plot's ends: half the
    /// widest cell, so a cell centred on an end of the axis is whole.
    overhang: f32,
    /// An `X` table's label column left of the plot, the overhang and the
    /// gap included; the overhang alone without labels.
    label_column: f32,
    /// The title's band, its gap included; 0 without a title.
    title_band: f32,
    /// A `Y` table's header band (headers and title) over the plot.
    head: f32,
    /// The table's depth away from the plot: rows and title for `X`,
    /// columns for `Y`.
    thickness: f32,
}

impl TableShape {
    fn of(table: &TableAnnotation, m: &TableMetrics) -> Self {
        let style = &table.style;
        let line = m.ascent + m.descent;
        let label_gap = 0.5 * style.font_size;
        let n = table.lines.len();
        let gaps = n.saturating_sub(1) as f32 * style.line_gap;
        let title_band = m
            .title
            .map_or(0.0, |title| title.size[1] + 0.25 * style.font_size);
        let widest_label = m.labels.iter().copied().fold(0.0f32, f32::max);
        match table.axis {
            AnnotationAxis::X => {
                let overhang = 0.5 * m.cells.iter().copied().fold(0.0f32, f32::max);
                Self {
                    line,
                    label_gap,
                    overhang,
                    label_column: overhang
                        + if widest_label > 0.0 {
                            widest_label + label_gap
                        } else {
                            0.0
                        },
                    title_band,
                    head: 0.0,
                    thickness: title_band + n as f32 * line + gaps,
                }
            }
            AnnotationAxis::Y => {
                let columns_total = (0..n).map(|k| column_width(table, m, k)).sum::<f32>() + gaps;
                let header = if widest_label > 0.0 {
                    line + label_gap
                } else {
                    0.0
                };
                Self {
                    line,
                    label_gap,
                    overhang: 0.0,
                    label_column: 0.0,
                    title_band,
                    head: header + title_band,
                    thickness: columns_total,
                }
            }
        }
    }
}

/// The width of column `k` of a `Y` table: its widest cell or its header.
fn column_width(table: &TableAnnotation, m: &TableMetrics, k: usize) -> f32 {
    let count = table.positions.len();
    m.cells
        .get(k * count..(k + 1) * count)
        .into_iter()
        .flatten()
        .copied()
        .fold(m.labels.get(k).copied().unwrap_or(0.0), f32::max)
}

/// Where a [`TableAnnotation`] sits in `space`: the block of its cells,
/// labels and title, or `None` when the chart has no position on its axis
/// or the block lies wholly outside the panel. The block spans the plot
/// along the table's axis, so a cell that comes and goes with a zoom never
/// moves the selection box.
pub fn table_geometry(
    table: &TableAnnotation,
    space: &PixelSpace,
    metrics: &TableMetrics,
) -> Option<AnnotationGeometry> {
    use crate::layer::DockSide;
    if !space.axis(table.axis).has_values() {
        return None;
    }
    let plot = space.plot;
    let shape = TableShape::of(table, metrics);
    let block = match table.side {
        DockSide::Bottom | DockSide::Top => {
            let y = if table.side == DockSide::Bottom {
                plot.y + plot.height + table.offset
            } else {
                plot.y - table.offset - shape.thickness
            };
            RectF {
                x: plot.x - shape.label_column,
                y,
                width: plot.width + shape.label_column + shape.overhang,
                height: shape.thickness,
            }
        }
        DockSide::Left | DockSide::Right => {
            let x = if table.side == DockSide::Right {
                plot.x + plot.width + table.offset
            } else {
                plot.x - table.offset - shape.thickness
            };
            RectF {
                x,
                y: plot.y - shape.head,
                width: shape.thickness,
                height: plot.height + shape.head,
            }
        }
        // A ring side (#666) is refused by the table's rule.
        DockSide::Outer | DockSide::Inner => return None,
    };
    let p = space.panel;
    let meets = block.x < p.x + p.width
        && block.x + block.width > p.x
        && block.y < p.y + p.height
        && block.y + block.height > p.y;
    (meets && block.width.is_finite() && block.height.is_finite())
        .then_some(AnnotationGeometry::Table(block))
}

/// A table cell or label of `width` with its block's top-left at
/// `(left, top)`.
fn table_text<'a>(
    text: &'a str,
    style: &'a TableStyle,
    m: &TableMetrics,
    width: f32,
    left: f32,
    top: f32,
) -> PlacedText<'a> {
    PlacedText {
        text: TextRef::Plain {
            text,
            family: &style.font,
            size: style.font_size,
            color: style.color,
        },
        origin: (left, top + m.ascent),
        extents: TextExtents {
            width,
            ascent: m.ascent,
            descent: m.descent,
        },
        rotation: None,
        outline: None,
    }
}

/// Place a table's parts into `sink`: an unpainted box over its block,
/// which its hit test and selection box read, then its title, labels and
/// every cell whose position is inside the plot's span.
fn emit_table(
    table: &TableAnnotation,
    block: RectF,
    space: &PixelSpace,
    m: &TableMetrics,
    sink: &mut dyn Sink,
) {
    let style = &table.style;
    let shape = TableShape::of(table, m);
    sink.rect(Slot::Above, block, None, None);
    let plain = |text, width, left, top| table_text(text, style, m, width, left, top);
    let count = table.positions.len();
    // The place of position `i` along the table's axis, when it is inside
    // the plot's span.
    let along = |i: usize| -> Option<f32> {
        let t = space.fraction(table.axis, *table.positions.get(i)?)?;
        (-1e-6..=1.0 + 1e-6)
            .contains(&t)
            .then(|| space.fraction_to_px(table.axis, t))
            .filter(|px| px.is_finite())
    };
    match table.axis {
        AnnotationAxis::X => {
            if let (Some(title), Some(t)) = (&table.title, &m.title) {
                sink.text(
                    Slot::Above,
                    &placed_label(
                        title,
                        RectF {
                            x: block.x,
                            y: block.y,
                            width: t.size[0],
                            height: t.size[1],
                        },
                        t,
                    ),
                );
            }
            let first = block.y + shape.title_band;
            for (k, line) in table.lines.iter().enumerate() {
                let top = first + k as f32 * (shape.line + style.line_gap);
                if let Some(&w) = m.labels.get(k).filter(|w| **w > 0.0) {
                    let left = space.plot.x - shape.overhang - shape.label_gap - w;
                    sink.text(Slot::Above, &plain(&line.label, w, left, top));
                }
                for (i, cell) in line.cells.iter().enumerate() {
                    let (Some(x), Some(&w)) = (along(i), m.cells.get(k * count + i)) else {
                        continue;
                    };
                    if !cell.is_empty() {
                        sink.text(Slot::Above, &plain(cell, w, x - 0.5 * w, top));
                    }
                }
            }
        }
        AnnotationAxis::Y => {
            if let (Some(title), Some(t)) = (&table.title, &m.title) {
                sink.text(
                    Slot::Above,
                    &placed_label(
                        title,
                        RectF {
                            x: block.x,
                            y: block.y,
                            width: t.size[0],
                            height: t.size[1],
                        },
                        t,
                    ),
                );
            }
            let mut left = block.x;
            for (k, line) in table.lines.iter().enumerate() {
                if let Some(&w) = m.labels.get(k).filter(|w| **w > 0.0) {
                    let top = space.plot.y - shape.label_gap - shape.line;
                    sink.text(Slot::Above, &plain(&line.label, w, left, top));
                }
                for (i, cell) in line.cells.iter().enumerate() {
                    let (Some(y), Some(&w)) = (along(i), m.cells.get(k * count + i)) else {
                        continue;
                    };
                    if !cell.is_empty() {
                        sink.text(Slot::Above, &plain(cell, w, left, y - 0.5 * shape.line));
                    }
                }
                left += column_width(table, m, k) + style.line_gap;
            }
        }
    }
}

/// Whether `rect` lies inside the panel (the document area of a Cartesian
/// chart, #418), with a 1 px tolerance for the rounding of a drag delta.
fn inside_panel(space: &PixelSpace, rect: &RectF) -> bool {
    let p = space.panel.expanded(1.0);
    rect.x >= p.x
        && rect.y >= p.y
        && rect.x + rect.width <= p.x + p.width
        && rect.y + rect.height <= p.y + p.height
}

/// A label block placed at `rect`: its text baseline sits `ascent` below the
/// block's top.
fn placed_label<'a>(text: &'a RichText, rect: RectF, measured: &MeasuredText) -> PlacedText<'a> {
    PlacedText {
        text: TextRef::Rich(text),
        origin: (rect.x, rect.y + measured.ascent),
        extents: TextExtents {
            width: measured.size[0],
            ascent: measured.ascent,
            descent: (measured.size[1] - measured.ascent).max(0.0),
        },
        rotation: None,
        outline: None,
    }
}

/// The screen box around the corners `quad`.
fn quad_bounds(quad: &[[f32; 2]; 4]) -> RectF {
    let (mut x0, mut y0) = (f32::INFINITY, f32::INFINITY);
    let (mut x1, mut y1) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    for [x, y] in quad {
        x0 = x0.min(*x);
        y0 = y0.min(*y);
        x1 = x1.max(*x);
        y1 = y1.max(*y);
    }
    RectF {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    }
}

/// The corners of `rect` turned by `degrees` (clockwise on screen) about
/// `pivot`, in drawing order (#819).
fn turned_quad(rect: RectF, pivot: [f32; 2], degrees: f32) -> [[f32; 2]; 4] {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let turn = |x: f32, y: f32| {
        let (dx, dy) = (x - pivot[0], y - pivot[1]);
        [
            pivot[0] + cos * dx - sin * dy,
            pivot[1] + sin * dx + cos * dy,
        ]
    };
    let (x1, y1) = (rect.x + rect.width, rect.y + rect.height);
    [
        turn(rect.x, rect.y),
        turn(x1, rect.y),
        turn(x1, y1),
        turn(rect.x, y1),
    ]
}

/// Place what the raster paints for `kind` at `geometry` into `sink`,
/// `text` being the measured label or text block: spans below the data,
/// everything else above. The raster draws exactly these parts, and the
/// item's bounds, hit test and selection box are computed from them, so
/// what is selectable is what is drawn. A stroke or head with no width or
/// no alpha paints nothing and is absent.
pub fn emit_annotation(
    kind: &AnnotationKind,
    geometry: &AnnotationGeometry,
    text: Option<&MeasuredText>,
    sink: &mut dyn Sink,
) {
    if let (AnnotationKind::Image { image, below, .. }, AnnotationGeometry::Image { rect, clip }) =
        (kind, geometry)
    {
        let slot = if *below { Slot::Below } else { Slot::Above };
        sink.image(slot, *rect, *clip, image);
        return;
    }
    if let (Some(style), AnnotationGeometry::Polygon(points)) = (kind.shape_style(), geometry) {
        let slot = if style.below {
            Slot::Below
        } else {
            Slot::Above
        };
        // The fill and the border are two parts, as a text box's are: one
        // part per path the vector export writes.
        if let Some(fill) = style.fill.filter(|c| c.a > 0.0) {
            sink.polygon(slot, points, Some(fill), None);
        }
        if let Some(pattern) = &style.pattern {
            emit_shape_pattern(points, pattern, style.fill, slot, sink);
        }
        if style.border.width > 0.0 && style.border.color.a > 0.0 {
            sink.polygon(
                slot,
                points,
                None,
                Some(&stroke_style(&style.border, "annotation_shape")),
            );
        }
        return;
    }
    match (kind, geometry) {
        (
            AnnotationKind::ReferenceLine {
                style,
                label,
                below,
                ..
            },
            AnnotationGeometry::Line { a, b },
        ) => {
            let (a, b) = (*a, *b);
            // A below line is drawn on the underlay (#771); its label stays
            // above the data, where a bar or a symbol cannot hide it.
            let slot = if *below { Slot::Below } else { Slot::Above };
            if style.width > 0.0 && style.color.a > 0.0 {
                sink.stroke(slot, a, b, &stroke_style(style, "annotation_line"));
            }
            if let (Some(label), Some(t)) = (label, text) {
                let rect = line_label_rect(a, b, t.size, LINE_LABEL_INSET_EM * t.em);
                sink.text(Slot::Above, &placed_label(label, rect, t));
            }
        }
        (AnnotationKind::Span { fill, .. }, AnnotationGeometry::Span(rect)) => {
            sink.rect(Slot::Below, *rect, Some(*fill), None);
        }
        (
            AnnotationKind::Text {
                text: content,
                box_style,
                align,
                angle_degrees: Some(angle),
                ..
            },
            AnnotationGeometry::Text(rect),
        ) if *angle != 0.0 && angle.is_finite() => {
            // A turned block (#819): the box and the text turn about the
            // anchor, the point `align` names on the box.
            let rect = *rect;
            let [fx, fy] = align.fractions();
            let pivot = [rect.x + rect.width * fx, rect.y + rect.height * fy];
            let quad = |r: RectF| turned_quad(r, pivot, *angle);
            match box_style {
                Some(b) => {
                    sink.polygon(
                        Slot::Above,
                        &quad(rect),
                        Some(b.fill).filter(|fill| fill.a > 0.0),
                        None,
                    );
                    if b.border_width > 0.0 && b.border_color.a > 0.0 {
                        // The border is stroked inside the box.
                        sink.polygon(
                            Slot::Above,
                            &quad(rect.expanded(-b.border_width * 0.5)),
                            None,
                            Some(&StrokeStyle {
                                width: b.border_width,
                                color: b.border_color,
                                dash: &[],
                                tag: "annotation_box",
                            }),
                        );
                    }
                }
                None => sink.polygon(Slot::Above, &quad(rect), None, None),
            }
            if let Some(t) = text {
                sink.text(
                    Slot::Above,
                    &PlacedText {
                        text: TextRef::Rich(content),
                        origin: (rect.x + t.padding, rect.y + t.padding + t.ascent),
                        extents: t.extents(),
                        rotation: Some((*angle, (pivot[0], pivot[1]))),
                        outline: None,
                    },
                );
            }
        }
        (
            AnnotationKind::Text {
                text: content,
                box_style,
                ..
            },
            AnnotationGeometry::Text(rect),
        ) => {
            let rect = *rect;
            if let Some(b) = box_style {
                sink.rect(Slot::Above, rect, (b.fill.a > 0.0).then_some(b.fill), None);
                if b.border_width > 0.0 && b.border_color.a > 0.0 {
                    // The border is stroked inside the box.
                    sink.rect(
                        Slot::Above,
                        rect.expanded(-b.border_width * 0.5),
                        None,
                        Some(Border {
                            color: b.border_color,
                            width: b.border_width,
                            tag: "annotation_box",
                        }),
                    );
                }
            } else {
                sink.rect(Slot::Above, rect, None, None);
            }
            if let Some(t) = text {
                sink.text(
                    Slot::Above,
                    &PlacedText {
                        text: TextRef::Rich(content),
                        origin: (rect.x + t.padding, rect.y + t.padding + t.ascent),
                        extents: t.extents(),
                        rotation: None,
                        outline: None,
                    },
                );
            }
        }
        (
            AnnotationKind::Arrow {
                style, text: label, ..
            },
            AnnotationGeometry::Arrow { from, to },
        ) => {
            let (from, to) = (*from, *to);
            let d = [to[0] - from[0], to[1] - from[1]];
            let len = d[0].hypot(d[1]);
            let dir = if len > 0.0 {
                [d[0] / len, d[1] / len]
            } else {
                [1.0, 0.0]
            };
            let visible = style.line.color.a > 0.0;
            // Each end takes at most half the shaft when both have a head,
            // the whole shaft otherwise.
            let share = if style.head.is_none() || style.tail.is_none() {
                len
            } else {
                len * 0.5
            };
            let head = ArrowEnd::new(style, style.head, to, dir, share);
            let tail = ArrowEnd::new(style, style.tail, from, [-dir[0], -dir[1]], share);
            if style.line.width > 0.0 && visible && len > head.inset + tail.inset {
                sink.stroke(
                    Slot::Above,
                    tail.base(),
                    head.base(),
                    &stroke_style(&style.line, "annotation_arrow"),
                );
            }
            if visible {
                head.emit(style, sink);
                tail.emit(style, sink);
            }
            if let (Some(label), Some(t)) = (label, text) {
                let rect = arrow_label_rect(from, to, t.size, ARROW_LABEL_GAP_EM * t.em);
                sink.text(Slot::Above, &placed_label(label, rect, t));
            }
        }
        _ => {}
    }
}

/// One end of an arrow annotation: its kind, its end point, the unit
/// direction pointing out of the arrow at it, its depth along the shaft and
/// how far the shaft stops short of the end.
struct ArrowEnd {
    kind: ArrowHead,
    end: [f32; 2],
    dir: [f32; 2],
    depth: f32,
    inset: f32,
}

/// The sides of the disc a round arrow end is drawn with.
const ARROW_DISC_SIDES: usize = 32;

impl ArrowEnd {
    fn new(style: &ArrowStyle, kind: ArrowHead, end: [f32; 2], dir: [f32; 2], share: f32) -> Self {
        let depth = style.head_length.min(share).max(0.0);
        let half = style.head_width * 0.5;
        let drawn = style.head_width > 0.0;
        let inset = match kind {
            ArrowHead::Filled if drawn => depth,
            ArrowHead::Barbed if drawn => depth * 0.6,
            ArrowHead::Round if drawn => half.min(share),
            _ => 0.0,
        };
        Self {
            kind,
            end,
            dir,
            depth,
            inset,
        }
    }

    /// Where the shaft stops.
    fn base(&self) -> [f32; 2] {
        [
            self.end[0] - self.dir[0] * self.inset,
            self.end[1] - self.dir[1] * self.inset,
        ]
    }

    fn emit(&self, style: &ArrowStyle, sink: &mut dyn Sink) {
        let half = style.head_width * 0.5;
        if half <= 0.0 {
            return;
        }
        let color = style.line.color;
        let [ex, ey] = self.end;
        let [dx, dy] = self.dir;
        let n = [-dy * half, dx * half];
        let back = [ex - dx * self.depth, ey - dy * self.depth];
        let wing = |sign: f32| [back[0] + sign * n[0], back[1] + sign * n[1]];
        match self.kind {
            ArrowHead::Filled if self.depth > 0.0 => {
                sink.triangle(Slot::Above, [self.end, wing(1.0), wing(-1.0)], color);
            }
            ArrowHead::Barbed if self.depth > 0.0 => {
                let notch = self.base();
                sink.polygon(
                    Slot::Above,
                    &[self.end, wing(1.0), notch, wing(-1.0)],
                    Some(color),
                    None,
                );
            }
            ArrowHead::Open if self.depth > 0.0 && style.line.width > 0.0 => {
                let line = stroke_style(&style.line, "annotation_arrow");
                let solid = StrokeStyle { dash: &[], ..line };
                sink.stroke(Slot::Above, wing(1.0), self.end, &solid);
                sink.stroke(Slot::Above, wing(-1.0), self.end, &solid);
            }
            ArrowHead::Round => {
                let points: [[f32; 2]; ARROW_DISC_SIDES] = std::array::from_fn(|i| {
                    let a = i as f32 * std::f32::consts::TAU / ARROW_DISC_SIDES as f32;
                    [ex + half * a.cos(), ey + half * a.sin()]
                });
                sink.polygon(Slot::Above, &points, Some(color), None);
            }
            ArrowHead::Flat if style.line.width > 0.0 => {
                let line = stroke_style(&style.line, "annotation_arrow");
                let solid = StrokeStyle { dash: &[], ..line };
                sink.stroke(
                    Slot::Above,
                    [ex + n[0], ey + n[1]],
                    [ex - n[0], ey - n[1]],
                    &solid,
                );
            }
            _ => {}
        }
    }
}

/// The ink of a shape's pattern without a colour of its own over no fill.
const PATTERN_INK_WITHOUT_FILL: Color = Color::from_rgb8(90, 90, 90);

/// A shape's fill pattern (#830) as filled parts inside the shape's outline
/// `points` (logical pixels): each band of lines, and each dot, is the
/// outline cut to it, so a pattern never crosses the shape's edge, a
/// concave notch included. The lines lie on the chart's logical pixel grid,
/// as a bar's pattern lies on the screen's: line `k` of a direction is
/// where its normal coordinate is `k × spacing`. The diagonals run as on a
/// bar and its legend swatch.
fn emit_shape_pattern(
    points: &[[f32; 2]],
    pattern: &crate::FillPattern,
    fill: Option<Color>,
    slot: Slot,
    sink: &mut dyn Sink,
) {
    use crate::FillPatternKind as K;
    // Validation holds the pattern to its rules; a scaled document
    // (`Config::scaled`) may carry it past them, which only needs a
    // drawable spacing and width.
    let drawable = |v: f32| v.is_finite() && v > 0.0;
    if points.len() < 3 || !drawable(pattern.spacing) || !drawable(pattern.line_width) {
        return;
    }
    let ink = match fill.filter(|c| c.a > 0.0) {
        Some(fill) => pattern.ink(fill),
        None => pattern.color.unwrap_or(PATTERN_INK_WITHOUT_FILL),
    };
    if ink.a <= 0.0 {
        return;
    }
    let (s, w) = (pattern.spacing, pattern.line_width);
    let mut lo = [f32::INFINITY; 2];
    let mut hi = [f32::NEG_INFINITY; 2];
    for p in points {
        lo = [lo[0].min(p[0]), lo[1].min(p[1])];
        hi = [hi[0].max(p[0]), hi[1].max(p[1])];
    }
    if !(lo[0].is_finite() && lo[1].is_finite() && hi[0].is_finite() && hi[1].is_finite()) {
        return;
    }
    // Two scratch outlines, reused by every band and dot.
    let (mut a, mut b): (Vec<[f32; 2]>, Vec<[f32; 2]>) = (Vec::new(), Vec::new());
    let mut bands = |n: [f32; 2], sink: &mut dyn Sink| {
        let at = |p: [f32; 2]| n[0] * p[0] + n[1] * p[1];
        let corners = [lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]];
        let (mut min, mut max) = (f32::INFINITY, f32::NEG_INFINITY);
        for c in corners {
            min = min.min(at(c));
            max = max.max(at(c));
        }
        let first = ((min - w) / s).floor() as i64;
        let last = ((max + w) / s).ceil() as i64;
        for k in first..=last {
            let c = k as f32 * s;
            clip_half_plane(points, &mut b, |p| at(p) - (c - w * 0.5));
            clip_half_plane(&b, &mut a, |p| (c + w * 0.5) - at(p));
            if a.len() >= 3 {
                sink.polygon(slot, &a, Some(ink), None);
            }
        }
    };
    const H: f32 = std::f32::consts::FRAC_1_SQRT_2;
    match pattern.kind {
        K::Vertical => bands([1.0, 0.0], sink),
        K::Horizontal => bands([0.0, 1.0], sink),
        K::Cross => {
            bands([1.0, 0.0], sink);
            bands([0.0, 1.0], sink);
        }
        // The normals of the legend swatch's bands (`place_swatch_pattern`).
        K::Diagonal => bands([H, -H], sink),
        K::AntiDiagonal => bands([H, H], sink),
        K::DiagonalCross => {
            bands([H, H], sink);
            bands([H, -H], sink);
        }
        K::Dots => {
            // A dot of diameter `w` at every grid point, an octagon round
            // its circle, cut to the outline.
            let r = w * 0.5;
            let (i0, i1) = (
                ((lo[0] - r) / s).floor() as i64,
                ((hi[0] + r) / s).ceil() as i64,
            );
            let (j0, j1) = (
                ((lo[1] - r) / s).floor() as i64,
                ((hi[1] + r) / s).ceil() as i64,
            );
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let centre = [i as f32 * s, j as f32 * s];
                    a.clear();
                    a.extend_from_slice(points);
                    for m in 0..8 {
                        let t = m as f32 * std::f32::consts::FRAC_PI_4;
                        let n = [t.cos(), t.sin()];
                        clip_half_plane(&a, &mut b, |p| {
                            r - (n[0] * (p[0] - centre[0]) + n[1] * (p[1] - centre[1]))
                        });
                        std::mem::swap(&mut a, &mut b);
                        if a.len() < 3 {
                            break;
                        }
                    }
                    if a.len() >= 3 {
                        sink.polygon(slot, &a, Some(ink), None);
                    }
                }
            }
        }
    }
}

/// `from` cut to the half-plane where `inside` is not negative, written to
/// `to` (Sutherland–Hodgman): exact for any outline against one
/// half-plane, so a concave shape cut to a band or a dot stays exact.
fn clip_half_plane(from: &[[f32; 2]], to: &mut Vec<[f32; 2]>, inside: impl Fn([f32; 2]) -> f32) {
    to.clear();
    let n = from.len();
    for i in 0..n {
        let (p, q) = (from[i], from[(i + 1) % n]);
        let (dp, dq) = (inside(p), inside(q));
        if dp >= 0.0 {
            to.push(p);
        }
        if (dp >= 0.0) != (dq >= 0.0) {
            let t = dp / (dp - dq);
            to.push([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]);
        }
    }
}

fn stroke_style<'a>(style: &'a AnnotationLineStyle, tag: &'a str) -> StrokeStyle<'a> {
    StrokeStyle {
        width: style.width,
        color: style.color,
        dash: style.style.pattern(),
        tag,
    }
}

/// A measure for tests: annotation bounds never depend on glyph metrics at
/// hit time, because the renderer measured the text when it registered the
/// element.
#[cfg(test)]
struct NoMeasure;
#[cfg(test)]
impl MeasureText for NoMeasure {
    fn measure_rich(&self, _: &RichText) -> crate::text::TextExtents {
        crate::text::TextExtents {
            width: 0.0,
            ascent: 0.0,
            descent: 0.0,
        }
    }
}

impl Selectable<AnnotationLayer> for AnnotationElement {
    /// Everything the raster paints for the item ([`emit_annotation`]).
    fn emit(&self, cfg: &AnnotationLayer, _: &dyn MeasureText, sink: &mut dyn Sink) -> bool {
        AnnotationElement::emit(self, cfg, sink)
    }

    /// An item is outlined and hit on its parts: a diagonal arrow's box
    /// would cover the chart.
    /// A line, span or arrow outlines its parts (a diagonal or a long thin
    /// stroke has no useful box); a text item is one box.
    fn outlines_parts(&self, cfg: &AnnotationLayer) -> bool {
        cfg.items.get(self.index).is_some_and(|item| {
            !matches!(
                item.kind,
                AnnotationKind::Text { .. } | AnnotationKind::Table(_)
            )
        })
    }

    fn as_draggable(&self) -> Option<&dyn Draggable<AnnotationLayer>> {
        Some(self)
    }

    fn as_resizable(&self) -> Option<&dyn Resizable<AnnotationLayer>> {
        Some(self)
    }

    fn element_id(&self) -> String {
        self.id().element_id()
    }
}

impl Draggable<AnnotationLayer> for AnnotationElement {
    fn nudge_element(&self) -> AnnotationElement {
        AnnotationElement {
            handle: None,
            ..self.clone()
        }
    }

    /// Text boxes and arrows snap while they drag (#440); reference lines
    /// and spans mark a value and move by their own rule.
    fn snaps(&self, cfg: &AnnotationLayer) -> bool {
        cfg.items.get(self.index).is_some_and(|item| {
            matches!(
                item.kind,
                AnnotationKind::Text { .. } | AnnotationKind::Arrow { .. }
            )
        })
    }
}

impl Resizable<AnnotationLayer> for AnnotationElement {
    /// The nominal part a compass handle drags: `W` / `N` the edge in
    /// screen order at the smaller coordinate, `E` / `S` the other. Only the
    /// handles [`Resizable::resize_handles`] reports are live; `resize_by`
    /// resolves a reference line's value and an arrow's endpoints itself.
    fn resize_targets(
        &self,
        handle: ResizeHandle,
    ) -> (Option<AnnotationElement>, Option<AnnotationElement>) {
        use ResizeHandle::*;
        let part = match handle {
            W | N => AnnotationHandle::Start,
            E | S => AnnotationHandle::End,
            _ => return (None, None),
        };
        let element = self.with_handle(part);
        (
            matches!(handle, W | E).then(|| element.clone()),
            matches!(handle, N | S).then_some(element),
        )
    }

    /// Only this item's own handles: a span's two edges, a reference line's
    /// two value handles, an arrow's two endpoints, none for a text box.
    fn resize_handles(
        &self,
        cfg: &AnnotationLayer,
        _: &dyn MeasureText,
        each: &mut dyn FnMut(ResizeHandle, RectF),
    ) {
        self.handles(cfg, |name, _, center| each(name, handle_square(center)));
    }

    /// Arrow endpoints take both motion components through one nudge, so a
    /// diagonal handle drag is a single accept-or-reject decision.
    fn resize_by(
        &self,
        cfg: &mut AnnotationLayer,
        measure: &dyn MeasureText,
        handle: ResizeHandle,
        dx: f32,
        dy: f32,
    ) -> NudgeResult {
        let reject = NudgeResult::Rejected(NudgeReject::OutOfBounds);
        let Some(item) = cfg.items.get(self.index) else {
            return reject;
        };
        match &item.kind {
            AnnotationKind::Arrow { .. } => {
                let Some(AnnotationGeometry::Arrow { from, to }) = self.geometry(cfg) else {
                    return reject;
                };
                let (from_name, to_name) = arrow_handle_names(from, to);
                let part = if handle == from_name {
                    AnnotationHandle::From
                } else if handle == to_name {
                    AnnotationHandle::To
                } else {
                    return reject;
                };
                cfg.nudge(self.with_handle(part), measure, dx, dy)
            }
            AnnotationKind::ReferenceLine { axis, .. } | AnnotationKind::Span { axis, .. } => {
                use ResizeHandle::*;
                let live = match axis {
                    AnnotationAxis::X => matches!(handle, W | E),
                    AnnotationAxis::Y => matches!(handle, N | S),
                };
                if !live {
                    return reject;
                }
                let part = match (&item.kind, handle) {
                    (AnnotationKind::ReferenceLine { .. }, _) => AnnotationHandle::Value,
                    (_, W | N) => AnnotationHandle::Start,
                    _ => AnnotationHandle::End,
                };
                let (dx, dy) = match axis {
                    AnnotationAxis::X => (dx, 0.0),
                    AnnotationAxis::Y => (0.0, dy),
                };
                cfg.nudge(self.with_handle(part), measure, dx, dy)
            }
            AnnotationKind::Text { .. }
            | AnnotationKind::Polygon { .. }
            | AnnotationKind::Table(_) => reject,
            // A box shape's or an image's handle takes both motion
            // components through one nudge, as an arrow's endpoint does.
            AnnotationKind::Rect { .. }
            | AnnotationKind::Ellipse { .. }
            | AnnotationKind::Image { .. } => cfg.nudge(
                self.with_handle(AnnotationHandle::Box(handle)),
                measure,
                dx,
                dy,
            ),
        }
    }

    /// A polygon's handles are its vertices ([`AnnotationElement::hit_vertex`]),
    /// never a compass handle.
    fn hit_resize_handle(
        &self,
        cfg: &AnnotationLayer,
        _: &dyn MeasureText,
        x: f32,
        y: f32,
    ) -> Option<ResizeHandle> {
        if matches!(
            cfg.items.get(self.index).map(|item| &item.kind),
            Some(AnnotationKind::Polygon { .. })
        ) {
            return None;
        }
        let mut hit = None;
        self.handles(cfg, |name, _, centre| {
            if handle_square(centre).contains(x, y) {
                hit = Some(name);
            }
        });
        hit
    }
}

impl DragConfig for AnnotationLayer {
    type Element = AnnotationElement;

    /// Move an item or one of its handles by a screen delta. Values and
    /// anchors are converted back through the element's space, keeping
    /// their anchor kind. A move is rejected atomically when the result
    /// could not be drawn ([`geometry`] places nothing: a line outside the
    /// axis range, a span entirely outside the plot, a text box or arrow
    /// endpoint outside the panel), and a dragged span edge stays inside the
    /// axis range so its handle stays on screen. The element carries its
    /// measured text, so `measure` is not read.
    fn nudge(
        &mut self,
        element: AnnotationElement,
        _measure: &dyn MeasureText,
        dx: f32,
        dy: f32,
    ) -> NudgeResult {
        let reject = NudgeResult::Rejected(NudgeReject::OutOfBounds);
        if !dx.is_finite() || !dy.is_finite() {
            return reject;
        }
        let space = element.space;
        let Some(item) = self.items.get(element.index) else {
            return reject;
        };
        let moved = |value: f64, axis: AnnotationAxis| -> Option<f64> {
            let px = space.value_to_px(axis, value)?;
            let d = match axis {
                AnnotationAxis::X => dx,
                AnnotationAxis::Y => dy,
            };
            space.px_to_value(axis, px + d)
        };
        let in_range = |value: f64, axis: AnnotationAxis| {
            space
                .fraction(axis, value)
                .is_some_and(|t| (0.0..=1.0).contains(&t))
        };
        let moved_anchor = |anchor: &Anchor| -> Option<Anchor> {
            let p = space.anchor_to_px(anchor)?;
            space.px_to_anchor([p[0] + dx, p[1] + dy], anchor.kind())
        };
        let next = match (&item.kind, element.handle) {
            (
                AnnotationKind::ReferenceLine {
                    axis,
                    value,
                    style,
                    label,
                    below,
                },
                _,
            ) => {
                let Some(v) = moved(*value, *axis) else {
                    return reject;
                };
                AnnotationKind::ReferenceLine {
                    axis: *axis,
                    value: v,
                    style: style.clone(),
                    label: label.clone(),
                    below: *below,
                }
            }
            (
                AnnotationKind::Span {
                    axis,
                    from,
                    to,
                    fill,
                },
                handle,
            ) => {
                let (mut a, mut b) = (*from, *to);
                match handle {
                    None => {
                        let (Some(na), Some(nb)) = (moved(a, *axis), moved(b, *axis)) else {
                            return reject;
                        };
                        a = na;
                        b = nb;
                    }
                    Some(part @ (AnnotationHandle::Start | AnnotationHandle::End)) => {
                        let (Some(pa), Some(pb)) =
                            (space.value_to_px(*axis, a), space.value_to_px(*axis, b))
                        else {
                            return reject;
                        };
                        // `Start` is the edge at the smaller screen coordinate.
                        let edge_is_a = (pa <= pb) == (part == AnnotationHandle::Start);
                        let edge = if edge_is_a { a } else { b };
                        let Some(v) = moved(edge, *axis).filter(|v| in_range(*v, *axis)) else {
                            return reject;
                        };
                        if edge_is_a {
                            a = v;
                        } else {
                            b = v;
                        }
                    }
                    Some(_) => return reject,
                }
                AnnotationKind::Span {
                    axis: *axis,
                    from: a,
                    to: b,
                    fill: *fill,
                }
            }
            (
                AnnotationKind::Text {
                    anchor,
                    text,
                    box_style,
                    align,
                    angle_degrees,
                },
                None,
            ) => {
                let Some(p) = space.anchor_to_px(anchor) else {
                    return reject;
                };
                let Some(next) = space.px_to_anchor([p[0] + dx, p[1] + dy], anchor.kind()) else {
                    return reject;
                };
                AnnotationKind::Text {
                    anchor: next,
                    text: text.clone(),
                    box_style: box_style.clone(),
                    align: *align,
                    angle_degrees: *angle_degrees,
                }
            }
            (
                AnnotationKind::Arrow {
                    from,
                    to,
                    style,
                    text,
                },
                handle,
            ) => {
                let (mut a, mut b) = (*from, *to);
                match handle {
                    None => {
                        let (Some(na), Some(nb)) = (moved_anchor(&a), moved_anchor(&b)) else {
                            return reject;
                        };
                        a = na;
                        b = nb;
                    }
                    Some(AnnotationHandle::From) => {
                        let Some(na) = moved_anchor(&a) else {
                            return reject;
                        };
                        a = na;
                    }
                    Some(AnnotationHandle::To) => {
                        let Some(nb) = moved_anchor(&b) else {
                            return reject;
                        };
                        b = nb;
                    }
                    Some(_) => return reject,
                }
                AnnotationKind::Arrow {
                    from: a,
                    to: b,
                    style: style.clone(),
                    text: text.clone(),
                }
            }
            (
                AnnotationKind::Rect { from, to, .. }
                | AnnotationKind::Ellipse { from, to, .. }
                | AnnotationKind::Image { from, to, .. },
                handle,
            ) => {
                let (mut a, mut b) = (*from, *to);
                match handle {
                    None => {
                        let (Some(na), Some(nb)) = (moved_anchor(&a), moved_anchor(&b)) else {
                            return reject;
                        };
                        a = na;
                        b = nb;
                    }
                    Some(AnnotationHandle::Box(name)) => {
                        let (Some(pa), Some(pb)) = (space.anchor_to_px(&a), space.anchor_to_px(&b))
                        else {
                            return reject;
                        };
                        use ResizeHandle::*;
                        // The side the handle drags: the anchor at the
                        // smaller screen coordinate for `W` / `N`, the
                        // larger for `E` / `S`; none in the other direction
                        // for an edge-midpoint handle.
                        let x_on_a = match name {
                            NW | W | SW => Some(pa[0] <= pb[0]),
                            NE | E | SE => Some(pa[0] > pb[0]),
                            N | S => None,
                        };
                        let y_on_a = match name {
                            NW | N | NE => Some(pa[1] <= pb[1]),
                            SW | S | SE => Some(pa[1] > pb[1]),
                            W | E => None,
                        };
                        let shift = |on_a: Option<bool>, this_is_a: bool, d: f32| {
                            on_a.is_some_and(|on_a| on_a == this_is_a)
                                .then_some(d)
                                .unwrap_or(0.0)
                        };
                        // An anchor the handle does not move keeps its
                        // exact value: no round trip through the space.
                        let move_by = |anchor: &Anchor, p: [f32; 2], this_is_a: bool| {
                            let (sx, sy) =
                                (shift(x_on_a, this_is_a, dx), shift(y_on_a, this_is_a, dy));
                            if sx == 0.0 && sy == 0.0 {
                                return Some(*anchor);
                            }
                            space.px_to_anchor([p[0] + sx, p[1] + sy], anchor.kind())
                        };
                        let (Some(na), Some(nb)) = (move_by(&a, pa, true), move_by(&b, pb, false))
                        else {
                            return reject;
                        };
                        a = na;
                        b = nb;
                    }
                    Some(_) => return reject,
                }
                match &item.kind {
                    AnnotationKind::Rect { style, .. } => AnnotationKind::Rect {
                        from: a,
                        to: b,
                        style: style.clone(),
                    },
                    AnnotationKind::Ellipse { style, .. } => AnnotationKind::Ellipse {
                        from: a,
                        to: b,
                        style: style.clone(),
                    },
                    // The picture is shared, not copied.
                    AnnotationKind::Image {
                        image, area, below, ..
                    } => AnnotationKind::Image {
                        from: a,
                        to: b,
                        image: image.clone(),
                        area: *area,
                        below: *below,
                    },
                    _ => return reject,
                }
            }
            (AnnotationKind::Polygon { vertices, style }, handle) => {
                let mut next = vertices.clone();
                match handle {
                    None => {
                        for v in &mut next {
                            let Some(moved) = moved_anchor(v) else {
                                return reject;
                            };
                            *v = moved;
                        }
                    }
                    Some(AnnotationHandle::Vertex(i)) => {
                        let Some(v) = next.get_mut(i) else {
                            return reject;
                        };
                        let Some(moved) = moved_anchor(v) else {
                            return reject;
                        };
                        *v = moved;
                    }
                    Some(_) => return reject,
                }
                AnnotationKind::Polygon {
                    vertices: next,
                    style: style.clone(),
                }
            }
            // A table moves across its axis only, away from or toward the
            // plot edge, and never into the plot.
            (AnnotationKind::Table(table), None) => {
                use crate::layer::DockSide;
                let outward = match table.side {
                    DockSide::Bottom => dy,
                    DockSide::Top => -dy,
                    DockSide::Right => dx,
                    DockSide::Left => -dx,
                    // A ring side (#666) is refused by the table's rule.
                    DockSide::Outer | DockSide::Inner => return reject,
                };
                let offset = table.offset + outward;
                if !(0.0..=4096.0).contains(&offset) {
                    return reject;
                }
                let mut table = table.clone();
                table.offset = offset;
                AnnotationKind::Table(table)
            }
            _ => return reject,
        };
        // The moved item must still be drawn: the one placement decides.
        let placed = match (&next, &element.table) {
            (AnnotationKind::Table(table), Some(metrics)) => {
                table_geometry(table, &space, metrics).is_some()
            }
            (AnnotationKind::Table(_), None) => false,
            _ => geometry(&next, &space, element.text_size()).is_some(),
        };
        if !placed {
            return reject;
        }
        self.items[element.index].kind = next;
        NudgeResult::Moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::select::SelectionGeometry;
    use crate::text::rich_segments_from_text;

    fn space() -> PixelSpace {
        PixelSpace {
            panel: RectF {
                x: 0.,
                y: 0.,
                width: 400.,
                height: 300.,
            },
            plot: RectF {
                x: 50.,
                y: 20.,
                width: 300.,
                height: 200.,
            },
            x: AxisSpace {
                map: AxisMap::Linear { min: 0., max: 10. },
                inverted: false,
                breaks: BreakMap::IDENTITY,
            },
            y: AxisSpace {
                map: AxisMap::Log {
                    min: 1.,
                    max: 1000.,
                },
                inverted: false,
                breaks: BreakMap::IDENTITY,
            },
        }
    }

    /// A measure in ems: every glyph half its size wide, 0.8 up and 0.2
    /// down.
    struct Ems;
    impl MeasureText for Ems {
        fn measure_rich(&self, rt: &RichText) -> crate::text::TextExtents {
            crate::text::TextExtents {
                width: rt.segments.len() as f32 * rt.font_size * 0.5,
                ascent: rt.font_size * 0.8,
                descent: rt.font_size * 0.2,
            }
        }
    }

    /// Two rows under the x axis of `space()`, 10 px font, cells at 0, 5
    /// and 10, `offset` below the plot.
    fn at_risk(offset: f32) -> TableAnnotation {
        let cells = |v: [&str; 3]| v.iter().map(|c| c.to_string()).collect();
        TableAnnotation::new(
            AnnotationAxis::X,
            crate::layer::DockSide::Bottom,
            offset,
            vec![0.0, 5.0, 10.0],
            vec![
                TableLine::new("Arm A", cells(["100", "52", "8"])),
                TableLine::new("Arm B", cells(["98", "71", "30"])),
            ],
        )
        .with_style(TableStyle::new().with_font_size(10.0).with_line_gap(4.0))
    }

    // The block of an x table: under the plot by the offset, as deep as its
    // two rows and their gap, from the label column to half the widest cell
    // past the plot's right end; the room a fitted layout keeps matches it.
    #[test]
    fn an_x_table_sits_under_the_plot_and_states_its_room() {
        let t = at_risk(30.0);
        let m = t.measure(&Ems);
        let Some(AnnotationGeometry::Table(block)) = table_geometry(&t, &space(), &m) else {
            panic!("placed");
        };
        // Rows 10 px tall, 4 px apart; the widest cell (3 glyphs) 15 px.
        assert_eq!(block.y, 20.0 + 200.0 + 30.0);
        assert_eq!(block.height, 24.0);
        // Labels 5 glyphs = 25 px, the gap 5 px, the overhang 7.5 px.
        assert_eq!(block.x, 50.0 - 25.0 - 5.0 - 7.5);
        assert_eq!(block.x + block.width, 350.0 + 7.5);
        assert_eq!(t.room(&m), [0.0, 30.0 + 24.0, 37.5, 7.5]);
    }

    // A y table right of the plot: its columns side by side past the
    // offset, its headers over the plot, and only the right band grows.
    #[test]
    fn a_y_table_sits_beside_the_plot_with_its_headers_above() {
        let t = TableAnnotation::new(
            AnnotationAxis::Y,
            crate::layer::DockSide::Right,
            12.0,
            vec![10.0, 100.0],
            vec![
                TableLine::new("HR", vec!["0.71".into(), "1.10".into()]),
                TableLine::new("", vec!["9.8".into(), "12.0".into()]),
            ],
        )
        .with_style(TableStyle::new().with_font_size(10.0).with_line_gap(6.0));
        let m = t.measure(&Ems);
        let Some(AnnotationGeometry::Table(block)) = table_geometry(&t, &space(), &m) else {
            panic!("placed");
        };
        assert_eq!(block.x, 350.0 + 12.0);
        // Columns 20 and 20 px wide, 6 px apart.
        assert_eq!(block.width, 46.0);
        // The header row (10 px) and its 5 px gap over the plot.
        assert_eq!(block.y, 20.0 - 15.0);
        assert_eq!(t.room(&m), [15.0, 0.0, 0.0, 12.0 + 46.0]);
    }

    // A table on an axis the chart has no values on is not placed; one
    // whose block misses the panel is not either.
    #[test]
    fn a_table_off_the_panel_or_without_an_axis_is_not_placed() {
        let t = at_risk(5000.0);
        assert_eq!(table_geometry(&t, &space(), &t.measure(&Ems)), None);
        let mut s = space();
        s.x.map = AxisMap::None;
        let t = at_risk(10.0);
        assert_eq!(table_geometry(&t, &s, &t.measure(&Ems)), None);
    }

    // The rule refuses a side across the axis, a ragged line, a negative
    // offset, a multi-line cell and an over-long label.
    #[test]
    fn the_table_rule_refuses_what_it_cannot_place() {
        assert_eq!(at_risk(10.0).validate(), Ok(()));
        let refused = |edit: &dyn Fn(&mut TableAnnotation)| {
            let mut t = at_risk(10.0);
            edit(&mut t);
            t.validate()
        };
        let rule = Err(crate::RuleKind::AnnotationTable);
        assert_eq!(refused(&|t| t.side = crate::layer::DockSide::Left), rule);
        assert_eq!(
            refused(&|t| {
                t.lines[1].cells.pop();
            }),
            rule
        );
        assert_eq!(refused(&|t| t.offset = -1.0), rule);
        assert_eq!(refused(&|t| t.lines[0].cells[0] = "1\n2".into()), rule);
        assert_eq!(refused(&|t| t.lines[0].label = "x".repeat(161)), rule);
        assert_eq!(refused(&|t| t.style.font_size = 2.0), rule);
    }

    // Emitting draws every cell inside the span and none outside it: with
    // x zoomed to 0..6 the cells at 10 are skipped.
    #[test]
    fn a_table_emits_only_the_cells_inside_the_span() {
        struct Texts(Vec<String>);
        impl Sink for Texts {
            fn stroke(&mut self, _: Slot, _: [f32; 2], _: [f32; 2], _: &StrokeStyle<'_>) {}
            fn rect(
                &mut self,
                _: Slot,
                _: RectF,
                _: Option<Color>,
                _: Option<crate::sink::Border<'_>>,
            ) {
            }
            fn triangle(&mut self, _: Slot, _: [[f32; 2]; 3], _: Color) {}
            fn path(&mut self, _: Slot, _: &[crate::sink::PathSegment], _: &StrokeStyle<'_>) {}
            fn polygon(
                &mut self,
                _: Slot,
                _: &[[f32; 2]],
                _: Option<Color>,
                _: Option<&StrokeStyle<'_>>,
            ) {
            }
            fn ramp(&mut self, _: Slot, _: RectF, _: &crate::config::ColorBarOptions) {}
            fn text(&mut self, _: Slot, t: &PlacedText<'_>) {
                if let TextRef::Plain { text, .. } = t.text {
                    self.0.push(text.to_string());
                }
            }
        }
        let t = at_risk(20.0);
        let m = t.measure(&Ems);
        let mut s = space();
        s.x.map = AxisMap::Linear { min: 0., max: 6. };
        let Some(AnnotationGeometry::Table(block)) = table_geometry(&t, &s, &m) else {
            panic!("placed");
        };
        let mut sink = Texts(Vec::new());
        emit_table(&t, block, &s, &m, &mut sink);
        assert_eq!(sink.0, ["Arm A", "100", "52", "Arm B", "98", "71"]);
    }

    /// `space()` with x cut at 4..6 (a 10 % gap) (#200).
    fn broken_space(inverted: bool) -> PixelSpace {
        let mut axis = crate::defaults::axis_options_x();
        axis.min = 0.0;
        axis.max = 10.0;
        axis.inverted = inverted;
        axis.breaks = Some(crate::config::AxisBreaks {
            ranges: vec![crate::config::AxisBreak::new(4.0, 6.0)],
            gap_px: 30.0,
            ..crate::defaults::axis_breaks()
        });
        let mut space = space();
        space.x.breaks = BreakMap::of(&axis, space.plot.width);
        space.x.inverted = inverted;
        space
    }

    /// Spans and reference lines across a gap are drawn per piece; a span
    /// with an end inside a cut keeps its visible part, and a reference
    /// line inside a cut has no position (#200).
    #[test]
    fn spans_and_reference_lines_are_clipped_to_the_pieces() {
        for inverted in [false, true] {
            let space = broken_space(inverted);
            let (mut pieces, mut parts) = (Vec::new(), Vec::new());
            space.each_piece_rect(|piece| pieces.push(piece));
            assert_eq!(pieces.len(), 2);
            let gap = (pieces[0].x + pieces[0].width, pieces[1].x);
            assert!(gap.1 - gap.0 > 25.0, "{gap:?}");
            let span = |from, to| AnnotationKind::Span {
                axis: AnnotationAxis::X,
                from,
                to,
                fill: Color::BLACK,
            };
            let clipped = |kind: &AnnotationKind, parts: &mut Vec<AnnotationGeometry>| {
                parts.clear();
                let geometry = geometry(kind, &space, None).unwrap();
                space.each_piece_rect(|piece| parts.extend(clip_to_piece(&geometry, &piece)));
            };
            clipped(&span(2.0, 8.0), &mut parts);
            assert_eq!(parts.len(), 2, "a span across the gap: {parts:?}");
            for part in &parts {
                let AnnotationGeometry::Span(r) = part else {
                    panic!("{part:?}")
                };
                assert!(
                    r.x + r.width <= gap.0 + 1e-3 || r.x >= gap.1 - 1e-3,
                    "{r:?} in {gap:?}"
                );
            }
            clipped(&span(5.0, 8.0), &mut parts);
            assert_eq!(parts.len(), 1, "an end inside the cut: {parts:?}");
            clipped(&span(4.5, 5.5), &mut parts);
            assert!(parts.is_empty(), "a span inside the cut draws nothing");
            let line = |axis, value| AnnotationKind::ReferenceLine {
                axis,
                value,
                style: crate::defaults::annotation_line_style(),
                label: None,
                below: false,
            };
            clipped(&line(AnnotationAxis::Y, 10.0), &mut parts);
            assert_eq!(parts.len(), 2, "a Y line across the x gap: {parts:?}");
            clipped(&line(AnnotationAxis::X, 8.0), &mut parts);
            assert_eq!(parts.len(), 1);
            assert_eq!(geometry(&line(AnnotationAxis::X, 5.0), &space, None), None);
        }
    }

    fn text(s: &str) -> RichText {
        RichText {
            line_height_em: None,
            segments: rich_segments_from_text(s),
            color: Color::BLACK,
            font_size: 12.,
            font: String::new(),
            align: crate::defaults::text_align(),
        }
    }

    /// An element of item `index` whose text block, when it has one, is
    /// `text_size` with no padding, a 12 px font and its baseline at the
    /// block's bottom.
    fn element(index: usize, text_size: Option<[f32; 2]>) -> AnnotationElement {
        AnnotationElement {
            index,
            space: space(),
            text: text_size.map(|size| MeasuredText {
                size,
                ascent: size[1],
                padding: 0.,
                em: 12.,
            }),
            handle: None,
            table: None,
        }
    }

    #[test]
    fn space_converts_values_anchors_and_back() {
        let s = space();
        assert_eq!(s.value_to_px(AnnotationAxis::X, 5.), Some(200.));
        let y10 = s.value_to_px(AnnotationAxis::Y, 10.).unwrap();
        assert!((y10 - (220. - 200. / 3.)).abs() < 1e-3);
        assert_eq!(s.value_to_px(AnnotationAxis::Y, 0.), None);
        assert_eq!(s.value_to_px(AnnotationAxis::X, f64::NAN), None);
        let back = s.px_to_value(AnnotationAxis::Y, y10).unwrap();
        assert!((back - 10.).abs() < 1e-3);
        let data = Anchor::Data { x: 2.5, y: 100. };
        let px = s.anchor_to_px(&data).unwrap();
        assert_eq!(px[0], 125.);
        let ratio = data.converted(&s, AnchorKind::Ratio).unwrap();
        assert_eq!(s.anchor_to_px(&ratio), Some(px));
        match ratio.converted(&s, AnchorKind::Data).unwrap() {
            Anchor::Data { x, y } => {
                assert!((x - 2.5).abs() < 1e-4 && (y - 100.).abs() < 1e-2)
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            s.anchor_to_px(&Anchor::Ratio { x: 0., y: 1. }),
            Some([50., 220.])
        );
        let category = AxisSpace {
            map: AxisMap::Index { count: 4 },
            inverted: true,
            breaks: BreakMap::IDENTITY,
        };
        assert_eq!(category.fraction(0.), Some(1. - 0.125));
        assert_eq!(category.value(1. - 0.125), Some(0.));
        let mut none = s;
        none.x = AxisSpace::NONE;
        none.y = AxisSpace::NONE;
        assert_eq!(none.value_axes(), [false, false]);
        assert_eq!(none.anchor_to_px(&data), None);
        assert!(
            none.anchor_to_px(&Anchor::Ratio { x: 0.5, y: 0.5 })
                .is_some()
        );
    }

    /// Every anchor of an item converts and keeps its pixel; an item
    /// without anchors is unchanged; one anchor without a position refuses
    /// the whole item (#312).
    #[test]
    fn converted_anchors_keep_every_drawn_position() {
        let s = space();
        let close =
            |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3;
        let arrow = Annotation::new(AnnotationKind::Arrow {
            from: Anchor::Data { x: 2.5, y: 100. },
            to: Anchor::Ratio { x: 0.75, y: 0.25 },
            style: crate::defaults::arrow_style(),
            text: None,
        });
        let polygon = Annotation::new(AnnotationKind::Polygon {
            vertices: vec![
                Anchor::Data { x: 1., y: 10. },
                Anchor::Data { x: 9., y: 10. },
                Anchor::Ratio { x: 0.5, y: 0.1 },
            ],
            style: crate::defaults::shape_style(),
        });
        let anchors = |item: &Annotation| -> Vec<Anchor> {
            match &item.kind {
                AnnotationKind::Arrow { from, to, .. } => vec![*from, *to],
                AnnotationKind::Polygon { vertices, .. } => vertices.clone(),
                other => panic!("{other:?}"),
            }
        };
        for item in [&arrow, &polygon] {
            for kind in [AnchorKind::Ratio, AnchorKind::Data] {
                let converted = item.converted_anchors(&s, kind).unwrap();
                assert_eq!(converted.id, item.id);
                for (before, after) in anchors(item).iter().zip(anchors(&converted)) {
                    assert_eq!(after.kind(), kind);
                    assert!(close(
                        s.anchor_to_px(before).unwrap(),
                        s.anchor_to_px(&after).unwrap()
                    ));
                }
            }
        }
        let span = Annotation::new(AnnotationKind::Span {
            axis: AnnotationAxis::X,
            from: 1.,
            to: 2.,
            fill: Color::BLACK,
        });
        assert_eq!(span.converted_anchors(&s, AnchorKind::Ratio), Some(span));
        // y = 0 has no position on the logarithmic Y axis.
        let unplaceable = Annotation::new(AnnotationKind::Text {
            anchor: Anchor::Data { x: 1., y: 0. },
            text: RichText::plain("x", Color::BLACK, 10., ""),
            box_style: None,
            align: NoteAlign::TopLeft,
            angle_degrees: None,
        });
        assert_eq!(unplaceable.converted_anchors(&s, AnchorKind::Ratio), None);
        let mut none = s;
        none.x = AxisSpace::NONE;
        none.y = AxisSpace::NONE;
        assert_eq!(arrow.converted_anchors(&none, AnchorKind::Ratio), None);
        assert_eq!(polygon.converted_anchors(&none, AnchorKind::Data), None);
    }

    #[test]
    fn geometry_clips_lines_and_spans_and_hides_unplaceable_items() {
        let s = space();
        let line = AnnotationKind::ReferenceLine {
            axis: AnnotationAxis::X,
            value: 2.,
            style: crate::defaults::annotation_line_style(),
            label: None,
            below: false,
        };
        assert_eq!(
            geometry(&line, &s, None),
            Some(AnnotationGeometry::Line {
                a: [110., 20.],
                b: [110., 220.]
            })
        );
        let outside = AnnotationKind::ReferenceLine {
            axis: AnnotationAxis::X,
            value: 12.,
            style: crate::defaults::annotation_line_style(),
            label: None,
            below: false,
        };
        assert_eq!(geometry(&outside, &s, None), None);
        let span = AnnotationKind::Span {
            axis: AnnotationAxis::Y,
            from: 0.,
            to: 10.,
            fill: Color::BLACK,
        };
        // A non-positive edge on a log axis has no position at all.
        assert_eq!(geometry(&span, &s, None), None);
        let span = AnnotationKind::Span {
            axis: AnnotationAxis::X,
            from: -5.,
            to: 5.,
            fill: Color::BLACK,
        };
        assert_eq!(
            geometry(&span, &s, None),
            Some(AnnotationGeometry::Span(RectF {
                x: 50.,
                y: 20.,
                width: 150.,
                height: 200.
            }))
        );
        let text = AnnotationKind::Text {
            anchor: Anchor::Ratio { x: 1.1, y: 0. },
            text: text("a"),
            box_style: None,
            align: crate::defaults::note_align(),
            angle_degrees: None,
        };
        assert!(geometry(&text, &s, Some([20., 10.])).is_some());
        assert_eq!(geometry(&text, &s, Some([200., 10.])), None);
        assert_eq!(geometry(&text, &s, None), None);
        let arrow = AnnotationKind::Arrow {
            from: Anchor::Data { x: 0., y: 1. },
            to: Anchor::Data { x: 10., y: 1000. },
            style: crate::defaults::arrow_style(),
            text: None,
        };
        assert_eq!(
            geometry(&arrow, &s, None),
            Some(AnnotationGeometry::Arrow {
                from: [50., 220.],
                to: [350., 20.]
            })
        );
    }

    #[test]
    fn drags_write_values_and_anchors_back_through_the_space() {
        let mut layer = AnnotationLayer {
            visible: true,
            items: vec![
                Annotation::new(AnnotationKind::ReferenceLine {
                    axis: AnnotationAxis::X,
                    value: 2.,
                    style: crate::defaults::annotation_line_style(),
                    label: None,
                    below: false,
                }),
                Annotation::new(AnnotationKind::Span {
                    axis: AnnotationAxis::X,
                    from: 6.,
                    to: 4.,
                    fill: Color::BLACK,
                }),
                Annotation::new(AnnotationKind::Text {
                    anchor: Anchor::Data { x: 5., y: 10. },
                    text: text("note"),
                    box_style: None,
                    align: crate::defaults::note_align(),
                    angle_degrees: None,
                }),
                Annotation::new(AnnotationKind::Arrow {
                    from: Anchor::Ratio { x: 0.1, y: 0.1 },
                    to: Anchor::Ratio { x: 0.5, y: 0.5 },
                    style: crate::defaults::arrow_style(),
                    text: None,
                }),
            ],
        };
        let before = layer.clone();
        let line = element(0, None);
        assert_eq!(
            line.drag_by(&mut layer, &NoMeasure, 30., 99.),
            NudgeResult::Moved
        );
        match layer.items[0].kind {
            AnnotationKind::ReferenceLine { value, .. } => assert!((value - 3.).abs() < 1e-5),
            _ => unreachable!(),
        }
        assert!(matches!(
            line.drag_by(&mut layer, &NoMeasure, 1000., 0.),
            NudgeResult::Rejected(_)
        ));
        assert!(matches!(
            line.drag_by(&mut layer, &NoMeasure, f32::NAN, 0.),
            NudgeResult::Rejected(_)
        ));
        // A vertical line's live handles are W and E; N drives nothing.
        assert_eq!(
            line.resize_by(&mut layer, &NoMeasure, ResizeHandle::E, 30., 0.),
            NudgeResult::Moved
        );
        assert!(matches!(
            line.resize_by(&mut layer, &NoMeasure, ResizeHandle::N, 0., 30.),
            NudgeResult::Rejected(_)
        ));

        let span = element(1, None);
        assert_eq!(
            span.drag_by(&mut layer, &NoMeasure, 30., 0.),
            NudgeResult::Moved
        );
        match layer.items[1].kind {
            AnnotationKind::Span { from, to, .. } => {
                assert!((from - 7.).abs() < 1e-5 && (to - 5.).abs() < 1e-5)
            }
            _ => unreachable!(),
        }
        // `Start` is the left edge in screen order: here `to`, the smaller value.
        assert_eq!(
            span.resize_by(&mut layer, &NoMeasure, ResizeHandle::W, -30., 0.),
            NudgeResult::Moved
        );
        match layer.items[1].kind {
            AnnotationKind::Span { from, to, .. } => {
                assert!((from - 7.).abs() < 1e-5 && (to - 4.).abs() < 1e-5)
            }
            _ => unreachable!(),
        }
        assert!(matches!(
            span.drag_by(&mut layer, &NoMeasure, 400., 0.),
            NudgeResult::Rejected(_)
        ));

        let text_box = element(2, Some([40., 14.]));
        let p0 = space()
            .anchor_to_px(&Anchor::Data { x: 5., y: 10. })
            .unwrap();
        assert_eq!(
            text_box.drag_by(&mut layer, &NoMeasure, 10., -20.),
            NudgeResult::Moved
        );
        match layer.items[2].kind {
            AnnotationKind::Text { anchor, .. } => {
                let p = space().anchor_to_px(&anchor).unwrap();
                assert!((p[0] - p0[0] - 10.).abs() < 1e-3 && (p[1] - p0[1] + 20.).abs() < 1e-3);
                assert_eq!(anchor.kind(), AnchorKind::Data);
            }
            _ => unreachable!(),
        }
        // Anywhere in the panel, but not beyond it.
        assert_eq!(
            text_box.drag_by(&mut layer, &NoMeasure, 150., 0.),
            NudgeResult::Moved
        );
        assert!(matches!(
            text_box.drag_by(&mut layer, &NoMeasure, 100., 0.),
            NudgeResult::Rejected(_)
        ));

        let arrow = element(3, None);
        assert_eq!(
            arrow.drag_by(&mut layer, &NoMeasure, 10., 10.),
            NudgeResult::Moved
        );
        assert_eq!(
            arrow.resize_by(&mut layer, &NoMeasure, ResizeHandle::E, 5., -5.),
            NudgeResult::Moved
        );
        match layer.items[3].kind {
            AnnotationKind::Arrow { from, to, .. } => {
                let s = space();
                let f = s.anchor_to_px(&from).unwrap();
                let t = s.anchor_to_px(&to).unwrap();
                assert!((f[0] - 90.).abs() < 1e-3 && (f[1] - 50.).abs() < 1e-3);
                assert!((t[0] - 215.).abs() < 1e-3 && (t[1] - 125.).abs() < 1e-3);
            }
            _ => unreachable!(),
        }
        assert!(matches!(
            arrow.resize_by(&mut layer, &NoMeasure, ResizeHandle::W, -1000., 0.),
            NudgeResult::Rejected(_)
        ));
        assert_ne!(layer, before);
        layer.validate_rule().unwrap();
    }

    #[test]
    fn selection_boxes_carry_only_live_handles() {
        let layer = AnnotationLayer {
            visible: true,
            items: vec![
                Annotation::new(AnnotationKind::Span {
                    axis: AnnotationAxis::Y,
                    from: 10.,
                    to: 100.,
                    fill: Color::BLACK,
                }),
                Annotation::new(AnnotationKind::Text {
                    anchor: Anchor::Ratio { x: 0.5, y: 0.5 },
                    text: text("t"),
                    box_style: None,
                    align: crate::defaults::note_align(),
                    angle_degrees: None,
                }),
                Annotation::new(AnnotationKind::Arrow {
                    from: Anchor::Ratio { x: 0.5, y: 0.5 },
                    to: Anchor::Ratio { x: 0.2, y: 0.9 },
                    style: crate::defaults::arrow_style(),
                    text: None,
                }),
            ],
        };
        let span = element(0, None);
        let sb = span.selection_box(&layer, &NoMeasure).unwrap();
        assert_eq!(sb.handles().len(), 2);
        let top = sb.handles()[0];
        assert_eq!(
            span.hit_resize_handle(&layer, &NoMeasure, top.x + 4., top.y + 4.),
            Some(ResizeHandle::N)
        );
        assert_eq!(
            span.hit_resize_handle(&layer, &NoMeasure, sb.rect().x, sb.rect().y),
            None
        );
        let text_box = element(1, Some([10., 10.]));
        assert!(
            text_box
                .selection_box(&layer, &NoMeasure)
                .unwrap()
                .handles()
                .is_empty()
        );
        let arrow = element(2, None);
        let sb = arrow.selection_box(&layer, &NoMeasure).unwrap();
        assert_eq!(sb.handles().len(), 2);
        // `from` is to the right of `to`, so it is the E handle.
        assert_eq!(
            arrow.hit_resize_handle(&layer, &NoMeasure, 200., 120.),
            Some(ResizeHandle::E)
        );
        assert_eq!(arrow.element_id(), "annotation_2");
        let mut hidden = layer.clone();
        hidden.items[2].visible = false;
        assert!(arrow.bounds(&hidden, &NoMeasure).is_none());
    }

    #[test]
    fn validation_rejects_malformed_styles_but_not_nonfinite_values() {
        let mut layer = crate::defaults::annotation_layer();
        layer
            .items
            .push(Annotation::new(AnnotationKind::ReferenceLine {
                axis: AnnotationAxis::Y,
                value: f64::NAN,
                style: crate::defaults::annotation_line_style(),
                label: Some(text("nan")),
                below: false,
            }));
        layer.items.push(Annotation::new(AnnotationKind::Text {
            anchor: Anchor::Data {
                x: f64::INFINITY,
                y: 0.,
            },
            text: text("inf"),
            box_style: Some(crate::defaults::box_style()),
            align: crate::defaults::note_align(),
            angle_degrees: None,
        }));
        layer.validate_rule().unwrap();
        assert!(!layer.is_default());
        let mut bad = layer.clone();
        match &mut bad.items[0].kind {
            AnnotationKind::ReferenceLine { style, .. } => style.width = -1.,
            _ => unreachable!(),
        }
        assert!(bad.validate_rule().is_err());
        let mut bad = layer.clone();
        match &mut bad.items[1].kind {
            AnnotationKind::Text { text, .. } => text.font_size = 2.,
            _ => unreachable!(),
        }
        assert!(bad.validate_rule().is_err());
        let mut scaled = layer.clone();
        scaled.scale_in_place(2.);
        match (&scaled.items[1].kind, &layer.items[1].kind) {
            (
                AnnotationKind::Text {
                    text: a,
                    box_style: Some(ba),
                    anchor: aa,
                    ..
                },
                AnnotationKind::Text {
                    text: b,
                    box_style: Some(bb),
                    anchor: ab,
                    ..
                },
            ) => {
                assert_eq!(a.font_size, b.font_size * 2.);
                assert_eq!(ba.padding, bb.padding * 2.);
                assert_eq!(aa, ab);
            }
            _ => unreachable!(),
        }
    }

    #[cfg(feature = "serde")]
    #[test]
    fn annotations_round_trip_and_omit_defaults() {
        let item = Annotation::new(AnnotationKind::Span {
            axis: AnnotationAxis::X,
            from: 1.,
            to: 2.,
            fill: Color::BLACK,
        });
        let json = serde_json::to_string(&item).unwrap();
        assert!(
            !json.contains("\"id\"") && !json.contains("\"visible\""),
            "{json}"
        );
        let back: Annotation = serde_json::from_str(&json).unwrap();
        assert_eq!(back, item);
        let layer = AnnotationLayer {
            visible: false,
            items: vec![
                Annotation {
                    id: "mean".into(),
                    visible: false,
                    ..item.clone()
                },
                Annotation::new(AnnotationKind::Arrow {
                    from: Anchor::Data { x: 1., y: 2. },
                    to: Anchor::Ratio { x: 0.5, y: 0.5 },
                    style: crate::defaults::arrow_style(),
                    text: Some(text("peak")),
                }),
            ],
        };
        let json = serde_json::to_value(&layer).unwrap();
        assert_eq!(json["items"][0]["id"], "mean");
        assert_eq!(json["items"][0]["visible"], false);
        let back: AnnotationLayer = serde_json::from_value(json).unwrap();
        assert_eq!(back, layer);
        assert_eq!(
            serde_json::to_string(&crate::defaults::annotation_layer()).unwrap(),
            r#"{"visible":true}"#
        );
        // A shape round-trips with its default style omitted.
        let shape = Annotation::new(AnnotationKind::Polygon {
            vertices: vec![
                Anchor::Data { x: 1., y: 2. },
                Anchor::Ratio { x: 0.5, y: 0.5 },
                Anchor::Data { x: 3., y: 4. },
            ],
            style: crate::defaults::shape_style(),
        });
        let json = serde_json::to_value(&shape).unwrap();
        assert_eq!(
            json["kind"]["Polygon"]["style"]["fill"],
            serde_json::Value::Null
        );
        assert_eq!(json["kind"]["Polygon"]["style"]["below"], false);
        let back: Annotation = serde_json::from_value(json).unwrap();
        assert_eq!(back, shape);
        let bare: Annotation =
            serde_json::from_str(r#"{"kind":{"Rect":{"from":{"Ratio":{"x":0.1,"y":0.1}},"to":{"Ratio":{"x":0.4,"y":0.3}}}}}"#)
                .unwrap();
        assert_eq!(
            bare.kind,
            AnnotationKind::Rect {
                from: Anchor::Ratio { x: 0.1, y: 0.1 },
                to: Anchor::Ratio { x: 0.4, y: 0.3 },
                style: crate::defaults::shape_style(),
            }
        );
    }

    fn ratio_near(anchor: &Anchor, x: f32, y: f32) -> bool {
        matches!(anchor, Anchor::Ratio { x: ax, y: ay } if (ax - x).abs() < 1e-5 && (ay - y).abs() < 1e-5)
    }

    fn shape(kind: AnnotationKind) -> AnnotationLayer {
        AnnotationLayer {
            visible: true,
            items: vec![Annotation::new(kind)],
        }
    }

    /// A rectangle and an ellipse place their clipped polygons, a polygon
    /// its vertices; a shape outside the plot has no geometry; a concave
    /// shape is grabbed in its arms and not in its notch; the plot clips.
    #[test]
    fn shapes_place_clip_and_grab_inside_their_polygon() {
        let s = space();
        // The plot is x 50..350, y 20..220. A rectangle from (100, 50) to
        // (200, 150) in ratio terms.
        let rect = shape(AnnotationKind::Rect {
            from: Anchor::Ratio {
                x: 1. / 6.,
                y: 0.15,
            },
            to: Anchor::Ratio { x: 0.5, y: 0.65 },
            style: crate::defaults::shape_style(),
        });
        let e = element(0, None);
        let Some(AnnotationGeometry::Polygon(points)) = e.geometry(&rect) else {
            panic!("a rectangle places a polygon");
        };
        assert_eq!(
            points,
            vec![[100., 50.], [200., 50.], [200., 150.], [100., 150.]]
        );
        assert!(e.contains(&rect, &NoMeasure, 150., 100.));
        assert!(!e.contains(&rect, &NoMeasure, 250., 100.));
        // The bounds reach half the default border (1.5 px) past the box.
        assert_eq!(
            e.bounds(&rect, &NoMeasure),
            Some(RectF {
                x: 99.25,
                y: 49.25,
                width: 101.5,
                height: 101.5
            })
        );
        // The ellipse in the same box: its centre and its axis ends inside,
        // the box's corner outside.
        let ellipse = shape(AnnotationKind::Ellipse {
            from: Anchor::Ratio {
                x: 1. / 6.,
                y: 0.15,
            },
            to: Anchor::Ratio { x: 0.5, y: 0.65 },
            style: crate::defaults::shape_style(),
        });
        let Some(AnnotationGeometry::Polygon(points)) = e.geometry(&ellipse) else {
            panic!("an ellipse places a polygon");
        };
        assert_eq!(points.len(), ELLIPSE_SEGMENTS);
        assert!(e.contains(&ellipse, &NoMeasure, 150., 100.));
        assert!(e.contains(&ellipse, &NoMeasure, 150. + 47., 100.));
        assert!(e.contains(&ellipse, &NoMeasure, 150., 100. - 47.));
        assert!(!e.contains(&ellipse, &NoMeasure, 103., 53.));
        // A concave L: the arms hit, the notch does not.
        let l = shape(AnnotationKind::Polygon {
            vertices: vec![
                Anchor::Ratio { x: 0.0, y: 0.0 },
                Anchor::Ratio { x: 0.5, y: 0.0 },
                Anchor::Ratio { x: 0.5, y: 0.25 },
                Anchor::Ratio { x: 0.25, y: 0.25 },
                Anchor::Ratio { x: 0.25, y: 0.5 },
                Anchor::Ratio { x: 0.0, y: 0.5 },
            ],
            style: crate::defaults::shape_style(),
        });
        assert!(e.contains(&l, &NoMeasure, 60., 30.)); // the top arm
        assert!(e.contains(&l, &NoMeasure, 60., 110.)); // the left arm
        assert!(!e.contains(&l, &NoMeasure, 180., 110.)); // the notch
        // A rectangle straddling the plot's right edge is clipped to it,
        // one entirely outside places nothing.
        let straddling = shape(AnnotationKind::Rect {
            from: Anchor::Ratio { x: 0.8, y: 0.2 },
            to: Anchor::Ratio { x: 1.3, y: 0.4 },
            style: crate::defaults::shape_style(),
        });
        let Some(AnnotationGeometry::Polygon(points)) = e.geometry(&straddling) else {
            panic!("the straddling rectangle places a polygon");
        };
        assert!(points.iter().all(|p| p[0] <= 350. + 1e-3));
        assert!(points.iter().any(|p| (p[0] - 350.).abs() < 1e-3));
        let outside = shape(AnnotationKind::Rect {
            from: Anchor::Ratio { x: 1.1, y: 0.2 },
            to: Anchor::Ratio { x: 1.3, y: 0.4 },
            style: crate::defaults::shape_style(),
        });
        assert_eq!(e.geometry(&outside), None);
        // A data anchor on a chart without value axes has no geometry.
        let mut no_axes = s;
        no_axes.x = AxisSpace {
            map: AxisMap::None,
            inverted: false,
            breaks: BreakMap::IDENTITY,
        };
        no_axes.y = no_axes.x;
        let data = shape(AnnotationKind::Rect {
            from: Anchor::Data { x: 1., y: 10. },
            to: Anchor::Data { x: 3., y: 100. },
            style: crate::defaults::shape_style(),
        });
        let on_no_axes = AnnotationElement {
            space: no_axes,
            ..element(0, None)
        };
        assert_eq!(on_no_axes.geometry(&data), None);
        assert!(e.geometry(&data).is_some());
    }

    /// #799: a shape with `ShapeArea::Panel` is clipped to the panel, not
    /// the plot: it reaches into the margin, is grabbed there and dragged
    /// there; outside the panel it still places nothing. The area is kept
    /// through JSON and omitted while `Plot`.
    #[test]
    fn panel_shapes_reach_into_the_margin() {
        let e = element(0, None);
        // The plot is x 50..350, y 20..220 in a 400 x 300 panel. A frame
        // round the bottom axis' labels: x 100..200, y 230..260.
        let frame = |area: ShapeArea| {
            shape(AnnotationKind::Rect {
                from: Anchor::Ratio {
                    x: 1. / 6.,
                    y: 1.05,
                },
                to: Anchor::Ratio { x: 0.5, y: 1.2 },
                style: ShapeStyle::new().with_area(area),
            })
        };
        assert_eq!(e.geometry(&frame(ShapeArea::Plot)), None);
        let panel = frame(ShapeArea::Panel);
        let Some(AnnotationGeometry::Polygon(points)) = e.geometry(&panel) else {
            panic!("a panel rectangle in the margin places a polygon");
        };
        let near = |a: &[[f32; 2]], b: &[[f32; 2]]| {
            a.len() == b.len()
                && a.iter()
                    .zip(b)
                    .all(|(p, q)| (p[0] - q[0]).abs() < 1e-3 && (p[1] - q[1]).abs() < 1e-3)
        };
        assert!(
            near(
                &points,
                &[[100., 230.], [200., 230.], [200., 260.], [100., 260.]]
            ),
            "{points:?}"
        );
        assert!(e.contains(&panel, &NoMeasure, 150., 245.));
        // A shape from the plot into the right margin keeps its margin
        // part, and is cut at the panel's edge.
        let straddling = shape(AnnotationKind::Ellipse {
            from: Anchor::Ratio { x: 0.8, y: 0.2 },
            to: Anchor::Ratio { x: 1.5, y: 0.4 },
            style: ShapeStyle::new().with_area(ShapeArea::Panel),
        });
        let Some(AnnotationGeometry::Polygon(points)) = e.geometry(&straddling) else {
            panic!("the straddling ellipse places a polygon");
        };
        assert!(points.iter().any(|p| p[0] > 350. + 10.));
        assert!(points.iter().all(|p| p[0] <= 400. + 1e-3));
        assert!(e.contains(&straddling, &NoMeasure, 380., 80.));
        // Wholly outside the panel: nothing.
        let outside = shape(AnnotationKind::Polygon {
            vertices: vec![
                Anchor::Ratio { x: 1.4, y: 0.1 },
                Anchor::Ratio { x: 1.6, y: 0.1 },
                Anchor::Ratio { x: 1.5, y: 0.3 },
            ],
            style: ShapeStyle::new().with_area(ShapeArea::Panel),
        });
        assert_eq!(e.geometry(&outside), None);
        // A drag that keeps the frame in the margin is taken; with `Plot`
        // the same frame would have nothing to drag.
        let mut moved = panel.clone();
        assert_eq!(
            e.drag_by(&mut moved, &NoMeasure, 10., 5.),
            NudgeResult::Moved
        );
        let Some(AnnotationGeometry::Polygon(points)) = e.geometry(&moved) else {
            panic!("the dragged frame still places");
        };
        assert!(near(&points[..1], &[[110., 235.]]), "{points:?}");
        #[cfg(feature = "serde")]
        {
            let json = serde_json::to_value(&panel.items[0]).unwrap();
            assert_eq!(json["kind"]["Rect"]["style"]["area"], "Panel");
            let back: Annotation = serde_json::from_value(json).unwrap();
            assert_eq!(back, panel.items[0]);
            let plot = serde_json::to_value(&frame(ShapeArea::Plot).items[0]).unwrap();
            assert!(
                plot["kind"]["Rect"]["style"].get("area").is_none(),
                "{plot}"
            );
        }
    }

    /// Whole-shape drags move every anchor by the delta through the space,
    /// a box handle moves its side only, a vertex handle one vertex; a drag
    /// that would leave nothing inside the plot is rejected unchanged.
    #[test]
    fn shape_drags_move_anchors_sides_and_vertices() {
        let e = element(0, None);
        let mut rect = shape(AnnotationKind::Rect {
            from: Anchor::Ratio {
                x: 1. / 6.,
                y: 0.15,
            },
            to: Anchor::Data { x: 5., y: 10. },
            style: crate::defaults::shape_style(),
        });
        let before = rect.clone();
        assert_eq!(
            e.drag_by(&mut rect, &NoMeasure, 30., 20.),
            NudgeResult::Moved
        );
        let AnnotationKind::Rect { from, to, .. } = &rect.items[0].kind else {
            unreachable!()
        };
        assert!(ratio_near(from, 0.2666667, 0.25), "{from:?}");
        let Anchor::Data { x, .. } = to else {
            panic!("the data anchor keeps its kind")
        };
        assert!((x - 6.).abs() < 1e-6, "{x}");
        // The east handle moves the side at the larger x: the data anchor.
        let mut sided = before.clone();
        assert_eq!(
            e.resize_by(&mut sided, &NoMeasure, ResizeHandle::E, 30., 20.),
            NudgeResult::Moved
        );
        let AnnotationKind::Rect { from, to, .. } = &sided.items[0].kind else {
            unreachable!()
        };
        assert_eq!(
            *from,
            Anchor::Ratio {
                x: 1. / 6.,
                y: 0.15
            }
        );
        let Anchor::Data { x, y } = to else {
            panic!("the data anchor keeps its kind")
        };
        assert!((x - 6.).abs() < 1e-6 && (y - 10.).abs() < 1e-4, "{x} {y}");
        // The north-west corner moves the ratio anchor in both axes.
        let mut cornered = before.clone();
        assert_eq!(
            e.resize_by(&mut cornered, &NoMeasure, ResizeHandle::NW, 30., 20.),
            NudgeResult::Moved
        );
        let AnnotationKind::Rect { from, to, .. } = &cornered.items[0].kind else {
            unreachable!()
        };
        assert!(ratio_near(from, 0.2666667, 0.25), "{from:?}");
        assert_eq!(*to, Anchor::Data { x: 5., y: 10. });
        // A polygon's vertex handle moves that vertex only.
        let mut poly = shape(AnnotationKind::Polygon {
            vertices: vec![
                Anchor::Ratio { x: 0.1, y: 0.1 },
                Anchor::Ratio { x: 0.5, y: 0.1 },
                Anchor::Ratio { x: 0.5, y: 0.5 },
            ],
            style: crate::defaults::shape_style(),
        });
        assert_eq!(e.hit_vertex(&poly, 200., 120.), Some(2));
        assert_eq!(e.hit_vertex(&poly, 150., 150.), None);
        assert_eq!(e.hit_resize_handle(&poly, &NoMeasure, 200., 120.), None);
        let moved = AnnotationElement {
            handle: Some(AnnotationHandle::Vertex(2)),
            ..e.clone()
        };
        assert_eq!(poly.nudge(moved, &NoMeasure, 30., 20.), NudgeResult::Moved);
        let AnnotationKind::Polygon { vertices, .. } = &poly.items[0].kind else {
            unreachable!()
        };
        assert_eq!(vertices[0], Anchor::Ratio { x: 0.1, y: 0.1 });
        assert!(ratio_near(&vertices[2], 0.6, 0.6), "{:?}", vertices[2]);
        assert_eq!(poly.validate_rule(), Ok(()));
        // Off the plot entirely: rejected and unchanged.
        let mut far = before.clone();
        assert!(matches!(
            e.drag_by(&mut far, &NoMeasure, 1000., 0.),
            NudgeResult::Rejected(_)
        ));
        assert_eq!(far, before);
        // Two vertices are not a polygon.
        let two = shape(AnnotationKind::Polygon {
            vertices: vec![
                Anchor::Ratio { x: 0.1, y: 0.1 },
                Anchor::Ratio { x: 0.5, y: 0.1 },
            ],
            style: crate::defaults::shape_style(),
        });
        assert_eq!(two.validate_rule(), Err(crate::RuleKind::AnnotationPolygon));
    }

    fn aligned(align: NoteAlign) -> AnnotationKind {
        AnnotationKind::Text {
            anchor: Anchor::Ratio { x: 1., y: 1. },
            text: text("λ / nm"),
            box_style: None,
            align,
            angle_degrees: None,
        }
    }

    /// A text block's alignment (#258): its box placed by the alignment on
    /// its anchor, hit and outlined as one box with no handles, dragged by
    /// its anchor with the alignment kept, and drawing nothing hidden.
    #[test]
    fn an_aligned_text_places_hits_drags_and_hides() {
        let s = space();
        let size = [40., 14.];
        // The plot is x 50..350, y 20..220; the anchor its lower-right
        // corner.
        for (align, x, y) in [
            (NoteAlign::BottomRight, 310., 206.),
            (NoteAlign::TopLeft, 350., 220.),
            (NoteAlign::Center, 330., 213.),
            (NoteAlign::Right, 310., 213.),
            (NoteAlign::Bottom, 330., 206.),
        ] {
            assert_eq!(
                geometry(&aligned(align), &s, Some(size)),
                Some(AnnotationGeometry::Text(RectF {
                    x,
                    y,
                    width: 40.,
                    height: 14.,
                })),
                "{align:?}"
            );
        }
        let mut layer = shape(aligned(NoteAlign::BottomRight));
        let e = element(0, Some(size));
        let drawn = RectF {
            x: 310.,
            y: 206.,
            width: 40.,
            height: 14.,
        };
        assert_eq!(e.bounds(&layer, &NoMeasure), Some(drawn));
        assert!(e.contains(&layer, &NoMeasure, 330., 213.));
        assert!(!e.contains(&layer, &NoMeasure, 100., 100.));
        assert!(!e.outlines_parts(&layer));
        let selection = e.selection_box(&layer, &NoMeasure).unwrap();
        assert!(selection.handles().is_empty(), "a text box has no handles");
        // A drag moves the anchor and keeps the alignment; one off the
        // panel is refused.
        assert_eq!(
            e.drag_by(&mut layer, &NoMeasure, -100., -50.),
            NudgeResult::Moved
        );
        let AnnotationKind::Text { anchor, align, .. } = &layer.items[0].kind else {
            unreachable!()
        };
        assert!(ratio_near(anchor, 2. / 3., 0.75), "{anchor:?}");
        assert_eq!(*align, NoteAlign::BottomRight);
        let before = layer.clone();
        assert!(matches!(
            e.drag_by(&mut layer, &NoMeasure, 1000., 0.),
            NudgeResult::Rejected(_)
        ));
        assert_eq!(layer, before);
        // Hidden: no geometry, no bounds.
        layer.items[0].visible = false;
        assert_eq!(e.geometry(&layer), None);
        assert_eq!(e.bounds(&layer, &NoMeasure), None);
    }

    /// The corner-note helper (#258) places an ordinary text item at a
    /// corner or an edge of the plot, its block inside it.
    #[test]
    fn a_corner_note_is_an_aligned_text_item() {
        let mut config = crate::defaults::config();
        assert_eq!(
            config
                .annotations
                .add_corner_note(text("λ / nm"), NoteAlign::BottomRight),
            0
        );
        assert_eq!(
            config
                .annotations
                .add_corner_note(text("λ / Å"), NoteAlign::Top),
            1
        );
        let placed: Vec<(Anchor, NoteAlign, String)> = config
            .annotations
            .items
            .iter()
            .map(|item| match &item.kind {
                AnnotationKind::Text {
                    anchor,
                    align,
                    text,
                    box_style: None,
                    angle_degrees: _,
                } => (
                    *anchor,
                    *align,
                    text.segments.iter().map(|s| s.text).collect(),
                ),
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(
            placed,
            [
                (
                    Anchor::Ratio { x: 1., y: 1. },
                    NoteAlign::BottomRight,
                    "λ / nm".to_string()
                ),
                (
                    Anchor::Ratio { x: 0.5, y: 0. },
                    NoteAlign::Top,
                    "λ / Å".to_string()
                ),
            ]
        );
        assert!(config.annotations.items.iter().all(|item| item.visible));
        assert_eq!(config.annotations.validate_rule(), Ok(()));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn a_text_alignment_round_trips_and_the_default_is_omitted() {
        let item = Annotation::new(aligned(NoteAlign::BottomRight));
        let json = serde_json::to_value(&item).unwrap();
        assert_eq!(json["kind"]["Text"]["align"], "BottomRight");
        let back: Annotation = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(back, item);
        assert_eq!(serde_json::to_value(&back).unwrap(), json);
        // A top-left block writes no alignment, so a document written
        // before #258 reads and writes back unchanged.
        let plain = Annotation::new(aligned(NoteAlign::TopLeft));
        let json = serde_json::to_value(&plain).unwrap();
        assert!(json["kind"]["Text"].get("align").is_none());
        let back: Annotation = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(back, plain);
        assert_eq!(serde_json::to_value(&back).unwrap(), json);
    }
}

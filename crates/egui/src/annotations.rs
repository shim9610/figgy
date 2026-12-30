//! Annotation items of a [`Plot`](crate::Plot): text, notes, reference
//! lines, spans and arrows, used as egui_plot's are and drawn on figgy's
//! annotation layer.
//!
//! The plot writes them into its chart's annotation layer when they change.
//! The user can select an annotation and drag it (or the ends of a span,
//! a line's value or an arrow's end points); the moved position stays in
//! the plot, across restyles, until the host changes that plot's
//! annotations, and [`PlotResponse::selected_annotation`] names the
//! selected one.
//!
//! [`PlotResponse::selected_annotation`]: crate::PlotResponse::selected_annotation

use std::hash::{Hash, Hasher};

use renderer::text::RichText;
use renderer::{
    Anchor, Annotation, AnnotationAxis, AnnotationKind, AnnotationLineStyle, ArrowStyle, BoxStyle,
    Color, Config, NoteAlign,
};

use crate::items::{LineStyle, color};

/// The axis a [`Span`] runs along.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Axis {
    /// A span of x values, filling the plot's height.
    #[default]
    X,
    /// A span of y values, filling the plot's width.
    Y,
}

impl Axis {
    fn figgy(self) -> AnnotationAxis {
        match self {
            Self::X => AnnotationAxis::X,
            Self::Y => AnnotationAxis::Y,
        }
    }
}

/// Text at a data position.
///
/// `anchor` picks the point of the text that sits on the position, as in
/// egui_plot (`Align2::CENTER_CENTER` by default).
#[derive(Clone, Debug)]
pub struct Text {
    name: String,
    position: [f64; 2],
    text: String,
    color: Option<egui::Color32>,
    anchor: egui::Align2,
    font_size: Option<f32>,
}

impl Text {
    /// `text` at `position` (`[x, y]` in data coordinates).
    pub fn new(name: impl Into<String>, position: [f64; 2], text: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            position,
            text: text.into(),
            color: None,
            anchor: egui::Align2::CENTER_CENTER,
            font_size: None,
        }
    }

    /// The text colour; by default the plot's text colour.
    pub fn color(mut self, color: impl Into<egui::Color32>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// Which point of the text sits on the position.
    pub fn anchor(mut self, anchor: egui::Align2) -> Self {
        self.anchor = anchor;
        self
    }

    /// The font size in points; by default the plot's text size.
    pub fn font_size(mut self, font_size: f32) -> Self {
        self.font_size = Some(font_size);
        self
    }
}

/// A boxed note: text in a padded frame at a data position.
#[derive(Clone, Debug)]
pub struct Note {
    text: Text,
    fill: Option<egui::Color32>,
    border: Option<egui::Color32>,
}

impl Note {
    /// A note reading `text` whose top-left corner sits at `position`
    /// (`[x, y]` in data coordinates).
    pub fn new(name: impl Into<String>, position: [f64; 2], text: impl Into<String>) -> Self {
        Self {
            text: Text::new(name, position, text).anchor(egui::Align2::LEFT_TOP),
            fill: None,
            border: None,
        }
    }

    /// The text colour; by default the plot's text colour.
    pub fn color(mut self, color: impl Into<egui::Color32>) -> Self {
        self.text = self.text.color(color);
        self
    }

    /// Which point of the box sits on the position.
    pub fn anchor(mut self, anchor: egui::Align2) -> Self {
        self.text = self.text.anchor(anchor);
        self
    }

    /// The font size in points.
    pub fn font_size(mut self, font_size: f32) -> Self {
        self.text = self.text.font_size(font_size);
        self
    }

    /// The box's fill; by default the legend's background.
    pub fn fill(mut self, fill: impl Into<egui::Color32>) -> Self {
        self.fill = Some(fill.into());
        self
    }

    /// The box's border colour; by default the legend's border.
    pub fn border(mut self, border: impl Into<egui::Color32>) -> Self {
        self.border = Some(border.into());
        self
    }
}

/// The stroke of a reference line.
#[derive(Clone, Debug, PartialEq)]
struct Stroke {
    color: Option<egui::Color32>,
    width: f32,
    style: LineStyle,
}

impl Default for Stroke {
    fn default() -> Self {
        Self {
            color: None,
            width: 1.0,
            style: LineStyle::Solid,
        }
    }
}

macro_rules! reference_line {
    ($(#[$doc:meta])* $name:ident, $axis:expr, $value:literal) => {
        $(#[$doc])*
        #[derive(Clone, Debug)]
        pub struct $name {
            name: String,
            value: f64,
            stroke: Stroke,
            label: Option<String>,
        }

        impl $name {
            #[doc = concat!("A line at ", $value, " = `value`.")]
            pub fn new(name: impl Into<String>, value: impl Into<f64>) -> Self {
                Self {
                    name: name.into(),
                    value: value.into(),
                    stroke: Stroke::default(),
                    label: None,
                }
            }

            /// The line's colour; by default the plot's text colour.
            pub fn color(mut self, color: impl Into<egui::Color32>) -> Self {
                self.stroke.color = Some(color.into());
                self
            }

            /// The line's width in points.
            pub fn width(mut self, width: f32) -> Self {
                self.stroke.width = width;
                self
            }

            /// The line's dash style.
            pub fn style(mut self, style: LineStyle) -> Self {
                self.stroke.style = style;
                self
            }

            /// A label at the line's end.
            pub fn label(mut self, label: impl Into<String>) -> Self {
                self.label = Some(label.into());
                self
            }

            fn axis() -> AnnotationAxis {
                $axis
            }
        }
    };
}

reference_line!(
    /// A horizontal line across the plot at a y value.
    HLine,
    AnnotationAxis::Y,
    "y"
);
reference_line!(
    /// A vertical line across the plot at an x value.
    VLine,
    AnnotationAxis::X,
    "x"
);

/// A shaded band between two values of one axis, across the whole plot,
/// drawn below the data.
#[derive(Clone, Debug)]
pub struct Span {
    name: String,
    range: [f64; 2],
    axis: Axis,
    fill: Option<egui::Color32>,
}

impl Span {
    /// The x values in `range` (see [`Self::axis`]).
    pub fn new(name: impl Into<String>, range: impl Into<std::ops::RangeInclusive<f64>>) -> Self {
        let range = range.into();
        Self {
            name: name.into(),
            range: [*range.start(), *range.end()],
            axis: Axis::X,
            fill: None,
        }
    }

    /// The axis the range is on.
    pub fn axis(mut self, axis: Axis) -> Self {
        self.axis = axis;
        self
    }

    /// The fill; by default the plot's text colour, faint.
    pub fn fill(mut self, fill: impl Into<egui::Color32>) -> Self {
        self.fill = Some(fill.into());
        self
    }
}

/// Arrows from origins to tips, in data coordinates, as egui_plot's
/// `Arrows` are: one arrow per pair, as many as the shorter list holds.
#[derive(Clone, Debug)]
pub struct Arrows<'a> {
    name: String,
    origins: &'a [[f64; 2]],
    tips: &'a [[f64; 2]],
    color: Option<egui::Color32>,
    width: f32,
    tip_length: Option<f32>,
}

impl<'a> Arrows<'a> {
    /// The arrows from each of `origins` to the tip at the same index.
    pub fn new(name: impl Into<String>, origins: &'a [[f64; 2]], tips: &'a [[f64; 2]]) -> Self {
        Self {
            name: name.into(),
            origins,
            tips,
            color: None,
            width: 1.0,
            tip_length: None,
        }
    }

    /// The arrows' colour; by default the plot's text colour.
    pub fn color(mut self, color: impl Into<egui::Color32>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// The shaft width in points.
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// The head's length in points.
    pub fn tip_length(mut self, tip_length: f32) -> Self {
        self.tip_length = Some(tip_length);
        self
    }
}

/// One annotation item of a frame.
#[derive(Clone, Debug)]
pub(crate) enum Mark<'a> {
    Text(Text),
    Note(Note),
    HLine(HLine),
    VLine(VLine),
    Span(Span),
    Arrows(Arrows<'a>),
}

/// The plot's text style: the tick labels' colour, size and font, and the
/// legend's box.
pub(crate) struct Ink<'c> {
    pub(crate) color: Color,
    pub(crate) font_size: f32,
    pub(crate) font: &'c str,
    pub(crate) fill: Color,
    pub(crate) border: Color,
    pub(crate) pixels_per_point: f32,
    /// Positions are fractions of the plot area.
    pub(crate) ratio: bool,
}

impl Ink<'_> {
    fn text(&self, text: &str, color: Option<egui::Color32>, font_size: Option<f32>) -> RichText {
        RichText::plain(
            text,
            color.map_or(self.color, crate::items::color),
            font_size.map_or(self.font_size, |size| size * self.pixels_per_point),
            self.font,
        )
    }

    fn line(&self, stroke: &Stroke) -> AnnotationLineStyle {
        AnnotationLineStyle::new()
            .with_color(stroke.color.map_or(self.color, color))
            .with_width(stroke.width * self.pixels_per_point)
            .with_style(stroke.style.preset())
    }
}

fn align(anchor: egui::Align2) -> NoteAlign {
    use egui::Align;
    match (anchor.x(), anchor.y()) {
        (Align::Min, Align::Min) => NoteAlign::TopLeft,
        (Align::Center, Align::Min) => NoteAlign::Top,
        (Align::Max, Align::Min) => NoteAlign::TopRight,
        (Align::Min, Align::Center) => NoteAlign::Left,
        (Align::Center, Align::Center) => NoteAlign::Center,
        (Align::Max, Align::Center) => NoteAlign::Right,
        (Align::Min, Align::Max) => NoteAlign::BottomLeft,
        (Align::Center, Align::Max) => NoteAlign::Bottom,
        (Align::Max, Align::Max) => NoteAlign::BottomRight,
    }
}

impl Ink<'_> {
    fn anchor(&self, [x, y]: [f64; 2]) -> Anchor {
        if self.ratio {
            Anchor::Ratio {
                x: x as f32,
                y: y as f32,
            }
        } else {
            Anchor::Data { x, y }
        }
    }
}

impl Mark<'_> {
    /// The item's annotations, appended to `out` with their ids (the item's
    /// name, and the arrow's index for [`Arrows`]).
    fn write(&self, ink: &Ink<'_>, out: &mut Vec<Annotation>) {
        let text = |text: &Text, box_style: Option<BoxStyle>| AnnotationKind::Text {
            anchor: ink.anchor(text.position),
            text: ink.text(&text.text, text.color, text.font_size),
            box_style,
            align: align(text.anchor),
            angle_degrees: None,
        };
        match self {
            Self::Text(item) => {
                out.push(Annotation::new(text(item, None)).with_id(item.name.clone()));
            }
            Self::Note(note) => {
                let frame = BoxStyle::new()
                    .with_fill(note.fill.map_or(ink.fill, color))
                    .with_border_color(note.border.map_or(ink.border, color))
                    .with_border_width(ink.pixels_per_point)
                    .with_padding(4.0 * ink.pixels_per_point);
                out.push(
                    Annotation::new(text(&note.text, Some(frame))).with_id(note.text.name.clone()),
                );
            }
            Self::HLine(line) => out.push(reference(
                &line.name,
                HLine::axis(),
                line.value,
                ink.line(&line.stroke),
                line.label
                    .as_deref()
                    .map(|label| ink.text(label, line.stroke.color, None)),
            )),
            Self::VLine(line) => out.push(reference(
                &line.name,
                VLine::axis(),
                line.value,
                ink.line(&line.stroke),
                line.label
                    .as_deref()
                    .map(|label| ink.text(label, line.stroke.color, None)),
            )),
            Self::Span(span) => {
                let fill = span.fill.map_or_else(
                    || {
                        let mut faint = ink.color;
                        faint.a *= 0.12;
                        faint
                    },
                    color,
                );
                out.push(
                    Annotation::new(AnnotationKind::Span {
                        axis: span.axis.figgy(),
                        from: span.range[0],
                        to: span.range[1],
                        fill,
                    })
                    .with_id(span.name.clone()),
                );
            }
            Self::Arrows(arrows) => {
                let line = ink.line(&Stroke {
                    color: arrows.color,
                    width: arrows.width,
                    style: LineStyle::Solid,
                });
                let mut style = ArrowStyle::new().with_line(line);
                if let Some(length) = arrows.tip_length {
                    let width = style.head_width / style.head_length.max(f32::EPSILON);
                    style = style
                        .with_head_length(length * ink.pixels_per_point)
                        .with_head_width(length * width * ink.pixels_per_point);
                }
                for (index, (from, to)) in arrows.origins.iter().zip(arrows.tips).enumerate() {
                    out.push(
                        Annotation::new(AnnotationKind::Arrow {
                            from: ink.anchor(*from),
                            to: ink.anchor(*to),
                            style: style.clone(),
                            text: None,
                        })
                        .with_id(format!("{}#{index}", arrows.name)),
                    );
                }
            }
        }
    }

    /// Hashes what the item writes into the document.
    pub(crate) fn hash<H: Hasher>(&self, hasher: &mut H) {
        std::mem::discriminant(self).hash(hasher);
        match self {
            Self::Text(item) => hash_text(item, hasher),
            Self::Note(note) => {
                hash_text(&note.text, hasher);
                note.fill.hash(hasher);
                note.border.hash(hasher);
            }
            Self::HLine(line) => {
                line.name.hash(hasher);
                line.value.to_bits().hash(hasher);
                hash_stroke(&line.stroke, hasher);
                line.label.hash(hasher);
            }
            Self::VLine(line) => {
                line.name.hash(hasher);
                line.value.to_bits().hash(hasher);
                hash_stroke(&line.stroke, hasher);
                line.label.hash(hasher);
            }
            Self::Span(span) => {
                span.name.hash(hasher);
                span.range.map(f64::to_bits).hash(hasher);
                span.axis.hash(hasher);
                span.fill.hash(hasher);
            }
            Self::Arrows(arrows) => {
                arrows.name.hash(hasher);
                arrows.origins.len().hash(hasher);
                for point in arrows.origins.iter().chain(arrows.tips) {
                    point.map(f64::to_bits).hash(hasher);
                }
                arrows.color.hash(hasher);
                arrows.width.to_bits().hash(hasher);
                arrows.tip_length.map(f32::to_bits).hash(hasher);
            }
        }
    }
}

fn hash_text<H: Hasher>(text: &Text, hasher: &mut H) {
    text.name.hash(hasher);
    text.position.map(f64::to_bits).hash(hasher);
    text.text.hash(hasher);
    text.color.hash(hasher);
    align(text.anchor)
        .fractions()
        .map(f32::to_bits)
        .hash(hasher);
    text.font_size.map(f32::to_bits).hash(hasher);
}

fn hash_stroke<H: Hasher>(stroke: &Stroke, hasher: &mut H) {
    stroke.color.hash(hasher);
    stroke.width.to_bits().hash(hasher);
    stroke.style.hash(hasher);
}

fn reference(
    name: &str,
    axis: AnnotationAxis,
    value: f64,
    style: AnnotationLineStyle,
    label: Option<RichText>,
) -> Annotation {
    Annotation::new(AnnotationKind::ReferenceLine {
        axis,
        value,
        style,
        label,
        below: false,
    })
    .with_id(name.to_owned())
}

/// Writes `marks` as `config`'s annotation layer, in the colour and font of
/// its tick labels, with notes boxed as its legend is.
///
/// With `ratio`, positions are fractions of the plot area (`[0, 0]` its
/// top-left corner): the anchors polar axes draw.
pub(crate) fn write_layer(
    config: &mut Config,
    marks: &[Mark<'_>],
    pixels_per_point: f32,
    ratio: bool,
) {
    config.annotations.visible = true;
    config.annotations.items = layer_for(config, marks, pixels_per_point, ratio);
}

/// The annotations `marks` write in `config`'s ink.
pub(crate) fn layer_for(
    config: &Config,
    marks: &[Mark<'_>],
    pixels_per_point: f32,
    ratio: bool,
) -> Vec<Annotation> {
    let labels = &config.left_y.label_style;
    let ink = Ink {
        color: labels.color,
        font_size: labels.font_size,
        font: &labels.label_font,
        fill: config.legend.bg_color,
        border: config.legend.border_color,
        pixels_per_point,
        ratio,
    };
    layer_items(marks, &ink)
}

/// The annotations `marks` write in `ink`.
pub(crate) fn layer_items(marks: &[Mark<'_>], ink: &Ink<'_>) -> Vec<Annotation> {
    let mut items = Vec::new();
    for mark in marks {
        mark.write(ink, &mut items);
    }
    items
}

/// Copies each annotation's place (its anchor, value, span or end points)
/// from `placed` into `written`, item by item where the ids match: a
/// restyle rewrites the ink and font and keeps what the user dragged.
pub(crate) fn keep_places(placed: &[Annotation], written: &mut [Annotation]) {
    for (old, new) in placed.iter().zip(written.iter_mut()) {
        if old.id != new.id {
            continue;
        }
        match (&old.kind, &mut new.kind) {
            (AnnotationKind::Text { anchor: was, .. }, AnnotationKind::Text { anchor, .. }) => {
                *anchor = *was;
            }
            (
                AnnotationKind::ReferenceLine { value: was, .. },
                AnnotationKind::ReferenceLine { value, .. },
            ) => *value = *was,
            (
                AnnotationKind::Span {
                    from: was_from,
                    to: was_to,
                    ..
                },
                AnnotationKind::Span { from, to, .. },
            ) => {
                *from = *was_from;
                *to = *was_to;
            }
            (
                AnnotationKind::Arrow {
                    from: was_from,
                    to: was_to,
                    ..
                },
                AnnotationKind::Arrow { from, to, .. },
            ) => {
                *from = *was_from;
                *to = *was_to;
            }
            _ => {}
        }
    }
}

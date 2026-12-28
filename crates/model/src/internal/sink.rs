//! The placement contract between an element and its consumers.
//!
//! Drawing has three stages: placement (what is drawn where, with which
//! arguments), coverage (which pixels a glyph, stroke or fill paints) and the
//! pixels. Every chart element has exactly one placement function, its
//! `emit`, which hands each placed part to a [`Sink`]. The renderer's canvas
//! sink turns the parts into pixels; the model's sinks in [`crate::select`]
//! turn the same parts into the element's bounds, its hit test and its
//! selection box. A second placement for the same element has nothing to
//! plug into, so drawn and interaction geometry cannot diverge.
//!
//! There is no intermediate shape list: an emit calls the sink part by part,
//! and a sink keeps only what its answer needs.

use crate::color::Color;
use crate::config::ColorBarOptions;
use crate::layout::{RectF, TitlePlacement};
use crate::text::{RichText, TextExtents};

/// The z position of a part relative to the data: the renderer's compositor
/// draws every `Below` part, then the data, then every `Above` part, and on a
/// layered document the `Below` parts and data of every panel before the
/// `Above` parts of any panel. An element declares the slot of each part
/// where it emits it; the geometry sinks ignore it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    /// Under the data: the space background, grid lines, polar rings and
    /// spokes, annotation spans.
    Below,
    /// Over the data: axis lines and ticks, tick labels, titles, the legend,
    /// the colourbar, annotation lines, arrows and text. The renderer draws
    /// the selection box over this slot itself; no element emits it.
    Above,
}

/// The text of a placed block: a single-style string, a rich text, or a
/// rich text drawn at `scale` times its stored sizes.
#[derive(Clone, Copy, Debug)]
pub enum TextRef<'a> {
    Plain {
        text: &'a str,
        family: &'a str,
        size: f32,
        color: Color,
    },
    Rich(&'a RichText),
    /// A rich text drawn `scale` times as large as it is stored: its size
    /// and every segment's own size multiplied, an appearance choice of the
    /// element that places it (a Feynman series' `style.label_scale`). The
    /// stored text keeps its sizes; the extents of the [`PlacedText`] are
    /// the scaled ones, and a sink draws it as the rich text with its sizes
    /// multiplied by `scale`.
    ScaledRich {
        text: &'a RichText,
        scale: f32,
    },
}

impl<'a> TextRef<'a> {
    /// The rich text and the factor it is drawn at: `1` for
    /// [`Self::Rich`], `None` for [`Self::Plain`].
    pub fn rich(&self) -> Option<(&'a RichText, f32)> {
        match *self {
            Self::Plain { .. } => None,
            Self::Rich(text) => Some((text, 1.0)),
            Self::ScaledRich { text, scale } => Some((text, scale)),
        }
    }
}

/// One placed block of text: its text, the baseline origin of its first
/// line, its measured extents and an optional rotation about a centre, in
/// degrees. The emit measures once; every sink reads the same extents.
#[derive(Clone, Copy, Debug)]
pub struct PlacedText<'a> {
    pub text: TextRef<'a>,
    pub origin: (f32, f32),
    pub extents: TextExtents,
    pub rotation: Option<(f32, (f32, f32))>,
    /// A stroke around every glyph and rule of the block, drawn under its
    /// fill (#357); `None` draws none. Decided per draw, never stored. The
    /// extents and [`Self::rect`] do not include it, so hit boxes stay
    /// those of the text.
    pub outline: Option<TextOutline>,
}

/// The outline of a [`PlacedText`] (#357): its colour and how far it
/// reaches past the glyphs' edges, logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextOutline {
    pub color: Color,
    pub width: f32,
}

impl PlacedText<'_> {
    /// The axis-aligned screen rectangle of the block, rotation applied.
    pub fn rect(&self) -> RectF {
        let (rotation_degrees, rotation_center) = self.rotation.unwrap_or((0.0, self.origin));
        TitlePlacement {
            origin: self.origin,
            rotation_center,
            rotation_degrees,
        }
        .rect(self.extents)
    }
}

/// How a segment is stroked. `tag` is the stable element tag the renderer's
/// sketch stroker seeds its wobble from (`"axis_left"`, `"tick_bottom_3"`).
#[derive(Clone, Copy, Debug)]
pub struct StrokeStyle<'a> {
    pub width: f32,
    pub color: Color,
    pub dash: &'a [f32],
    pub tag: &'a str,
}

/// One segment of a stroked path ([`Sink::path`]), in placement
/// coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathSegment {
    /// Start a subpath.
    Move((f32, f32)),
    /// A straight segment to the point.
    Line((f32, f32)),
    /// A cubic Bézier segment: two control points, then the end point.
    Cubic((f32, f32), (f32, f32), (f32, f32)),
    /// Close the subpath.
    Close,
}

impl PathSegment {
    /// The points the segment names, control points included, in order.
    pub fn points(&self) -> impl Iterator<Item = [f32; 2]> {
        let (n, pts) = match *self {
            PathSegment::Move(p) | PathSegment::Line(p) => (1, [p, p, p]),
            PathSegment::Cubic(c1, c2, p) => (3, [c1, c2, p]),
            PathSegment::Close => (0, [(0.0, 0.0); 3]),
        };
        pts.into_iter().take(n).map(|p| [p.0, p.1])
    }
}

/// A rectangle's border, stroked centred on its edge.
#[derive(Clone, Copy, Debug)]
pub struct Border<'a> {
    pub color: Color,
    pub width: f32,
    pub tag: &'a str,
}

/// A consumer of placed parts. The renderer's canvas sink paints them; the
/// model's sinks compute bounds, containment and selection boxes from them.
pub trait Sink {
    fn text(&mut self, slot: Slot, text: &PlacedText<'_>);
    fn stroke(&mut self, slot: Slot, a: [f32; 2], b: [f32; 2], style: &StrokeStyle<'_>);
    /// A rectangle with an optional fill and an optional border. Both `None`
    /// places a rectangle that paints nothing, such as the data area.
    fn rect(&mut self, slot: Slot, rect: RectF, fill: Option<Color>, border: Option<Border<'_>>);
    fn triangle(&mut self, slot: Slot, points: [[f32; 2]; 3], color: Color);
    /// A stroked path of straight and cubic segments, each subpath starting
    /// with a [`PathSegment::Move`]: stroked as one path, so a dash pattern
    /// runs along it without restarting at a segment. A Feynman
    /// propagator's arc, wave or coil (#234).
    fn path(&mut self, slot: Slot, segments: &[PathSegment], style: &StrokeStyle<'_>);
    /// A closed polygon through `points` (at least three, in drawing
    /// order) with an optional fill and an optional border stroked along
    /// its edges: a shape annotation.
    fn polygon(
        &mut self,
        slot: Slot,
        points: &[[f32; 2]],
        fill: Option<Color>,
        border: Option<&StrokeStyle<'_>>,
    );
    /// The colourbar strip: `rect` is its placement, the colour bands inside
    /// it are coverage the canvas sink paints from `bar`.
    fn ramp(&mut self, slot: Slot, rect: RectF, bar: &ColorBarOptions);
    /// A picture (#830): the PNG file `png` stretched over `rect`, drawn
    /// only inside `clip`. A sink that paints no pictures places the part
    /// they share, the visible rectangle, as a rectangle that paints
    /// nothing, so bounds, hit tests and selection boxes hold it. The
    /// bytes are lent as the document's own `Arc`, so a painting sink can
    /// key what it decoded from them by allocation identity.
    fn image(&mut self, slot: Slot, rect: RectF, clip: RectF, png: &std::sync::Arc<[u8]>) {
        let _ = png;
        if let Some(shown) = crate::annotation::intersection(rect, clip) {
            self.rect(slot, shown, None, None);
        }
    }
}

/// The stored form of one emitted part, in the chart frame: what the
/// geometry sinks keep and what a per-part selection outlines.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum DrawnPart {
    /// A block of glyphs, rotation applied: one tick label, a title.
    Text(RectF),
    /// A stroked segment `width` across: an axis line, one tick, a reference
    /// line, an arrow's shaft.
    Segment {
        a: [f32; 2],
        b: [f32; 2],
        width: f32,
    },
    /// A rectangle: the legend box, the colourbar strip, the data area, a
    /// span, a text box.
    Rect(RectF),
    /// A filled triangle: an arrow head, tip first.
    Triangle([[f32; 2]; 3]),
    /// A closed polygon, filled (`width` 0) or bordered by a stroke `width`
    /// across: a shape annotation's clipped outline, in drawing order.
    Polygon { points: Vec<[f32; 2]>, width: f32 },
    /// A stroked path `width` across ([`Sink::path`]): every point it
    /// names, control points included, in order. A Bézier lies inside its
    /// control points' hull, so their extent bounds the drawn curve.
    Path { points: Vec<[f32; 2]>, width: f32 },
}

impl DrawnPart {
    /// One value of every variant, in declaration order, with placeholder
    /// payloads: the list the renderer's tests drive through each `match`
    /// that takes a wildcard arm outside this crate. Not a host API (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[
        Self::Text(crate::layout::RectF {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
        }),
        Self::Segment {
            a: [0.0; 2],
            b: [0.0; 2],
            width: 0.0,
        },
        Self::Rect(crate::layout::RectF {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
        }),
        Self::Triangle([[0.0; 2]; 3]),
        Self::Polygon {
            points: Vec::new(),
            width: 0.0,
        },
        Self::Path {
            points: Vec::new(),
            width: 0.0,
        },
    ];
}

/// [`DrawnPart::ALL`] lists every variant once, in declaration order. A new
/// variant fails to compile here until it is added to `ALL` and given the
/// next position, and `ARMS` counts the arms (#551).
#[cfg(test)]
#[test]
fn drawn_part_all_lists_every_variant() {
    const ARMS: usize = 6;
    let position = |value: &DrawnPart| match value {
        DrawnPart::Text(_) => 0,
        DrawnPart::Segment { .. } => 1,
        DrawnPart::Rect(_) => 2,
        DrawnPart::Triangle(_) => 3,
        DrawnPart::Polygon { .. } => 4,
        DrawnPart::Path { .. } => 5,
    };
    let positions: Vec<usize> = DrawnPart::ALL.iter().map(position).collect();
    assert_eq!(positions, (0..ARMS).collect::<Vec<_>>());
}

impl DrawnPart {
    /// The axis-aligned extent of the part: a text block or rectangle as it
    /// is, a segment with half its width either side, a triangle's or a
    /// polygon's bounding box.
    pub fn extent(&self) -> RectF {
        match self {
            DrawnPart::Text(r) | DrawnPart::Rect(r) => *r,
            DrawnPart::Polygon { points, width } | DrawnPart::Path { points, width } => {
                stroked_extent(points.iter().copied(), *width)
            }
            &DrawnPart::Segment { a, b, width } => {
                let half = width * 0.5;
                RectF {
                    x: a[0].min(b[0]) - half,
                    y: a[1].min(b[1]) - half,
                    width: (a[0] - b[0]).abs() + half * 2.0,
                    height: (a[1] - b[1]).abs() + half * 2.0,
                }
            }
            DrawnPart::Triangle(t) => points_extent(t.iter().copied()),
        }
    }
}

/// The extent of a polygon or path through `points` stroked `width` across
/// ([`DrawnPart::extent`]), from the points as they are drawn: nothing is
/// copied to measure it.
pub(crate) fn stroked_extent(points: impl IntoIterator<Item = [f32; 2]>, width: f32) -> RectF {
    points_extent(points).expanded(width * 0.5)
}

/// The bounding box of `points`; empty at the origin for no points.
fn points_extent(points: impl IntoIterator<Item = [f32; 2]>) -> RectF {
    let mut lo = [f32::INFINITY; 2];
    let mut hi = [f32::NEG_INFINITY; 2];
    let mut any = false;
    for p in points {
        any = true;
        lo = [lo[0].min(p[0]), lo[1].min(p[1])];
        hi = [hi[0].max(p[0]), hi[1].max(p[1])];
    }
    if !any {
        return RectF {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
        };
    }
    RectF {
        x: lo[0],
        y: lo[1],
        width: hi[0] - lo[0],
        height: hi[1] - lo[1],
    }
}

/// A sink that hands every part on as a [`DrawnPart`], the slot dropped:
/// the adapter the geometry sinks and tests are built on.
pub struct Parts<'a>(pub &'a mut dyn FnMut(DrawnPart));

impl Sink for Parts<'_> {
    fn text(&mut self, _slot: Slot, text: &PlacedText<'_>) {
        (self.0)(DrawnPart::Text(text.rect()));
    }

    fn stroke(&mut self, _slot: Slot, a: [f32; 2], b: [f32; 2], style: &StrokeStyle<'_>) {
        (self.0)(DrawnPart::Segment {
            a,
            b,
            width: style.width,
        });
    }

    fn rect(
        &mut self,
        _slot: Slot,
        rect: RectF,
        _fill: Option<Color>,
        _border: Option<Border<'_>>,
    ) {
        (self.0)(DrawnPart::Rect(rect));
    }

    fn triangle(&mut self, _slot: Slot, points: [[f32; 2]; 3], _color: Color) {
        (self.0)(DrawnPart::Triangle(points));
    }

    fn path(&mut self, _slot: Slot, segments: &[PathSegment], style: &StrokeStyle<'_>) {
        (self.0)(DrawnPart::Path {
            points: segments.iter().flat_map(PathSegment::points).collect(),
            width: style.width,
        });
    }

    fn polygon(
        &mut self,
        _slot: Slot,
        points: &[[f32; 2]],
        _fill: Option<Color>,
        border: Option<&StrokeStyle<'_>>,
    ) {
        (self.0)(DrawnPart::Polygon {
            points: points.to_vec(),
            width: border.map_or(0.0, |b| b.width),
        });
    }

    fn ramp(&mut self, _slot: Slot, rect: RectF, _bar: &ColorBarOptions) {
        (self.0)(DrawnPart::Rect(rect));
    }
}

/// The union of two rectangles.
pub fn union(u: RectF, r: RectF) -> RectF {
    let (x0, y0) = (u.x.min(r.x), u.y.min(r.y));
    let x1 = (u.x + u.width).max(r.x + r.width);
    let y1 = (u.y + u.height).max(r.y + r.height);
    RectF {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    }
}

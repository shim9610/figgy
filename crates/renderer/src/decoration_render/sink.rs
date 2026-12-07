//! The canvas sink: the one place decoration parts become pixels, and the
//! selection box raster.
//!
//! Every decoration, axis, polar, colourbar and annotation element places its
//! parts through [`Sink`]; this sink paints them onto the CPU raster, one
//! canvas per [`Slot`]. The bounds, containment and selection sinks of
//! `model::select` run over the same emits, so the raster and the hit
//! geometry cannot disagree.

use crate::color::Color;
use crate::config::ColorBarOptions;
use crate::decoration_render::draw_colorbar_strip;
use crate::layout::RectF;
use crate::raster::{Canvas, Paint};
use crate::select::{SelectionBox, SelectionOutline, part_outline};
use crate::sink::{Border, PlacedText, Sink, Slot, StrokeStyle, TextRef};
use crate::sketch::DecoStroker;
use crate::text_render::{
    FontPolicy, draw_plain_text_at, draw_plain_text_outline_at, draw_rich_text_at,
    draw_rich_text_outline_at,
};

/// Paints emitted parts onto up to two canvases: the one below the data and
/// the one above. A slot without a canvas drops its parts, which is how a
/// single-layer raster is produced from the same emit.
///
/// Coordinates arrive in the chart's logical frame and land at
/// `(p - origin) * scale`; text is drawn at `scale` times its size, so a
/// raster at a physical scale draws the same layout the hit map answers in
/// logical pixels.
pub(crate) struct CanvasSink<'a> {
    below: Option<&'a mut Canvas>,
    above: Option<&'a mut Canvas>,
    stroker: DecoStroker,
    policy: FontPolicy,
    origin: [f32; 2],
    scale: f32,
    /// The scale the emitted config's pixel values already carry (1 for a
    /// logical config): with `scale` it gives the drawing's pixel scale,
    /// from which its glyphs' hinting is decided (#357).
    carried: f32,
    /// The first text that could not be drawn (a glyph above
    /// `MAX_GLYPH_PX`); [`Self::finish`] returns it. Later parts still
    /// paint, later text does not.
    text_error: Option<crate::FiggyError>,
}

impl<'a> CanvasSink<'a> {
    /// A sink in the raster's own frame (origin zero, scale one).
    pub(crate) fn new(
        below: Option<&'a mut Canvas>,
        above: Option<&'a mut Canvas>,
        stroker: DecoStroker,
        policy: FontPolicy,
    ) -> Self {
        Self::placed(below, above, stroker, policy, [0.0, 0.0], 1.0)
    }

    /// A sink whose canvases cover the logical rectangle starting at
    /// `origin`, at `scale` physical pixels per logical pixel.
    pub(crate) fn placed(
        below: Option<&'a mut Canvas>,
        above: Option<&'a mut Canvas>,
        stroker: DecoStroker,
        policy: FontPolicy,
        origin: [f32; 2],
        scale: f32,
    ) -> Self {
        Self {
            below,
            above,
            stroker,
            policy,
            origin,
            scale,
            carried: 1.0,
            text_error: None,
        }
    }

    /// The sink for a config whose pixel values already carry `scale` (a
    /// display's or export's scaled config): its glyphs are hinted only when
    /// the drawing is at 1x (#357).
    pub(crate) fn carrying(self, scale: f32) -> Self {
        Self {
            carried: scale,
            ..self
        }
    }

    /// The end of a placement: the first text error, if any part failed.
    pub(crate) fn finish(self) -> crate::Result<()> {
        match self.text_error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    fn canvas(&mut self, slot: Slot) -> Option<&mut Canvas> {
        match slot {
            Slot::Below => self.below.as_deref_mut(),
            Slot::Above => self.above.as_deref_mut(),
        }
    }

    fn point(&self, p: [f32; 2]) -> (f32, f32) {
        output_point(self.origin, self.scale, p)
    }

    fn place_rect(&self, r: RectF) -> RectF {
        output_rect(self.origin, self.scale, r)
    }

    /// A stroke paint at the sink's scale. Dash patterns have at most eight
    /// entries, scaled into a fixed buffer.
    fn stroke_paint(&self, color: &Color, width: f32, dash: &[f32]) -> Paint {
        let paint = Paint::stroke(color, width * self.scale);
        if dash.is_empty() {
            return paint;
        }
        if self.scale == 1.0 {
            return paint.with_dash(dash);
        }
        let mut scaled = [0.0f32; 8];
        let n = dash.len().min(scaled.len());
        for (slot, value) in scaled.iter_mut().zip(dash) {
            *slot = value * self.scale;
        }
        paint.with_dash(&scaled[..n])
    }
}

impl Sink for CanvasSink<'_> {
    fn text(&mut self, slot: Slot, text: &PlacedText<'_>) {
        let origin = self.point([text.origin.0, text.origin.1]);
        let rotation = text
            .rotation
            .map(|(degrees, center)| (degrees, self.point([center.0, center.1])));
        let (scale, policy) = (self.scale, self.policy);
        let pixel_scale = self.scale * self.carried;
        if self.text_error.is_some() {
            return;
        }
        let Some(canvas) = self.canvas(slot) else {
            return;
        };
        if let Some((degrees, center)) = rotation {
            canvas.save();
            canvas.rotate_at(degrees, center.0, center.1);
        }
        // The outline (#357), its reach scaled as the text is, under the
        // fill.
        let outline = text.outline.map(|o| crate::sink::TextOutline {
            width: o.width * scale,
            ..o
        });
        let drawn = match text.text {
            TextRef::Plain {
                text,
                family,
                size,
                color,
            } => outline
                .map_or(Ok(()), |outline| {
                    draw_plain_text_outline_at(
                        canvas,
                        text,
                        origin,
                        family,
                        size * scale,
                        false,
                        false,
                        policy,
                        pixel_scale,
                        outline,
                    )
                })
                .and_then(|()| {
                    draw_plain_text_at(
                        canvas,
                        text,
                        origin,
                        color,
                        family,
                        size * scale,
                        false,
                        false,
                        policy,
                        pixel_scale,
                    )
                }),
            TextRef::Rich(rich) | TextRef::ScaledRich { text: rich, .. } => {
                let scale = scale * text.text.rich().map_or(1.0, |(_, own)| own);
                let draw = |canvas: &mut crate::raster::Canvas, rich: &crate::text::RichText| {
                    outline
                        .map_or(Ok(()), |outline| {
                            draw_rich_text_outline_at(
                                canvas,
                                rich,
                                origin,
                                policy,
                                pixel_scale,
                                outline,
                            )
                        })
                        .and_then(|()| draw_rich_text_at(canvas, rich, origin, policy, pixel_scale))
                };
                if scale == 1.0 {
                    draw(canvas, rich)
                } else {
                    let scaled = crate::decoration::scaled_rich_text(rich, scale);
                    draw(canvas, &scaled)
                }
            }
        };
        if rotation.is_some() {
            canvas.restore();
        }
        if let Err(error) = drawn {
            self.text_error = Some(error);
        }
    }

    fn stroke(&mut self, slot: Slot, a: [f32; 2], b: [f32; 2], style: &StrokeStyle<'_>) {
        if style.color.a <= 0.0 {
            return;
        }
        let paint = self.stroke_paint(&style.color, style.width, style.dash);
        let (p0, p1) = (self.point(a), self.point(b));
        let stroker = self.stroker;
        if let Some(canvas) = self.canvas(slot) {
            stroker.stroke_segment(canvas, p0, p1, &paint, style.tag);
        }
    }

    fn path(&mut self, slot: Slot, segments: &[crate::sink::PathSegment], style: &StrokeStyle<'_>) {
        if style.color.a <= 0.0 {
            return;
        }
        // A path is drawn as placed in every style: its shape is the part.
        let paint = self.stroke_paint(&style.color, style.width, style.dash);
        let (origin, scale) = (self.origin, self.scale);
        let map = |p: (f32, f32)| ((p.0 - origin[0]) * scale, (p.1 - origin[1]) * scale);
        if let Some(canvas) = self.canvas(slot) {
            canvas.draw_path(segments, map, &paint);
        }
    }

    fn rect(&mut self, slot: Slot, rect: RectF, fill: Option<Color>, border: Option<Border<'_>>) {
        let r = self.place_rect(rect);
        let border_paint = border.map(|b| (self.stroke_paint(&b.color, b.width, &[]), b.tag));
        let stroker = self.stroker;
        let Some(canvas) = self.canvas(slot) else {
            return;
        };
        if let Some(fill) = fill.filter(|c| c.a > 0.0) {
            canvas.draw_rect(r.x, r.y, r.width, r.height, &Paint::fill(&fill));
        }
        if let Some((paint, tag)) = border_paint {
            stroker.stroke_rect_outline(canvas, r.x, r.y, r.width, r.height, &paint, tag);
        }
    }

    fn triangle(&mut self, slot: Slot, points: [[f32; 2]; 3], color: Color) {
        if color.a <= 0.0 {
            return;
        }
        let pts = [
            self.point(points[0]),
            self.point(points[1]),
            self.point(points[2]),
        ];
        if let Some(canvas) = self.canvas(slot) {
            canvas.fill_polygon(&pts, &Paint::fill(&color));
        }
    }

    fn polygon(
        &mut self,
        slot: Slot,
        points: &[[f32; 2]],
        fill: Option<Color>,
        border: Option<&StrokeStyle<'_>>,
    ) {
        // The placed points, one list per shape drawn.
        let pts: Vec<(f32, f32)> = points.iter().map(|p| self.point(*p)).collect();
        let border_paint = border
            .filter(|b| b.color.a > 0.0 && b.width > 0.0)
            .map(|b| (self.stroke_paint(&b.color, b.width, b.dash), b.tag));
        let stroker = self.stroker;
        let Some(canvas) = self.canvas(slot) else {
            return;
        };
        if let Some(fill) = fill.filter(|c| c.a > 0.0) {
            canvas.fill_polygon(&pts, &Paint::fill(&fill));
        }
        if let Some((paint, tag)) = border_paint {
            stroker.stroke_polygon_outline(canvas, &pts, &paint, tag);
        }
    }

    fn ramp(&mut self, slot: Slot, rect: RectF, bar: &ColorBarOptions) {
        let r = self.place_rect(rect);
        if let Some(canvas) = self.canvas(slot) {
            draw_colorbar_strip(canvas, bar, &r);
        }
    }
}

/// The chart-frame point `p` in output pixels: offset by `origin`, then
/// multiplied by `scale`. Shared by the canvas sink and the vector sink.
pub(crate) fn output_point(origin: [f32; 2], scale: f32, p: [f32; 2]) -> (f32, f32) {
    ((p[0] - origin[0]) * scale, (p[1] - origin[1]) * scale)
}

/// The chart-frame rectangle `r` in output pixels, mapped as
/// [`output_point`] maps its corner.
pub(crate) fn output_rect(origin: [f32; 2], scale: f32, r: RectF) -> RectF {
    RectF {
        x: (r.x - origin[0]) * scale,
        y: (r.y - origin[1]) * scale,
        width: r.width * scale,
        height: r.height * scale,
    }
}

/// The colour of a snap guide (#440): a magenta that stands apart from the
/// blue selection box and from typical series colours.
pub const SNAP_GUIDE_COLOR: Color = Color {
    r: 0.93,
    g: 0.16,
    b: 0.62,
    a: 0.9,
};

/// Draw one selection highlight box, the raster realization of the model's
/// selection policy. `b` is in the chart frame; the canvas shows the chart
/// from `origin` at `scale`, so every coordinate and the stroke width are
/// mapped through `(p - origin) * scale`. A box that outlines its parts
/// strokes each part's [`part_outline`] (the shape its hit test answers
/// within, computed in the chart frame and then mapped, so the two agree at
/// every scale). Resize handles (when present) are drawn as white squares
/// with the selection color as border, slide-editor style.
pub fn draw_selection_box(canvas: &mut Canvas, b: &SelectionBox, origin: [f32; 2], scale: f32) {
    let map = |p: [f32; 2]| output_point(origin, scale, p);
    let rect = |r: RectF| {
        let (x, y) = map([r.x, r.y]);
        (x, y, r.width * scale, r.height * scale)
    };
    let outline = Paint::stroke(&b.color(), b.stroke_width() * scale);
    match b.outline() {
        SelectionOutline::Rect => {
            let (x, y, w, h) = rect(b.rect());
            canvas.draw_rect(x, y, w, h, &outline);
        }
        SelectionOutline::Parts(parts) => {
            // Each part's corners and the closing point, one list per
            // part: a quad, a triangle or a shape's polygon.
            for part in parts {
                let corners = part_outline(part);
                let corners = corners.corners();
                let pts: Vec<(f32, f32)> = corners
                    .iter()
                    .chain(corners.first())
                    .map(|c| map(*c))
                    .collect();
                canvas.draw_polyline(&pts, &outline);
            }
        }
        // #551: a variant this renderer does not know; covered by
        // `SelectionOutline::ALL`. No outline is drawn.
        _ => {}
    }

    // A polar category label's ring of angle labels (#309): a faint dashed
    // circle, grabbed while the label is selected to move every label
    // together. Its points step about two device pixels along the circle.
    if let Some((center, radius)) = b.ring() {
        let color = b.color();
        let faint = Color {
            a: color.a * 0.55,
            ..color
        };
        let paint = Paint::stroke(&faint, scale.max(1.0)).with_dash(&[4.0 * scale, 3.0 * scale]);
        let device_radius = radius * scale;
        let steps = (std::f32::consts::TAU * device_radius / 2.0)
            .ceil()
            .max(16.0) as usize;
        let pts: Vec<(f32, f32)> = (0..=steps)
            .map(|i| {
                let a = std::f32::consts::TAU * i as f32 / steps as f32;
                map([center[0] + radius * a.cos(), center[1] + radius * a.sin()])
            })
            .collect();
        canvas.draw_polyline(&pts, &paint);
    }

    // Snap guides of the drag in progress (#440): thin lines in the
    // selection colour, one device pixel wide at every scale. They are
    // chrome, drawn only with a live selection, never by an export.
    let guides = b.snap_guides();
    if !guides.is_empty() {
        let width = scale.max(1.0).round();
        let paint = Paint::stroke(&SNAP_GUIDE_COLOR, width);
        // A crisp line: centred on a device pixel column or row for an odd
        // width, on a pixel edge for an even one. Appearance only.
        let crisp = |v: f32| {
            if width as u32 % 2 == 1 {
                v.floor() + 0.5
            } else {
                v.round()
            }
        };
        for guide in guides.iter() {
            let (mut a, mut b) = (map(guide.from), map(guide.to));
            if guide.from[0] == guide.to[0] {
                a.0 = crisp(a.0);
                b.0 = a.0;
            } else {
                a.1 = crisp(a.1);
                b.1 = a.1;
            }
            canvas.draw_polyline(&[a, b], &paint);
        }
    }

    if b.handles().is_empty() {
        return;
    }
    let fill = Paint::fill(&Color::WHITE);
    for h in b.handles() {
        let (x, y, w, h) = rect(*h);
        canvas.draw_rect(x, y, w, h, &fill);
        canvas.draw_rect(x, y, w, h, &outline);
    }
}

/// Draw selection highlight boxes, each as [`draw_selection_box`].
#[cfg(any(test, feature = "test-internals"))]
pub fn draw_selection_boxes(
    canvas: &mut Canvas,
    boxes: &[SelectionBox],
    origin: [f32; 2],
    scale: f32,
) {
    for b in boxes {
        draw_selection_box(canvas, b, origin, scale);
    }
}

// The dirty-region raster of a panel (#569).
//
// A chrome edit that keeps the panel's size, scale, font, selection and the
// Precise style (a slide of a monotonic chart moves only the x range) is
// redrawn where it changed. Both emits, the one the textures hold and the
// new one, pass through a [`PrintSink`]: each draw call becomes its slot, a
// fingerprint of its full parameters and a conservative extent, the pixels
// it can paint. The calls in one emit and not the other mark the dirty
// boxes ([`DirtyRegion`]). The new emit is then drawn through a
// [`FilterSink`] onto a full-size cleared canvas, every call whose extent
// meets a dirty box, in emit order, and only the boxes are uploaded. Every
// texel of a box sees the same calls in the same order as a full raster,
// and every texel outside them the same calls as the raster the texture
// already holds, so the bytes are those of a full raster.

/// The antialiasing fringe added to every extent, in raster pixels.
const AA_PAD: f32 = 2.0;

/// One draw call of an emit as the dirty-region pass reads it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PartPrint {
    pub(crate) slot: Slot,
    /// A 128-bit fingerprint of the call's full `Debug` form: its kind,
    /// geometry, style, tag and text.
    pub(crate) hash: u128,
    /// The pixels the call can paint, conservatively.
    pub(crate) extent: RectF,
}

impl PartPrint {
    fn key(&self) -> (bool, u128) {
        (self.slot == Slot::Above, self.hash)
    }
}

/// Both halves of a fingerprint, fed the same `Debug` text.
struct PrintHasher(
    std::collections::hash_map::DefaultHasher,
    std::collections::hash_map::DefaultHasher,
);

impl std::fmt::Write for PrintHasher {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        use std::hash::Hasher;
        self.0.write(s.as_bytes());
        self.1.write(s.as_bytes());
        Ok(())
    }
}

fn fingerprint(args: std::fmt::Arguments<'_>) -> u128 {
    use std::fmt::Write;
    use std::hash::Hasher;
    let mut hasher = PrintHasher(Default::default(), Default::default());
    // The second half starts from another state, so the halves differ.
    hasher.1.write_u8(0x5a);
    // Writing into a hasher cannot fail.
    let _ = hasher.write_fmt(args);
    (u128::from(hasher.0.finish()) << 64) | u128::from(hasher.1.finish())
}

/// The extent of `points` stroked `width` across: the bounding box, a
/// miter join's reach (twice the width at tiny-skia's limit of 4) and the
/// antialiasing fringe.
fn stroked_points_extent(points: impl IntoIterator<Item = [f32; 2]>, width: f32) -> RectF {
    let mut lo = [f32::INFINITY; 2];
    let mut hi = [f32::NEG_INFINITY; 2];
    for p in points {
        lo = [lo[0].min(p[0]), lo[1].min(p[1])];
        hi = [hi[0].max(p[0]), hi[1].max(p[1])];
    }
    if lo[0] > hi[0] || lo[1] > hi[1] {
        // No points: nothing is painted.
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
    .expanded(width.max(0.0) * 2.0 + AA_PAD)
}

/// The pixels a placed text block can paint: its rotated box, padded by
/// half its line height for glyph overhang, its outline and the fringe.
fn text_extent(text: &PlacedText<'_>) -> RectF {
    let outline = text.outline.map_or(0.0, |o| o.width.max(0.0));
    text.rect()
        .expanded(text.extents.height().abs() * 0.5 + outline + AA_PAD)
}

fn rect_extent(rect: RectF, border: Option<f32>) -> RectF {
    rect.expanded(border.map_or(0.0, |w| w.max(0.0) * 2.0) + AA_PAD)
}

/// Records every draw call of an emit as a [`PartPrint`]; draws nothing.
pub(crate) struct PrintSink<'a> {
    prints: &'a mut Vec<PartPrint>,
    /// Set when `prints` could not grow; the caller falls back to a full
    /// raster.
    pub(crate) failed: bool,
}

impl<'a> PrintSink<'a> {
    pub(crate) fn new(prints: &'a mut Vec<PartPrint>) -> Self {
        Self {
            prints,
            failed: false,
        }
    }

    fn push(&mut self, slot: Slot, hash: u128, extent: RectF) {
        if self.prints.try_reserve(1).is_err() {
            self.failed = true;
            return;
        }
        self.prints.push(PartPrint { slot, hash, extent });
    }
}

impl Sink for PrintSink<'_> {
    fn text(&mut self, slot: Slot, text: &PlacedText<'_>) {
        let hash = fingerprint(format_args!("text{text:?}"));
        self.push(slot, hash, text_extent(text));
    }

    fn stroke(&mut self, slot: Slot, a: [f32; 2], b: [f32; 2], style: &StrokeStyle<'_>) {
        let hash = fingerprint(format_args!("stroke{a:?}{b:?}{style:?}"));
        self.push(slot, hash, stroked_points_extent([a, b], style.width));
    }

    fn rect(&mut self, slot: Slot, rect: RectF, fill: Option<Color>, border: Option<Border<'_>>) {
        let hash = fingerprint(format_args!("rect{rect:?}{fill:?}{border:?}"));
        self.push(slot, hash, rect_extent(rect, border.map(|b| b.width)));
    }

    fn triangle(&mut self, slot: Slot, points: [[f32; 2]; 3], color: Color) {
        let hash = fingerprint(format_args!("triangle{points:?}{color:?}"));
        self.push(slot, hash, stroked_points_extent(points, 0.0));
    }

    fn path(&mut self, slot: Slot, segments: &[crate::sink::PathSegment], style: &StrokeStyle<'_>) {
        let hash = fingerprint(format_args!("path{segments:?}{style:?}"));
        let points = segments.iter().flat_map(crate::sink::PathSegment::points);
        self.push(slot, hash, stroked_points_extent(points, style.width));
    }

    fn polygon(
        &mut self,
        slot: Slot,
        points: &[[f32; 2]],
        fill: Option<Color>,
        border: Option<&StrokeStyle<'_>>,
    ) {
        let hash = fingerprint(format_args!("polygon{points:?}{fill:?}{border:?}"));
        let width = border.map_or(0.0, |b| b.width);
        self.push(
            slot,
            hash,
            stroked_points_extent(points.iter().copied(), width),
        );
    }

    fn ramp(&mut self, slot: Slot, rect: RectF, bar: &ColorBarOptions) {
        let hash = fingerprint(format_args!("ramp{rect:?}{bar:?}"));
        self.push(slot, hash, rect_extent(rect, None));
    }
}

/// How many boxes a [`DirtyRegion`] keeps. Extents beyond it merge into
/// the box they grow least: a bound on the boxes, not on what is drawn.
const DIRTY_BOXES: usize = 4;

/// The texels of one raster layer a dirty-region raster redraws and
/// uploads: up to [`DIRTY_BOXES`] disjoint boxes, in whole texels, inside
/// the raster.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DirtyRegion {
    size: (u32, u32),
    boxes: [Option<crate::layout::Rect>; DIRTY_BOXES],
}

fn rect_union(a: crate::layout::Rect, b: crate::layout::Rect) -> crate::layout::Rect {
    let (x0, y0) = (a.x.min(b.x), a.y.min(b.y));
    let x1 = (a.x + a.width).max(b.x + b.width);
    let y1 = (a.y + a.height).max(b.y + b.height);
    crate::layout::Rect {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    }
}

fn rects_meet(a: crate::layout::Rect, b: crate::layout::Rect) -> bool {
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

fn rect_area(r: crate::layout::Rect) -> u64 {
    u64::from(r.width) * u64::from(r.height)
}

impl DirtyRegion {
    /// No dirty texel in a `width × height` raster.
    pub(crate) fn empty(size: (u32, u32)) -> Self {
        Self {
            size,
            boxes: [None; DIRTY_BOXES],
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.boxes.iter().all(Option::is_none)
    }

    /// The boxes, each a texel rectangle inside the raster.
    pub(crate) fn boxes(&self) -> impl Iterator<Item = crate::layout::Rect> + '_ {
        self.boxes.iter().flatten().copied()
    }

    fn whole(&self) -> crate::layout::Rect {
        crate::layout::Rect {
            x: 0,
            y: 0,
            width: self.size.0,
            height: self.size.1,
        }
    }

    /// The texels `extent` covers, outward to whole texels and clipped to
    /// the raster; the whole raster for an extent that is not finite.
    fn texels(&self, extent: RectF) -> Option<crate::layout::Rect> {
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let x0 = extent.x;
        let y0 = extent.y;
        let x1 = extent.x + extent.width;
        let y1 = extent.y + extent.height;
        if !(x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite()) {
            return Some(self.whole());
        }
        let x0 = x0.floor().clamp(0.0, w);
        let y0 = y0.floor().clamp(0.0, h);
        let x1 = x1.ceil().clamp(0.0, w);
        let y1 = y1.ceil().clamp(0.0, h);
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        Some(crate::layout::Rect {
            x: x0 as u32,
            y: y0 as u32,
            width: (x1 - x0) as u32,
            height: (y1 - y0) as u32,
        })
    }

    /// Marks the texels `extent` covers dirty.
    pub(crate) fn add(&mut self, extent: RectF) {
        let Some(mut rect) = self.texels(extent) else {
            return;
        };
        // Merge every box the new one meets, until none does.
        loop {
            let hit = self
                .boxes
                .iter()
                .position(|b| b.is_some_and(|b| rects_meet(b, rect)));
            match hit {
                Some(index) => {
                    if let Some(b) = self.boxes[index].take() {
                        rect = rect_union(b, rect);
                    }
                }
                None => break,
            }
        }
        if let Some(free) = self.boxes.iter_mut().find(|b| b.is_none()) {
            *free = Some(rect);
            return;
        }
        // Every box is taken: grow the one that grows least, then merge
        // what it now meets.
        let grown = self
            .boxes
            .iter()
            .enumerate()
            .filter_map(|(i, b)| b.map(|b| (i, rect_area(rect_union(b, rect)) - rect_area(b))))
            .min_by_key(|&(_, growth)| growth)
            .map(|(i, _)| i);
        if let Some(index) = grown
            && let Some(b) = self.boxes[index].take()
        {
            self.add_rect(rect_union(b, rect));
        }
    }

    fn add_rect(&mut self, rect: crate::layout::Rect) {
        self.add(RectF::from_rect(&rect));
    }

    /// Covers the whole raster when the boxes cover more than half of it:
    /// one upload of the whole layer then costs no more.
    pub(crate) fn settle(&mut self) {
        let dirty: u64 = self.boxes().map(rect_area).sum();
        if dirty * 2 > rect_area(self.whole()) {
            self.boxes = [None; DIRTY_BOXES];
            self.boxes[0] = Some(self.whole());
        }
    }

    /// Whether a call painting within `extent` can touch a dirty texel.
    pub(crate) fn meets(&self, extent: RectF) -> bool {
        match self.texels(extent) {
            Some(rect) => self.boxes().any(|b| rects_meet(b, rect)),
            None => false,
        }
    }
}

/// The dirty regions of the two slots from the prints of the emit the
/// textures hold (`old`) and of the new emit (`new`): the extents of the
/// calls in one and not in the other, counted as multisets per slot. Sorts
/// both lists.
pub(crate) fn dirty_regions(
    old: &mut [PartPrint],
    new: &mut [PartPrint],
    size: (u32, u32),
) -> [DirtyRegion; 2] {
    let mut regions = [DirtyRegion::empty(size); 2];
    let slot_index = |slot: Slot| usize::from(slot == Slot::Above);
    old.sort_unstable_by_key(PartPrint::key);
    new.sort_unstable_by_key(PartPrint::key);
    let (mut i, mut j) = (0, 0);
    while i < old.len() || j < new.len() {
        match (old.get(i), new.get(j)) {
            (Some(a), Some(b)) if a.key() == b.key() => {
                i += 1;
                j += 1;
            }
            (Some(a), Some(b)) if a.key() < b.key() => {
                regions[slot_index(a.slot)].add(a.extent);
                i += 1;
            }
            (Some(a), None) => {
                regions[slot_index(a.slot)].add(a.extent);
                i += 1;
            }
            (_, Some(b)) => {
                regions[slot_index(b.slot)].add(b.extent);
                j += 1;
            }
            (None, None) => break,
        }
    }
    for region in &mut regions {
        region.settle();
    }
    regions
}

/// Forwards to `inner` only the calls whose extent meets the dirty region
/// of their slot: the redraw of a dirty-region raster. The extents are the
/// ones [`PrintSink`] records.
pub(crate) struct FilterSink<'a, 's> {
    pub(crate) inner: &'a mut CanvasSink<'s>,
    /// The dirty regions below and above the data.
    pub(crate) regions: [DirtyRegion; 2],
}

impl FilterSink<'_, '_> {
    fn meets(&self, slot: Slot, extent: RectF) -> bool {
        self.regions[usize::from(slot == Slot::Above)].meets(extent)
    }
}

impl Sink for FilterSink<'_, '_> {
    fn text(&mut self, slot: Slot, text: &PlacedText<'_>) {
        if self.meets(slot, text_extent(text)) {
            self.inner.text(slot, text);
        }
    }

    fn stroke(&mut self, slot: Slot, a: [f32; 2], b: [f32; 2], style: &StrokeStyle<'_>) {
        if self.meets(slot, stroked_points_extent([a, b], style.width)) {
            self.inner.stroke(slot, a, b, style);
        }
    }

    fn rect(&mut self, slot: Slot, rect: RectF, fill: Option<Color>, border: Option<Border<'_>>) {
        if self.meets(slot, rect_extent(rect, border.map(|b| b.width))) {
            self.inner.rect(slot, rect, fill, border);
        }
    }

    fn triangle(&mut self, slot: Slot, points: [[f32; 2]; 3], color: Color) {
        if self.meets(slot, stroked_points_extent(points, 0.0)) {
            self.inner.triangle(slot, points, color);
        }
    }

    fn path(&mut self, slot: Slot, segments: &[crate::sink::PathSegment], style: &StrokeStyle<'_>) {
        let points = segments.iter().flat_map(crate::sink::PathSegment::points);
        if self.meets(slot, stroked_points_extent(points, style.width)) {
            self.inner.path(slot, segments, style);
        }
    }

    fn polygon(
        &mut self,
        slot: Slot,
        points: &[[f32; 2]],
        fill: Option<Color>,
        border: Option<&StrokeStyle<'_>>,
    ) {
        let width = border.map_or(0.0, |b| b.width);
        if self.meets(slot, stroked_points_extent(points.iter().copied(), width)) {
            self.inner.polygon(slot, points, fill, border);
        }
    }

    fn ramp(&mut self, slot: Slot, rect: RectF, bar: &ColorBarOptions) {
        if self.meets(slot, rect_extent(rect, None)) {
            self.inner.ramp(slot, rect, bar);
        }
    }
}

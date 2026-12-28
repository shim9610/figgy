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
use crate::raster::{Canvas, Paint, Painter};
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
    /// The run of strokes closer together than a device pixel that is not
    /// drawn yet (#589): one group, fixed size.
    pending: Option<StrokeGroup>,
}

/// How close, in output pixels along each axis, a stroke's ends must lie
/// to the first stroke's ends of a group to join it (#589). Half a pixel:
/// strokes a pixel or more apart are drawn on their own, byte for byte, and
/// strokes half a pixel to a pixel apart too, where a merged line's
/// antialiasing differs most from the overlapping lines' (a 1 280 px axis
/// of 1 500 categories). Below it a group has at least two members.
const MERGE_REACH_PX: f32 = 0.5;

/// Consecutive strokes of one slot and style whose ends both lie within
/// half a device pixel of the first stroke's ends (#589): the grid lines or tick
/// marks of a category axis crowded below a pixel apart. The group is
/// drawn as one line covering what its members cover: across the first
/// stroke's direction it spans the members' offsets plus the stroke width,
/// and its alpha is what the members' mean overlap `m` of lines of alpha
/// `a` composites to, `1 - (1 - a)^m`. The raster strokes at most about
/// one line per pixel of the run, whatever the category count. A group of
/// one is drawn exactly as the stroke was emitted.
#[derive(Clone, Copy)]
struct StrokeGroup {
    slot: Slot,
    color: Color,
    width: f32,
    /// The dash pattern, as emitted; a pattern has at most eight entries.
    dash: [f32; 8],
    dash_len: usize,
    /// The first stroke's ends, output pixels.
    first: [(f32, f32); 2],
    /// The sum of the members' ends, output pixels.
    sum: [f64; 4],
    /// The least and greatest offset of a member across the first
    /// stroke's direction, output pixels.
    across: [f32; 2],
    count: u32,
}

impl StrokeGroup {
    fn dash(&self) -> &[f32] {
        &self.dash[..self.dash_len]
    }

    /// Whether a stroke from `p0` to `p1` in `style` on `slot` joins.
    fn joins(&self, slot: Slot, p0: (f32, f32), p1: (f32, f32), style: &StrokeStyle<'_>) -> bool {
        let near = |a: (f32, f32), b: (f32, f32)| {
            (a.0 - b.0).abs() < MERGE_REACH_PX && (a.1 - b.1).abs() < MERGE_REACH_PX
        };
        self.slot == slot
            && self.width == style.width
            && self.color == style.color
            && self.dash() == style.dash
            && near(self.first[0], p0)
            && near(self.first[1], p1)
    }

    /// The unit normal of the first stroke, or `None` for a stroke too
    /// short to have a direction.
    fn normal(&self) -> Option<(f32, f32)> {
        let [a, b] = self.first;
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length = dx.hypot(dy);
        (length > 1e-3).then(|| (-dy / length, dx / length))
    }

    /// Add a stroke from `p0` to `p1` to the group.
    fn add(&mut self, p0: (f32, f32), p1: (f32, f32)) {
        self.sum[0] += f64::from(p0.0);
        self.sum[1] += f64::from(p0.1);
        self.sum[2] += f64::from(p1.0);
        self.sum[3] += f64::from(p1.1);
        self.count += 1;
        if let Some(n) = self.normal() {
            let a = self.first[0];
            let middle = ((p0.0 + p1.0) / 2.0 - a.0, (p0.1 + p1.1) / 2.0 - a.1);
            let offset = middle.0 * n.0 + middle.1 * n.1;
            self.across = [self.across[0].min(offset), self.across[1].max(offset)];
        }
    }

    /// The line the group is drawn as: its ends, its width in output
    /// pixels when `width_px` is one member's, and its colour.
    fn line(&self, width_px: f32) -> ((f32, f32), (f32, f32), f32, Color) {
        if self.count == 1 {
            return (self.first[0], self.first[1], width_px, self.color);
        }
        let k = f64::from(self.count);
        let mean = |i: usize| (self.sum[i] / k) as f32;
        let (mut p0, mut p1) = ((mean(0), mean(1)), (mean(2), mean(3)));
        let span = self.across[1] - self.across[0];
        if let Some(n) = self.normal() {
            // Centre the line on the members' span across the direction.
            let a = self.first[0];
            let middle = ((p0.0 + p1.0) / 2.0 - a.0, (p0.1 + p1.1) / 2.0 - a.1);
            let shift = (self.across[0] + self.across[1]) / 2.0 - (middle.0 * n.0 + middle.1 * n.1);
            p0 = (p0.0 + shift * n.0, p0.1 + shift * n.1);
            p1 = (p1.0 + shift * n.0, p1.1 + shift * n.1);
        }
        let width = width_px + span;
        // The mean number of members over a point of the drawn line.
        let overlap = k * f64::from(width_px) / f64::from(width.max(f32::MIN_POSITIVE));
        let alpha = 1.0 - (1.0 - f64::from(self.color.a.clamp(0.0, 1.0))).powf(overlap.max(1.0));
        (
            p0,
            p1,
            width,
            Color {
                a: alpha as f32,
                ..self.color
            },
        )
    }
}

#[cfg(test)]
thread_local! {
    /// Test support (#589): stroke every emitted segment on its own, as
    /// before strokes closer than a pixel were merged.
    pub(crate) static STROKE_EACH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Test support (#589): how many lines the precise stroker drew.
    pub(crate) static LINES_STROKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Test support (#589): draw a text whose box is outside the canvas, as
    /// before the skip.
    pub(crate) static DRAW_OFF_CANVAS_TEXT: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
    /// Test support (#589): how many texts the sink skipped as off canvas.
    pub(crate) static TEXTS_SKIPPED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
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
            pending: None,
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
    /// A stroke group still pending is drawn first: every placement ends
    /// here, or its last strokes are not painted.
    pub(crate) fn finish(mut self) -> crate::Result<()> {
        self.flush_strokes();
        match self.text_error.take() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    /// Draw the pending stroke group, if any (#589). Every part other than
    /// a stroke that joins it calls this first, so the draw order is kept.
    fn flush_strokes(&mut self) {
        let Some(group) = self.pending.take() else {
            return;
        };
        let (p0, p1, width, color) = group.line(group.width * self.scale);
        // A group of one keeps the emitted width exactly.
        let width = if group.count == 1 {
            group.width
        } else {
            width / self.scale
        };
        let paint = self.stroke_paint(&color, width, group.dash());
        if let Some(canvas) = self.canvas(group.slot) {
            #[cfg(test)]
            LINES_STROKED.with(|count| count.set(count.get() + 1));
            canvas.draw_line(p0, p1, &paint);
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

    /// Whether `text` paints nothing on the canvas of `slot` and its draw
    /// cannot fail, so the draw is skipped (#589): a plain text whose box,
    /// grown by two ems and its outline, lies outside the canvas, at a size
    /// and in a face that draw. A crowded categorical axis places most of
    /// its staggered labels below the chart area. A rich text is always
    /// drawn.
    fn text_off_canvas(&mut self, slot: Slot, text: &PlacedText<'_>) -> bool {
        let TextRef::Plain { family, size, .. } = text.text else {
            return false;
        };
        let (scale, policy) = (self.scale, self.policy);
        let rect = self.place_rect(text.rect());
        let Some(canvas) = self.canvas(slot) else {
            return false;
        };
        let size = size * scale;
        let reach = 2.0 * size + 2.0 + text.outline.map_or(0.0, |o| o.width.max(0.0) * scale);
        let (w, h) = canvas.size();
        let outside = rect.x - reach > w as f32
            || rect.x + rect.width + reach < 0.0
            || rect.y - reach > h as f32
            || rect.y + rect.height + reach < 0.0;
        let skip = outside && crate::text_render::plain_text_draws(family, size, policy);
        #[cfg(test)]
        let skip = skip && !DRAW_OFF_CANVAS_TEXT.with(std::cell::Cell::get);
        #[cfg(test)]
        if skip {
            TEXTS_SKIPPED.with(|count| count.set(count.get() + 1));
        }
        skip
    }

    /// A stroke's paint in output pixels. `width` already carries the
    /// config's scale, so only the sink's `scale` applies to it; a dash
    /// pattern is in logical pixels at 1x (`LineStylePreset::pattern`), so
    /// it takes the carried scale too, and an export at 2x doubles the 1x
    /// pattern like the series' dashes (#829). Dash patterns have at most
    /// eight entries, scaled into a fixed buffer.
    fn stroke_paint(&self, color: &Color, width: f32, dash: &[f32]) -> Paint {
        let paint = Paint::stroke(color, width * self.scale);
        if dash.is_empty() {
            return paint;
        }
        let dash_scale = self.scale * self.carried;
        if dash_scale == 1.0 {
            return paint.with_dash(dash);
        }
        let mut scaled = [0.0f32; 8];
        let n = dash.len().min(scaled.len());
        for (slot, value) in scaled.iter_mut().zip(dash) {
            *slot = value * dash_scale;
        }
        paint.with_dash(&scaled[..n])
    }
}

impl Sink for CanvasSink<'_> {
    fn text(&mut self, slot: Slot, text: &PlacedText<'_>) {
        self.flush_strokes();
        if self.text_off_canvas(slot, text) {
            return;
        }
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
        let (p0, p1) = (self.point(a), self.point(b));
        let merge = matches!(self.stroker, DecoStroker::Precise) && style.dash.len() <= 8;
        #[cfg(test)]
        let merge = merge && !STROKE_EACH.with(std::cell::Cell::get);
        if !merge {
            self.flush_strokes();
            let paint = self.stroke_paint(&style.color, style.width, style.dash);
            let stroker = self.stroker;
            if let Some(canvas) = self.canvas(slot) {
                #[cfg(test)]
                if matches!(stroker, DecoStroker::Precise) {
                    LINES_STROKED.with(|count| count.set(count.get() + 1));
                }
                stroker.stroke_segment(canvas, p0, p1, &paint, style.tag);
            }
            return;
        }
        // Strokes closer than a device pixel are drawn as one (#589).
        if let Some(group) = self.pending.as_mut()
            && group.joins(slot, p0, p1, style)
        {
            group.add(p0, p1);
            return;
        }
        self.flush_strokes();
        let mut dash = [0.0f32; 8];
        dash[..style.dash.len()].copy_from_slice(style.dash);
        let mut group = StrokeGroup {
            slot,
            color: style.color,
            width: style.width,
            dash,
            dash_len: style.dash.len(),
            first: [p0, p1],
            sum: [0.0; 4],
            across: [0.0; 2],
            count: 0,
        };
        group.add(p0, p1);
        self.pending = Some(group);
    }

    fn path(&mut self, slot: Slot, segments: &[crate::sink::PathSegment], style: &StrokeStyle<'_>) {
        self.flush_strokes();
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
        self.flush_strokes();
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
        self.flush_strokes();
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
        self.flush_strokes();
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
        self.flush_strokes();
        let r = self.place_rect(rect);
        if let Some(canvas) = self.canvas(slot) {
            draw_colorbar_strip(canvas, bar, &r);
        }
    }

    /// A picture (#830), resampled into the slot's canvas inside `clip`.
    #[cfg(feature = "annotation-image")]
    fn image(&mut self, slot: Slot, rect: RectF, clip: RectF, png: &std::sync::Arc<[u8]>) {
        self.flush_strokes();
        let (r, c) = (self.place_rect(rect), self.place_rect(clip));
        if let Some(canvas) = self.canvas(slot) {
            crate::annotation_image::paint(canvas, png, r, c);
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
    paint_selection_box(canvas, b, origin, scale);
}

/// [`draw_selection_box`] onto any [`Painter`]: the canvas, or the GPU
/// annotation layer (#603), which outline the same shapes.
pub(crate) fn paint_selection_box(
    canvas: &mut dyn Painter,
    b: &SelectionBox,
    origin: [f32; 2],
    scale: f32,
) {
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

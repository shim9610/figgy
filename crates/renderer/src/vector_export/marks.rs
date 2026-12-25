//! The data marks of a vector export (#752): which documents can be
//! written as vector marks, and the SVG of the records the GPU emits.
//!
//! The GPU places and styles every mark with the draw's own shader code
//! (`data_render/scatter_emit.wgsl`) and writes it into one fixed-size chunk
//! ([`VECTOR_MARKS_CHUNK_BYTES`]); the renderer reads the chunk back
//! (`renderer/vector_marks.rs`) and this module writes it. Nothing here
//! places, sizes or colours a mark: a record holds its centre in the
//! viewport's normalized coordinates, its radius and colour as the shader
//! resolved them, and the outline of its shape comes from the chunk's
//! header, which the shader writes from the same shape definitions its
//! distance functions use.
//!
//! A chunk is read once, while it is mapped, and dropped before the next is
//! dispatched (rule 2): the only copy of a mark that outlives the chunk is
//! its text in the file.

use crate::color::Color;
use crate::config::{Config, DrawStyle};
use crate::data_config::{DataRenderType, SeriesConfig};
use crate::error::{FiggyError, Result};
use crate::layout::{Rect, RectF};
use crate::sketch::PathSegment;

use super::{PathPaint, VectorOut};

/// The size of the chunk the GPU writes marks into and the export reads
/// back, header included: the most memory a vector export with data marks
/// holds for its marks at once, however many there are (#752).
pub const VECTOR_MARKS_CHUNK_BYTES: u64 = 4 << 20;

/// The chunk's header: [`OUTLINE_SLOTS`] outline slots of
/// [`SLOT_VEC4S`] vec4s (`VECTOR_EMIT_HEADER_VEC4S` in the shader).
pub(crate) const HEADER_BYTES: u64 = 256 * 16;
const SLOT_VEC4S: usize = 16;
const OUTLINE_SLOTS: usize = 15;
/// One record: three vec4s (`VECTOR_EMIT_RECORD_VEC4S`).
pub(crate) const RECORD_BYTES: u64 = 3 * 16;
/// How many records one chunk holds.
pub(crate) const CHUNK_RECORDS: u32 =
    ((VECTOR_MARKS_CHUNK_BYTES - HEADER_BYTES) / RECORD_BYTES) as u32;

/// What a chunk's records are, by the emit entry that wrote them.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChunkKind {
    /// Markers and picked rings (`scatter_emit.wgsl`).
    Markers,
    /// Stroked rectangles: a line's pieces or stems, the stroke's colour,
    /// width and dash pattern in the header (`emit_stroke_header`).
    Strokes,
    /// A line's fill pieces: quads of one colour, written as one filled
    /// path per chunk.
    Fills,
    /// The quads of error bars, each in its own colour, and of histogram
    /// bins, their envelope and their picked outlines.
    Quads,
    /// Rounded bar bodies (`bar_emit_body`, two records each): category
    /// bars with their fill and outline.
    BarBodies,
    /// Rounded bar bodies' picked highlights, two records each: the inside
    /// ring and the emphasis brightness.
    BarHighlights,
    /// Range bars, four records each: the whisker quad, the body and the
    /// connector quad.
    RangeBars,
}

const OUTLINE_POLYGON: u32 = 1;
const OUTLINE_SEGMENTS: u32 = 2;
const OUTLINE_CIRCLE: u32 = 4;
const FILLED_BIT: u32 = 256;
const NO_MARKER: u32 = 0xffff_ffff;
const RING_SLOT: u32 = 0xffff_fffe;

/// The most vertices an outline slot holds.
const SLOT_VERTICES: usize = SLOT_VEC4S - 1;

/// Whether `series` of `panel`, in a document exported with data marks,
/// can be written as vector marks: [`FiggyError::VectorDataUnsupported`]
/// names what it draws when it cannot.
pub(crate) fn check_marks_series(panel: &Config, series: &SeriesConfig) -> Result<()> {
    let refuse = |reason: &'static str| {
        Err(FiggyError::VectorDataUnsupported {
            series_id: series.series_id.to_string(),
            reason,
        })
    };
    // Feynman and energy-level series are drawn on the CPU and written
    // from their own emit, as in every vector export (#234).
    if series.is_dataless() {
        return Ok(());
    }
    if !matches!(panel.draw_style, DrawStyle::Precise) {
        return refuse("a draw style other than Precise");
    }
    if panel.polar().is_some() {
        return refuse("a polar chart");
    }
    if panel.ternary().is_some() {
        return refuse("a ternary chart");
    }
    if panel.view_3d().is_some() {
        return refuse("a 3D chart");
    }
    // A bar's material other than flat is a texture and lighting over its
    // fill, which has no vector form.
    let flat = |style: &crate::data_config::CategoryBarStyle| {
        matches!(style.material, crate::Material::Flat)
    };
    // Value labels are glyph quads the bar module draws into the data
    // image; the emit writes no text. A series labels its bars where a
    // placement is set and it has label text (the host's strings, one per
    // category; none draws no label).
    let none = |placement: &crate::data_config::CategoryBarLabels| {
        matches!(placement, crate::data_config::CategoryBarLabels::None)
    };
    match &series.render_type {
        // Markers, a line with its fill and step modes, error bars and
        // stems: every part an xy series draws.
        DataRenderType::Xy(_) => Ok(()),
        // A histogram's bins and their pixel column envelope.
        DataRenderType::Histogram(_) => Ok(()),
        DataRenderType::CategoryBars(bars) => {
            let mut overrides = bars.overrides.iter().flatten();
            if !flat(&bars.style)
                || overrides
                    .clone()
                    .filter_map(|o| o.style.as_ref())
                    .any(|s| !flat(s))
            {
                return refuse("a bar material other than Flat");
            }
            let placed = !none(&bars.labels.placement)
                || overrides.any(|o| o.labels.as_ref().is_some_and(|l| !none(l)));
            if placed && !bars.labels.text.is_empty() {
                return refuse("value labels");
            }
            Ok(())
        }
        DataRenderType::RangeBars(bars) => {
            if !flat(&bars.style) {
                return refuse("a bar material other than Flat");
            }
            if !none(&bars.labels.placement) && !bars.labels.text.is_empty() {
                return refuse("value labels");
            }
            Ok(())
        }
        _ => refuse("a series kind without vector marks"),
    }
}

/// One shape's outline as the chunk's header gives it: each vertex is
/// `radius * u + arm * v`, in the marker's y-up frame.
#[derive(Clone, Copy)]
struct Outline {
    flags: u32,
    count: usize,
    /// `(u.x, u.y, v.x, v.y)` per vertex.
    vertices: [[f32; 4]; SLOT_VERTICES],
    /// The half-width of an outline marker's stroke (`STROKE_HALF_PX`).
    stroke_half: f32,
}

/// The header of a chunk: every shape's outline.
pub(crate) struct Outlines([Outline; OUTLINE_SLOTS]);

fn vec4(bytes: &[u8], index: usize) -> [f32; 4] {
    let at = index * 16;
    std::array::from_fn(|k| {
        let w = at + k * 4;
        bytes
            .get(w..w + 4)
            .map_or(0.0, |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    })
}

impl Outlines {
    /// The outlines of a mapped chunk's header.
    pub(crate) fn read(chunk: &[u8]) -> Self {
        Self(std::array::from_fn(|slot| {
            let head = vec4(chunk, slot * SLOT_VEC4S);
            let count = (head[0].to_bits() as usize).min(SLOT_VERTICES);
            Outline {
                flags: head[1].to_bits(),
                count,
                vertices: std::array::from_fn(|k| vec4(chunk, slot * SLOT_VEC4S + 1 + k)),
                stroke_half: head[2],
            }
        }))
    }
}

/// Where the marks of one dispatch are drawn: the viewport the panel's
/// data is drawn in, which maps the records' normalized coordinates to the
/// export's pixels.
#[derive(Clone, Copy)]
pub(crate) struct MarksViewport(pub(crate) Rect);

impl MarksViewport {
    /// The export pixel of the normalized coordinate `ndc` (y up), as the
    /// rasterizer's viewport transform places it.
    fn pixel(self, ndc: [f32; 2]) -> [f32; 2] {
        let r = self.0;
        [
            r.x as f32 + (ndc[0] + 1.0) * 0.5 * r.width as f32,
            r.y as f32 + (1.0 - ndc[1]) * 0.5 * r.height as f32,
        ]
    }
}

/// A premultiplied colour as the straight colour the file writes.
fn straight(premul: [f32; 4]) -> Color {
    let a = premul[3];
    if !(a > 0.0) {
        return Color::new(0.0, 0.0, 0.0, 0.0);
    }
    Color::new(premul[0] / a, premul[1] / a, premul[2] / a, a.min(1.0))
}

/// One marker as [`VectorOut::marker`] writes it, in export pixels.
#[derive(Clone, Copy)]
pub(crate) struct Marker<'a> {
    pub(crate) center: [f32; 2],
    pub(crate) kind: MarkerKind<'a>,
    pub(crate) color: Color,
}

/// What a [`Marker`] is.
#[derive(Clone, Copy)]
pub(crate) enum MarkerKind<'a> {
    /// A marker shape: its outline at `radius` with filled-shape arms
    /// `arm` wide, filled or stroked `2 * stroke_half` wide.
    Shape {
        outline: &'a MarkerOutline,
        radius: f32,
        arm: f32,
        filled: bool,
        stroke_half: f32,
    },
    /// The picked ring: a circle of `radius` stroked `width` wide.
    Ring { radius: f32, width: f32 },
}

/// A shape's outline in the marker's y-up frame, at unit radius and arm
/// (`radius * u + arm * v` per vertex), and how it is drawn.
pub(crate) struct MarkerOutline {
    /// The header slot, the outline's identity in a file.
    pub(crate) slot: u32,
    pub(crate) circle: bool,
    /// Pairs of vertices are separate segments (an open plus or cross),
    /// rather than one closed polygon.
    pub(crate) segments: bool,
    pub(crate) vertices: [[f32; 4]; SLOT_VERTICES],
    pub(crate) count: usize,
}

impl MarkerOutline {
    /// The outline's points at `radius` and `arm`, y down, relative to the
    /// centre.
    pub(crate) fn points(&self, radius: f32, arm: f32) -> impl Iterator<Item = [f32; 2]> + '_ {
        self.vertices[..self.count]
            .iter()
            .map(move |v| [radius * v[0] + arm * v[2], -(radius * v[1] + arm * v[3])])
    }

    /// Whether the outline scales with the radius alone: no vertex reads
    /// the arm.
    pub(crate) fn radius_only(&self) -> bool {
        self.vertices[..self.count]
            .iter()
            .all(|v| v[2] == 0.0 && v[3] == 0.0)
    }

    /// The outline as path segments at `center`, `radius` and `arm`.
    pub(crate) fn path(
        &self,
        center: [f32; 2],
        radius: f32,
        arm: f32,
        segment: &mut dyn FnMut(PathSegment),
    ) {
        if self.circle {
            circle_path(center, radius, segment);
            return;
        }
        let at = |p: [f32; 2]| (center[0] + p[0], center[1] + p[1]);
        for (k, p) in self.points(radius, arm).enumerate() {
            if k == 0 || (self.segments && k % 2 == 0) {
                segment(PathSegment::Move(at(p)));
            } else {
                segment(PathSegment::Line(at(p)));
            }
        }
        if !self.segments && self.count > 0 {
            segment(PathSegment::Close);
        }
    }
}

/// A circle of `radius` at `center` as four cubic arcs, for the writers
/// without a circle element.
fn circle_path(center: [f32; 2], radius: f32, segment: &mut dyn FnMut(PathSegment)) {
    // The cubic that best fits a quarter circle.
    const K: f32 = 0.552_284_8;
    let [cx, cy] = center;
    let (r, k) = (radius, radius * K);
    segment(PathSegment::Move((cx + r, cy)));
    segment(PathSegment::Cubic(
        (cx + r, cy + k),
        (cx + k, cy + r),
        (cx, cy + r),
    ));
    segment(PathSegment::Cubic(
        (cx - k, cy + r),
        (cx - r, cy + k),
        (cx - r, cy),
    ));
    segment(PathSegment::Cubic(
        (cx - r, cy - k),
        (cx - k, cy - r),
        (cx, cy - r),
    ));
    segment(PathSegment::Cubic(
        (cx + k, cy - r),
        (cx + r, cy - k),
        (cx + r, cy),
    ));
    segment(PathSegment::Close);
}

/// A marker written as paths: the form of every writer without symbols.
pub(crate) fn marker_as_paths<O: VectorOut + ?Sized>(out: &mut O, marker: &Marker<'_>) {
    match marker.kind {
        MarkerKind::Shape {
            outline,
            radius,
            arm,
            filled,
            stroke_half,
        } => {
            let paint = if filled && !outline.segments {
                PathPaint::Fill(marker.color)
            } else {
                PathPaint::Stroke {
                    color: marker.color,
                    width: 2.0 * stroke_half,
                    dash: &[],
                    dash_offset: 0.0,
                }
            };
            out.begin_path(paint);
            outline.path(marker.center, radius, arm, &mut |s| out.segment(s));
            out.end_path();
        }
        MarkerKind::Ring { radius, width } => {
            out.begin_path(PathPaint::Stroke {
                color: marker.color,
                width,
                dash: &[],
                dash_offset: 0.0,
            });
            circle_path(marker.center, radius, &mut |s| out.segment(s));
            out.end_path();
        }
    }
}

/// Write the `records` records of a mapped chunk of `kind`, placed in
/// `viewport`.
pub(crate) fn write_chunk(
    out: &mut dyn VectorOut,
    chunk: &[u8],
    kind: ChunkKind,
    records: u32,
    viewport: MarksViewport,
) {
    match kind {
        ChunkKind::Markers => write_markers(out, chunk, records, viewport),
        ChunkKind::Strokes => write_strokes(out, chunk, records, viewport),
        ChunkKind::Fills => write_quads(out, chunk, records, viewport, true),
        ChunkKind::Quads => write_quads(out, chunk, records, viewport, false),
        ChunkKind::BarBodies => {
            for r in (0..records as usize).step_by(2) {
                if let Some(body) = Body::read(chunk, r, viewport) {
                    body.write(out);
                }
            }
        }
        ChunkKind::BarHighlights => {
            for r in (0..records as usize).step_by(3) {
                if let Some(body) = Body::read(chunk, r, viewport) {
                    body.write_highlight(&Under::read(chunk, r), out);
                }
            }
        }
        ChunkKind::RangeBars => {
            for r in (0..records as usize).step_by(4) {
                write_quads(out, chunk_records(chunk, r, 1), 1, viewport, false);
                if let Some(body) = Body::read(chunk, r + 1, viewport) {
                    body.write(out);
                }
                write_quads(out, chunk_records(chunk, r + 3, 1), 1, viewport, false);
            }
        }
    }
}

/// The bytes of a chunk whose records start at record `first` of `chunk`
/// and hold `count` of them, header included, so a writer of whole chunks
/// reads them as its first records. The header vec4s before `first` are
/// the previous records'; no record writer reads the header but the
/// markers'.
fn chunk_records(chunk: &[u8], first: usize, count: usize) -> &[u8] {
    let start = first * RECORD_BYTES as usize;
    let end = (start + HEADER_BYTES as usize + count * RECORD_BYTES as usize).min(chunk.len());
    chunk.get(start.min(end)..end).unwrap_or(&[])
}

/// A circular arc's cubic control distance per radius.
const ARC_K: f32 = 0.552_284_8;

/// A rounded bar body of the bar emit (`bar_emit_body`), in export pixels.
struct Body {
    /// `(x0, y0, x1, y1)`, y down.
    rect: [f32; 4],
    /// The corner radii along x and y: top-left, top-right, bottom-right,
    /// bottom-left.
    radii: [[f32; 2]; 4],
    /// Export pixels per render pixel along x and y.
    scale: [f32; 2],
    /// The export pixel of render pixel 0 along x and y.
    origin: [f32; 2],
    /// The body's premultiplied fill, or a highlight's ring colour.
    paint: [f32; 4],
    /// A body's premultiplied outline colour, or a highlight's emphasis
    /// brightness in its first lane.
    extra: [f32; 4],
    /// The outline or ring width in render pixels.
    width: f32,
    /// A body's progress fade: the split along the value axis (render
    /// pixels), the side past it (1 towards larger pixels, -1 towards
    /// smaller ones, 0 for none) and the remaining opacity; then 1 when the
    /// bar runs along x.
    tail: [f32; 4],
}

impl Body {
    /// The body at record `r` of a chunk, or `None` where the bar draws
    /// nothing.
    fn read(chunk: &[u8], r: usize, viewport: MarksViewport) -> Option<Self> {
        let at = (HEADER_BYTES / 16) as usize + r * 3;
        let meta = vec4(chunk, at + 4);
        if meta[1].to_bits() == 0 {
            return None;
        }
        let px = vec4(chunk, at);
        let p2n = [meta[2], meta[3]];
        let ndc = |x: f32, y: f32| [x * p2n[0] - 1.0, 1.0 - y * p2n[1]];
        let a = viewport.pixel(ndc(px[0], px[1]));
        let b = viewport.pixel(ndc(px[2], px[3]));
        let rect = [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[0].max(b[0]),
            a[1].max(b[1]),
        ];
        let r = viewport.0;
        let scale = [
            p2n[0] * 0.5 * r.width as f32,
            p2n[1] * 0.5 * r.height as f32,
        ];
        let radii = vec4(chunk, at + 1);
        let body = Self {
            rect,
            radii: std::array::from_fn(|k| [radii[k] * scale[0], radii[k] * scale[1]]),
            scale,
            origin: viewport.pixel(ndc(0.0, 0.0)),
            paint: vec4(chunk, at + 2),
            extra: vec4(chunk, at + 3),
            width: meta[0],
            tail: vec4(chunk, at + 5),
        };
        let finite = body
            .rect
            .iter()
            .chain(&body.scale)
            .chain(&body.origin)
            .all(|v| v.is_finite());
        (finite && rect[2] > rect[0] && rect[3] > rect[1]).then_some(body)
    }

    /// The rect inset by the outline width, and its radii: the coverage
    /// band's inner edge (`category_coverage`), the iso-line of the rounded
    /// rect's distance at minus the width. `None` where the band covers the
    /// whole body.
    fn inner(&self) -> Option<([f32; 4], [[f32; 2]; 4])> {
        self.inset(self.width)
    }

    /// The rect inset by `width` render pixels, and its radii, as
    /// [`Self::inner`] insets by the outline width.
    fn inset(&self, width: f32) -> Option<([f32; 4], [[f32; 2]; 4])> {
        let w = [
            width.max(0.0) * self.scale[0],
            width.max(0.0) * self.scale[1],
        ];
        let rect = [
            self.rect[0] + w[0],
            self.rect[1] + w[1],
            self.rect[2] - w[0],
            self.rect[3] - w[1],
        ];
        (rect[2] > rect[0] && rect[3] > rect[1]).then(|| {
            let radii = self
                .radii
                .map(|[rx, ry]| [(rx - w[0]).max(0.0), (ry - w[1]).max(0.0)]);
            (rect, radii)
        })
    }

    /// The body as the draw shades a flat one (`fs_category_bars`,
    /// `range_body_color`): its fill opaque (the coverage is its alpha),
    /// the outline band in the outline colour mixed over the fill by the
    /// outline's alpha, and the part past a progress split at the
    /// remaining opacity.
    fn write(&self, out: &mut dyn VectorOut) {
        let fill = opaque(self.paint);
        let outline = straight(self.extra);
        let band = self.width > 0.0 && outline.a > 0.0;
        let ring = Color::new(
            fill.r + (outline.r - fill.r) * outline.a,
            fill.g + (outline.g - fill.g) * outline.a,
            fill.b + (outline.b - fill.b) * outline.a,
            1.0,
        );
        let inner = if band { self.inner() } else { None };
        let paint = |out: &mut dyn VectorOut, opacity: f32| {
            let with = |c: Color| Color::new(c.r, c.g, c.b, c.a * opacity);
            match (band, inner) {
                // The band covers the body: all of it is the band.
                (true, None) => {
                    out.begin_path(PathPaint::Fill(with(ring)));
                    rounded_rect(out, self.rect, self.radii, false);
                    out.end_path();
                }
                (true, Some((rect, radii))) => {
                    out.begin_path(PathPaint::Fill(with(fill)));
                    rounded_rect(out, rect, radii, false);
                    out.end_path();
                    out.begin_path(PathPaint::Fill(with(ring)));
                    rounded_rect(out, self.rect, self.radii, false);
                    rounded_rect(out, rect, radii, true);
                    out.end_path();
                }
                (false, _) => {
                    out.begin_path(PathPaint::Fill(with(fill)));
                    rounded_rect(out, self.rect, self.radii, false);
                    out.end_path();
                }
            }
        };
        match self.progress() {
            None => paint(out, 1.0),
            Some((before, past, rest)) => {
                out.push_clip_rect(before);
                paint(out, 1.0);
                out.pop_clip();
                out.push_clip_rect(past);
                paint(out, rest);
                out.pop_clip();
            }
        }
    }

    /// A progress fade's two parts as clip rects, the part drawn whole and
    /// the part past the split, and the remaining opacity; `None` for a
    /// body without one.
    fn progress(&self) -> Option<(RectF, RectF, f32)> {
        let (split, side, rest) = (self.tail[0], self.tail[1], self.tail[2]);
        if side == 0.0 || !split.is_finite() {
            return None;
        }
        // The split in export pixels along the value axis, and the body's
        // bounds a pixel out.
        let along_x = self.tail[3] != 0.0;
        let axis = usize::from(!along_x);
        let at = self.origin[axis] + split * self.scale[axis];
        let lo = [self.rect[0] - 1.0, self.rect[1] - 1.0];
        let hi = [self.rect[2] + 1.0, self.rect[3] + 1.0];
        let part = |from: f32, to: f32| {
            let (a, b) = (from.max(lo[axis]), to.min(hi[axis]));
            let (a, b) = (a, b.max(a));
            if along_x {
                RectF {
                    x: a,
                    y: lo[1],
                    width: b - a,
                    height: hi[1] - lo[1],
                }
            } else {
                RectF {
                    x: lo[0],
                    y: a,
                    width: hi[0] - lo[0],
                    height: b - a,
                }
            }
        };
        let (before, past) = if side > 0.0 {
            (part(f32::MIN, at), part(at, f32::MAX))
        } else {
            (part(at, f32::MAX), part(f32::MIN, at))
        };
        Some((before, past, rest.clamp(0.0, 1.0)))
    }

    /// A picked highlight as `fs_category_bar_selection` and
    /// `fs_range_bar_selection` draw it: the inside ring in its colour,
    /// and inside it the emphasis added to what is under it. Where the
    /// body is opaque (`under`, as [`Self::write`] shows it) the sum is
    /// written exactly, as the body's colours brightened; past a progress
    /// split, where the backdrop shows through, it is white at the
    /// emphasis as its opacity, which adds `e · (1 − colour)` instead of
    /// `e` (SVG and PDF have no additive paint every viewer draws).
    fn write_highlight(&self, under: &Under, out: &mut dyn VectorOut) {
        let ring = straight(self.paint);
        let inner = if self.width > 0.0 { self.inner() } else { None };
        if self.width > 0.0 && ring.a > 0.0 {
            out.begin_path(PathPaint::Fill(ring));
            rounded_rect(out, self.rect, self.radii, false);
            if let Some((rect, radii)) = inner {
                rounded_rect(out, rect, radii, true);
            }
            out.end_path();
        }
        let e = self.extra[0].clamp(0.0, 1.0);
        if !(e > 0.0) {
            return;
        }
        let (rect, radii) = if self.width > 0.0 {
            match inner {
                Some(inner) => inner,
                None => return,
            }
        } else {
            (self.rect, self.radii)
        };
        let fill = opaque(under.fill);
        let outline = straight(under.outline);
        let band = under.width > 0.0 && outline.a > 0.0;
        let mixed = Color::new(
            fill.r + (outline.r - fill.r) * outline.a,
            fill.g + (outline.g - fill.g) * outline.a,
            fill.b + (outline.b - fill.b) * outline.a,
            1.0,
        );
        let bright = |c: Color| {
            Color::new(
                (c.r + e).min(1.0),
                (c.g + e).min(1.0),
                (c.b + e).min(1.0),
                1.0,
            )
        };
        let shape =
            |out: &mut dyn VectorOut, paint: Color, hole: Option<([f32; 4], [[f32; 2]; 4])>| {
                out.begin_path(PathPaint::Fill(paint));
                rounded_rect(out, rect, radii, false);
                if let Some((hole, hole_radii)) = hole {
                    rounded_rect(out, hole, hole_radii, true);
                }
                out.end_path();
            };
        let solid = |out: &mut dyn VectorOut| {
            if band && under.width > self.width {
                // The body's outline band reaches inside the ring: its
                // fill inside, the band between.
                match self.inset(under.width) {
                    Some((hole, hole_radii)) => {
                        shape(out, bright(mixed), Some((hole, hole_radii)));
                        out.begin_path(PathPaint::Fill(bright(fill)));
                        rounded_rect(out, hole, hole_radii, false);
                        out.end_path();
                    }
                    None => shape(out, bright(mixed), None),
                }
            } else {
                shape(out, bright(fill), None);
            }
        };
        match self.progress() {
            None => solid(out),
            Some((before, past, _)) => {
                out.push_clip_rect(before);
                solid(out);
                out.pop_clip();
                out.push_clip_rect(past);
                shape(out, Color::new(1.0, 1.0, 1.0, e), None);
                out.pop_clip();
            }
        }
    }
}

/// The body under a picked highlight: its premultiplied fill and outline
/// colours and its outline width in render pixels (`bar_emit_highlight`).
struct Under {
    fill: [f32; 4],
    outline: [f32; 4],
    width: f32,
}

impl Under {
    /// The body record of the highlight at record `r` of a chunk.
    fn read(chunk: &[u8], r: usize) -> Self {
        let at = (HEADER_BYTES / 16) as usize + (r + 2) * 3;
        Self {
            fill: vec4(chunk, at),
            outline: vec4(chunk, at + 1),
            width: vec4(chunk, at + 2)[0],
        }
    }
}

/// A premultiplied colour's straight colour at full opacity, as the flat
/// body shading reads it (`fill.rgb / max(fill.a, 1e-6)`).
fn opaque(premul: [f32; 4]) -> Color {
    let a = premul[3].max(1e-6);
    Color::new(
        (premul[0] / a).clamp(0.0, 1.0),
        (premul[1] / a).clamp(0.0, 1.0),
        (premul[2] / a).clamp(0.0, 1.0),
        1.0,
    )
}

/// The rounded rect `rect` (`(x0, y0, x1, y1)`, y down) with corner radii
/// `radii` (top-left, top-right, bottom-right, bottom-left, each along x and
/// y) as a closed subpath, clockwise on screen, or anticlockwise with
/// `reverse` (a hole under the non-zero rule). Each corner is a quarter
/// ellipse, as `bounded_shading.wgsl`'s `sdf` rounds it.
fn rounded_rect(out: &mut dyn VectorOut, rect: [f32; 4], radii: [[f32; 2]; 4], reverse: bool) {
    let [x0, y0, x1, y1] = rect;
    let half = [(x1 - x0) * 0.5, (y1 - y0) * 0.5];
    let [tl, tr, br, bl] = radii.map(|[rx, ry]| [rx.clamp(0.0, half[0]), ry.clamp(0.0, half[1])]);
    // Each side then each corner: its end and, for a corner, its controls.
    let k = ARC_K;
    let pieces: [([f32; 2], Option<([f32; 2], [f32; 2])>); 8] = [
        ([x1 - tr[0], y0], None),
        (
            [x1, y0 + tr[1]],
            Some(([x1 - tr[0] + k * tr[0], y0], [x1, y0 + tr[1] - k * tr[1]])),
        ),
        ([x1, y1 - br[1]], None),
        (
            [x1 - br[0], y1],
            Some(([x1, y1 - br[1] + k * br[1]], [x1 - br[0] + k * br[0], y1])),
        ),
        ([x0 + bl[0], y1], None),
        (
            [x0, y1 - bl[1]],
            Some(([x0 + bl[0] - k * bl[0], y1], [x0, y1 - bl[1] + k * bl[1]])),
        ),
        ([x0, y0 + tl[1]], None),
        (
            [x0 + tl[0], y0],
            Some(([x0, y0 + tl[1] - k * tl[1]], [x0 + tl[0] - k * tl[0], y0])),
        ),
    ];
    let start = pieces[7].0;
    let p = |q: [f32; 2]| (q[0], q[1]);
    out.segment(PathSegment::Move(p(start)));
    if reverse {
        for i in (0..8).rev() {
            let to = if i == 0 { start } else { pieces[i - 1].0 };
            match pieces[i].1 {
                Some((c1, c2)) if pieces[i].0 != to => {
                    out.segment(PathSegment::Cubic(p(c2), p(c1), p(to)));
                }
                Some(_) => {}
                None => out.segment(PathSegment::Line(p(to))),
            }
        }
    } else {
        let mut from = start;
        for (end, controls) in pieces {
            match controls {
                Some((c1, c2)) if end != from => {
                    out.segment(PathSegment::Cubic(p(c1), p(c2), p(end)));
                }
                Some(_) => {}
                None => out.segment(PathSegment::Line(p(end))),
            }
            from = end;
        }
    }
    out.segment(PathSegment::Close);
}

/// The markers of a chunk.
fn write_markers(out: &mut dyn VectorOut, chunk: &[u8], records: u32, viewport: MarksViewport) {
    let outlines = Outlines::read(chunk);
    let shapes: [MarkerOutline; OUTLINE_SLOTS] = std::array::from_fn(|slot| {
        let o = &outlines.0[slot];
        MarkerOutline {
            slot: slot as u32,
            circle: o.flags & OUTLINE_CIRCLE != 0,
            segments: o.flags & OUTLINE_SEGMENTS != 0 && o.flags & OUTLINE_POLYGON == 0,
            vertices: o.vertices,
            count: o.count,
        }
    });
    let header = (HEADER_BYTES / 16) as usize;
    for i in 0..records as usize {
        let at = header + i * 3;
        let place = vec4(chunk, at);
        let word = place[3].to_bits();
        if word == NO_MARKER {
            continue;
        }
        let color = straight(vec4(chunk, at + 1));
        if !(color.a > 0.0) {
            continue;
        }
        let extra = vec4(chunk, at + 2);
        let center = viewport.pixel([place[0], place[1]]);
        let kind = if word == RING_SLOT {
            MarkerKind::Ring {
                radius: place[2],
                width: extra[1],
            }
        } else {
            let slot = (word & !FILLED_BIT) as usize;
            let Some(outline) = shapes.get(slot) else {
                continue;
            };
            MarkerKind::Shape {
                outline,
                radius: place[2],
                arm: extra[0],
                filled: word & FILLED_BIT != 0,
                stroke_half: outlines.0[slot].stroke_half,
            }
        };
        out.marker(&Marker {
            center,
            kind,
            color,
        });
    }
}

/// The bits of a record word read as a float.
fn word(v: f32) -> u32 {
    v.to_bits()
}

/// The stroked rectangles of a chunk: each from end `a` to end `b`, as wide
/// as the header's half width twice, with butt ends, so its outline is the
/// rectangle the draw fills; a dashed one starts its pattern at the
/// record's dash position.
///
/// An opaque solid stroke is written as subpaths of one path (the writer
/// joins them), which covers what the draw's overlapping rectangles cover.
/// A translucent one is written one path per rectangle, so the overlaps
/// blend twice, as the draw's do.
fn write_strokes(out: &mut dyn VectorOut, chunk: &[u8], records: u32, viewport: MarksViewport) {
    let color = straight(vec4(chunk, 0));
    let head = vec4(chunk, 1);
    let (half_w, count, period) = (head[0], word(head[1]) as usize, head[2]);
    if !(color.a > 0.0 && half_w > 0.0) {
        return;
    }
    // `dash_pattern_on`'s spans (negative spans count as zero); an odd
    // count ends on an "on" span that the next period's first span
    // continues, which a zero "off" span after it keeps.
    let mut dash = [0.0f32; 9];
    let mut dash_len = 0;
    if count > 0 && period > 0.0 {
        let spans = [vec4(chunk, 2), vec4(chunk, 3)];
        for (k, d) in dash.iter_mut().take(count.min(8)).enumerate() {
            *d = spans[k / 4][k % 4].max(0.0);
        }
        dash_len = count.min(8);
        if dash_len % 2 == 1 {
            dash_len += 1;
        }
    }
    let dash = &dash[..dash_len];
    let header = (HEADER_BYTES / 16) as usize;
    for i in 0..records as usize {
        let at = header + i * 3;
        let place = vec4(chunk, at);
        let meta = vec4(chunk, at + 1);
        if word(meta[1]) != 1 {
            continue;
        }
        let a = viewport.pixel([place[0], place[1]]);
        let b = viewport.pixel([place[2], place[3]]);
        out.begin_path(PathPaint::Stroke {
            color,
            width: 2.0 * half_w,
            dash,
            dash_offset: if dash.is_empty() { 0.0 } else { meta[0] },
        });
        out.segment(PathSegment::Move((a[0], a[1])));
        out.segment(PathSegment::Line((b[0], b[1])));
        out.end_path();
    }
}

/// Twice the signed area of triangle `a`, `b`, `c`.
fn cross(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Write `points` as one closed subpath, turned so every subpath of a path
/// winds the same way: the nonzero fill of the path is then the union of
/// its subpaths.
fn polygon(out: &mut dyn VectorOut, points: &[[f32; 2]]) {
    let area: f32 = (0..points.len())
        .map(|k| {
            let (p, q) = (points[k], points[(k + 1) % points.len()]);
            p[0] * q[1] - q[0] * p[1]
        })
        .sum();
    if !(area.abs() > 0.0) {
        return;
    }
    for k in 0..points.len() {
        let p = if area > 0.0 {
            points[k]
        } else {
            points[points.len() - 1 - k]
        };
        out.segment(if k == 0 {
            PathSegment::Move((p[0], p[1]))
        } else {
            PathSegment::Line((p[0], p[1]))
        });
    }
    out.segment(PathSegment::Close);
}

/// The quad records of a chunk: each the two triangles the draw's strip
/// fills over corners `c0` to `c3`, written as the quad `c0 c1 c3 c2` when
/// they meet along their shared edge from either side (any trapezoid or
/// rectangle), else as the two triangles. A quad with a non-finite corner
/// draws nothing, as the draw's triangles do.
///
/// A fill (`union`) is one colour: its chunk is one filled path, so the
/// shared edges of its pieces meet without a seam. Error bar quads join
/// the previous quad's path while they are opaque and of its colour, and a
/// translucent quad is its own path, so overlaps blend twice, as the draw's
/// do.
fn write_quads(
    out: &mut dyn VectorOut,
    chunk: &[u8],
    records: u32,
    viewport: MarksViewport,
    union: bool,
) {
    let header = (HEADER_BYTES / 16) as usize;
    let mut open: Option<Color> = None;
    for i in 0..records as usize {
        let at = header + i * 3;
        let color = straight(vec4(chunk, at + 2));
        let (p, q) = (vec4(chunk, at), vec4(chunk, at + 1));
        let corners = [
            viewport.pixel([p[0], p[1]]),
            viewport.pixel([p[2], p[3]]),
            viewport.pixel([q[0], q[1]]),
            viewport.pixel([q[2], q[3]]),
        ];
        if !(color.a > 0.0) || !corners.iter().flatten().all(|v| v.is_finite()) {
            continue;
        }
        let joins = open.is_some_and(|c| (union || c.a >= 1.0) && c == color);
        if !joins {
            if open.is_some() {
                out.end_path();
            }
            out.begin_path(PathPaint::Fill(color));
            open = Some(color);
        }
        let [c0, c1, c2, c3] = corners;
        if cross(c0, c1, c2) * cross(c1, c2, c3) < 0.0 {
            polygon(out, &[c0, c1, c3, c2]);
        } else {
            polygon(out, &[c0, c1, c2]);
            polygon(out, &[c1, c2, c3]);
        }
    }
    if open.is_some() {
        out.end_path();
    }
}

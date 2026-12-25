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
use crate::layout::Rect;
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
    /// The quads of error bars, each in its own colour.
    Quads,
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
    match &series.render_type {
        // Markers, a line with its fill and step modes, error bars and
        // stems: every part an xy series draws.
        DataRenderType::Xy(_) => Ok(()),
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
    }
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

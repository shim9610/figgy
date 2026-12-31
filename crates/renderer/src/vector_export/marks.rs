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

use super::{EMPTY_BOUNDS, Emphasis, FillTile, PathPaint, VectorOut};

/// The size of the chunk the GPU writes marks into and the export reads
/// back, header included: the most memory a vector export with data marks
/// holds for its marks at once, however many there are (#752).
pub const VECTOR_MARKS_CHUNK_BYTES: u64 = 4 << 20;

/// The chunk's header: [`OUTLINE_SLOTS`] outline slots of
/// [`SLOT_VEC4S`] vec4s (`VECTOR_EMIT_HEADER_VEC4S` in the shader).
pub(crate) const HEADER_BYTES: u64 = 256 * 16;
const SLOT_VEC4S: usize = 16;
const OUTLINE_SLOTS: usize = 16;
/// One record: five vec4s (`VECTOR_EMIT_RECORD_VEC4S`); a marker record
/// uses all five (its outline and ground, #821), every other the first
/// three.
const RECORD_VEC4S: usize = 5;
pub(crate) const RECORD_BYTES: u64 = RECORD_VEC4S as u64 * 16;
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
    /// Rounded bar bodies (`bar_emit_body`'s two records and a shape
    /// record each): category bars with their fill, pattern and outline.
    BarBodies,
    /// Rounded bar bodies' picked highlights, three records each: the
    /// inside ring, the emphasis and the body's fill; the part of the
    /// highlight the chunk writes.
    BarHighlights(HighlightPart),
    /// Range bars, five records each: the whisker quad, the body, the
    /// connector quad and the body's shape record.
    RangeBars,
    /// Box plots, `per` records each (`vector_emit_box_plots`): the stem
    /// and cap quads, the body with its notch, the median quad, then the
    /// mean and the outliers as markers.
    /// `per` records each, or, where one box has more than a chunk holds,
    /// `per` of its records from its record `skip`.
    BoxPlots { per: u32, skip: u32 },
    /// Picked boxes, four records each: a bar highlight and its notch.
    BoxHighlights(HighlightPart),
    /// Violin segments, two records each (`bar_emit_violin`): the
    /// trapezoid's fill and the outline.
    Violins,
    /// A picked violin's segments, two records each: the selection's
    /// outline over the body's emphasis.
    ViolinHighlights(HighlightPart),
    /// Picked raw points: marker records whose ring lies outside the
    /// marker, its width the record's ring stroke.
    PointRings,
    /// A flat heat map's cells, one record each (`field_emit.wgsl`): the
    /// rectangle, its colour and its `(column, row, columns, rows)`.
    Cells,
}

/// Which part of a picked bar's highlight a chunk writes (#752): the
/// draw adds the emphasis to everything under the bar's inside, so the
/// region opens a clip and the emphasis, the piece's layers are written
/// again inside it, and the ring closes it and draws the ring. A body
/// layer, or a highlight written before, written again under a later
/// region is `Over`: as drawn, a highlight's ring without closing anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HighlightPart {
    Region,
    Ring,
    Over,
}

const OUTLINE_POLYGON: u32 = 1;
const OUTLINE_SEGMENTS: u32 = 2;
const OUTLINE_CIRCLE: u32 = 4;
const FILLED_BIT: u32 = 256;
const NO_MARKER: u32 = 0xffff_ffff;
const RING_SLOT: u32 = 0xffff_fffe;
/// A marker record's flags (`MARKER_OUTLINED`, `MARKER_OUTLINE_COLOR`).
const MARKER_OUTLINED: u32 = crate::data_render::MARKER_OUTLINED;
const MARKER_OUTLINE_COLOR: u32 = crate::data_render::MARKER_OUTLINE_COLOR;

/// The most vertices an outline slot holds.
const SLOT_VERTICES: usize = SLOT_VEC4S - 1;

/// Whether a flat body in `material` is written as one colour by the bar
/// emit (`bar_emit.wgsl`'s `bar_emit_lit`): Flat as it is, and Matte,
/// Ceramic and Enamel as their mean lit colour.
fn writes_as_one_colour(material: crate::Material) -> bool {
    matches!(
        material,
        crate::Material::Flat
            | crate::Material::Matte
            | crate::Material::Ceramic
            | crate::Material::Enamel
    )
}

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
    // A draw order paints the markers in a row set's order and a dimmed
    // selection fades the series under its highlighted rows (#1040); the
    // emit writes every series in row order at full opacity.
    if series.draw_order.is_some() {
        return refuse("a draw order (draw_order)");
    }
    if series.highlight_rows.is_some()
        && panel
            .picked_data
            .as_ref()
            .is_some_and(|picked| !picked.rows_look.is_ring())
    {
        return refuse("a dimmed selection (RowsLook::Dim)");
    }
    if panel.polar().is_some() {
        return refuse("a polar chart");
    }
    // A genomic point is placed by its segment's start (#645), which the
    // emit's entries do not read.
    if panel.bottom_x.genomic.is_some() || panel.left_y.genomic.is_some() {
        return refuse("a genomic axis");
    }
    if panel.ternary().is_some() {
        return refuse("a ternary chart");
    }
    if panel.view_3d().is_some() {
        return refuse("a 3D chart");
    }
    // A bar's material is a texture and lighting over its fill. On a flat
    // body the lighting is one colour, and Matte, Ceramic and Enamel vary
    // it by a fine texture of about 1 % at their default strength: the emit
    // writes their mean lit colour (`bar_emit_lit`). The kinds whose
    // texture shows (grain, fibres, brushed streaks, hatching) have no
    // vector form.
    let flat = |style: &crate::data_config::CategoryBarStyle| writes_as_one_colour(style.material);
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
            // A letter bar's outline is drawn into the data image; the
            // emit writes rectangles (#671).
            if bars.letter.is_some() {
                return refuse("letter bars");
            }
            let mut overrides = bars.overrides.iter().flatten();
            if !flat(&bars.style)
                || overrides
                    .clone()
                    .filter_map(|o| o.style.as_ref())
                    .any(|s| !flat(s))
            {
                return refuse(
                    "a bar material whose texture shows (not Flat, Matte, Ceramic or Enamel)",
                );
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
                return refuse(
                    "a bar material whose texture shows (not Flat, Matte, Ceramic or Enamel)",
                );
            }
            if !none(&bars.labels.placement) && !bars.labels.text.is_empty() {
                return refuse("value labels");
            }
            Ok(())
        }
        // Boxes with their whiskers, notches, medians, means and outliers,
        // violins and raw points.
        DataRenderType::BoxPlot(boxes) => {
            let overrides = boxes.overrides.iter().flatten();
            if !writes_as_one_colour(boxes.style.material)
                || overrides
                    .clone()
                    .filter_map(|o| o.style.as_ref())
                    .any(|s| !writes_as_one_colour(s.material))
            {
                return refuse(
                    "a bar material whose texture shows (not Flat, Matte, Ceramic or Enamel)",
                );
            }
            let none = |placement: &crate::data_config::BoxPlotLabels| {
                matches!(placement, crate::data_config::BoxPlotLabels::None)
            };
            let mut overrides = overrides;
            let placed = !none(&boxes.labels.placement)
                || overrides.any(|o| o.labels.as_ref().is_some_and(|l| !none(l)));
            if placed && !boxes.labels.text.is_empty() {
                return refuse("value labels");
            }
            Ok(())
        }
        // A heat map's cells as rectangles (#792): flat shading on a
        // rectangular lattice. Contour lines, interpolated shading and a
        // hexagonal lattice have no rectangle per cell. A banded fill's
        // colour reads the contour lookup table (`band_t`, group 2 binding
        // 6), which no compute stage may bind: the field layout's compute
        // stage already holds the eight storage buffers a device must
        // allow (`create_field_data_bind_group_layout`).
        DataRenderType::Field(field) => {
            if matches!(
                field.matrix.grid_layout,
                crate::data_config::GridLayout::Hexagonal
            ) {
                return refuse("a hexagonal lattice");
            }
            if field.fill.as_ref().is_some_and(|fill| {
                matches!(fill.shading, crate::data_config::Shading::Interpolated)
            }) {
                return refuse("interpolated shading");
            }
            if field
                .fill
                .as_ref()
                .is_some_and(|fill| matches!(fill.mode, crate::data_config::FillMode::Bands))
            {
                return refuse("a banded fill");
            }
            if field.contour.is_some() {
                return refuse("contour lines");
            }
            // Cell borders, gaps and outlines (#827) are drawn by the cell
            // style's own fragment entry; the emit writes plain cells.
            if field
                .fill
                .as_ref()
                .is_some_and(|fill| fill.has_cell_style())
            {
                return refuse("cell borders, gaps or outlines");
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

/// The four words of vec4 `index` of a chunk, as integers.
fn vec4_u32(bytes: &[u8], index: usize) -> [u32; 4] {
    vec4(bytes, index).map(f32::to_bits)
}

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
pub(crate) fn straight(premul: [f32; 4]) -> Color {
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
    /// The outline's colour (#821): a filled shape's outline over its fill
    /// when `Some`; an open shape's stroke, its `color` when `None`.
    pub(crate) outline: Option<Color>,
    /// The ground under an open closed shape's stroke (#821).
    pub(crate) ground: Option<Color>,
}

impl Marker<'_> {
    /// How a shape is painted (#821): its fill, if any, and its stroke's
    /// colour and width, if any. A filled shape is filled in its colour and
    /// stroked only with an outline of its own; an open shape (and an open
    /// plus, cross or tick) is stroked in its outline colour over its
    /// ground, which only a closed outline has.
    pub(crate) fn shape_paint(&self) -> Option<(Option<Color>, Option<(Color, f32)>)> {
        let MarkerKind::Shape {
            outline,
            filled,
            stroke_half,
            ..
        } = self.kind
        else {
            return None;
        };
        let width = 2.0 * stroke_half;
        Some(if filled && !outline.segments {
            (Some(self.color), self.outline.map(|c| (c, width)))
        } else {
            (
                self.ground.filter(|_| !outline.segments),
                Some((self.outline.unwrap_or(self.color), width)),
            )
        })
    }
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
pub(crate) fn circle_path(center: [f32; 2], radius: f32, segment: &mut dyn FnMut(PathSegment)) {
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
            stroke_half,
            ..
        } => {
            let Some((fill, stroke)) = marker.shape_paint() else {
                return;
            };
            if radius == 0.0 {
                // The stroke of an outline shrunk to its centre is a disc
                // of the stroke's half width; a fill covers nothing (as
                // the SVG writer's `marker`).
                if let Some((color, _)) = stroke {
                    out.begin_path(PathPaint::Fill(color));
                    circle_path(marker.center, stroke_half, &mut |s| out.segment(s));
                    out.end_path();
                }
                return;
            }
            // The fill (or the ground), then the stroke over it, centred
            // on the contour as the shader draws them.
            if let Some(color) = fill {
                out.begin_path(PathPaint::Fill(color));
                outline.path(marker.center, radius, arm, &mut |s| out.segment(s));
                out.end_path();
            }
            if let Some((color, width)) = stroke {
                out.begin_path(PathPaint::Stroke {
                    color,
                    width,
                    dash: &[],
                    dash_offset: 0.0,
                    round: false,
                });
                outline.path(marker.center, radius, arm, &mut |s| out.segment(s));
                out.end_path();
            }
        }
        MarkerKind::Ring { radius, width } => {
            out.begin_path(PathPaint::Stroke {
                color: marker.color,
                width,
                dash: &[],
                dash_offset: 0.0,
                round: false,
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
        ChunkKind::Fills => write_fills(out, chunk, records, viewport),
        ChunkKind::Quads => write_quads(out, chunk, records, viewport, false),
        ChunkKind::Cells => write_cells(out, chunk, records, viewport),
        ChunkKind::BarBodies => {
            for r in (0..records as usize).step_by(3) {
                if let Some(body) = Body::read(chunk, r, viewport) {
                    body.with_notch(chunk, r + 2).write(out);
                }
            }
        }
        ChunkKind::BarHighlights(part) => {
            write_body_highlights(out, chunk, records, viewport, 3, None, part);
        }
        ChunkKind::RangeBars => {
            for r in (0..records as usize).step_by(5) {
                write_quads(out, chunk_records(chunk, r, 1), 1, viewport, false);
                if let Some(body) = Body::read(chunk, r + 1, viewport) {
                    body.with_notch(chunk, r + 4).write(out);
                }
                write_quads(out, chunk_records(chunk, r + 3, 1), 1, viewport, false);
            }
        }
        ChunkKind::BoxPlots { per, skip } => {
            // `vector_emit_box_plots`' record order: the stems and caps
            // (0 to 3), the body (4 to 6), the median (7), the mean and the
            // outliers (8 on).
            let shapes = MarkerShapes::read(chunk);
            if skip > 0 {
                // A later part of one box: outliers only.
                write_marker_records(out, chunk, &shapes, 0..records as usize, viewport);
                return;
            }
            let per = (per as usize).max(BOX_FIRST_MARKER);
            for r in (0..records as usize).step_by(per) {
                write_quads(out, chunk_records(chunk, r, 4), 4, viewport, false);
                if let Some(body) = Body::read(chunk, r + 4, viewport) {
                    body.with_notch(chunk, r + 6).write(out);
                }
                write_median(out, chunk, r + 7, viewport);
                write_marker_records(out, chunk, &shapes, r + BOX_FIRST_MARKER..r + per, viewport);
            }
        }
        ChunkKind::BoxHighlights(part) => {
            write_body_highlights(out, chunk, records, viewport, 4, Some(3), part);
        }
        ChunkKind::Violins => write_violins(out, chunk, records, viewport),
        ChunkKind::ViolinHighlights(part) => {
            write_violin_highlights(out, chunk, records, viewport, part);
        }
        ChunkKind::PointRings => write_point_rings(out, chunk, records, viewport),
    }
}

/// The first marker record of a box (`vector_emit_box_plots`): its mean.
const BOX_FIRST_MARKER: usize = 8;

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
    /// A box's notch along the value axis in render pixels: `(low CI,
    /// median, high CI, depth)`, depth 0 for none (`box_body`).
    notch: [f32; 4],
    /// Whether the fill keeps its alpha: every body since translucent bar
    /// fills (#823), as `category_body_color` and `box_body_color` shade
    /// them. A box's notch record still says so explicitly.
    keeps_alpha: bool,
    /// The fill pattern (#790) from the body's shape record
    /// (`bar_emit_shape`): its kind (0 for none), whether it has a colour,
    /// its spacing and line width in render pixels and its premultiplied
    /// colour.
    pattern: (u32, bool, f32, f32, [f32; 4]),
}

impl Body {
    /// The body at record `r` of a chunk, or `None` where the bar draws
    /// nothing.
    fn read(chunk: &[u8], r: usize, viewport: MarksViewport) -> Option<Self> {
        let at = (HEADER_BYTES / 16) as usize + r * RECORD_VEC4S;
        // A body spans two records: its second starts one record on.
        let next = at + RECORD_VEC4S;
        let meta = vec4(chunk, next + 1);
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
            extra: vec4(chunk, next),
            width: meta[0],
            tail: vec4(chunk, next + 2),
            notch: [0.0; 4],
            keeps_alpha: true,
            pattern: (0, false, 0.0, 0.0, [0.0; 4]),
        };
        let finite = body
            .rect
            .iter()
            .chain(&body.scale)
            .chain(&body.origin)
            .all(|v| v.is_finite());
        (finite && rect[2] > rect[0] && rect[3] > rect[1]).then_some(body)
    }

    /// The body with its shape record `r` (`bar_emit_shape`): a box's
    /// notch, whether the fill keeps its alpha, and the fill pattern.
    fn with_notch(mut self, chunk: &[u8], r: usize) -> Self {
        let at = (HEADER_BYTES / 16) as usize + r * RECORD_VEC4S;
        let notch = vec4(chunk, at);
        if notch.iter().all(|v| v.is_finite()) && notch[3] > 0.0 {
            self.notch = notch;
        }
        let words = vec4(chunk, at + 1).map(f32::to_bits);
        self.keeps_alpha = words[0] & 1 != 0;
        self.pattern = (
            words[1],
            words[0] & 2 != 0,
            f32::from_bits(words[2]),
            f32::from_bits(words[3]),
            vec4(chunk, at + 2),
        );
        self
    }

    /// The fill pattern's tile over a fill of `fill` (straight) at
    /// `opacity` (#790), as `fill_pattern_apply` colours it: the pattern's
    /// own colour, or the automatic contrast of the fill. `None` for a
    /// body without a pattern.
    fn tile(&self, fill: Color, opacity: f32) -> Option<FillTile> {
        let (kind, has_color, spacing, width, color) = self.pattern;
        if kind == 0 {
            return None;
        }
        let ink = if has_color {
            straight(color)
        } else {
            crate::data_render::fill_pattern_auto_ink(fill)
        };
        let k = self.width_scale();
        let tile = FillTile {
            kind,
            spacing: spacing * k,
            width: width * k,
            origin: self.origin,
            color: Color::new(ink.r, ink.g, ink.b, ink.a * fill.a.min(1.0) * opacity),
        };
        tile.is_drawn().then_some(tile)
    }

    /// Export pixels per render pixel, for a width.
    fn width_scale(&self) -> f32 {
        (self.scale[0] + self.scale[1]) * 0.5
    }

    /// A notched box's outline in export pixels, as `box_body_distance`
    /// lists its vertices in the box's (across, along) frame: `None` for a
    /// body without a notch.
    fn notch_points(&self) -> Option<[[f32; 2]; 10]> {
        let [low, mid, high, depth] = self.notch;
        if !(depth > 0.0) {
            return None;
        }
        let along_x = self.tail[3] != 0.0;
        let (cross, along) = if along_x { (1, 0) } else { (0, 1) };
        let at = |v: f32| self.origin[along] + v * self.scale[along];
        let (l, r) = (self.rect[cross], self.rect[cross + 2]);
        let (a, z) = (self.rect[along], self.rect[along + 2]);
        let d = depth * self.scale[cross];
        let (low, mid, high) = (at(low), at(mid), at(high));
        let frame = [
            [l, a],
            [r, a],
            [r, low],
            [r - d, mid],
            [r, high],
            [r, z],
            [l, z],
            [l, high],
            [l + d, mid],
            [l, low],
        ];
        Some(frame.map(|[u, v]| if along_x { [v, u] } else { [u, v] }))
    }

    /// The body's own outline: the notched polygon or the rounded rect.
    fn outline_path(&self, sink: &mut dyn FnMut(PathSegment)) {
        match self.notch_points() {
            Some(points) => {
                for (k, p) in points.iter().enumerate() {
                    sink(if k == 0 {
                        PathSegment::Move((p[0], p[1]))
                    } else {
                        PathSegment::Line((p[0], p[1]))
                    });
                }
                sink(PathSegment::Close);
            }
            None => rounded_rect_path(self.rect, self.radii, false, sink),
        }
    }

    /// The body's fill and outline band colours as it shows them: the
    /// fill (opaque for a flat bar, its own alpha for a box) and the
    /// outline over it.
    fn colours(&self, fill: [f32; 4], outline: [f32; 4]) -> (Color, Color) {
        let fill = if self.keeps_alpha {
            fill
        } else {
            let c = opaque(fill);
            [c.r, c.g, c.b, 1.0]
        };
        let ring: [f32; 4] = std::array::from_fn(|k| outline[k] + fill[k] * (1.0 - outline[3]));
        (straight(fill), straight(ring))
    }

    /// A notched box as `box_body_color` shades it: inside its outline (the
    /// even-odd rule, as the shader's crossing test), the fill, and the
    /// outline band within `band` render pixels of an edge, the edges
    /// stroked twice that wide with round joins (the distance to the
    /// nearest edge).
    fn write_notched(&self, out: &mut dyn VectorOut, fill: Color, ring: Option<(Color, f32)>) {
        out.push_clip_path(true, &mut |sink| self.outline_path(sink));
        out.begin_path(PathPaint::Fill(fill));
        self.outline_path(&mut |s| out.segment(s));
        out.end_path();
        if let Some(tile) = self.tile(fill, 1.0) {
            out.begin_path(PathPaint::Pattern(tile));
            self.outline_path(&mut |s| out.segment(s));
            out.end_path();
        }
        if let Some((ring, band)) = ring {
            self.stroke_outline(out, ring, band);
        }
        out.pop_clip();
    }

    /// The edges of the body's outline stroked `2 * band` render pixels
    /// wide in `color`, round: inside a clip to the outline, the band of
    /// points within `band` of an edge.
    fn stroke_outline(&self, out: &mut dyn VectorOut, color: Color, band: f32) {
        if !(band > 0.0 && color.a > 0.0) {
            return;
        }
        out.begin_path(PathPaint::Stroke {
            color,
            width: 2.0 * band * self.width_scale(),
            dash: &[],
            dash_offset: 0.0,
            round: true,
        });
        self.outline_path(&mut |s| out.segment(s));
        out.end_path();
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
    /// `range_body_color`): its fill at its own alpha (#823), the outline
    /// band in the outline colour over the fill, and the part past a
    /// progress split at the remaining opacity.
    fn write(&self, out: &mut dyn VectorOut) {
        let (fill, ring) = self.colours(self.paint, self.extra);
        let band = self.width > 0.0 && self.extra[3] > 0.0;
        // A fill pattern (#790) lies over the whole fill and under the
        // outline band, which the draw mixes over it by the outline's own
        // alpha: the band is then the outline colour over the pattern.
        let patterned = self.pattern.0 != 0;
        let ring = if patterned {
            straight(self.extra)
        } else {
            ring
        };
        if self.notch_points().is_some() {
            self.write_notched(out, fill, band.then_some((ring, self.width)));
            return;
        }
        let inner = if band { self.inner() } else { None };
        let paint = |out: &mut dyn VectorOut, opacity: f32| {
            let with = |c: Color| Color::new(c.r, c.g, c.b, c.a * opacity);
            if patterned {
                out.begin_path(PathPaint::Fill(with(fill)));
                rounded_rect(out, self.rect, self.radii, false);
                out.end_path();
                if let Some(tile) = self.tile(fill, opacity) {
                    out.begin_path(PathPaint::Pattern(tile));
                    rounded_rect(out, self.rect, self.radii, false);
                    out.end_path();
                }
                if band {
                    out.begin_path(PathPaint::Fill(with(ring)));
                    rounded_rect(out, self.rect, self.radii, false);
                    if let Some((rect, radii)) = inner {
                        rounded_rect(out, rect, radii, true);
                    }
                    out.end_path();
                }
                return;
            }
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

    /// The inside a picked bar's emphasis brightens
    /// (`fs_category_bar_selection`, `fs_range_bar_selection`,
    /// `fs_box_plot_selection`: the body less the ring's band) as subpaths:
    /// the rounded rect inset by the ring's width, or nothing where the band
    /// covers the body; a notched box's whole outline, its band left to
    /// the ring over it.
    fn emphasis_region(&self, sink: &mut dyn FnMut(PathSegment)) {
        if self.notch_points().is_some() {
            self.outline_path(sink);
            return;
        }
        let inner = if self.width > 0.0 {
            self.inner()
        } else {
            Some((self.rect, self.radii))
        };
        if let Some((rect, radii)) = inner {
            rounded_rect_path(rect, radii, false, sink);
        }
    }

    /// A picked highlight's ring as the selection passes draw it: the
    /// inside band of the ring's width in its colour, the rounded rect less
    /// its inset, or a notched box's edges stroked round inside its
    /// outline.
    fn write_ring(&self, out: &mut dyn VectorOut) {
        let ring = straight(self.paint);
        if !(self.width > 0.0 && ring.a > 0.0) {
            return;
        }
        if self.notch_points().is_some() {
            out.push_clip_path(true, &mut |sink| self.outline_path(sink));
            self.stroke_outline(out, ring, self.width);
            out.pop_clip();
            return;
        }
        out.begin_path(PathPaint::Fill(ring));
        rounded_rect(out, self.rect, self.radii, false);
        if let Some((rect, radii)) = self.inner() {
            rounded_rect(out, rect, radii, true);
        }
        out.end_path();
    }
}

/// The premultiplied fill of the body under the picked highlight at record
/// `r` of a chunk (`bar_emit_highlight`'s third record).
fn under_fill(chunk: &[u8], r: usize) -> [f32; 4] {
    vec4(chunk, (HEADER_BYTES / 16) as usize + (r + 2) * RECORD_VEC4S)
}

/// Open a picked bar's emphasis (`HighlightPart::Region`): a clip to the
/// region `path` writes (the even-odd rule) and the emphasis `add` over
/// `bounds`. Where the body is translucent the draw brightens the backdrop
/// through it too, which the layers written again do not hold: white at the
/// emphasis is laid under them there, which adds `add · (1 − colour)` for
/// `add` (SVG and PDF have no additive paint every viewer draws).
fn open_emphasis(
    out: &mut dyn VectorOut,
    add: f32,
    bounds: [f32; 4],
    see_through: bool,
    path: &mut dyn FnMut(&mut dyn FnMut(PathSegment)),
) {
    // A region with no subpath (every picked body narrower than its ring's
    // two bands) brightens nothing: its clip is one closed point, which
    // holds no area, never an empty path (a PDF clip needs a path, and SVG
    // readers treat an empty one unevenly). The emphasis is still pushed,
    // so the ring's `close_emphasis` pops what was opened.
    let mut any = false;
    path(&mut |_| any = true);
    if any {
        out.push_clip_path(true, path);
    } else {
        let at = (bounds[0].min(bounds[2]), bounds[1].min(bounds[3]));
        let at = if at.0.is_finite() && at.1.is_finite() {
            at
        } else {
            (0.0, 0.0)
        };
        out.push_clip_path(true, &mut |sink| {
            sink(PathSegment::Move(at));
            sink(PathSegment::Close);
        });
    }
    let emphasis = Emphasis {
        add: add.clamp(0.0, 1.0),
        bounds,
    };
    if see_through && emphasis.writes() {
        let [x0, y0, x1, y1] = bounds;
        out.begin_path(PathPaint::Fill(Color::new(1.0, 1.0, 1.0, emphasis.add)));
        out.segment(PathSegment::Move((x0, y0)));
        out.segment(PathSegment::Line((x1, y0)));
        out.segment(PathSegment::Line((x1, y1)));
        out.segment(PathSegment::Line((x0, y1)));
        out.segment(PathSegment::Close);
        out.end_path();
    }
    out.push_emphasis(emphasis);
}

/// Close a picked bar's emphasis (`HighlightPart::Ring`).
fn close_emphasis(out: &mut dyn VectorOut) {
    out.pop_emphasis();
    out.pop_clip();
}

/// The picked bodies of a highlight chunk, `step` records each, with the
/// notch record `notch` records after each (a box's) when given: their
/// region (`part` `Region`) or their rings.
fn write_body_highlights(
    out: &mut dyn VectorOut,
    chunk: &[u8],
    records: u32,
    viewport: MarksViewport,
    step: usize,
    notch: Option<usize>,
    part: HighlightPart,
) {
    let body = |r: usize| {
        let body = Body::read(chunk, r, viewport)?;
        Some(match notch {
            Some(k) => body.with_notch(chunk, r + k),
            None => body,
        })
    };
    let bodies = || {
        (0..records as usize)
            .step_by(step)
            .filter_map(|r| Some((r, body(r)?)))
    };
    match part {
        HighlightPart::Region => {
            let mut add = 0.0f32;
            let mut bounds = EMPTY_BOUNDS;
            let mut see_through = false;
            for (r, b) in bodies() {
                add = add.max(b.extra[0]);
                bounds = [
                    bounds[0].min(b.rect[0]),
                    bounds[1].min(b.rect[1]),
                    bounds[2].max(b.rect[2]),
                    bounds[3].max(b.rect[3]),
                ];
                // A translucent box fill, or a range bar's part past its
                // progress split (`tail`: a side and an opacity under 1).
                see_through |= (b.keeps_alpha && under_fill(chunk, r)[3] < 1.0)
                    || (b.tail[1] != 0.0 && b.tail[2] < 1.0);
            }
            open_emphasis(out, add, bounds, see_through, &mut |sink| {
                for (_, b) in bodies() {
                    b.emphasis_region(sink);
                }
            });
        }
        HighlightPart::Ring | HighlightPart::Over => {
            if part == HighlightPart::Ring {
                close_emphasis(out);
            }
            for (_, b) in bodies() {
                b.write_ring(out);
            }
        }
    }
}

/// One violin segment of the bar emit (`bar_emit_violin`): its two points
/// `(along, half width)` in render pixels, the member's middle across the
/// category axis and the side sign (0 for a symmetric body), its outline
/// or ring width, whether it has neighbours in its curve, and its colours.
struct ViolinSegment {
    a: [f32; 2],
    b: [f32; 2],
    middle: f32,
    sign: f32,
    width: f32,
    horizontal: bool,
    prev: bool,
    next: bool,
    p2n: [f32; 2],
    /// The body's fill, or a highlight's ring colour (premultiplied).
    paint: [f32; 4],
    /// The body's outline colour, or under a highlight the body's fill.
    under: [f32; 4],
    /// A highlight's emphasis in its first lane.
    extra: [f32; 4],
    /// The fill pattern (#901), as a body's (`Body::pattern`): its kind (0
    /// for none), whether it has a colour, its spacing and line width in
    /// render pixels and its premultiplied colour.
    pattern: (u32, bool, f32, f32, [f32; 4]),
}

impl ViolinSegment {
    /// The segment at record `r` of a chunk, or `None` where it draws
    /// nothing.
    fn read(chunk: &[u8], r: usize) -> Option<Self> {
        let at = (HEADER_BYTES / 16) as usize + r * RECORD_VEC4S;
        // A body spans two records: its second starts one record on.
        let next = at + RECORD_VEC4S;
        let place = vec4(chunk, at);
        let frame = vec4(chunk, next);
        let meta = vec4(chunk, next + 1);
        if frame[3].to_bits() != 1 {
            return None;
        }
        let flags = meta[3].to_bits();
        let seg = Self {
            a: [place[0], place[1]],
            b: [place[2], place[3]],
            middle: frame[0],
            sign: frame[1],
            width: frame[2],
            horizontal: meta[2].to_bits() != 0,
            prev: flags & 1 != 0,
            next: flags & 2 != 0,
            p2n: [meta[0], meta[1]],
            paint: vec4(chunk, at + 1),
            under: vec4(chunk, at + 2),
            extra: vec4(chunk, next + 2),
            pattern: {
                let words = vec4(chunk, at + 3).map(f32::to_bits);
                (
                    words[1],
                    words[0] & 2 != 0,
                    f32::from_bits(words[2]),
                    f32::from_bits(words[3]),
                    vec4(chunk, at + 4),
                )
            },
        };
        place
            .iter()
            .chain(&[seg.middle, seg.sign, seg.width, seg.p2n[0], seg.p2n[1]])
            .all(|v| v.is_finite())
            .then_some(seg)
    }

    /// What the segment's paths are drawn with: segments that share it
    /// join one path.
    fn key(&self) -> [u32; 18] {
        let mut key = [0u32; 18];
        let (kind, has_color, spacing, width, color) = self.pattern;
        for (k, v) in self
            .paint
            .iter()
            .chain(&self.under)
            .chain(&color)
            .enumerate()
        {
            key[k] = v.to_bits();
        }
        key[12] = self.width.to_bits();
        key[13] = self.extra[0].to_bits();
        key[14] = kind;
        key[15] = u32::from(has_color);
        key[16] = spacing.to_bits();
        key[17] = width.to_bits();
        key
    }

    /// The fill pattern's tile over a fill of `fill` (straight), as
    /// `fs_violin` colours it (#901): `Body::tile`'s, from the chart
    /// area's render pixel 0. `None` without a pattern.
    fn tile(&self, fill: Color, viewport: MarksViewport) -> Option<FillTile> {
        let (kind, has_color, spacing, width, color) = self.pattern;
        if kind == 0 {
            return None;
        }
        let ink = if has_color {
            straight(color)
        } else {
            crate::data_render::fill_pattern_auto_ink(fill)
        };
        let k = self.width_scale(viewport);
        let tile = FillTile {
            kind,
            spacing: spacing * k,
            width: width * k,
            origin: viewport.pixel([-1.0, 1.0]),
            color: Color::new(ink.r, ink.g, ink.b, ink.a * fill.a.min(1.0)),
        };
        tile.is_drawn().then_some(tile)
    }

    /// The export pixel `u` render pixels across from the middle (on the
    /// segment's side), at `along` on the value axis.
    fn point(&self, along: f32, u: f32, viewport: MarksViewport) -> [f32; 2] {
        let side = if self.sign == 0.0 { 1.0 } else { self.sign };
        let cross = self.middle + side * u;
        let (x, y) = if self.horizontal {
            (along, cross)
        } else {
            (cross, along)
        };
        viewport.pixel([x * self.p2n[0] - 1.0, 1.0 - y * self.p2n[1]])
    }

    /// Export pixels per render pixel, for a width.
    fn width_scale(&self, viewport: MarksViewport) -> f32 {
        let r = viewport.0;
        (self.p2n[0] * r.width as f32 + self.p2n[1] * r.height as f32) * 0.25
    }

    /// The trapezoid the two half widths span (`violin_coverage`'s fill),
    /// both sides of the middle for a symmetric body.
    fn fill(&self, sink: &mut dyn FnMut(PathSegment), viewport: MarksViewport) {
        let low = |w: f32| if self.sign == 0.0 { -w } else { 0.0 };
        let [a, b] = [self.a, self.b];
        polygon_path(
            sink,
            &[
                self.point(a[0], low(a[1]), viewport),
                self.point(b[0], low(b[1]), viewport),
                self.point(b[0], b[1], viewport),
                self.point(a[0], a[1], viewport),
            ],
        );
    }

    /// The outline's edges as open subpaths (`violin_coverage`'s
    /// distance): the curve's edge on each drawn side, and the caps across
    /// a curve's ends; an edge where the body has no width at either end
    /// is left out, as the shader leaves out its stalk.
    fn edges(&self, out: &mut dyn VectorOut, viewport: MarksViewport) {
        let mut line = |p: [f32; 2], q: [f32; 2]| {
            out.segment(PathSegment::Move((p[0], p[1])));
            out.segment(PathSegment::Line((q[0], q[1])));
        };
        let [a, b] = [self.a, self.b];
        if a[1] > 0.0 || b[1] > 0.0 {
            line(
                self.point(a[0], a[1], viewport),
                self.point(b[0], b[1], viewport),
            );
            if self.sign == 0.0 {
                line(
                    self.point(a[0], -a[1], viewport),
                    self.point(b[0], -b[1], viewport),
                );
            }
        }
        let low = |w: f32| if self.sign == 0.0 { -w } else { 0.0 };
        for (end, has) in [(a, self.prev), (b, self.next)] {
            if !has && end[1] > 0.0 {
                line(
                    self.point(end[0], low(end[1]), viewport),
                    self.point(end[0], end[1], viewport),
                );
            }
        }
    }

    /// A one-sided half's straight side along the middle, over the
    /// segment's value range where the body has a width: butt ends, as the
    /// shader measures it only inside the range.
    fn side(&self, out: &mut dyn VectorOut, viewport: MarksViewport) {
        if self.sign != 0.0 && (self.a[1] > 0.0 || self.b[1] > 0.0) {
            let p = self.point(self.a[0], 0.0, viewport);
            let q = self.point(self.b[0], 0.0, viewport);
            out.segment(PathSegment::Move((p[0], p[1])));
            out.segment(PathSegment::Line((q[0], q[1])));
        }
    }
}

/// The runs of a violin chunk: consecutive segments of the same colours
/// and width, each `(first record, end record)`.
fn violin_runs(chunk: &[u8], records: u32) -> impl Iterator<Item = (usize, usize)> + '_ {
    let records = records as usize;
    let mut r = 0;
    std::iter::from_fn(move || {
        while r < records {
            let Some(first) = ViolinSegment::read(chunk, r) else {
                r += 2;
                continue;
            };
            let key = first.key();
            let start = r;
            r += 2;
            while r < records && ViolinSegment::read(chunk, r).is_some_and(|s| s.key() == key) {
                r += 2;
            }
            return Some((start, r));
        }
        None
    })
}

/// The segments of records `run` of a violin chunk.
fn violin_run(
    chunk: &[u8],
    run: (usize, usize),
) -> impl Iterator<Item = ViolinSegment> + Clone + '_ {
    (run.0..run.1)
        .step_by(2)
        .filter_map(|r| ViolinSegment::read(chunk, r))
}

/// A run's outline (`ViolinSegment::edges`, `ViolinSegment::side`) in
/// `color`, `width` render pixels wide.
fn violin_outline(
    out: &mut dyn VectorOut,
    run: impl Iterator<Item = ViolinSegment> + Clone,
    viewport: MarksViewport,
    color: Color,
    width: f32,
) {
    let Some(first) = run.clone().next() else {
        return;
    };
    let width = width * first.width_scale(viewport);
    if !(color.a > 0.0 && width > 0.0) {
        return;
    }
    for round in [true, false] {
        out.begin_path(PathPaint::Stroke {
            color,
            width,
            dash: &[],
            dash_offset: 0.0,
            round,
        });
        for seg in run.clone() {
            if round {
                seg.edges(out, viewport);
            } else {
                seg.side(out, viewport);
            }
        }
        out.end_path();
    }
}

/// The violin segments of a chunk, as `fs_violin` draws them. Consecutive
/// segments of the same colours and width are one fill path, the union of
/// their trapezoids (they tile without overlap, as the shader's segments
/// own their pixels), and one outline path: every edge stroked round,
/// twice as wide as the band's half width, covers the points within it of
/// the nearest edge, as the shader's distance does. A one-sided half's
/// straight side is a butt stroke of its own.
///
/// The outline band is the outline's colour over the fill inside the body
/// and over the backdrop outside it, where the draw mixes it as one colour
/// with the fill under it: the same where the outline is opaque.
fn write_violins(out: &mut dyn VectorOut, chunk: &[u8], records: u32, viewport: MarksViewport) {
    for run in violin_runs(chunk, records) {
        let segments = violin_run(chunk, run);
        let Some(first) = segments.clone().next() else {
            continue;
        };
        let fill = straight(first.paint);
        if fill.a > 0.0 {
            out.begin_path(PathPaint::Fill(fill));
            for seg in segments.clone() {
                seg.fill(&mut |s| out.segment(s), viewport);
            }
            out.end_path();
            // The pattern over the fill and under the outline (#901).
            if let Some(tile) = first.tile(fill, viewport) {
                out.begin_path(PathPaint::Pattern(tile));
                for seg in segments.clone() {
                    seg.fill(&mut |s| out.segment(s), viewport);
                }
                out.end_path();
            }
        }
        violin_outline(out, segments, viewport, straight(first.under), first.width);
    }
}

/// A picked violin's segments, as `fs_violin_selection` draws them: its
/// region (`part` `Region`), the union of the selected curve's trapezoids,
/// under which the emphasis brightens what lies there, or its ring, the
/// outline in the selection's colour and width.
fn write_violin_highlights(
    out: &mut dyn VectorOut,
    chunk: &[u8],
    records: u32,
    viewport: MarksViewport,
    part: HighlightPart,
) {
    let segments = || {
        (0..records as usize)
            .step_by(2)
            .filter_map(|r| ViolinSegment::read(chunk, r))
    };
    match part {
        HighlightPart::Region => {
            let mut add = 0.0f32;
            let mut bounds = EMPTY_BOUNDS;
            let mut see_through = false;
            for seg in segments() {
                add = add.max(seg.extra[0]);
                see_through |= seg.under[3] < 1.0;
                seg.fill(&mut |s| super::grow_bounds(&mut bounds, &s), viewport);
            }
            open_emphasis(out, add, bounds, see_through, &mut |sink| {
                for seg in segments() {
                    seg.fill(sink, viewport);
                }
            });
        }
        HighlightPart::Ring | HighlightPart::Over => {
            if part == HighlightPart::Ring {
                close_emphasis(out);
            }
            for run in violin_runs(chunk, records) {
                let segments = violin_run(chunk, run);
                if let Some(first) = segments.clone().next() {
                    violin_outline(out, segments, viewport, straight(first.paint), first.width);
                }
            }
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
    rounded_rect_path(rect, radii, reverse, &mut |s| out.segment(s));
}

/// [`rounded_rect`] into `sink`.
fn rounded_rect_path(
    rect: [f32; 4],
    radii: [[f32; 2]; 4],
    reverse: bool,
    sink: &mut dyn FnMut(PathSegment),
) {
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
    sink(PathSegment::Move(p(start)));
    if reverse {
        for i in (0..8).rev() {
            let to = if i == 0 { start } else { pieces[i - 1].0 };
            match pieces[i].1 {
                Some((c1, c2)) if pieces[i].0 != to => {
                    sink(PathSegment::Cubic(p(c2), p(c1), p(to)));
                }
                Some(_) => {}
                None => sink(PathSegment::Line(p(to))),
            }
        }
    } else {
        let mut from = start;
        for (end, controls) in pieces {
            match controls {
                Some((c1, c2)) if end != from => {
                    sink(PathSegment::Cubic(p(c1), p(c2), p(end)));
                }
                Some(_) => {}
                None => sink(PathSegment::Line(p(end))),
            }
            from = end;
        }
    }
    sink(PathSegment::Close);
}

/// The marker shapes of a chunk's header, and each one's stroke
/// half-width.
struct MarkerShapes {
    shapes: [MarkerOutline; OUTLINE_SLOTS],
    stroke_half: [f32; OUTLINE_SLOTS],
}

impl MarkerShapes {
    fn read(chunk: &[u8]) -> Self {
        let outlines = Outlines::read(chunk);
        Self {
            shapes: std::array::from_fn(|slot| {
                let o = &outlines.0[slot];
                MarkerOutline {
                    slot: slot as u32,
                    circle: o.flags & OUTLINE_CIRCLE != 0,
                    segments: o.flags & OUTLINE_SEGMENTS != 0 && o.flags & OUTLINE_POLYGON == 0,
                    vertices: o.vertices,
                    count: o.count,
                }
            }),
            stroke_half: std::array::from_fn(|slot| outlines.0[slot].stroke_half),
        }
    }
}

/// One marker record of a chunk (`emit_record`): its centre in export
/// pixels, its radius, its outline slot and filled bit, its colour and its
/// extra floats; `None` for a record that draws nothing.
struct MarkerRecord {
    center: [f32; 2],
    radius: f32,
    word: u32,
    color: Color,
    /// `(arm, ring stroke, stroke half-width, MARKER_* flags)`.
    extra: [f32; 4],
    /// The outline colour a filled shape is outlined in, or an open
    /// shape's stroke of its own (#821).
    outline: Option<Color>,
    ground: Option<Color>,
}

impl MarkerRecord {
    fn read(chunk: &[u8], r: usize, viewport: MarksViewport) -> Option<Self> {
        let at = (HEADER_BYTES / 16) as usize + r * RECORD_VEC4S;
        let place = vec4(chunk, at);
        let word = place[3].to_bits();
        let color = straight(vec4(chunk, at + 1));
        let extra = vec4(chunk, at + 2);
        let flags = extra[3].to_bits();
        let outline_premul = vec4(chunk, at + 3);
        // The outline of its own (#821): an open shape's stroke defaults to
        // the colour, a filled shape has none unless outlined.
        let outline = (flags & MARKER_OUTLINE_COLOR != 0).then(|| straight(outline_premul));
        let outline = match (outline, flags & MARKER_OUTLINED != 0) {
            (Some(c), _) => Some(c),
            (None, true) => Some(color),
            (None, false) => None,
        };
        let ground = Some(straight(vec4(chunk, at + 4))).filter(|g| g.a > 0.0);
        let shows = color.a > 0.0 || outline.is_some_and(|c| c.a > 0.0) || ground.is_some();
        (word != NO_MARKER && shows).then(|| Self {
            center: viewport.pixel([place[0], place[1]]),
            radius: place[2],
            word,
            color,
            extra,
            outline,
            ground,
        })
    }

    /// The record's outline among `shapes`, with whether it is filled and
    /// its stroke's half-width: the record's own (#822), or the header's
    /// default where a record carries none.
    fn outline<'a>(&self, shapes: &'a MarkerShapes) -> Option<(&'a MarkerOutline, bool, f32)> {
        let slot = (self.word & !FILLED_BIT) as usize;
        let outline = shapes.shapes.get(slot)?;
        let half = if self.extra[2] > 0.0 {
            self.extra[2]
        } else {
            shapes.stroke_half[slot]
        };
        Some((outline, self.word & FILLED_BIT != 0, half))
    }
}

/// The markers of a chunk.
fn write_markers(out: &mut dyn VectorOut, chunk: &[u8], records: u32, viewport: MarksViewport) {
    let shapes = MarkerShapes::read(chunk);
    write_marker_records(out, chunk, &shapes, 0..records as usize, viewport);
}

/// The marker records `range` of a chunk whose header holds `shapes`.
fn write_marker_records(
    out: &mut dyn VectorOut,
    chunk: &[u8],
    shapes: &MarkerShapes,
    range: std::ops::Range<usize>,
    viewport: MarksViewport,
) {
    for r in range {
        let Some(m) = MarkerRecord::read(chunk, r, viewport) else {
            continue;
        };
        let kind = if m.word == RING_SLOT {
            MarkerKind::Ring {
                radius: m.radius,
                width: m.extra[1],
            }
        } else {
            let Some((outline, filled, stroke_half)) = m.outline(shapes) else {
                continue;
            };
            MarkerKind::Shape {
                outline,
                radius: m.radius,
                arm: m.extra[0],
                filled,
                stroke_half,
            }
        };
        out.marker(&Marker {
            center: m.center,
            kind,
            color: m.color,
            outline: m.outline,
            ground: m.ground,
        });
    }
}

/// The picked raw points of a chunk, as `fs_box_point_selection` rings
/// them: every point within the record's ring width outside the marker's
/// outline (the outline's distance from 0 to the width), written as the
/// outline stroked twice that wide with round joins, clipped to the
/// outside of the shape. An open plus or cross has no inside: its ring is
/// the stroke alone, as its distance is the strokes'.
fn write_point_rings(out: &mut dyn VectorOut, chunk: &[u8], records: u32, viewport: MarksViewport) {
    let shapes = MarkerShapes::read(chunk);
    for r in 0..records as usize {
        let Some(m) = MarkerRecord::read(chunk, r, viewport) else {
            continue;
        };
        let Some((outline, _, _)) = m.outline(&shapes) else {
            continue;
        };
        let (ring, arm) = (m.extra[1], m.extra[0]);
        if !(ring > 0.0) {
            continue;
        }
        let clipped = !outline.segments;
        if clipped {
            // The shape's outside: a square around the ring with the shape
            // as its hole.
            let reach = 2.0 * (m.radius + arm) + ring + 2.0;
            let [cx, cy] = m.center;
            out.push_clip_path(true, &mut |sink| {
                sink(PathSegment::Move((cx - reach, cy - reach)));
                sink(PathSegment::Line((cx + reach, cy - reach)));
                sink(PathSegment::Line((cx + reach, cy + reach)));
                sink(PathSegment::Line((cx - reach, cy + reach)));
                sink(PathSegment::Close);
                outline.path(m.center, m.radius, arm, sink);
            });
        }
        out.begin_path(PathPaint::Stroke {
            color: m.color,
            width: 2.0 * ring,
            dash: &[],
            dash_offset: 0.0,
            round: true,
        });
        outline.path(m.center, m.radius, arm, &mut |s| out.segment(s));
        out.end_path();
        if clipped {
            out.pop_clip();
        }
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
        let at = header + i * RECORD_VEC4S;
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
            round: false,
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
    polygon_path(&mut |s| out.segment(s), points);
}

/// [`polygon`] into `sink`.
fn polygon_path(sink: &mut dyn FnMut(PathSegment), points: &[[f32; 2]]) {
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
        sink(if k == 0 {
            PathSegment::Move((p[0], p[1]))
        } else {
            PathSegment::Line((p[0], p[1]))
        });
    }
    sink(PathSegment::Close);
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
        let at = header + i * RECORD_VEC4S;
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

/// A box's median quad at record `r` (`vector_emit_box_plots`): a solid
/// one as a quad ([`write_quads`]), a dashed one (#901) as its centre line
/// stroked as wide as the quad with butt ends and its dash pattern, from
/// its first end, as `fs_box_plot` keeps the "on" spans. The record's
/// last two vec4s hold the dash's first six spans and the quad's length,
/// both in render pixels (`bar_emit_median_dash`).
fn write_median(out: &mut dyn VectorOut, chunk: &[u8], r: usize, viewport: MarksViewport) {
    let at = (HEADER_BYTES / 16) as usize + r * RECORD_VEC4S;
    let (spans, tail) = (vec4(chunk, at + 3), vec4(chunk, at + 4));
    let color = straight(vec4(chunk, at + 2));
    let (p, q) = (vec4(chunk, at), vec4(chunk, at + 1));
    let [c0, c1, c2, c3] = [
        viewport.pixel([p[0], p[1]]),
        viewport.pixel([p[2], p[3]]),
        viewport.pixel([q[0], q[1]]),
        viewport.pixel([q[2], q[3]]),
    ];
    let mid = |u: [f32; 2], v: [f32; 2]| [(u[0] + v[0]) * 0.5, (u[1] + v[1]) * 0.5];
    let (a, b) = (mid(c0, c1), mid(c2, c3));
    let length = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
    let width = ((c1[0] - c0[0]).powi(2) + (c1[1] - c0[1]).powi(2)).sqrt();
    let k = length / tail[2];
    let dashed = spans[0] > 0.0
        && color.a > 0.0
        && k.is_finite()
        && k > 0.0
        && width > 0.0
        && a.iter().chain(&b).all(|v| v.is_finite());
    if !dashed {
        write_quads(out, chunk_records(chunk, r, 1), 1, viewport, false);
        return;
    }
    // `dash_pattern_on`'s spans, negative ones as zero, an odd count
    // closed by a zero "off" span (none of the presets has one).
    let mut dash = [0.0f32; 6];
    let mut len = 0;
    for (d, v) in dash.iter_mut().zip(spans.iter().chain(&tail[..2])) {
        if *v > 0.0 {
            *d = v * k;
            len += 1;
        } else {
            break;
        }
    }
    let len = len + len % 2;
    out.begin_path(PathPaint::Stroke {
        color,
        width,
        dash: &dash[..len.min(6)],
        dash_offset: 0.0,
        round: false,
    });
    out.segment(PathSegment::Move((a[0], a[1])));
    out.segment(PathSegment::Line((b[0], b[1])));
    out.end_path();
}

/// A line's fill pieces (`vector_emit_area_pieces`): their union in the
/// fill's colour ([`write_quads`]), then, for a patterned fill (#901), the
/// same pieces painted with the pattern's tile, as `area_fill_color` draws
/// the pattern over the fill. The pattern is the chunk header's: `(kind,
/// spacing, line width, has colour)` in render pixels, its premultiplied
/// colour and the render pixel's size in NDC.
fn write_fills(out: &mut dyn VectorOut, chunk: &[u8], records: u32, viewport: MarksViewport) {
    write_quads(out, chunk, records, viewport, true);
    let head = vec4(chunk, 0);
    let kind = head[0].round();
    if !(kind >= 1.0) {
        return;
    }
    let header = (HEADER_BYTES / 16) as usize;
    // The fill's colour: every piece of a chunk has it.
    let Some(fill) = (0..records as usize)
        .map(|i| straight(vec4(chunk, header + i * RECORD_VEC4S + 2)))
        .find(|c| c.a > 0.0)
    else {
        return;
    };
    let ink = if head[3] > 0.5 {
        straight(vec4(chunk, 1))
    } else {
        crate::data_render::fill_pattern_auto_ink(fill)
    };
    let p2n = vec4(chunk, 2);
    let r = viewport.0;
    // Export pixels per render pixel, for a width.
    let k = (p2n[0] * r.width as f32 + p2n[1] * r.height as f32) * 0.25;
    let tile = FillTile {
        kind: kind as u32,
        spacing: head[1] * k,
        width: head[2] * k,
        origin: viewport.pixel([-1.0, 1.0]),
        color: Color::new(ink.r, ink.g, ink.b, ink.a * fill.a.min(1.0)),
    };
    if !tile.is_drawn() {
        return;
    }
    out.begin_path(PathPaint::Pattern(tile));
    for i in 0..records as usize {
        let at = header + i * RECORD_VEC4S;
        if !(vec4(chunk, at + 2)[3] > 0.0) {
            continue;
        }
        let (p, q) = (vec4(chunk, at), vec4(chunk, at + 1));
        let corners = [
            viewport.pixel([p[0], p[1]]),
            viewport.pixel([p[2], p[3]]),
            viewport.pixel([q[0], q[1]]),
            viewport.pixel([q[2], q[3]]),
        ];
        if !corners.iter().flatten().all(|v| v.is_finite()) {
            continue;
        }
        let [c0, c1, c2, c3] = corners;
        if cross(c0, c1, c2) * cross(c1, c2, c3) < 0.0 {
            polygon(out, &[c0, c1, c3, c2]);
        } else {
            polygon(out, &[c0, c1, c2]);
            polygon(out, &[c1, c2, c3]);
        }
    }
    out.end_path();
}

/// A run of heat map cells along a row, of one colour, in export pixels:
/// `x` and `y` are the run's two `x` and two `y` edges as the cells' NDC
/// corners place them (either order).
struct CellRun {
    x: [f32; 2],
    y: [f32; 2],
    color: Color,
    /// The run's last column, its row, and the grid's columns and rows.
    last: u32,
    row: u32,
    size: [u32; 2],
}

impl CellRun {
    /// The run as the raster paints it: each edge on the pixel boundary
    /// the fill's pixel-centre lookup puts it on, then, for an opaque run,
    /// half a pixel under the next column's and the next row's cells,
    /// which are written after it, so a viewer's antialiasing shows no
    /// seam between neighbours.
    fn write(&self, out: &mut dyn VectorOut, open: &mut Option<Color>) {
        let snap = |v: [f32; 2]| [v[0].round(), v[1].round()];
        let (mut x, mut y) = (snap(self.x), snap(self.y));
        if x[0] == x[1] || y[0] == y[1] {
            // No pixel centre falls inside: the raster paints nothing.
            return;
        }
        if self.color.a >= 1.0 {
            // `x[1]` and `y[1]` are the edges shared with the next column
            // and row.
            let grow = |v: &mut [f32; 2]| v[1] += 0.5 * (v[1] - v[0]).signum();
            if self.last + 1 < self.size[0] {
                grow(&mut x);
            }
            if self.row + 1 < self.size[1] {
                grow(&mut y);
            }
        }
        if open.is_some_and(|c| c != self.color) {
            out.end_path();
            *open = None;
        }
        if open.is_none() {
            out.begin_path(PathPaint::Fill(self.color));
            *open = Some(self.color);
        }
        let rect = RectF {
            x: x[0].min(x[1]),
            y: y[0].min(y[1]),
            width: (x[1] - x[0]).abs(),
            height: (y[1] - y[0]).abs(),
        };
        crate::vector_export::rect_path(out, rect);
    }
}

/// Write a chunk of heat map cells (#792): neighbours of one colour along a
/// row are joined into one rectangle, and the rectangles of one colour
/// share a path.
fn write_cells(out: &mut dyn VectorOut, chunk: &[u8], records: u32, viewport: MarksViewport) {
    let header = (HEADER_BYTES / 16) as usize;
    let mut open: Option<Color> = None;
    let mut run: Option<CellRun> = None;
    for i in 0..records as usize {
        let at = header + i * RECORD_VEC4S;
        let rect = vec4(chunk, at);
        let color = straight(vec4(chunk, at + 1));
        let index = vec4_u32(chunk, at + 2);
        let p = viewport.pixel([rect[0], rect[1]]);
        let q = viewport.pixel([rect[2], rect[3]]);
        if !(color.a > 0.0) || ![p, q].iter().flatten().all(|v| v.is_finite()) {
            if let Some(run) = run.take() {
                run.write(out, &mut open);
            }
            continue;
        }
        let [column, row, columns, rows] = index;
        if let Some(r) = run.as_mut()
            && r.row == row
            && r.last + 1 == column
            && r.color == color
            && r.y == [p[1], q[1]]
        {
            r.x[1] = q[0];
            r.last = column;
            continue;
        }
        if let Some(run) = run.take() {
            run.write(out, &mut open);
        }
        run = Some(CellRun {
            x: [p[0], q[0]],
            y: [p[1], q[1]],
            color,
            last: column,
            row,
            size: [columns, rows],
        });
    }
    if let Some(run) = run.take() {
        run.write(out, &mut open);
    }
    if open.is_some() {
        out.end_path();
    }
}

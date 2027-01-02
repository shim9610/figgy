//! The vector export: SVG and PDF files of a chart whose decorations are
//! vector content over a raster data layer (#48).
//!
//! **One emit, more sinks.** The file's decorations come from the same
//! placement pass the raster draws with: [`emit_chart_chrome`] for every
//! panel, [`emit_annotation_layer`] for the annotation layer, the radial
//! chart's [`emit_decoration`](crate::radial) for its labels and title. The
//! emits run on the same scaled, placed document as the PNG export
//! ([`Renderer::prepare_export_frame`]), and [`VectorSink`] hands each part to a
//! [`VectorOut`], the SVG or PDF writer, instead of painting it. So the
//! decorations in the file are the drawn ones by construction.
//!
//! **Order.** The writer reproduces the compositor's z-order
//! (`renderer/composite.rs`): for each panel its [`Slot::Below`] parts, the
//! annotation underlay on the base panel, and the data image of its panel
//! group; then for each panel its [`Slot::Above`] parts, with the annotation
//! overlay after the topmost panel of the parent's area. A [`SlotFilter`]
//! keeps one slot of an emit, which runs once per slot. A group is a panel
//! with the following panels whose `Below` pass places nothing (a
//! [`SlotFilter`] over a counting sink probes it): overlay panels emit no
//! grid, so a plain or overlay document has one data image and each subplot
//! adds one ([`Passes`]).
//!
//! **Data.** The data layer is drawn by the GPU from the column pool, so it
//! is embedded as an image: [`Renderer::paint_export`] paints one group with
//! the chrome off and the image is cropped to the group's data areas. The
//! colourbar ramp and the Milkyway backdrop are images too, painted by the
//! raster's own functions; the Milkyway glow is raster-only and omitted.
//!
//! **DataLess series** (#234). An energy-level series is drawn on the CPU
//! between its panel's GPU data and its value labels. The file writes it
//! from the emit its raster uses, as vector parts clipped to each data
//! piece, between one image of the GPU steps before it and one of those
//! after it ([`DataLess`], [`DataRun`]), so the file stacks as the PNG does.
//!
//! One user unit is one physical pixel of the export; the page is the
//! logical size at 1 px = 0.75 pt.

use std::ops::Range;

use swash::FontRef;

use crate::annotation::{RasterRequest, emit_annotation_layer};
use crate::axis_render::{draw_space_background, emit_chart_chrome};
use crate::color::Color;
use crate::config::{ColorBarOptions, Config, DrawStyle};
use crate::data_config::SeriesConfig;
use crate::data_render::clamp_rect_to_target;
use crate::decoration_render::draw_colorbar_strip;
use crate::error::{FiggyError, Result};
use crate::layout::{Rect, RectF};
use crate::raster::Canvas;
use crate::renderer::{DataSteps, ExportFrame, RasterImage, Renderer, VectorText};
use crate::sink::{Border, PlacedText, Sink, Slot, StrokeStyle, TextRef};
use crate::sketch::{DecoStroker, PathSegment};
use crate::text_render::{FontPolicy, GlyphSink, place_plain_text, place_rich_text};

mod marks;
mod pdf;
mod svg;
#[cfg(feature = "vector-text")]
mod text_fonts;

pub use marks::VECTOR_MARKS_CHUNK_BYTES;
#[cfg(feature = "radial")]
pub(crate) use marks::straight;
pub(crate) use marks::{
    CHUNK_RECORDS, ChunkKind, HEADER_BYTES, HighlightPart, MarksViewport, RECORD_BYTES,
    check_marks_series, write_chunk,
};

pub(crate) use pdf::PdfOut;
pub(crate) use svg::SvgOut;

/// Whether every point of `segment` is finite: the SVG and PDF writers
/// write only finite segments.
fn segment_is_finite(segment: &PathSegment) -> bool {
    let f = |p: &(f32, f32)| p.0.is_finite() && p.1.is_finite();
    match segment {
        PathSegment::Move(p) | PathSegment::Line(p) => f(p),
        PathSegment::Cubic(a, b, c) => f(a) && f(b) && f(c),
        PathSegment::Close => true,
    }
}

/// A vector export's page in points (#904): its size and the rectangle
/// the export's pixels fill on it, `[x, y, width, height]` with `y` from
/// the top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Page {
    pub(crate) size: [f32; 2],
    pub(crate) content: [f32; 4],
}

impl Page {
    /// The page of an export of `logical` pixels on `paper`: the logical
    /// size at 1 px = 0.75 pt without one, else the paper with the chart
    /// scaled uniformly to fit and centred ([`crate::PaperSize`]).
    pub(crate) fn on_paper(logical: (u32, u32), paper: Option<crate::PaperSize>) -> Result<Self> {
        let Some(paper) = paper else {
            return Ok(page_points(logical));
        };
        let (width, height) = (paper.width(), paper.height());
        let valid = |side: f32| side.is_finite() && side > 0.0;
        if !valid(width) || !height.is_none_or(valid) {
            return Err(FiggyError::InvalidPaperSize { width, height });
        }
        let natural = page_points((logical.0.max(1), logical.1.max(1))).size;
        let Some(height) = height else {
            // As tall as the chart's aspect makes it: the chart fills it.
            let size = [width, width * natural[1] / natural[0]];
            if !valid(size[1]) {
                return Err(FiggyError::InvalidPaperSize {
                    width,
                    height: Some(size[1]),
                });
            }
            return Ok(Self {
                size,
                content: [0.0, 0.0, size[0], size[1]],
            });
        };
        let fit = (width / natural[0]).min(height / natural[1]);
        let drawn = [natural[0] * fit, natural[1] * fit];
        Ok(Self {
            size: [width, height],
            content: [
                (width - drawn[0]) * 0.5,
                (height - drawn[1]) * 0.5,
                drawn[0],
                drawn[1],
            ],
        })
    }

    /// Points per physical pixel of an export of `size` pixels, along x
    /// and y.
    pub(crate) fn pixel_scale(&self, size: (u32, u32)) -> [f32; 2] {
        [
            self.content[2] / size.0.max(1) as f32,
            self.content[3] / size.1.max(1) as f32,
        ]
    }
}

/// The page in points of a `logical` pixel size: 1 px = 0.75 pt, the
/// drawing filling it.
pub(crate) fn page_points(logical: (u32, u32)) -> Page {
    let size = [logical.0 as f32 * 0.75, logical.1 as f32 * 0.75];
    Page {
        size,
        content: [0.0, 0.0, size[0], size[1]],
    }
}

/// How a path is painted. Strokes have butt caps, miter joins with limit 4
/// and the dash pattern given, as the raster's tiny-skia strokes.
#[derive(Clone, Copy, Debug)]
pub(crate) enum PathPaint<'a> {
    Fill(Color),
    Stroke {
        color: Color,
        width: f32,
        dash: &'a [f32],
        /// Where along the dash pattern the path starts (SVG's
        /// `stroke-dashoffset`, PDF's dash phase).
        dash_offset: f32,
        /// Round caps and joins, so the stroke covers every point within
        /// half its width of the path: a distance band of the draw (#752).
        /// Butt caps and miter joins otherwise.
        round: bool,
    },
    /// A fill pattern's lines or dots over the fill under it (#790): SVG
    /// `<pattern>`, a PDF tiling pattern.
    Pattern(FillTile),
}

/// A fill pattern (#790) as a tiling paint, in export pixels: what
/// `fill_pattern_apply` (`fill_pattern.wgsl`) draws over a flat fill,
/// as geometry. Lines run where the shader's coverage peaks: `Diagonal`
/// along `x - y` constant and `AntiDiagonal` along `x + y` constant, one
/// every `spacing` across them, through the render pixel origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FillTile {
    /// The pattern's kind: `FillPatternKind` in declaration order from 1
    /// (`fill_pattern_lanes`).
    pub(crate) kind: u32,
    /// The spacing across the lines and the line width (a dot's diameter).
    pub(crate) spacing: f32,
    pub(crate) width: f32,
    /// The export pixel of render pixel 0, where a line and a dot lie.
    pub(crate) origin: [f32; 2],
    /// The lines' colour.
    pub(crate) color: Color,
}

impl FillTile {
    /// The tile's width and height: the spacing, or the spacing times √2
    /// along the axes for diagonal lines.
    pub(crate) fn size(&self) -> f32 {
        if matches!(self.kind, 1 | 2 | 6) {
            self.spacing * std::f32::consts::SQRT_2
        } else {
            self.spacing
        }
    }

    /// Whether the tile draws anything a viewer can tile.
    pub(crate) fn is_drawn(&self) -> bool {
        (1..=7).contains(&self.kind)
            && self.spacing.is_finite()
            && self.spacing >= 1.0
            && self.width.is_finite()
            && self.width > 0.0
            && self.origin.iter().all(|v| v.is_finite())
            && self.color.a > 0.0
    }

    /// The tile's shapes in tile coordinates (`0..size` both ways, the
    /// tile's corner on a line), one closed subpath each, filled by the
    /// non-zero rule: what reaches past the tile is cut by its edge and
    /// drawn again from the next tile.
    pub(crate) fn path(&self, sink: &mut dyn FnMut(PathSegment)) {
        let d = self.size();
        let h = self.width * 0.5;
        let quad = |sink: &mut dyn FnMut(PathSegment), q: [(f32, f32); 4]| {
            sink(PathSegment::Move(q[0]));
            for p in &q[1..] {
                sink(PathSegment::Line(*p));
            }
            sink(PathSegment::Close);
        };
        let vertical = |sink: &mut dyn FnMut(PathSegment)| {
            for c in [0.0, d] {
                quad(
                    sink,
                    [
                        (c - h, -1.0),
                        (c + h, -1.0),
                        (c + h, d + 1.0),
                        (c - h, d + 1.0),
                    ],
                );
            }
        };
        let horizontal = |sink: &mut dyn FnMut(PathSegment)| {
            for c in [0.0, d] {
                quad(
                    sink,
                    [
                        (-1.0, c - h),
                        (d + 1.0, c - h),
                        (d + 1.0, c + h),
                        (-1.0, c + h),
                    ],
                );
            }
        };
        // Half the band's width along x: the band's half width over cos 45°.
        let hx = h * std::f32::consts::SQRT_2;
        let (lo, hi) = (-1.0, d + 1.0);
        let diagonal = |sink: &mut dyn FnMut(PathSegment)| {
            // x - y = c.
            for c in [-d, 0.0, d] {
                quad(
                    sink,
                    [
                        (lo + c - hx, lo),
                        (lo + c + hx, lo),
                        (hi + c + hx, hi),
                        (hi + c - hx, hi),
                    ],
                );
            }
        };
        let anti = |sink: &mut dyn FnMut(PathSegment)| {
            // x + y = c.
            for c in [0.0, d, 2.0 * d] {
                quad(
                    sink,
                    [
                        (c - lo - hx, lo),
                        (c - lo + hx, lo),
                        (c - hi + hx, hi),
                        (c - hi - hx, hi),
                    ],
                );
            }
        };
        match self.kind {
            1 => diagonal(sink),
            2 => anti(sink),
            3 => horizontal(sink),
            4 => vertical(sink),
            5 => {
                vertical(sink);
                horizontal(sink);
            }
            6 => {
                diagonal(sink);
                anti(sink);
            }
            7 => {
                for c in [[0.0, 0.0], [d, 0.0], [0.0, d], [d, d]] {
                    marks::circle_path(c, h, sink);
                }
            }
            _ => {}
        }
    }

    /// The tile's identity in a file: its kind, sizes, origin and colour
    /// as written.
    pub(crate) fn key(&self) -> [u32; 9] {
        let c = self.color;
        [
            self.kind,
            self.spacing.to_bits(),
            self.width.to_bits(),
            self.origin[0].to_bits(),
            self.origin[1].to_bits(),
            c.r.to_bits(),
            c.g.to_bits(),
            c.b.to_bits(),
            c.a.to_bits(),
        ]
    }
}

/// A picked bar's emphasis (#752): the draw adds `add` to every colour
/// under the bar's inside, so the export writes what lies there again,
/// clipped to it, with each colour brightened by `add`. A colour's alpha is
/// kept: a translucent mark brightened over a brightened backdrop blends to
/// the backdrop's blend brightened, as the draw's sum does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Emphasis {
    /// What is added to each colour channel.
    pub(crate) add: f32,
    /// The region's bounds in export pixels, `(x0, y0, x1, y1)`: a path or
    /// marker wholly outside them is left out.
    pub(crate) bounds: [f32; 4],
}

impl Emphasis {
    /// Whether anything is written under it.
    pub(crate) fn writes(&self) -> bool {
        self.add > 0.0 && self.bounds[2] > self.bounds[0] && self.bounds[3] > self.bounds[1]
    }

    /// `color` brightened.
    pub(crate) fn color(&self, color: Color) -> Color {
        Color::new(
            (color.r + self.add).min(1.0),
            (color.g + self.add).min(1.0),
            (color.b + self.add).min(1.0),
            color.a,
        )
    }

    /// Whether the box `b` (`(x0, y0, x1, y1)`) meets the bounds.
    pub(crate) fn meets(&self, b: [f32; 4]) -> bool {
        b[0] <= self.bounds[2]
            && b[2] >= self.bounds[0]
            && b[1] <= self.bounds[3]
            && b[3] >= self.bounds[1]
    }

    /// `paint` brightened.
    pub(crate) fn paint<'a>(&self, paint: PathPaint<'a>) -> PathPaint<'a> {
        match paint {
            PathPaint::Fill(c) => PathPaint::Fill(self.color(c)),
            PathPaint::Stroke {
                color,
                width,
                dash,
                dash_offset,
                round,
            } => PathPaint::Stroke {
                color: self.color(color),
                width,
                dash,
                dash_offset,
                round,
            },
            PathPaint::Pattern(tile) => PathPaint::Pattern(FillTile {
                color: self.color(tile.color),
                ..tile
            }),
        }
    }
}

/// The emphases of one export (#752), with the clip each region was
/// written as, `C` in the writer's own form. The draw adds every picked
/// bar's emphasis to what lies under it, so where two regions overlap it
/// adds both: the export writes a region's layers again once per subset of
/// the earlier regions that can overlap it all at once (a pass: the
/// subset's bounds and the region's meet), clipped to those regions too and
/// brightened by their sum, the smaller subsets first, so each point ends
/// brightened by the emphases of every region that holds it. Subsets whose
/// bounds do not meet are never written; where many picks overlap one
/// another the passes grow with the subsets that do, a cost the host
/// chooses with its picks (rule 10: never capped).
pub(crate) struct Emphases<C> {
    /// The closed regions: clip, emphasis.
    regions: Vec<(C, Emphasis)>,
    /// The open region's emphasis and clip.
    open: Option<(Emphasis, C)>,
    /// The open region's passes: each subset's earlier regions, one after
    /// another in `members`, the subset starting at `starts[pass]`.
    members: Vec<usize>,
    starts: Vec<usize>,
}

impl<C: Clone> Emphases<C> {
    pub(crate) fn new() -> Self {
        Self {
            regions: Vec::new(),
            open: None,
            members: Vec::new(),
            starts: Vec::new(),
        }
    }

    /// Open `emphasis`, written as clip `clip`: its first pass.
    pub(crate) fn push(&mut self, emphasis: Emphasis, clip: C) -> Emphasis {
        self.members.clear();
        self.starts.clear();
        // The empty subset first, then subsets by size, each extended only
        // by a later region whose bounds still meet the subset's.
        self.starts.push(0);
        if emphasis.writes() {
            let mut level = 0..1;
            loop {
                let end = self.starts.len();
                for pass in level.clone() {
                    let (from, to) = self.subset_range(pass);
                    let mut bounds = emphasis.bounds;
                    for &i in &self.members[from..to] {
                        bounds = intersect_bounds(bounds, self.regions[i].1.bounds);
                    }
                    let after = self.members[from..to].last().map_or(0, |&i| i + 1);
                    for i in after..self.regions.len() {
                        let earlier = self.regions[i].1;
                        let common = intersect_bounds(bounds, earlier.bounds);
                        if earlier.writes() && common[2] >= common[0] && common[3] >= common[1] {
                            self.starts.push(self.members.len());
                            self.members.extend_from_within(from..to);
                            self.members.push(i);
                        }
                    }
                }
                if self.starts.len() == end {
                    break;
                }
                level = end..self.starts.len();
            }
        }
        self.open = Some((emphasis, clip));
        emphasis
    }

    /// The members of pass `pass` in `members`.
    fn subset_range(&self, pass: usize) -> (usize, usize) {
        let from = self.starts[pass];
        let to = self
            .starts
            .get(pass + 1)
            .copied()
            .unwrap_or(self.members.len());
        (from, to)
    }

    /// The passes the open emphasis is written in.
    pub(crate) fn passes(&self) -> usize {
        if self.open.is_some() {
            self.starts.len()
        } else {
            1
        }
    }

    /// Pass `pass` of the open emphasis: its emphasis, and each clip of an
    /// earlier region it is written inside of too.
    pub(crate) fn pass(&self, pass: usize, clip: &mut dyn FnMut(&C)) -> Option<Emphasis> {
        self.open.as_ref()?;
        let (from, to) = self.subset_range(pass);
        for &i in &self.members[from..to] {
            clip(&self.regions[i].0);
        }
        self.since(pass, usize::MAX)
    }

    /// The emphasis of pass `pass` for what was written before the `latest`
    /// regions closed last only: the draw brightens a mark by the regions
    /// drawn after it, not by those before it.
    pub(crate) fn since(&self, pass: usize, latest: usize) -> Option<Emphasis> {
        let (base, _) = self.open.as_ref()?;
        let first = self.regions.len().saturating_sub(latest);
        let (from, to) = self.subset_range(pass);
        let mut emphasis = *base;
        for &i in &self.members[from..to] {
            if i >= first {
                emphasis.add = (emphasis.add + self.regions[i].1.add).min(1.0);
            }
        }
        Some(emphasis)
    }

    /// Close the open emphasis. Every region is kept, one that adds
    /// nothing too, so [`Self::since`] counts regions as the draw does.
    pub(crate) fn pop(&mut self) {
        if let Some((emphasis, clip)) = self.open.take() {
            self.regions.push((clip, emphasis));
        }
        self.members.clear();
        self.starts.clear();
    }
}

/// The intersection of two `(x0, y0, x1, y1)` boxes, empty (x1 < x0 or
/// y1 < y0) where they do not meet.
fn intersect_bounds(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ]
}

/// The bounds of `segment`'s points grown into `bounds`.
pub(crate) fn grow_bounds(bounds: &mut [f32; 4], segment: &PathSegment) {
    let mut grow = |p: (f32, f32)| {
        bounds[0] = bounds[0].min(p.0);
        bounds[1] = bounds[1].min(p.1);
        bounds[2] = bounds[2].max(p.0);
        bounds[3] = bounds[3].max(p.1);
    };
    match *segment {
        PathSegment::Move(p) | PathSegment::Line(p) => grow(p),
        PathSegment::Cubic(a, b, p) => {
            grow(a);
            grow(b);
            grow(p);
        }
        PathSegment::Close => {}
    }
}

/// No bounds yet: [`grow_bounds`] starts from it.
pub(crate) const EMPTY_BOUNDS: [f32; 4] = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];

/// A vector file being written: the SVG or PDF writer. Coordinates are in
/// the export's physical pixels, y down. Paths are written segment by
/// segment between [`Self::begin_path`] and [`Self::end_path`]; a path with
/// a non-finite coordinate is dropped.
pub(crate) trait VectorOut {
    fn begin_path(&mut self, paint: PathPaint<'_>);
    fn segment(&mut self, segment: PathSegment);
    fn end_path(&mut self);
    /// Start a block of text at `origin`, rotated by `rotation` (degrees
    /// clockwise about a centre) when given: glyphs and rules until
    /// [`Self::end_text`] are relative to `origin`.
    fn begin_text(&mut self, origin: [f32; 2], rotation: Option<(f32, [f32; 2])>);
    /// The outline of glyph `glyph` of `font` at `size`, hinted when `hint`
    /// says so (the raster's [`crate::text_render::glyph_hinting`]), its pen
    /// at `pen` relative to the text origin.
    ///
    /// With `outline` (#357, its colour and stroke width in output units),
    /// the glyph is stroked that wide along its outline under its fill.
    ///
    /// `text` is the character the glyph draws, when a text placement gave
    /// one (#793): a writer in text mode writes the glyph as that text.
    #[allow(clippy::too_many_arguments)]
    fn glyph(
        &mut self,
        font: FontRef<'static>,
        glyph: u16,
        text: Option<char>,
        size: f32,
        hint: bool,
        pen: [f32; 2],
        color: Color,
        outline: Option<(Color, f32)>,
    );
    fn end_text(&mut self);
    /// Clip what follows, until [`Self::pop_clip`], to `rect`.
    fn push_clip(&mut self, rect: Rect);
    /// Clip what follows, until [`Self::pop_clip`], to `rect`, which need
    /// not fall on whole pixels: a range bar's progress split (#752).
    fn push_clip_rect(&mut self, rect: RectF);
    /// Clip what follows, until [`Self::pop_clip`], to the path `path`
    /// writes into its sink, filled by the even-odd rule when `even_odd`
    /// and the non-zero rule otherwise: a box's notched outline (#752).
    fn push_clip_path(&mut self, even_odd: bool, path: &mut dyn FnMut(&mut dyn FnMut(PathSegment)));
    fn pop_clip(&mut self);
    /// Write every path and marker until [`Self::pop_emphasis`] as
    /// `emphasis` says: brightened, and only where it meets the emphasis'
    /// bounds; nothing at all for an emphasis that adds nothing (#752).
    fn push_emphasis(&mut self, emphasis: Emphasis);
    /// The passes the open emphasis is written in ([`Emphases`]).
    fn emphasis_passes(&self) -> usize;
    /// Write what follows as pass `pass` of the open emphasis, the first
    /// being written from [`Self::push_emphasis`] on.
    fn emphasis_pass(&mut self, pass: usize);
    /// Brighten what follows, in the current pass, by the `latest` regions
    /// closed last only ([`Emphases::since`]): a highlight written again
    /// under a later region.
    fn emphasis_since(&mut self, latest: usize);
    fn pop_emphasis(&mut self);
    /// A straight-alpha image with its top-left pixel at `origin`, one image
    /// pixel per user unit.
    fn image(&mut self, origin: [i32; 2], image: &RasterImage) -> Result<()>;
    /// A data marker of a vector export with data marks (#752). Written as
    /// paths unless the writer has a smaller form.
    fn marker(&mut self, marker: &marks::Marker<'_>) {
        marks::marker_as_paths(self, marker);
    }
}

/// Write the axis-aligned rectangle `r` as a closed subpath.
pub(crate) fn rect_path(out: &mut dyn VectorOut, r: RectF) {
    out.segment(PathSegment::Move((r.x, r.y)));
    out.segment(PathSegment::Line((r.x + r.width, r.y)));
    out.segment(PathSegment::Line((r.x + r.width, r.y + r.height)));
    out.segment(PathSegment::Line((r.x, r.y + r.height)));
    out.segment(PathSegment::Close);
}

/// Whether a rectangle has an area to paint.
fn has_area(r: RectF) -> bool {
    r.x.is_finite()
        && r.y.is_finite()
        && r.width.is_finite()
        && r.height.is_finite()
        && r.width > 0.0
        && r.height > 0.0
}

/// The dash pattern tiny-skia strokes with: an even number (at least two)
/// of non-negative lengths with a positive sum, or solid.
fn valid_dash(dash: &[f32]) -> &[f32] {
    let sum: f32 = dash.iter().sum();
    if dash.len() >= 2 && dash.len() % 2 == 0 && dash.iter().all(|d| *d >= 0.0) && sum > 0.0 {
        dash
    } else {
        &[]
    }
}

/// Keeps the parts of one slot and drops the other: an emit runs once per
/// slot, so the writer keeps no per-slot buffer.
pub(crate) struct SlotFilter<'a> {
    pub(crate) slot: Slot,
    pub(crate) inner: &'a mut dyn Sink,
}

impl Sink for SlotFilter<'_> {
    fn text(&mut self, slot: Slot, text: &PlacedText<'_>) {
        if slot == self.slot {
            self.inner.text(slot, text);
        }
    }
    fn stroke(&mut self, slot: Slot, a: [f32; 2], b: [f32; 2], style: &StrokeStyle<'_>) {
        if slot == self.slot {
            self.inner.stroke(slot, a, b, style);
        }
    }
    fn rect(&mut self, slot: Slot, rect: RectF, fill: Option<Color>, border: Option<Border<'_>>) {
        if slot == self.slot {
            self.inner.rect(slot, rect, fill, border);
        }
    }
    fn triangle(&mut self, slot: Slot, points: [[f32; 2]; 3], color: Color) {
        if slot == self.slot {
            self.inner.triangle(slot, points, color);
        }
    }
    fn path(&mut self, slot: Slot, segments: &[PathSegment], style: &StrokeStyle<'_>) {
        if slot == self.slot {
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
        if slot == self.slot {
            self.inner.polygon(slot, points, fill, border);
        }
    }
    fn ramp(&mut self, slot: Slot, rect: RectF, bar: &ColorBarOptions) {
        if slot == self.slot {
            self.inner.ramp(slot, rect, bar);
        }
    }
    fn image(&mut self, slot: Slot, rect: RectF, clip: RectF, png: &std::sync::Arc<[u8]>) {
        if slot == self.slot {
            self.inner.image(slot, rect, clip, png);
        }
    }
}

/// Counts the parts that paint something: the group probe.
#[derive(Default)]
struct PaintCount(usize);

impl Sink for PaintCount {
    fn text(&mut self, _: Slot, _: &PlacedText<'_>) {
        self.0 += 1;
    }
    fn stroke(&mut self, _: Slot, _: [f32; 2], _: [f32; 2], style: &StrokeStyle<'_>) {
        self.0 += usize::from(style.color.a > 0.0);
    }
    fn rect(&mut self, _: Slot, _: RectF, fill: Option<Color>, border: Option<Border<'_>>) {
        self.0 += usize::from(fill.is_some_and(|c| c.a > 0.0) || border.is_some());
    }
    fn triangle(&mut self, _: Slot, _: [[f32; 2]; 3], color: Color) {
        self.0 += usize::from(color.a > 0.0);
    }
    fn path(&mut self, _: Slot, _: &[PathSegment], style: &StrokeStyle<'_>) {
        self.0 += usize::from(style.color.a > 0.0);
    }
    fn polygon(
        &mut self,
        _: Slot,
        _: &[[f32; 2]],
        fill: Option<Color>,
        border: Option<&StrokeStyle<'_>>,
    ) {
        self.0 += usize::from(
            fill.is_some_and(|c| c.a > 0.0)
                || border.is_some_and(|b| b.color.a > 0.0 && b.width > 0.0),
        );
    }
    fn ramp(&mut self, _: Slot, _: RectF, _: &ColorBarOptions) {
        self.0 += 1;
    }
    fn image(&mut self, _: Slot, _: RectF, _: RectF, _: &std::sync::Arc<[u8]>) {
        self.0 += 1;
    }
}

/// A raster canvas as a straight-alpha image: the canvas is premultiplied,
/// the export's images are not (the PNG export's conversion).
pub(crate) fn canvas_image(canvas: Canvas) -> RasterImage {
    let (width, height) = canvas.size();
    let mut rgba = canvas.into_rgba();
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3];
        if a != 0 && a != 255 {
            let a_f = a as f32 / 255.0;
            for c in &mut px[..3] {
                *c = ((*c as f32 / a_f).round().clamp(0.0, 255.0)) as u8;
            }
        }
    }
    let mut image = RasterImage {
        width,
        height,
        rgba,
    };
    bleed_transparent(&mut image);
    image
}

/// Give every fully transparent pixel of a straight-alpha `image` the
/// colour of a near opaque one, keeping its alpha at zero (#828). A viewer
/// that smooths an image with a separate alpha (a PDF `/SMask`, an SVG
/// `<image>`) mixes a pixel's colour into its neighbours whatever its
/// alpha: a transparent rim of black showed as a pale hairline beside a
/// heat map. Nothing visible at the image's own pixels changes.
///
/// Each row's transparent runs take the colour of the nearer end of the
/// run that is not transparent (left or right), then each row with no
/// such pixel takes the whole of the nearer row that has one (above or
/// below). Two passes over the pixels, in place, nothing allocated.
pub(crate) fn bleed_transparent(image: &mut RasterImage) {
    let (w, h) = (image.width as usize, image.height as usize);
    if w == 0 || h == 0 {
        return;
    }
    let rgba = &mut image.rgba[..w * h * 4];
    let clear = |rgba: &[u8], i: usize| rgba[i * 4 + 3] == 0;
    // Fill pixels `from..to` (indices in pixels), the first half from
    // pixel `lo` and the rest from `hi`, either of which may be absent.
    let fill = |rgba: &mut [u8],
                from: usize,
                to: usize,
                lo: Option<usize>,
                hi: Option<usize>,
                step: usize| {
        let n = (to - from) / step;
        for k in 0..n {
            let src = match (lo, hi) {
                (Some(lo), Some(hi)) => {
                    if k < n.div_ceil(2) {
                        lo
                    } else {
                        hi
                    }
                }
                (Some(lo), None) => lo,
                (None, Some(hi)) => hi,
                (None, None) => return,
            };
            let dst = from + k * step;
            rgba.copy_within(src * 4..src * 4 + 3, dst * 4);
        }
    };
    // Rows: transparent runs between kept pixels.
    let mut empty_rows = 0usize;
    for y in 0..h {
        let row = y * w;
        let mut last: Option<usize> = None;
        let mut x = 0;
        while x < w {
            if !clear(rgba, row + x) {
                last = Some(row + x);
                x += 1;
                continue;
            }
            let start = x;
            while x < w && clear(rgba, row + x) {
                x += 1;
            }
            let next = (x < w).then_some(row + x);
            fill(rgba, row + start, row + x, last, next, 1);
        }
        empty_rows += usize::from(last.is_none());
    }
    if empty_rows == 0 || empty_rows == h {
        return;
    }
    // Columns of whole rows: a row with no kept pixel takes the nearer
    // row that has one, pixel by pixel.
    let empty = |rgba: &[u8], y: usize| (0..w).all(|x| clear(rgba, y * w + x));
    let mut last: Option<usize> = None;
    let mut y = 0;
    while y < h {
        if !empty(rgba, y) {
            last = Some(y);
            y += 1;
            continue;
        }
        let start = y;
        while y < h && empty(rgba, y) {
            y += 1;
        }
        let next = (y < h).then_some(y);
        for x in 0..w {
            fill(
                rgba,
                start * w + x,
                y * w + x,
                last.map(|r| r * w + x),
                next.map(|r| r * w + x),
                w,
            );
        }
    }
}

/// Cut `image` down to `area` in place (`area` inside the image).
pub(crate) fn crop_in_place(image: &mut RasterImage, area: Rect) {
    let width = image.width as usize;
    let row = area.width as usize * 4;
    for y in 0..area.height as usize {
        let src = ((area.y as usize + y) * width + area.x as usize) * 4;
        image.rgba.copy_within(src..src + row, y * row);
    }
    image.rgba.truncate(row * area.height as usize);
    image.width = area.width;
    image.height = area.height;
}

/// The intersection of two pixel rectangles, `None` when empty.
fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.width).min(b.x + b.width);
    let y1 = (a.y + a.height).min(b.y + b.height);
    (x1 > x0 && y1 > y0).then(|| Rect {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    })
}

/// The pixels of the image a colourbar strip `r` (output pixels) is
/// written as: the pixels it covers, cut to `clip`.
fn ramp_area(r: RectF, clip: Rect) -> Option<Rect> {
    if !has_area(r) {
        return None;
    }
    let x0 = r.x.floor().max(0.0);
    let y0 = r.y.floor().max(0.0);
    let x1 = (r.x + r.width).ceil().min(u32::MAX as f32);
    let y1 = (r.y + r.height).ceil().min(u32::MAX as f32);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let covered = Rect {
        x: x0 as u32,
        y: y0 as u32,
        width: (x1 - x0) as u32,
        height: (y1 - y0) as u32,
    };
    intersect(covered, clip)
}

/// Hands every placed part to a [`VectorOut`]: the vector twin of the
/// canvas sink (`decoration_render::CanvasSink`), with the same mapping
/// `(p - origin) * scale`, the same stroke widths, width floors, dashes and
/// sketch curves, and the same text placement. Text glyphs are written at
/// their exact pens (the raster snaps them to its pixel grid).
pub(crate) struct VectorSink<'a> {
    out: &'a mut dyn VectorOut,
    stroker: DecoStroker,
    policy: FontPolicy,
    origin: [f32; 2],
    scale: f32,
    /// The scale the emitted document's pixel values already carry (1 for
    /// a logical document): with `scale` it gives the drawing's pixel
    /// scale, from which its glyphs' hinting is decided (#357).
    carried: f32,
    /// The rectangle the raster's texture covers: a ramp image is cut to it.
    clip: Rect,
    /// The origin of the text being written, in output pixels.
    text_origin: [f32; 2],
    /// The outline of the text being written (#357): its colour and its
    /// reach past the glyph edges, output pixels.
    text_outline: Option<(Color, f32)>,
    /// The character the next glyph draws, from the text placement (#793).
    source: Option<char>,
    /// The first image that could not be written.
    pub(crate) error: Option<FiggyError>,
}

impl<'a> VectorSink<'a> {
    pub(crate) fn new(
        out: &'a mut dyn VectorOut,
        stroker: DecoStroker,
        policy: FontPolicy,
        origin: [f32; 2],
        scale: f32,
        clip: Rect,
    ) -> Self {
        Self {
            out,
            stroker,
            policy,
            origin,
            scale,
            carried: 1.0,
            clip,
            text_origin: [0.0, 0.0],
            text_outline: None,
            source: None,
            error: None,
        }
    }

    /// The sink for a document whose pixel values already carry `scale`
    /// (an export's scaled document): its glyphs are hinted only when the
    /// export is at 1x (#357).
    pub(crate) fn carrying(self, scale: f32) -> Self {
        Self {
            carried: scale,
            ..self
        }
    }

    fn point(&self, p: [f32; 2]) -> (f32, f32) {
        crate::decoration_render::output_point(self.origin, self.scale, p)
    }

    fn place_rect(&self, r: RectF) -> RectF {
        crate::decoration_render::output_rect(self.origin, self.scale, r)
    }

    /// Stroke `points` with `color` at `width` logical pixels and `dash`:
    /// the precise stroker's straight path (`closed` for a rectangle
    /// outline), or the sketch stroker's wobble curve through
    /// `sketch(amplitude, wavelength, seed)`.
    fn stroke_path(
        &mut self,
        color: Color,
        width: f32,
        dash: &[f32],
        precise: &[(f32, f32)],
        closed: bool,
        sketch: impl FnOnce(f32, f32, u32) -> Vec<(f32, f32)>,
        tag: &str,
    ) {
        // `Paint::stroke` raises a width under one pixel to one.
        let width = (width * self.scale).max(1.0);
        // The dash is in logical pixels at 1x: it takes the carried scale
        // too, which the width already holds (#829).
        let dash_scale = self.scale * self.carried;
        let mut scaled = [0.0f32; 8];
        let dash = if dash.is_empty() || dash_scale == 1.0 {
            dash
        } else {
            let n = dash.len().min(scaled.len());
            for (slot, value) in scaled.iter_mut().zip(dash) {
                *slot = value * dash_scale;
            }
            &scaled[..n]
        };
        let dash = valid_dash(dash);
        match self.stroker {
            DecoStroker::Precise => {
                self.out.begin_path(PathPaint::Stroke {
                    color,
                    width,
                    dash,
                    dash_offset: 0.0,
                    round: false,
                });
                for (i, &p) in precise.iter().enumerate() {
                    self.out.segment(if i == 0 {
                        PathSegment::Move(p)
                    } else {
                        PathSegment::Line(p)
                    });
                }
                if closed {
                    self.out.segment(PathSegment::Close);
                }
                self.out.end_path();
            }
            DecoStroker::Sketch {
                amplitude_px,
                wavelength_px,
                seed,
            } => {
                let points = sketch(
                    amplitude_px,
                    wavelength_px,
                    seed ^ crate::sketch::fnv1a(tag),
                );
                let width = width.max(crate::sketch::SKETCH_MIN_STROKE_PX);
                self.out.begin_path(PathPaint::Stroke {
                    color,
                    width,
                    dash,
                    dash_offset: 0.0,
                    round: false,
                });
                let out = &mut *self.out;
                crate::sketch::smooth_cubics(&points, |segment| out.segment(segment));
                self.out.end_path();
            }
        }
    }
}

impl Sink for VectorSink<'_> {
    fn text(&mut self, _slot: Slot, text: &PlacedText<'_>) {
        let origin = self.point([text.origin.0, text.origin.1]);
        let rotation = text.rotation.map(|(degrees, center)| {
            let c = self.point([center.0, center.1]);
            (degrees, [c.0, c.1])
        });
        self.text_origin = [origin.0, origin.1];
        self.text_outline = text.outline.map(|o| (o.color, o.width * self.scale));
        self.out.begin_text([origin.0, origin.1], rotation);
        let (scale, policy) = (self.scale, self.policy);
        match text.text {
            TextRef::Plain {
                text,
                family,
                size,
                color,
            } => place_plain_text(
                self,
                text,
                origin,
                color,
                family,
                size * scale,
                false,
                false,
                policy,
            ),
            TextRef::Rich(rich) | TextRef::ScaledRich { text: rich, .. } => {
                let scale = scale * text.text.rich().map_or(1.0, |(_, own)| own);
                if scale == 1.0 {
                    place_rich_text(self, rich, origin, policy);
                } else {
                    let scaled = crate::decoration::scaled_rich_text(rich, scale);
                    place_rich_text(self, &scaled, origin, policy);
                }
            }
        }
        self.out.end_text();
        self.text_outline = None;
    }

    fn stroke(&mut self, _slot: Slot, a: [f32; 2], b: [f32; 2], style: &StrokeStyle<'_>) {
        if style.color.a <= 0.0 {
            return;
        }
        let (p0, p1) = (self.point(a), self.point(b));
        self.stroke_path(
            style.color,
            style.width,
            style.dash,
            &[p0, p1],
            false,
            |amplitude, wavelength, seed| {
                crate::sketch::sketch_line(p0, p1, amplitude, wavelength, seed)
            },
            style.tag,
        );
    }

    fn rect(&mut self, _slot: Slot, rect: RectF, fill: Option<Color>, border: Option<Border<'_>>) {
        let r = self.place_rect(rect);
        if !has_area(r) {
            return;
        }
        if let Some(fill) = fill.filter(|c| c.a > 0.0) {
            self.out.begin_path(PathPaint::Fill(fill));
            rect_path(self.out, r);
            self.out.end_path();
        }
        if let Some(b) = border {
            let corners = [
                (r.x, r.y),
                (r.x + r.width, r.y),
                (r.x + r.width, r.y + r.height),
                (r.x, r.y + r.height),
            ];
            self.stroke_path(
                b.color,
                b.width,
                &[],
                &corners,
                true,
                |amplitude, wavelength, seed| {
                    crate::sketch::sketch_rect_outline(
                        r.x, r.y, r.width, r.height, amplitude, wavelength, seed,
                    )
                },
                b.tag,
            );
        }
    }

    fn triangle(&mut self, _slot: Slot, points: [[f32; 2]; 3], color: Color) {
        if color.a <= 0.0 {
            return;
        }
        self.out.begin_path(PathPaint::Fill(color));
        for (i, p) in points.iter().enumerate() {
            let p = self.point(*p);
            self.out.segment(if i == 0 {
                PathSegment::Move(p)
            } else {
                PathSegment::Line(p)
            });
        }
        self.out.segment(PathSegment::Close);
        self.out.end_path();
    }

    fn path(&mut self, _slot: Slot, segments: &[PathSegment], style: &StrokeStyle<'_>) {
        if style.color.a <= 0.0 {
            return;
        }
        // As the canvas: one path, a width under a pixel raised to one, the
        // dash scaled, the shape as placed in every style.
        let width = (style.width * self.scale).max(1.0);
        let dash_scale = self.scale * self.carried;
        let mut scaled = [0.0f32; 8];
        let n = style.dash.len().min(scaled.len());
        for (slot, value) in scaled.iter_mut().zip(style.dash) {
            *slot = value * dash_scale;
        }
        let dash = valid_dash(&scaled[..n]);
        self.out.begin_path(PathPaint::Stroke {
            color: style.color,
            width,
            dash,
            dash_offset: 0.0,
            round: false,
        });
        for segment in segments {
            let mapped = match *segment {
                PathSegment::Move(p) => PathSegment::Move(self.point([p.0, p.1])),
                PathSegment::Line(p) => PathSegment::Line(self.point([p.0, p.1])),
                PathSegment::Cubic(c1, c2, p) => PathSegment::Cubic(
                    self.point([c1.0, c1.1]),
                    self.point([c2.0, c2.1]),
                    self.point([p.0, p.1]),
                ),
                PathSegment::Close => PathSegment::Close,
            };
            self.out.segment(mapped);
        }
        self.out.end_path();
    }

    fn polygon(
        &mut self,
        _slot: Slot,
        points: &[[f32; 2]],
        fill: Option<Color>,
        border: Option<&StrokeStyle<'_>>,
    ) {
        if points.len() < 3 {
            return;
        }
        // The placed points, one list per shape written.
        let pts: Vec<(f32, f32)> = points.iter().map(|p| self.point(*p)).collect();
        if let Some(fill) = fill.filter(|c| c.a > 0.0) {
            self.out.begin_path(PathPaint::Fill(fill));
            for (i, p) in pts.iter().enumerate() {
                self.out.segment(if i == 0 {
                    PathSegment::Move(*p)
                } else {
                    PathSegment::Line(*p)
                });
            }
            self.out.segment(PathSegment::Close);
            self.out.end_path();
        }
        if let Some(b) = border.filter(|b| b.color.a > 0.0 && b.width > 0.0) {
            let closed: Vec<(f32, f32)> = pts.iter().copied().chain(pts.first().copied()).collect();
            self.stroke_path(
                b.color,
                b.width,
                b.dash,
                &pts,
                true,
                |amplitude, wavelength, seed| {
                    crate::sketch::sketch_polyline(&closed, amplitude, wavelength, seed)
                },
                b.tag,
            );
        }
    }

    /// The strip painted by the raster's own ramp painter into a canvas of
    /// the pixels it covers, cut to the panel, so its bands are the PNG's.
    fn ramp(&mut self, _slot: Slot, rect: RectF, bar: &ColorBarOptions) {
        let r = self.place_rect(rect);
        let Some(area) = ramp_area(r, self.clip) else {
            return;
        };
        let Some(mut canvas) = Canvas::new(area.width, area.height) else {
            return;
        };
        canvas.translate(-(area.x as f32), -(area.y as f32));
        draw_colorbar_strip(&mut canvas, bar, &r);
        let image = canvas_image(canvas);
        if let Err(e) = self.out.image([area.x as i32, area.y as i32], &image) {
            self.error.get_or_insert(e);
        }
    }

    /// A picture (#830), resampled by the raster's own painter into a
    /// canvas of the pixels it shows, cut to `clip` and the panel, and
    /// written as an image at the export's resolution.
    #[cfg(feature = "annotation-image")]
    fn image(&mut self, _slot: Slot, rect: RectF, clip: RectF, png: &std::sync::Arc<[u8]>) {
        let (r, c) = (self.place_rect(rect), self.place_rect(clip));
        let covered = ramp_area(r, self.clip).zip(ramp_area(c, self.clip));
        let Some(area) = covered.and_then(|(r, c)| intersect(r, c)) else {
            return;
        };
        let Some(mut canvas) = Canvas::new(area.width, area.height) else {
            return;
        };
        canvas.translate(-(area.x as f32), -(area.y as f32));
        crate::annotation_image::paint(&mut canvas, png, r, c);
        let image = canvas_image(canvas);
        if let Err(e) = self.out.image([area.x as i32, area.y as i32], &image) {
            self.error.get_or_insert(e);
        }
    }
}

impl GlyphSink for VectorSink<'_> {
    fn paints(&self) -> bool {
        true
    }

    fn glyph(
        &mut self,
        font: FontRef<'static>,
        glyph: u16,
        size: f32,
        script: bool,
        pen: (f32, f32),
        color: &Color,
    ) {
        let pen = [pen.0 - self.text_origin[0], pen.1 - self.text_origin[1]];
        let pixel_scale = self.scale * self.carried;
        let hint = crate::text_render::glyph_hinting(font, size, pixel_scale, script);
        // The stroke is centred on the edge: twice the reach, the inner
        // half under the fill.
        let outline = self.text_outline.map(|(c, reach)| (c, 2.0 * reach));
        let text = self.source.take();
        self.out
            .glyph(font, glyph, text, size, hint, pen, *color, outline);
    }

    fn source_char(&mut self, ch: char) {
        self.source = Some(ch);
    }

    /// The glyph filled and stroked `2 * reach` wide in `color`, the stroke
    /// under the fill: the raster's stroked mask as a path (#921). It
    /// carries no text, so the mark's character is written once.
    fn glyph_ring(
        &mut self,
        font: FontRef<'static>,
        glyph: u16,
        size: f32,
        script: bool,
        pen: (f32, f32),
        color: &Color,
        reach: f32,
    ) {
        let pen = [pen.0 - self.text_origin[0], pen.1 - self.text_origin[1]];
        let pixel_scale = self.scale * self.carried;
        let hint = crate::text_render::glyph_hinting(font, size, pixel_scale, script);
        self.out.glyph(
            font,
            glyph,
            None,
            size,
            hint,
            pen,
            *color,
            Some((*color, 2.0 * reach)),
        );
    }

    fn rect(&mut self, r: RectF, color: &Color) {
        let r = RectF {
            x: r.x - self.text_origin[0],
            y: r.y - self.text_origin[1],
            ..r
        };
        if !has_area(r) {
            return;
        }
        if let Some((outline, reach)) = self.text_outline {
            self.out.begin_path(PathPaint::Fill(outline));
            rect_path(
                self.out,
                RectF {
                    x: r.x - reach,
                    y: r.y - reach,
                    width: r.width + 2.0 * reach,
                    height: r.height + 2.0 * reach,
                },
            );
            self.out.end_path();
        }
        self.out.begin_path(PathPaint::Fill(*color));
        rect_path(self.out, r);
        self.out.end_path();
    }

    fn polygon(&mut self, points: &[(f32, f32)], color: &Color) {
        let Some((first, rest)) = points.split_first() else {
            return;
        };
        let at = |p: &(f32, f32)| (p.0 - self.text_origin[0], p.1 - self.text_origin[1]);
        self.out.begin_path(PathPaint::Fill(*color));
        self.out.segment(PathSegment::Move(at(first)));
        for p in rest {
            self.out.segment(PathSegment::Line(at(p)));
        }
        self.out.segment(PathSegment::Close);
        self.out.end_path();
    }

    fn no_font(&mut self, role: crate::FontRole) {
        self.error.get_or_insert(FiggyError::NoFont { role });
    }
}

// The passes of a document.

/// One pass of a document's vector export, in writing order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Pass {
    /// Panel `i`'s parts below the data, or its Milkyway backdrop.
    Below(usize),
    /// The annotation layer's spans, under the base panel's data.
    Underlay,
    /// The data image of the panel group `range`.
    Data(Range<usize>),
    /// Panel `i`'s parts above the data.
    Above(usize),
    /// The annotation layer's lines, arrows, text and inset markers, after
    /// every panel of the document (#414).
    Overlay,
}

/// Whether panel `index` of `document` (in [`Config::panel_layers`] order)
/// is the first panel of its area, the one that owns the Milkyway backdrop:
/// the base panel and each subplot, not their overlays or line offset
/// members.
fn owns_backdrop(document: &Config, index: usize) -> bool {
    let charts = std::iter::once(document).chain(document.subplots.iter().map(|s| &s.config));
    let mut start = 0;
    for chart in charts {
        if index == start {
            return true;
        }
        let members = chart
            .line_offsets
            .as_ref()
            .map_or(0, |offsets| offsets.series.len());
        start += 1 + chart.overlays.len() + members;
        if index < start {
            return false;
        }
    }
    false
}

/// Whether panel `index`'s `Below` pass places anything: its Milkyway
/// backdrop, or a part of its chrome below the data (the probe).
fn below_places(document: &Config, panels: &[Config], index: usize) -> bool {
    let panel = &panels[index];
    if matches!(panel.draw_style, DrawStyle::Milkyway(_)) {
        // The backdrop replaces the grid; no chrome part goes below.
        return owns_backdrop(document, index);
    }
    let mut count = PaintCount::default();
    // Only the count matters here, so the frame snap's scale is unused.
    emit_chart_chrome(
        panel,
        &[],
        &crate::text_render::CpuTextMeasure::for_style(&panel.draw_style),
        &mut SlotFilter {
            slot: Slot::Below,
            inner: &mut count,
        },
        1.0,
    );
    count.0 > 0
}

/// The end of the panel group starting at `start`.
fn group_end(document: &Config, panels: &[Config], start: usize) -> usize {
    let mut end = start + 1;
    while end < panels.len() && !below_places(document, panels, end) {
        end += 1;
    }
    end
}

/// The data area panel `panel` draws its data slot in (the prepared
/// item's `data_area`).
fn panel_data_area(panel: &Config) -> Rect {
    panel
        .data_area()
        .map(|area| area.0)
        .unwrap_or(panel.chart_area.0)
}

/// How far past its data area a data image reaches: the GPU's coverage at
/// the data scissor's edge can reach the next pixel (lavapipe paints the
/// column left of the scissor), and the image keeps every pixel the PNG
/// export has.
const DATA_IMAGE_MARGIN: u32 = 1;

/// The pixels of the data image of panels `range`: the union of their data
/// areas, each grown by [`DATA_IMAGE_MARGIN`] inside its panel, inside the
/// target; `None` when it is empty.
pub(crate) fn group_image_area(
    panels: &[Config],
    range: Range<usize>,
    size: (u32, u32),
) -> Option<Rect> {
    let target = Rect {
        x: 0,
        y: 0,
        width: size.0,
        height: size.1,
    };
    let mut union: Option<Rect> = None;
    for panel in &panels[range] {
        let data = panel_data_area(panel);
        let x0 = data.x.saturating_sub(DATA_IMAGE_MARGIN);
        let y0 = data.y.saturating_sub(DATA_IMAGE_MARGIN);
        let grown = Rect {
            x: x0,
            y: y0,
            width: (data.x + data.width).saturating_add(DATA_IMAGE_MARGIN) - x0,
            height: (data.y + data.height).saturating_add(DATA_IMAGE_MARGIN) - y0,
        };
        let Some(area) = intersect(grown, panel.chart_area.0).and_then(|a| intersect(a, target))
        else {
            continue;
        };
        union = Some(match union {
            None => area,
            Some(u) => {
                let x0 = u.x.min(area.x);
                let y0 = u.y.min(area.y);
                let x1 = (u.x + u.width).max(area.x + area.width);
                let y1 = (u.y + u.height).max(area.y + area.height);
                Rect {
                    x: x0,
                    y: y0,
                    width: x1 - x0,
                    height: y1 - y0,
                }
            }
        });
    }
    union
}

#[derive(Clone, Copy, Debug)]
enum Stage {
    Start,
    Below {
        start: usize,
        end: usize,
        next: usize,
    },
    Underlay {
        start: usize,
        end: usize,
    },
    Data {
        start: usize,
        end: usize,
    },
    Above {
        next: usize,
    },
    Overlay,
    Done,
}

/// The passes of a document in writing order, computed as they are asked
/// for: panel groups from the probe, then the `Above` passes with the
/// annotation overlay. The document and its panels are passed to every
/// [`Self::next`], so nothing is borrowed between passes.
pub(crate) struct Passes {
    stage: Stage,
}

impl Passes {
    pub(crate) fn new() -> Self {
        Self {
            stage: Stage::Start,
        }
    }

    /// The next pass of `document`, whose expanded panels are `panels`.
    pub(crate) fn next(&mut self, document: &Config, panels: &[Config]) -> Option<Pass> {
        let n = panels.len();
        let annotations = document.annotations.visible;
        loop {
            match self.stage {
                Stage::Start => {
                    if n == 0 {
                        self.stage = Stage::Done;
                        continue;
                    }
                    self.stage = Stage::Below {
                        start: 0,
                        end: group_end(document, panels, 0),
                        next: 0,
                    };
                }
                Stage::Below { start, end, next } => {
                    if next < end {
                        self.stage = Stage::Below {
                            start,
                            end,
                            next: next + 1,
                        };
                        if below_places(document, panels, next) {
                            return Some(Pass::Below(next));
                        }
                        continue;
                    }
                    self.stage = if start == 0 && annotations {
                        Stage::Underlay { start, end }
                    } else {
                        Stage::Data { start, end }
                    };
                }
                Stage::Underlay { start, end } => {
                    self.stage = Stage::Data { start, end };
                    return Some(Pass::Underlay);
                }
                Stage::Data { start, end } => {
                    self.stage = if end < n {
                        Stage::Below {
                            start: end,
                            end: group_end(document, panels, end),
                            next: end,
                        }
                    } else {
                        Stage::Above { next: 0 }
                    };
                    return Some(Pass::Data(start..end));
                }
                Stage::Above { next } => {
                    if next >= n {
                        self.stage = if annotations {
                            Stage::Overlay
                        } else {
                            Stage::Done
                        };
                        continue;
                    }
                    self.stage = Stage::Above { next: next + 1 };
                    return Some(Pass::Above(next));
                }
                Stage::Overlay => {
                    self.stage = Stage::Done;
                    return Some(Pass::Overlay);
                }
                Stage::Done => return None,
            }
        }
    }
}

/// The annotation layer of `document` as a frame draws it, without a
/// selection or snap guides (#440).
fn annotation_request(document: &Config, carried: f32) -> RasterRequest<'_> {
    crate::renderer::annotation_request_for_config(
        document,
        None,
        crate::layout::SnapGuides::NONE,
        carried,
    )
}

/// Run every non-data pass's emit into `sink`: the chrome of a panel for
/// its slot, or the annotation layer's slot. What the writer writes for the
/// pass, part for part; the Milkyway backdrop is not a part.
pub(crate) fn emit_pass(
    document: &Config,
    panels: &[Config],
    series: &[SeriesConfig],
    pass: &Pass,
    sink: &mut dyn Sink,
    scale: f32,
) {
    match *pass {
        Pass::Below(i) | Pass::Above(i) => {
            let panel = &panels[i];
            let slot = if matches!(pass, Pass::Below(_)) {
                Slot::Below
            } else {
                Slot::Above
            };
            if slot == Slot::Below && matches!(panel.draw_style, DrawStyle::Milkyway(_)) {
                return;
            }
            emit_chart_chrome(
                panel,
                series,
                &crate::text_render::CpuTextMeasure::for_style(&panel.draw_style),
                &mut SlotFilter { slot, inner: sink },
                scale,
            );
        }
        Pass::Underlay | Pass::Overlay => {
            let slot = if *pass == Pass::Underlay {
                Slot::Below
            } else {
                Slot::Above
            };
            emit_annotation_layer(
                &annotation_request(document, scale),
                &mut SlotFilter { slot, inner: sink },
                &mut |_| {},
            );
        }
        Pass::Data(_) => {}
    }
}

/// The rectangle a pass's raster covers in the PNG, which the writer clips
/// the pass to: the panel, the parent's area for the annotation underlay,
/// the document's area for the annotation overlay (#414).
pub(crate) fn pass_clip(document: &Config, panels: &[Config], pass: &Pass) -> Rect {
    match *pass {
        Pass::Below(i) | Pass::Above(i) => panels[i].chart_area.0,
        Pass::Overlay => document.document_area(),
        _ => document.chart_area.0,
    }
}

/// Write the non-data pass `pass` of `document` into `out`, clipped to the
/// raster it stands in for.
fn write_pass(
    out: &mut dyn VectorOut,
    document: &Config,
    panels: &[Config],
    series: &[SeriesConfig],
    pass: &Pass,
    scale: f32,
) -> Result<()> {
    let clip = pass_clip(document, panels, pass);
    out.push_clip(clip);
    let result = (|| {
        let style = match *pass {
            Pass::Below(i) | Pass::Above(i) => &panels[i].draw_style,
            _ => &document.draw_style,
        };
        if let (Pass::Below(_), DrawStyle::Milkyway(c)) = (pass, style) {
            // The deep-space backdrop, painted by the raster's own function
            // into the panel's pixels.
            let Some(mut canvas) = Canvas::new(clip.width.max(1), clip.height.max(1)) else {
                return Ok(());
            };
            draw_space_background(&mut canvas, c.seed, c.nebula, c.dust);
            return out.image([clip.x as i32, clip.y as i32], &canvas_image(canvas));
        }
        // Annotations stroke precisely in every style, as their raster does.
        let stroker = match pass {
            Pass::Underlay | Pass::Overlay => DecoStroker::Precise,
            _ => DecoStroker::from_style(style),
        };
        let mut sink = VectorSink::new(
            out,
            stroker,
            FontPolicy::for_style(style),
            [0.0, 0.0],
            1.0,
            clip,
        )
        .carrying(scale);
        emit_pass(document, panels, series, pass, &mut sink, scale);
        sink.error.map_or(Ok(()), Err)
    })();
    out.pop_clip();
    result
}

// The DataLess series of a data pass (#234).

/// The DataLess series of a document's panels: the series the data slot
/// draws as a CPU layer between its GPU steps (`DataSteps`, in
/// `renderer/composite.rs`). The vector export writes them as vector parts
/// from the same emit as their raster, between images of the GPU steps
/// around them, so the file stacks as the PNG does: for each panel of a
/// group its fills, bodies and picked highlights, its DataLess series, then
/// its value labels.
///
/// The steps of a group are numbered in drawing order, three per panel:
/// `3 * panel` the GPU data, `3 * panel + 1` the CPU layer and
/// `3 * panel + 2` the value labels. A panel that draws a DataLess series
/// cuts the group there; each [`DataRun`] between two cuts is one image.
#[derive(Clone, Copy)]
pub(crate) struct DataLess<'a> {
    document: &'a Config,
    panels: &'a [Config],
    series: &'a [SeriesConfig],
    /// The export writes the GPU data as vector marks (#752): every
    /// panel's GPU step that draws a series is a vector step too, written
    /// between the images of the steps around it.
    marks: bool,
}

/// A run of a panel group's data steps between two CPU steps, as step
/// numbers (see [`DataLess`]), both bounds excluded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DataRun {
    after: i64,
    before: i64,
}

impl DataRun {
    /// Every GPU step of a group.
    const WHOLE: Self = Self {
        after: -1,
        before: i64::MAX,
    };

    fn holds(&self, step: i64) -> bool {
        self.after < step && step < self.before
    }

    /// The steps panel `panel` draws in this run. The CPU step is never
    /// drawn: it is written as vector parts.
    pub(crate) fn steps(&self, panel: usize) -> DataSteps {
        let first = 3 * panel as i64;
        DataSteps {
            gpu: self.holds(first),
            cpu: false,
            labels: self.holds(first + 2),
        }
    }
}

impl<'a> DataLess<'a> {
    pub(crate) fn new(
        document: &'a Config,
        panels: &'a [Config],
        series: &'a [SeriesConfig],
    ) -> Self {
        Self {
            document,
            panels,
            series,
            marks: false,
        }
    }

    /// The same series, the GPU steps written as vector marks when `marks`.
    pub(crate) fn with_marks(self, marks: bool) -> Self {
        Self { marks, ..self }
    }

    /// Whether data step `step` is written as vector parts: a panel's CPU
    /// step when it draws a DataLess series, and with marks its GPU step
    /// when it draws a series on the GPU.
    fn vector_step(&self, step: i64) -> bool {
        let panel = (step / 3) as usize;
        match step % 3 {
            0 => self.marks && self.paints(panel),
            1 => self.cuts(panel),
            _ => false,
        }
    }

    /// The first vector step of `range` after step `after`.
    fn next_vector_step(&self, range: &Range<usize>, after: i64) -> Option<i64> {
        range
            .clone()
            .flat_map(|panel| [3 * panel as i64, 3 * panel as i64 + 1])
            .find(|&step| step > after && self.vector_step(step))
    }

    /// The series panel `panel` draws, in series order.
    fn of_panel(&self, panel: usize) -> impl Iterator<Item = &'a SeriesConfig> + 'a {
        let (document, count) = (self.document, self.panels.len());
        self.series.iter().filter(move |cfg| {
            crate::renderer::series_panel_index(document, count, &cfg.series_id) == panel
        })
    }

    /// Whether panel `panel` draws a DataLess series: a CPU step.
    fn cuts(&self, panel: usize) -> bool {
        self.of_panel(panel).any(SeriesConfig::is_dataless)
    }

    /// Whether panel `panel` draws a series on the GPU.
    fn paints(&self, panel: usize) -> bool {
        self.of_panel(panel).any(|cfg| !cfg.is_dataless())
    }

    /// Whether a panel of `range` draws a DataLess series.
    fn cuts_any(&self, range: &Range<usize>) -> bool {
        range
            .clone()
            .any(|panel| self.cuts(panel) || (self.marks && self.paints(panel)))
    }

    /// Whether `run` of the group `range` draws anything on the GPU: a run
    /// with no GPU series in its steps writes no image.
    fn run_paints(&self, range: &Range<usize>, run: DataRun) -> bool {
        range.clone().any(|panel| {
            let steps = run.steps(panel);
            (steps.gpu && self.paints(panel)) || (steps.labels && self.labels(panel))
        })
    }

    /// Whether panel `panel` draws GPU value labels: a run that holds only
    /// its label step writes an image only then.
    fn labels(&self, panel: usize) -> bool {
        let config = &self.panels[panel];
        self.of_panel(panel)
            .any(|cfg| crate::renderer::draws_value_labels(config, cfg))
    }

    /// Emit the DataLess series of panel `panel` (placed at `scale` export
    /// pixels per logical pixel) into the sink `sink` makes for each of the
    /// panel's data pieces, as the frame blits their rasters: piece by
    /// piece, each piece's series in series order.
    fn emit_panel(
        &self,
        panel: usize,
        pieces: &[Rect],
        scale: f32,
        mut each_piece: impl FnMut(Rect, &mut dyn FnMut(&mut dyn Sink) -> Result<()>) -> Result<()>,
    ) -> Result<()> {
        let config = &self.panels[panel];
        for &piece in pieces {
            each_piece(piece, &mut |sink: &mut dyn Sink| {
                for cfg in self.of_panel(panel) {
                    crate::renderer::emit_dataless(
                        config,
                        cfg,
                        |levels| crate::renderer::energy_level_records(levels, self.series),
                        scale,
                        sink,
                    )?;
                }
                Ok(())
            })?;
        }
        Ok(())
    }
}

/// One image of a data pass: the panels `range` painted with the steps of
/// `run`, cropped to `area`.
pub(crate) struct DataImage {
    pub(crate) range: Range<usize>,
    pub(crate) area: Rect,
    run: DataRun,
}

impl DataImage {
    /// The steps the panel at `index` of `range` paints.
    pub(crate) fn steps(&self, index: usize) -> DataSteps {
        self.run.steps(self.range.start + index)
    }
}

/// The group a data pass is writing: its panels, its image area and the
/// step its next run starts after.
struct GroupRuns {
    range: Range<usize>,
    area: Option<Rect>,
    after: i64,
}

/// Writes a document's passes in order. A data pass is handed back to the
/// driver, which paints that panel group on the GPU and waits for it
/// ([`write_document`], or its `_blocking` twin); every other pass is
/// written here. A group with DataLess series is handed back as one image
/// per run of GPU steps, with the series written between them (#234).
pub(crate) struct DocumentWriter {
    passes: Passes,
    group: Option<GroupRuns>,
    /// The vector step written before the next image: a panel's DataLess
    /// series, or with marks its GPU data.
    cut: Option<i64>,
    /// The GPU data is written as vector marks (#752).
    marks: bool,
}

/// What [`DocumentWriter::next_data`] hands the driver.
pub(crate) enum DataPart {
    /// A data image to paint on the GPU and write.
    Image(DataImage),
    /// Panel `.0`'s GPU data, to write as vector marks
    /// (`Renderer::next_marks_chunk`).
    Marks(usize),
}

impl DocumentWriter {
    pub(crate) fn new() -> Self {
        Self {
            passes: Passes::new(),
            group: None,
            cut: None,
            marks: false,
        }
    }

    /// A writer that writes the GPU data as vector marks when `marks`.
    pub(crate) fn with_marks(self, marks: bool) -> Self {
        Self { marks, ..self }
    }

    /// Write passes into `out` up to the next data image or panel of marks,
    /// and return it; `None` once every pass is written.
    pub(crate) fn next_data(
        &mut self,
        frame: &ExportFrame,
        series: &[SeriesConfig],
        out: &mut dyn VectorOut,
    ) -> Result<Option<DataPart>> {
        let dataless =
            DataLess::new(frame.chart.config(), frame.panels(), series).with_marks(self.marks);
        loop {
            if let Some(step) = self.cut.take() {
                let panel = (step / 3) as usize;
                if step % 3 == 0 {
                    return Ok(Some(DataPart::Marks(panel)));
                }
                write_dataless(out, frame, dataless, panel)?;
            }
            if let Some(group) = self.group.as_mut() {
                let after = group.after;
                let cut = dataless.next_vector_step(&group.range, after);
                let run = DataRun {
                    after,
                    before: cut.unwrap_or(i64::MAX),
                };
                let (range, area) = (group.range.clone(), group.area);
                match cut {
                    Some(step) => {
                        group.after = step;
                        self.cut = Some(step);
                    }
                    None => self.group = None,
                }
                if let Some(area) = area
                    && dataless.run_paints(&range, run)
                {
                    return Ok(Some(DataPart::Image(DataImage { range, area, run })));
                }
                continue;
            }
            let Some(pass) = self.passes.next(frame.chart.config(), frame.panels()) else {
                return Ok(None);
            };
            match pass {
                Pass::Data(range) => {
                    let area = group_image_area(frame.panels(), range.clone(), frame.size);
                    if dataless.cuts_any(&range) {
                        self.group = Some(GroupRuns {
                            range,
                            area,
                            after: DataRun::WHOLE.after,
                        });
                    } else if let Some(area) = area
                        && dataless.run_paints(&range, DataRun::WHOLE)
                    {
                        // A group with no series draws nothing: it writes
                        // no image and waits for no readback (#792).
                        return Ok(Some(DataPart::Image(DataImage {
                            range,
                            area,
                            run: DataRun::WHOLE,
                        })));
                    }
                }
                pass => write_pass(
                    out,
                    frame.chart.config(),
                    frame.panels(),
                    series,
                    &pass,
                    frame.scale,
                )?,
            }
        }
    }

    /// Write a data pass's painted group image, cropped to its area.
    pub(crate) fn write_image(
        out: &mut dyn VectorOut,
        area: Rect,
        mut image: RasterImage,
    ) -> Result<()> {
        crop_in_place(&mut image, area);
        bleed_transparent(&mut image);
        out.image([area.x as i32, area.y as i32], &image)
    }
}

/// Write the DataLess series of panel `panel` of `frame` as vector parts,
/// clipped to each of the panel's data pieces as their raster is.
fn write_dataless(
    out: &mut dyn VectorOut,
    frame: &ExportFrame,
    dataless: DataLess<'_>,
    panel: usize,
) -> Result<()> {
    let config = &frame.panels()[panel];
    let policy = FontPolicy::for_style(&config.draw_style);
    let pieces = frame.data_pieces(panel);
    dataless.emit_panel(panel, pieces, frame.scale, |piece, emit| {
        let Some(piece) = clamp_rect_to_target(piece, frame.size) else {
            return Ok(());
        };
        out.push_clip(piece);
        // The rasters are placed precisely in every style.
        let mut sink = VectorSink::new(
            out,
            DecoStroker::Precise,
            policy,
            [0.0, 0.0],
            frame.scale,
            config.chart_area.0,
        );
        let emitted = emit(&mut sink);
        let error = sink.error.take();
        out.pop_clip();
        emitted?;
        error.map_or(Ok(()), Err)
    })
}

/// The clear colour of a data group's image: transparent, so the vector
/// content under it shows.
pub(crate) const DATA_IMAGE_CLEAR: Color = Color::new(0.0, 0.0, 0.0, 0.0);

/// Write the document of `frame` into `out`: every pass in order, the data
/// images painted by the GPU one run of a panel group at a time, and the
/// DataLess series of `series` between them.
pub(crate) async fn write_document(
    renderer: &Renderer,
    frame: &mut ExportFrame,
    series: &[SeriesConfig],
    marks: bool,
    out: &mut dyn VectorOut,
) -> Result<()> {
    let mut writer = DocumentWriter::new().with_marks(marks);
    let mut buffers = None;
    while let Some(part) = writer.next_data(frame, series, out)? {
        let data = match part {
            DataPart::Image(data) => data,
            DataPart::Marks(panel) => {
                let buffers = match &mut buffers {
                    Some(buffers) => buffers,
                    None => buffers.insert(renderer.marks_buffers()?),
                };
                let mut cursor = crate::renderer::MarksCursor::new(panel);
                while let Some(mut chunk) =
                    renderer.next_marks_chunk(frame, &mut cursor, buffers, out)?
                {
                    chunk
                        .readback
                        .wait()
                        .await
                        .map_err(crate::renderer::marks_readback_error)?;
                    chunk.write(out)?;
                }
                continue;
            }
        };
        let image = renderer
            .paint_export(
                frame,
                data.range.clone(),
                false,
                DATA_IMAGE_CLEAR,
                &|index| data.steps(index),
            )
            .await?;
        DocumentWriter::write_image(out, data.area, image)?;
    }
    Ok(())
}

/// [`write_document`], polling the device on this thread for each data
/// image's readback.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn write_document_blocking(
    renderer: &Renderer,
    frame: &mut ExportFrame,
    series: &[SeriesConfig],
    marks: bool,
    out: &mut dyn VectorOut,
) -> Result<()> {
    let mut writer = DocumentWriter::new().with_marks(marks);
    let mut buffers = None;
    while let Some(part) = writer.next_data(frame, series, out)? {
        let data = match part {
            DataPart::Image(data) => data,
            DataPart::Marks(panel) => {
                let buffers = match &mut buffers {
                    Some(buffers) => buffers,
                    None => buffers.insert(renderer.marks_buffers()?),
                };
                let mut cursor = crate::renderer::MarksCursor::new(panel);
                while let Some(mut chunk) =
                    renderer.next_marks_chunk(frame, &mut cursor, buffers, out)?
                {
                    chunk
                        .readback
                        .wait_blocking()
                        .map_err(crate::renderer::marks_readback_error)?;
                    chunk.write(out)?;
                }
                continue;
            }
        };
        let image = renderer.paint_export_blocking(
            frame,
            data.range.clone(),
            false,
            DATA_IMAGE_CLEAR,
            &|index| data.steps(index),
        )?;
        DocumentWriter::write_image(out, data.area, image)?;
    }
    Ok(())
}

/// Paint `clear` under everything, as the PNG export's clear colour.
pub(crate) fn write_background(out: &mut dyn VectorOut, size: (u32, u32), clear: Color) {
    if clear.a <= 0.0 {
        return;
    }
    out.begin_path(PathPaint::Fill(clear));
    rect_path(
        out,
        RectF {
            x: 0.0,
            y: 0.0,
            width: size.0 as f32,
            height: size.1 as f32,
        },
    );
    out.end_path();
}

/// A vector file format: its writer, made for a page of `size` physical
/// pixels shown on a [`Page`], and the file it finishes into.
pub(crate) trait VectorFile: VectorOut + Sized {
    type Output;
    /// The writer, writing text as `text` says (#793), or the error that
    /// refuses that text mode for this format or build.
    fn create(size: (u32, u32), page: Page, text: VectorText) -> Result<Self>;
    fn finish_file(self) -> Result<Self::Output>;
}

impl VectorFile for SvgOut {
    type Output = String;
    fn create(size: (u32, u32), page: Page, text: VectorText) -> Result<Self> {
        match text {
            VectorText::Outlines => Ok(SvgOut::new(size, page)),
            #[cfg(feature = "vector-text")]
            VectorText::Text { embed_fonts } => Ok(SvgOut::new(size, page).with_text(embed_fonts)),
            #[cfg(not(feature = "vector-text"))]
            _ => Err(FiggyError::VectorTextUnsupported {
                reason: "this build has no `vector-text` feature",
            }),
        }
    }
    fn finish_file(mut self) -> Result<String> {
        self.finish_text()?;
        Ok(self.finish())
    }
}

impl VectorFile for PdfOut {
    type Output = Vec<u8>;
    fn create(size: (u32, u32), page: Page, text: VectorText) -> Result<Self> {
        match text {
            VectorText::Outlines => Ok(PdfOut::new(size, page)),
            #[cfg(feature = "vector-text")]
            _ => Ok(PdfOut::new(size, page).with_text()),
            #[cfg(not(feature = "vector-text"))]
            _ => Err(FiggyError::VectorTextUnsupported {
                reason: "this build has no `vector-text` feature",
            }),
        }
    }
    fn finish_file(self) -> Result<Vec<u8>> {
        self.finish()
    }
}

/// The file a stepped vector export (#722) writes into.
pub(crate) enum VectorFileOut {
    Svg(SvgOut),
    Pdf(PdfOut),
}

impl VectorFileOut {
    /// A writer for `frame`'s page on `paper` (#904), with `clear` under
    /// everything.
    pub(crate) fn create(
        pdf: bool,
        frame: &ExportFrame,
        clear: Color,
        text: VectorText,
        paper: Option<crate::PaperSize>,
    ) -> Result<Self> {
        let page = Page::on_paper(frame.logical, paper)?;
        let mut out = Self::new(pdf, frame.size, page, text)?;
        write_background(out.out(), frame.size, clear);
        Ok(out)
    }

    /// A writer for a page of `size` physical pixels shown on `page`, with
    /// nothing written yet.
    pub(crate) fn new(pdf: bool, size: (u32, u32), page: Page, text: VectorText) -> Result<Self> {
        Ok(if pdf {
            Self::Pdf(PdfOut::create(size, page, text)?)
        } else {
            Self::Svg(SvgOut::create(size, page, text)?)
        })
    }

    pub(crate) fn out(&mut self) -> &mut dyn VectorOut {
        match self {
            Self::Svg(out) => out,
            Self::Pdf(out) => out,
        }
    }

    pub(crate) fn finish(self) -> Result<crate::renderer::VectorDocument> {
        Ok(match self {
            Self::Svg(out) => crate::renderer::VectorDocument::Svg(out.finish_file()?),
            Self::Pdf(out) => crate::renderer::VectorDocument::Pdf(out.finish_file()?),
        })
    }
}

/// The file of `frame`'s document over `clear`, in format `F`, on `paper`
/// (#904).
pub(crate) async fn document_file<F: VectorFile>(
    renderer: &Renderer,
    frame: &mut ExportFrame,
    series: &[SeriesConfig],
    clear: Color,
    marks: bool,
    text: VectorText,
    paper: Option<crate::PaperSize>,
) -> Result<F::Output> {
    let mut out = F::create(frame.size, Page::on_paper(frame.logical, paper)?, text)?;
    write_background(&mut out, frame.size, clear);
    write_document(renderer, frame, series, marks, &mut out).await?;
    out.finish_file()
}

/// [`document_file`], polling the device on this thread.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn document_file_blocking<F: VectorFile>(
    renderer: &Renderer,
    frame: &mut ExportFrame,
    series: &[SeriesConfig],
    clear: Color,
    marks: bool,
    text: VectorText,
    paper: Option<crate::PaperSize>,
) -> Result<F::Output> {
    let mut out = F::create(frame.size, Page::on_paper(frame.logical, paper)?, text)?;
    write_background(&mut out, frame.size, clear);
    write_document_blocking(renderer, frame, series, marks, &mut out)?;
    out.finish_file()
}

// Test support: what the writers are handed, part by part.

/// One part of a vector export, in writing order and output pixels: what
/// [`written_document_parts`] records from the same passes the writers run,
/// for the read-back tests of the SVG and PDF (`test-internals` only).
#[cfg(feature = "test-internals")]
#[doc(hidden)]
#[derive(Clone, Debug, PartialEq)]
pub enum WrittenPart {
    /// A stroke, a rectangle's fill or border, or a triangle, as
    /// [`crate::sink::Parts`] stores it (a stroke's width as emitted).
    Part(crate::sink::DrawnPart),
    /// The start of a text block: its origin and rotation.
    Text {
        origin: [f32; 2],
        rotation: Option<(f32, [f32; 2])>,
    },
    /// A glyph's pen, relative to the text origin.
    Glyph([f32; 2]),
    /// A rule, dash, band or underline of the text, relative to its origin.
    TextRect(RectF),
    /// The end of a text block.
    TextEnd,
    /// An image's pixels: a data image, a ramp or a backdrop.
    Image(Rect),
}

/// The recording sink of [`WrittenPart`]s: the parts a [`VectorSink`]
/// writes, in the same order and mapping, through [`crate::sink::Parts`].
#[cfg(feature = "test-internals")]
pub(crate) struct PartsTwin<'a> {
    out: &'a mut dyn FnMut(WrittenPart),
    policy: FontPolicy,
    origin: [f32; 2],
    scale: f32,
    clip: Rect,
    text_origin: [f32; 2],
}

#[cfg(feature = "test-internals")]
impl<'a> PartsTwin<'a> {
    pub(crate) fn new(
        out: &'a mut dyn FnMut(WrittenPart),
        policy: FontPolicy,
        origin: [f32; 2],
        scale: f32,
        clip: Rect,
    ) -> Self {
        Self {
            out,
            policy,
            origin,
            scale,
            clip,
            text_origin: [0.0, 0.0],
        }
    }

    fn map(&self, p: [f32; 2]) -> [f32; 2] {
        [
            (p[0] - self.origin[0]) * self.scale,
            (p[1] - self.origin[1]) * self.scale,
        ]
    }

    /// Record `emit`'s parts as `Parts` stores them, mapped to output pixels.
    fn parts(&mut self, emit: impl FnOnce(&mut dyn Sink)) {
        let (origin, scale) = (self.origin, self.scale);
        let map = |p: [f32; 2]| [(p[0] - origin[0]) * scale, (p[1] - origin[1]) * scale];
        let out = &mut *self.out;
        emit(&mut crate::sink::Parts(&mut |part| {
            use crate::sink::DrawnPart;
            let part = match part {
                DrawnPart::Segment { a, b, width } => DrawnPart::Segment {
                    a: map(a),
                    b: map(b),
                    width: width * scale,
                },
                DrawnPart::Rect(r) | DrawnPart::Text(r) => {
                    let o = map([r.x, r.y]);
                    DrawnPart::Rect(RectF {
                        x: o[0],
                        y: o[1],
                        width: r.width * scale,
                        height: r.height * scale,
                    })
                }
                DrawnPart::Triangle(t) => DrawnPart::Triangle([map(t[0]), map(t[1]), map(t[2])]),
                DrawnPart::Polygon { points, width } => DrawnPart::Polygon {
                    points: points.iter().map(|p| map(*p)).collect(),
                    width: width * scale,
                },
                DrawnPart::Path { points, width } => DrawnPart::Path {
                    points: points.iter().map(|p| map(*p)).collect(),
                    width: width * scale,
                },
                // #551: a variant this renderer does not know; covered by
                // `DrawnPart::ALL`. Not written.
                _ => return,
            };
            out(WrittenPart::Part(part));
        }));
    }
}

#[cfg(feature = "test-internals")]
impl Sink for PartsTwin<'_> {
    fn text(&mut self, _slot: Slot, text: &PlacedText<'_>) {
        let origin = self.map([text.origin.0, text.origin.1]);
        let rotation = text
            .rotation
            .map(|(degrees, c)| (degrees, self.map([c.0, c.1])));
        self.text_origin = origin;
        (self.out)(WrittenPart::Text { origin, rotation });
        let (scale, policy, pen) = (self.scale, self.policy, (origin[0], origin[1]));
        match text.text {
            TextRef::Plain {
                text,
                family,
                size,
                color,
            } => place_plain_text(
                self,
                text,
                pen,
                color,
                family,
                size * scale,
                false,
                false,
                policy,
            ),
            TextRef::Rich(rich) | TextRef::ScaledRich { text: rich, .. } => {
                let scale = scale * text.text.rich().map_or(1.0, |(_, own)| own);
                if scale == 1.0 {
                    place_rich_text(self, rich, pen, policy);
                } else {
                    let scaled = crate::decoration::scaled_rich_text(rich, scale);
                    place_rich_text(self, &scaled, pen, policy);
                }
            }
        }
        (self.out)(WrittenPart::TextEnd);
    }

    fn stroke(&mut self, slot: Slot, a: [f32; 2], b: [f32; 2], style: &StrokeStyle<'_>) {
        if style.color.a > 0.0 {
            self.parts(|sink| sink.stroke(slot, a, b, style));
        }
    }

    fn rect(&mut self, slot: Slot, rect: RectF, fill: Option<Color>, border: Option<Border<'_>>) {
        let o = self.map([rect.x, rect.y]);
        let mapped = RectF {
            x: o[0],
            y: o[1],
            width: rect.width * self.scale,
            height: rect.height * self.scale,
        };
        if !has_area(mapped) {
            return;
        }
        if fill.is_some_and(|c| c.a > 0.0) {
            self.parts(|sink| sink.rect(slot, rect, fill, None));
        }
        if border.is_some() {
            self.parts(|sink| sink.rect(slot, rect, None, border));
        }
    }

    fn triangle(&mut self, slot: Slot, points: [[f32; 2]; 3], color: Color) {
        if color.a > 0.0 {
            self.parts(|sink| sink.triangle(slot, points, color));
        }
    }

    fn path(&mut self, slot: Slot, segments: &[PathSegment], style: &StrokeStyle<'_>) {
        if style.color.a <= 0.0 {
            return;
        }
        // One part per subpath, as a file reads back.
        let mut rest = segments;
        while let Some(start) = rest.iter().position(|s| matches!(s, PathSegment::Move(_))) {
            let after = &rest[start + 1..];
            let end = after
                .iter()
                .position(|s| matches!(s, PathSegment::Move(_)))
                .map_or(rest.len(), |k| start + 1 + k);
            let subpath = &rest[start..end];
            self.parts(|sink| sink.path(slot, subpath, style));
            rest = &rest[end..];
        }
    }

    fn polygon(
        &mut self,
        slot: Slot,
        points: &[[f32; 2]],
        fill: Option<Color>,
        border: Option<&StrokeStyle<'_>>,
    ) {
        if fill.is_some_and(|c| c.a > 0.0)
            || border.is_some_and(|b| b.color.a > 0.0 && b.width > 0.0)
        {
            self.parts(|sink| sink.polygon(slot, points, fill, border));
        }
    }

    fn ramp(&mut self, _slot: Slot, rect: RectF, _bar: &ColorBarOptions) {
        let o = self.map([rect.x, rect.y]);
        let r = RectF {
            x: o[0],
            y: o[1],
            width: rect.width * self.scale,
            height: rect.height * self.scale,
        };
        if let Some(area) = ramp_area(r, self.clip) {
            (self.out)(WrittenPart::Image(area));
        }
    }
}

#[cfg(feature = "test-internals")]
impl GlyphSink for PartsTwin<'_> {
    fn paints(&self) -> bool {
        true
    }

    fn glyph(
        &mut self,
        _: FontRef<'static>,
        _: u16,
        size: f32,
        _: bool,
        pen: (f32, f32),
        _: &Color,
    ) {
        let pen = [pen.0 - self.text_origin[0], pen.1 - self.text_origin[1]];
        if pen[0].is_finite() && pen[1].is_finite() && size.is_finite() && size > 0.0 {
            (self.out)(WrittenPart::Glyph(pen));
        }
    }

    fn glyph_ring(
        &mut self,
        font: FontRef<'static>,
        glyph: u16,
        size: f32,
        script: bool,
        pen: (f32, f32),
        color: &Color,
        _: f32,
    ) {
        self.glyph(font, glyph, size, script, pen, color);
    }

    fn rect(&mut self, r: RectF, _: &Color) {
        let r = RectF {
            x: r.x - self.text_origin[0],
            y: r.y - self.text_origin[1],
            ..r
        };
        if has_area(r) {
            (self.out)(WrittenPart::TextRect(r));
        }
    }

    /// As the reader classifies a closed subpath: four corners read as a
    /// text rectangle (their bounds), three as a triangle, more as a
    /// polygon.
    fn polygon(&mut self, points: &[(f32, f32)], _: &Color) {
        let at = |p: &(f32, f32)| [p.0 - self.text_origin[0], p.1 - self.text_origin[1]];
        match points.len() {
            4 => {
                let moved: [(f32, f32); 4] = std::array::from_fn(|i| {
                    (
                        points[i].0 - self.text_origin[0],
                        points[i].1 - self.text_origin[1],
                    )
                });
                if let Some(r) = crate::text_render::polygon_bounds(&moved) {
                    (self.out)(WrittenPart::TextRect(r));
                }
            }
            3 => (self.out)(WrittenPart::Part(crate::sink::DrawnPart::Triangle([
                at(&points[0]),
                at(&points[1]),
                at(&points[2]),
            ]))),
            n if n >= 5 => (self.out)(WrittenPart::Part(crate::sink::DrawnPart::Polygon {
                points: points.iter().map(at).collect(),
                width: 0.0,
            })),
            _ => {}
        }
    }

    fn no_font(&mut self, _: crate::FontRole) {}
}

/// Every part [`Renderer::export_svg`] and
/// [`Renderer::export_pdf`] write for `chart` and its `series` at `scale`
/// (the clear colour's background aside), in writing order: the parts of
/// the same passes over the same scaled, placed document, recorded through
/// [`crate::sink::Parts`] instead of written, with the DataLess series
/// between the data images of their group (#234). Test support
/// (`test-internals`).
#[cfg(feature = "test-internals")]
#[doc(hidden)]
pub fn written_document_parts(
    chart: &crate::chart::Chart,
    series: &[SeriesConfig],
    scale: f32,
    out: &mut dyn FnMut(WrittenPart),
) -> Result<()> {
    let scale = crate::renderer::clamp_export_scale(scale);
    let orig = chart.config().document_area();
    let size = (
        ((orig.width as f32) * scale).round().max(1.0) as u32,
        ((orig.height as f32) * scale).round().max(1.0) as u32,
    );
    let target = Rect {
        x: 0,
        y: 0,
        width: size.0,
        height: size.1,
    };
    let document = crate::renderer::place_document(chart.config(), scale, target);
    // The export draws a parent that only holds subplots as a bare frame
    // (#1062); so do these parts.
    let document = if chart
        .config()
        .draws_bare_frame(series.iter().map(|cfg| cfg.series_id.as_str()))
    {
        document.into_bare_frame()
    } else {
        document
    };
    let panels = crate::renderer::expand_for_render(&document)?;
    let dataless = DataLess::new(&document, &panels, series);
    let mut passes = Passes::new();
    while let Some(pass) = passes.next(&document, &panels) {
        match &pass {
            Pass::Data(range) => {
                let area = group_image_area(&panels, range.clone(), size);
                if !dataless.cuts_any(range) {
                    if let Some(area) = area
                        && dataless.run_paints(range, DataRun::WHOLE)
                    {
                        out(WrittenPart::Image(area));
                    }
                    continue;
                }
                let mut after = DataRun::WHOLE.after;
                loop {
                    let cut = dataless.next_vector_step(range, after);
                    let run = DataRun {
                        after,
                        before: cut.unwrap_or(i64::MAX),
                    };
                    if let Some(area) = area
                        && dataless.run_paints(range, run)
                    {
                        out(WrittenPart::Image(area));
                    }
                    let Some(step) = cut else {
                        break;
                    };
                    let panel = (step / 3) as usize;
                    let config = &panels[panel];
                    let pieces = crate::renderer::DataPieces::of(
                        config,
                        config
                            .data_area()
                            .map_or(config.chart_area.0, |area| area.0),
                    );
                    let policy = FontPolicy::for_style(&config.draw_style);
                    dataless.emit_panel(panel, pieces.rects(), scale, |piece, emit| {
                        if clamp_rect_to_target(piece, size).is_some() {
                            let mut twin =
                                PartsTwin::new(out, policy, [0.0, 0.0], scale, config.chart_area.0);
                            emit(&mut twin)?;
                        }
                        Ok(())
                    })?;
                    after = run.before;
                }
            }
            Pass::Below(i) if matches!(panels[*i].draw_style, DrawStyle::Milkyway(_)) => {
                out(WrittenPart::Image(panels[*i].chart_area.0));
            }
            _ => {
                let style = match pass {
                    Pass::Below(i) | Pass::Above(i) => &panels[i].draw_style,
                    _ => &document.draw_style,
                };
                let clip = pass_clip(&document, &panels, &pass);
                let mut twin =
                    PartsTwin::new(out, FontPolicy::for_style(style), [0.0, 0.0], 1.0, clip);
                emit_pass(&document, &panels, series, &pass, &mut twin, scale);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::default::default_config;

    /// A transparent rim takes the colour of the image beside it, and its
    /// alpha stays zero (#828): a heat map's black rim smoothed into a pale
    /// hairline in a PDF viewer. Rows with no kept pixel take the nearer
    /// kept row; the kept pixels are untouched.
    #[test]
    fn transparent_pixels_take_a_near_kept_colour() {
        // 6 x 4: row 0 empty, rows 1-2 hold a red run at x 1..3 and a blue
        // pixel at x 5, row 3 empty.
        let (w, h) = (6usize, 4usize);
        let mut rgba = vec![0u8; w * h * 4];
        let red = [200, 10, 10, 255];
        let blue = [10, 10, 200, 128];
        for y in 1..3 {
            for x in 1..3 {
                rgba[(y * w + x) * 4..][..4].copy_from_slice(&red);
            }
            rgba[(y * w + 5) * 4..][..4].copy_from_slice(&blue);
        }
        let kept = rgba.clone();
        let mut image = RasterImage {
            width: w as u32,
            height: h as u32,
            rgba,
        };
        bleed_transparent(&mut image);
        let px = |x: usize, y: usize| &image.rgba[(y * w + x) * 4..][..4];
        for i in 0..w * h {
            assert_eq!(image.rgba[i * 4 + 3], kept[i * 4 + 3], "alpha {i}");
            if kept[i * 4 + 3] != 0 {
                assert_eq!(&image.rgba[i * 4..][..4], &kept[i * 4..][..4], "kept {i}");
            }
        }
        // Left of the red run, and the run between red and blue split by
        // nearness: x 3 is red's, x 4 is blue's.
        assert_eq!(px(0, 1)[..3], red[..3]);
        assert_eq!(px(3, 1)[..3], red[..3]);
        assert_eq!(px(4, 1)[..3], blue[..3]);
        // The empty rows take the row beside them.
        for x in 0..w {
            assert_eq!(px(x, 0)[..3], px(x, 1)[..3], "top x {x}");
            assert_eq!(px(x, 3)[..3], px(x, 2)[..3], "bottom x {x}");
        }
        // A data pass's image reaches the PDF bled (the old writer kept the
        // black rim): the same file as writing the bled image directly.
        let size = (w as u32, h as u32);
        let area = Rect {
            x: 0,
            y: 0,
            width: size.0,
            height: size.1,
        };
        let raw = RasterImage {
            width: size.0,
            height: size.1,
            rgba: kept,
        };
        let mut written = PdfOut::new(size, page_points(size));
        DocumentWriter::write_image(&mut written, area, raw).unwrap();
        let mut direct = PdfOut::new(size, page_points(size));
        direct.image([0, 0], &image).unwrap();
        assert_eq!(written.finish().unwrap(), direct.finish().unwrap());

        // An image with no kept pixel is left as it is.
        let mut clear = RasterImage {
            width: 3,
            height: 2,
            rgba: vec![0; 24],
        };
        bleed_transparent(&mut clear);
        assert!(clear.rgba.iter().all(|&b| b == 0));
    }

    /// A dashed cubic from (10, 40) to (70, 40), bulging up to y 10.
    const ARC: [PathSegment; 2] = [
        PathSegment::Move((10.0, 40.0)),
        PathSegment::Cubic((10.0, 0.0), (70.0, 0.0), (70.0, 40.0)),
    ];

    fn arc_style() -> StrokeStyle<'static> {
        StrokeStyle {
            width: 1.5,
            color: Color::from_rgb8(255, 0, 0),
            dash: &[4.0, 2.0],
            tag: "arc",
        }
    }

    // A stroked path (#234) is one SVG path at the sink's scale: its width
    // and dash scaled, its cubic kept a cubic, so the dash runs along the
    // whole curve.
    #[test]
    fn a_path_is_written_as_one_scaled_dashed_curve() {
        let mut out = SvgOut::new((160, 100), page_points((80, 50)));
        let area = Rect {
            x: 0,
            y: 0,
            width: 160,
            height: 100,
        };
        let mut sink = VectorSink::new(
            &mut out,
            DecoStroker::Precise,
            FontPolicy::default(),
            [0.0, 0.0],
            2.0,
            area,
        );
        sink.path(Slot::Above, &ARC, &arc_style());
        assert!(sink.error.is_none());
        let svg = out.finish();
        let path = svg
            .lines()
            .find(|line| line.contains("stroke=\"#ff0000\""))
            .expect("the path");
        assert!(path.contains("stroke-width=\"3\""), "{path}");
        assert!(path.contains("stroke-dasharray=\"8 4\""), "{path}");
        assert!(path.contains("M20 80C20 0 140 0 140 80"), "{path}");
        assert_eq!(svg.matches("stroke=\"#ff0000\"").count(), 1, "one path");
    }

    // The canvas strokes the same curve: ink where the cubic passes at its
    // middle (40, 10), none at the chord's middle (40, 40) under it.
    #[test]
    fn a_path_is_stroked_on_the_canvas_along_its_curve() {
        let mut canvas = Canvas::new(80, 50).unwrap();
        let mut sink = crate::decoration_render::CanvasSink::new(
            None,
            Some(&mut canvas),
            DecoStroker::Precise,
            FontPolicy::default(),
        );
        let solid = StrokeStyle {
            dash: &[],
            width: 3.0,
            ..arc_style()
        };
        sink.path(Slot::Above, &ARC, &solid);
        // A slot without a canvas paints nothing.
        sink.path(Slot::Below, &ARC, &solid);
        sink.finish().unwrap();
        let rgba = canvas.into_rgba();
        let alpha = |x: usize, y: usize| rgba[(y * 80 + x) * 4 + 3];
        assert!(alpha(40, 10) > 200, "ink on the curve");
        assert_eq!(alpha(40, 40), 0, "no ink on the chord");
    }

    // The geometry sinks bound a path by every point it names: the Bézier
    // lies in its control points' hull.
    #[test]
    fn a_path_part_is_bounded_by_its_control_points() {
        let mut parts = Vec::new();
        crate::sink::Parts(&mut |part| parts.push(part)).path(Slot::Above, &ARC, &arc_style());
        let [part] = parts.as_slice() else {
            panic!("one part: {parts:?}")
        };
        let extent = part.extent();
        assert_eq!(
            (extent.x, extent.y, extent.width, extent.height),
            (9.25, -0.75, 61.5, 41.5)
        );
    }

    /// The non-data passes of `config` written as an SVG document.
    fn chrome_svg(config: &Config) -> String {
        let area = config.chart_area.0;
        let size = (area.x + area.width, area.y + area.height);
        let mut out = SvgOut::new(size, page_points(size));
        let panels = std::slice::from_ref(config);
        let mut passes = Passes::new();
        while let Some(pass) = passes.next(config, panels) {
            if !matches!(pass, Pass::Data(_)) {
                write_pass(&mut out, config, panels, &[], &pass, 1.0).unwrap();
            }
        }
        out.finish()
    }

    // The default chart's chrome writes a document whose groups balance,
    // with its glyphs defined once and used where the text is placed.
    #[test]
    fn the_chrome_passes_write_a_balanced_document() {
        let svg = chrome_svg(&default_config());
        assert!(svg.starts_with("<?xml"));
        assert!(svg.trim_end().ends_with("</svg>"));
        assert_eq!(svg.matches("<g").count(), svg.matches("</g>").count());
        assert!(svg.contains("<path"));
        let uses = svg.matches("<use ").count();
        let defs = svg.matches("<path id=\"g").count();
        assert!(
            uses > 0 && defs > 0 && defs <= uses,
            "{defs} defs, {uses} uses"
        );
    }

    // The default chart's chrome as a PDF: the header, every object at the
    // offset its cross-reference entry names, and the trailer's root.
    #[test]
    fn the_chrome_passes_write_a_well_formed_pdf() {
        let config = default_config();
        let area = config.chart_area.0;
        let size = (area.x + area.width, area.y + area.height);
        let mut out = PdfOut::new(size, page_points(size));
        let panels = std::slice::from_ref(&config);
        let mut passes = Passes::new();
        while let Some(pass) = passes.next(&config, panels) {
            if !matches!(pass, Pass::Data(_)) {
                write_pass(&mut out, &config, panels, &[], &pass, 1.0).unwrap();
            }
        }
        let pdf = out.finish().unwrap();
        assert!(pdf.starts_with(b"%PDF-1.4\n"));
        assert!(pdf.ends_with(b"%%EOF\n"));
        let find = |needle: &[u8], from: usize| {
            pdf[from..]
                .windows(needle.len())
                .position(|w| w == needle)
                .map(|i| i + from)
        };
        let tail = find(b"startxref\n", 0).unwrap() + 10;
        let digits = pdf[tail..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        let xref: usize = std::str::from_utf8(&pdf[tail..tail + digits])
            .unwrap()
            .parse()
            .unwrap();
        let table = std::str::from_utf8(&pdf[xref..tail - 10]).unwrap();
        assert!(table.starts_with("xref\n0 "));
        let offsets: Vec<usize> = table
            .lines()
            .skip(3)
            .take_while(|l| l.ends_with(" n "))
            .map(|l| l[..10].parse().unwrap())
            .collect();
        assert!(!offsets.is_empty());
        for (i, offset) in offsets.iter().enumerate() {
            let head = format!("{} 0 obj\n", i + 1);
            assert!(
                pdf[*offset..].starts_with(head.as_bytes()),
                "object {}",
                i + 1
            );
        }
        let text = String::from_utf8_lossy(&pdf[xref..]);
        assert!(text.contains("/Root"));
        assert!(find(b"/Type /Catalog", 0).is_some());
    }

    // Every pass of a single panel comes once, in compositor order.
    #[test]
    fn a_single_panel_document_has_one_data_image_between_its_slots() {
        let config = default_config();
        let panels = std::slice::from_ref(&config);
        let mut passes = Passes::new();
        let mut order = Vec::new();
        while let Some(pass) = passes.next(&config, panels) {
            order.push(pass);
        }
        let data = order
            .iter()
            .position(|p| matches!(p, Pass::Data(_)))
            .expect("one data pass");
        assert_eq!(order[data], Pass::Data(0..1));
        assert!(
            order[..data]
                .iter()
                .all(|p| matches!(p, Pass::Below(0) | Pass::Underlay))
        );
        assert!(
            order[data + 1..]
                .iter()
                .all(|p| matches!(p, Pass::Above(0) | Pass::Overlay))
        );
        assert!(order.contains(&Pass::Above(0)));
    }

    /// Documents for the pass tests: one panel with annotations shown and
    /// hidden, the Milkyway style, and a layered document (two parent
    /// overlays, 50 line offset members and a colourbar on the parent, three
    /// subplots with two overlays each, the last with 5 members of its own),
    /// in the precise and the Milkyway style.
    fn pass_documents() -> Vec<Config> {
        use crate::data_config::LineOffsets;
        use crate::{OverlayLayer, Subplot};
        let milkyway = DrawStyle::Milkyway(Default::default());
        let area = |x: u32, y: u32, width: u32, height: u32| {
            crate::layout::ChartArea(Rect {
                x,
                y,
                width,
                height,
            })
        };
        let overlay = |id: String| {
            let mut overlay = OverlayLayer::default();
            overlay.y_axis.min = 0.0;
            overlay.y_axis.max = 1.0;
            overlay.y_axis.out_margin = 40.0;
            overlay.series = vec![id];
            overlay
        };
        let members = |prefix: &str, n: usize| {
            LineOffsets::new()
                .with_series((0..n).map(|i| format!("{prefix}{i}")).collect())
                .with_step_y(1.0)
                .with_step_x(0.0)
        };
        let single = default_config();
        let mut hidden = default_config();
        hidden.annotations.visible = false;
        let mut sky = default_config();
        sky.draw_style = milkyway;
        let mut layered = default_config();
        layered.chart_area = area(0, 0, 640, 360);
        layered.overlays = (0..2).map(|k| overlay(format!("po{k}"))).collect();
        layered.line_offsets = Some(members("m", 50));
        layered.colorbar = Some(crate::default::default_colorbar_options());
        layered.subplots = (0..3)
            .map(|i| {
                let mut subplot = Subplot::default();
                subplot.config.chart_area = area(220 * i, 360, 220, 220);
                subplot.config.overlays = (0..2).map(|n| overlay(format!("s{i}o{n}"))).collect();
                subplot.series = vec![format!("s{i}")];
                if i == 2 {
                    let offsets = members("k", 5);
                    subplot.series.extend(offsets.series.iter().cloned());
                    subplot.config.line_offsets = Some(offsets);
                }
                subplot
            })
            .collect();
        let mut layered_sky = layered.clone();
        layered_sky.draw_style = milkyway;
        layered_sky.annotations.visible = false;
        for subplot in &mut layered_sky.subplots {
            subplot.config.draw_style = milkyway;
        }
        vec![single, hidden, sky, layered, layered_sky]
    }

    /// PASS_INDEX_IN_PANELS and RASTER_IMAGE_RGBA_LEN (#152): over the
    /// expanded panels of every pass document at 1x and 2x (and over their
    /// first panel, their first half and no panels), `Passes` names panels
    /// below `panels.len()` only, its data ranges partition the panels in
    /// order, and every panel has one `Above` pass. Each non-data pass
    /// emits, clips and writes as SVG and PDF; each data pass's image area
    /// lies in the target, and an image of the target's size cut to it by
    /// `crop_in_place` holds `width * height * 4` bytes and writes. The
    /// written parts read back for the same documents.
    #[test]
    fn every_pass_indexes_its_panels_and_the_data_passes_partition_them() {
        for (w, h) in [(1, 1), (3, 5), (2049, 3)] {
            let image = canvas_image(Canvas::new(w, h).unwrap());
            assert_eq!((image.width, image.height), (w, h));
            assert_eq!(image.rgba.len(), (w * h * 4) as usize);
        }
        for document in pass_documents() {
            for scale in [1.0f32, 2.0] {
                let orig = document.document_area();
                let size = (
                    ((orig.width as f32) * scale).round().max(1.0) as u32,
                    ((orig.height as f32) * scale).round().max(1.0) as u32,
                );
                let target = Rect {
                    x: 0,
                    y: 0,
                    width: size.0,
                    height: size.1,
                };
                let placed = crate::renderer::place_document(&document, scale, target);
                let panels = crate::renderer::expand_for_render(&placed).unwrap();
                let expected = 1
                    + placed.overlays.len()
                    + placed.line_offsets.as_ref().map_or(0, |o| o.series.len())
                    + placed
                        .subplots
                        .iter()
                        .map(|s| {
                            1 + s.config.overlays.len()
                                + s.config.line_offsets.as_ref().map_or(0, |o| o.series.len())
                        })
                        .sum::<usize>();
                assert_eq!(panels.len(), expected);
                let slices: [&[Config]; 4] =
                    [&panels, &panels[..1], &panels[..panels.len() / 2], &[]];
                for slice in slices {
                    let n = slice.len();
                    let mut svg = SvgOut::new(size, page_points(size));
                    let mut pdf = PdfOut::new(size, page_points(size));
                    let mut passes = Passes::new();
                    let (mut data_end, mut above) = (0, 0);
                    while let Some(pass) = passes.next(&placed, slice) {
                        match &pass {
                            Pass::Below(i) => assert!(*i < n, "{pass:?} of {n}"),
                            Pass::Above(i) => {
                                assert_eq!(*i, above, "{pass:?} of {n}");
                                above += 1;
                            }
                            Pass::Data(range) => {
                                assert_eq!(range.start, data_end, "{pass:?} of {n}");
                                assert!(range.start < range.end && range.end <= n);
                                data_end = range.end;
                                let Some(area) = group_image_area(slice, range.clone(), size)
                                else {
                                    continue;
                                };
                                assert!(area.width > 0 && area.height > 0);
                                assert!(area.x + area.width <= size.0);
                                assert!(area.y + area.height <= size.1);
                                let mut image = RasterImage {
                                    width: size.0,
                                    height: size.1,
                                    rgba: vec![96; (size.0 * size.1 * 4) as usize],
                                };
                                crop_in_place(&mut image, area);
                                assert_eq!((image.width, image.height), (area.width, area.height));
                                assert_eq!(
                                    image.rgba.len(),
                                    (area.width * area.height * 4) as usize
                                );
                                let origin = [area.x as i32, area.y as i32];
                                svg.image(origin, &image).unwrap();
                                pdf.image(origin, &image).unwrap();
                                continue;
                            }
                            Pass::Underlay => assert!(n > 0),
                            // The overlay is the document's top layer, after
                            // every panel (#414).
                            Pass::Overlay => assert_eq!(above, n, "{pass:?} after every panel"),
                        }
                        let clip = pass_clip(&placed, slice, &pass);
                        assert!(clip.width > 0 && clip.height > 0, "{pass:?}");
                        if pass == Pass::Overlay {
                            assert_eq!(
                                clip,
                                placed.document_area(),
                                "the overlay covers the document"
                            );
                        }
                        emit_pass(
                            &placed,
                            slice,
                            &[],
                            &pass,
                            &mut PaintCount::default(),
                            scale,
                        );
                        write_pass(&mut svg, &placed, slice, &[], &pass, scale).unwrap();
                        write_pass(&mut pdf, &placed, slice, &[], &pass, scale).unwrap();
                    }
                    assert_eq!(data_end, n);
                    assert_eq!(above, n);
                    assert!(passes.next(&placed, slice).is_none());
                    assert!(svg.finish().ends_with("</svg>\n"));
                    pdf.finish().unwrap();
                }
                #[cfg(feature = "test-internals")]
                {
                    let chart = crate::chart::Chart::stored(document.clone());
                    let mut parts = 0usize;
                    written_document_parts(&chart, &[], scale, &mut |_| parts += 1).unwrap();
                    assert!(parts > 0);
                }
            }
        }
    }

    /// PASS_INDEX_IN_PANELS and RASTER_IMAGE_RGBA_LEN (#152), on the GPU:
    /// the export frame's panels are the slice every pass of the document
    /// loop indexes, and painting a data group does not change them; each
    /// painted image is the target's size with `width * height * 4` bytes,
    /// and cut to its group's area it keeps that relation. Every pass
    /// document at 1x and 2x, then the SVG and PDF files of the same
    /// frames.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_export_frame_keeps_its_panels_through_the_document_loop() {
        let (device, queue) = crate::data_render::shared_device().unwrap();
        let mut renderer = Renderer::try_new(
            crate::RendererDevice::new(device, queue).expect("figgy poll thread"),
            wgpu::TextureFormat::Rgba8Unorm,
            4096,
        )
        .unwrap();
        let clear = Color::new(0.0, 0.0, 0.0, 0.0);
        for document in pass_documents() {
            let chart = crate::chart::Chart::stored(document);
            for scale in [1.0f32, 2.0] {
                let mut frame = renderer
                    .prepare_export_frame(
                        &chart,
                        &[],
                        scale,
                        crate::renderer::ExportScope::Document,
                    )
                    .unwrap();
                let n = frame.panels().len();
                let size = frame.size;
                let mut passes = Passes::new();
                let mut painted = 0;
                while let Some(pass) = passes.next(frame.chart.config(), frame.panels()) {
                    let Pass::Data(range) = pass else {
                        assert_eq!(frame.panels().len(), n);
                        continue;
                    };
                    assert!(range.end <= n);
                    let area = group_image_area(frame.panels(), range.clone(), size);
                    let mut image = crate::test_gpu::block_on(renderer.paint_export(
                        &mut frame,
                        range,
                        false,
                        clear,
                        &|_| DataSteps::ALL,
                    ))
                    .unwrap();
                    assert_eq!(frame.panels().len(), n, "a paint changed the panels");
                    assert_eq!((image.width, image.height), size);
                    assert_eq!(image.rgba.len(), (size.0 * size.1 * 4) as usize);
                    if let Some(area) = area {
                        crop_in_place(&mut image, area);
                        assert_eq!(image.rgba.len(), (area.width * area.height * 4) as usize);
                    }
                    painted += 1;
                }
                assert!(painted > 0);
                drop(frame);
                renderer.end_gpu_frame();
                let mut frame = renderer
                    .prepare_export_frame(
                        &chart,
                        &[],
                        scale,
                        crate::renderer::ExportScope::Document,
                    )
                    .unwrap();
                let svg = crate::test_gpu::block_on(document_file::<SvgOut>(
                    &renderer,
                    &mut frame,
                    &[],
                    clear,
                    false,
                    VectorText::Outlines,
                    None,
                ));
                assert!(svg.unwrap().ends_with("</svg>\n"));
                assert_eq!(frame.panels().len(), n);
                let pdf = crate::test_gpu::block_on(document_file::<PdfOut>(
                    &renderer,
                    &mut frame,
                    &[],
                    clear,
                    false,
                    VectorText::Outlines,
                    None,
                ));
                assert!(pdf.unwrap().ends_with(b"%%EOF\n"));
                assert_eq!(frame.panels().len(), n);
                drop(frame);
                renderer.end_gpu_frame();
            }
        }
    }
}

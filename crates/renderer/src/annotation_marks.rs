//! The annotation layer on the GPU (#603).
//!
//! The layer used to be two CPU rasters the size of the document, drawn
//! again and uploaded whenever the view moved. Now the frame places the
//! layer as before ([`crate::annotation::emit_annotation_layer`]) into a
//! [`MarkSink`], which turns each part into what the GPU draws:
//!
//! - a stroke becomes its outline through tiny-skia's own dasher and stroker
//!   (`Path::dash`, `Path::stroke`), the code the CPU canvas strokes with,
//!   so caps, joins and dash phases are the canvas's;
//! - a fill is its placed outline;
//! - every outline is binned into 16 × 16 px tiles ([`MarkScene`]): a tile
//!   an edge crosses holds the edges clipped to it and the winding of each
//!   of its pixel rows from the edges to its left, and a run of whole tiles
//!   inside the outline is one solid piece;
//! - a text block is baked once into a cell of a text atlas, at a device
//!   pixel baseline, and drawn as a quad, one texel per pixel; a cell is
//!   baked again only when its text, style, scale or the fonts change.
//!
//! `annotation_marks.wgsl` draws the pieces in placement order with
//! premultiplied alpha blending. The work of a pan is the placement, the
//! outlines and the binning, sized by the layer's marks and the tiles in
//! view, never by data; the pieces are written into small storage buffers.
//! Only the antialiasing differs from the CPU canvas (exact area coverage
//! instead of tiny-skia's supersampling).

use std::sync::Arc;

use crate::color::Color;
use crate::config::ColorBarOptions;
use crate::gpu_memory::{GpuLedger, GpuResourceKind, TrackedBuffer, TrackedTexture};
use crate::layout::RectF;
use crate::raster::{Canvas, Paint, Painter};
use crate::sink::{Border, PathSegment, PlacedText, Sink, Slot, StrokeStyle, TextRef};
use crate::text_render::FontPolicy;

/// A tile's side, device pixels.
const TILE: u32 = 16;
const TILE_F: f32 = TILE as f32;

/// The marks' WGSL module.
pub(crate) const ANNOTATION_MARKS_SHADER: crate::shader_assembly::Assembled = crate::shader_assembly::assembled!(
    "data_render/common/area_coverage.wgsl",
    "annotation_marks.wgsl"
);

/// One drawn piece. GPU twin: `Piece` in `annotation_marks.wgsl` (48 B).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Piece {
    rect: [f32; 4],
    color: [f32; 4],
    data: [u32; 4],
}

const KIND_SOLID: u32 = 0;
const KIND_COVERAGE: u32 = 1;
const KIND_TEXT: u32 = 2;
const KIND_IMAGE: u32 = 3;

/// One edge of an outline clipped to one tile, with the tile it lies in.
/// `col` is -1 for an edge left of the layer, which only adds winding.
#[derive(Clone, Copy, Debug)]
struct EdgePiece {
    row: u32,
    col: i32,
    edge: [f32; 4],
}

/// What one slot of the layer draws, in layer pixels: the pieces in
/// placement order, the coverage tiles' edges and their rows' winding. The
/// vectors are kept between frames, so a pan reuses their capacity.
#[derive(Default)]
pub(crate) struct MarkScene {
    size: (u32, u32),
    pieces: Vec<Piece>,
    edges: Vec<[f32; 4]>,
    rows: Vec<f32>,
    /// Scratch: the current outline's edges, then its tile pieces, and a
    /// tile row's winding deltas.
    outline: Vec<[f32; 4]>,
    binned: Vec<EdgePiece>,
    delta: Vec<f32>,
}

impl MarkScene {
    /// The most GPU bytes writing the scene allocates: its three buffers
    /// at the sizes [`MarkLayer::write`] rounds them to, and the uniform.
    pub(crate) fn bytes(&self) -> u64 {
        if self.pieces.is_empty() {
            return 0;
        }
        let buffer = |n: usize, size: usize| ((n * size) as u64).next_power_of_two().max(64);
        buffer(self.pieces.len(), std::mem::size_of::<Piece>())
            + buffer(self.edges.len(), 16)
            + buffer(self.rows.len(), 4)
            + 64
    }

    /// Empty the scene for a layer of `size` pixels.
    pub(crate) fn clear(&mut self, size: (u32, u32)) {
        self.size = size;
        self.pieces.clear();
        self.edges.clear();
        self.rows.clear();
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }

    /// The pieces, in drawing order.

    /// Fill `path` (layer pixels) with `color` by non-zero winding, as the
    /// canvas's `fill_path` does.
    fn fill_path(&mut self, path: &tiny_skia::Path, color: tiny_skia::Color) {
        if color.alpha() <= 0.0 {
            return;
        }
        self.outline.clear();
        flatten(path, &mut self.outline);
        self.bin(premultiplied(color));
    }

    /// Stroke `path` (layer pixels) with `paint`, as the canvas's
    /// `stroke_path` does: dashed first, then outlined; a stroke one pixel
    /// wide or less is the canvas's hairline, outlined one pixel wide.
    fn stroke_path(&mut self, path: &tiny_skia::Path, paint: &Paint) {
        let mut stroke = paint.stroke_spec();
        let dashed;
        let path = match stroke.dash.take() {
            Some(dash) => match path.dash(&dash, 1.0) {
                Some(p) => {
                    dashed = p;
                    &dashed
                }
                None => return,
            },
            None => path,
        };
        let mut color = paint.color();
        if stroke.width <= 1.0 {
            // tiny-skia draws a hairline, its coverage scaled by the width.
            if stroke.width > 0.0 {
                color.apply_opacity(stroke.width);
            }
            stroke.width = 1.0;
        }
        if let Some(outline) = path.stroke(&stroke, 1.0) {
            self.fill_path(&outline, color);
        }
    }

    /// Draw `paint` over `path` (layer pixels): fill or stroke.
    fn paint_path(&mut self, path: &tiny_skia::Path, paint: &Paint) {
        if paint.is_stroke() {
            self.stroke_path(path, paint);
        } else {
            self.fill_path(path, paint.color());
        }
    }

    /// A baked text cell drawn at `rect` (layer pixels, whole pixels), its
    /// content at atlas texel `at`.
    fn text(&mut self, rect: [f32; 4], at: [u32; 2]) {
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        // Cut to the layer: the quad's texels follow its corner.
        let x0 = rect[0].max(0.0);
        let y0 = rect[1].max(0.0);
        let x1 = rect[2].min(w);
        let y1 = rect[3].min(h);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        self.pieces.push(Piece {
            rect: [x0, y0, x1, y1],
            color: [0.0; 4],
            data: [
                KIND_TEXT,
                at[0] + (x0 - rect[0]) as u32,
                at[1] + (y0 - rect[1]) as u32,
                0,
            ],
        });
    }

    /// A picture (#830) shown over `shown` (layer pixels), stretched over
    /// `full`, from the chain in the atlas at `cell`. Cut to the layer.
    fn image(&mut self, full: [f32; 4], shown: [f32; 4], cell: &ImageCell) -> Option<Piece> {
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let x0 = shown[0].max(0.0);
        let y0 = shown[1].max(0.0);
        let x1 = shown[2].min(w);
        let y1 = shown[3].min(h);
        if x1 <= x0 || y1 <= y0 || cell.size[0] == 0 || cell.size[1] == 0 {
            return None;
        }
        Some(Piece {
            rect: [x0, y0, x1, y1],
            color: full,
            data: [
                KIND_IMAGE,
                cell.at[0],
                cell.at[1],
                (cell.size[0] << 16) | cell.size[1],
            ],
        })
    }

    /// Bin the edges in `self.outline` into the scene's tiles and pieces.
    fn bin(&mut self, color: [f32; 4]) {
        let (w, h) = self.size;
        if w == 0 || h == 0 || self.outline.is_empty() {
            return;
        }
        let (wf, hf) = (w as f32, h as f32);
        let mut lo = [f32::INFINITY; 2];
        let mut hi = [f32::NEG_INFINITY; 2];
        for e in &self.outline {
            lo = [lo[0].min(e[0]).min(e[2]), lo[1].min(e[1]).min(e[3])];
            hi = [hi[0].max(e[0]).max(e[2]), hi[1].max(e[1]).max(e[3])];
        }
        if !(lo[0].is_finite() && lo[1].is_finite() && hi[0].is_finite() && hi[1].is_finite())
            || lo[0] >= wf
            || hi[1] <= 0.0
            || lo[1] >= hf
            || hi[0] <= 0.0
        {
            return;
        }
        let cols = w.div_ceil(TILE);
        let c0 = ((lo[0].max(0.0) / TILE_F) as u32).min(cols - 1);
        let c1 = ((hi[0].clamp(0.0, wf - 1e-3) / TILE_F) as u32).min(cols - 1);
        self.binned.clear();
        for k in 0..self.outline.len() {
            let e = self.outline[k];
            split_edge(e, wf, hf, &mut self.binned);
        }
        if self.binned.is_empty() {
            return;
        }
        self.binned
            .sort_unstable_by(|a, b| (a.row, a.col).cmp(&(b.row, b.col)));
        let span = (c1 - c0 + 1) as usize;
        let mut i = 0;
        while i < self.binned.len() {
            let row = self.binned[i].row;
            let mut end = i;
            while end < self.binned.len() && self.binned[end].row == row {
                end += 1;
            }
            self.bin_row(row, c0, span, i..end, color);
            i = end;
        }
    }

    /// The pieces of tile row `row` of the outline: `pieces` are its edge
    /// pieces in `self.binned`, sorted by column.
    fn bin_row(
        &mut self,
        row: u32,
        c0: u32,
        span: usize,
        pieces: std::ops::Range<usize>,
        color: [f32; 4],
    ) {
        let t = TILE as usize;
        let (w, h) = self.size;
        let ry = (row * TILE) as f32;
        let row_px = (h - row * TILE).min(TILE) as usize;
        self.delta.clear();
        self.delta.resize((span + 1) * t, 0.0);
        // Each piece adds its winding to every tile right of it.
        for k in pieces.clone() {
            let p = self.binned[k];
            let target = (p.col + 1 - c0 as i32).max(0) as usize;
            if target > span {
                continue;
            }
            let [_, y0, _, y1] = p.edge;
            let sign = if y1 > y0 { 1.0 } else { -1.0 };
            let (a, b) = (y0.min(y1), y0.max(y1));
            let first = ((a - ry).floor().max(0.0)) as usize;
            let last = ((b - ry).ceil().min(TILE_F)) as usize;
            for r in first..last {
                let top = ry + r as f32;
                let dy = b.min(top + 1.0) - a.max(top);
                if dy > 0.0 {
                    self.delta[target * t + r] += sign * dy;
                }
            }
        }
        let mut winding = [0.0f32; TILE as usize];
        let mut k = pieces.start;
        // A run of solid tiles not yet pushed: its first column.
        let mut run: Option<u32> = None;
        for c in 0..span {
            for (r, w) in winding.iter_mut().enumerate() {
                *w += self.delta[c * t + r];
            }
            let col = c0 + c as u32;
            // This tile's edges: the pieces left of the layer only wind.
            while k < pieces.end && self.binned[k].col < col as i32 {
                k += 1;
            }
            let start = k;
            while k < pieces.end && self.binned[k].col == col as i32 {
                k += 1;
            }
            let x0 = (col * TILE) as f32;
            let x1 = ((col + 1) * TILE).min(w) as f32;
            let live = &winding[..row_px];
            if start == k {
                if live.iter().all(|v| v.abs() >= 1.0 - 1e-4) {
                    run.get_or_insert(col);
                    continue;
                }
                if live.iter().all(|v| v.abs() <= 1e-4) {
                    self.flush_run(&mut run, col, row, color);
                    continue;
                }
            }
            self.flush_run(&mut run, col, row, color);
            let edge_start = self.edges.len() as u32;
            for p in &self.binned[start..k] {
                self.edges.push(p.edge);
            }
            let row_start = self.rows.len() as u32;
            self.rows.extend_from_slice(&winding);
            self.pieces.push(Piece {
                rect: [x0, ry, x1, ry + row_px as f32],
                color,
                data: [KIND_COVERAGE, edge_start, (k - start) as u32, row_start],
            });
        }
        self.flush_run(&mut run, c0 + span as u32, row, color);
    }

    /// Push the solid run that began at column `run` and ends before
    /// column `end`, if any.
    fn flush_run(&mut self, run: &mut Option<u32>, end: u32, row: u32, color: [f32; 4]) {
        let Some(first) = run.take() else {
            return;
        };
        let (w, h) = self.size;
        self.pieces.push(Piece {
            rect: [
                (first * TILE) as f32,
                (row * TILE) as f32,
                (end * TILE).min(w) as f32,
                ((row + 1) * TILE).min(h) as f32,
            ],
            color,
            data: [KIND_SOLID, 0, 0, 0],
        });
    }
}

/// A colour premultiplied, as the canvas stores it.
fn premultiplied(c: tiny_skia::Color) -> [f32; 4] {
    let a = c.alpha();
    [c.red() * a, c.green() * a, c.blue() * a, a]
}

/// The edges of `path`'s contours, each closed, curves flattened to a
/// quarter pixel.
fn flatten(path: &tiny_skia::Path, out: &mut Vec<[f32; 4]>) {
    let mut start = (0.0f32, 0.0f32);
    let mut at = start;
    let mut open = false;
    let close = |out: &mut Vec<[f32; 4]>, at: (f32, f32), start: (f32, f32)| {
        if at != start {
            out.push([at.0, at.1, start.0, start.1]);
        }
    };
    for segment in path.segments() {
        match segment {
            tiny_skia::PathSegment::MoveTo(p) => {
                if open {
                    close(out, at, start);
                }
                start = (p.x, p.y);
                at = start;
                open = true;
            }
            tiny_skia::PathSegment::LineTo(p) => {
                out.push([at.0, at.1, p.x, p.y]);
                at = (p.x, p.y);
            }
            tiny_skia::PathSegment::QuadTo(c, p) => {
                let n = curve_steps(&[at, (c.x, c.y), (p.x, p.y)]);
                let mut prev = at;
                for i in 1..=n {
                    let t = i as f32 / n as f32;
                    let u = 1.0 - t;
                    let q = (
                        u * u * at.0 + 2.0 * u * t * c.x + t * t * p.x,
                        u * u * at.1 + 2.0 * u * t * c.y + t * t * p.y,
                    );
                    out.push([prev.0, prev.1, q.0, q.1]);
                    prev = q;
                }
                at = (p.x, p.y);
            }
            tiny_skia::PathSegment::CubicTo(c1, c2, p) => {
                let n = curve_steps(&[at, (c1.x, c1.y), (c2.x, c2.y), (p.x, p.y)]);
                let mut prev = at;
                for i in 1..=n {
                    let t = i as f32 / n as f32;
                    let u = 1.0 - t;
                    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                    let q = (
                        a * at.0 + b * c1.x + c * c2.x + d * p.x,
                        a * at.1 + b * c1.y + c * c2.y + d * p.y,
                    );
                    out.push([prev.0, prev.1, q.0, q.1]);
                    prev = q;
                }
                at = (p.x, p.y);
            }
            tiny_skia::PathSegment::Close => {
                close(out, at, start);
                at = start;
                open = false;
            }
        }
    }
    if open {
        close(out, at, start);
    }
}

/// The line segments a curve with control polygon `points` is flattened
/// into: enough that the chords stay within about a quarter pixel.
fn curve_steps(points: &[(f32, f32)]) -> u32 {
    let mut length = 0.0f32;
    for pair in points.windows(2) {
        length += (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1);
    }
    ((length / 2.0).sqrt().ceil() as u32).clamp(1, 256)
}

/// Clip edge `e` to the layer's rows (`h` pixels) and split it into the
/// tiles it crosses, left of the layer's width `w`: a part left of the
/// layer becomes a vertical edge at x = -1 (it only winds the pixels to its
/// right), a part right of it is dropped.
fn split_edge(e: [f32; 4], w: f32, h: f32, out: &mut Vec<EdgePiece>) {
    let [x0, y0, x1, y1] = e;
    if y0 == y1 || !(x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite()) {
        return;
    }
    let at_y = |y: f32| x0 + (y - y0) * (x1 - x0) / (y1 - y0);
    let (top, bottom) = (y0.min(y1).max(0.0), y0.max(y1).min(h));
    if bottom <= top {
        return;
    }
    let down = y1 > y0;
    let mut row = (top / TILE_F) as u32;
    loop {
        let ry = (row * TILE) as f32;
        let a = top.max(ry);
        let b = bottom.min(ry + TILE_F);
        if b > a {
            // The part in this tile row, in the edge's direction.
            let (ya, yb) = if down { (a, b) } else { (b, a) };
            split_columns([at_y(ya), ya, at_y(yb), yb], row, w, out);
        }
        if ry + TILE_F >= bottom {
            break;
        }
        row += 1;
    }
}

/// Split the part `e` of an edge inside tile row `row` at the tile columns
/// it crosses.
fn split_columns(e: [f32; 4], row: u32, w: f32, out: &mut Vec<EdgePiece>) {
    let [x0, y0, x1, y1] = e;
    let at_x = |x: f32| {
        if x1 == x0 {
            y0
        } else {
            y0 + (x - x0) * (y1 - y0) / (x1 - x0)
        }
    };
    let (lo, hi) = (x0.min(x1), x0.max(x1));
    // Left of the layer: winding only.
    if lo < 0.0 {
        let cut = hi.min(0.0);
        let (ya, yb) = if x0 == x1 {
            (y0, y1)
        } else if x0 < x1 {
            (y0, at_x(cut))
        } else {
            (at_x(cut), y1)
        };
        if ya != yb {
            out.push(EdgePiece {
                row,
                col: -1,
                edge: [-1.0, ya, -1.0, yb],
            });
        }
    }
    let lo = lo.max(0.0);
    let hi = hi.min(w);
    if hi < lo || (hi == lo && (lo == 0.0 && x0.min(x1) < 0.0)) {
        return;
    }
    let mut col = (lo / TILE_F) as u32;
    loop {
        let cx = (col * TILE) as f32;
        let a = lo.max(cx);
        let b = hi.min(cx + TILE_F);
        if b >= a {
            // The part in this column, in the edge's direction.
            let (xa, xb) = if x0 <= x1 { (a, b) } else { (b, a) };
            let (ya, yb) = if x1 == x0 {
                (y0, y1)
            } else {
                (at_x(xa), at_x(xb))
            };
            if ya != yb {
                out.push(EdgePiece {
                    row,
                    col: col as i32,
                    edge: [xa, ya, xb, yb],
                });
            }
        }
        if cx + TILE_F >= hi {
            break;
        }
        col += 1;
    }
}

/// A text the atlas holds a cell of: what the cell's pixels depend on.
/// Compared by value, as the annotation raster's key compared the layer.
#[derive(Clone, Debug, PartialEq)]
struct TextKey {
    text: OwnedText,
    /// The extents the block was measured at and its rotation about a
    /// centre, relative to the baseline origin, logical pixels.
    extents: [f32; 3],
    rotation: Option<(f32, [f32; 2])>,
    outline: Option<crate::sink::TextOutline>,
    scale: f32,
    carried: f32,
    policy: FontPolicy,
    fonts: u64,
}

#[derive(Clone, Debug, PartialEq)]
enum OwnedText {
    Plain {
        text: String,
        family: String,
        size: f32,
        color: Color,
    },
    Rich {
        text: crate::text::RichText,
        scale: Option<f32>,
    },
}

impl OwnedText {
    fn of(text: &TextRef<'_>) -> Self {
        match *text {
            TextRef::Plain {
                text,
                family,
                size,
                color,
            } => Self::Plain {
                text: text.to_owned(),
                family: family.to_owned(),
                size,
                color,
            },
            TextRef::Rich(text) => Self::Rich {
                text: text.clone(),
                scale: None,
            },
            TextRef::ScaledRich { text, scale } => Self::Rich {
                text: text.clone(),
                scale: Some(scale),
            },
        }
    }

    fn as_ref(&self) -> TextRef<'_> {
        match self {
            Self::Plain {
                text,
                family,
                size,
                color,
            } => TextRef::Plain {
                text,
                family,
                size: *size,
                color: *color,
            },
            Self::Rich { text, scale: None } => TextRef::Rich(text),
            Self::Rich {
                text,
                scale: Some(scale),
            } => TextRef::ScaledRich {
                text,
                scale: *scale,
            },
        }
    }

    fn matches(&self, text: &TextRef<'_>) -> bool {
        match (self, *text) {
            (
                Self::Plain {
                    text: a,
                    family: f,
                    size: s,
                    color: c,
                },
                TextRef::Plain {
                    text,
                    family,
                    size,
                    color,
                },
            ) => a == text && f == family && *s == size && *c == color,
            (
                Self::Rich {
                    text: a,
                    scale: None,
                },
                TextRef::Rich(text),
            ) => a == text,
            (
                Self::Rich {
                    text: a,
                    scale: Some(s),
                },
                TextRef::ScaledRich { text, scale },
            ) => a == text && *s == scale,
            _ => false,
        }
    }
}

/// One baked cell: its size, where its baseline origin lies inside it, and
/// where it is in the atlas.
#[derive(Clone, Copy, Debug)]
struct Cell {
    size: [u32; 2],
    baseline: [i32; 2],
    at: [u32; 2],
}

/// A picture's place in the atlas (#830): its chain of levels, the first
/// level `size` texels at `at`, each later level to its right, stacked
/// down from `at`'s row ([`image_level_origin`]). A file that did not
/// decode keeps a cell of size zero and draws nothing. Keyed by the
/// document's allocation of the file: a `Weak`, so the entry retires with
/// the bytes and a freed address is never mistaken for them.
#[derive(Clone, Debug)]
struct ImageCell {
    png: std::sync::Weak<[u8]>,
    size: [u32; 2],
    at: [u32; 2],
}

impl ImageCell {
    fn holds(&self, png: &Arc<[u8]>) -> bool {
        self.png
            .upgrade()
            .is_some_and(|held| Arc::ptr_eq(&held, png))
    }
}

/// Where level `level` of a chain whose first level is `size` lies in its
/// block, relative to the block's corner: level 0 at the corner, the later
/// levels in a column to its right, each below the one before. GPU twin:
/// `image_level_origin` in `annotation_marks.wgsl`.
#[cfg(feature = "annotation-image")]
fn image_level_origin(size: [u32; 2], level: u32) -> [u32; 2] {
    if level == 0 {
        return [0, 0];
    }
    let mut y = 0;
    for k in 1..level {
        y += crate::annotation_image::level_size(size, k)[1];
    }
    [size[0], y]
}

/// The texels a chain whose first level is `size` takes in the atlas:
/// level 0 and the column of the later levels beside it.
#[cfg(feature = "annotation-image")]
fn image_block(size: [u32; 2]) -> [u32; 2] {
    let levels = crate::annotation_image::level_count(size);
    if levels == 1 {
        return size;
    }
    let column = (1..levels)
        .map(|k| crate::annotation_image::level_size(size, k)[1])
        .sum::<u32>();
    [
        size[0] + crate::annotation_image::level_size(size, 1)[0],
        size[1].max(column),
    ]
}

/// Transparent texels around each cell's content.
const PAD: f32 = 2.0;

/// The text cells a layer draws and the atlas that holds them. The atlas
/// is shared by every frame drawn from it; a frame that needs a text the
/// atlas does not hold builds a new one.
#[derive(Default)]
pub(crate) struct TextCells {
    cells: Vec<(TextKey, Cell)>,
    /// The texts placed this frame, in order: a new atlas holds these.
    placed: Vec<TextKey>,
    /// The pictures the atlas holds (#830).
    images: Vec<ImageCell>,
    /// The pictures placed this frame, in order: a new atlas holds these.
    placed_images: Vec<std::sync::Weak<[u8]>>,
    atlas: Option<Arc<TextAtlas>>,
    /// Set when a placed text has no cell: the atlas is rebuilt.
    missing: bool,
    /// The first text that could not be drawn.
    error: Option<crate::FiggyError>,
}

/// An atlas texture of baked text cells.
pub(crate) struct TextAtlas {
    _texture: TrackedTexture,
    view: wgpu::TextureView,
}

impl TextCells {
    fn begin(&mut self) {
        self.placed.clear();
        self.placed_images.clear();
        self.missing = false;
        self.error = None;
    }

    fn find(&self, key: &TextKey) -> Option<Cell> {
        self.cells
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, cell)| *cell)
    }

    /// Whether the cell for `text` at these settings is baked.
    fn lookup(
        &mut self,
        text: &PlacedText<'_>,
        settings: &BakeSettings,
    ) -> (Option<Cell>, TextKey) {
        let origin = text.origin;
        let rotation = text
            .rotation
            .map(|(degrees, c)| (degrees, [c.0 - origin.0, c.1 - origin.1]));
        let extents = [
            text.extents.width,
            text.extents.ascent,
            text.extents.descent,
        ];
        let hit = self.cells.iter().find(|(k, _)| {
            k.text.matches(&text.text)
                && k.extents == extents
                && k.rotation == rotation
                && k.outline == text.outline
                && k.scale == settings.scale
                && k.carried == settings.carried
                && k.policy == settings.policy
                && k.fonts == settings.fonts
        });
        if let Some((key, cell)) = hit {
            return (Some(*cell), key.clone());
        }
        let key = TextKey {
            text: OwnedText::of(&text.text),
            extents,
            rotation,
            outline: text.outline,
            scale: settings.scale,
            carried: settings.carried,
            policy: settings.policy,
            fonts: settings.fonts,
        };
        (None, key)
    }

    /// Bake every placed text into a new atlas (a frame that placed a text
    /// with no cell), and keep the cells of the placed texts only.
    fn rebuild(
        &mut self,
        gpu: MarkGpu<'_>,
        admit: &mut dyn FnMut(u64) -> crate::Result<()>,
    ) -> crate::Result<()> {
        let (device, queue, ledger, max_dimension) =
            (gpu.device, gpu.queue, gpu.ledger, gpu.max_texture_dimension);
        // The distinct placed texts, in order.
        let mut keys: Vec<TextKey> = Vec::new();
        // `placed` stays: the frame's quads find their cells through it.
        for key in &self.placed {
            if !keys.contains(key) {
                keys.push(key.clone());
            }
        }
        // The distinct placed pictures, in order, each decoded once.
        #[cfg(feature = "annotation-image")]
        let pictures = placed_pictures(&self.placed_images, max_dimension);
        // Shelf packing: one row after another, `width` texels wide; a
        // picture wider than 2 048 texels widens the atlas up to the device
        // limit.
        let mut measured: Vec<(TextKey, Cell)> = Vec::with_capacity(keys.len());
        let width = max_dimension.min(2048);
        #[cfg(feature = "annotation-image")]
        let width = pictures
            .iter()
            .filter_map(|(_, chain)| chain.as_ref())
            .map(|chain| image_block([chain.width(), chain.height()])[0])
            .fold(width, u32::max)
            .min(max_dimension);
        let (mut x, mut y, mut shelf) = (0u32, 0u32, 0u32);
        for key in keys {
            let (size, baseline) = cell_frame(&key);
            let size = [size[0].min(width), size[1]];
            if x + size[0] > width {
                x = 0;
                y += shelf;
                shelf = 0;
            }
            measured.push((
                key,
                Cell {
                    size,
                    baseline,
                    at: [x, y],
                },
            ));
            x += size[0];
            shelf = shelf.max(size[1]);
        }
        #[cfg(feature = "annotation-image")]
        let mut images: Vec<ImageCell> = Vec::with_capacity(pictures.len());
        #[cfg(feature = "annotation-image")]
        for (png, chain) in &pictures {
            let size = chain.as_ref().map_or([0, 0], |c| [c.width(), c.height()]);
            let block = image_block(size);
            if size[0] > 0 && x + block[0] > width {
                x = 0;
                y += shelf;
                shelf = 0;
            }
            images.push(ImageCell {
                png: png.clone(),
                size,
                at: [x, y],
            });
            if size[0] > 0 {
                x += block[0];
                shelf = shelf.max(block[1]);
            }
        }
        let height = (y + shelf).max(1);
        if height > max_dimension {
            return Err(crate::FiggyError::GpuResourceLimit {
                resource: "annotation text atlas height",
                requested: u64::from(height),
                limit: u64::from(max_dimension),
            });
        }
        admit(u64::from(width) * u64::from(height) * 4)?;
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        for (key, cell) in &measured {
            let cell_pixels = bake(key, cell)?;
            for row in 0..cell.size[1] {
                let from = (row * cell.size[0] * 4) as usize;
                let to = (((cell.at[1] + row) * width + cell.at[0]) * 4) as usize;
                let n = (cell.size[0] * 4) as usize;
                pixels[to..to + n].copy_from_slice(&cell_pixels[from..from + n]);
            }
        }
        #[cfg(feature = "annotation-image")]
        for ((_, chain), cell) in pictures.into_iter().zip(&images) {
            if let Some(chain) = chain {
                write_chain(&mut pixels, width, cell.at, chain);
            }
        }
        // gpu-alloc: PanelTexture
        let texture = crate::renderer::create_texture_checked(
            device,
            &wgpu::TextureDescriptor {
                label: Some("figgy annotation text atlas"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            "annotation text atlas",
        )?;
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.atlas = Some(Arc::new(TextAtlas {
            _texture: TrackedTexture::new(ledger, GpuResourceKind::PanelTexture, texture),
            view,
        }));
        self.cells = measured;
        #[cfg(feature = "annotation-image")]
        {
            self.images = images;
        }
        Ok(())
    }
}

/// The distinct pictures of `placed` that are still alive, in order, each
/// decoded at the first level of its chain that fits a device texture
/// beside its later levels; `None` for a file that does not decode or a
/// picture no level of which fits.
#[cfg(feature = "annotation-image")]
fn placed_pictures(
    placed: &[std::sync::Weak<[u8]>],
    max_dimension: u32,
) -> Vec<(std::sync::Weak<[u8]>, Option<tiny_skia::Pixmap>)> {
    let mut out: Vec<(std::sync::Weak<[u8]>, Option<tiny_skia::Pixmap>)> = Vec::new();
    for weak in placed {
        let Some(png) = weak.upgrade() else {
            continue;
        };
        if out.iter().any(|(w, _)| std::sync::Weak::ptr_eq(w, weak)) {
            continue;
        }
        let mut level = crate::annotation_image::decode(&png);
        while let Some(chain) = &level {
            let block = image_block([chain.width(), chain.height()]);
            if block[0] <= max_dimension && block[1] <= max_dimension {
                break;
            }
            level = crate::annotation_image::halve(chain);
        }
        out.push((weak.clone(), level));
    }
    out
}

/// Write `first` and every later level of its chain into the atlas
/// `pixels`, `width` texels wide, the block's corner at `at`.
#[cfg(feature = "annotation-image")]
fn write_chain(pixels: &mut [u8], width: u32, at: [u32; 2], first: tiny_skia::Pixmap) {
    let size = [first.width(), first.height()];
    let mut level = Some(first);
    for k in 0..crate::annotation_image::level_count(size) {
        let Some(pixmap) = level.take() else {
            return;
        };
        let origin = image_level_origin(size, k);
        let (w, h) = (pixmap.width(), pixmap.height());
        for row in 0..h {
            let from = (row * w * 4) as usize;
            let to = (((at[1] + origin[1] + row) * width + at[0] + origin[0]) * 4) as usize;
            let n = (w * 4) as usize;
            pixels[to..to + n].copy_from_slice(&pixmap.data()[from..from + n]);
        }
        level = crate::annotation_image::halve(&pixmap);
    }
}

/// The settings every text of one placement is baked at.
#[derive(Clone, Copy, Debug)]
struct BakeSettings {
    scale: f32,
    carried: f32,
    policy: FontPolicy,
    fonts: u64,
}

/// A cell's size and the baseline origin inside it, device pixels: the
/// block's rectangle at the bake scale, padded, around a baseline on a
/// whole pixel.
fn cell_frame(key: &TextKey) -> ([u32; 2], [i32; 2]) {
    let s = key.scale;
    let [width, ascent, descent] = key.extents;
    let placed = PlacedText {
        text: key.text.as_ref(),
        origin: (0.0, 0.0),
        extents: crate::text::TextExtents {
            width,
            ascent,
            descent,
        },
        rotation: key.rotation.map(|(d, c)| (d, (c[0], c[1]))),
        outline: key.outline,
    };
    let r = placed.rect();
    let size_px = (ascent + descent).max(1.0) * s;
    let pad = PAD + (0.25 * size_px).ceil() + key.outline.map_or(0.0, |o| (o.width * s).ceil());
    let left = (r.x * s).floor() - pad;
    let top = (r.y * s).floor() - pad;
    let right = ((r.x + r.width) * s).ceil() + pad;
    let bottom = ((r.y + r.height) * s).ceil() + pad;
    (
        [
            (right - left).max(1.0) as u32,
            (bottom - top).max(1.0) as u32,
        ],
        [-left as i32, -top as i32],
    )
}

/// The cell's pixels, premultiplied RGBA: the text drawn by the canvas
/// sink with its baseline origin at the cell's baseline.
fn bake(key: &TextKey, cell: &Cell) -> crate::Result<Vec<u8>> {
    let mut canvas = Canvas::new(cell.size[0], cell.size[1])
        .ok_or_else(|| crate::FiggyError::internal("annotation text cell of zero size"))?;
    let s = key.scale;
    // The logical origin whose mapping puts the baseline at the cell's.
    let origin = [
        -(cell.baseline[0] as f32) / s,
        -(cell.baseline[1] as f32) / s,
    ];
    let placed = PlacedText {
        text: key.text.as_ref(),
        origin: (0.0, 0.0),
        extents: crate::text::TextExtents {
            width: key.extents[0],
            ascent: key.extents[1],
            descent: key.extents[2],
        },
        rotation: key.rotation.map(|(d, c)| (d, (c[0], c[1]))),
        outline: key.outline,
    };
    let mut sink = crate::decoration_render::CanvasSink::placed(
        None,
        Some(&mut canvas),
        crate::sketch::DecoStroker::Precise,
        key.policy,
        origin,
        s,
    )
    .carrying(key.carried);
    sink.text(Slot::Above, &placed);
    sink.finish()?;
    Ok(canvas.into_rgba())
}

/// The sink the frame places the annotation layer into: each part becomes
/// pieces of its slot's scene, a text a cell of the atlas. Coordinates
/// arrive in the chart's logical frame and land at `(p - origin) * scale`
/// in layer pixels, as the canvas sink maps them.
pub(crate) struct MarkSink<'a> {
    pub(crate) below: &'a mut MarkScene,
    pub(crate) above: &'a mut MarkScene,
    pub(crate) cells: &'a mut TextCells,
    origin: [f32; 2],
    scale: f32,
    settings: BakeSettings,
    /// Each placed text's quad, kept until the atlas is known: (slot,
    /// device baseline origin, key index in `cells.placed`).
    texts: Vec<(Slot, usize, [f32; 2], usize)>,
    /// Each placed picture's piece, kept until the atlas is known: (slot,
    /// piece index, its whole rectangle and the part shown, layer pixels,
    /// index in `cells.placed_images`).
    images: Vec<(Slot, usize, [f32; 4], [f32; 4], usize)>,
}

impl<'a> MarkSink<'a> {
    pub(crate) fn new(
        below: &'a mut MarkScene,
        above: &'a mut MarkScene,
        cells: &'a mut TextCells,
        size: (u32, u32),
        origin: [f32; 2],
        scale: f32,
        carried: f32,
        policy: FontPolicy,
    ) -> Self {
        below.clear(size);
        above.clear(size);
        cells.begin();
        Self {
            below,
            above,
            cells,
            origin,
            scale,
            settings: BakeSettings {
                scale,
                carried,
                policy,
                fonts: crate::text_render::font_generation(),
            },
            texts: Vec::new(),
            images: Vec::new(),
        }
    }

    fn scene(&mut self, slot: Slot) -> &mut MarkScene {
        match slot {
            Slot::Below => self.below,
            Slot::Above => self.above,
        }
    }

    fn point(&self, p: [f32; 2]) -> (f32, f32) {
        crate::decoration_render::output_point(self.origin, self.scale, p)
    }

    /// The stroke paint the canvas sink would make, at the sink's scale:
    /// the dash, in logical pixels at 1x, takes the carried scale too
    /// (#861), as the canvas sink's does (#829).
    fn stroke_paint(&self, color: &Color, width: f32, dash: &[f32]) -> Paint {
        let paint = Paint::stroke(color, width * self.scale);
        if dash.is_empty() {
            return paint;
        }
        let dash_scale = self.scale * self.settings.carried;
        let mut scaled = [0.0f32; 8];
        let n = dash.len().min(scaled.len());
        for (slot, value) in scaled.iter_mut().zip(dash) {
            *slot = value * dash_scale;
        }
        paint.with_dash(&scaled[..n])
    }

    /// The selection box of the selected item and its snap guides, over the
    /// layer, as the canvas drew them.
    pub(crate) fn selection(&mut self, selection: &crate::SelectionBox) {
        let (origin, scale) = (self.origin, self.scale);
        let mut painter = ScenePainter(self.above);
        crate::decoration_render::paint_selection_box(&mut painter, selection, origin, scale);
    }

    /// The end of a placement: the texts' quads, once the atlas holds
    /// every placed text (built anew when one is missing), and the first
    /// text error.
    /// `admit` is asked for the GPU bytes the layer allocates (its atlas
    /// and its scenes' buffers) before any is allocated.
    pub(crate) fn finish(
        mut self,
        gpu: MarkGpu<'_>,
        admit: &mut dyn FnMut(u64) -> crate::Result<()>,
    ) -> crate::Result<()> {
        if let Some(error) = self.cells.error.take() {
            return Err(error);
        }
        let scenes = self.below.bytes() + self.above.bytes();
        let placed_nothing = self.texts.is_empty() && self.images.is_empty();
        let holds = !self.cells.cells.is_empty() || !self.cells.images.is_empty();
        if self.cells.missing || (placed_nothing && holds) {
            if placed_nothing {
                // Nothing placed: drop the atlas.
                self.cells.cells.clear();
                self.cells.images.clear();
                self.cells.atlas = None;
            } else {
                self.cells
                    .rebuild(gpu, &mut |atlas| admit(atlas + scenes))?;
            }
        } else {
            admit(scenes)?;
        }
        let texts = std::mem::take(&mut self.texts);
        // The quads are pushed where their text was placed: each scene keeps
        // a marker of its pieces' count at the text, replaced here.
        for (slot, at, baseline, key) in texts {
            let Some(key) = self.placed_key(key) else {
                continue;
            };
            let Some(cell) = self.cells.find(&key) else {
                continue;
            };
            let x = baseline[0].round() - cell.baseline[0] as f32;
            let y = baseline[1].round() - cell.baseline[1] as f32;
            let scene = self.scene(slot);
            let mut quad = MarkScene::default();
            quad.size = scene.size;
            quad.text(
                [x, y, x + cell.size[0] as f32, y + cell.size[1] as f32],
                cell.at,
            );
            if let Some(piece) = quad.pieces.first().copied()
                && let Some(slot) = scene.pieces.get_mut(at)
            {
                *slot = piece;
            }
        }
        let images = std::mem::take(&mut self.images);
        for (slot, at, full, shown, index) in images {
            let Some(png) = self
                .cells
                .placed_images
                .get(index)
                .and_then(|w| w.upgrade())
            else {
                continue;
            };
            let Some(cell) = self.cells.images.iter().find(|c| c.holds(&png)).cloned() else {
                continue;
            };
            let scene = self.scene(slot);
            if let Some(piece) = scene.image(full, shown, &cell)
                && let Some(slot) = scene.pieces.get_mut(at)
            {
                *slot = piece;
            }
        }
        // Placeholders of texts and pictures that drew nothing stay empty
        // rects.
        Ok(())
    }

    fn placed_key(&self, index: usize) -> Option<TextKey> {
        self.cells.placed.get(index).cloned()
    }
}

/// A [`Painter`] onto a scene: the selection box's rects and polylines,
/// outlined as the canvas strokes them.
struct ScenePainter<'a>(&'a mut MarkScene);

impl Painter for ScenePainter<'_> {
    fn draw_rect(&mut self, x: f32, y: f32, w: f32, h: f32, paint: &Paint) {
        if let Some(rect) = tiny_skia::Rect::from_xywh(x, y, w, h) {
            self.0
                .paint_path(&tiny_skia::PathBuilder::from_rect(rect), paint);
        }
    }

    fn draw_polyline(&mut self, points: &[(f32, f32)], paint: &Paint) {
        if let Some(path) = polyline(points) {
            self.0.paint_path(&path, paint);
        }
    }
}

/// The path through `points` as the canvas's `draw_polyline` builds it: a
/// non-finite point starts a new subpath.
fn polyline(points: &[(f32, f32)]) -> Option<tiny_skia::Path> {
    let mut pb = tiny_skia::PathBuilder::new();
    let mut pen = false;
    for &(x, y) in points {
        if !x.is_finite() || !y.is_finite() {
            pen = false;
            continue;
        }
        if pen {
            pb.line_to(x, y);
        } else {
            pb.move_to(x, y);
            pen = true;
        }
    }
    pb.finish()
}

impl Sink for MarkSink<'_> {
    fn text(&mut self, slot: Slot, text: &PlacedText<'_>) {
        if self.cells.error.is_some() {
            return;
        }
        let (cell, key) = self.cells.lookup(text, &self.settings);
        if cell.is_none() {
            self.cells.missing = true;
        }
        let index = self.cells.placed.len();
        self.cells.placed.push(key);
        let baseline = self.point([text.origin.0, text.origin.1]);
        // A placeholder piece holds the text's place in drawing order.
        let scene = self.scene(slot);
        let at = scene.pieces.len();
        scene.pieces.push(Piece {
            rect: [0.0; 4],
            color: [0.0; 4],
            data: [KIND_SOLID, 0, 0, 0],
        });
        self.texts.push((slot, at, [baseline.0, baseline.1], index));
    }

    /// A picture (#830): a piece the shader samples from the picture's
    /// chain in the atlas; the atlas is built anew when it lacks the
    /// picture, which is decoded then.
    #[cfg(feature = "annotation-image")]
    fn image(&mut self, slot: Slot, rect: RectF, clip: RectF, png: &Arc<[u8]>) {
        let r = crate::decoration_render::output_rect(self.origin, self.scale, rect);
        let c = crate::decoration_render::output_rect(self.origin, self.scale, clip);
        let full = [r.x, r.y, r.x + r.width, r.y + r.height];
        let shown = [
            full[0].max(c.x),
            full[1].max(c.y),
            full[2].min(c.x + c.width),
            full[3].min(c.y + c.height),
        ];
        if !(shown[2] > shown[0] && shown[3] > shown[1]) {
            return;
        }
        if !self.cells.images.iter().any(|cell| cell.holds(png)) {
            self.cells.missing = true;
        }
        let index = self.cells.placed_images.len();
        self.cells.placed_images.push(Arc::downgrade(png));
        // A placeholder piece holds the picture's place in drawing order.
        let scene = self.scene(slot);
        let at = scene.pieces.len();
        scene.pieces.push(Piece {
            rect: [0.0; 4],
            color: [0.0; 4],
            data: [KIND_SOLID, 0, 0, 0],
        });
        self.images.push((slot, at, full, shown, index));
    }

    fn stroke(&mut self, slot: Slot, a: [f32; 2], b: [f32; 2], style: &StrokeStyle<'_>) {
        if style.color.a <= 0.0 {
            return;
        }
        let paint = self.stroke_paint(&style.color, style.width, style.dash);
        let (p0, p1) = (self.point(a), self.point(b));
        let mut pb = tiny_skia::PathBuilder::new();
        pb.move_to(p0.0, p0.1);
        pb.line_to(p1.0, p1.1);
        if let Some(path) = pb.finish() {
            self.scene(slot).stroke_path(&path, &paint);
        }
    }

    fn rect(&mut self, slot: Slot, rect: RectF, fill: Option<Color>, border: Option<Border<'_>>) {
        let r = crate::decoration_render::output_rect(self.origin, self.scale, rect);
        let border = border.map(|b| self.stroke_paint(&b.color, b.width, &[]));
        let Some(rect) = tiny_skia::Rect::from_xywh(r.x, r.y, r.width, r.height) else {
            return;
        };
        let path = tiny_skia::PathBuilder::from_rect(rect);
        let scene = self.scene(slot);
        if let Some(fill) = fill.filter(|c| c.a > 0.0) {
            scene.paint_path(&path, &Paint::fill(&fill));
        }
        if let Some(paint) = border {
            scene.paint_path(&path, &paint);
        }
    }

    fn triangle(&mut self, slot: Slot, points: [[f32; 2]; 3], color: Color) {
        if color.a <= 0.0 {
            return;
        }
        let pts = points.map(|p| self.point(p));
        if let Some(path) = closed_polygon(&pts) {
            self.scene(slot).paint_path(&path, &Paint::fill(&color));
        }
    }

    fn path(&mut self, slot: Slot, segments: &[PathSegment], style: &StrokeStyle<'_>) {
        if style.color.a <= 0.0 {
            return;
        }
        let paint = self.stroke_paint(&style.color, style.width, style.dash);
        let mut pb = tiny_skia::PathBuilder::new();
        for segment in segments {
            match *segment {
                PathSegment::Move(p) => {
                    let p = self.point([p.0, p.1]);
                    pb.move_to(p.0, p.1);
                }
                PathSegment::Line(p) => {
                    let p = self.point([p.0, p.1]);
                    pb.line_to(p.0, p.1);
                }
                PathSegment::Cubic(c1, c2, p) => {
                    let (c1, c2, p) = (
                        self.point([c1.0, c1.1]),
                        self.point([c2.0, c2.1]),
                        self.point([p.0, p.1]),
                    );
                    pb.cubic_to(c1.0, c1.1, c2.0, c2.1, p.0, p.1);
                }
                PathSegment::Close => pb.close(),
            }
        }
        if let Some(path) = pb.finish() {
            self.scene(slot).stroke_path(&path, &paint);
        }
    }

    fn polygon(
        &mut self,
        slot: Slot,
        points: &[[f32; 2]],
        fill: Option<Color>,
        border: Option<&StrokeStyle<'_>>,
    ) {
        if points.len() < 2 {
            return;
        }
        let border = border
            .filter(|b| b.color.a > 0.0 && b.width > 0.0)
            .map(|b| self.stroke_paint(&b.color, b.width, b.dash));
        let (origin, scale) = (self.origin, self.scale);
        let map = |p: &[f32; 2]| crate::decoration_render::output_point(origin, scale, *p);
        let scene = self.scene(slot);
        if let Some(fill) = fill.filter(|c| c.a > 0.0)
            && points.len() >= 3
            && points.iter().all(|p| p[0].is_finite() && p[1].is_finite())
        {
            let mut pb = tiny_skia::PathBuilder::new();
            let first = map(&points[0]);
            pb.move_to(first.0, first.1);
            for p in &points[1..] {
                let p = map(p);
                pb.line_to(p.0, p.1);
            }
            pb.close();
            if let Some(path) = pb.finish() {
                scene.paint_path(&path, &Paint::fill(&fill));
            }
        }
        if let Some(paint) = border {
            // One closed path, the first corner joined as the others are
            // (#923); a non-finite point breaks it into open runs back to
            // the first point, as the canvas draws it.
            let finite = points.iter().all(|p| p[0].is_finite() && p[1].is_finite());
            let mut pb = tiny_skia::PathBuilder::new();
            let mut pen = false;
            let back = if finite { None } else { points.first() };
            for p in points.iter().chain(back) {
                let p = map(p);
                if !p.0.is_finite() || !p.1.is_finite() {
                    pen = false;
                    continue;
                }
                if pen {
                    pb.line_to(p.0, p.1);
                } else {
                    pb.move_to(p.0, p.1);
                    pen = true;
                }
            }
            if finite {
                pb.close();
            }
            if let Some(path) = pb.finish() {
                scene.paint_path(&path, &paint);
            }
        }
    }

    fn ramp(&mut self, _slot: Slot, _rect: RectF, _bar: &ColorBarOptions) {
        // The annotation layer places no colour bar.
    }
}

/// The closed polygon through `points`, as the canvas's `fill_polygon`
/// builds it.
fn closed_polygon(points: &[(f32, f32)]) -> Option<tiny_skia::Path> {
    if points.len() < 3 || points.iter().any(|(x, y)| !x.is_finite() || !y.is_finite()) {
        return None;
    }
    let mut pb = tiny_skia::PathBuilder::new();
    pb.move_to(points[0].0, points[0].1);
    for &(x, y) in &points[1..] {
        pb.line_to(x, y);
    }
    pb.close();
    pb.finish()
}

/// The marks' bind group layout and the atlas a layer without text binds:
/// one per renderer (and per radial or map annotation cache).
pub(crate) struct MarkBindings {
    pub(crate) layout: wgpu::BindGroupLayout,
    empty_atlas: wgpu::TextureView,
    _empty: TrackedTexture,
}

impl MarkBindings {
    pub(crate) fn new(device: &wgpu::Device, ledger: &Arc<GpuLedger>) -> Self {
        let storage = |binding, visibility| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let layout = crate::gpu_compile::bind_group_layout(
            device,
            &wgpu::BindGroupLayoutDescriptor {
                label: Some("figgy annotation marks"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::VERTEX,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                    storage(1, wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT),
                    storage(2, wgpu::ShaderStages::FRAGMENT),
                    storage(3, wgpu::ShaderStages::FRAGMENT),
                    wgpu::BindGroupLayoutEntry {
                        binding: 4,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: false },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                ],
            },
        );
        // gpu-alloc: Lut
        let empty = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("figgy annotation empty atlas"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let empty_atlas = empty.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            layout,
            empty_atlas,
            _empty: TrackedTexture::new(ledger, GpuResourceKind::Lut, empty),
        }
    }
}

/// The marks pipeline for a target of `format` at `sample_count`, created
/// by the first frame that draws an annotation on it.
pub(crate) fn create_mark_pipeline(
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    bindings: &MarkBindings,
    format: wgpu::TextureFormat,
    sample_count: u32,
) -> wgpu::RenderPipeline {
    let shader = crate::gpu_compile::shader_module(
        device,
        wgpu::ShaderModuleDescriptor {
            label: Some("figgy annotation marks"),
            source: wgpu::ShaderSource::Wgsl(ANNOTATION_MARKS_SHADER.source().into()),
        },
    );
    let layout = crate::data_render::RenderPipelineSpec::layout(
        device,
        "figgy annotation marks pipeline layout",
        &[Some(&bindings.layout)],
    );
    crate::data_render::RenderPipelineSpec {
        label: "figgy annotation marks pipeline",
        layout: &layout,
        shader: &shader,
        entries: ("vs_mark", "fs_mark"),
        buffers: &[],
        topology: wgpu::PrimitiveTopology::TriangleList,
        depth_stencil: None,
        multisample: crate::data_render::multisample_state(sample_count),
        target: crate::data_render::blended_target(
            format,
            wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
        ),
    }
    .create(device, cache)
}

/// A view's annotation marks: both slots' scenes (kept to reuse their
/// capacity), the text cells and the GPU layers drawn from them.
#[derive(Default)]
pub(crate) struct LayerMarks {
    pub(crate) below: MarkScene,
    pub(crate) above: MarkScene,
    pub(crate) cells: TextCells,
    pub(crate) underlay: Option<MarkLayer>,
    pub(crate) overlay: Option<MarkLayer>,
}

/// The GPU a placement writes its marks with.
#[derive(Clone, Copy)]
pub(crate) struct MarkGpu<'a> {
    pub(crate) device: &'a wgpu::Device,
    pub(crate) queue: &'a wgpu::Queue,
    pub(crate) ledger: &'a Arc<GpuLedger>,
    pub(crate) bindings: &'a MarkBindings,
    pub(crate) max_texture_dimension: u32,
}

impl LayerMarks {
    /// Write both scenes to the GPU, reusing the layers' buffers where
    /// they are large enough (`reuse`) or into new ones.
    pub(crate) fn upload(&mut self, gpu: MarkGpu<'_>, reuse: bool) -> crate::Result<()> {
        let atlas = self.cells.atlas.clone();
        let take = |layer: &mut Option<MarkLayer>| if reuse { layer.take() } else { None };
        let underlay = take(&mut self.underlay);
        self.underlay = MarkLayer::write(underlay, gpu, &self.below, atlas.as_ref())?;
        let overlay = take(&mut self.overlay);
        self.overlay = MarkLayer::write(overlay, gpu, &self.above, atlas.as_ref())?;
        Ok(())
    }

    /// Whether either slot draws a mark.
    pub(crate) fn draws_any(&self) -> bool {
        self.underlay.is_some() || self.overlay.is_some()
    }

    /// The two slots' draws, `None` where a slot draws nothing.
    pub(crate) fn draws(&self) -> (Option<MarkDraw>, Option<MarkDraw>) {
        (
            self.underlay.as_ref().map(MarkLayer::draw_ref),
            self.overlay.as_ref().map(MarkLayer::draw_ref),
        )
    }

    /// The GPU bytes both layers hold.
    pub(crate) fn charges(&self) -> Vec<crate::gpu_memory::SharedCharge> {
        self.underlay
            .iter()
            .chain(self.overlay.iter())
            .flat_map(MarkLayer::charges)
            .collect()
    }
}

/// One slot's marks on the GPU: the pieces, edges and rows buffers and the
/// bind group over them and the atlas.
pub(crate) struct MarkLayer {
    pieces: TrackedBuffer,
    edges: TrackedBuffer,
    rows: TrackedBuffer,
    uniform: TrackedBuffer,
    bind_group: wgpu::BindGroup,
    count: u32,
    /// Keeps the atlas the bind group reads alive.
    _atlas: Option<Arc<TextAtlas>>,
}

/// The bytes of `items`, at least one element long: a binding is never
/// empty.
fn padded<T: bytemuck::Pod + Default>(items: &[T]) -> std::borrow::Cow<'_, [u8]> {
    if items.is_empty() {
        std::borrow::Cow::Owned(bytemuck::bytes_of(&T::default()).to_vec())
    } else {
        std::borrow::Cow::Borrowed(bytemuck::cast_slice(items))
    }
}

impl Default for Piece {
    fn default() -> Self {
        bytemuck::Zeroable::zeroed()
    }
}

impl MarkLayer {
    /// Upload `scene` into `previous`'s buffers where they are large enough
    /// (`previous` is then updated in place), or into new ones. `None` for
    /// a scene that draws nothing.
    pub(crate) fn write(
        previous: Option<MarkLayer>,
        gpu: MarkGpu<'_>,
        scene: &MarkScene,
        atlas: Option<&Arc<TextAtlas>>,
    ) -> crate::Result<Option<MarkLayer>> {
        let (device, queue, ledger) = (gpu.device, gpu.queue, gpu.ledger);
        if scene.is_empty() {
            return Ok(None);
        }
        let pieces = padded(&scene.pieces);
        let edges = padded(&scene.edges);
        let rows = padded(&scene.rows);
        let uniform: [f32; 4] = [scene.size.0 as f32, scene.size.1 as f32, 0.0, 0.0];
        let uniform = bytemuck::bytes_of(&uniform);
        let fits = |buffer: &TrackedBuffer, bytes: &[u8]| buffer.size() >= bytes.len() as u64;
        let same_atlas = |layer: &MarkLayer| match (&layer._atlas, atlas) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if let Some(mut layer) = previous
            && fits(&layer.pieces, &pieces)
            && fits(&layer.edges, &edges)
            && fits(&layer.rows, &rows)
            && same_atlas(&layer)
        {
            queue.write_buffer(&layer.pieces, 0, &pieces);
            queue.write_buffer(&layer.edges, 0, &edges);
            queue.write_buffer(&layer.rows, 0, &rows);
            queue.write_buffer(&layer.uniform, 0, uniform);
            layer.count = scene.pieces.len() as u32;
            return Ok(Some(layer));
        }
        let buffer = |label: &str, bytes: &[u8], usage: wgpu::BufferUsages| {
            // Room to grow: a pan that adds a tile or two reuses the buffer.
            let size = (bytes.len() as u64).next_power_of_two().max(64);
            // gpu-alloc: Uniform
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&buffer, 0, bytes);
            TrackedBuffer::new(ledger, GpuResourceKind::Uniform, buffer)
        };
        let storage = wgpu::BufferUsages::STORAGE;
        let pieces = buffer("figgy annotation pieces", &pieces, storage);
        let edges = buffer("figgy annotation edges", &edges, storage);
        let rows = buffer("figgy annotation rows", &rows, storage);
        let uniform = buffer(
            "figgy annotation layer",
            uniform,
            wgpu::BufferUsages::UNIFORM,
        );
        let atlas_view = atlas.map_or(&gpu.bindings.empty_atlas, |a| &a.view);
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("figgy annotation marks"),
            layout: &gpu.bindings.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: pieces.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: edges.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: rows.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(atlas_view),
                },
            ],
        });
        Ok(Some(MarkLayer {
            pieces,
            edges,
            rows,
            uniform,
            bind_group,
            count: scene.pieces.len() as u32,
            _atlas: atlas.cloned(),
        }))
    }

    /// What a frame draws of this layer: the bind group and piece count.
    /// Record the layer with `pipeline`, as [`MarkDraw::record`].
    pub(crate) fn record(&self, pass: &mut wgpu::RenderPass<'_>, pipeline: &wgpu::RenderPipeline) {
        if self.count == 0 {
            return;
        }
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.draw(0..6, 0..self.count);
    }

    pub(crate) fn draw_ref(&self) -> MarkDraw {
        MarkDraw {
            bind_group: self.bind_group.clone(),
            count: self.count,
        }
    }

    /// The GPU bytes the layer holds, its atlas included.
    pub(crate) fn charges(&self) -> Vec<crate::gpu_memory::SharedCharge> {
        let mut charges = vec![
            self.pieces.shared_charge(),
            self.edges.shared_charge(),
            self.rows.shared_charge(),
            self.uniform.shared_charge(),
        ];
        charges.extend(self._atlas.as_ref().map(|a| a._texture.shared_charge()));
        charges
    }
}

/// A frame's handle on one slot's marks: drawn with the marks pipeline in
/// the layer's viewport.
#[derive(Clone, Debug)]
pub(crate) struct MarkDraw {
    bind_group: wgpu::BindGroup,
    count: u32,
}

impl MarkDraw {
    /// Record the marks with `pipeline`; the caller has set the viewport to
    /// the layer and its scissor.
    pub(crate) fn record(&self, pass: &mut wgpu::RenderPass<'_>, pipeline: &wgpu::RenderPipeline) {
        if self.count == 0 {
            return;
        }
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.draw(0..6, 0..self.count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The coverage the shader computes for one pixel, from the scene: a
    /// test twin of `fs_mark`.
    fn coverage(scene: &MarkScene, x: u32, y: u32) -> [f32; 4] {
        let mut out = [0.0f32; 4];
        let px = [x as f32, y as f32];
        for p in &scene.pieces {
            if px[0] < p.rect[0] || px[0] >= p.rect[2] || px[1] < p.rect[1] || px[1] >= p.rect[3] {
                continue;
            }
            let color = match p.data[0] {
                KIND_SOLID => p.color,
                KIND_COVERAGE => {
                    let row = (px[1] - p.rect[1]) as usize;
                    let mut w = scene.rows[p.data[3] as usize + row];
                    for k in p.data[1]..p.data[1] + p.data[2] {
                        w += edge_cover(scene.edges[k as usize], px);
                    }
                    let c = w.abs().min(1.0);
                    p.color.map(|v| v * c)
                }
                _ => continue,
            };
            let keep = 1.0 - color[3];
            for i in 0..4 {
                out[i] = color[i] + out[i] * keep;
            }
        }
        out
    }

    fn edge_cover(e: [f32; 4], px: [f32; 2]) -> f32 {
        let [x0, y0, x1, y1] = e;
        let lo = y0.min(y1).max(px[1]);
        let hi = y0.max(y1).min(px[1] + 1.0);
        if !(hi > lo) {
            return 0.0;
        }
        let span = y1 - y0;
        let mix = |t: f32| x0 + (x1 - x0) * t;
        let xa = mix((lo - y0) / span);
        let xb = mix((hi - y0) / span);
        let a = px[0] + 1.0 - xa;
        let b = px[0] + 1.0 - xb;
        let (near, far) = (a.min(b), a.max(b));
        let f = |u: f32| {
            if u <= 0.0 {
                0.0
            } else if u < 1.0 {
                0.5 * u * u
            } else {
                u - 0.5
            }
        };
        let right = if near >= 1.0 {
            1.0
        } else if far <= 0.0 {
            0.0
        } else if far - near < 1e-4 {
            (0.5 * (a + b)).clamp(0.0, 1.0)
        } else {
            (f(far) - f(near)) / (far - near)
        };
        let dir = if span > 0.0 { 1.0 } else { -1.0 };
        dir * (hi - lo) * right
    }

    fn alpha_image(scene: &MarkScene) -> Vec<f32> {
        let (w, h) = scene.size;
        let mut out = Vec::new();
        for y in 0..h {
            for x in 0..w {
                out.push(coverage(scene, x, y)[3]);
            }
        }
        out
    }

    fn canvas_alpha(w: u32, h: u32, draw: impl FnOnce(&mut Canvas)) -> Vec<f32> {
        let mut canvas = Canvas::new(w, h).unwrap();
        draw(&mut canvas);
        canvas
            .into_rgba()
            .chunks(4)
            .map(|p| p[3] as f32 / 255.0)
            .collect()
    }

    fn compare(a: &[f32], b: &[f32]) -> (f32, f32) {
        let mut sum = 0.0;
        let mut max = 0.0f32;
        for (x, y) in a.iter().zip(b) {
            let d = (x - y).abs();
            sum += d;
            max = max.max(d);
        }
        (sum / a.len() as f32, max)
    }

    #[test]
    fn a_filled_polygon_covers_what_the_canvas_fills() {
        let pts = [(3.3, 2.7), (70.2, 9.9), (40.5, 61.1), (12.0, 40.0)];
        let mut scene = MarkScene::default();
        scene.clear((80, 70));
        scene.fill_path(&closed_polygon(&pts).unwrap(), tiny_skia::Color::BLACK);
        let gpu = alpha_image(&scene);
        let cpu = canvas_alpha(80, 70, |c| {
            c.fill_polygon(&pts, &Paint::fill(&Color::BLACK))
        });
        let (mean, max) = compare(&gpu, &cpu);
        assert!(mean < 0.01 && max < 0.2, "mean {mean} max {max}");
        // Whole tiles inside the polygon are solid runs.
        assert!(scene.pieces.iter().any(|p| p.data[0] == KIND_SOLID));
    }

    #[test]
    fn a_dashed_stroke_outlines_what_the_canvas_strokes() {
        let paint = Paint::stroke(&Color::BLACK, 3.0).with_dash(&[6.0, 4.0]);
        let pts = [(5.0, 5.0), (90.0, 30.0), (20.0, 60.0), (5.0, 5.0)];
        let mut scene = MarkScene::default();
        scene.clear((100, 70));
        scene.stroke_path(&polyline(&pts).unwrap(), &paint);
        let gpu = alpha_image(&scene);
        let cpu = canvas_alpha(100, 70, |c| c.draw_polyline(&pts, &paint));
        let (mean, max) = compare(&gpu, &cpu);
        assert!(mean < 0.01 && max < 0.35, "mean {mean} max {max}");
    }

    #[test]
    fn outlines_past_the_layer_edges_still_wind_the_pixels_inside() {
        // A rect from far left of the layer to far right, cut to it.
        let mut scene = MarkScene::default();
        scene.clear((40, 40));
        let rect = tiny_skia::Rect::from_xywh(-500.0, 10.0, 2000.0, 20.0).unwrap();
        scene.fill_path(
            &tiny_skia::PathBuilder::from_rect(rect),
            tiny_skia::Color::BLACK,
        );
        for y in 0..40 {
            for x in 0..40 {
                let a = coverage(&scene, x, y)[3];
                let want = if (10..30).contains(&y) { 1.0 } else { 0.0 };
                assert!((a - want).abs() < 1e-4, "({x}, {y}): {a}");
            }
        }
    }

    #[test]
    fn a_hairline_is_one_pixel_wide() {
        let paint = Paint::stroke(&Color::BLACK, 0.5);
        let mut scene = MarkScene::default();
        scene.clear((30, 30));
        scene.stroke_path(&polyline(&[(2.0, 10.5), (28.0, 10.5)]).unwrap(), &paint);
        let gpu = alpha_image(&scene);
        let cpu = canvas_alpha(30, 30, |c| {
            c.draw_polyline(&[(2.0, 10.5), (28.0, 10.5)], &paint)
        });
        let (mean, max) = compare(&gpu, &cpu);
        assert!(mean < 0.01 && max < 0.2, "mean {mean} max {max}");
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "annotation_marks_gpu_tests.rs"]
mod gpu_tests;

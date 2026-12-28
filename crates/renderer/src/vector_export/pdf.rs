//! The PDF writer: a single-page PDF 1.4 file written by hand, its streams
//! deflated by `flate2`.
//!
//! The page's MediaBox is the logical size in points; its content stream
//! starts with the transform from the export's physical pixels (y down) to
//! the page, so every operator after it works in pixels like the SVG.
//! Paths are written with their colour and alpha set first (alpha through
//! one ExtGState per alpha byte the page uses); a text block is a saved
//! graphics state translated to its origin and rotated about its centre,
//! each glyph's outline inline at its pen; an image is an RGB XObject with
//! a DeviceGray soft mask, both deflated with PNG predictors chosen per row; a
//! clip is a saved state with a rectangle clip. A picked mark's emphasis
//! pass (#752) is a transparency group, a form XObject drawn inside the
//! region's clip, so the clip's antialiased edge applies to the pass's
//! picture once, as SVG clips a group, instead of to each path in it.
//!
//! Images are written as objects while the page is drawn; the content
//! stream, the page, its parents, the cross-reference table and the
//! trailer follow when the page is finished. Every stream's length is an
//! indirect object written after the stream, so each stream is deflated
//! straight into the file.

use std::io::Write as _;
use std::ops::Range;

use flate2::Compression;
use flate2::write::ZlibEncoder;
use swash::FontRef;

use super::svg::channel;
use super::{Emphases, Emphasis, FillTile, PathPaint, VectorOut, segment_is_finite};
use crate::color::Color;
use crate::error::{FiggyError, Result};
use crate::layout::{Rect, RectF};
use crate::renderer::RasterImage;
use crate::sketch::PathSegment;

/// `write!` into a `Vec<u8>`, which accepts every write: `Vec<u8>`'s
/// `io::Write` never fails, and every argument written here is a
/// number or a string, whose `Display` cannot fail. There is no error to
/// report, so none is returned.
pub(super) fn put(out: &mut Vec<u8>, args: std::fmt::Arguments<'_>) {
    if std::io::Write::write_fmt(out, args).is_err() {
        // Unreachable, as above: nothing is lost.
    }
}

/// Write `v` with at most three decimals, trailing zeros dropped.
pub(super) fn push_num(out: &mut Vec<u8>, v: f32) {
    let start = out.len();
    put(out, format_args!("{v:.3}"));
    if out[start..].contains(&b'.') {
        while out.last() == Some(&b'0') {
            out.pop();
        }
        if out.last() == Some(&b'.') {
            out.pop();
        }
    }
    if &out[start..] == b"-0" {
        out.truncate(start);
        out.push(b'0');
    }
}

/// `v` as [`push_num`] writes it: rounded to 0.001.
fn round_written(v: f32) -> f32 {
    (f64::from(v) * 1000.0).round() as f32 / 1000.0
}

fn push_nums(out: &mut Vec<u8>, values: &[f32]) {
    for v in values {
        push_num(out, *v);
        out.push(b' ');
    }
}

fn write_failed(what: &str, e: std::io::Error) -> FiggyError {
    FiggyError::RasterWrapFailed {
        reason: format!("pdf {what}: {e}"),
    }
}

/// How deep text blocks, clips and glyphs nest their saved states.
const MAX_DEPTH: usize = 16;

/// The PDF writer. [`Self::finish`] returns the file.
pub(crate) struct PdfOut {
    /// The file: the header and the image objects as they are written.
    out: Vec<u8>,
    /// The page's content stream, deflated into the file when finished.
    content: Vec<u8>,
    /// The file offset of every object, in object number order.
    offsets: Vec<u32>,
    /// The alpha bytes the page paints with: one ExtGState each.
    alphas: [bool; 256],
    /// The alpha of the current graphics state and of each saved one.
    alpha: [u8; MAX_DEPTH],
    depth: usize,
    images: u32,
    /// Each image's object number, by its name's index (`/Im1` first),
    /// and each form's (`/Fm1` first).
    image_objects: Vec<u32>,
    form_objects: Vec<u32>,
    /// The open transparency group: where its content starts, the alpha
    /// bytes, the first image it paints with and its first fill pattern.
    group: Option<(usize, [bool; 256], u32, u32)>,
    /// Each fill pattern's (#790) object number, by its name's index
    /// (`/P1` first), and its tile's key with whether it was written for a
    /// group (whose space is the page's pixels) or the page.
    pattern_objects: Vec<u32>,
    pattern_keys: Vec<([u32; 9], bool)>,
    /// The page's size in physical pixels: a form's bounding box.
    size: (u32, u32),
    /// Whether a form could not be written (the file passed 4 GiB):
    /// [`Self::finish`] reports it.
    failed: bool,
    /// The content offset of the path being written and whether it is
    /// still valid, whether it is a fill and whether it is a round stroke
    /// (in a graphics state of its own).
    path: Option<(usize, bool, bool, bool)>,
    page: super::Page,
    /// The emphasis paths are written under (#752).
    emphasis: Option<Emphasis>,
    /// Every emphasis region by its clip's content bytes, the last clip
    /// path's bytes, and whether the current pass has a graphics state of
    /// its own.
    emphases: Emphases<Range<usize>>,
    last_clip: Range<usize>,
    pass_saved: bool,
    /// The current emphasis pass.
    pass: usize,
    /// The faces text is written with (#793, `VectorText::Text`); `None`
    /// when glyphs are written as outlines.
    #[cfg(feature = "vector-text")]
    fonts: Option<super::text_fonts::TextFonts>,
}

impl PdfOut {
    /// A page of `size` physical pixels shown on `page`, in points.
    pub(crate) fn new(size: (u32, u32), page: super::Page) -> Self {
        let mut out = Vec::with_capacity(64 * 1024);
        out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
        let mut content = Vec::with_capacity(64 * 1024);
        // Pixels, y down, onto the page's drawing rectangle, y up;
        // tiny-skia's miter limit.
        let [sx, sy] = page.pixel_scale(size);
        let [cx, cy, _, _] = page.content;
        push_nums(&mut content, &[sx, 0.0, 0.0, -sy, cx, page.size[1] - cy]);
        content.extend_from_slice(b"cm\n4 M\n");
        Self {
            out,
            content,
            offsets: Vec::new(),
            alphas: [false; 256],
            alpha: [255; MAX_DEPTH],
            depth: 0,
            images: 0,
            image_objects: Vec::new(),
            form_objects: Vec::new(),
            group: None,
            pattern_objects: Vec::new(),
            pattern_keys: Vec::new(),
            size,
            failed: false,
            path: None,
            emphasis: None,
            emphases: Emphases::new(),
            last_clip: 0..0,
            pass_saved: false,
            pass: 0,
            page,
            #[cfg(feature = "vector-text")]
            fonts: None,
        }
    }

    /// Write glyphs that carry their character as text in embedded font
    /// subsets (#793) from now on.
    #[cfg(feature = "vector-text")]
    pub(crate) fn with_text(mut self) -> Self {
        self.fonts = Some(super::text_fonts::TextFonts::pdf());
        self
    }

    /// Write glyph `glyph` of `font` as the text `ch` at `pen` (the text
    /// block's space, y down), in the export's text mode. Returns whether
    /// it was handled: `false` writes the outline instead (outlines mode,
    /// or inside an emphasis form, whose resources carry no fonts).
    #[cfg(feature = "vector-text")]
    #[allow(clippy::too_many_arguments)]
    fn text_glyph(
        &mut self,
        font: FontRef<'static>,
        glyph: u16,
        ch: char,
        size: f32,
        pen: [f32; 2],
        color: Color,
        outline: Option<(Color, f32)>,
    ) -> bool {
        if self.group.is_some() {
            return false;
        }
        let Some(fonts) = self.fonts.as_mut() else {
            return false;
        };
        let (k, cid) = match fonts.glyph(font, glyph, ch) {
            super::text_fonts::TextGlyph::Text { face, cid } => (face, cid),
            super::text_fonts::TextGlyph::Outline => return false,
            // A face that may not be embedded fails the export at finish.
            super::text_fonts::TextGlyph::Refused => return true,
        };
        self.save();
        put(&mut self.content, format_args!("BT /F{k} "));
        push_nums(&mut self.content, &[size]);
        self.content.extend_from_slice(
            b"Tf
",
        );
        // Text space y up onto the block's y down, at the pen.
        let matrix = [1.0, 0.0, 0.0, -1.0, pen[0], pen[1]];
        if let Some((stroke, width)) = outline.filter(|(_, w)| w.is_finite() && *w > 0.0) {
            // The outline (#357) stroked first, under the fill.
            self.set_alpha(stroke.a);
            self.color(stroke, b"RG");
            push_nums(&mut self.content, &[width]);
            self.content.extend_from_slice(
                b"w 1 j 1 Tr
",
            );
            push_nums(&mut self.content, &matrix);
            put(
                &mut self.content,
                format_args!(
                    "Tm <{cid:04X}> Tj 0 Tr
"
                ),
            );
        }
        self.set_alpha(color.a);
        self.color(color, b"rg");
        push_nums(&mut self.content, &matrix);
        put(
            &mut self.content,
            format_args!(
                "Tm <{cid:04X}> Tj ET
"
            ),
        );
        self.restore();
        true
    }

    /// Start object `number` (the next one): record its offset.
    pub(super) fn begin_object(&mut self, number: u32) -> Result<()> {
        if number as usize != self.offsets.len() + 1 {
            return Err(FiggyError::internal(
                "pdf objects are written in number order",
            ));
        }
        let offset = u32::try_from(self.out.len()).map_err(|_| FiggyError::RasterWrapFailed {
            reason: "pdf output exceeds 4 GiB".into(),
        })?;
        self.offsets.push(offset);
        put(&mut self.out, format_args!("{number} 0 obj\n"));
        Ok(())
    }

    /// Write stream object `number` with dictionary entries `dict`, its
    /// data deflated from `fill`, and its length as object `number + 1`.
    pub(super) fn stream_object(
        &mut self,
        number: u32,
        dict: impl FnOnce(&mut Vec<u8>),
        fill: impl FnOnce(&mut ZlibEncoder<&mut Vec<u8>>) -> std::io::Result<()>,
    ) -> Result<()> {
        self.begin_object(number)?;
        self.out.extend_from_slice(b"<<");
        dict(&mut self.out);
        put(
            &mut self.out,
            format_args!(
                " /Filter /FlateDecode /Length {} 0 R >>\nstream\n",
                number + 1
            ),
        );
        let start = self.out.len();
        let mut encoder = ZlibEncoder::new(&mut self.out, Compression::best());
        fill(&mut encoder).map_err(|e| write_failed("deflate", e))?;
        encoder.finish().map_err(|e| write_failed("deflate", e))?;
        let length = self.out.len() - start;
        self.out.extend_from_slice(b"\nendstream\nendobj\n");
        self.begin_object(number + 1)?;
        put(&mut self.out, format_args!("{length}\nendobj\n"));
        Ok(())
    }

    /// Set the alpha of the current graphics state to `a` (both the fill and
    /// the stroke alpha).
    fn set_alpha(&mut self, a: f32) {
        let byte = channel(a);
        if self.alpha[self.depth] == byte {
            return;
        }
        self.alpha[self.depth] = byte;
        self.alphas[byte as usize] = true;
        if let Some((_, alphas, _, _)) = self.group.as_mut() {
            alphas[byte as usize] = true;
        }
        put(&mut self.content, format_args!("/A{byte} gs\n"));
    }

    fn save(&mut self) {
        self.content.extend_from_slice(b"q\n");
        if self.depth + 1 < MAX_DEPTH {
            self.alpha[self.depth + 1] = self.alpha[self.depth];
        }
        self.depth = (self.depth + 1).min(MAX_DEPTH - 1);
    }

    fn restore(&mut self) {
        self.content.extend_from_slice(b"Q\n");
        self.depth = self.depth.saturating_sub(1);
    }

    fn color(&mut self, c: Color, op: &[u8]) {
        push_nums(
            &mut self.content,
            &[
                channel(c.r) as f32 / 255.0,
                channel(c.g) as f32 / 255.0,
                channel(c.b) as f32 / 255.0,
            ],
        );
        self.content.extend_from_slice(op);
        self.content.push(b'\n');
    }

    fn push_segment(&mut self, segment: PathSegment) {
        push_path_segment(&mut self.content, segment);
    }
}

/// Write `segment` as its path operator.
fn push_path_segment(content: &mut Vec<u8>, segment: PathSegment) {
    match segment {
        PathSegment::Move(p) => {
            push_nums(content, &[p.0, p.1]);
            content.extend_from_slice(b"m\n");
        }
        PathSegment::Line(p) => {
            push_nums(content, &[p.0, p.1]);
            content.extend_from_slice(b"l\n");
        }
        PathSegment::Cubic(c1, c2, p) => {
            push_nums(content, &[c1.0, c1.1, c2.0, c2.1, p.0, p.1]);
            content.extend_from_slice(b"c\n");
        }
        PathSegment::Close => content.extend_from_slice(b"h\n"),
    }
}

impl PdfOut {
    /// Write `bytes` into the file as they are: an object's body after
    /// [`Self::begin_object`].
    #[cfg(feature = "vector-text")]
    pub(super) fn next_object(&self) -> u32 {
        self.offsets.len() as u32 + 1
    }

    #[cfg(feature = "vector-text")]
    pub(super) fn raw(&mut self, bytes: &[u8]) {
        self.out.extend_from_slice(bytes);
    }

    /// The finished file: the content stream, the page and its parents,
    /// the cross-reference table and the trailer.
    pub(crate) fn finish(mut self) -> Result<Vec<u8>> {
        if self.failed {
            return Err(FiggyError::RasterWrapFailed {
                reason: "pdf output exceeds 4 GiB".into(),
            });
        }
        #[cfg(feature = "vector-text")]
        let fonts = match self.fonts.take() {
            Some(mut fonts) => {
                if let Some(e) = fonts.take_error() {
                    return Err(e);
                }
                fonts.write(&mut self)?
            }
            None => Vec::new(),
        };
        #[cfg(not(feature = "vector-text"))]
        let fonts: Vec<u32> = Vec::new();
        let content = self.offsets.len() as u32 + 1;
        let (page, pages, catalog) = (content + 2, content + 3, content + 4);
        let stream = std::mem::take(&mut self.content);
        self.stream_object(content, |_| {}, |encoder| encoder.write_all(&stream))?;
        drop(stream);

        self.begin_object(page)?;
        put(
            &mut self.out,
            format_args!("<< /Type /Page /Parent {pages} 0 R /MediaBox [0 0 "),
        );
        let page_size = self.page.size;
        push_nums(&mut self.out, &page_size);
        self.out.extend_from_slice(b"] ");
        let alphas = self.alphas;
        push_resources(
            &mut self.out,
            &alphas,
            &self.image_objects,
            1,
            &self.form_objects,
            &self.pattern_objects,
            1,
            &fonts,
        );
        put(
            &mut self.out,
            format_args!(" /Contents {content} 0 R >>\nendobj\n"),
        );
        self.begin_object(pages)?;
        put(
            &mut self.out,
            format_args!("<< /Type /Pages /Kids [{page} 0 R] /Count 1 >>\nendobj\n"),
        );
        self.begin_object(catalog)?;
        put(
            &mut self.out,
            format_args!("<< /Type /Catalog /Pages {pages} 0 R >>\nendobj\n"),
        );

        let xref = self.out.len();
        put(
            &mut self.out,
            format_args!("xref\n0 {}\n0000000000 65535 f \n", self.offsets.len() + 1),
        );
        for offset in &self.offsets {
            put(&mut self.out, format_args!("{offset:010} 00000 n \n"));
        }
        put(
            &mut self.out,
            format_args!(
                "trailer\n<< /Size {} /Root {catalog} 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                self.offsets.len() + 1
            ),
        );
        Ok(self.out)
    }
}

/// A resource dictionary: the images `images` (named from `/Im{first}`),
/// the forms `forms` (from `/Fm1`), the fill patterns `patterns` (from
/// `/P{first_pattern}`), the text fonts `fonts` (from `/F0`, #793) and one
/// ExtGState per alpha byte used.
#[allow(clippy::too_many_arguments)]
fn push_resources(
    out: &mut Vec<u8>,
    alphas: &[bool; 256],
    images: &[u32],
    first: u32,
    forms: &[u32],
    patterns: &[u32],
    first_pattern: u32,
    fonts: &[u32],
) {
    out.extend_from_slice(b"/Resources << /XObject <<");
    for (k, number) in (first..).zip(images) {
        put(out, format_args!(" /Im{k} {number} 0 R"));
    }
    for (k, number) in (1u32..).zip(forms) {
        put(out, format_args!(" /Fm{k} {number} 0 R"));
    }
    out.extend_from_slice(b" >>");
    if !fonts.is_empty() {
        out.extend_from_slice(b" /Font <<");
        for (k, number) in fonts.iter().enumerate() {
            put(out, format_args!(" /F{k} {number} 0 R"));
        }
        out.extend_from_slice(b" >>");
    }
    out.extend_from_slice(b" /ExtGState <<");
    for (byte, used) in alphas.iter().enumerate() {
        if *used {
            put(out, format_args!(" /A{byte} << /Type /ExtGState /ca "));
            push_num(out, byte as f32 / 255.0);
            out.extend_from_slice(b" /CA ");
            push_num(out, byte as f32 / 255.0);
            out.extend_from_slice(b" >>");
        }
    }
    out.extend_from_slice(b" >>");
    if !patterns.is_empty() {
        out.extend_from_slice(b" /Pattern <<");
        for (k, number) in (first_pattern..).zip(patterns) {
            put(out, format_args!(" /P{k} {number} 0 R"));
        }
        out.extend_from_slice(b" >>");
    }
    out.extend_from_slice(b" >>");
}

/// The PNG Paeth predictor of one sample from its left, upper and
/// upper-left neighbours.
fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = i16::from(a) + i16::from(b) - i16::from(c);
    let (pa, pb, pc) = (
        (p - i16::from(a)).abs(),
        (p - i16::from(b)).abs(),
        (p - i16::from(c)).abs(),
    );
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// One sample of `channel` of `image` at row `y`, column `x`, filtered by
/// PNG filter type `filter` (0 None, 1 Sub, 2 Up, 3 Average, 4 Paeth)
/// against its left, upper and upper-left neighbours of the same channel.
fn filtered(image: &RasterImage, filter: u8, x: usize, y: usize, channel: usize) -> u8 {
    let w = image.width as usize;
    let px = |x: usize, y: usize| image.rgba[(y * w + x) * 4 + channel];
    let a = if x > 0 { px(x - 1, y) } else { 0 };
    let b = if y > 0 { px(x, y - 1) } else { 0 };
    let c = if x > 0 && y > 0 { px(x - 1, y - 1) } else { 0 };
    let predicted = match filter {
        0 => 0,
        1 => a,
        2 => b,
        3 => ((u16::from(a) + u16::from(b)) / 2) as u8,
        _ => paeth(a, b, c),
    };
    px(x, y).wrapping_sub(predicted)
}

/// Deflate the `channels` (offsets into each RGBA pixel) of `image` through
/// a fixed buffer, each row PNG-filtered (predictor 15) by the filter type
/// whose bytes, read as signed, sum to the least magnitude: the per-row
/// choice a PNG encoder makes, so the same pixels deflate to about the size
/// of the PNG export (#63). The choice scores the row once per filter type
/// and writes it once; nothing is stored per row.
fn write_predicted(
    encoder: &mut ZlibEncoder<&mut Vec<u8>>,
    image: &RasterImage,
    channels: &[usize],
) -> std::io::Result<()> {
    let w = image.width as usize;
    let mut buf = [0u8; 4096];
    let mut n = 0;
    let mut push = |encoder: &mut ZlibEncoder<&mut Vec<u8>>, byte: u8| -> std::io::Result<()> {
        buf[n] = byte;
        n += 1;
        if n == buf.len() {
            encoder.write_all(&buf)?;
            n = 0;
        }
        Ok(())
    };
    for y in 0..image.height as usize {
        let score = |filter: u8| -> u64 {
            (0..w)
                .flat_map(|x| channels.iter().map(move |&c| (x, c)))
                .map(|(x, c)| u64::from((filtered(image, filter, x, y, c) as i8).unsigned_abs()))
                .sum()
        };
        let filter = (0..5u8).min_by_key(|&f| score(f)).unwrap_or(4);
        push(encoder, filter)?;
        for x in 0..w {
            for &c in channels {
                push(encoder, filtered(image, filter, x, y, c))?;
            }
        }
    }
    encoder.write_all(&buf[..n])
}

impl PdfOut {
    /// Close the current emphasis pass: its group, then its graphics
    /// state.
    fn close_pass(&mut self) {
        self.end_group();
        if std::mem::take(&mut self.pass_saved) {
            self.restore();
        }
    }

    /// Open a transparency group: what is written next goes into a form
    /// drawn where the group closes, at alpha 1 (the group's own paths
    /// carry theirs; a group starts at alpha 1).
    fn begin_group(&mut self) {
        self.set_alpha(1.0);
        self.group = Some((
            self.content.len(),
            [false; 256],
            self.images + 1,
            self.pattern_objects.len() as u32 + 1,
        ));
        // The form's own state, not written: it starts at alpha 1.
        if self.depth + 1 < MAX_DEPTH {
            self.alpha[self.depth + 1] = 255;
        }
        self.depth = (self.depth + 1).min(MAX_DEPTH - 1);
    }

    /// Close the open transparency group: its content becomes a form
    /// object, drawn in its place.
    fn end_group(&mut self) {
        let Some((start, alphas, first_image, first_pattern)) = self.group.take() else {
            return;
        };
        self.depth = self.depth.saturating_sub(1);
        if self.content.len() == start {
            return;
        }
        let number = self.offsets.len() as u32 + 1;
        let (w, h) = self.size;
        let mut content = std::mem::take(&mut self.content);
        let image_objects = std::mem::take(&mut self.image_objects);
        let images = &image_objects[(first_image as usize - 1).min(image_objects.len())..];
        let pattern_objects = std::mem::take(&mut self.pattern_objects);
        let patterns = &pattern_objects[(first_pattern as usize - 1).min(pattern_objects.len())..];
        let written = self.stream_object(
            number,
            |out| {
                put(
                    out,
                    format_args!(
                        " /Type /XObject /Subtype /Form /BBox [0 0 {w} {h}] \
                         /Group << /S /Transparency /I true >> "
                    ),
                );
                push_resources(
                    out,
                    &alphas,
                    images,
                    first_image,
                    &[],
                    patterns,
                    first_pattern,
                    &[],
                );
            },
            |encoder| encoder.write_all(&content[start..]),
        );
        content.truncate(start);
        self.content = content;
        self.image_objects = image_objects;
        self.pattern_objects = pattern_objects;
        if written.is_err() {
            // The file is past its size: `finish` reports it.
            self.failed = true;
            return;
        }
        self.form_objects.push(number);
        put(
            &mut self.content,
            format_args!("/Fm{} Do\n", self.form_objects.len()),
        );
    }
}

impl PdfOut {
    /// The name index (`/P{k}`) of a fill pattern's tiling pattern (#790)
    /// in the current resource dictionary, written as an object on first
    /// use there: a coloured tiling pattern of the tile's lines or dots,
    /// its cell the tile, its matrix placing the tile's corner on its
    /// origin. A pattern's matrix maps to the default space of where it
    /// paints: the page's (points, y up) on the page, the page's pixels in
    /// a group's form. `None` when the file could not take the object.
    fn pattern_name(&mut self, tile: &FillTile) -> Option<u32> {
        let key = (tile.key(), self.group.is_some());
        let first = self.group.map_or(1, |g| g.3) as usize;
        if let Some(k) = self.pattern_keys[(first - 1).min(self.pattern_keys.len())..]
            .iter()
            .position(|k| *k == key)
        {
            return Some((first + k) as u32);
        }
        let number = self.offsets.len() as u32 + 1;
        let d = tile.size();
        let [ox, oy] = tile.origin;
        let matrix = if key.1 {
            [1.0, 0.0, 0.0, 1.0, ox, oy]
        } else {
            let [sx, sy] = self.page.pixel_scale(self.size);
            let [cx, cy, _, _] = self.page.content;
            [
                sx,
                0.0,
                0.0,
                -sy,
                cx + ox * sx,
                self.page.size[1] - cy - oy * sy,
            ]
        };
        let byte = channel(tile.color.a);
        let mut cell = Vec::with_capacity(512);
        put(&mut cell, format_args!("/A{byte} gs\n"));
        push_nums(
            &mut cell,
            &[
                channel(tile.color.r) as f32 / 255.0,
                channel(tile.color.g) as f32 / 255.0,
                channel(tile.color.b) as f32 / 255.0,
            ],
        );
        cell.extend_from_slice(b"rg\n");
        tile.path(&mut |segment| {
            if segment_is_finite(&segment) {
                push_path_segment(&mut cell, segment);
            }
        });
        cell.extend_from_slice(b"f\n");
        let written = self.stream_object(
            number,
            |out| {
                out.extend_from_slice(
                    b" /Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 ",
                );
                push_nums(out, &[d, d]);
                out.extend_from_slice(b"] /XStep ");
                push_num(out, d);
                out.extend_from_slice(b" /YStep ");
                push_num(out, d);
                out.extend_from_slice(b" /Matrix [");
                push_nums(out, &matrix);
                put(
                    out,
                    format_args!("] /Resources << /ExtGState << /A{byte} << /Type /ExtGState /ca "),
                );
                push_num(out, byte as f32 / 255.0);
                out.extend_from_slice(b" >> >> >>");
            },
            |encoder| encoder.write_all(&cell),
        );
        if written.is_err() {
            self.failed = true;
            return None;
        }
        self.pattern_objects.push(number);
        self.pattern_keys.push(key);
        Some(self.pattern_objects.len() as u32)
    }
}

impl VectorOut for PdfOut {
    fn begin_path(&mut self, paint: PathPaint<'_>) {
        let paint = match self.emphasis {
            // Nothing under an empty emphasis.
            Some(emphasis) if !emphasis.writes() => {
                self.path = None;
                return;
            }
            Some(emphasis) => emphasis.paint(paint),
            None => paint,
        };
        let mut round = false;
        let fill = match paint {
            PathPaint::Pattern(tile) => {
                let Some(name) = tile.is_drawn().then(|| self.pattern_name(&tile)).flatten() else {
                    self.path = None;
                    return;
                };
                // The pattern's cell carries its colour's alpha.
                self.set_alpha(1.0);
                put(
                    &mut self.content,
                    format_args!("/Pattern cs /P{name} scn\n"),
                );
                true
            }
            PathPaint::Fill(color) => {
                self.set_alpha(color.a);
                self.color(color, b"rg");
                true
            }
            PathPaint::Stroke {
                color,
                width,
                dash,
                dash_offset,
                round: round_ends,
            } => {
                // Round caps and joins in a state of their own, so the
                // butt caps and miter joins every other path keeps stay.
                round = round_ends;
                if round {
                    self.save();
                    self.content.extend_from_slice(b"1 J 1 j\n");
                }
                self.set_alpha(color.a);
                self.color(color, b"RG");
                push_num(&mut self.content, width);
                self.content.extend_from_slice(b" w [");
                for (i, d) in dash.iter().enumerate() {
                    if i > 0 {
                        self.content.push(b' ');
                    }
                    push_num(&mut self.content, *d);
                }
                self.content.extend_from_slice(b"] ");
                push_num(&mut self.content, dash_offset);
                self.content.extend_from_slice(b" d\n");
                false
            }
        };
        self.path = Some((self.content.len(), true, fill, round));
    }

    fn segment(&mut self, segment: PathSegment) {
        let Some((_, valid, _, _)) = self.path.as_mut() else {
            return;
        };
        *valid &= segment_is_finite(&segment);
        if *valid {
            self.push_segment(segment);
        }
    }

    fn end_path(&mut self) {
        let Some((start, valid, fill, round)) = self.path.take() else {
            return;
        };
        if !valid || self.content.len() == start {
            self.content.truncate(start);
        } else {
            self.content
                .extend_from_slice(if fill { b"f\n" } else { b"S\n" });
        }
        if round {
            self.restore();
        }
    }

    fn begin_text(&mut self, origin: [f32; 2], rotation: Option<(f32, [f32; 2])>) {
        self.save();
        if let Some((degrees, [cx, cy])) = rotation {
            // tiny-skia's rotation about a centre, with its exact quarter
            // turns (`Canvas::rotate_at`).
            let (cos, sin) = match degrees.rem_euclid(360.0) {
                0.0 => (1.0, 0.0),
                90.0 => (0.0, 1.0),
                180.0 => (-1.0, 0.0),
                270.0 => (0.0, -1.0),
                _ => {
                    let r = degrees.to_radians();
                    (r.cos(), r.sin())
                }
            };
            if (cos, sin) != (1.0, 0.0) {
                // The entries are written to 0.001. At an angle other than a
                // quarter turn (a ternary chart's slanted titles) the
                // rounding would be multiplied by the page position of the
                // origin, so the translation is the exact one less the
                // rounded rotation of the origin: the block lands where the
                // canvas puts it.
                let (c, s) = (round_written(cos), round_written(sin));
                let (e, f) = (cx - cos * cx + sin * cy, cy - sin * cx - cos * cy);
                let (e, f) = if (c, s) == (cos, sin) {
                    (e, f)
                } else {
                    let (ox, oy) = (origin[0], origin[1]);
                    (
                        cos * ox - sin * oy + e - (c * ox - s * oy),
                        sin * ox + cos * oy + f - (s * ox + c * oy),
                    )
                };
                push_nums(&mut self.content, &[c, s, -s, c, e, f]);
                self.content.extend_from_slice(b"cm\n");
            }
        }
        self.content.extend_from_slice(b"1 0 0 1 ");
        push_nums(&mut self.content, &origin);
        self.content.extend_from_slice(b"cm\n");
    }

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
    ) {
        if !(pen[0].is_finite() && pen[1].is_finite() && size.is_finite() && size > 0.0) {
            return;
        }
        #[cfg(feature = "vector-text")]
        if let Some(ch) = text
            && self.text_glyph(font, glyph, ch, size, pen, color, outline)
        {
            return;
        }
        #[cfg(not(feature = "vector-text"))]
        let _ = text;
        self.save();
        self.content.extend_from_slice(b"1 0 0 1 ");
        push_nums(&mut self.content, &pen);
        self.content.extend_from_slice(b"cm\n");
        // The outline (#357): the glyph's path stroked first, so the fill
        // covers the stroke's inner half.
        if let Some((stroke, width)) = outline.filter(|(_, w)| w.is_finite() && *w > 0.0) {
            self.set_alpha(stroke.a);
            self.color(stroke, b"RG");
            push_nums(&mut self.content, &[width]);
            self.content.extend_from_slice(b"w 1 j\n");
            let start = self.content.len();
            crate::text_render::glyph_outline(font, glyph, size, hint, &mut |segment| {
                if segment_is_finite(&segment) {
                    self.push_segment(segment);
                }
            });
            if self.content.len() > start {
                self.content.extend_from_slice(b"S\n");
            }
        }
        self.set_alpha(color.a);
        self.color(color, b"rg");
        let start = self.content.len();
        crate::text_render::glyph_outline(font, glyph, size, hint, &mut |segment| {
            if segment_is_finite(&segment) {
                self.push_segment(segment);
            }
        });
        if self.content.len() > start {
            self.content.extend_from_slice(b"f\n");
        }
        self.restore();
    }

    fn end_text(&mut self) {
        self.restore();
    }

    fn push_clip(&mut self, rect: Rect) {
        self.save();
        put(
            &mut self.content,
            format_args!(
                "{} {} {} {} re W n\n",
                rect.x, rect.y, rect.width, rect.height
            ),
        );
    }

    fn push_clip_rect(&mut self, rect: RectF) {
        self.save();
        put(
            &mut self.content,
            format_args!(
                "{} {} {} {} re W n\n",
                rect.x, rect.y, rect.width, rect.height
            ),
        );
    }

    fn push_clip_path(
        &mut self,
        even_odd: bool,
        path: &mut dyn FnMut(&mut dyn FnMut(PathSegment)),
    ) {
        self.save();
        let start = self.content.len();
        path(&mut |segment| self.push_segment(segment));
        self.content
            .extend_from_slice(if even_odd { b"W* n\n" } else { b"W n\n" });
        self.last_clip = start..self.content.len();
    }

    fn pop_clip(&mut self) {
        self.restore();
    }

    fn push_emphasis(&mut self, emphasis: Emphasis) {
        self.pass = 0;
        // The region is the clip just pushed.
        self.emphasis = Some(self.emphases.push(emphasis, self.last_clip.clone()));
    }

    fn emphasis_passes(&self) -> usize {
        self.emphases.passes()
    }

    fn emphasis_since(&mut self, latest: usize) {
        self.emphasis = self.emphases.since(self.pass, latest);
    }

    fn emphasis_pass(&mut self, pass: usize) {
        self.pass = pass;
        self.close_pass();
        let mut clipped = false;
        let emphasis = self.emphases.pass(pass, &mut |_| clipped = true);
        if clipped {
            // One graphics state; each clip path intersects the clip.
            self.save();
            self.pass_saved = true;
            let content = &mut self.content;
            self.emphases
                .pass(pass, &mut |clip| content.extend_from_within(clip.clone()));
        }
        self.begin_group();
        self.emphasis = emphasis;
    }

    fn pop_emphasis(&mut self) {
        self.close_pass();
        self.emphases.pop();
        self.emphasis = None;
    }

    fn image(&mut self, origin: [i32; 2], image: &RasterImage) -> Result<()> {
        if image.width == 0 || image.height == 0 {
            return Ok(());
        }
        // The next object number: forms are written between images (#752).
        let number = self.offsets.len() as u32 + 1;
        let (w, h) = (image.width, image.height);
        let header = |out: &mut Vec<u8>, colors: u32| {
            put(
                out,
                format_args!(
                    " /Type /XObject /Subtype /Image /Width {w} /Height {h} /BitsPerComponent 8 \
                 /DecodeParms << /Predictor 15 /Colors {colors} /BitsPerComponent 8 /Columns {w} >>"
                ),
            );
        };
        self.stream_object(
            number,
            |out| {
                header(out, 1);
                out.extend_from_slice(b" /ColorSpace /DeviceGray");
            },
            |encoder| write_predicted(encoder, image, &[3]),
        )?;
        self.stream_object(
            number + 2,
            |out| {
                header(out, 3);
                put(
                    out,
                    format_args!(" /ColorSpace /DeviceRGB /SMask {number} 0 R"),
                );
            },
            |encoder| write_predicted(encoder, image, &[0, 1, 2]),
        )?;
        self.images += 1;
        self.image_objects.push(number + 2);
        self.save();
        push_nums(
            &mut self.content,
            &[
                w as f32,
                0.0,
                0.0,
                -(h as f32),
                origin[0] as f32,
                (origin[1] + h as i32) as f32,
            ],
        );
        put(
            &mut self.content,
            format_args!("cm /Im{} Do\n", self.images),
        );
        self.restore();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vector_export::{VectorFile, rect_path};

    /// PDF_DEPTH_BELOW_MAX (#152): the saved-state depth that indexes the
    /// alpha table stays below `MAX_DEPTH` through more saves than the
    /// table holds (directly and through clips and text blocks, each
    /// setting an alpha and painting), more restores than saves, and the
    /// paths, glyph blocks and images written at the deepest and the
    /// shallowest state; the file then finishes.
    #[test]
    fn the_saved_state_depth_stays_within_the_alpha_table() {
        let mut out = <PdfOut as VectorFile>::create(
            (5, 3),
            crate::vector_export::Page {
                size: [5.0, 3.0],
                content: [0.0, 0.0, 5.0, 3.0],
            },
            crate::VectorText::Outlines,
        )
        .unwrap();
        assert!(out.depth < MAX_DEPTH);
        let fill = |out: &mut PdfOut, a: f32| {
            out.begin_path(PathPaint::Fill(Color::new(0.2, 0.4, 0.6, a)));
            out.segment(crate::sketch::PathSegment::Move((0.0, 0.0)));
            out.segment(crate::sketch::PathSegment::Line((2.0, 1.0)));
            out.segment(crate::sketch::PathSegment::Close);
            out.end_path();
        };
        let image = RasterImage {
            width: 3,
            height: 2,
            rgba: vec![128; 3 * 2 * 4],
        };
        for _ in 0..MAX_DEPTH + 5 {
            out.save();
            assert!(out.depth < MAX_DEPTH);
            out.set_alpha(0.5);
            assert!(out.depth < MAX_DEPTH);
        }
        for k in 0..MAX_DEPTH + 5 {
            out.push_clip(Rect {
                x: 0,
                y: 0,
                width: 5,
                height: 3,
            });
            out.begin_text([1.0, 1.0], (k % 2 == 0).then_some((90.0, [1.0, 1.0])));
            assert!(out.depth < MAX_DEPTH);
            fill(&mut out, 0.25 + k as f32 / 100.0);
            assert!(out.depth < MAX_DEPTH);
        }
        out.image([1, 0], &image).unwrap();
        for _ in 0..3 * MAX_DEPTH + 20 {
            out.end_text();
            assert!(out.depth < MAX_DEPTH);
            out.pop_clip();
            assert!(out.depth < MAX_DEPTH);
            out.restore();
            assert!(out.depth < MAX_DEPTH);
        }
        assert_eq!(out.depth, 0);
        out.set_alpha(0.25);
        fill(&mut out, 1.0);
        out.image([-2, -2], &image).unwrap();
        assert!(out.depth < MAX_DEPTH);
        let pdf = out.finish_file().unwrap();
        assert!(pdf.starts_with(b"%PDF-1.4\n") && pdf.ends_with(b"%%EOF\n"));
    }

    /// An image written after an emphasis pass's form takes the next
    /// object number (#752, phase 6): the form's objects come between
    /// images, and the file finishes with both named on the page.
    #[test]
    fn an_image_after_an_emphasis_form_takes_the_next_object() {
        let mut out = <PdfOut as VectorFile>::create(
            (5, 3),
            crate::vector_export::Page {
                size: [5.0, 3.0],
                content: [0.0, 0.0, 5.0, 3.0],
            },
            crate::VectorText::Outlines,
        )
        .unwrap();
        out.push_clip_path(false, &mut |segment| {
            for s in [
                PathSegment::Move((0.0, 0.0)),
                PathSegment::Line((4.0, 0.0)),
                PathSegment::Line((4.0, 2.0)),
                PathSegment::Close,
            ] {
                segment(s);
            }
        });
        out.push_emphasis(Emphasis {
            add: 0.1,
            bounds: [0.0, 0.0, 5.0, 3.0],
        });
        for pass in 0..out.emphasis_passes() {
            out.emphasis_pass(pass);
            out.begin_path(PathPaint::Fill(Color::new(0.2, 0.4, 0.6, 1.0)));
            rect_path(
                &mut out,
                RectF {
                    x: 0.0,
                    y: 0.0,
                    width: 3.0,
                    height: 2.0,
                },
            );
            out.end_path();
        }
        out.pop_emphasis();
        out.pop_clip();
        let image = RasterImage {
            width: 2,
            height: 1,
            rgba: vec![255; 8],
        };
        out.image([1, 1], &image).expect("the image after the form");
        let file = out.finish().expect("a finished file");
        let text = String::from_utf8_lossy(&file);
        assert!(text.contains("/Fm1 ") && text.contains("/Im1 "), "{text}");
    }
}

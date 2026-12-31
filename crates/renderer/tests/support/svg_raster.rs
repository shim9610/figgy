//! A test-side rasterizer of the SVG the vector export writes (#234,
//! approved on #234 as item 11): it paints the file's own elements, in
//! document order, with tiny-skia, independently of the renderer's canvas
//! sink. The composite tests compare its picture of a file with the PNG
//! export of the same document, so the vector parts themselves, not a
//! raster of the series they come from, are what is checked.
//!
//! It reads the subset `vector_export/svg.rs` writes: `<clipPath>`
//! rectangles and paths (with `clip-rule`) and the `<g clip-path>` groups
//! that use them, `<path>`
//! elements with `fill`, `stroke`, `stroke-width`, `stroke-dasharray`,
//! `stroke-dashoffset`,
//! `fill-opacity` / `stroke-opacity` and absolute `M`, `L`, `C`, `Z`
//! commands, text groups (`rotate(a cx cy)` then `translate(x y)`) whose
//! `<use>`s place glyph outlines from `<defs>`, and `<image>`s with a
//! base64 PNG. Data marks (#752) are `<circle>`s and `<use>`s with a
//! `matrix(…)` transform of a marker outline from `<defs>`, filled or
//! stroked, and paths, with `stroke-linecap` / `stroke-linejoin` round
//! where given.
//! SVG's own defaults apply otherwise: butt caps and miter joins.

use std::collections::HashMap;
use tiny_skia::{
    FillRule, LineJoin, Mask, Paint, PathBuilder, Pixmap, PixmapPaint, Rect as SkRect, Stroke,
    StrokeDash, Transform,
};

/// One tag: its name and attributes, and whether it closes or is
/// self-closing.
struct Tag<'a> {
    name: &'a str,
    attrs: Vec<(&'a str, &'a str)>,
    closing: bool,
    empty: bool,
}

impl<'a> Tag<'a> {
    fn get(&self, key: &str) -> Option<&'a str> {
        self.attrs.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
    }

    fn num(&self, key: &str) -> f32 {
        self.get(key).map_or(0.0, |v| v.parse().expect("a number"))
    }
}

/// The tags of `svg` in order.
fn tags(svg: &str) -> Vec<Tag<'_>> {
    let mut out = Vec::new();
    let mut rest = svg;
    while let Some(start) = rest.find('<') {
        let end = rest[start..].find('>').expect("a closed tag") + start;
        let body = &rest[start + 1..end];
        rest = &rest[end + 1..];
        if body.starts_with('?') || body.starts_with('!') {
            continue;
        }
        let closing = body.starts_with('/');
        let empty = body.ends_with('/');
        let body = body.trim_start_matches('/').trim_end_matches('/');
        let name_end = body.find(char::is_whitespace).unwrap_or(body.len());
        let name = &body[..name_end];
        let mut attrs = Vec::new();
        let mut at = &body[name_end..];
        while let Some(eq) = at.find("=\"") {
            let key = at[..eq].trim();
            let value_start = eq + 2;
            let value_end = at[value_start..].find('"').expect("a quoted value") + value_start;
            attrs.push((key, &at[value_start..value_end]));
            at = &at[value_end + 1..];
        }
        out.push(Tag {
            name,
            attrs,
            closing,
            empty,
        });
    }
    out
}

/// The `#rrggbb` colour with an opacity, as straight RGBA.
fn color(hex: &str, opacity: Option<&str>) -> Option<[u8; 4]> {
    let hex = hex.strip_prefix('#')?;
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).expect("a hex colour");
    let alpha = opacity.map_or(1.0, |o| o.parse::<f32>().expect("an opacity"));
    Some([byte(0), byte(2), byte(4), (alpha * 255.0).round() as u8])
}

/// The path data `d` (absolute `M`, `L`, `C`, `Z`).
fn path(d: &str) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    let mut numbers = Vec::new();
    let mut command = ' ';
    let flush = |pb: &mut PathBuilder, command: char, n: &mut Vec<f32>| {
        match command {
            'M' => {
                for p in n.chunks_exact(2) {
                    pb.move_to(p[0], p[1]);
                }
            }
            'L' => {
                for p in n.chunks_exact(2) {
                    pb.line_to(p[0], p[1]);
                }
            }
            'C' => {
                for p in n.chunks_exact(6) {
                    pb.cubic_to(p[0], p[1], p[2], p[3], p[4], p[5]);
                }
            }
            'Z' => pb.close(),
            _ => {}
        }
        n.clear();
    };
    let mut token = String::new();
    let push_token = |token: &mut String, numbers: &mut Vec<f32>| {
        if !token.is_empty() {
            numbers.push(token.parse().expect("a path number"));
            token.clear();
        }
    };
    for ch in d.chars() {
        match ch {
            'M' | 'L' | 'C' | 'Z' => {
                push_token(&mut token, &mut numbers);
                flush(&mut pb, command, &mut numbers);
                command = ch;
                if ch == 'Z' {
                    flush(&mut pb, 'Z', &mut numbers);
                    command = ' ';
                }
            }
            ' ' | ',' => push_token(&mut token, &mut numbers),
            '-' if !token.is_empty() && !token.ends_with('e') => {
                push_token(&mut token, &mut numbers);
                token.push(ch);
            }
            _ => token.push(ch),
        }
    }
    push_token(&mut token, &mut numbers);
    flush(&mut pb, command, &mut numbers);
    pb.finish()
}

/// A text group's transform: `rotate(a cx cy) translate(x y)` or
/// `translate(x y)`.
fn group_transform(t: &str) -> Transform {
    let numbers = |s: &str| -> Vec<f32> {
        s.split(|c: char| c == ' ' || c == ',')
            .filter(|n| !n.is_empty())
            .map(|n| n.parse().expect("a transform number"))
            .collect()
    };
    let mut ts = Transform::identity();
    let mut rest = t;
    while let Some(open) = rest.find('(') {
        let name = rest[..open].trim();
        let close = rest[open..].find(')').expect("a closed transform") + open;
        let n = numbers(&rest[open + 1..close]);
        ts = match name {
            "rotate" => ts.pre_concat(Transform::from_rotate_at(n[0], n[1], n[2])),
            "translate" => ts.pre_translate(n[0], n[1]),
            "matrix" => ts.pre_concat(Transform::from_row(n[0], n[1], n[2], n[3], n[4], n[5])),
            other => panic!("an unknown transform {other}"),
        };
        rest = &rest[close + 1..];
    }
    ts
}

/// A base64 decoder for the images' data URIs.
fn base64(data: &str) -> Vec<u8> {
    let value = |c: u8| -> u32 {
        match c {
            b'A'..=b'Z' => u32::from(c - b'A'),
            b'a'..=b'z' => u32::from(c - b'a') + 26,
            b'0'..=b'9' => u32::from(c - b'0') + 52,
            b'+' => 62,
            b'/' => 63,
            _ => panic!("a base64 character"),
        }
    };
    let mut out = Vec::new();
    for chunk in data.as_bytes().chunks(4) {
        let n = chunk.iter().filter(|&&c| c != b'=').count();
        let mut acc = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            acc |= if c == b'=' { 0 } else { value(c) } << (18 - 6 * i);
        }
        out.extend_from_slice(&acc.to_be_bytes()[1..n]);
    }
    out
}

/// A PNG's pixels as a premultiplied pixmap.
fn png_pixmap(bytes: &[u8]) -> Pixmap {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().expect("a PNG");
    let mut rgba = vec![0; reader.output_buffer_size().expect("a PNG size")];
    let info = reader.next_frame(&mut rgba).expect("PNG pixels");
    let mut pixmap = Pixmap::new(info.width, info.height).expect("an image pixmap");
    for (px, c) in pixmap.pixels_mut().iter_mut().zip(rgba.chunks_exact(4)) {
        *px = tiny_skia::ColorU8::from_rgba(c[0], c[1], c[2], c[3]).premultiply();
    }
    pixmap
}

/// The clip mask of a rectangle.
fn rect_mask(width: u32, height: u32, rect: [f32; 4]) -> Mask {
    let mut mask = Mask::new(width, height).expect("a clip mask");
    if let Some(r) = SkRect::from_xywh(rect[0], rect[1], rect[2], rect[3]) {
        mask.fill_path(
            &PathBuilder::from_rect(r),
            FillRule::Winding,
            false,
            Transform::identity(),
        );
    }
    mask
}

/// Fill and stroke `p` under `ts` as an element's `fill` / `stroke`
/// attributes say: the fill unless `fill="none"`, then the stroke over it
/// when there is one (a marker's outline over its fill or ground, #821).
fn paint_shape(
    pixmap: &mut Pixmap,
    tag: &Tag<'_>,
    p: &tiny_skia::Path,
    ts: Transform,
    mask: Option<&Mask>,
) {
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    if tag.get("fill") != Some("none") {
        if let Some(c) = tag
            .get("fill")
            .and_then(|f| color(f, tag.get("fill-opacity")))
        {
            paint.set_color_rgba8(c[0], c[1], c[2], c[3]);
            pixmap.fill_path(p, &paint, FillRule::Winding, ts, mask);
        }
    }
    match tag.get("stroke") {
        Some(stroke) => {
            let Some(c) = color(stroke, tag.get("stroke-opacity")) else {
                return;
            };
            paint.set_color_rgba8(c[0], c[1], c[2], c[3]);
            let dash = tag.get("stroke-dasharray").and_then(|d| {
                let v: Vec<f32> = d.split(' ').map(|n| n.parse().expect("a dash")).collect();
                StrokeDash::new(
                    v,
                    tag.get("stroke-dashoffset")
                        .map_or(0.0, |o| o.parse().expect("an offset")),
                )
            });
            let stroke = Stroke {
                width: tag.num("stroke-width"),
                dash,
                line_cap: match tag.get("stroke-linecap") {
                    Some("round") => tiny_skia::LineCap::Round,
                    _ => tiny_skia::LineCap::Butt,
                },
                line_join: match tag.get("stroke-linejoin") {
                    Some("round") => tiny_skia::LineJoin::Round,
                    _ => tiny_skia::LineJoin::Miter,
                },
                ..Stroke::default()
            };
            pixmap.stroke_path(p, &paint, &stroke, ts, mask);
        }
        None => {}
    }
}

/// A tiling pattern's cell (#790): its picture drawn at `CELL_SAMPLES`
/// pixels per unit and its size in units.
pub struct Cell {
    pub pixmap: Pixmap,
    pub size: f32,
}

/// Pixels per unit of a pattern cell's picture.
pub const CELL_SAMPLES: f32 = 16.0;

impl Cell {
    /// An empty cell `size` units wide and high; paint into
    /// [`Self::pixmap`] under [`Self::transform`].
    pub fn new(size: f32) -> Self {
        let n = (size * CELL_SAMPLES).round().max(1.0) as u32;
        Self {
            pixmap: Pixmap::new(n, n).expect("a cell"),
            size,
        }
    }

    /// Cell units onto the cell's picture.
    pub fn transform(&self) -> Transform {
        let k = self.pixmap.width() as f32 / self.size;
        Transform::from_scale(k, k)
    }
}

/// Fill `p` (under `ts`, clipped by `clip`) with `cell` tiled from
/// `origin` (target pixels) at `unit` target pixels per cell unit, as a
/// viewer paints a tiling pattern: each target pixel the path covers takes
/// the cell's picture averaged over 4 × 4 samples, times the path's
/// coverage.
pub fn fill_tiled(
    target: &mut Pixmap,
    p: &tiny_skia::Path,
    ts: Transform,
    clip: Option<&Mask>,
    cell: &Cell,
    origin: [f32; 2],
    unit: f32,
) {
    let (w, h) = (target.width(), target.height());
    let mut mask = Mask::new(w, h).expect("a path mask");
    mask.fill_path(p, FillRule::Winding, true, ts);
    let n = cell.pixmap.width() as i64;
    let k = n as f32 / cell.size;
    let cell_px = cell.pixmap.pixels();
    let clip = clip.map(|m| m.data());
    let data = mask.data();
    let pixels = target.pixels_mut();
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            let cover = f32::from(data[i]) / 255.0 * clip.map_or(1.0, |c| f32::from(c[i]) / 255.0);
            if cover <= 0.0 {
                continue;
            }
            let mut sum = [0.0f32; 4];
            for sy in 0..4 {
                for sx in 0..4 {
                    let px = x as f32 + (sx as f32 + 0.5) / 4.0;
                    let py = y as f32 + (sy as f32 + 0.5) / 4.0;
                    let u = ((px - origin[0]) / unit * k).floor() as i64;
                    let v = ((py - origin[1]) / unit * k).floor() as i64;
                    let c = cell_px[(v.rem_euclid(n) * n + u.rem_euclid(n)) as usize];
                    sum[0] += f32::from(c.red());
                    sum[1] += f32::from(c.green());
                    sum[2] += f32::from(c.blue());
                    sum[3] += f32::from(c.alpha());
                }
            }
            let src = sum.map(|s| s / 16.0 / 255.0 * cover);
            let d = pixels[i];
            let out = [d.red(), d.green(), d.blue(), d.alpha()]
                .map(f32::from)
                .iter()
                .zip(src)
                .map(|(d, s)| {
                    ((s + d / 255.0 * (1.0 - src[3])) * 255.0)
                        .round()
                        .clamp(0.0, 255.0) as u8
                })
                .collect::<Vec<_>>();
            let a = out[3];
            pixels[i] = tiny_skia::PremultipliedColorU8::from_rgba(
                out[0].min(a),
                out[1].min(a),
                out[2].min(a),
                a,
            )
            .expect("a premultiplied pixel");
        }
    }
}

/// Paint `svg` (written by the vector export) into straight RGBA of its
/// `viewBox` size, every element in document order.
pub fn rasterize(svg: &str) -> renderer::RasterImage {
    let tags = tags(svg);
    let root = tags.iter().find(|t| t.name == "svg").expect("an <svg>");
    let view: Vec<f32> = root
        .get("viewBox")
        .expect("a viewBox")
        .split(' ')
        .map(|n| n.parse().expect("a viewBox number"))
        .collect();
    let (width, height) = (view[2] as u32, view[3] as u32);
    let mut page = Pixmap::new(width, height).expect("a pixmap");
    let mut layers: Vec<Pixmap> = Vec::new();
    // What an element paints into: the innermost layer, else the page.
    macro_rules! target {
        () => {
            match layers.last_mut() {
                Some(layer) => layer,
                None => &mut page,
            }
        };
    }
    let mut glyphs: HashMap<&str, tiny_skia::Path> = HashMap::new();
    // A clip's rectangle, or its path and fill rule (#752).
    enum ClipDef {
        Rect([f32; 4]),
        Path(tiny_skia::Path, FillRule),
    }
    let mut clip_defs: HashMap<String, ClipDef> = HashMap::new();
    // The open groups: a clip (its mask) or a text transform.
    enum Group {
        // A rect clip: its mask, already intersected with the enclosing
        // clips' since the last layer, and its rect while every clip is a
        // rectangle.
        Clip(Mask, Option<[f32; 4]>),
        // A path clip: its group is painted into a layer of its own, put
        // through the mask when the group closes, as SVG clips a group's
        // picture rather than each element (an antialiased edge would mix
        // in what each element covers otherwise).
        Layer(Mask),
        Text(Transform),
        Other,
    }
    let mut groups: Vec<Group> = Vec::new();
    // Fill patterns (#790): each `<pattern>`'s cell and corner, and the
    // one being read.
    let mut patterns: HashMap<String, (Cell, [f32; 2])> = HashMap::new();
    let mut pattern: Option<(String, Cell, [f32; 2])> = None;
    let mut in_defs = false;
    let mut clip_id: Option<String> = None;
    for tag in &tags {
        // The clips since the last layer: a layer's own mask applies when
        // it closes.
        let outer_clip = groups
            .iter()
            .rev()
            .take_while(|g| !matches!(g, Group::Layer(_)))
            .find_map(|g| match g {
                Group::Clip(m, r) => Some((m, *r)),
                _ => None,
            });
        let mask = outer_clip.map(|(m, _)| m);

        let text = groups.iter().rev().find_map(|g| match g {
            Group::Text(t) => Some(*t),
            _ => None,
        });
        match (tag.name, tag.closing) {
            ("pattern", false) => {
                assert_eq!(tag.get("patternUnits"), Some("userSpaceOnUse"));
                assert_eq!(tag.num("width"), tag.num("height"), "a square cell");
                pattern = Some((
                    tag.get("id").expect("a pattern id").to_string(),
                    Cell::new(tag.num("width")),
                    [tag.num("x"), tag.num("y")],
                ));
            }
            ("pattern", true) => {
                let (id, cell, corner) = pattern.take().expect("an open pattern");
                patterns.insert(id, (cell, corner));
            }
            ("path", false) if pattern.is_some() => {
                let (_, cell, _) = pattern.as_mut().expect("an open pattern");
                if let Some(p) = tag.get("d").and_then(path) {
                    let ts = cell.transform();
                    paint_shape(&mut cell.pixmap, tag, &p, ts, None);
                }
            }
            ("defs", false) => in_defs = !tag.empty,
            ("defs", true) => in_defs = false,
            ("clipPath", false) => clip_id = tag.get("id").map(str::to_string),
            ("clipPath", true) => clip_id = None,
            ("rect", false) if clip_id.is_some() => {
                let id = clip_id.clone().expect("a clip id");
                clip_defs.insert(
                    id,
                    ClipDef::Rect([
                        tag.num("x"),
                        tag.num("y"),
                        tag.num("width"),
                        tag.num("height"),
                    ]),
                );
            }
            ("path", false) if clip_id.is_some() => {
                let id = clip_id.clone().expect("a clip id");
                let rule = match tag.get("clip-rule") {
                    Some("evenodd") => FillRule::EvenOdd,
                    _ => FillRule::Winding,
                };
                if let Some(p) = tag.get("d").and_then(path) {
                    clip_defs.insert(id, ClipDef::Path(p, rule));
                }
            }
            ("g", false) => {
                let group = if let Some(clip) = tag.get("clip-path") {
                    let id = clip.trim_start_matches("url(#").trim_end_matches(')');
                    // Nested clips intersect: rectangles exactly, a path
                    // through the enclosing mask.
                    let path_clip = |p: &tiny_skia::Path, rule: FillRule, aa: bool| {
                        let mut mask = match outer_clip {
                            Some((m, _)) => m.clone(),
                            None => {
                                let mut m = Mask::new(width, height).expect("a clip mask");
                                m.fill_path(
                                    &PathBuilder::from_rect(
                                        SkRect::from_xywh(0.0, 0.0, width as f32, height as f32)
                                            .expect("a page rect"),
                                    ),
                                    FillRule::Winding,
                                    false,
                                    Transform::identity(),
                                );
                                m
                            }
                        };
                        mask.intersect_path(p, rule, aa, Transform::identity());
                        if aa {
                            Group::Layer(mask)
                        } else {
                            Group::Clip(mask, None)
                        }
                    };
                    match &clip_defs[id] {
                        ClipDef::Rect(rect) => match outer_clip {
                            Some((_, None)) => {
                                match SkRect::from_xywh(rect[0], rect[1], rect[2], rect[3]) {
                                    Some(r) => path_clip(
                                        &PathBuilder::from_rect(r),
                                        FillRule::Winding,
                                        false,
                                    ),
                                    None => Group::Clip(
                                        Mask::new(width, height).expect("a clip mask"),
                                        Some([0.0; 4]),
                                    ),
                                }
                            }
                            outer => {
                                let mut rect = *rect;
                                if let Some((_, Some(outer))) = outer {
                                    let x0 = rect[0].max(outer[0]);
                                    let y0 = rect[1].max(outer[1]);
                                    let x1 = (rect[0] + rect[2]).min(outer[0] + outer[2]);
                                    let y1 = (rect[1] + rect[3]).min(outer[1] + outer[3]);
                                    rect = [x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0)];
                                }
                                Group::Clip(rect_mask(width, height, rect), Some(rect))
                            }
                        },
                        ClipDef::Path(p, rule) => path_clip(p, *rule, true),
                    }
                } else if let Some(t) = tag.get("transform") {
                    Group::Text(group_transform(t))
                } else {
                    Group::Other
                };
                if !tag.empty {
                    if matches!(group, Group::Layer(_)) {
                        layers.push(Pixmap::new(width, height).expect("a layer"));
                    }
                    groups.push(group);
                }
            }
            ("g", true) => {
                if let Some(Group::Layer(mask)) = groups.pop() {
                    let layer = layers.pop().expect("a layer");
                    target!().draw_pixmap(
                        0,
                        0,
                        layer.as_ref(),
                        &PixmapPaint::default(),
                        Transform::identity(),
                        Some(&mask),
                    );
                }
            }
            ("path", false) if in_defs => {
                if let (Some(id), Some(p)) = (tag.get("id"), tag.get("d").and_then(path)) {
                    glyphs.insert(id, p);
                }
            }
            ("path", false) => {
                let Some(p) = tag.get("d").and_then(path) else {
                    continue;
                };
                // A path inside a text group (a legend swatch's outline,
                // pattern or ground) is placed by the group's transform.
                let at = text.unwrap_or_default();
                if let Some(id) = tag
                    .get("fill")
                    .and_then(|f| f.strip_prefix("url(#"))
                    .map(|f| f.trim_end_matches(')'))
                {
                    let (cell, corner) = &patterns[id];
                    fill_tiled(target!(), &p, at, mask, cell, *corner, 1.0);
                    continue;
                }
                paint_shape(target!(), tag, &p, at, mask);
            }
            ("circle", false) => {
                let Some(p) = PathBuilder::from_circle(tag.num("cx"), tag.num("cy"), tag.num("r"))
                else {
                    continue;
                };
                paint_shape(target!(), tag, &p, Transform::identity(), mask);
            }
            ("use", false) if tag.get("transform").is_some() => {
                let id = tag
                    .get("xlink:href")
                    .expect("a marker reference")
                    .trim_start_matches('#');
                let outline = glyphs.get(id).expect("a marker outline in <defs>");
                let at = text
                    .unwrap_or_default()
                    .pre_concat(group_transform(tag.get("transform").expect("a transform")));
                paint_shape(target!(), tag, outline, at, mask);
            }
            ("use", false) => {
                let id = tag
                    .get("xlink:href")
                    .expect("a glyph reference")
                    .trim_start_matches('#');
                let Some(glyph) = glyphs.get(id) else {
                    continue;
                };
                let Some(c) = tag
                    .get("fill")
                    .and_then(|f| color(f, tag.get("fill-opacity")))
                else {
                    continue;
                };
                let at = text
                    .unwrap_or_default()
                    .pre_translate(tag.num("x"), tag.num("y"));
                // A stroke painted under the fill (`paint-order="stroke"`):
                // a text outline (#357) or a legend mark's ring (#921).
                if let Some(s) = tag
                    .get("stroke")
                    .and_then(|s| color(s, tag.get("stroke-opacity")))
                {
                    let mut paint = Paint {
                        anti_alias: true,
                        ..Paint::default()
                    };
                    paint.set_color_rgba8(s[0], s[1], s[2], s[3]);
                    let stroke = Stroke {
                        width: tag.num("stroke-width"),
                        line_join: LineJoin::Round,
                        ..Stroke::default()
                    };
                    target!().stroke_path(glyph, &paint, &stroke, at, mask);
                }
                let mut paint = Paint {
                    anti_alias: true,
                    ..Paint::default()
                };
                paint.set_color_rgba8(c[0], c[1], c[2], c[3]);
                target!().fill_path(glyph, &paint, FillRule::Winding, at, mask);
            }
            ("image", false) => {
                let href = tag.get("xlink:href").expect("an image source");
                let data = href
                    .strip_prefix("data:image/png;base64,")
                    .expect("a PNG data URI");
                let image = png_pixmap(&base64(data));
                target!().draw_pixmap(
                    tag.num("x") as i32,
                    tag.num("y") as i32,
                    image.as_ref(),
                    &PixmapPaint::default(),
                    Transform::identity(),
                    mask,
                );
            }
            _ => {}
        }
    }
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for px in page.pixels() {
        let c = px.demultiply();
        rgba.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    renderer::RasterImage {
        width,
        height,
        rgba,
    }
}

/// Whether two pictures of one document are the same within `reach`
/// pixels: every inked pixel (alpha over half) of each has a painted pixel
/// (alpha over 16/255) of the other within `reach` pixels, and inside a
/// paint (a pixel whose eight neighbours both pictures cover fully, the
/// PNG's in one colour) their colours agree within `tolerance` per
/// channel. An independent rasterizer's antialiasing, its
/// unhinted glyph outlines against the renderer's hinted glyph raster (a
/// one-pixel stem can land as two faint rows) and SVG's butt caps differ
/// from the PNG by a pixel or so at edges; a missing, misplaced or
/// miscoloured part does not pass.
pub fn assert_same_picture(
    png: &renderer::RasterImage,
    file: &renderer::RasterImage,
    reach: u32,
    tolerance: u8,
    context: &str,
) {
    assert_eq!(
        (png.width, png.height),
        (file.width, file.height),
        "{context}: size"
    );
    let (w, h) = (png.width, png.height);
    if let Ok(dir) = std::env::var("FIGGY_PICTURE_DUMP") {
        let name: String = context
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        for (img, which) in [(png, "png"), (file, "file")] {
            let bytes = renderer::encode_png(img).expect("a PNG");
            std::fs::write(format!("{dir}/{name}.{which}.png"), bytes).expect("a dump");
        }
    }
    let inked = |img: &renderer::RasterImage, x: u32, y: u32| {
        img.rgba[((y * w + x) * 4 + 3) as usize] > 127
    };
    let painted =
        |img: &renderer::RasterImage, x: u32, y: u32| img.rgba[((y * w + x) * 4 + 3) as usize] > 16;
    let near = |img: &renderer::RasterImage, x: u32, y: u32, reach: u32| {
        (y.saturating_sub(reach)..=(y + reach).min(h - 1)).any(|py| {
            (x.saturating_sub(reach)..=(x + reach).min(w - 1)).any(|px| painted(img, px, py))
        })
    };
    // The inside of one paint: the pixel and its eight neighbours fully
    // covered in both pictures, the PNG's nine of one colour. A covered
    // pixel where two paints' edges meet mixes them by each rasterizer's
    // own coverage, so only an inside has one right colour.
    let inside = |x: u32, y: u32| {
        if x == 0 || y == 0 || x + 1 >= w || y + 1 >= h {
            return false;
        }
        let at = |px: u32, py: u32| ((py * w + px) * 4) as usize;
        let centre = at(x, y);
        (y - 1..=y + 1).all(|py| {
            (x - 1..=x + 1).all(|px| {
                let (i, j) = (at(px, py), at(px, py));
                png.rgba[i + 3] == 255
                    && file.rgba[j + 3] == 255
                    && (0..3).all(|k| png.rgba[i + k].abs_diff(png.rgba[centre + k]) <= tolerance)
            })
        })
    };
    // Counted, not stopped at the first: the PR reports every count, so a
    // small shift shows in the numbers before it fails.
    let (mut ink, mut compared) = (0usize, 0usize);
    let (mut outside, mut beyond_one) = (0usize, 0usize);
    let (mut off_colour, mut over_two) = (0usize, 0usize);
    let mut first: Option<String> = None;
    for y in 0..h {
        for x in 0..w {
            for (a, b, which) in [(png, file, "PNG"), (file, png, "file")] {
                if inked(a, x, y) {
                    if !near(b, x, y, reach) {
                        outside += 1;
                        first.get_or_insert_with(|| {
                            format!("the {which} inks ({x}, {y}) and the other paints nothing within {reach} px")
                        });
                    }
                    beyond_one += usize::from(!near(b, x, y, 1));
                }
            }
            ink += usize::from(inked(png, x, y));
            if inside(x, y) {
                let i = ((y * w + x) * 4) as usize;
                let d = (0..3)
                    .map(|k| png.rgba[i + k].abs_diff(file.rgba[i + k]))
                    .max()
                    .unwrap_or(0);
                if d > tolerance {
                    off_colour += 1;
                    first.get_or_insert_with(|| format!("the colour at ({x}, {y}) differs by {d}"));
                }
                over_two += usize::from(d > 2);
                compared += 1;
            }
        }
    }
    eprintln!(
        "picture {context}: {ink} inked px; outside {reach} px: {outside}, colour over {tolerance}/255: {off_colour} \
         (of {compared} compared); beyond 1 px: {beyond_one}, colour over 2/255: {over_two}"
    );
    assert!(
        outside == 0 && off_colour == 0,
        "{context}: {outside} px outside {reach} px, {off_colour} px over {tolerance}/255; first: {}",
        first.unwrap_or_default()
    );
    assert!(ink > 0, "{context}: the PNG draws nothing to compare");
    assert!(
        compared > 0,
        "{context}: no solid ink to compare colours on"
    );
}

/// `file` paints the translucent insides of `png` in the same colour and
/// alpha (#936): every pixel whose PNG alpha is translucent (20..=250) and
/// whose eight neighbours carry the same PNG colour and alpha within
/// `tolerance`, so a fill pattern's line cores over a see-through fill
/// count as well as the fill between them. `assert_same_picture` compares
/// colours only where both pictures are opaque.
#[allow(dead_code)]
pub fn assert_same_translucent(
    png: &renderer::RasterImage,
    file: &renderer::RasterImage,
    tolerance: u8,
    context: &str,
) {
    assert_eq!(
        (png.width, png.height),
        (file.width, file.height),
        "{context}: sizes"
    );
    let (w, h) = (png.width, png.height);
    let at = |x: u32, y: u32| ((y * w + x) * 4) as usize;
    let (mut compared, mut off) = (0usize, 0usize);
    let mut alphas = std::collections::BTreeSet::new();
    let mut first: Option<String> = None;
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let c = at(x, y);
            let a = png.rgba[c + 3];
            if !(20..=250).contains(&a) {
                continue;
            }
            let flat = (y - 1..=y + 1).all(|py| {
                (x - 1..=x + 1).all(|px| {
                    let i = at(px, py);
                    (0..4).all(|k| png.rgba[i + k].abs_diff(png.rgba[c + k]) <= 1)
                })
            });
            if !flat {
                continue;
            }
            compared += 1;
            alphas.insert(a);
            let d = (0..4)
                .map(|k| png.rgba[c + k].abs_diff(file.rgba[c + k]))
                .max()
                .unwrap_or(0);
            if d > tolerance {
                off += 1;
                first.get_or_insert_with(|| {
                    format!(
                        "({x}, {y}): PNG {:?}, file {:?}",
                        &png.rgba[c..c + 4],
                        &file.rgba[c..c + 4]
                    )
                });
            }
        }
    }
    eprintln!(
        "translucent {context}: {compared} px compared, {off} over {tolerance}/255, PNG alphas {alphas:?}"
    );
    assert!(compared > 0, "{context}: no translucent inside to compare");
    assert!(
        off == 0,
        "{context}: {off} px over {tolerance}/255; first: {}",
        first.unwrap_or_default()
    );
}

/// How far `file`'s colours lie from `png`'s inside solid ink: over every
/// pixel whose eight neighbours are opaque in both pictures and within 12
/// steps of it in the PNG (an inside, not an edge between paints), the largest
/// channel difference per pixel, as `(mean, 99.9th percentile, maximum)`
/// in 1/255 steps, with the count of pixels compared. Unlike
/// `assert_same_picture` it compares textured insides too, so a material
/// written as one colour shows how far its texture was from it.
#[allow(dead_code)]
pub fn solid_colour_difference(
    png: &renderer::RasterImage,
    file: &renderer::RasterImage,
) -> (f64, u8, u8, usize) {
    assert_eq!((png.width, png.height), (file.width, file.height));
    let (w, h) = (png.width, png.height);
    let at = |x: u32, y: u32| ((y * w + x) * 4) as usize;
    let mut counts = [0usize; 256];
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let centre = at(x, y);
            let solid = (y - 1..=y + 1).all(|py| {
                (x - 1..=x + 1).all(|px| {
                    let i = at(px, py);
                    png.rgba[i + 3] == 255
                        && file.rgba[i + 3] == 255
                        && (0..3).all(|k| png.rgba[i + k].abs_diff(png.rgba[centre + k]) <= 12)
                })
            });
            if solid {
                let i = at(x, y);
                let d = (0..3)
                    .map(|k| png.rgba[i + k].abs_diff(file.rgba[i + k]))
                    .max()
                    .unwrap_or(0);
                counts[usize::from(d)] += 1;
            }
        }
    }
    let n: usize = counts.iter().sum();
    let sum: usize = counts.iter().enumerate().map(|(d, c)| d * c).sum();
    let mut seen = 0usize;
    let mut p999 = 0u8;
    for (d, c) in counts.iter().enumerate() {
        seen += c;
        if seen * 1000 >= n * 999 {
            p999 = d as u8;
            break;
        }
    }
    let max = counts.iter().rposition(|&c| c > 0).unwrap_or(0) as u8;
    (sum as f64 / n.max(1) as f64, p999, max, n)
}

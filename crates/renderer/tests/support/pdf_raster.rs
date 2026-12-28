//! A test-side rasterizer of the PDF the vector export writes (#752,
//! phase 6): it paints the content stream's operators, in order, with
//! tiny-skia, independently of the renderer's writers, as `svg_raster.rs`
//! paints the SVG. The vector marks tests compare its picture of a file
//! with the PNG export of the same document.
//!
//! It reads the subset `vector_export/pdf.rs` writes, in the page's pixel
//! space (the page transform, the stream's first `cm`, is the one from
//! pixels to points): `q` / `Q`, `cm`, `m` `l` `c` `h` `re`, `f` and `S`,
//! `W n` / `W* n` clips (a rectangle hard-edged as `svg_raster.rs` clips
//! one, a path antialiased; each clip applies to every element after it,
//! as a PDF viewer clips), `rg` / `RG`, `gs` (an ExtGState of one alpha
//! byte), `w`, `J` / `j` (0 or 1), `M`, `d`, and `Do` of an image with its
//! soft mask or of a form, a transparency group (an emphasis pass), painted
//! as a layer and put through the clip once.
#![allow(dead_code)]

use tiny_skia::{
    FillRule, LineCap, LineJoin, Mask, Paint, PathBuilder, Pixmap, PixmapPaint, Stroke, StrokeDash,
    Transform,
};

use super::pdf_structure::PdfFile;

/// The graphics state the operators set.
#[derive(Clone)]
struct State {
    ctm: Transform,
    fill: [u8; 3],
    stroke: [u8; 3],
    alpha: u8,
    width: f32,
    cap: LineCap,
    join: LineJoin,
    dash: Option<(Vec<f32>, f32)>,
    clip: Option<Mask>,
    /// The fill pattern `scn` set (#790), until a colour replaces it.
    pattern: Option<String>,
}

fn rgb(v: &[f32]) -> [u8; 3] {
    [0, 1, 2].map(|k| (v[k] * 255.0).round() as u8)
}

/// Paint `file`'s page into straight RGBA of `size` pixels.
pub fn rasterize(file: &PdfFile, size: (u32, u32)) -> renderer::RasterImage {
    let (width, height) = size;
    let mut page = Pixmap::new(width, height).expect("a pixmap");
    let state = State {
        ctm: Transform::identity(),
        fill: [0; 3],
        stroke: [0; 3],
        alpha: 255,
        width: 1.0,
        cap: LineCap::Butt,
        join: LineJoin::Miter,
        dash: None,
        clip: None,
        pattern: None,
    };
    paint(file, &file.content, state, &mut page, true);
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

/// Paint `content` from `state` into `page`. A form (a transparency
/// group) is painted into a layer of its own from the state at its `Do`,
/// at alpha 1 and without the clip, then put onto `page` through the clip
/// at the state's alpha. `page_stream` says whether `content` starts with
/// the page transform.
fn paint(file: &PdfFile, content: &[u8], mut state: State, page: &mut Pixmap, page_stream: bool) {
    let (width, height) = (page.width(), page.height());
    let text = std::str::from_utf8(content).expect("an ASCII content stream");
    let tokens: Vec<&str> = text.split_whitespace().collect();
    let mut saved: Vec<State> = Vec::new();
    let mut operands: Vec<f32> = Vec::new();
    let mut dash: Vec<f32> = Vec::new();
    let mut in_dash = false;
    let mut name: Option<&str> = None;
    let mut path = PathBuilder::new();
    // Whether the path being built is only `re` rectangles.
    let mut rects_only = true;
    let mut first_cm = page_stream;
    for t in tokens {
        if let Some(rest) = t.strip_prefix('[') {
            in_dash = true;
            dash.clear();
            if let Some(v) = rest.trim_end_matches(']').parse::<f32>().ok() {
                dash.push(v);
            }
            if rest.ends_with(']') {
                in_dash = false;
            }
            continue;
        }
        if in_dash {
            if let Ok(v) = t.trim_end_matches(']').parse::<f32>() {
                dash.push(v);
            }
            in_dash = !t.ends_with(']');
            continue;
        }
        if let Ok(v) = t.parse::<f32>() {
            operands.push(v);
            continue;
        }
        if let Some(n) = t.strip_prefix('/') {
            name = Some(n);
            continue;
        }
        let o = &operands;
        match t {
            "cm" => {
                if first_cm {
                    // Pixels onto the page: the raster stays in pixels.
                    first_cm = false;
                } else {
                    let m = Transform::from_row(o[0], o[1], o[2], o[3], o[4], o[5]);
                    state.ctm = state.ctm.pre_concat(m);
                }
            }
            "q" => saved.push(state.clone()),
            "Q" => state = saved.pop().expect("balanced saves"),
            "m" => {
                path.move_to(o[0], o[1]);
                rects_only = false;
            }
            "l" => path.line_to(o[0], o[1]),
            "c" => path.cubic_to(o[0], o[1], o[2], o[3], o[4], o[5]),
            "h" => path.close(),
            "re" => {
                if let Some(r) = tiny_skia::Rect::from_xywh(o[0], o[1], o[2], o[3]) {
                    path.push_rect(r);
                }
            }
            "W" | "W*" => {
                let rule = if t == "W" {
                    FillRule::Winding
                } else {
                    FillRule::EvenOdd
                };
                let built = std::mem::replace(&mut path, PathBuilder::new());
                let mut mask = state.clip.take().unwrap_or_else(|| {
                    let mut m = Mask::new(width, height).expect("a clip mask");
                    m.fill_path(
                        &PathBuilder::from_rect(
                            tiny_skia::Rect::from_xywh(0.0, 0.0, width as f32, height as f32)
                                .expect("a page rect"),
                        ),
                        FillRule::Winding,
                        false,
                        Transform::identity(),
                    );
                    m
                });
                match built.finish() {
                    Some(p) => mask.intersect_path(&p, rule, !rects_only, state.ctm),
                    None => mask.clear(),
                }
                state.clip = Some(mask);
                rects_only = true;
            }
            "n" => {
                path = PathBuilder::new();
                rects_only = true;
            }
            "f" | "S" => {
                let built = std::mem::replace(&mut path, PathBuilder::new());
                rects_only = true;
                let Some(p) = built.finish() else {
                    operands.clear();
                    continue;
                };
                let mut paint = Paint {
                    anti_alias: true,
                    ..Paint::default()
                };
                let c = if t == "f" { state.fill } else { state.stroke };
                paint.set_color_rgba8(c[0], c[1], c[2], state.alpha);
                if let (Some(name), "f") = (&state.pattern, t) {
                    fill_pattern(file, &file.patterns[name], &p, &state, page, page_stream);
                } else if t == "f" {
                    page.fill_path(
                        &p,
                        &paint,
                        FillRule::Winding,
                        state.ctm,
                        state.clip.as_ref(),
                    );
                } else {
                    let stroke = Stroke {
                        width: state.width,
                        line_cap: state.cap,
                        line_join: state.join,
                        dash: state
                            .dash
                            .as_ref()
                            .and_then(|(d, o)| StrokeDash::new(d.clone(), *o)),
                        ..Stroke::default()
                    };
                    page.stroke_path(&p, &paint, &stroke, state.ctm, state.clip.as_ref());
                }
            }
            "rg" => {
                state.fill = rgb(o);
                state.pattern = None;
            }
            "cs" => assert_eq!(name.take(), Some("Pattern"), "a pattern colour space"),
            "scn" => state.pattern = Some(name.take().expect("a named pattern").to_owned()),
            "RG" => state.stroke = rgb(o),
            "gs" => {
                let n = name.take().expect("a named ExtGState");
                state.alpha = n
                    .strip_prefix('A')
                    .expect("an alpha state")
                    .parse()
                    .unwrap();
            }
            "w" => state.width = o[0],
            "J" => {
                state.cap = if o[0] == 1.0 {
                    LineCap::Round
                } else {
                    LineCap::Butt
                }
            }
            "j" => {
                state.join = if o[0] == 1.0 {
                    LineJoin::Round
                } else {
                    LineJoin::Miter
                }
            }
            "M" => {}
            "d" => {
                state.dash = (!dash.is_empty()).then(|| (dash.clone(), o[0]));
                dash.clear();
            }
            "Do" if name.is_some_and(|n| n.starts_with("Fm")) => {
                let n = name.take().expect("a named form");
                let form = &file.forms[n];
                let mut layer = Pixmap::new(width, height).expect("a layer");
                let inner = State {
                    alpha: 255,
                    clip: None,
                    ..state.clone()
                };
                paint(file, form, inner, &mut layer, false);
                page.draw_pixmap(
                    0,
                    0,
                    layer.as_ref(),
                    &PixmapPaint {
                        opacity: f32::from(state.alpha) / 255.0,
                        ..PixmapPaint::default()
                    },
                    Transform::identity(),
                    state.clip.as_ref(),
                );
            }
            "Do" => {
                let n = name.take().expect("a named image");
                let image = &file.images[n];
                let mut pixmap = Pixmap::new(image.width, image.height).expect("an image");
                for (px, c) in pixmap
                    .pixels_mut()
                    .iter_mut()
                    .zip(image.rgba.chunks_exact(4))
                {
                    *px = tiny_skia::ColorU8::from_rgba(c[0], c[1], c[2], c[3]).premultiply();
                }
                // The unit square, its first row on top, under the CTM.
                let (w, h) = (image.width as f32, image.height as f32);
                let at = state.ctm.pre_concat(Transform::from_row(
                    1.0 / w,
                    0.0,
                    0.0,
                    -1.0 / h,
                    0.0,
                    1.0,
                ));
                page.draw_pixmap(
                    0,
                    0,
                    pixmap.as_ref(),
                    &PixmapPaint::default(),
                    at,
                    state.clip.as_ref(),
                );
            }
            other => panic!("unexpected operator {other}"),
        }
        operands.clear();
    }
    assert!(saved.is_empty(), "unbalanced saves");
}

/// Fill `p` with the tiling pattern `pattern` (#790): its cell content
/// painted once into a cell picture, tiled through its matrix. The matrix
/// maps the cell to the default space where it paints: the page's points
/// in the page's stream (onto pixels through the page transform's
/// inverse), pixels in a form's.
fn fill_pattern(
    file: &PdfFile,
    pattern: &super::pdf_structure::PdfPattern,
    p: &tiny_skia::Path,
    state: &State,
    page: &mut Pixmap,
    page_stream: bool,
) {
    use super::svg_raster::{Cell, fill_tiled};
    let mut cell = Cell::new(pattern.size);
    let inner = State {
        ctm: cell.transform(),
        alpha: 255,
        clip: None,
        pattern: None,
        ..state.clone()
    };
    paint(file, &pattern.content, inner, &mut cell.pixmap, false);
    let m = pattern.matrix;
    let (origin, unit) = if page_stream {
        let (w, h) = (page.width() as f32, page.height() as f32);
        let (sx, sy) = (file.page[0] / w, file.page[1] / h);
        assert!(m[1] == 0.0 && m[2] == 0.0 && (m[0] - sx).abs() < 1e-3 && (m[3] + sy).abs() < 1e-3);
        ([m[4] / sx, (file.page[1] - m[5]) / sy], 1.0)
    } else {
        assert!(m[0] == 1.0 && m[1] == 0.0 && m[2] == 0.0 && m[3] == 1.0);
        ([m[4], m[5]], 1.0)
    };
    fill_tiled(page, p, state.ctm, state.clip.as_ref(), &cell, origin, unit);
}

/// The PDF export of `chart` with data marks at `scale`, painted, after
/// checking that it embeds as many images as the SVG export `svg` of the
/// same document (the chrome's, never a data image).
pub fn marks_picture(
    r: &mut renderer::Renderer,
    chart: &renderer::Chart,
    series: &[renderer::SeriesConfig],
    scale: f32,
    svg: &str,
    size: (u32, u32),
) -> renderer::RasterImage {
    use super::test_gpu::BlockOn as _;
    let pdf = r
        .export_pdf(
            renderer::ExportSource::Chart { chart, series },
            renderer::ExportOptions::document(scale).with_vector_data(renderer::VectorData::Marks),
        )
        .block_on()
        .expect("PDF export");
    let file = super::pdf_structure::read(&pdf);
    assert_eq!(
        file.images.len(),
        svg.matches("<image").count(),
        "{scale}x: the PDF embeds the SVG's images only"
    );
    rasterize(&file, size)
}

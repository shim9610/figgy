//! Text written as text in the PDF and SVG exports (#793,
//! `VectorText::Text`).
//!
//! - Each face is embedded as a subset (TrueType `FontFile2` or bare CFF
//!   `FontFile3`) behind a Type0 font with a `ToUnicode` CMap: the content's
//!   `Tj` codes, read through the CMaps in content order, spell the chart's
//!   labels, Hangul and a CFF face included.
//! - Every glyph is shown at the pen the outlines export writes it at (the
//!   recorded `WrittenPart::Glyph` pens, in order, at 1x and 2x).
//! - The default (`Outlines`) bytes are the bytes an export without the
//!   option writes, with no font.
//! - The SVG writes `<text>` runs with an `x` and a `y` per character at
//!   the same pens; with `embed_fonts` each face is an `@font-face` web
//!   font whose `cmap` maps every character the runs show, without it the
//!   runs name the face's family.
//! - A character no face draws is drawn with the primary face's `.notdef`
//!   glyph: that glyph stays an outline, as in the outlines export, and
//!   never becomes text the file cannot map (CID 0 in a PDF, a character
//!   a viewer would draw from another font in an SVG).
//! - The scene draws every character from a registered or bundled face,
//!   so the result does not depend on the machine's system fonts.
//! - Faces that may not be embedded: `vector_text_restricted.rs`.
#![cfg(not(target_arch = "wasm32"))]
#![cfg(feature = "vector-text")]

use std::collections::BTreeMap;

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/pdf_structure.rs"]
mod pdf_structure;
#[path = "support/vector_text_scene.rs"]
mod scene;
#[path = "support/svg_parts.rs"]
mod svg_parts;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{SCALES, fresh_gpu as gpu};

use renderer::{ExportOptions, ExportSource, VectorText, WrittenPart, written_document_parts};

use scene::{TITLE, X_TITLE, chart, pdf, renderer, text, titled};

/// A ToUnicode CMap's `bfchar` entries: code to text.
fn cmap(stream: &[u8]) -> BTreeMap<u16, String> {
    let s = String::from_utf8(pdf_structure::inflate(stream)).unwrap();
    let mut map = BTreeMap::new();
    for line in s.lines() {
        let Some((code, text)) = line.strip_prefix('<').and_then(|l| l.split_once("> <")) else {
            continue;
        };
        let Some(text) = text.strip_suffix('>') else {
            continue;
        };
        let units: Vec<u16> = (0..text.len())
            .step_by(4)
            .map(|i| u16::from_str_radix(&text[i..i + 4], 16).unwrap())
            .collect();
        map.insert(
            u16::from_str_radix(code, 16).unwrap(),
            String::from_utf16(&units).unwrap(),
        );
    }
    map
}

fn reference(dict: &str, key: &str) -> u32 {
    let at = dict.find(key).unwrap_or_else(|| panic!("{key} in {dict}")) + key.len();
    dict[at..]
        .trim_start()
        .split(' ')
        .next()
        .unwrap()
        .parse()
        .unwrap()
}

/// The text the content shows, in content order, and each glyph's pen (the
/// `Tm` translation).
fn shown_text(file: &pdf_structure::PdfFile) -> (String, Vec<[f32; 2]>) {
    let page = file
        .objects
        .values()
        .find(|o| o.dict.contains("/Type /Page "))
        .unwrap();
    let fonts = &page.dict[page.dict.find("/Font <<").expect("a font resource") + 8..];
    let fonts = &fonts[..fonts.find(">>").unwrap()];
    let mut maps = BTreeMap::new();
    for entry in fonts.split('/').filter(|s| !s.trim().is_empty()) {
        let (name, target) = entry.trim().split_once(' ').unwrap();
        let number: u32 = target.split(' ').next().unwrap().parse().unwrap();
        let font = &file.objects[&number];
        assert!(font.dict.contains("/Subtype /Type0") && font.dict.contains("/Identity-H"));
        let cid_font = &file.objects[&reference(&font.dict, "/DescendantFonts [")];
        let descriptor = &file.objects[&reference(&cid_font.dict, "/FontDescriptor")];
        let bbox = &descriptor.dict[descriptor.dict.find("/FontBBox [").unwrap() + 11..];
        let bbox: Vec<f32> = bbox[..bbox.find(']').unwrap()]
            .split(' ')
            .map(|v| v.parse().unwrap())
            .collect();
        assert!(
            bbox.len() == 4 && bbox[0] < bbox[2] && bbox[1] < bbox[3],
            "{bbox:?}"
        );
        if cid_font.dict.contains("/CIDFontType2") {
            let program = &file.objects[&reference(&descriptor.dict, "/FontFile2")];
            assert!(program.dict.contains("/Length1"));
        } else {
            assert!(cid_font.dict.contains("/CIDFontType0"));
            let program = &file.objects[&reference(&descriptor.dict, "/FontFile3")];
            assert!(program.dict.contains("/Subtype /CIDFontType0C"));
        }
        let unicode = &file.objects[&reference(&font.dict, "/ToUnicode")];
        maps.insert(name.to_owned(), cmap(unicode.stream.as_ref().unwrap()));
    }
    let content = String::from_utf8_lossy(&file.content);
    let mut text = String::new();
    let mut pens = Vec::new();
    let mut font = String::new();
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("BT /") {
            font = rest.split(' ').next().unwrap().to_owned();
            continue;
        }
        let Some(tm) = line
            .strip_suffix(" Tj ET")
            .or_else(|| line.strip_suffix(" Tj 0 Tr"))
        else {
            continue;
        };
        let (matrix, code) = tm.rsplit_once(" Tm <").unwrap();
        let fill = line.ends_with(" Tj ET");
        let m: Vec<f32> = matrix.split(' ').map(|v| v.parse().unwrap()).collect();
        assert_eq!(&m[..4], &[1.0, 0.0, 0.0, -1.0]);
        if fill {
            let code = u16::from_str_radix(code.trim_end_matches('>'), 16).unwrap();
            text.push_str(&maps[&font][&code]);
            pens.push([m[4], m[5]]);
        }
    }
    (text, pens)
}

#[test]
fn labels_are_written_as_text_at_their_pens() {
    let gpu = gpu();
    let mut r = renderer(&gpu);
    let chart = chart("");
    for scale in SCALES {
        let bytes = pdf(&mut r, &chart, text(scale)).unwrap();
        let file = pdf_structure::read(&bytes);
        let (shown, pens) = shown_text(&file);
        assert!(shown.contains(TITLE), "{shown:?}");
        assert!(shown.contains(X_TITLE), "{shown:?}");
        assert!(file.content.windows(3).any(|w| w == b"Tj "));

        // Every glyph at its recorded pen, in order.
        let mut recorded = Vec::new();
        written_document_parts(&chart, &[], scale, &mut |part| {
            if let WrittenPart::Glyph(pen) = part {
                recorded.push(pen);
            }
        })
        .unwrap();
        assert_eq!(pens.len(), recorded.len(), "scale {scale}");
        for (shown, recorded) in pens.iter().zip(&recorded) {
            assert!(
                (shown[0] - recorded[0]).abs() <= 0.001 && (shown[1] - recorded[1]).abs() <= 0.001,
                "{shown:?} vs {recorded:?} at scale {scale}"
            );
        }
    }
}

/// A noncharacter no face maps: the title's primary face draws its
/// `.notdef` glyph for it, on every machine.
const UNDRAWN: char = '\u{10FFFF}';

#[test]
fn a_character_no_face_draws_stays_an_outline() {
    let gpu = gpu();
    let mut r = renderer(&gpu);
    let title = format!("A{UNDRAWN}B");
    let chart = titled("", &title);
    for scale in SCALES {
        let mut recorded = 0;
        written_document_parts(&chart, &[], scale, &mut |part| {
            if let WrittenPart::Glyph(_) = part {
                recorded += 1;
            }
        })
        .unwrap();
        let bytes = pdf(&mut r, &chart, text(scale)).unwrap();
        let file = pdf_structure::read(&bytes);
        let (shown, pens) = shown_text(&file);
        assert!(
            shown.contains("AB") && !shown.contains(UNDRAWN),
            "{shown:?}"
        );
        assert_eq!(pens.len(), recorded - 1, "the .notdef glyph is not text");
        assert!(!String::from_utf8_lossy(&file.content).contains("<0000> Tj"));

        let svg = r
            .export_svg(ExportSource::chart(&chart, &[]), text(scale))
            .block_on()
            .unwrap();
        let runs = svg_runs(&svg);
        let shown: String = runs.iter().map(|(_, c, _)| c.as_str()).collect();
        assert!(
            shown.contains("AB") && !shown.contains(UNDRAWN),
            "{shown:?}"
        );
        assert_eq!(shown.chars().count(), recorded - 1);
    }
}

#[test]
fn outlines_stay_the_default_bytes() {
    let gpu = gpu();
    let mut r = renderer(&gpu);
    let chart = chart("");
    for scale in SCALES {
        let plain = pdf(&mut r, &chart, ExportOptions::document(scale)).unwrap();
        let outlines = pdf(
            &mut r,
            &chart,
            ExportOptions::document(scale).with_text(VectorText::Outlines),
        )
        .unwrap();
        assert!(plain == outlines);
        assert!(!plain.windows(5).any(|w| w == b"/Font"));
    }
}

/// Each `<text>` run of an SVG: its font family, its characters and their
/// pens.
fn svg_runs(svg: &str) -> Vec<(String, String, Vec<[f32; 2]>)> {
    let attr = |tag: &str, name: &str| -> String {
        let at = tag.find(&format!(" {name}=\"")).unwrap() + name.len() + 3;
        tag[at..at + tag[at..].find('"').unwrap()].to_owned()
    };
    let mut runs = Vec::new();
    let mut rest = svg;
    while let Some(at) = rest.find("<text ") {
        rest = &rest[at..];
        let close = rest.find('>').unwrap();
        let tag = &rest[..close];
        let end = rest.find("</text>").unwrap();
        let chars = rest[close + 1..end]
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&amp;", "&");
        let numbers =
            |s: String| -> Vec<f32> { s.split(' ').map(|v| v.parse().unwrap()).collect() };
        let (xs, ys) = (numbers(attr(tag, "x")), numbers(attr(tag, "y")));
        assert_eq!(xs.len(), chars.chars().count());
        assert_eq!(ys.len(), xs.len());
        runs.push((
            attr(tag, "font-family"),
            chars,
            xs.into_iter().zip(ys).map(|(x, y)| [x, y]).collect(),
        ));
        rest = &rest[end..];
    }
    runs
}

#[test]
fn the_svg_writes_runs_at_their_pens_with_web_fonts() {
    let gpu = gpu();
    let mut r = renderer(&gpu);
    let chart = chart("");
    for scale in SCALES {
        for embed in [true, false] {
            let svg = r
                .export_svg(
                    ExportSource::chart(&chart, &[]),
                    ExportOptions::document(scale)
                        .with_text(VectorText::Text { embed_fonts: embed }),
                )
                .block_on()
                .unwrap();
            let runs = svg_runs(&svg);
            let shown: String = runs.iter().map(|(_, c, _)| c.as_str()).collect();
            assert!(shown.contains(TITLE), "{shown:?}");
            assert!(shown.contains(X_TITLE), "{shown:?}");
            let mut recorded = Vec::new();
            written_document_parts(&chart, &[], scale, &mut |part| {
                if let WrittenPart::Glyph(pen) = part {
                    recorded.push(pen);
                }
            })
            .unwrap();
            let pens: Vec<[f32; 2]> = runs.iter().flat_map(|(_, _, p)| p.clone()).collect();
            assert_eq!(pens.len(), recorded.len(), "scale {scale}");
            for (shown, recorded) in pens.iter().zip(&recorded) {
                assert!(
                    (shown[0] - recorded[0]).abs() <= 0.001
                        && (shown[1] - recorded[1]).abs() <= 0.001,
                    "{shown:?} vs {recorded:?} at scale {scale}"
                );
            }
            if !embed {
                assert!(!svg.contains("@font-face"));
                assert!(runs.iter().any(|(f, _, _)| f == "Noto Sans KR"), "{runs:?}");
                continue;
            }
            // Each run's face is an embedded web font whose cmap maps every
            // character of the run to a glyph.
            for (family, chars, _) in &runs {
                let k: usize = family.strip_prefix("figgy-f").unwrap().parse().unwrap();
                let at = svg
                    .find(&format!("font-family:\"figgy-f{k}\";src:url(data:font/"))
                    .unwrap();
                let data = &svg[at..];
                let data = &data[data.find("base64,").unwrap() + 7..];
                let data = decode_base64(&data[..data.find(')').unwrap()]);
                let font = read_fonts::FontRef::new(&data).expect("a web font");
                use read_fonts::TableProvider as _;
                let cmap = font.cmap().expect("a cmap");
                assert!(font.os2().is_ok() && font.hhea().is_ok() && font.maxp().is_ok());
                for ch in chars.chars() {
                    assert!(
                        cmap.map_codepoint(ch).is_some_and(|g| g.to_u32() != 0),
                        "{ch:?} in {family}"
                    );
                }
            }
        }
    }
}

fn decode_base64(s: &str) -> Vec<u8> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        _ => 63,
    };
    let bytes: Vec<u8> = s.bytes().filter(|c| *c != b'=').collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            n |= u32::from(value(*c)) << (18 - 6 * i);
        }
        out.extend_from_slice(&n.to_be_bytes()[1..chunk.len()]);
    }
    out
}

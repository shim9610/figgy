//! Text written as text in the PDF export (#793, `VectorText::Text`).
//!
//! - Each face is embedded as a subset (TrueType `FontFile2` or bare CFF
//!   `FontFile3`) behind a Type0 font with a `ToUnicode` CMap: the content's
//!   `Tj` codes, read through the CMaps in content order, spell the chart's
//!   labels, Hangul and a CFF face included.
//! - Every glyph is shown at the pen the outlines export writes it at (the
//!   recorded `WrittenPart::Glyph` pens, in order, at 1x and 2x).
//! - The default (`Outlines`) bytes are the bytes an export without the
//!   option writes, with no font.
//! - A face whose OS/2 `fsType` forbids embedding fails the export with
//!   `FontEmbeddingRestricted`; the SVG export refuses the mode.
#![cfg(not(target_arch = "wasm32"))]
#![cfg(feature = "vector-text")]

use std::collections::BTreeMap;

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/pdf_structure.rs"]
mod pdf_structure;
#[path = "support/svg_parts.rs"]
mod svg_parts;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{SCALES, fresh_gpu as gpu};

use renderer::config::ChartTitleOptions;
use renderer::text::RichText;
use renderer::{
    Chart, Color, Config, ExportOptions, ExportSource, FiggyError, Renderer, VectorText,
    WrittenPart, written_document_parts,
};

const POOL_BYTES: u64 = 16 * 1024 * 1024;

fn renderer(gpu: &renderer::RendererDevice) -> Renderer {
    Renderer::try_new(gpu.clone(), wgpu::TextureFormat::Rgba8Unorm, POOL_BYTES).expect("renderer")
}

const TITLE: &str = "Résumé 한글 Ω";
const X_TITLE: &str = "Time (s)";

/// A chart whose title is drawn with a TrueType face that has Hangul and
/// whose x axis title with a CFF face.
fn chart(title_font: &str) -> Chart {
    let korean = renderer::register_font_bytes(
        include_bytes!("../../web/tests/fonts/NotoSansKR-Subset.ttf").to_vec(),
    )
    .unwrap();
    let pen =
        renderer::register_font_bytes(include_bytes!("../fonts/DewdropPen-Regular.otf").to_vec())
            .unwrap();
    let mut config = Config::default();
    let family = if title_font.is_empty() {
        korean[0].as_str()
    } else {
        title_font
    };
    let mut title = ChartTitleOptions::new();
    title.text = RichText::plain(TITLE, Color::BLACK, 20.0, family);
    title.visible = true;
    config.chart_title = title;
    config.bottom_x.title_option.text =
        RichText::plain(X_TITLE, Color::BLACK, 14.0, pen[0].as_str());
    config.bottom_x.title_option.visible = true;
    Chart::new(config)
}

fn pdf(r: &mut Renderer, chart: &Chart, options: ExportOptions) -> renderer::Result<Vec<u8>> {
    r.export_pdf(ExportSource::chart(chart, &[]), options)
        .block_on()
}

fn text(scale: f32) -> ExportOptions {
    ExportOptions::document(scale).with_text(VectorText::Text { embed_fonts: true })
}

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

/// Liberation Sans renamed "Restricted Sans" (both are ten letters, so the
/// name table keeps its offsets) with an OS/2 `fsType` of 2.
fn restricted_face() -> Vec<u8> {
    let mut font = include_bytes!("../fonts/LiberationSans-Regular.ttf").to_vec();
    let replace = |font: &mut Vec<u8>, from: &[u8], to: &[u8]| {
        let mut i = 0;
        while i + from.len() <= font.len() {
            if &font[i..i + from.len()] == from {
                font[i..i + from.len()].copy_from_slice(to);
                i += from.len();
            } else {
                i += 1;
            }
        }
    };
    let utf16 = |s: &str| {
        s.encode_utf16()
            .flat_map(u16::to_be_bytes)
            .collect::<Vec<u8>>()
    };
    replace(&mut font, b"Liberation", b"Restricted");
    replace(&mut font, &utf16("Liberation"), &utf16("Restricted"));
    let tables = u16::from_be_bytes([font[4], font[5]]) as usize;
    let os2 = (0..tables)
        .map(|k| 12 + 16 * k)
        .find(|&at| &font[at..at + 4] == b"OS/2")
        .unwrap();
    let offset = u32::from_be_bytes(font[os2 + 8..os2 + 12].try_into().unwrap()) as usize;
    font[offset + 8..offset + 10].copy_from_slice(&2u16.to_be_bytes());
    font
}

#[test]
fn a_face_that_may_not_be_embedded_fails_the_export() {
    let gpu = gpu();
    let mut r = renderer(&gpu);
    let families = renderer::register_font_bytes(restricted_face()).unwrap();
    assert_eq!(families, ["Restricted Sans"]);
    let chart = chart("Restricted Sans");
    for scale in SCALES {
        match pdf(&mut r, &chart, text(scale)) {
            Err(FiggyError::FontEmbeddingRestricted { family }) => {
                assert_eq!(family, "Restricted Sans")
            }
            other => panic!("{:?}", other.map(|b| b.len())),
        }
        // Outlines need no embedding.
        assert!(pdf(&mut r, &chart, ExportOptions::document(scale)).is_ok());
    }
}

#[test]
fn the_svg_export_refuses_text_mode() {
    let gpu = gpu();
    let mut r = renderer(&gpu);
    let chart = chart("");
    let svg = r
        .export_svg(ExportSource::chart(&chart, &[]), text(1.0))
        .block_on();
    assert!(matches!(svg, Err(FiggyError::VectorTextUnsupported { .. })));
}

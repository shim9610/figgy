//! A face whose OS/2 `fsType` forbids embedding (#793): the PDF export
//! and the SVG export with `embed_fonts` fail with
//! `FontEmbeddingRestricted`; outlines, and an SVG that only names the face,
//! do not. Its own binary: the registered face is process-wide and would
//! draw the other tests' labels.
#![cfg(not(target_arch = "wasm32"))]
#![cfg(feature = "vector-text")]

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/vector_text_scene.rs"]
mod scene;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{SCALES, fresh_gpu as gpu};
use scene::{chart, pdf, renderer, text};

use renderer::{ExportOptions, ExportSource, FiggyError, Renderer, VectorText};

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
fn a_restricted_face_fails_the_embedding_svg_only() {
    let gpu = gpu();
    let mut r = renderer(&gpu);
    renderer::register_font_bytes(restricted_face()).unwrap();
    let chart = chart("Restricted Sans");
    let export = |r: &mut Renderer, embed| {
        r.export_svg(
            ExportSource::chart(&chart, &[]),
            ExportOptions::document(1.0).with_text(VectorText::Text { embed_fonts: embed }),
        )
        .block_on()
    };
    assert!(matches!(
        export(&mut r, true),
        Err(FiggyError::FontEmbeddingRestricted { .. })
    ));
    // Naming a face embeds nothing.
    assert!(
        export(&mut r, false)
            .unwrap()
            .contains("font-family=\"Restricted Sans\"")
    );
}

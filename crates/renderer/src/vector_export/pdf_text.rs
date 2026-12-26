//! Text written as text in the PDF export (#793, `VectorText::Text`).
//!
//! Each face a document's text uses is embedded once, cut to the glyphs the
//! page draws by `subsetter`, as a composite (Type0) font with the
//! `Identity-H` encoding: a glyph's code is its CID, which is its glyph id
//! in the subset (`subsetter` numbers the kept glyphs from 1 and makes CIDs
//! equal those ids for TrueType and CFF faces alike). A `ToUnicode` CMap
//! maps each CID back to the character the placement drew it for, so a
//! reader selects, searches and copies the text. A glyph is shown at the
//! pen the layout computed, one `Tj` each: no position is left to the
//! reader's metrics.
//!
//! The CPU keeps, per face used, the glyph remapper and one character per
//! kept glyph: sized by the distinct glyphs the page draws, not by any
//! data.

use read_fonts::TableProvider as _;
use read_fonts::types::Tag;
use subsetter::GlyphRemapper;
use swash::FontRef;

use std::io::Write as _;

use super::pdf::{PdfOut, push_num, put};
use crate::error::{FiggyError, Result};

/// The OS/2 `fsType` bits that forbid embedding: restricted licence (the
/// low nibble 2) and bitmap embedding only (bit 9).
fn embedding_restricted(fs_type: u16) -> bool {
    fs_type & 0x000F == 0x0002 || fs_type & 0x0200 != 0
}

/// One face the page's text uses.
struct PdfFace {
    data: &'static [u8],
    /// The face's index in its file (a collection holds several).
    index: u32,
    remapper: GlyphRemapper,
    /// The character drawn with each kept glyph, by CID (index 0, the
    /// `.notdef` glyph, is unused).
    chars: Vec<char>,
    /// Each kept glyph's advance, by CID, in thousandths of an em.
    widths: Vec<f32>,
}

/// The faces the page's text uses, and the first that may not be embedded.
#[derive(Default)]
pub(crate) struct PdfFonts {
    faces: Vec<PdfFace>,
    error: Option<FiggyError>,
}

/// The index of the face at table directory `offset` in its file `data`:
/// 0 unless the file is a collection.
fn face_index(data: &[u8], offset: u32) -> Option<u32> {
    if data.get(..4) != Some(b"ttcf") {
        return Some(0);
    }
    let count = u32::from_be_bytes(data.get(8..12)?.try_into().ok()?);
    (0..count).find(|k| {
        let at = 12 + 4 * *k as usize;
        data.get(at..at + 4)
            .and_then(|b| b.try_into().ok())
            .map(u32::from_be_bytes)
            == Some(offset)
    })
}

/// The face's family name, for an error.
fn family_name(font: FontRef<'_>) -> String {
    font.localized_strings()
        .find_by_id(swash::StringId::Family, None)
        .map(|s| s.chars().collect())
        .unwrap_or_default()
}

impl PdfFonts {
    /// The font (its resource index) and the CID that draw glyph `glyph`
    /// of `font` as `ch`. `None` when the face may not be embedded or
    /// cannot be read: the error is kept for [`Self::take_error`] and the
    /// glyph is not written.
    pub(crate) fn glyph(
        &mut self,
        font: FontRef<'static>,
        glyph: u16,
        ch: char,
    ) -> Option<(usize, u16)> {
        let at = match self.faces.iter().position(|f| {
            std::ptr::eq(f.data, font.data)
                && f.index == face_index(font.data, font.offset).unwrap_or(0)
        }) {
            Some(at) => at,
            None => {
                let face = self.open(font)?;
                self.faces.push(face);
                self.faces.len() - 1
            }
        };
        let face = &mut self.faces[at];
        let cid = face.remapper.remap(glyph);
        let slot = cid as usize;
        if face.chars.len() <= slot {
            face.chars.resize(slot + 1, '\0');
            face.widths.resize(slot + 1, 0.0);
            face.chars[slot] = ch;
            let metrics = font.glyph_metrics(&[]);
            let em = f32::from(font.metrics(&[]).units_per_em.max(1));
            face.widths[slot] = metrics.advance_width(glyph) * 1000.0 / em;
        }
        Some((at, cid))
    }

    /// The face `font` as a new entry, or `None` (with the error kept) when
    /// it may not be embedded.
    fn open(&mut self, font: FontRef<'static>) -> Option<PdfFace> {
        let Some(index) = face_index(font.data, font.offset) else {
            self.error
                .get_or_insert(FiggyError::internal("a font face is not in its file"));
            return None;
        };
        let parsed = read_fonts::FontRef::from_index(font.data, index).ok()?;
        if let Ok(os2) = parsed.os2()
            && embedding_restricted(os2.fs_type())
        {
            self.error
                .get_or_insert(FiggyError::FontEmbeddingRestricted {
                    family: family_name(font),
                });
            return None;
        }
        Some(PdfFace {
            data: font.data,
            index,
            remapper: GlyphRemapper::new(),
            chars: Vec::new(),
            widths: Vec::new(),
        })
    }

    /// The first face that could not be embedded.
    pub(crate) fn take_error(&mut self) -> Option<FiggyError> {
        self.error.take()
    }

    /// Write every face's objects into `pdf`, from its next object number
    /// on. Returns each face's font object number, by resource index.
    pub(crate) fn write(self, pdf: &mut PdfOut) -> Result<Vec<u32>> {
        let mut fonts = Vec::with_capacity(self.faces.len());
        for (k, face) in self.faces.into_iter().enumerate() {
            fonts.push(write_face(k, &face, pdf)?);
        }
        Ok(fonts)
    }
}

fn subset_failed(e: subsetter::Error) -> FiggyError {
    FiggyError::RasterWrapFailed {
        reason: format!("pdf font subset: {e}"),
    }
}

/// A subset's tag: six capital letters from the face's resource index.
fn subset_tag(k: usize) -> [u8; 6] {
    let mut tag = *b"FIGAAA";
    let mut n = k;
    for b in tag[3..].iter_mut().rev() {
        *b = b'A' + (n % 26) as u8;
        n /= 26;
    }
    tag
}

/// The face's PostScript name, cut to the characters a PDF name takes
/// without escapes.
fn postscript_name(parsed: &read_fonts::FontRef<'_>) -> String {
    let name = parsed.name().ok().and_then(|name| {
        name.name_record()
            .iter()
            .find(|r| r.name_id() == read_fonts::types::NameId::POSTSCRIPT_NAME)
            .and_then(|r| r.string(name.string_data()).ok())
            .map(|s| s.chars().collect::<String>())
    });
    let name: String = name
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(63)
        .collect();
    if name.is_empty() { "Font".into() } else { name }
}

/// Face `k`'s seven objects, from `pdf`'s next object number: the Type0 font, its CIDFont, the
/// font descriptor, the ToUnicode CMap and the embedded subset (each
/// stream with its length).
fn write_face(k: usize, face: &PdfFace, pdf: &mut PdfOut) -> Result<u32> {
    let n = pdf.next_object();
    let object = |pdf: &mut PdfOut, number: u32, dict: &[u8]| -> Result<()> {
        pdf.begin_object(number)?;
        pdf.raw(dict);
        pdf.raw(b"\nendobj\n");
        Ok(())
    };
    let stream = |pdf: &mut PdfOut, number: u32, dict: &[u8], data: &[u8]| {
        pdf.stream_object(
            number,
            |out| out.extend_from_slice(dict),
            |encoder| encoder.write_all(data),
        )
    };
    let parsed = read_fonts::FontRef::from_index(face.data, face.index)
        .map_err(|_| FiggyError::internal("an embedded face no longer parses"))?;
    let subset = subsetter::subset(face.data, face.index, &face.remapper).map_err(subset_failed)?;
    // A CFF face embeds its bare CFF table (FontFile3, CIDFontType0C, PDF
    // 1.3); a TrueType face the whole subset (FontFile2).
    let cff = read_fonts::FontRef::new(&subset)
        .ok()
        .and_then(|f| f.table_data(Tag::new(b"CFF ")))
        .map(|d| d.as_bytes().to_vec());
    let tag = subset_tag(k);
    let base = format!(
        "{}+{}",
        std::str::from_utf8(&tag).unwrap_or("FIGAAA"),
        postscript_name(&parsed)
    );

    let mut d = Vec::with_capacity(512);
    put(
        &mut d,
        format_args!(
            "<< /Type /Font /Subtype /Type0 /BaseFont /{base} /Encoding /Identity-H \
             /DescendantFonts [{} 0 R] /ToUnicode {} 0 R >>",
            n + 1,
            n + 3
        ),
    );
    object(pdf, n, &d)?;

    d.clear();
    put(
        &mut d,
        format_args!(
            "<< /Type /Font /Subtype /{} /BaseFont /{base} /CIDSystemInfo << /Registry (Adobe) \
             /Ordering (Identity) /Supplement 0 >> /FontDescriptor {} 0 R /DW 0 /W [",
            if cff.is_some() {
                "CIDFontType0"
            } else {
                "CIDFontType2"
            },
            n + 2
        ),
    );
    for (cid, width) in face.widths.iter().enumerate().skip(1) {
        put(&mut d, format_args!(" {cid} ["));
        push_num(&mut d, *width);
        d.extend_from_slice(b"]");
    }
    d.extend_from_slice(b" ]");
    if cff.is_none() {
        d.extend_from_slice(b" /CIDToGIDMap /Identity");
    }
    d.extend_from_slice(b" >>");
    object(pdf, n + 1, &d)?;

    // The descriptor's metrics, in thousandths of an em.
    let head = parsed.head().ok();
    let em = head
        .as_ref()
        .map_or(1000.0, |h| f32::from(h.units_per_em().max(1)));
    let k1000 = |v: f32| v * 1000.0 / em;
    let bbox = head.as_ref().map_or([0.0, -200.0, 1000.0, 800.0], |h| {
        [
            k1000(h.x_min().into()),
            k1000(h.y_min().into()),
            k1000(h.x_max().into()),
            k1000(h.y_max().into()),
        ]
    });
    let (ascent, descent) = parsed.hhea().map_or((800.0, -200.0), |h| {
        (
            k1000(h.ascender().to_i16().into()),
            k1000(h.descender().to_i16().into()),
        )
    });
    let os2 = parsed.os2().ok();
    let cap = os2
        .as_ref()
        .and_then(|o| o.s_cap_height())
        .map_or(ascent, |c| k1000(c.into()));
    let italic = parsed
        .post()
        .map_or(0.0, |p| p.italic_angle().to_f64() as f32);
    // Symbolic (bit 3): the glyphs are addressed by CID, not by a standard
    // encoding; italic (bit 7) when the face slants.
    let flags = 4 | if italic != 0.0 { 64 } else { 0 };
    d.clear();
    put(
        &mut d,
        format_args!("<< /Type /FontDescriptor /FontName /{base} /Flags {flags} /FontBBox ["),
    );
    for (i, v) in bbox.into_iter().enumerate() {
        if i > 0 {
            d.push(b' ');
        }
        push_num(&mut d, v);
    }
    d.extend_from_slice(b"] /ItalicAngle ");
    push_num(&mut d, italic);
    d.extend_from_slice(b" /Ascent ");
    push_num(&mut d, ascent);
    d.extend_from_slice(b" /Descent ");
    push_num(&mut d, descent);
    d.extend_from_slice(b" /CapHeight ");
    push_num(&mut d, cap);
    put(
        &mut d,
        format_args!(
            " /StemV 80 /{} {} 0 R >>",
            if cff.is_some() {
                "FontFile3"
            } else {
                "FontFile2"
            },
            n + 5
        ),
    );
    object(pdf, n + 2, &d)?;

    stream(pdf, n + 3, b"", &to_unicode(&face.chars))?;

    match &cff {
        Some(table) => stream(pdf, n + 5, b" /Subtype /CIDFontType0C", table)?,
        None => {
            d.clear();
            put(&mut d, format_args!(" /Length1 {}", subset.len()));
            stream(pdf, n + 5, &d, &subset)?
        }
    }
    Ok(n)
}

/// The ToUnicode CMap: each CID to the UTF-16 of its character, in blocks
/// of at most 100 entries as the CMap format asks.
fn to_unicode(chars: &[char]) -> Vec<u8> {
    let mut c = Vec::with_capacity(256 + 24 * chars.len());
    c.extend_from_slice(
        b"/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
          /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
          /CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n\
          1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let entries: Vec<(usize, char)> = chars
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(_, ch)| **ch != '\0')
        .map(|(cid, ch)| (cid, *ch))
        .collect();
    for block in entries.chunks(100) {
        put(&mut c, format_args!("{} beginbfchar\n", block.len()));
        for (cid, ch) in block {
            put(&mut c, format_args!("<{cid:04X}> <"));
            let mut units = [0u16; 2];
            for unit in ch.encode_utf16(&mut units) {
                put(&mut c, format_args!("{unit:04X}"));
            }
            c.extend_from_slice(b">\n");
        }
        c.extend_from_slice(b"endbfchar\n");
    }
    c.extend_from_slice(b"endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedding_bits_follow_the_os2_table() {
        assert!(!embedding_restricted(0));
        assert!(embedding_restricted(2));
        assert!(!embedding_restricted(4));
        assert!(!embedding_restricted(8));
        assert!(embedding_restricted(0x0200 | 8));
    }

    #[test]
    fn the_cmap_maps_each_cid_to_its_utf16() {
        let cmap = String::from_utf8(to_unicode(&['\0', 'A', '한', '𝑓'])).unwrap();
        assert!(cmap.contains("3 beginbfchar\n<0001> <0041>\n<0002> <D55C>\n<0003> <D835DC53>\n"));
    }

    #[test]
    fn subset_tags_are_six_capitals() {
        assert_eq!(&subset_tag(0), b"FIGAAA");
        assert_eq!(&subset_tag(27), b"FIGABB");
    }
}

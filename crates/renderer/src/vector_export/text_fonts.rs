//! Text written as text in the PDF and SVG exports (#793,
//! `VectorText::Text`).
//!
//! **PDF.**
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
//! **SVG.** A text run is a `<text>` element with one `x` and `y` per
//! character, at the pens the layout computed. With `embed_fonts`, each
//! face is the same subset made into a web font: `subsetter` leaves out the
//! `cmap` and `OS/2` tables a browser needs, so [`web_font`] adds a `cmap`
//! from the characters drawn and the face's own `OS/2`, and the document
//! carries it as an `@font-face` data URI. A character drawn with two
//! glyphs of one face (a math alphanumeric) keeps its first glyph as text;
//! the other is written as its outline.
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
struct TextFace {
    data: &'static [u8],
    /// The face's index in its file (a collection holds several).
    index: u32,
    remapper: GlyphRemapper,
    /// The character drawn with each kept glyph, by CID (index 0, the
    /// `.notdef` glyph, is unused).
    chars: Vec<char>,
    /// Each kept glyph's advance, by CID, in thousandths of an em.
    widths: Vec<f32>,
    /// Each character an SVG run shows from this face and its glyph (in
    /// the face): the web font's `cmap`.
    mapped: Vec<(char, u16)>,
}

/// The faces the page's text uses, and the first that may not be embedded.
#[derive(Default)]
pub(crate) struct TextFonts {
    faces: Vec<TextFace>,
    error: Option<FiggyError>,
    /// Whether a character keeps one glyph per face (an SVG run's `cmap`),
    /// and whether the faces are embedded (checked against `fsType`).
    one_glyph_per_char: bool,
    embed: bool,
}

/// How [`TextFonts::glyph`] writes a glyph.
pub(crate) enum TextGlyph {
    /// As text: the face's index and the glyph's id in its subset.
    Text { face: usize, cid: u16 },
    /// As its outline: it is the face's `.notdef` glyph (no face draws its
    /// character, so the outlines export draws the missing-glyph box too),
    /// or its character already draws another glyph of the face.
    Outline,
    /// Not at all: the face may not be embedded, and the export fails.
    Refused,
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

impl TextFonts {
    /// The PDF's faces: always embedded, any glyph of a face for any
    /// character (the CMap maps codes, not characters).
    pub(crate) fn pdf() -> Self {
        Self {
            embed: true,
            ..Self::default()
        }
    }

    /// An SVG's faces, embedded as web fonts when `embed`.
    pub(crate) fn svg(embed: bool) -> Self {
        Self {
            embed,
            one_glyph_per_char: true,
            ..Self::default()
        }
    }

    /// How glyph `glyph` of `font` is written as the character `ch`
    /// ([`TextGlyph`]). A refused face's error is kept for
    /// [`Self::take_error`].
    pub(crate) fn glyph(&mut self, font: FontRef<'static>, glyph: u16, ch: char) -> TextGlyph {
        match self.place(font, glyph, ch) {
            Some(Some((face, cid))) => TextGlyph::Text { face, cid },
            Some(None) => TextGlyph::Outline,
            None => TextGlyph::Refused,
        }
    }

    fn place(
        &mut self,
        font: FontRef<'static>,
        glyph: u16,
        ch: char,
    ) -> Option<Option<(usize, u16)>> {
        // `.notdef` maps no character: as text it would be CID 0 in a PDF,
        // which a CMap cannot map to `ch`, or a character an SVG viewer
        // draws from another font. Its outline is what the image shows.
        if glyph == 0 {
            return Some(None);
        }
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
        let mut new_char = false;
        if self.one_glyph_per_char {
            match face.mapped.iter().find(|(c, _)| *c == ch) {
                Some((_, gid)) if *gid != glyph => return Some(None),
                Some(_) => {}
                None => new_char = true,
            }
        }
        let cid = face.remapper.remap(glyph);
        if new_char {
            face.mapped.push((ch, glyph));
        }
        let slot = cid as usize;
        if face.chars.len() <= slot {
            face.chars.resize(slot + 1, '\0');
            face.widths.resize(slot + 1, 0.0);
            face.chars[slot] = ch;
            let metrics = font.glyph_metrics(&[]);
            let em = f32::from(font.metrics(&[]).units_per_em.max(1));
            face.widths[slot] = metrics.advance_width(glyph) * 1000.0 / em;
        }
        Some(Some((at, cid)))
    }

    /// Face `k`'s family, CSS weight and whether it is italic: what an SVG
    /// names when it does not embed the face.
    pub(crate) fn style(&self, k: usize) -> (String, u16, bool) {
        let face = &self.faces[k];
        let Ok(parsed) = read_fonts::FontRef::from_index(face.data, face.index) else {
            return (String::new(), 400, false);
        };
        let family = name_string(&parsed, read_fonts::types::NameId::TYPOGRAPHIC_FAMILY_NAME)
            .or_else(|| name_string(&parsed, read_fonts::types::NameId::FAMILY_NAME))
            .unwrap_or_default();
        let (weight, italic) = parsed.os2().map_or((400, false), |os2| {
            (os2.us_weight_class(), os2.fs_selection().bits() & 1 != 0)
        });
        (family, weight, italic)
    }

    /// Each face as a web font (#793's SVG embedding) and whether it has
    /// CFF outlines, by face index.
    pub(crate) fn web_fonts(self) -> Result<Vec<(Vec<u8>, bool)>> {
        self.faces.iter().map(web_font).collect()
    }

    /// The face `font` as a new entry, or `None` (with the error kept) when
    /// it may not be embedded.
    fn open(&mut self, font: FontRef<'static>) -> Option<TextFace> {
        let Some(index) = face_index(font.data, font.offset) else {
            self.error
                .get_or_insert(FiggyError::internal("a font face is not in its file"));
            return None;
        };
        let parsed = read_fonts::FontRef::from_index(font.data, index).ok()?;
        if self.embed
            && let Ok(os2) = parsed.os2()
            && embedding_restricted(os2.fs_type())
        {
            self.error
                .get_or_insert(FiggyError::FontEmbeddingRestricted {
                    family: family_name(font),
                });
            return None;
        }
        Some(TextFace {
            data: font.data,
            index,
            remapper: GlyphRemapper::new(),
            chars: Vec::new(),
            widths: Vec::new(),
            mapped: Vec::new(),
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

/// The face's name `id`, from its first record that decodes.
fn name_string(parsed: &read_fonts::FontRef<'_>, id: read_fonts::types::NameId) -> Option<String> {
    let name = parsed.name().ok()?;
    name.name_record()
        .iter()
        .filter(|r| r.name_id() == id)
        .find_map(|r| r.string(name.string_data()).ok())
        .map(|s| s.chars().collect::<String>())
        .filter(|s| !s.is_empty())
}

/// The face's PostScript name, cut to the characters a PDF name takes
/// without escapes.
fn postscript_name(parsed: &read_fonts::FontRef<'_>) -> String {
    let name = name_string(parsed, read_fonts::types::NameId::POSTSCRIPT_NAME);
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
fn write_face(k: usize, face: &TextFace, pdf: &mut PdfOut) -> Result<u32> {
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
mod web_font_tests {
    use super::*;

    #[test]
    fn the_cmap_maps_each_character_in_both_subtables() {
        let table = cmap(&[(0x41, 1), (0xD55C, 2), (0x1D453, 3)]);
        let font = <read_fonts::tables::cmap::Cmap as read_fonts::FontRead>::read(
            read_fonts::FontData::new(&table),
        )
        .unwrap();
        assert_eq!(font.map_codepoint('A').map(|g| g.to_u32()), Some(1));
        assert_eq!(font.map_codepoint('한').map(|g| g.to_u32()), Some(2));
        assert_eq!(font.map_codepoint('𝑓').map(|g| g.to_u32()), Some(3));
        assert_eq!(font.map_codepoint('B'), None);
    }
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

/// A face's subset as a web font: the subset with a `cmap` of the
/// characters drawn and the face's own `OS/2` added, which `subsetter`
/// leaves out and a browser needs. Returns it and whether it has CFF
/// outlines.
fn web_font(face: &TextFace) -> Result<(Vec<u8>, bool)> {
    let subset = subsetter::subset(face.data, face.index, &face.remapper).map_err(subset_failed)?;
    let parsed = read_fonts::FontRef::new(&subset)
        .map_err(|_| FiggyError::internal("a font subset does not parse"))?;
    let original = read_fonts::FontRef::from_index(face.data, face.index)
        .map_err(|_| FiggyError::internal("an embedded face no longer parses"))?;
    let cff = parsed.table_data(Tag::new(b"CFF ")).is_some();
    let mut tables: Vec<([u8; 4], Vec<u8>)> = parsed
        .table_directory
        .table_records()
        .iter()
        .filter_map(|r| {
            let tag = r.tag().into_bytes();
            parsed
                .table_data(r.tag())
                .map(|d| (tag, d.as_bytes().to_vec()))
        })
        .collect();
    let mut mapped: Vec<(u32, u16)> = face
        .mapped
        .iter()
        .filter_map(|(ch, glyph)| Some((u32::from(*ch), face.remapper.get(*glyph)?)))
        .collect();
    mapped.sort_unstable();
    tables.push((*b"cmap", cmap(&mapped)));
    if let Some(os2) = original.table_data(Tag::new(b"OS/2")) {
        tables.push((*b"OS/2", os2.as_bytes().to_vec()));
    }
    tables.sort_unstable_by_key(|(tag, _)| *tag);
    let flavor: u32 = if cff { 0x4F54_544F } else { 0x0001_0000 };
    Ok((sfnt(flavor, &tables), cff))
}

/// A `cmap` with a format 4 subtable for the Basic Multilingual Plane and
/// a format 12 one for every character, each character its own segment
/// (or group): `mapped` is sorted by character.
fn cmap(mapped: &[(u32, u16)]) -> Vec<u8> {
    let bmp: Vec<(u16, u16)> = mapped
        .iter()
        .filter(|(c, _)| *c < 0xFFFF)
        .map(|(c, g)| (*c as u16, *g))
        .collect();
    let segments = bmp.len() + 1;
    let mut f4 = Vec::with_capacity(16 + 8 * segments);
    let length = 16 + 8 * segments;
    let entry = (segments as f32).log2().floor() as u16;
    let search = 2 * (1u16 << entry);
    for v in [
        4u16,
        length as u16,
        0,
        2 * segments as u16,
        search,
        entry,
        2 * segments as u16 - search,
    ] {
        f4.extend_from_slice(&v.to_be_bytes());
    }
    for (c, _) in &bmp {
        f4.extend_from_slice(&c.to_be_bytes());
    }
    f4.extend_from_slice(&0xFFFFu16.to_be_bytes());
    f4.extend_from_slice(&0u16.to_be_bytes());
    for (c, _) in &bmp {
        f4.extend_from_slice(&c.to_be_bytes());
    }
    f4.extend_from_slice(&0xFFFFu16.to_be_bytes());
    for (c, g) in &bmp {
        f4.extend_from_slice(&g.wrapping_sub(*c).to_be_bytes());
    }
    f4.extend_from_slice(&1u16.to_be_bytes());
    for _ in 0..segments {
        f4.extend_from_slice(&0u16.to_be_bytes());
    }
    let mut f12 = Vec::with_capacity(16 + 12 * mapped.len());
    f12.extend_from_slice(&12u16.to_be_bytes());
    f12.extend_from_slice(&0u16.to_be_bytes());
    f12.extend_from_slice(&(16 + 12 * mapped.len() as u32).to_be_bytes());
    f12.extend_from_slice(&0u32.to_be_bytes());
    f12.extend_from_slice(&(mapped.len() as u32).to_be_bytes());
    for (c, g) in mapped {
        f12.extend_from_slice(&c.to_be_bytes());
        f12.extend_from_slice(&c.to_be_bytes());
        f12.extend_from_slice(&u32::from(*g).to_be_bytes());
    }
    // Header, two encoding records (Windows BMP, Windows full), the
    // subtables.
    let mut out = Vec::with_capacity(20 + f4.len() + f12.len());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&2u16.to_be_bytes());
    for (encoding, offset) in [(1u16, 20u32), (10, 20 + f4.len() as u32)] {
        out.extend_from_slice(&3u16.to_be_bytes());
        out.extend_from_slice(&encoding.to_be_bytes());
        out.extend_from_slice(&offset.to_be_bytes());
    }
    out.extend_from_slice(&f4);
    out.extend_from_slice(&f12);
    out
}

/// The checksum of a table: its 32-bit words summed, zero padded.
fn checksum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0u32, |sum, chunk| {
        let mut word = [0u8; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

/// An OpenType file of `tables`, sorted by tag, each on four bytes.
fn sfnt(flavor: u32, tables: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let count = tables.len() as u16;
    let entry = (f32::from(count)).log2().floor() as u16;
    let search = 16 * (1u16 << entry);
    let mut out = Vec::with_capacity(
        12 + 16 * tables.len() + tables.iter().map(|(_, t)| t.len() + 3).sum::<usize>(),
    );
    out.extend_from_slice(&flavor.to_be_bytes());
    for v in [count, search, entry, 16 * count - search] {
        out.extend_from_slice(&v.to_be_bytes());
    }
    let mut offset = 12 + 16 * tables.len();
    for (tag, data) in tables {
        out.extend_from_slice(tag);
        out.extend_from_slice(&checksum(data).to_be_bytes());
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        offset += data.len().next_multiple_of(4);
    }
    for (_, data) in tables {
        out.extend_from_slice(data);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    out
}

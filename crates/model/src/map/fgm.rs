//! The FGM tile payload: layout, writer and reader.
//!
//! An FGM payload is what a tile of a figgy map holds on disk, in memory
//! and on the GPU: the same bytes in all three places. Everything is little
//! endian and every stream starts on a 16-byte boundary.
//!
//! ```text
//! offset 0   header (32 B)
//!              0  magic "FGMT"
//!              4  version u16 (1)
//!              6  flags u16 (0)
//!              8  section count u32
//!             12  payload length u32 (bytes, the whole payload)
//!             16  buffer u32: how far the tile's geometry reaches past its
//!                 edges, in 1/65536 of the tile's width
//!             20  text offset u32: where the payload's string tables
//!                 begin (0 when it has none); the GPU needs only the
//!                 bytes before it
//!             24  reserved, zero (8 B)
//! offset 32  section table: one 64-byte entry per section
//!              0  layer u32 (index into the archive's layer table)
//!              4  kind u8 (1 fill, 2 line, 3 point, 4 label)
//!              5  index width u8 (0 none, 2 or 4 bytes)
//!              6  item width u8 (0 implicit, 2 or 4 bytes)
//!              7  reserved u8, zero
//!              8  vertex count u32
//!             12  index count u32
//!             16  item count u32
//!             20  reserved u32, zero
//!             24  vertices offset u32        [vertex count] u32
//!             28  indices offset u32         [index count] index width
//!             32  vertex items offset u32    [vertex count] item width
//!             36  item starts offset u32     [item count + 1] u32
//!             40  item features offset u32   [item count] u32
//!             44  the kind's own stream offset u32: for fills, the
//!                 edge flags [ceil(vertex count / 32)] u32 (0: none);
//!                 for labels, the params [item count] x 12 B; else zero
//!             48  label: string table offset u32, else zero
//!             52  label: string count u32, else zero
//!             56  reserved, zero (8 B)
//! ```
//!
//! A vertex is one `u32`: `x` in the low 16 bits, `y` in the high 16 bits,
//! both quantized over the tile widened by its buffer on every side
//! ([`dequantize`]). An item is one drawable piece of a feature: one ring
//! of a fill, one polyline run, or one point. `item starts` gives
//! the first vertex of each item (and the vertex count at the end), `vertex
//! items` the item of each vertex, `item features` the layer-global feature
//! id of each item. Tiles carry no attributes: a feature's attributes are
//! stored once per layer, outside the tiles, and reached by its id, so they
//! are not repeated in every tile and level the feature crosses.
//!
//! Section kinds:
//! - **fill**: `indices` are triangles (a multiple of 3) over the section's
//!   vertices. An item is one ring, its vertices in ring order and the ring
//!   closing from its last vertex to its first (an outline is drawn from
//!   them); it has at least three vertices. A polygon's rings are
//!   consecutive items of its feature, and its triangles index across them.
//!   The optional edge flags mark the ring edges a clip made: bit `k % 32`
//!   of word `k / 32` set means the edge from vertex `k` to the next vertex
//!   of its ring is not stroked ([`TileView::edge_stroked`]). Without the
//!   stream every edge is stroked.
//! - **line**: no indices; consecutive vertices of one item form segments.
//!   Every item has at least two vertices.
//! - **point**: no indices, item width 0: vertex `i` is item `i`.
//! - **label**: like a point section (vertex `i` is label `i`, its anchor),
//!   plus one [`LabelParams`] per label and a string table: `[string
//!   count + 1]` `u32` byte offsets into the UTF-8 bytes that follow them.
//!   String tables are the payload's last streams, after every other
//!   stream of every section, so a reader that draws only geometry copies
//!   the payload up to the header's text offset ([`TileView::gpu_len`]).
//!
//! [`TileView::parse`] checks the header, the section table and that every
//! stream lies inside the payload: O(sections), no scan of the streams, so
//! loading a tile stays a copy. GPU reads are bounds-checked by the device,
//! so a malformed index can only draw wrongly inside the tile arena.
//! [`TileView::validate`] scans every stream; the importer and the tests use
//! it.

/// The first four bytes of a payload.
pub const MAGIC: [u8; 4] = *b"FGMT";
/// The format version this module writes and reads.
pub const VERSION: u16 = 1;
/// Header size in bytes.
pub const HEADER_LEN: usize = 32;
/// Section table entry size in bytes.
pub const SECTION_LEN: usize = 64;
/// Every stream starts on this boundary.
pub const ALIGN: usize = 16;
/// The quantization grid: a tile coordinate is a `u16`, `0..=QUANT_MAX`.
pub const QUANT_MAX: u32 = 65_535;
/// The default buffer: 1/32 of the tile's width on every side.
pub const DEFAULT_BUFFER: u32 = 2048;

/// What a section draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum SectionKind {
    /// Pre-tessellated polygons.
    Fill = 1,
    /// Polylines.
    Line = 2,
    /// Points.
    Point = 3,
    /// Label anchors, their parameters and their text (#699 phase 5).
    Label = 4,
}

impl SectionKind {
    fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::Fill),
            2 => Some(Self::Line),
            3 => Some(Self::Point),
            4 => Some(Self::Label),
            _ => None,
        }
    }
}

/// How a label sits on its anchor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum LabelPlacement {
    /// Beside a point feature.
    Point = 1,
    /// Centred on an area's anchor.
    Area = 2,
    /// Along a line, centred on the anchor and turned to the line.
    Line = 3,
}

impl LabelPlacement {
    fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::Point),
            2 => Some(Self::Area),
            3 => Some(Self::Line),
            _ => None,
        }
    }
}

/// Bytes of one label's parameters.
pub const LABEL_PARAMS_LEN: usize = 12;

/// One label of a label section: 12 bytes, `priority` `u16`, `placement`
/// `u8`, a zero byte, `angle` `u16`, `run_px` `u16`, `text` `u32`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LabelParams {
    /// Lower places first.
    pub priority: u16,
    pub placement: LabelPlacement,
    /// Line labels: the line's direction at the anchor, in 1/65536 of a
    /// turn, clockwise from east on the map (y grows south). 0 otherwise.
    pub angle: u16,
    /// Line labels: how far the line stays straight around the anchor, in
    /// pixels of the tile's level (a 512-pixel tile), saturating. 0
    /// otherwise.
    pub run_px: u16,
    /// Index into the section's string table.
    pub text: u32,
}

/// Why a payload was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FgmError {
    /// Shorter than its header or section table, or than its length field.
    Truncated,
    /// The magic is not `FGMT`.
    Magic,
    /// A version this reader does not know.
    Version(u16),
    /// A header or section field is invalid; the text names it.
    Field(&'static str),
    /// A stream reaches past the payload or is misaligned; the text names it.
    Stream(&'static str),
    /// [`TileView::validate`] found a value out of range; the text names it.
    Content(&'static str),
    /// A count or offset does not fit the format's 32-bit fields.
    TooLarge,
}

impl core::fmt::Display for FgmError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Truncated => f.write_str("FGM payload is truncated"),
            Self::Magic => f.write_str("not an FGM payload (bad magic)"),
            Self::Version(v) => write!(f, "unsupported FGM version {v}"),
            Self::Field(n) => write!(f, "invalid FGM field: {n}"),
            Self::Stream(n) => write!(f, "FGM stream out of bounds or misaligned: {n}"),
            Self::Content(n) => write!(f, "invalid FGM content: {n}"),
            Self::TooLarge => f.write_str("FGM count or offset exceeds 32 bits"),
        }
    }
}

impl std::error::Error for FgmError {}

/// Tile-local coordinate (0 at the tile's west or north edge, 1 at the
/// opposite edge) of a quantized value, for a tile with the given buffer.
pub fn dequantize(q: u16, buffer: u32) -> f64 {
    let b = f64::from(buffer) / 65_536.0;
    f64::from(q) / f64::from(QUANT_MAX) * (1.0 + 2.0 * b) - b
}

/// The quantized value nearest to a tile-local coordinate, clamped to the
/// buffered tile.
pub fn quantize(t: f64, buffer: u32) -> u16 {
    let b = f64::from(buffer) / 65_536.0;
    let q = ((t + b) / (1.0 + 2.0 * b) * f64::from(QUANT_MAX)).round();
    q.clamp(0.0, f64::from(QUANT_MAX)) as u16
}

/// Packs a quantized vertex as the format stores it.
pub fn pack_vertex(x: u16, y: u16) -> u32 {
    u32::from(x) | (u32::from(y) << 16)
}

/// Unpacks a stored vertex.
pub fn unpack_vertex(v: u32) -> (u16, u16) {
    (v as u16, (v >> 16) as u16)
}

/// One section to write. Widths are chosen by the writer: indices and
/// vertex items take 2 bytes when their values fit, else 4.
#[derive(Clone, Copy, Debug)]
pub struct SectionData<'a> {
    pub layer: u32,
    pub kind: SectionKind,
    /// Packed vertices ([`pack_vertex`]).
    pub vertices: &'a [u32],
    /// Triangle vertex indices; empty unless `kind` is `Fill`.
    pub indices: &'a [u32],
    /// First vertex of each item plus the vertex count at the end; for
    /// points, `0..=vertices.len()`.
    pub item_starts: &'a [u32],
    /// Layer-global feature id of each item.
    pub item_features: &'a [u32],
    /// Fill edge flags, packed 32 to a word (bit `k % 32` of word `k / 32`:
    /// the edge from vertex `k` to the next of its ring is not stroked).
    /// Empty for none, and for lines and points.
    pub edge_flags: &'a [u32],
    /// Label sections: one entry per item; empty otherwise.
    pub labels: &'a [LabelParams],
    /// Label sections: the string table [`LabelParams::text`] indexes;
    /// empty otherwise.
    pub strings: &'a [&'a str],
}

/// Writes one payload into `out` (cleared first) with the given buffer.
pub fn write_tile(
    sections: &[SectionData<'_>],
    buffer: u32,
    out: &mut Vec<u8>,
) -> Result<(), FgmError> {
    out.clear();
    let table_end = HEADER_LEN + SECTION_LEN * sections.len();
    out.resize(align(table_end), 0);
    out[0..4].copy_from_slice(&MAGIC);
    put_u16(out, 4, VERSION);
    put_u32(out, 8, to_u32(sections.len())?);
    put_u32(out, 16, buffer);
    for (i, s) in sections.iter().enumerate() {
        let items = s.item_features.len();
        if s.item_starts.len() != items + 1 {
            return Err(FgmError::Field("item starts length"));
        }
        let (index_width, item_width) = match s.kind {
            SectionKind::Fill => (width_for(s.vertices.len()), width_for(items)),
            SectionKind::Line => {
                if !s.indices.is_empty() {
                    return Err(FgmError::Field("line indices"));
                }
                (0, width_for(items))
            }
            SectionKind::Point | SectionKind::Label => {
                if !s.indices.is_empty() || items != s.vertices.len() {
                    return Err(FgmError::Field("point items"));
                }
                (0, 0)
            }
        };
        if s.kind == SectionKind::Label {
            if s.labels.len() != items {
                return Err(FgmError::Field("label count"));
            }
            if s.labels.iter().any(|l| l.text as usize >= s.strings.len()) {
                return Err(FgmError::Field("label text"));
            }
        } else if !s.labels.is_empty() || !s.strings.is_empty() {
            return Err(FgmError::Field("labels outside a label section"));
        }
        let e = HEADER_LEN + SECTION_LEN * i;
        put_u32(out, e, s.layer);
        out[e + 4] = s.kind as u8;
        out[e + 5] = index_width;
        out[e + 6] = item_width;
        put_u32(out, e + 8, to_u32(s.vertices.len())?);
        put_u32(out, e + 12, to_u32(s.indices.len())?);
        put_u32(out, e + 16, to_u32(items)?);
        let off = append_u32s(out, s.vertices)?;
        put_u32(out, e + 24, off);
        let off = append_narrow(out, s.indices, index_width)?;
        put_u32(out, e + 28, off);
        let off = if item_width == 0 {
            0
        } else {
            let start = out.len();
            for item in 0..items {
                let (a, b) = (
                    s.item_starts[item] as usize,
                    s.item_starts[item + 1] as usize,
                );
                if a > b || b > s.vertices.len() {
                    return Err(FgmError::Field("item starts"));
                }
                for _ in a..b {
                    if item_width == 2 {
                        out.extend_from_slice(&(item as u16).to_le_bytes());
                    } else {
                        out.extend_from_slice(&(item as u32).to_le_bytes());
                    }
                }
            }
            if (out.len() - start) != s.vertices.len() * item_width as usize {
                return Err(FgmError::Field("item starts cover"));
            }
            out.resize(align(out.len()), 0);
            to_u32(start)?
        };
        put_u32(out, e + 32, off);
        let off = append_u32s(out, s.item_starts)?;
        put_u32(out, e + 36, off);
        let off = append_u32s(out, s.item_features)?;
        put_u32(out, e + 40, off);
        if !s.edge_flags.is_empty() {
            if s.kind != SectionKind::Fill {
                return Err(FgmError::Field(
                    "edge flags on a section that is not a fill",
                ));
            }
            if s.edge_flags.len() != s.vertices.len().div_ceil(32) {
                return Err(FgmError::Field("edge flags length"));
            }
            let off = append_u32s(out, s.edge_flags)?;
            put_u32(out, e + 44, off);
        }
        if !s.labels.is_empty() {
            let start = out.len();
            for l in s.labels {
                out.extend_from_slice(&l.priority.to_le_bytes());
                out.push(l.placement as u8);
                out.push(0);
                out.extend_from_slice(&l.angle.to_le_bytes());
                out.extend_from_slice(&l.run_px.to_le_bytes());
                out.extend_from_slice(&l.text.to_le_bytes());
            }
            out.resize(align(out.len()), 0);
            put_u32(out, e + 44, to_u32(start)?);
        }
    }
    // The string tables last, so the bytes before them are all the GPU
    // reads.
    let mut text_offset = 0;
    for (i, s) in sections.iter().enumerate() {
        if s.strings.is_empty() {
            continue;
        }
        let start = out.len();
        if text_offset == 0 {
            text_offset = to_u32(start)?;
        }
        let mut at = 0u32;
        out.extend_from_slice(&at.to_le_bytes());
        for text in s.strings {
            at = at
                .checked_add(to_u32(text.len())?)
                .ok_or(FgmError::TooLarge)?;
            out.extend_from_slice(&at.to_le_bytes());
        }
        for text in s.strings {
            out.extend_from_slice(text.as_bytes());
        }
        out.resize(align(out.len()), 0);
        let e = HEADER_LEN + SECTION_LEN * i;
        put_u32(out, e + 48, to_u32(start)?);
        put_u32(out, e + 52, to_u32(s.strings.len())?);
    }
    put_u32(out, 20, text_offset);
    let len = to_u32(out.len())?;
    put_u32(out, 12, len);
    Ok(())
}

/// A validated view of one payload. Borrowed; nothing is copied.
#[derive(Clone, Copy, Debug)]
pub struct TileView<'a> {
    bytes: &'a [u8],
    sections: u32,
    buffer: u32,
    text_offset: u32,
}

/// One section of a [`TileView`]: its counts and the byte offsets of its
/// streams inside the payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SectionView {
    pub layer: u32,
    pub kind: SectionKind,
    pub index_width: u8,
    pub item_width: u8,
    pub vertex_count: u32,
    pub index_count: u32,
    pub item_count: u32,
    pub vertices: u32,
    pub indices: u32,
    pub vertex_items: u32,
    pub item_starts: u32,
    pub item_features: u32,
    /// Offset of the fill edge flags, 0 when the section has none.
    pub edge_flags: u32,
    /// Label sections: the parameters stream; 0 otherwise.
    pub label_params: u32,
    /// Label sections: the string table; 0 when it has none.
    pub strings: u32,
    /// Label sections: the number of strings.
    pub string_count: u32,
}

impl<'a> TileView<'a> {
    /// Checks the header, the section table and the stream bounds.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, FgmError> {
        if bytes.len() < HEADER_LEN {
            return Err(FgmError::Truncated);
        }
        if bytes[0..4] != MAGIC {
            return Err(FgmError::Magic);
        }
        let version = get_u16(bytes, 4);
        if version != VERSION {
            return Err(FgmError::Version(version));
        }
        if get_u16(bytes, 6) != 0 {
            return Err(FgmError::Field("flags"));
        }
        let sections = get_u32(bytes, 8);
        let len = get_u32(bytes, 12) as usize;
        if len != bytes.len() {
            return Err(if len > bytes.len() {
                FgmError::Truncated
            } else {
                FgmError::Field("payload length")
            });
        }
        let table_end = (sections as usize)
            .checked_mul(SECTION_LEN)
            .and_then(|n| n.checked_add(HEADER_LEN))
            .ok_or(FgmError::Truncated)?;
        if table_end > len {
            return Err(FgmError::Truncated);
        }
        let text_offset = get_u32(bytes, 20);
        if (text_offset as usize) > len
            || !(text_offset as usize).is_multiple_of(ALIGN)
            || (text_offset != 0 && (text_offset as usize) < table_end)
            || bytes[24..HEADER_LEN].iter().any(|&x| x != 0)
        {
            return Err(FgmError::Field("text offset"));
        }
        let view = Self {
            bytes,
            sections,
            buffer: get_u32(bytes, 16),
            text_offset,
        };
        for i in 0..sections {
            view.read_section(i)?;
        }
        Ok(view)
    }

    /// The payload's bytes, unchanged.
    pub fn bytes(&self) -> &'a [u8] {
        self.bytes
    }

    /// The buffer, in 1/65536 of the tile's width.
    pub fn buffer(&self) -> u32 {
        self.buffer
    }

    /// The bytes a reader of geometry needs: the payload up to its string
    /// tables (the whole payload when it has none). Always a multiple of
    /// 16.
    pub fn gpu_len(&self) -> usize {
        if self.text_offset == 0 {
            self.bytes.len()
        } else {
            self.text_offset as usize
        }
    }

    /// The number of sections.
    pub fn section_count(&self) -> u32 {
        self.sections
    }

    /// Section `i`, `None` past the table.
    pub fn section(&self, i: u32) -> Option<SectionView> {
        (i < self.sections)
            .then(|| self.read_section(i).ok())
            .flatten()
    }

    fn read_section(&self, i: u32) -> Result<SectionView, FgmError> {
        let b = self.bytes;
        let e = HEADER_LEN + SECTION_LEN * i as usize;
        let kind = SectionKind::from_u8(b[e + 4]).ok_or(FgmError::Field("section kind"))?;
        let s = SectionView {
            layer: get_u32(b, e),
            kind,
            index_width: b[e + 5],
            item_width: b[e + 6],
            vertex_count: get_u32(b, e + 8),
            index_count: get_u32(b, e + 12),
            item_count: get_u32(b, e + 16),
            vertices: get_u32(b, e + 24),
            indices: get_u32(b, e + 28),
            vertex_items: get_u32(b, e + 32),
            item_starts: get_u32(b, e + 36),
            item_features: get_u32(b, e + 40),
            edge_flags: if kind == SectionKind::Fill {
                get_u32(b, e + 44)
            } else {
                0
            },
            label_params: if kind == SectionKind::Label {
                get_u32(b, e + 44)
            } else {
                0
            },
            strings: get_u32(b, e + 48),
            string_count: get_u32(b, e + 52),
        };
        let widths_ok = match kind {
            SectionKind::Fill => {
                matches!(s.index_width, 2 | 4)
                    && matches!(s.item_width, 2 | 4)
                    && s.index_count.is_multiple_of(3)
            }
            SectionKind::Line => {
                s.index_width == 0 && s.index_count == 0 && matches!(s.item_width, 2 | 4)
            }
            SectionKind::Point | SectionKind::Label => {
                s.index_width == 0
                    && s.index_count == 0
                    && s.item_width == 0
                    && s.item_count == s.vertex_count
            }
        };
        let label_words = if kind == SectionKind::Label {
            (s.label_params == 0) == (s.item_count != 0)
                || (s.strings == 0) != (s.string_count == 0)
        } else {
            s.label_params != 0 || s.strings != 0 || s.string_count != 0
        };
        let reserved = b[e + 7] != 0
            || get_u32(b, e + 20) != 0
            || label_words
            || (matches!(kind, SectionKind::Line | SectionKind::Point) && get_u32(b, e + 44) != 0)
            || b[e + 56..e + SECTION_LEN].iter().any(|&x| x != 0);
        if !widths_ok || reserved {
            return Err(FgmError::Field("section widths"));
        }
        let items = u64::from(s.item_count);
        let verts = u64::from(s.vertex_count);
        self.stream(s.vertices, verts * 4, "vertices")?;
        self.stream(
            s.indices,
            u64::from(s.index_count) * u64::from(s.index_width),
            "indices",
        )?;
        self.stream(
            s.vertex_items,
            verts * u64::from(s.item_width),
            "vertex items",
        )?;
        self.stream(s.item_starts, (items + 1) * 4, "item starts")?;
        self.stream(s.item_features, items * 4, "item features")?;
        if s.edge_flags != 0 {
            self.stream(s.edge_flags, verts.div_ceil(32) * 4, "edge flags")?;
            if self.text_offset != 0 && s.edge_flags >= self.text_offset {
                return Err(FgmError::Stream("edge flags"));
            }
        }
        if kind == SectionKind::Label {
            self.stream(
                s.label_params,
                items * LABEL_PARAMS_LEN as u64,
                "label params",
            )?;
        }
        if s.label_params != 0 && self.text_offset != 0 && s.label_params >= self.text_offset {
            return Err(FgmError::Stream("label params"));
        }
        if s.string_count != 0 {
            let offsets = (u64::from(s.string_count) + 1) * 4;
            self.stream(s.strings, offsets, "string offsets")?;
            if self.text_offset == 0 || s.strings < self.text_offset {
                return Err(FgmError::Stream("string table"));
            }
            let text = u64::from(get_u32(b, s.strings as usize + 4 * s.string_count as usize));
            if u64::from(s.strings) + offsets + text > self.bytes.len() as u64 {
                return Err(FgmError::Stream("strings"));
            }
        }
        Ok(s)
    }

    fn stream(&self, offset: u32, len: u64, name: &'static str) -> Result<(), FgmError> {
        if len == 0 {
            return Ok(());
        }
        let off = offset as usize;
        if !off.is_multiple_of(ALIGN)
            || off < HEADER_LEN + SECTION_LEN * self.sections as usize
            || u64::from(offset) + len > self.bytes.len() as u64
        {
            return Err(FgmError::Stream(name));
        }
        Ok(())
    }

    /// Scans every stream: indices below the vertex count, item starts
    /// increasing and covering every vertex, vertex items matching the item
    /// starts, every line item at least two vertices long and every fill
    /// item (ring) at least three.
    pub fn validate(&self) -> Result<(), FgmError> {
        let b = self.bytes;
        for i in 0..self.sections {
            let s = self.read_section(i)?;
            let starts = |k: u32| get_u32(b, s.item_starts as usize + 4 * k as usize);
            if starts(0) != 0 || starts(s.item_count) != s.vertex_count {
                return Err(FgmError::Content("item starts cover"));
            }
            for k in 0..s.item_count {
                let (a, z) = (starts(k), starts(k + 1));
                if a > z {
                    return Err(FgmError::Content("item starts order"));
                }
                if s.kind == SectionKind::Line && z - a < 2 {
                    return Err(FgmError::Content("line item shorter than two vertices"));
                }
                if s.kind == SectionKind::Fill && z - a < 3 {
                    return Err(FgmError::Content("fill ring shorter than three vertices"));
                }
                if s.item_width != 0 {
                    for v in a..z {
                        if read_width(b, s.vertex_items, v, s.item_width) != k {
                            return Err(FgmError::Content("vertex items"));
                        }
                    }
                }
            }
            for k in 0..s.index_count {
                if read_width(b, s.indices, k, s.index_width) >= s.vertex_count {
                    return Err(FgmError::Content("index out of range"));
                }
            }
            if s.kind == SectionKind::Label {
                let mut prev = 0;
                for k in 0..=s.string_count {
                    let at = get_u32(b, s.strings as usize + 4 * k as usize);
                    if at < prev || (k == 0 && at != 0) {
                        return Err(FgmError::Content("string offsets order"));
                    }
                    prev = at;
                }
                for k in 0..s.string_count {
                    if self.string(&s, k).is_none() {
                        return Err(FgmError::Content("string is not UTF-8"));
                    }
                }
                for k in 0..s.item_count {
                    let at = s.label_params as usize + LABEL_PARAMS_LEN * k as usize;
                    if LabelPlacement::from_u8(b[at + 2]).is_none() || b[at + 3] != 0 {
                        return Err(FgmError::Content("label placement"));
                    }
                    if get_u32(b, at + 8) >= s.string_count {
                        return Err(FgmError::Content("label text"));
                    }
                }
            }
        }
        Ok(())
    }

    /// Label `k` of a label section. `None` when its placement byte is
    /// unknown (`validate` refuses that).
    pub fn label(&self, s: &SectionView, k: u32) -> Option<LabelParams> {
        let b = self.bytes;
        let at = s.label_params as usize + LABEL_PARAMS_LEN * k as usize;
        Some(LabelParams {
            priority: get_u16(b, at),
            placement: LabelPlacement::from_u8(b[at + 2])?,
            angle: get_u16(b, at + 4),
            run_px: get_u16(b, at + 6),
            text: get_u32(b, at + 8),
        })
    }

    /// String `k` of a label section's table, borrowed from the payload.
    /// `None` past the table or when the bytes are not UTF-8.
    pub fn string(&self, s: &SectionView, k: u32) -> Option<&'a str> {
        if k >= s.string_count {
            return None;
        }
        let b = self.bytes;
        let offsets = s.strings as usize;
        let data = offsets + 4 * (s.string_count as usize + 1);
        let a = get_u32(b, offsets + 4 * k as usize) as usize;
        let z = get_u32(b, offsets + 4 * (k as usize + 1)) as usize;
        let bytes = b.get(data + a..data + z)?;
        core::str::from_utf8(bytes).ok()
    }

    /// Vertex `v` of a section, unpacked. For tests and tools; the renderer
    /// reads vertices on the GPU.
    pub fn vertex(&self, s: &SectionView, v: u32) -> (u16, u16) {
        unpack_vertex(get_u32(self.bytes, s.vertices as usize + 4 * v as usize))
    }

    /// Whether the edge from vertex `k` of a fill section to the next
    /// vertex of its ring is stroked: true unless the edge flags mark it.
    pub fn edge_stroked(&self, s: &SectionView, k: u32) -> bool {
        s.edge_flags == 0
            || get_u32(self.bytes, s.edge_flags as usize + 4 * (k / 32) as usize) >> (k % 32) & 1
                == 0
    }

    /// Index `k` of a fill section.
    pub fn index(&self, s: &SectionView, k: u32) -> u32 {
        read_width(self.bytes, s.indices, k, s.index_width)
    }

    /// First vertex of item `k` (`k == item_count` gives the vertex count).
    pub fn item_start(&self, s: &SectionView, k: u32) -> u32 {
        get_u32(self.bytes, s.item_starts as usize + 4 * k as usize)
    }

    /// Feature id of item `k`.
    pub fn item_feature(&self, s: &SectionView, k: u32) -> u32 {
        get_u32(self.bytes, s.item_features as usize + 4 * k as usize)
    }
}

fn read_width(b: &[u8], offset: u32, k: u32, width: u8) -> u32 {
    let at = offset as usize + k as usize * width as usize;
    if width == 2 {
        u32::from(get_u16(b, at))
    } else {
        get_u32(b, at)
    }
}

fn width_for(count: usize) -> u8 {
    if count <= 65_536 { 2 } else { 4 }
}

fn align(n: usize) -> usize {
    n.div_ceil(ALIGN) * ALIGN
}

fn to_u32(n: usize) -> Result<u32, FgmError> {
    u32::try_from(n).map_err(|_| FgmError::TooLarge)
}

fn append_u32s(out: &mut Vec<u8>, values: &[u32]) -> Result<u32, FgmError> {
    if values.is_empty() {
        return Ok(0);
    }
    let start = out.len();
    out.reserve(values.len() * 4 + ALIGN);
    for v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.resize(align(out.len()), 0);
    to_u32(start)
}

fn append_narrow(out: &mut Vec<u8>, values: &[u32], width: u8) -> Result<u32, FgmError> {
    if values.is_empty() || width == 0 {
        return Ok(0);
    }
    if width == 4 {
        return append_u32s(out, values);
    }
    let start = out.len();
    out.reserve(values.len() * 2 + ALIGN);
    for &v in values {
        let v = u16::try_from(v).map_err(|_| FgmError::Field("index width"))?;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.resize(align(out.len()), 0);
    to_u32(start)
}

fn put_u16(out: &mut [u8], at: usize, v: u16) {
    out[at..at + 2].copy_from_slice(&v.to_le_bytes());
}

fn put_u32(out: &mut [u8], at: usize, v: u32) {
    out[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

fn get_u16(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn get_u32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        // A square (two triangles), one two-segment line and two points.
        let fill_v = [
            pack_vertex(0, 0),
            pack_vertex(100, 0),
            pack_vertex(100, 100),
            pack_vertex(0, 100),
        ];
        let line_v = [pack_vertex(1, 1), pack_vertex(2, 5), pack_vertex(9, 9)];
        let point_v = [pack_vertex(7, 7), pack_vertex(8, 8)];
        let sections = [
            SectionData {
                layer: 0,
                kind: SectionKind::Fill,
                vertices: &fill_v,
                indices: &[0, 1, 2, 0, 2, 3],
                item_starts: &[0, 4],
                item_features: &[42],
                edge_flags: &[],
                labels: &[],
                strings: &[],
            },
            SectionData {
                layer: 1,
                kind: SectionKind::Line,
                vertices: &line_v,
                indices: &[],
                item_starts: &[0, 3],
                item_features: &[7],
                edge_flags: &[],
                labels: &[],
                strings: &[],
            },
            SectionData {
                layer: 2,
                kind: SectionKind::Point,
                vertices: &point_v,
                indices: &[],
                item_starts: &[0, 1, 2],
                item_features: &[3, 4],
                edge_flags: &[],
                labels: &[],
                strings: &[],
            },
        ];
        let mut out = Vec::new();
        write_tile(&sections, DEFAULT_BUFFER, &mut out).unwrap();
        out
    }

    #[test]
    fn write_then_read() {
        let bytes = sample();
        assert_eq!(bytes.len() % ALIGN, 0);
        let view = TileView::parse(&bytes).unwrap();
        view.validate().unwrap();
        assert_eq!(view.section_count(), 3);
        assert_eq!(view.buffer(), DEFAULT_BUFFER);
        let fill = view.section(0).unwrap();
        assert_eq!(
            (fill.kind, fill.index_width, fill.item_width),
            (SectionKind::Fill, 2, 2)
        );
        assert_eq!(view.vertex(&fill, 2), (100, 100));
        assert_eq!(view.index(&fill, 5), 3);
        assert_eq!(view.item_feature(&fill, 0), 42);
        let line = view.section(1).unwrap();
        assert_eq!(view.item_start(&line, 1), 3);
        let point = view.section(2).unwrap();
        assert_eq!(point.item_width, 0);
        assert_eq!(view.item_feature(&point, 1), 4);
    }

    #[test]
    fn rejects_bad_payloads() {
        let bytes = sample();
        assert_eq!(
            TileView::parse(&bytes[..10]).unwrap_err(),
            FgmError::Truncated
        );
        assert_eq!(
            TileView::parse(&bytes[..bytes.len() - 16]).unwrap_err(),
            FgmError::Truncated
        );
        let mut bad = bytes.clone();
        bad[0] = b'X';
        assert_eq!(TileView::parse(&bad).unwrap_err(), FgmError::Magic);
        let mut bad = bytes.clone();
        bad[4] = 9;
        assert_eq!(TileView::parse(&bad).unwrap_err(), FgmError::Version(9));
        // Vertices offset of section 0 pointing past the end.
        let mut bad = bytes.clone();
        bad[HEADER_LEN + 24..HEADER_LEN + 28].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
        assert_eq!(
            TileView::parse(&bad).unwrap_err(),
            FgmError::Stream("vertices")
        );
        // An index past the vertex count parses (O(sections)) but fails validate.
        let mut bad = bytes.clone();
        let fill = TileView::parse(&bytes).unwrap().section(0).unwrap();
        let at = fill.indices as usize;
        bad[at..at + 2].copy_from_slice(&9u16.to_le_bytes());
        assert_eq!(
            TileView::parse(&bad).unwrap().validate().unwrap_err(),
            FgmError::Content("index out of range")
        );
    }

    #[test]
    fn edge_flags_round_trip() {
        // 40 vertices (two flag words): one ring, edges 3 and 33 cut.
        let vertices: Vec<u32> = (0..40).map(|i| pack_vertex(i, i * 7 % 40)).collect();
        let indices: Vec<u32> = (0..38).flat_map(|i| [0, i + 1, i + 2]).collect();
        let flags = [1 << 3, 1 << 1];
        let fill = SectionData {
            layer: 0,
            kind: SectionKind::Fill,
            vertices: &vertices,
            indices: &indices,
            item_starts: &[0, 40],
            item_features: &[0],
            edge_flags: &flags,
            labels: &[],
            strings: &[],
        };
        let mut out = Vec::new();
        write_tile(&[fill], DEFAULT_BUFFER, &mut out).unwrap();
        let view = TileView::parse(&out).unwrap();
        view.validate().unwrap();
        let s = view.section(0).unwrap();
        assert_ne!(s.edge_flags, 0);
        let cut: Vec<u32> = (0..40).filter(|&k| !view.edge_stroked(&s, k)).collect();
        assert_eq!(cut, [3, 33]);
        // Without flags no stream is written and every edge is stroked:
        // the payload is byte for byte what the writer made before flags.
        let plain = SectionData {
            edge_flags: &[],
            ..fill
        };
        let mut old = Vec::new();
        write_tile(&[plain], DEFAULT_BUFFER, &mut old).unwrap();
        let view = TileView::parse(&old).unwrap();
        let s = view.section(0).unwrap();
        assert_eq!(s.edge_flags, 0);
        assert!((0..40).all(|k| view.edge_stroked(&s, k)));
        assert_eq!(old.len() + ALIGN, out.len());
        // Wrong lengths and flags on other kinds are refused.
        let short = SectionData {
            edge_flags: &flags[..1],
            ..fill
        };
        assert_eq!(
            write_tile(&[short], DEFAULT_BUFFER, &mut Vec::new()).unwrap_err(),
            FgmError::Field("edge flags length")
        );
        let line = SectionData {
            kind: SectionKind::Line,
            indices: &[],
            ..fill
        };
        assert!(write_tile(&[line], DEFAULT_BUFFER, &mut Vec::new()).is_err());
        // A line section whose word 44 is set does not parse, nor do
        // flags past the payload's end.
        let bytes = sample();
        let mut bad = bytes.clone();
        let e = HEADER_LEN + SECTION_LEN;
        bad[e + 44..e + 48].copy_from_slice(&(HEADER_LEN as u32 + 3 * 64).to_le_bytes());
        assert!(TileView::parse(&bad).is_err());
        let mut bad = out.clone();
        bad[HEADER_LEN + 44..HEADER_LEN + 48].copy_from_slice(&(out.len() as u32).to_le_bytes());
        assert_eq!(
            TileView::parse(&bad).unwrap_err(),
            FgmError::Stream("edge flags")
        );
        // Bytes 48..64 are not a fill's.
        let mut bad = out.clone();
        bad[HEADER_LEN + 50] = 1;
        assert!(TileView::parse(&bad).is_err());
    }

    #[test]
    fn wide_sections_use_four_byte_widths() {
        // 70 000 vertices: indices and vertex items need 4 bytes (rule G8:
        // no count limit, the width follows the count).
        let n = 70_000u32;
        let vertices: Vec<u32> = (0..n)
            .map(|i| pack_vertex(i as u16, (i >> 16) as u16))
            .collect();
        let indices: Vec<u32> = (0..n - 2).flat_map(|i| [0, i + 1, i + 2]).collect();
        let s = SectionData {
            layer: 0,
            kind: SectionKind::Fill,
            vertices: &vertices,
            indices: &indices,
            item_starts: &[0, n],
            item_features: &[0],
            edge_flags: &[],
            labels: &[],
            strings: &[],
        };
        let mut out = Vec::new();
        write_tile(&[s], DEFAULT_BUFFER, &mut out).unwrap();
        let view = TileView::parse(&out).unwrap();
        view.validate().unwrap();
        let sec = view.section(0).unwrap();
        assert_eq!((sec.index_width, sec.item_width), (4, 2));
        assert_eq!(view.index(&sec, 3 * (n - 3) + 2), n - 1);
    }

    fn labelled() -> Vec<u8> {
        let point_v = [pack_vertex(7, 7)];
        let label_v = [pack_vertex(7, 9), pack_vertex(100, 200), pack_vertex(5, 5)];
        let labels = [
            LabelParams {
                priority: 0,
                placement: LabelPlacement::Point,
                angle: 0,
                run_px: 0,
                text: 1,
            },
            LabelParams {
                priority: 9,
                placement: LabelPlacement::Line,
                angle: 16_384,
                run_px: 300,
                text: 0,
            },
            LabelParams {
                priority: 9,
                placement: LabelPlacement::Line,
                angle: 100,
                run_px: 120,
                text: 0,
            },
        ];
        let sections = [
            SectionData {
                layer: 0,
                kind: SectionKind::Point,
                vertices: &point_v,
                indices: &[],
                item_starts: &[0, 1],
                item_features: &[3],
                labels: &[],
                strings: &[],
                edge_flags: &[],
            },
            SectionData {
                layer: 0,
                kind: SectionKind::Label,
                vertices: &label_v,
                indices: &[],
                item_starts: &[0, 1, 2, 3],
                item_features: &[3, 8, 8],
                labels: &labels,
                strings: &["Hangang-daero", "서울"],
                edge_flags: &[],
            },
        ];
        let mut out = Vec::new();
        write_tile(&sections, DEFAULT_BUFFER, &mut out).unwrap();
        out
    }

    #[test]
    fn label_sections_round_trip_and_keep_text_last() {
        let bytes = labelled();
        let view = TileView::parse(&bytes).unwrap();
        view.validate().unwrap();
        let s = view.section(1).unwrap();
        assert_eq!(s.kind, SectionKind::Label);
        assert_eq!((s.item_count, s.string_count), (3, 2));
        let l = view.label(&s, 1).unwrap();
        assert_eq!(
            (l.placement, l.angle, l.run_px, l.priority),
            (LabelPlacement::Line, 16_384, 300, 9)
        );
        assert_eq!(
            view.string(&s, view.label(&s, 0).unwrap().text),
            Some("서울")
        );
        assert_eq!(view.string(&s, l.text), Some("Hangang-daero"));
        assert_eq!(view.string(&s, 2), None);
        assert_eq!(view.item_feature(&s, 2), 8);
        // Every stream the GPU reads lies before the text.
        let gpu = view.gpu_len();
        assert!(gpu < bytes.len() && gpu.is_multiple_of(ALIGN));
        assert_eq!(gpu as u32, s.strings);
        assert!(s.label_params < s.strings && s.item_features < s.strings);
        // A payload without labels needs every byte.
        let plain = sample();
        assert_eq!(TileView::parse(&plain).unwrap().gpu_len(), plain.len());
    }

    #[test]
    fn rejects_bad_label_sections() {
        let bytes = labelled();
        let s = TileView::parse(&bytes).unwrap().section(1).unwrap();
        // Text index past the table.
        let mut bad = bytes.clone();
        let at = s.label_params as usize + 8;
        bad[at..at + 4].copy_from_slice(&5u32.to_le_bytes());
        assert_eq!(
            TileView::parse(&bad).unwrap().validate().unwrap_err(),
            FgmError::Content("label text")
        );
        // Unknown placement.
        let mut bad = bytes.clone();
        bad[s.label_params as usize + 2] = 7;
        assert_eq!(
            TileView::parse(&bad).unwrap().validate().unwrap_err(),
            FgmError::Content("label placement")
        );
        // Broken UTF-8 inside the second string.
        let mut bad = bytes.clone();
        let data = s.strings as usize + 4 * 3;
        bad[data + "Hangang-daero".len()] = 0xFF;
        assert_eq!(
            TileView::parse(&bad).unwrap().validate().unwrap_err(),
            FgmError::Content("string is not UTF-8")
        );
        // A text offset past the payload.
        let mut bad = bytes.clone();
        bad[20..24].copy_from_slice(&(bytes.len() as u32 + 16).to_le_bytes());
        assert_eq!(
            TileView::parse(&bad).unwrap_err(),
            FgmError::Field("text offset")
        );
        // Labels in a point section are refused by the writer.
        let v = [pack_vertex(1, 1)];
        let l = [LabelParams {
            priority: 0,
            placement: LabelPlacement::Point,
            angle: 0,
            run_px: 0,
            text: 0,
        }];
        let s = SectionData {
            layer: 0,
            kind: SectionKind::Point,
            vertices: &v,
            indices: &[],
            item_starts: &[0, 1],
            item_features: &[0],
            labels: &l,
            strings: &["x"],
            edge_flags: &[],
        };
        let mut out = Vec::new();
        assert_eq!(
            write_tile(&[s], DEFAULT_BUFFER, &mut out).unwrap_err(),
            FgmError::Field("labels outside a label section")
        );
    }

    #[test]
    fn quantization_round_trip() {
        for &t in &[-1.0 / 32.0, 0.0, 0.25, 0.5, 1.0, 1.0 + 1.0 / 32.0] {
            let q = quantize(t, DEFAULT_BUFFER);
            assert!(
                (dequantize(q, DEFAULT_BUFFER) - t).abs()
                    <= 0.5 * (1.0 + 2.0 / 32.0) / 65_535.0 + 1e-12
            );
        }
        assert_eq!(quantize(-1.0, DEFAULT_BUFFER), 0);
        assert_eq!(quantize(2.0, DEFAULT_BUFFER), u16::MAX);
    }
}

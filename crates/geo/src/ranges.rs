//! A figgy map archive read over byte ranges (#699): the host fetches the
//! ranges this reader names (HTTP range requests in a browser) and hands
//! them in; the reader does no I/O. It is the [`MapSource`] of a map chart
//! whose archive is not in memory.

use std::collections::HashMap;
use std::io::Read as _;

use bytes::Bytes;
use model::map::{MapSource, TileId, TileReply};

use crate::GeoError;
use crate::source::{AttributeValue, LayerTable};

/// A byte range of the archive: `length` bytes from `offset`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ByteRange {
    pub offset: u64,
    pub length: u64,
}

/// What the host must fetch before a tile can be answered
/// ([`PmTilesRanges::request`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fetch {
    /// A leaf directory: hand it in with [`PmTilesRanges::supply_leaf`].
    Leaf(ByteRange),
    /// The tile's payload: hand it in with [`PmTilesRanges::supply_tile`].
    Tile(ByteRange),
}

/// A PMTiles archive of FGM tiles read over byte ranges, lent to the
/// renderer's map chart as its [`MapSource`].
///
/// [`Self::new`] takes the archive's first [`Self::HEAD_BYTES`] bytes,
/// which hold the header and the root directory. For each tile the
/// renderer reports pending (`MapFrame::pending_tile_ids`),
/// [`Self::request`] names the next range to fetch: a leaf directory, then
/// the payload. A tile handed in is answered `Ready` as a slice of the
/// fetched bytes, without a copy; a tile the directories lack is `Empty`;
/// anything else is `Pending`. Tiles that share a payload (deduplicated by
/// the importer) are held once. [`Self::release`] drops a payload, for
/// example once the renderer holds it in its tile arena.
pub struct PmTilesRanges {
    header: pmtiles::Header,
    root: pmtiles::Directory,
    /// Fetched leaf directories, by their offset in the leaf section.
    leaves: HashMap<u64, pmtiles::Directory>,
    /// Fetched payloads, by their offset in the data section.
    tiles: HashMap<u64, Bytes>,
    table: Option<LayerTable>,
}

impl std::fmt::Debug for PmTilesRanges {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PmTilesRanges")
            .field("levels", &self.levels())
            .field("leaves", &self.leaves.len())
            .field("tiles", &self.tiles.len())
            .field("metadata", &self.table.is_some())
            .finish()
    }
}

/// The directory entry an archive gives a tile: a leaf directory to fetch,
/// the payload's range, or none.
enum Entry {
    Leaf(ByteRange),
    Tile(ByteRange),
    None,
}

impl PmTilesRanges {
    /// How many bytes from the archive's start [`Self::new`] reads: the
    /// header and the root directory, which the PMTiles v3 specification
    /// keeps within them.
    pub const HEAD_BYTES: u64 = 16_384;

    /// The archive whose first bytes are `head` (at least the header and
    /// the root directory; [`Self::HEAD_BYTES`] is always enough).
    pub fn new(head: Bytes) -> Result<Self, GeoError> {
        let header = pmtiles::Header::try_from_bytes(head.clone())?;
        if header.tile_compression != pmtiles::Compression::None
            && header.tile_compression != pmtiles::Compression::Unknown
        {
            return Err(GeoError::Archive(format!(
                "tiles compressed with {:?}: a figgy map archive stores them as they are",
                header.tile_compression
            )));
        }
        let start = usize::try_from(header.root_offset()).ok();
        let end = start.zip(usize::try_from(header.root_length()).ok());
        let root = match end.and_then(|(s, l)| head.get(s..s.checked_add(l)?).map(|_| (s, l))) {
            Some((s, l)) => directory(&header, head.slice(s..s + l))?,
            None => {
                return Err(GeoError::Archive(
                    "the root directory is not within the head bytes".into(),
                ));
            }
        };
        Ok(Self {
            header,
            root,
            leaves: HashMap::new(),
            tiles: HashMap::new(),
            table: None,
        })
    }

    /// The levels the archive holds.
    pub fn levels(&self) -> std::ops::RangeInclusive<u8> {
        self.header.min_zoom..=self.header.max_zoom
    }

    /// The metadata's range (the layer table: feature counts, names and
    /// attributes). Hand it in with [`Self::supply_metadata`].
    pub fn metadata_range(&self) -> ByteRange {
        ByteRange {
            offset: self.header.metadata_offset(),
            length: self.header.metadata_length(),
        }
    }

    /// Hands in the metadata fetched from [`Self::metadata_range`].
    pub fn supply_metadata(&mut self, bytes: Bytes) -> Result<(), GeoError> {
        let bytes = decompress(&self.header, bytes)?;
        let text = std::str::from_utf8(&bytes)
            .map_err(|_| GeoError::Archive("metadata is not UTF-8".into()))?;
        self.table = Some(LayerTable::parse(text)?);
        Ok(())
    }

    /// The next range to fetch before tile `id` can be answered, or `None`
    /// when it already can be (held, or not in the archive).
    pub fn request(&self, id: TileId) -> Option<Fetch> {
        match self.entry(id) {
            Entry::Leaf(range) => Some(Fetch::Leaf(range)),
            Entry::Tile(range) if !self.tiles.contains_key(&range.offset) => {
                Some(Fetch::Tile(range))
            }
            _ => None,
        }
    }

    /// Hands in the leaf directory fetched for a [`Fetch::Leaf`] range.
    pub fn supply_leaf(&mut self, range: ByteRange, bytes: Bytes) -> Result<(), GeoError> {
        let leaf_end = self
            .header
            .leaf_offset()
            .checked_add(self.header.leaf_length());
        let inside = range.offset >= self.header.leaf_offset()
            && range
                .offset
                .checked_add(range.length)
                .zip(leaf_end)
                .is_some_and(|(end, leaf_end)| end <= leaf_end);
        if !inside || bytes.len() as u64 != range.length {
            return Err(GeoError::Archive(
                "a leaf directory outside the leaf section, or cut short".into(),
            ));
        }
        let directory = directory(&self.header, bytes)?;
        self.leaves
            .insert(range.offset - self.header.leaf_offset(), directory);
        Ok(())
    }

    /// Hands in the payload fetched for tile `id`'s [`Fetch::Tile`] range.
    /// It is kept without a copy and answers every tile that shares it.
    pub fn supply_tile(&mut self, id: TileId, bytes: Bytes) -> Result<(), GeoError> {
        match self.entry(id) {
            Entry::Tile(range) if bytes.len() as u64 == range.length => {
                self.tiles.insert(range.offset, bytes);
                Ok(())
            }
            Entry::Tile(_) => Err(GeoError::Archive(format!(
                "tile {}/{}/{}: the bytes handed in are not its payload's length",
                id.z, id.x, id.y
            ))),
            _ => Err(GeoError::Archive(format!(
                "tile {}/{}/{}: its directory entry is not known yet",
                id.z, id.x, id.y
            ))),
        }
    }

    /// Drops tile `id`'s payload (and so every tile that shares it);
    /// `true` when one was held. The tile answers `Pending` again.
    pub fn release(&mut self, id: TileId) -> bool {
        match self.entry(id) {
            Entry::Tile(range) => self.tiles.remove(&range.offset).is_some(),
            _ => false,
        }
    }

    /// Bytes of payloads held.
    pub fn held_bytes(&self) -> u64 {
        self.tiles.values().map(|b| b.len() as u64).sum()
    }

    /// Layer `layer`'s name, once the metadata is handed in.
    pub fn layer_name(&self, layer: u32) -> Option<&str> {
        self.table.as_ref()?.layer_name(layer)
    }

    /// The names of layer `layer`'s attributes, once the metadata is
    /// handed in.
    pub fn attribute_names(&self, layer: u32) -> impl Iterator<Item = &str> + '_ {
        self.table
            .iter()
            .flat_map(move |table| table.attribute_names(layer))
    }

    /// Attribute `name` of `feature`, once the metadata is handed in.
    pub fn attribute(
        &self,
        feature: model::map::MapFeature,
        name: &str,
    ) -> Option<AttributeValue<'_>> {
        self.table.as_ref()?.attribute(feature, name)
    }

    /// Attribute `name` of layer `layer` as a column for the renderer's
    /// `add_column`, once the metadata is handed in (#1041); see
    /// [`crate::PmTilesSource::attribute_column`].
    #[cfg(feature = "columns")]
    pub fn attribute_column(&self, layer: u32, name: &str) -> Option<crate::AttributeColumn<'_>> {
        self.table.as_ref()?.column(layer, name)
    }

    /// Tile `id`'s entry, through the leaf directories handed in so far.
    fn entry(&self, id: TileId) -> Entry {
        let Ok(key) = pmtiles::TileId::new(id.pmtiles_id()) else {
            return Entry::None;
        };
        let mut directory = &self.root;
        // A leaf entry points at a deeper directory; the specification
        // bounds the depth, and a cycle would stop at a missing leaf.
        for _ in 0..8 {
            let Some(entry) = directory.find_tile_id(key) else {
                return Entry::None;
            };
            let range = ByteRange {
                offset: entry.offset(),
                length: u64::from(entry.length()),
            };
            if !entry.is_leaf() {
                return match self.header.data_offset().checked_add(range.offset) {
                    Some(offset) => Entry::Tile(ByteRange { offset, ..range }),
                    None => Entry::None,
                };
            }
            match self.leaves.get(&range.offset) {
                Some(leaf) => directory = leaf,
                None => {
                    return match self.header.leaf_offset().checked_add(range.offset) {
                        Some(offset) => Entry::Leaf(ByteRange { offset, ..range }),
                        None => Entry::None,
                    };
                }
            }
        }
        Entry::None
    }
}

impl MapSource for PmTilesRanges {
    fn max_level(&self) -> u8 {
        self.header.max_zoom
    }

    fn tile(&self, id: TileId) -> TileReply<'_> {
        match self.entry(id) {
            Entry::Tile(range) => self
                .tiles
                .get(&range.offset)
                .map_or(TileReply::Pending, |bytes| TileReply::Ready(bytes)),
            Entry::Leaf(_) => TileReply::Pending,
            Entry::None => TileReply::Empty,
        }
    }

    fn feature_count(&self, layer: u32) -> Option<u64> {
        self.table.as_ref()?.feature_count(layer)
    }
}

/// A directory's bytes decompressed as the header says, then parsed.
fn directory(header: &pmtiles::Header, bytes: Bytes) -> Result<pmtiles::Directory, GeoError> {
    Ok(pmtiles::Directory::try_from(decompress(header, bytes)?)?)
}

/// Directory or metadata bytes, decompressed by the archive's internal
/// compression (gzip by default, or none).
fn decompress(header: &pmtiles::Header, bytes: Bytes) -> Result<Bytes, GeoError> {
    match header.internal_compression() {
        pmtiles::Compression::None | pmtiles::Compression::Unknown => Ok(bytes),
        pmtiles::Compression::Gzip => {
            let mut out = Vec::new();
            flate2::read::GzDecoder::new(&bytes[..])
                .read_to_end(&mut out)
                .map_err(|e| GeoError::Archive(format!("internal gzip: {e}")))?;
            Ok(Bytes::from(out))
        }
        other => Err(GeoError::Archive(format!(
            "internal compression {other:?} is not supported"
        ))),
    }
}

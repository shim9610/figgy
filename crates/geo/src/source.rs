//! A figgy map archive served to the renderer (#699): the archive's bytes
//! held once, each tile lent as a slice of them ([`MapSource`]).

use std::collections::HashMap;

use model::map::{MapSource, TileId, TileReply};

use crate::GeoError;

/// A PMTiles archive of FGM tiles (what [`crate::Importer::write_pmtiles`]
/// writes), held in memory and lent to the renderer's map chart as its
/// [`MapSource`]. Every tile is a slice of the archive's bytes: nothing is
/// copied when the renderer asks for one. The index maps each tile id to its
/// byte range (deduplicated tiles share one).
pub struct PmTilesSource {
    bytes: bytes::Bytes,
    tiles: HashMap<TileId, (usize, usize)>,
    min_level: u8,
    max_level: u8,
}

impl std::fmt::Debug for PmTilesSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PmTilesSource")
            .field("bytes", &self.bytes.len())
            .field("tiles", &self.tiles.len())
            .field("levels", &(self.min_level..=self.max_level))
            .finish()
    }
}

impl PmTilesSource {
    /// The archive in file `path`, read into memory.
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self, GeoError> {
        Self::from_bytes(std::fs::read(path).map_err(GeoError::Io)?)
    }

    /// The archive in `bytes`, kept without a copy.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, GeoError> {
        let bytes = bytes::Bytes::from(bytes);
        let reader = pmtiles::PmTilesReader::try_from_source(bytes.clone())?;
        let header = reader.get_header();
        if header.tile_compression != pmtiles::Compression::None
            && header.tile_compression != pmtiles::Compression::Unknown
        {
            return Err(GeoError::Archive(format!(
                "tiles compressed with {:?}: a figgy map archive stores them as they are",
                header.tile_compression
            )));
        }
        let data = usize::try_from(header.data_offset())
            .map_err(|_| GeoError::Archive("data offset beyond memory".into()))?;
        let (min_level, max_level) = (header.min_zoom, header.max_zoom);
        let mut tiles = HashMap::new();
        for entry in reader.entries() {
            let entry = entry?;
            let start = usize::try_from(entry.offset())
                .ok()
                .and_then(|offset| offset.checked_add(data))
                .ok_or(GeoError::Archive("tile offset beyond memory".into()))?;
            let len = entry.length() as usize;
            if start.checked_add(len).is_none_or(|end| end > bytes.len()) {
                return Err(GeoError::Archive("tile past the end of the archive".into()));
            }
            for id in entry.iter_coords() {
                let Some(tile) = TileId::from_pmtiles_id(id.value()) else {
                    return Err(GeoError::Archive("tile id beyond level 31".into()));
                };
                tiles.insert(tile, (start, len));
            }
        }
        Ok(Self {
            bytes,
            tiles,
            min_level,
            max_level,
        })
    }

    /// The levels the archive holds.
    pub fn levels(&self) -> std::ops::RangeInclusive<u8> {
        self.min_level..=self.max_level
    }

    /// How many tile ids the archive addresses.
    pub fn tile_count(&self) -> usize {
        self.tiles.len()
    }
}

impl MapSource for PmTilesSource {
    fn max_level(&self) -> u8 {
        self.max_level
    }

    fn tile(&self, id: TileId) -> TileReply<'_> {
        match self.tiles.get(&id) {
            Some(&(start, len)) => self
                .bytes
                .get(start..start + len)
                .map_or(TileReply::Empty, TileReply::Ready),
            None => TileReply::Empty,
        }
    }
}

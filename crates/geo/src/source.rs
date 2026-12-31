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
    /// The metadata's layer table.
    table: LayerTable,
}

/// One attribute value of a feature, from the archive's layer table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AttributeValue<'a> {
    Number(f64),
    Category(&'a str),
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
        let table = LayerTable::parse(&reader.get_metadata()?)?;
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
            table,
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

    /// Layer `layer`'s name in the archive.
    pub fn layer_name(&self, layer: u32) -> Option<&str> {
        self.table.layer_name(layer)
    }

    /// The names of layer `layer`'s attributes, in the archive's order.
    pub fn attribute_names(&self, layer: u32) -> impl Iterator<Item = &str> + '_ {
        self.table.attribute_names(layer)
    }

    /// Attribute `name` of `feature` (a picked [`model::map::MapFeature`]),
    /// or `None` when the layer, the attribute or the feature's value is
    /// missing. Attributes live in the archive's layer table, never in
    /// tiles (`crates/model/MAP.md`).
    pub fn attribute(
        &self,
        feature: model::map::MapFeature,
        name: &str,
    ) -> Option<AttributeValue<'_>> {
        self.table.attribute(feature, name)
    }

    /// Attribute `name` of layer `layer` as a column for the renderer's
    /// `add_column`, value `i` feature `i`'s (#1041): what a map layer
    /// style colours or sizes features by. `None` when the layer or the
    /// attribute is missing.
    #[cfg(feature = "columns")]
    pub fn attribute_column(&self, layer: u32, name: &str) -> Option<crate::AttributeColumn<'_>> {
        self.table.column(layer, name)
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

    fn feature_count(&self, layer: u32) -> Option<u64> {
        self.table.feature_count(layer)
    }
}

/// An archive's layer table (`figgy_map.layers` in its metadata,
/// `crates/model/MAP.md`): each layer's feature count by layer id, and the
/// table itself for names and attributes. An archive without the table has
/// no layers.
#[derive(Debug, Default)]
pub(crate) struct LayerTable {
    features: Vec<u64>,
    layers: serde_json::Value,
}

impl LayerTable {
    pub(crate) fn parse(metadata: &str) -> Result<Self, GeoError> {
        if metadata.trim().is_empty() {
            return Ok(Self::default());
        }
        let bad = |why: &str| GeoError::Archive(format!("metadata layer table: {why}"));
        let value: serde_json::Value =
            serde_json::from_str(metadata).map_err(|e| bad(&e.to_string()))?;
        let Some(table) = value.pointer("/figgy_map/layers") else {
            return Ok(Self::default());
        };
        let layers = table.as_array().ok_or_else(|| bad("not a list"))?;
        let mut counts = vec![0u64; layers.len()];
        for layer in layers {
            let id = layer["id"]
                .as_u64()
                .ok_or_else(|| bad("a layer without an id"))?;
            let count = layer["features"]
                .as_u64()
                .ok_or_else(|| bad("a layer without a feature count"))?;
            let slot = usize::try_from(id)
                .ok()
                .and_then(|id| counts.get_mut(id))
                .ok_or_else(|| bad("a layer id past the table"))?;
            *slot = count;
        }
        Ok(Self {
            features: counts,
            layers: table.clone(),
        })
    }

    pub(crate) fn feature_count(&self, layer: u32) -> Option<u64> {
        self.features.get(layer as usize).copied()
    }

    fn layer(&self, layer: u32) -> Option<&serde_json::Value> {
        self.layers
            .as_array()?
            .iter()
            .find(|l| l["id"].as_u64() == Some(u64::from(layer)))
    }

    /// Layer `layer`'s name in the archive.
    pub(crate) fn layer_name(&self, layer: u32) -> Option<&str> {
        self.layer(layer)?["name"].as_str()
    }

    /// The names of layer `layer`'s attributes, in the archive's order.
    pub(crate) fn attribute_names(&self, layer: u32) -> impl Iterator<Item = &str> + '_ {
        self.layer(layer)
            .and_then(|l| l["attributes"].as_array())
            .into_iter()
            .flatten()
            .filter_map(|a| a["name"].as_str())
    }

    /// Attribute `name` of `feature` (a picked [`model::map::MapFeature`]),
    /// or `None` when the layer, the attribute or the feature's value is
    /// missing. Attributes live in the archive's layer table, never in
    /// tiles (`crates/model/MAP.md`).
    /// Attribute `name` of layer `layer` as a column, one value per
    /// feature id (#1041).
    #[cfg(feature = "columns")]
    pub(crate) fn column(&self, layer: u32, name: &str) -> Option<crate::AttributeColumn<'_>> {
        let attribute = self.layer(layer)?["attributes"]
            .as_array()?
            .iter()
            .find(|a| a["name"].as_str() == Some(name))?;
        crate::AttributeColumn::of(attribute)
    }

    pub(crate) fn attribute(
        &self,
        feature: model::map::MapFeature,
        name: &str,
    ) -> Option<AttributeValue<'_>> {
        let attribute = self.layer(feature.layer)?["attributes"]
            .as_array()?
            .iter()
            .find(|a| a["name"].as_str() == Some(name))?;
        let value = &attribute["values"][feature.feature as usize];
        match attribute["type"].as_str()? {
            "number" => value.as_f64().map(AttributeValue::Number),
            "category" => attribute["categories"][value.as_u64()? as usize]
                .as_str()
                .map(AttributeValue::Category),
            _ => None,
        }
    }
}

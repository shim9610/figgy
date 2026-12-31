//! Imports standard geo files into figgy map tiles (#699).
//!
//! The importer reads GeoJSON, Shapefile, FlatGeobuf, Mapbox Vector Tiles
//! and GeoParquet, projects them to Web Mercator and cuts them into a tile pyramid.
//! Each tile is an FGM payload ([`model::map::fgm`]): GPU-ready sections of
//! tile-local `u16` vertices, pre-tessellated triangles, polyline runs,
//! points and per-item attributes, which the renderer copies to the GPU
//! unchanged. The archive is a standard PMTiles v3 file (tile type
//! "unknown", payloads uncompressed) whose JSON metadata carries the layer
//! table under `figgy_map`.
//!
//! All the geometry work is done here, once: projection, simplification per
//! level (Douglas–Peucker importances at a pixel tolerance), feature thinning
//! below the deepest level, clipping with a buffer, triangulation (earcut)
//! and quantization. The deepest level keeps every vertex, up to the
//! quantization grid.
//!
//! ```no_run
//! # fn main() -> Result<(), figgy_geo::GeoError> {
//! let mut importer = figgy_geo::Importer::new(figgy_geo::ImportOptions::default());
//! importer.add_geojson("countries", std::fs::File::open("countries.geojson")?)?;
//! let stats = importer.write_pmtiles(std::fs::File::create("countries.pmtiles")?)?;
//! println!("{} tiles, levels {}..={}", stats.tiles, stats.min_zoom, stats.max_zoom);
//! # Ok(())
//! # }
//! ```

#![cfg_attr(
    not(any(
        feature = "geojson",
        feature = "shapefile",
        feature = "flatgeobuf",
        feature = "mvt",
        feature = "geoparquet"
    )),
    allow(dead_code, unused_imports)
)]

mod clip;
#[cfg(feature = "columns")]
mod columns;
#[cfg(feature = "geoparquet")]
mod geoparquet;
mod label;
#[cfg(feature = "source")]
mod ranges;
#[cfg(feature = "source")]
mod source;
mod store;
mod tiler;

#[cfg(feature = "columns")]
pub use columns::AttributeColumn;
#[cfg(feature = "source")]
pub use ranges::{ByteRange, Fetch, PmTilesRanges};
#[cfg(feature = "source")]
pub use source::{AttributeValue, PmTilesSource};

use std::io::{Seek, Write};

use model::map::TileId;
use model::map::fgm::{self, FgmError};

#[cfg_attr(
    not(any(
        feature = "geojson",
        feature = "shapefile",
        feature = "flatgeobuf",
        feature = "mvt"
    )),
    allow(unused_imports)
)]
use store::{AttrKind, Crs, Ingest, Layer};

/// Why an import failed.
#[derive(Debug)]
pub enum GeoError {
    /// Reading or writing a file.
    Io(std::io::Error),
    /// An input could not be read; the text is the reader's.
    Read(String),
    /// An input's coordinate system is not supported; the text names it.
    Crs(String),
    /// An option is out of range; the text names it.
    Option(&'static str),
    /// A tile could not be encoded.
    Format(FgmError),
    /// The PMTiles archive could not be written or read.
    Archive(String),
}

impl core::fmt::Display for GeoError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::Read(e) => write!(f, "could not read the input: {e}"),
            Self::Crs(e) => write!(f, "unsupported coordinate system: {e}"),
            Self::Option(e) => write!(f, "invalid import option: {e}"),
            Self::Format(e) => write!(f, "{e}"),
            Self::Archive(e) => write!(f, "PMTiles archive: {e}"),
        }
    }
}

impl std::error::Error for GeoError {}

impl From<std::io::Error> for GeoError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<FgmError> for GeoError {
    fn from(e: FgmError) -> Self {
        Self::Format(e)
    }
}

impl From<pmtiles::PmtError> for GeoError {
    fn from(e: pmtiles::PmtError) -> Self {
        Self::Archive(e.to_string())
    }
}

/// How the pyramid is cut.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportOptions {
    /// The first level written. Default 0.
    pub min_zoom: u8,
    /// The deepest level, which keeps every vertex. `None` picks it from the
    /// data: about four pixels per median segment, at most level 20.
    pub max_zoom: Option<u8>,
    /// Simplification tolerance below the deepest level, in pixels of a
    /// 512-pixel tile. Default 0.5.
    pub simplify_px: f64,
    /// How far each tile's geometry reaches past its edges, in 1/65536 of
    /// the tile's width. Default 2048 (1/32), enough for strokes up to 32
    /// pixels wide at the edges of a 512-pixel tile.
    pub buffer: u32,
    /// The attributes written to the layer table, by name; `None` keeps
    /// every attribute. Tiles carry only feature ids, so attributes cost
    /// nothing per tile either way.
    pub attributes: Option<Vec<String>>,
    /// The layers whose features are labelled (#699 phase 5). Each label
    /// anchor is written into one tile per level with its priority and its
    /// text; the tile's string table holds each distinct text once. Empty
    /// by default: no labels.
    pub labels: Vec<LabelOptions>,
}

/// How one layer is labelled.
#[derive(Clone, Debug, PartialEq)]
pub struct LabelOptions {
    /// The layer, by name.
    pub layer: String,
    /// The attributes tried in order: the first a feature has is its text
    /// (for example `NAME_KO`, then `NAME`). A feature with none of them
    /// is not labelled.
    pub text: Vec<String>,
    /// The number attribute that orders the labels; `None` places larger
    /// areas and longer lines first, then input order.
    pub priority: Option<LabelPriority>,
}

/// A priority attribute: a number column, smaller values first when
/// `ascending` (a rank), larger first otherwise (a population).
#[derive(Clone, Debug, PartialEq)]
pub struct LabelPriority {
    pub attribute: String,
    pub ascending: bool,
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            min_zoom: 0,
            max_zoom: None,
            simplify_px: 0.5,
            buffer: fgm::DEFAULT_BUFFER,
            attributes: None,
            labels: Vec::new(),
        }
    }
}

/// What an import wrote.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportStats {
    pub min_zoom: u8,
    pub max_zoom: u8,
    /// Tiles written (before the archive merges identical ones).
    pub tiles: u64,
    /// Payload bytes written (before merging).
    pub bytes: u64,
    pub vertices: u64,
    pub triangles: u64,
    /// Label anchors written, over every tile and level.
    pub labels: u64,
    /// Bytes of the tiles' string tables (included in `bytes`).
    pub label_text_bytes: u64,
}

/// Collects layers from input files, then writes the pyramid.
///
/// Adding to a layer name that already exists appends to that layer;
/// feature ids continue from its last feature, in input order.
#[derive(Clone, Debug)]
pub struct Importer {
    options: ImportOptions,
    layers: Vec<Layer>,
}

impl Importer {
    pub fn new(options: ImportOptions) -> Self {
        Self {
            options,
            layers: Vec::new(),
        }
    }

    fn layer(&mut self, name: &str) -> &mut Layer {
        let i = match self.layers.iter().position(|l| l.name == name) {
            Some(i) => i,
            None => {
                self.layers.push(Layer::new(name));
                self.layers.len() - 1
            }
        };
        &mut self.layers[i]
    }

    /// Reads a GeoJSON feature collection (longitude and latitude, RFC 7946)
    /// one feature at a time.
    #[cfg(feature = "geojson")]
    pub fn add_geojson<R: std::io::Read>(
        &mut self,
        layer: &str,
        reader: R,
    ) -> Result<(), GeoError> {
        let mut ingest = Ingest::new(self.layer(layer), Crs::LonLat);
        geozero::geojson::read_geojson_fc(reader, &mut ingest).map_err(store::read_error)
    }

    /// Reads a Shapefile and its `.dbf` attributes. The `.prj` beside it
    /// decides the coordinate system: geographic (WGS 84) or Web Mercator.
    /// Without a `.prj` the coordinates are taken as longitude and
    /// latitude.
    #[cfg(feature = "shapefile")]
    pub fn add_shapefile(&mut self, layer: &str, shp: &std::path::Path) -> Result<(), GeoError> {
        let crs = match std::fs::read_to_string(shp.with_extension("prj")) {
            Ok(prj) => crs_from_prj(&prj)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Crs::LonLat,
            Err(e) => return Err(e.into()),
        };
        let reader =
            geozero::shp::ShpReader::from_path(shp).map_err(|e| GeoError::Read(e.to_string()))?;
        let mut ingest = Ingest::new(self.layer(layer), crs);
        let iter = reader
            .iter_features(&mut ingest)
            .map_err(|e| GeoError::Read(e.to_string()))?;
        for record in iter {
            record.map_err(|e| GeoError::Read(e.to_string()))?;
        }
        Ok(())
    }

    /// Reads a FlatGeobuf file. Its header's CRS must be EPSG:4326 (or
    /// absent) or EPSG:3857.
    #[cfg(feature = "flatgeobuf")]
    pub fn add_flatgeobuf<R: std::io::Read + Seek>(
        &mut self,
        layer: &str,
        reader: R,
    ) -> Result<(), GeoError> {
        let fgb = flatgeobuf::FgbReader::open(reader).map_err(|e| GeoError::Read(e.to_string()))?;
        let crs = match fgb.header().crs().map(|c| c.code()) {
            None | Some(0) | Some(4326) => Crs::LonLat,
            Some(3857) | Some(900_913) => Crs::WebMercatorMetres,
            Some(code) => {
                return Err(GeoError::Crs(format!(
                    "EPSG:{code}; reproject to EPSG:4326 first"
                )));
            }
        };
        let mut features = fgb
            .select_all()
            .map_err(|e| GeoError::Read(e.to_string()))?;
        let mut ingest = Ingest::new(self.layer(layer), crs);
        features
            .process_features(&mut ingest)
            .map_err(store::read_error)
    }

    /// Reads a GeoParquet file (1.0 or 1.1): its primary geometry column,
    /// WKB or native GeoArrow, one row per feature, with its number,
    /// boolean and string columns as attributes. The column's coordinate
    /// system must be OGC:CRS84 or EPSG:4326 (or absent) or EPSG:3857.
    /// Edges are taken as planar, as for every other format.
    #[cfg(feature = "geoparquet")]
    pub fn add_geoparquet(&mut self, layer: &str, file: std::fs::File) -> Result<(), GeoError> {
        geoparquet::add(self.layer(layer), file)
    }

    /// Reads one Mapbox Vector Tile (uncompressed protobuf) of tile `tile`.
    /// Each MVT layer goes to the importer layer of the same name.
    #[cfg(feature = "mvt")]
    pub fn add_mvt(&mut self, tile: TileId, bytes: &[u8]) -> Result<(), GeoError> {
        use geozero::mvt::{Message, Tile};
        let decoded = Tile::decode(bytes).map_err(|e| GeoError::Read(e.to_string()))?;
        for mvt_layer in &decoded.layers {
            let extent = f64::from(mvt_layer.extent.unwrap_or(4096));
            let crs = Crs::TileLocal {
                z: tile.z,
                x: tile.x,
                y: tile.y,
                extent,
            };
            let mut ingest = Ingest::new(self.layer(&mvt_layer.name), crs);
            geozero::mvt::process(mvt_layer, &mut ingest).map_err(store::read_error)?;
        }
        Ok(())
    }

    /// Reads a PMTiles archive of Mapbox Vector Tiles: every tile of its
    /// deepest level. A feature that crosses tiles stays cut at the tile
    /// edges, as the archive stored it. Reads a local file, so not on the
    /// web, where the host fetches tiles and calls [`Self::add_mvt`].
    #[cfg(all(feature = "mvt", any(unix, windows)))]
    pub fn add_mvt_pmtiles(&mut self, path: &std::path::Path) -> Result<(), GeoError> {
        let reader = pmtiles::PmTilesReader::new_with_path(path)?;
        let header = reader.get_header();
        if header.tile_type != pmtiles::TileType::Mvt {
            return Err(GeoError::Read(
                "the archive does not hold vector tiles".into(),
            ));
        }
        let max = header.max_zoom;
        let entries: Vec<pmtiles::DirEntry> = reader.entries().collect::<Result<_, _>>()?;
        for entry in entries {
            for id in entry.iter_coords() {
                let Some(tile) = TileId::from_pmtiles_id(id.value()) else {
                    continue;
                };
                if tile.z != max {
                    continue;
                }
                if let Some(bytes) = reader.get_tile_decompressed(id)? {
                    self.add_mvt(tile, &bytes)?;
                }
            }
        }
        Ok(())
    }

    /// The deepest level this import will write.
    pub fn max_zoom(&self) -> u8 {
        self.options
            .max_zoom
            .unwrap_or_else(|| tiler::auto_max_zoom(&self.layers))
    }

    fn check(&self) -> Result<u8, GeoError> {
        let max = self.max_zoom();
        if max > model::map::tile::MAX_LEVEL {
            return Err(GeoError::Option("max_zoom past level 31"));
        }
        if self.options.min_zoom > max {
            return Err(GeoError::Option("min_zoom above max_zoom"));
        }
        if !(self.options.simplify_px >= 0.0 && self.options.simplify_px.is_finite()) {
            return Err(GeoError::Option("simplify_px"));
        }
        if self.options.buffer > 65_536 {
            return Err(GeoError::Option("buffer past one tile"));
        }
        for l in &self.options.labels {
            if !self.layers.iter().any(|layer| layer.name == l.layer) {
                return Err(GeoError::Option("labels name a layer that was not added"));
            }
        }
        Ok(max)
    }

    /// Cuts the pyramid and hands every non-empty tile's FGM payload to
    /// `emit`, depth first from level 0.
    pub fn tiles(
        &self,
        mut emit: impl FnMut(TileId, &[u8]) -> Result<(), GeoError>,
    ) -> Result<ImportStats, GeoError> {
        let max = self.check()?;
        tiler::run(&self.layers, &self.options, max, &mut emit)
    }

    /// The archive metadata: the layer table under `figgy_map`. Each
    /// attribute lists one value per feature, in feature id order: numbers
    /// (`null` when missing) or, for categories, indices into its
    /// `categories` (`null` when missing).
    pub fn metadata(&self) -> String {
        let keep = |name: &str| {
            self.options
                .attributes
                .as_ref()
                .is_none_or(|names| names.iter().any(|n| n == name))
        };
        let layers: Vec<serde_json::Value> = self
            .layers
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let attrs: Vec<serde_json::Value> = l
                    .attrs
                    .iter()
                    .filter(|a| keep(&a.name))
                    .map(|a| match &a.kind {
                        AttrKind::Number => {
                            let values: Vec<Option<f32>> =
                                a.values.iter().map(|&v| Some(f32::from_bits(v)).filter(|v| v.is_finite())).collect();
                            serde_json::json!({ "name": a.name, "type": "number", "values": values })
                        }
                        AttrKind::Category { categories, .. } => {
                            let values: Vec<Option<u32>> = a.values.iter().map(|&v| (v != u32::MAX).then_some(v)).collect();
                            serde_json::json!({ "name": a.name, "type": "category", "categories": categories, "values": values })
                        }
                    })
                    .collect();
                serde_json::json!({ "id": i, "name": l.name, "features": l.feature_count, "attributes": attrs })
            })
            .collect();
        serde_json::json!({
            "figgy_map": {
                "format": "FGM",
                "version": fgm::VERSION,
                "buffer": self.options.buffer,
                "tile_px": tiler::TILE_PX,
                "layers": layers,
            }
        })
        .to_string()
    }

    /// Writes the pyramid as a PMTiles v3 archive. Identical tiles are
    /// stored once.
    pub fn write_pmtiles<W: Write + Seek>(&self, writer: W) -> Result<ImportStats, GeoError> {
        let max = self.check()?;
        let mut out = pmtiles::PmTilesWriter::new(pmtiles::TileType::Unknown)
            .tile_compression(pmtiles::Compression::None)
            .min_zoom(self.options.min_zoom)
            .max_zoom(max)
            .metadata(self.metadata())
            .create(writer)?;
        let mut bounds = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for l in &self.layers {
            for &[x, y] in l.coords.iter().chain(l.points.iter().map(|(_, p)| p)) {
                bounds = [
                    bounds[0].min(x),
                    bounds[1].min(y),
                    bounds[2].max(x),
                    bounds[3].max(y),
                ];
            }
        }
        let stats = tiler::run(&self.layers, &self.options, max, &mut |tile, bytes| {
            let coord = pmtiles::TileCoord::new(tile.z, tile.x, tile.y)?;
            out.add_tile(coord, bytes)?;
            Ok(())
        })?;
        if bounds[0].is_finite() {
            let [w, n] = model::map::mercator::world_to_lon_lat(bounds[0], bounds[1]);
            let [e, s] = model::map::mercator::world_to_lon_lat(bounds[2], bounds[3]);
            out.set_bounds(w, s, e, n);
            out.set_center((w + e) / 2.0, (s + n) / 2.0, self.options.min_zoom);
        }
        out.finalize()?;
        Ok(stats)
    }
}

/// The coordinate system a `.prj` (OGC WKT) names: WGS 84 geographic or
/// Web Mercator; anything else is refused.
#[cfg(feature = "shapefile")]
fn crs_from_prj(prj: &str) -> Result<Crs, GeoError> {
    let p = prj.trim_start().to_ascii_uppercase();
    if p.starts_with("GEOGCS") || p.starts_with("GEOGCRS") || p.starts_with("GEODCRS") {
        return Ok(Crs::LonLat);
    }
    let mercator = [
        "POPULAR VISUALISATION",
        "PSEUDO-MERCATOR",
        "PSEUDO_MERCATOR",
        "MERCATOR_AUXILIARY_SPHERE",
        "3857",
        "900913",
    ];
    if (p.starts_with("PROJCS") || p.starts_with("PROJCRS"))
        && mercator.iter().any(|m| p.contains(m))
    {
        return Ok(Crs::WebMercatorMetres);
    }
    let name: String = prj.chars().take(80).collect();
    Err(GeoError::Crs(format!(
        "{name}; reproject to EPSG:4326 first"
    )))
}

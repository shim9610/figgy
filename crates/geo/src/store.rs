//! The importer's feature store: every input feature projected to world
//! units (Web Mercator, `[0, 1]²`), in flat arrays per layer.
//!
//! Memory is 16 bytes per input vertex plus 8 for its importance, and a few
//! words per path, polygon and feature. Nothing here reaches the renderer.

use std::collections::HashMap;

use geozero::error::{GeozeroError, Result as GzResult};
use geozero::{ColumnValue, FeatureProcessor, GeomProcessor, PropertyProcessor};
use model::map::mercator;

/// How input coordinates map to world units. A build with only some
/// readers constructs only their systems.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(
    not(all(
        feature = "geojson",
        feature = "shapefile",
        feature = "flatgeobuf",
        feature = "mvt",
        feature = "geoparquet"
    )),
    allow(dead_code)
)]
pub(crate) enum Crs {
    /// Longitude and latitude in degrees (EPSG:4326, CRS84).
    LonLat,
    /// Web Mercator metres (EPSG:3857).
    WebMercatorMetres,
    /// Integer coordinates inside one tile, as Mapbox Vector Tiles carry
    /// them: `(tile.x + px / extent) / 2^z`.
    TileLocal { z: u8, x: u32, y: u32, extent: f64 },
}

impl Crs {
    pub(crate) fn to_world(self, a: f64, b: f64) -> [f64; 2] {
        match self {
            Self::LonLat => mercator::lon_lat_to_world(a, b),
            Self::WebMercatorMetres => {
                const HALF: f64 = 20_037_508.342_789_244;
                [(a + HALF) / (2.0 * HALF), (HALF - b) / (2.0 * HALF)]
            }
            Self::TileLocal { z, x, y, extent } => {
                let n = (1u64 << z) as f64;
                [
                    (f64::from(x) + a / extent) / n,
                    (f64::from(y) + b / extent) / n,
                ]
            }
        }
    }
}

/// The type of an attribute column, fixed by the first value seen.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum AttrKind {
    /// Numbers and booleans, stored as `f32`; a missing value is NaN.
    Number,
    /// Strings, stored as `u32` indices into `categories`; missing is
    /// `u32::MAX`.
    Category {
        categories: Vec<String>,
        lookup: HashMap<String, u32>,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct Attr {
    pub name: String,
    pub kind: AttrKind,
    /// One value per feature (bits of an `f32` or a `u32`).
    pub values: Vec<u32>,
}

impl Attr {
    fn missing(&self) -> u32 {
        match self.kind {
            AttrKind::Number => f32::NAN.to_bits(),
            AttrKind::Category { .. } => u32::MAX,
        }
    }
}

/// One polygon: `path_count` rings from `first_path`, the first the outer.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Poly {
    pub feature: u32,
    pub first_path: u32,
    pub path_count: u32,
}

/// One layer of the store.
#[derive(Clone, Debug, Default)]
pub(crate) struct Layer {
    pub name: String,
    pub feature_count: u32,
    pub attrs: Vec<Attr>,
    pub attr_lookup: HashMap<String, usize>,
    /// Every ring and line coordinate, in world units.
    pub coords: Vec<[f64; 2]>,
    /// Path `i` is `coords[path_starts[i]..path_starts[i + 1]]`.
    pub path_starts: Vec<u32>,
    pub polys: Vec<Poly>,
    /// `(feature, path)` of every line.
    pub lines: Vec<(u32, u32)>,
    /// `(feature, position)` of every point.
    pub points: Vec<(u32, [f64; 2])>,
}

impl Layer {
    pub(crate) fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            path_starts: vec![0],
            ..Self::default()
        }
    }

    pub(crate) fn path(&self, i: u32) -> core::ops::Range<usize> {
        self.path_starts[i as usize] as usize..self.path_starts[i as usize + 1] as usize
    }

    pub(crate) fn path_count(&self) -> u32 {
        (self.path_starts.len() - 1) as u32
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Idle,
    Point,
    Line,
    Ring,
    /// Rings of a polygon whose outer ring was degenerate.
    Skip,
}

/// Feeds geozero's reader events into one layer of the store.
pub(crate) struct Ingest<'a> {
    pub layer: &'a mut Layer,
    pub crs: Crs,
    feature: u32,
    in_feature: bool,
    mode: Mode,
    in_polygon: bool,
    skip_polygon: bool,
    poly_first_path: u32,
    /// Coordinates of the path being read start here.
    path_begin: usize,
}

impl<'a> Ingest<'a> {
    pub(crate) fn new(layer: &'a mut Layer, crs: Crs) -> Self {
        Self {
            feature: layer.feature_count,
            layer,
            crs,
            in_feature: false,
            mode: Mode::Idle,
            in_polygon: false,
            skip_polygon: false,
            poly_first_path: 0,
            path_begin: 0,
        }
    }

    /// Starts a feature (readers that report geometry without features use
    /// this to make each geometry one).
    fn begin_feature(&mut self) {
        if !self.in_feature {
            self.feature = self.layer.feature_count;
            self.layer.feature_count += 1;
            for attr in &mut self.layer.attrs {
                let missing = attr.missing();
                attr.values.push(missing);
            }
            self.in_feature = true;
        }
    }

    fn end_path(&mut self) -> Option<u32> {
        let end = self.layer.coords.len();
        let min = if self.mode == Mode::Ring { 4 } else { 2 };
        if end - self.path_begin < min {
            self.layer.coords.truncate(self.path_begin);
            return None;
        }
        self.layer.path_starts.push(end as u32);
        Some(self.layer.path_count() - 1)
    }
}

impl GeomProcessor for Ingest<'_> {
    fn xy(&mut self, x: f64, y: f64, _idx: usize) -> GzResult<()> {
        if !(x.is_finite() && y.is_finite()) {
            return Ok(());
        }
        let w = self.crs.to_world(x, y);
        match self.mode {
            Mode::Point => {
                self.begin_feature();
                self.layer.points.push((self.feature, w));
            }
            Mode::Line | Mode::Ring => self.layer.coords.push(w),
            Mode::Idle | Mode::Skip => {}
        }
        Ok(())
    }

    fn point_begin(&mut self, _idx: usize) -> GzResult<()> {
        self.mode = Mode::Point;
        Ok(())
    }

    fn point_end(&mut self, _idx: usize) -> GzResult<()> {
        self.mode = Mode::Idle;
        Ok(())
    }

    fn multipoint_begin(&mut self, _size: usize, _idx: usize) -> GzResult<()> {
        self.mode = Mode::Point;
        Ok(())
    }

    fn multipoint_end(&mut self, _idx: usize) -> GzResult<()> {
        self.mode = Mode::Idle;
        Ok(())
    }

    fn linestring_begin(&mut self, _tagged: bool, size: usize, _idx: usize) -> GzResult<()> {
        self.begin_feature();
        self.mode = match (self.in_polygon, self.skip_polygon) {
            (true, true) => Mode::Skip,
            (true, false) => Mode::Ring,
            (false, _) => Mode::Line,
        };
        self.path_begin = self.layer.coords.len();
        self.layer.coords.reserve(size);
        Ok(())
    }

    fn linestring_end(&mut self, _tagged: bool, _idx: usize) -> GzResult<()> {
        let mode = self.mode;
        if mode == Mode::Skip {
            return Ok(());
        }
        if let Some(path) = self.end_path() {
            if mode == Mode::Line {
                self.layer.lines.push((self.feature, path));
            }
        } else if mode == Mode::Ring && self.layer.path_count() == self.poly_first_path {
            // A degenerate outer ring drops the whole polygon: its holes
            // are skipped until the polygon ends.
            self.skip_polygon = true;
        }
        self.mode = Mode::Idle;
        Ok(())
    }

    fn polygon_begin(&mut self, _tagged: bool, _size: usize, _idx: usize) -> GzResult<()> {
        self.begin_feature();
        self.in_polygon = true;
        self.skip_polygon = false;
        self.poly_first_path = self.layer.path_count();
        Ok(())
    }

    fn polygon_end(&mut self, _tagged: bool, _idx: usize) -> GzResult<()> {
        let count = self.layer.path_count() - self.poly_first_path;
        if count > 0 && !self.skip_polygon {
            self.layer.polys.push(Poly {
                feature: self.feature,
                first_path: self.poly_first_path,
                path_count: count,
            });
        }
        self.in_polygon = false;
        self.skip_polygon = false;
        self.mode = Mode::Idle;
        Ok(())
    }
}

impl PropertyProcessor for Ingest<'_> {
    fn property(&mut self, _idx: usize, name: &str, value: &ColumnValue) -> GzResult<bool> {
        self.begin_feature();
        let number = match *value {
            ColumnValue::Byte(v) => Some(f64::from(v)),
            ColumnValue::UByte(v) => Some(f64::from(v)),
            ColumnValue::Bool(v) => Some(f64::from(u8::from(v))),
            ColumnValue::Short(v) => Some(f64::from(v)),
            ColumnValue::UShort(v) => Some(f64::from(v)),
            ColumnValue::Int(v) => Some(f64::from(v)),
            ColumnValue::UInt(v) => Some(f64::from(v)),
            ColumnValue::Long(v) => Some(v as f64),
            ColumnValue::ULong(v) => Some(v as f64),
            ColumnValue::Float(v) => Some(f64::from(v)),
            ColumnValue::Double(v) => Some(v),
            _ => None,
        };
        let text = match *value {
            ColumnValue::String(s) | ColumnValue::DateTime(s) => Some(s),
            _ => None,
        };
        if number.is_none() && text.is_none() {
            // JSON and binary values are not attributes.
            return Ok(false);
        }
        let layer = &mut *self.layer;
        let index = match layer.attr_lookup.get(name) {
            Some(&i) => i,
            None => {
                let kind = if number.is_some() {
                    AttrKind::Number
                } else {
                    AttrKind::Category {
                        categories: Vec::new(),
                        lookup: HashMap::new(),
                    }
                };
                let mut attr = Attr {
                    name: name.to_owned(),
                    kind,
                    values: Vec::new(),
                };
                let missing = attr.missing();
                attr.values.resize(layer.feature_count as usize, missing);
                layer.attrs.push(attr);
                layer
                    .attr_lookup
                    .insert(name.to_owned(), layer.attrs.len() - 1);
                layer.attrs.len() - 1
            }
        };
        let attr = &mut layer.attrs[index];
        let bits = match (&mut attr.kind, number, text) {
            (AttrKind::Number, Some(n), _) => Some((n as f32).to_bits()),
            (AttrKind::Number, None, Some(s)) => s.trim().parse::<f32>().ok().map(f32::to_bits),
            (AttrKind::Category { categories, lookup }, _, text) => {
                let owned;
                let s = match (text, number) {
                    (Some(s), _) => s,
                    (None, Some(n)) => {
                        owned = n.to_string();
                        owned.as_str()
                    }
                    (None, None) => return Ok(false),
                };
                let next = categories.len() as u32;
                let id = *lookup.entry(s.to_owned()).or_insert_with(|| {
                    categories.push(s.to_owned());
                    next
                });
                Some(id)
            }
            _ => None,
        };
        if let Some(bits) = bits {
            attr.values[self.feature as usize] = bits;
        }
        Ok(false)
    }
}

impl FeatureProcessor for Ingest<'_> {
    fn feature_begin(&mut self, _idx: u64) -> GzResult<()> {
        self.in_feature = false;
        self.begin_feature();
        Ok(())
    }

    fn feature_end(&mut self, _idx: u64) -> GzResult<()> {
        self.in_feature = false;
        self.mode = Mode::Idle;
        self.in_polygon = false;
        Ok(())
    }
}

/// Maps a reader failure into the importer's error.
#[cfg_attr(
    not(any(feature = "geojson", feature = "flatgeobuf", feature = "mvt")),
    allow(dead_code)
)]
pub(crate) fn read_error(e: GeozeroError) -> crate::GeoError {
    crate::GeoError::Read(e.to_string())
}

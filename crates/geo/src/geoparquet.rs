//! GeoParquet input (#699 phase 6).
//!
//! The file's `geo` metadata names the primary geometry column, its
//! encoding (WKB or native GeoArrow) and its coordinate system. The file is
//! read one record batch at a time, and only the columns the import uses:
//! the primary geometry and the top-level number, boolean and string
//! columns, which become attributes. Each row is one feature, fed to the
//! same [`Ingest`] as every other reader, so nothing past one batch is held
//! besides what the importer keeps for every format.

use std::sync::Arc;

use arrow_array::cast::AsArray;
use arrow_array::types::{
    Float32Type, Float64Type, Int8Type, Int16Type, Int32Type, Int64Type, UInt8Type, UInt16Type,
    UInt32Type, UInt64Type,
};
use arrow_array::{Array, ArrayRef, RecordBatch};
use arrow_schema::{DataType, Field};
use geo_traits::{
    CoordTrait, GeometryCollectionTrait, GeometryTrait, GeometryType, LineStringTrait, LineTrait,
    MultiLineStringTrait, MultiPointTrait, MultiPolygonTrait, PointTrait, PolygonTrait, RectTrait,
    TriangleTrait,
};
use geoarrow_array::GeoArrowArrayAccessor;
use geoarrow_array::array::from_arrow_array;
use geoarrow_array::downcast_geoarrow_array;
use geoparquet::reader::{GeoParquetReaderBuilder, GeoParquetRecordBatchReader};
use geozero::{ColumnValue, FeatureProcessor, GeomProcessor, PropertyProcessor};
use parquet::arrow::ProjectionMask;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;

use crate::GeoError;
use crate::store::{Crs, Ingest, Layer};

/// Rows per record batch: bounds the memory the reader holds at once.
const BATCH_ROWS: usize = 8192;

fn read(e: impl std::fmt::Display) -> GeoError {
    GeoError::Read(e.to_string())
}

/// Reads every row of a GeoParquet file into `layer`.
pub(crate) fn add(layer: &mut Layer, file: std::fs::File) -> Result<(), GeoError> {
    let builder = ParquetRecordBatchReaderBuilder::try_new(file).map_err(read)?;
    let meta = builder
        .geoparquet_metadata()
        .ok_or_else(|| GeoError::Read("the file has no GeoParquet metadata".into()))?
        .map_err(read)?;
    let primary = meta.primary_column.clone();
    let column = meta
        .columns
        .get(&primary)
        .ok_or_else(|| GeoError::Read(format!("no metadata for column {primary}")))?;
    let crs = crs_of(column.crs.as_ref())?;

    // Only the primary geometry and the attribute columns are decoded.
    let schema = builder.schema().clone();
    let keep: Vec<usize> = schema
        .fields()
        .iter()
        .enumerate()
        .filter(|(_, f)| *f.name() == primary || is_attribute(f.data_type()))
        .map(|(i, _)| i)
        .collect();
    let target = builder
        .geoarrow_schema(&meta, false, Default::default())
        .map_err(read)?;
    let target = Arc::new(target.project(&keep).map_err(read)?);
    let mask = ProjectionMask::roots(builder.parquet_schema(), keep.iter().copied());
    let geometry = target
        .index_of(&primary)
        .map_err(|_| GeoError::Read(format!("no column {primary}")))?;
    let reader = builder
        .with_projection(mask)
        .with_batch_size(BATCH_ROWS)
        .build()
        .map_err(read)?;
    let batches = GeoParquetRecordBatchReader::try_new(reader, target.clone()).map_err(read)?;

    let mut ingest = Ingest::new(layer, crs);
    for batch in batches {
        let batch = batch.map_err(read)?;
        add_batch(&mut ingest, &batch, target.field(geometry), geometry)?;
    }
    Ok(())
}

/// The coordinate system of a GeoParquet column: absent means OGC:CRS84
/// (longitude and latitude); a PROJJSON object or a string names its own.
fn crs_of(crs: Option<&serde_json::Value>) -> Result<Crs, GeoError> {
    use serde_json::Value;
    let Some(crs) = crs else {
        return Ok(Crs::LonLat);
    };
    let id = match crs {
        // An explicit null: the coordinate system is unknown; the
        // coordinates are taken as longitude and latitude, as other readers
        // do without one.
        Value::Null => return Ok(Crs::LonLat),
        Value::String(s) => s.clone(),
        Value::Object(o) => match o.get("id") {
            Some(Value::Object(id)) => {
                let authority = id.get("authority").and_then(Value::as_str).unwrap_or("");
                let code = match id.get("code") {
                    Some(Value::String(s)) => s.clone(),
                    Some(Value::Number(n)) => n.to_string(),
                    _ => String::new(),
                };
                format!("{authority}:{code}")
            }
            _ => String::new(),
        },
        _ => String::new(),
    };
    match id.to_ascii_uppercase().as_str() {
        "OGC:CRS84" | "EPSG:4326" | "OGC:84" => Ok(Crs::LonLat),
        "EPSG:3857" | "EPSG:900913" => Ok(Crs::WebMercatorMetres),
        "" => Err(GeoError::Crs(
            "a coordinate system without an id; reproject to EPSG:4326 first".into(),
        )),
        other => Err(GeoError::Crs(format!(
            "{other}; reproject to EPSG:4326 first"
        ))),
    }
}

/// Whether a column becomes an attribute: numbers, booleans and strings
/// (dictionary-encoded strings too). Nested, binary and temporal columns
/// are left unread.
fn is_attribute(ty: &DataType) -> bool {
    match ty {
        DataType::Boolean
        | DataType::Int8
        | DataType::Int16
        | DataType::Int32
        | DataType::Int64
        | DataType::UInt8
        | DataType::UInt16
        | DataType::UInt32
        | DataType::UInt64
        | DataType::Float32
        | DataType::Float64
        | DataType::Utf8
        | DataType::LargeUtf8
        | DataType::Utf8View => true,
        DataType::Dictionary(_, value) => {
            matches!(**value, DataType::Utf8 | DataType::LargeUtf8)
        }
        _ => false,
    }
}

fn add_batch(
    ingest: &mut Ingest<'_>,
    batch: &RecordBatch,
    field: &Field,
    geometry: usize,
) -> Result<(), GeoError> {
    let column = batch.column(geometry);
    let geoms = from_arrow_array(column.as_ref(), field).map_err(read)?;
    // Dictionary strings are read through their plain form, one batch at a
    // time.
    let mut columns: Vec<(&str, ArrayRef)> = Vec::new();
    for (i, f) in batch.schema_ref().fields().iter().enumerate() {
        if i == geometry {
            continue;
        }
        let array = batch.column(i).clone();
        let array = match f.data_type() {
            DataType::Dictionary(..) => arrow_cast::cast(&array, &DataType::Utf8).map_err(read)?,
            _ => array,
        };
        columns.push((f.name().as_str(), array));
    }
    let geoms = geoms.as_ref();
    for row in 0..batch.num_rows() {
        ingest.feature_begin(row as u64).map_err(read)?;
        for (index, (name, array)) in columns.iter().enumerate() {
            property(ingest, index, name, array, row)?;
        }
        if !geoms.is_null(row) {
            downcast_geoarrow_array!(geoms, process_row, row, &mut *ingest)?;
        }
        ingest.feature_end(row as u64).map_err(read)?;
    }
    Ok(())
}

fn process_row<'a, A: GeoArrowArrayAccessor<'a>>(
    array: &'a A,
    row: usize,
    ingest: &mut Ingest<'_>,
) -> Result<(), GeoError> {
    let geometry = array.value(row).map_err(read)?;
    walk(&geometry, ingest).map_err(read)
}

fn property(
    ingest: &mut Ingest<'_>,
    index: usize,
    name: &str,
    array: &ArrayRef,
    row: usize,
) -> Result<(), GeoError> {
    if array.is_null(row) {
        return Ok(());
    }
    let value = match array.data_type() {
        DataType::Boolean => ColumnValue::Bool(array.as_boolean().value(row)),
        DataType::Int8 => ColumnValue::Byte(array.as_primitive::<Int8Type>().value(row)),
        DataType::Int16 => ColumnValue::Short(array.as_primitive::<Int16Type>().value(row)),
        DataType::Int32 => ColumnValue::Int(array.as_primitive::<Int32Type>().value(row)),
        DataType::Int64 => ColumnValue::Long(array.as_primitive::<Int64Type>().value(row)),
        DataType::UInt8 => ColumnValue::UByte(array.as_primitive::<UInt8Type>().value(row)),
        DataType::UInt16 => ColumnValue::UShort(array.as_primitive::<UInt16Type>().value(row)),
        DataType::UInt32 => ColumnValue::UInt(array.as_primitive::<UInt32Type>().value(row)),
        DataType::UInt64 => ColumnValue::ULong(array.as_primitive::<UInt64Type>().value(row)),
        DataType::Float32 => ColumnValue::Float(array.as_primitive::<Float32Type>().value(row)),
        DataType::Float64 => ColumnValue::Double(array.as_primitive::<Float64Type>().value(row)),
        DataType::Utf8 => ColumnValue::String(array.as_string::<i32>().value(row)),
        DataType::LargeUtf8 => ColumnValue::String(array.as_string::<i64>().value(row)),
        DataType::Utf8View => ColumnValue::String(array.as_string_view().value(row)),
        _ => return Ok(()),
    };
    ingest.property(index, name, &value).map_err(read)?;
    Ok(())
}

type Gz = geozero::error::Result<()>;

/// Feeds one geometry to the importer, as geozero's readers do.
fn walk<G: GeometryTrait<T = f64>>(geometry: &G, p: &mut Ingest<'_>) -> Gz {
    match geometry.as_type() {
        GeometryType::Point(g) => point(g, p),
        GeometryType::LineString(g) => line_string(g, true, p),
        GeometryType::Polygon(g) => polygon(g, true, p),
        GeometryType::MultiPoint(g) => {
            p.multipoint_begin(g.num_points(), 0)?;
            for point in g.points() {
                if let Some(c) = point.coord() {
                    p.xy(c.x(), c.y(), 0)?;
                }
            }
            p.multipoint_end(0)
        }
        GeometryType::MultiLineString(g) => {
            for line in g.line_strings() {
                line_string(&line, true, p)?;
            }
            Ok(())
        }
        GeometryType::MultiPolygon(g) => {
            for poly in g.polygons() {
                polygon(&poly, true, p)?;
            }
            Ok(())
        }
        GeometryType::GeometryCollection(g) => {
            for inner in g.geometries() {
                walk(&inner, p)?;
            }
            Ok(())
        }
        GeometryType::Rect(g) => {
            let (min, max) = (g.min(), g.max());
            let ring = [
                (min.x(), min.y()),
                (max.x(), min.y()),
                (max.x(), max.y()),
                (min.x(), max.y()),
                (min.x(), min.y()),
            ];
            p.polygon_begin(true, 1, 0)?;
            coords(ring.into_iter(), ring.len(), false, p)?;
            p.polygon_end(true, 0)
        }
        GeometryType::Triangle(g) => {
            let [a, b, c] = [g.first(), g.second(), g.third()].map(|c| (c.x(), c.y()));
            let ring = [a, b, c, a];
            p.polygon_begin(true, 1, 0)?;
            coords(ring.into_iter(), ring.len(), false, p)?;
            p.polygon_end(true, 0)
        }
        GeometryType::Line(g) => {
            let ends = [g.start(), g.end()].map(|c| (c.x(), c.y()));
            coords(ends.into_iter(), 2, true, p)
        }
    }
}

fn point<P: PointTrait<T = f64>>(g: &P, p: &mut Ingest<'_>) -> Gz {
    // An empty point (no coordinate) adds nothing.
    let Some(c) = g.coord() else {
        return Ok(());
    };
    p.point_begin(0)?;
    p.xy(c.x(), c.y(), 0)?;
    p.point_end(0)
}

fn line_string<L: LineStringTrait<T = f64>>(g: &L, tagged: bool, p: &mut Ingest<'_>) -> Gz {
    let n = g.num_coords();
    coords(g.coords().map(|c| (c.x(), c.y())), n, tagged, p)
}

fn coords(
    points: impl Iterator<Item = (f64, f64)>,
    n: usize,
    tagged: bool,
    p: &mut Ingest<'_>,
) -> Gz {
    p.linestring_begin(tagged, n, 0)?;
    for (x, y) in points {
        p.xy(x, y, 0)?;
    }
    p.linestring_end(tagged, 0)
}

fn polygon<Y: PolygonTrait<T = f64>>(g: &Y, tagged: bool, p: &mut Ingest<'_>) -> Gz {
    let Some(exterior) = g.exterior() else {
        return Ok(());
    };
    p.polygon_begin(tagged, 1 + g.num_interiors(), 0)?;
    line_string(&exterior, false, p)?;
    for ring in g.interiors() {
        line_string(&ring, false, p)?;
    }
    p.polygon_end(tagged, 0)
}

//! GeoParquet input: the same features read from GeoJSON and from
//! GeoParquet (WKB and native GeoArrow encodings) give the same tiles.

#![cfg(feature = "geoparquet")]

use std::path::PathBuf;
use std::sync::Arc;

use arrow_array::{ArrayRef, Float64Array, RecordBatch, StringArray};
use arrow_schema::{DataType, Field, Schema};
use figgy_geo::{GeoError, ImportOptions, Importer};
use geo_types::{Geometry, LineString, Point, Polygon, coord};
use geoarrow_array::GeoArrowArray;
use geoarrow_array::builder::{GeometryBuilder, PolygonBuilder};
use geoarrow_schema::{Crs, Dimension, GeometryType, Metadata, PolygonType};
use geoparquet::writer::{
    GeoParquetRecordBatchEncoder, GeoParquetWriterEncoding, GeoParquetWriterOptionsBuilder,
};
use parquet::arrow::ArrowWriter;
use parquet::basic::{Compression, ZstdLevel};
use parquet::file::properties::WriterProperties;

const GEOJSON: &str = r#"{
  "type": "FeatureCollection",
  "features": [
    { "type": "Feature", "properties": { "name": "park", "pop": 12.5 },
      "geometry": { "type": "Polygon", "coordinates": [
        [[126.90, 37.50], [127.10, 37.50], [127.10, 37.60], [126.90, 37.60], [126.90, 37.50]],
        [[126.95, 37.52], [126.95, 37.55], [127.00, 37.55], [127.00, 37.52], [126.95, 37.52]] ] } },
    { "type": "Feature", "properties": { "name": "river", "pop": 3 },
      "geometry": { "type": "LineString", "coordinates": [[126.80, 37.55], [126.95, 37.56], [127.20, 37.54]] } },
    { "type": "Feature", "properties": { "name": "station" },
      "geometry": { "type": "Point", "coordinates": [126.9707, 37.5547] } }
  ]
}"#;

fn park() -> Polygon {
    Polygon::new(
        LineString::from(vec![
            (126.90, 37.50),
            (127.10, 37.50),
            (127.10, 37.60),
            (126.90, 37.60),
            (126.90, 37.50),
        ]),
        vec![LineString::from(vec![
            (126.95, 37.52),
            (126.95, 37.55),
            (127.00, 37.55),
            (127.00, 37.52),
            (126.95, 37.52),
        ])],
    )
}

fn all_three() -> Vec<Geometry> {
    vec![
        Geometry::Polygon(park()),
        Geometry::LineString(LineString::from(vec![
            (126.80, 37.55),
            (126.95, 37.56),
            (127.20, 37.54),
        ])),
        Geometry::Point(Point(coord! { x: 126.9707, y: 37.5547 })),
    ]
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("figgy-geo-gpq-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

/// Writes a GeoParquet file of `geometry` beside `name` and `pop`, in
/// batches of `batch` rows.
fn write(
    path: &PathBuf,
    geometry: Arc<dyn GeoArrowArray>,
    names: &[&str],
    pops: &[Option<f64>],
    encoding: GeoParquetWriterEncoding,
    batch: usize,
) {
    let schema = Arc::new(Schema::new(vec![
        Field::new("name", DataType::Utf8, false),
        Field::new("pop", DataType::Float64, true),
        geometry.data_type().to_field("geometry", true),
    ]));
    let options = GeoParquetWriterOptionsBuilder::default()
        .set_encoding(encoding)
        .build();
    let mut encoder = GeoParquetRecordBatchEncoder::try_new(&schema, &options).unwrap();
    let props = WriterProperties::builder()
        .set_compression(Compression::ZSTD(ZstdLevel::default()))
        .build();
    let file = std::fs::File::create(path).unwrap();
    let mut writer = ArrowWriter::try_new(file, encoder.target_schema(), Some(props)).unwrap();
    let rows = names.len();
    let mut start = 0;
    while start < rows {
        let len = batch.min(rows - start);
        let columns: Vec<ArrayRef> = vec![
            Arc::new(StringArray::from(names[start..start + len].to_vec())),
            Arc::new(Float64Array::from(pops[start..start + len].to_vec())),
            geometry.slice(start, len).to_array_ref(),
        ];
        let batch = RecordBatch::try_new(schema.clone(), columns).unwrap();
        writer
            .write(&encoder.encode_record_batch(&batch).unwrap())
            .unwrap();
        start += len;
    }
    writer.append_key_value_metadata(encoder.into_keyvalue().unwrap());
    writer.finish().unwrap();
}

fn mixed(geoms: &[Geometry], crs: Crs) -> Arc<dyn GeoArrowArray> {
    let typ = GeometryType::new(Arc::new(Metadata::new(crs, None)));
    let some: Vec<Option<Geometry>> = geoms.iter().cloned().map(Some).collect();
    Arc::new(
        GeometryBuilder::from_nullable_geometries(&some, typ)
            .unwrap()
            .finish(),
    )
}

/// A minimal PROJJSON object naming an EPSG code, as GeoParquet stores a
/// coordinate system.
fn projjson(name: &str, code: u32) -> Crs {
    Crs::from_projjson(serde_json::json!({
        "type": "ProjectedCRS",
        "name": name,
        "id": { "authority": "EPSG", "code": code }
    }))
}

fn tiles(imp: &Importer) -> Vec<(model::map::TileId, Vec<u8>)> {
    let mut out = Vec::new();
    imp.tiles(|t, b| {
        out.push((t, b.to_vec()));
        Ok(())
    })
    .unwrap();
    out
}

fn options() -> ImportOptions {
    ImportOptions {
        max_zoom: Some(8),
        ..ImportOptions::default()
    }
}

fn assert_same(a: &Importer, b: &Importer) {
    let (ta, tb) = (tiles(a), tiles(b));
    assert!(!ta.is_empty());
    assert_eq!(ta.len(), tb.len());
    for ((ia, ba), (ib, bb)) in ta.iter().zip(&tb) {
        assert_eq!(ia, ib);
        assert_eq!(ba, bb, "tile {ia:?} differs");
    }
    assert_eq!(a.metadata(), b.metadata());
}

#[test]
fn wkb_geoparquet_reads_like_geojson() {
    let path = temp("wkb.parquet");
    write(
        &path,
        mixed(&all_three(), Crs::default()),
        &["park", "river", "station"],
        &[Some(12.5), Some(3.0), None],
        GeoParquetWriterEncoding::WKB,
        2,
    );
    let mut from_json = Importer::new(options());
    from_json.add_geojson("city", GEOJSON.as_bytes()).unwrap();
    let mut from_gpq = Importer::new(options());
    from_gpq
        .add_geoparquet("city", std::fs::File::open(&path).unwrap())
        .unwrap();
    assert_same(&from_json, &from_gpq);
}

#[test]
fn native_geoarrow_geoparquet_reads_like_geojson() {
    // Native encoding holds one geometry type per column: the park alone.
    let json = GEOJSON
        .split("\n    { \"type\": \"Feature\", \"properties\": { \"name\": \"river\"")
        .next()
        .unwrap()
        .trim_end()
        .trim_end_matches(',')
        .to_owned()
        + "]}";
    let typ = PolygonType::new(Dimension::XY, Default::default());
    let polygons = PolygonBuilder::from_polygons(&[park()], typ).finish();
    let path = temp("native.parquet");
    write(
        &path,
        Arc::new(polygons),
        &["park"],
        &[Some(12.5)],
        GeoParquetWriterEncoding::GeoArrow,
        1,
    );
    let mut from_json = Importer::new(options());
    from_json.add_geojson("city", json.as_bytes()).unwrap();
    let mut from_gpq = Importer::new(options());
    from_gpq
        .add_geoparquet("city", std::fs::File::open(&path).unwrap())
        .unwrap();
    assert_same(&from_json, &from_gpq);
}

#[test]
fn web_mercator_metres_read_like_degrees() {
    // The same three features in EPSG:3857 metres.
    const HALF: f64 = 20_037_508.342_789_244;
    let to_metres = |x: f64, y: f64| {
        let w = model::map::mercator::lon_lat_to_world(x, y);
        (w[0] * 2.0 * HALF - HALF, HALF - w[1] * 2.0 * HALF)
    };
    let line = |ls: &LineString| -> LineString {
        ls.0.iter()
            .map(|c| {
                let (x, y) = to_metres(c.x, c.y);
                coord! { x: x, y: y }
            })
            .collect()
    };
    let metres: Vec<Geometry> = all_three()
        .iter()
        .map(|g| match g {
            Geometry::Polygon(p) => Geometry::Polygon(Polygon::new(
                line(p.exterior()),
                p.interiors().iter().map(line).collect(),
            )),
            Geometry::LineString(l) => Geometry::LineString(line(l)),
            Geometry::Point(p) => {
                let (x, y) = to_metres(p.x(), p.y());
                Geometry::Point(Point(coord! { x: x, y: y }))
            }
            _ => unreachable!(),
        })
        .collect();
    let path = temp("metres.parquet");
    write(
        &path,
        mixed(&metres, projjson("WGS 84 / Pseudo-Mercator", 3857)),
        &["park", "river", "station"],
        &[Some(12.5), Some(3.0), None],
        GeoParquetWriterEncoding::WKB,
        3,
    );
    let mut from_json = Importer::new(options());
    from_json.add_geojson("city", GEOJSON.as_bytes()).unwrap();
    let mut from_gpq = Importer::new(options());
    from_gpq
        .add_geoparquet("city", std::fs::File::open(&path).unwrap())
        .unwrap();
    // Metres round-trip through f64 within the quantization grid; compare
    // the tile set and the feature table, then the payloads.
    assert_same(&from_json, &from_gpq);
}

#[test]
fn another_coordinate_system_is_refused() {
    let path = temp("utm.parquet");
    write(
        &path,
        mixed(&all_three(), projjson("WGS 84 / UTM zone 52N", 32652)),
        &["park", "river", "station"],
        &[Some(12.5), Some(3.0), None],
        GeoParquetWriterEncoding::WKB,
        3,
    );
    let mut imp = Importer::new(options());
    let err = imp
        .add_geoparquet("city", std::fs::File::open(&path).unwrap())
        .unwrap_err();
    assert!(
        matches!(&err, GeoError::Crs(s) if s.contains("EPSG:32652")),
        "{err:?}"
    );
}

#[test]
fn a_plain_parquet_file_is_refused() {
    let path = temp("plain.parquet");
    let schema = Arc::new(Schema::new(vec![Field::new(
        "pop",
        DataType::Float64,
        true,
    )]));
    let batch = RecordBatch::try_new(
        schema.clone(),
        vec![Arc::new(Float64Array::from(vec![1.0, 2.0])) as ArrayRef],
    )
    .unwrap();
    let mut writer =
        ArrowWriter::try_new(std::fs::File::create(&path).unwrap(), schema, None).unwrap();
    writer.write(&batch).unwrap();
    writer.finish().unwrap();
    let mut imp = Importer::new(options());
    let err = imp
        .add_geoparquet("city", std::fs::File::open(&path).unwrap())
        .unwrap_err();
    assert!(
        matches!(&err, GeoError::Read(s) if s.contains("GeoParquet")),
        "{err:?}"
    );
}

#[test]
fn rows_past_one_batch_all_arrive() {
    // More rows than one read batch (8192), so the reader crosses batches.
    let n = 20_000;
    let points: Vec<Geometry> = (0..n)
        .map(|i| {
            let t = i as f64 / n as f64;
            Geometry::Point(Point(
                coord! { x: -170.0 + 340.0 * t, y: -60.0 + 120.0 * t },
            ))
        })
        .collect();
    let names: Vec<String> = (0..n).map(|i| format!("p{}", i % 7)).collect();
    let name_refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let pops: Vec<Option<f64>> = (0..n).map(|i| Some(i as f64)).collect();
    let path = temp("many.parquet");
    write(
        &path,
        mixed(&points, Crs::default()),
        &name_refs,
        &pops,
        GeoParquetWriterEncoding::WKB,
        5000,
    );
    let mut json = String::from(r#"{"type":"FeatureCollection","features":["#);
    for i in 0..n {
        let t = i as f64 / n as f64;
        if i > 0 {
            json.push(',');
        }
        json.push_str(&format!(
            r#"{{"type":"Feature","properties":{{"name":"p{}","pop":{}}},"geometry":{{"type":"Point","coordinates":[{},{}]}}}}"#,
            i % 7,
            i,
            -170.0 + 340.0 * t,
            -60.0 + 120.0 * t
        ));
    }
    json.push_str("]}");
    let mut from_json = Importer::new(options());
    from_json.add_geojson("pts", json.as_bytes()).unwrap();
    let mut from_gpq = Importer::new(options());
    from_gpq
        .add_geoparquet("pts", std::fs::File::open(&path).unwrap())
        .unwrap();
    assert_same(&from_json, &from_gpq);
}

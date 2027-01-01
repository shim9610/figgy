//! End-to-end imports: each reader into a PMTiles archive of FGM tiles,
//! read back through the PMTiles reader and the FGM parser.

use std::io::Cursor;
use std::path::PathBuf;

use figgy_geo::{ImportOptions, Importer};
use model::map::fgm::{self, SectionKind, TileView};
use model::map::{TileId, mercator};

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

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("figgy-geo-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

/// Every tile of the archive, validated.
fn read_archive(path: &PathBuf) -> (String, Vec<(TileId, Vec<u8>)>) {
    let reader = pmtiles::PmTilesReader::new_with_path(path).unwrap();
    assert_eq!(reader.get_header().tile_type, pmtiles::TileType::Unknown);
    assert_eq!(
        reader.get_header().tile_compression,
        pmtiles::Compression::None
    );
    let meta = reader.get_metadata().unwrap();
    let (min, max) = (reader.get_header().min_zoom, reader.get_header().max_zoom);
    let mut tiles = Vec::new();
    for z in min..=max {
        let n = 1u32 << z;
        for x in 0..n {
            for y in 0..n {
                let coord = pmtiles::TileCoord::new(z, x, y).unwrap();
                if let Some(bytes) = reader.get_tile(coord).unwrap() {
                    TileView::parse(&bytes).unwrap().validate().unwrap();
                    tiles.push((TileId::new(z, x, y).unwrap(), bytes.to_vec()));
                }
            }
        }
    }
    (meta, tiles)
}

/// Longitude and latitude of vertex `v` of section `s` in `tile`.
fn lon_lat(view: &TileView<'_>, s: &model::map::SectionView, v: u32, tile: TileId) -> [f64; 2] {
    let (qx, qy) = view.vertex(s, v);
    let n = (1u64 << tile.z) as f64;
    let wx = (f64::from(tile.x) + fgm::dequantize(qx, view.buffer())) / n;
    let wy = (f64::from(tile.y) + fgm::dequantize(qy, view.buffer())) / n;
    mercator::world_to_lon_lat(wx, wy)
}

#[test]
fn geojson_round_trip() {
    let mut importer = Importer::new(ImportOptions {
        max_zoom: Some(10),
        ..ImportOptions::default()
    });
    importer.add_geojson("city", GEOJSON.as_bytes()).unwrap();
    let path = temp("geojson.pmtiles");
    let stats = importer
        .write_pmtiles(std::fs::File::create(&path).unwrap())
        .unwrap();
    assert_eq!((stats.min_zoom, stats.max_zoom), (0, 10));
    let (meta, tiles) = read_archive(&path);
    let meta: serde_json::Value = serde_json::from_str(&meta).unwrap();
    let layer = &meta["figgy_map"]["layers"][0];
    assert_eq!(layer["name"], "city");
    assert_eq!(layer["features"], 3);
    assert_eq!(layer["attributes"][0]["name"], "name");
    assert_eq!(layer["attributes"][0]["categories"][2], "station");
    assert_eq!(
        layer["attributes"][0]["values"],
        serde_json::json!([0, 1, 2])
    );
    assert_eq!(layer["attributes"][1]["type"], "number");
    assert_eq!(
        layer["attributes"][1]["values"],
        serde_json::json!([12.5, 3.0, null])
    );

    // Every level from 4 has the three kinds somewhere. Below, the park
    // (0.2° by 0.1°) is under a quarter of a square pixel and is dropped,
    // and the river is shorter than the tolerance.
    for z in 0..=10u8 {
        let kinds: Vec<SectionKind> = tiles
            .iter()
            .filter(|(t, _)| t.z == z)
            .flat_map(|(_, b)| {
                let v = TileView::parse(b).unwrap();
                (0..v.section_count())
                    .map(move |i| v.section(i).unwrap().kind)
                    .collect::<Vec<_>>()
            })
            .collect();
        assert!(
            kinds.contains(&SectionKind::Point),
            "level {z} lacks points"
        );
        if z >= 4 {
            assert!(kinds.contains(&SectionKind::Fill), "level {z} lacks fills");
            assert!(kinds.contains(&SectionKind::Line), "level {z} lacks lines");
        }
        if z == 0 {
            assert!(
                !kinds.contains(&SectionKind::Fill),
                "a sub-pixel polygon is dropped at level 0"
            );
        }
    }

    // The deepest level keeps the station within the quantization grid,
    // with its attributes.
    let (tile, bytes) = tiles
        .iter()
        .find(|(t, b)| {
            t.z == 10 && {
                let v = TileView::parse(b).unwrap();
                (0..v.section_count()).any(|i| v.section(i).unwrap().kind == SectionKind::Point)
            }
        })
        .unwrap();
    let view = TileView::parse(bytes).unwrap();
    let s = (0..view.section_count())
        .map(|i| view.section(i).unwrap())
        .find(|s| s.kind == SectionKind::Point)
        .unwrap();
    let [lon, lat] = lon_lat(&view, &s, 0, *tile);
    // A level-10 tile is about 39 km wide: the grid step is about 0.6 m.
    assert!(
        (lon - 126.9707).abs() < 1e-5 && (lat - 37.5547).abs() < 1e-5,
        "{lon} {lat}"
    );
    assert_eq!(view.item_feature(&s, 0), 2, "the station's feature id");

    // A fill item is one ring, in ring order: the park's outer ring and its
    // hole are two items of feature 0, the hole's vertices on its corners.
    let fill = (0..view.section_count())
        .map(|i| view.section(i).unwrap())
        .find(|s| s.kind == SectionKind::Fill)
        .unwrap();
    assert_eq!(fill.item_count, 2, "the outer ring and the hole");
    assert_eq!(
        (view.item_feature(&fill, 0), view.item_feature(&fill, 1)),
        (0, 0)
    );
    let (first, end) = (view.item_start(&fill, 1), view.item_start(&fill, 2));
    assert_eq!(end - first, 4, "the hole's four corners, unclosed");
    for v in first..end {
        let [lon, lat] = lon_lat(&view, &fill, v, *tile);
        let on = |x: f64, a: f64, b: f64| (x - a).abs() < 1e-5 || (x - b).abs() < 1e-5;
        assert!(
            on(lon, 126.95, 127.00) && on(lat, 37.52, 37.55),
            "hole vertex {lon} {lat}"
        );
    }
}

#[test]
fn identical_tiles_share_storage() {
    // A polygon much larger than its deepest tiles: most of them are the
    // same solid square of one feature, so the archive stores them once.
    let json = r#"{"type":"FeatureCollection","features":[{"type":"Feature","properties":{},
      "geometry":{"type":"Polygon","coordinates":[[[0,0],[40,0],[40,40],[0,40],[0,0]]]}}]}"#;
    let mut importer = Importer::new(ImportOptions {
        max_zoom: Some(7),
        ..ImportOptions::default()
    });
    importer.add_geojson("solid", json.as_bytes()).unwrap();
    let path = temp("solid.pmtiles");
    let stats = importer
        .write_pmtiles(std::fs::File::create(&path).unwrap())
        .unwrap();
    let file = std::fs::metadata(&path).unwrap().len();
    assert!(stats.tiles > 300, "{stats:?}");
    assert!(
        file * 2 < stats.bytes,
        "archive {file} B vs payloads {} B",
        stats.bytes
    );
}

#[test]
fn flatgeobuf_reads_like_geojson() {
    // FlatGeobuf holds one geometry type per file: the park alone.
    let park = GEOJSON
        .split("\n    { \"type\": \"Feature\", \"properties\": { \"name\": \"river\"")
        .next()
        .unwrap()
        .trim_end()
        .trim_end_matches(',')
        .to_owned()
        + "]}";
    let mut writer = flatgeobuf::FgbWriter::create("t", flatgeobuf::GeometryType::Polygon).unwrap();
    geozero::geojson::read_geojson(park.as_bytes(), &mut writer).unwrap();
    let mut fgb = Vec::new();
    writer.write(&mut fgb).unwrap();

    let opts = ImportOptions {
        max_zoom: Some(8),
        ..ImportOptions::default()
    };
    let mut from_json = Importer::new(opts.clone());
    from_json.add_geojson("city", park.as_bytes()).unwrap();
    let mut from_fgb = Importer::new(opts);
    from_fgb.add_flatgeobuf("city", Cursor::new(fgb)).unwrap();
    let collect = |imp: &Importer| {
        let mut out = Vec::new();
        imp.tiles(|t, b| {
            out.push((t, b.to_vec()));
            Ok(())
        })
        .unwrap();
        out
    };
    let (a, b) = (collect(&from_json), collect(&from_fgb));
    assert!(!a.is_empty());
    assert_eq!(a.len(), b.len());
    for ((ta, ba), (tb, bb)) in a.iter().zip(&b) {
        assert_eq!(ta, tb);
        assert_eq!(ba, bb, "tile {ta:?} differs");
    }
}

#[test]
fn shapefile_polygons_and_attributes() {
    let path = temp("parcel.shp");
    write_shapefile(&path);
    let mut importer = Importer::new(ImportOptions {
        max_zoom: Some(6),
        ..ImportOptions::default()
    });
    importer.add_shapefile("parcel", &path).unwrap();
    let mut fills = 0;
    importer
        .tiles(|_, b| {
            let v = TileView::parse(b).unwrap();
            let s = v.section(0).unwrap();
            assert_eq!((s.kind, v.item_feature(&s, 0)), (SectionKind::Fill, 0));
            fills += 1;
            Ok(())
        })
        .unwrap();
    assert!(fills >= 7);
    let meta: serde_json::Value = serde_json::from_str(&importer.metadata()).unwrap();
    assert_eq!(
        meta["figgy_map"]["layers"][0]["attributes"][0]["name"],
        "AREA"
    );
    assert_eq!(
        meta["figgy_map"]["layers"][0]["attributes"][0]["values"],
        serde_json::json!([42.0])
    );

    // A projected system other than Web Mercator is refused by name.
    std::fs::write(
        path.with_extension("prj"),
        "PROJCS[\"Korea 2000 / Central Belt\",GEOGCS[\"Korea 2000\"]]",
    )
    .unwrap();
    let err = Importer::new(ImportOptions::default())
        .add_shapefile("x", &path)
        .unwrap_err();
    assert!(err.to_string().contains("Korea 2000"), "{err}");
}

#[test]
fn mvt_tile_is_reprojected() {
    // One MVT tile at 10/873/396 (around Seoul) with a two-segment line.
    let tile = TileId::new(10, 873, 396).unwrap();
    let mvt = mvt_line_tile(&[(100, 200), (2000, 2100), (4000, 300)]);
    let mut importer = Importer::new(ImportOptions {
        max_zoom: Some(10),
        ..ImportOptions::default()
    });
    importer.add_mvt(tile, &mvt).unwrap();
    let mut found = false;
    importer
        .tiles(|t, b| {
            if t != tile {
                return Ok(());
            }
            let v = TileView::parse(b).unwrap();
            let s = v.section(0).unwrap();
            assert_eq!((s.kind, s.vertex_count), (SectionKind::Line, 3));
            // MVT pixel 100 of 4096 is tile-local 100/4096.
            let (qx, _) = v.vertex(&s, 0);
            assert!((fgm::dequantize(qx, v.buffer()) - 100.0 / 4096.0).abs() < 2e-5);
            found = true;
            Ok(())
        })
        .unwrap();
    assert!(found);
    let meta: serde_json::Value = serde_json::from_str(&importer.metadata()).unwrap();
    let roads = &meta["figgy_map"]["layers"][0];
    assert_eq!(
        (
            roads["name"].as_str(),
            roads["attributes"][0]["categories"][0].as_str()
        ),
        (Some("roads"), Some("road"))
    );
}

#[test]
fn many_features_have_no_limit() {
    // 70 000 points in one deepest tile: the section takes 4-byte item
    // widths for its fills, and points keep one item each (rule G8).
    let mut json = String::from(r#"{"type":"FeatureCollection","features":["#);
    for i in 0..70_000 {
        if i > 0 {
            json.push(',');
        }
        let (x, y) = (
            126.9 + (i % 300) as f64 * 1e-5,
            37.5 + (i / 300) as f64 * 1e-5,
        );
        json.push_str(&format!(r#"{{"type":"Feature","properties":{{}},"geometry":{{"type":"Point","coordinates":[{x},{y}]}}}}"#));
    }
    json.push_str("]}");
    let mut importer = Importer::new(ImportOptions {
        min_zoom: 4,
        max_zoom: Some(4),
        ..ImportOptions::default()
    });
    importer.add_geojson("dots", json.as_bytes()).unwrap();
    let mut points = 0;
    importer
        .tiles(|_, b| {
            let v = TileView::parse(b).unwrap();
            v.validate().unwrap();
            points += v.section(0).unwrap().item_count;
            Ok(())
        })
        .unwrap();
    assert_eq!(points, 70_000);
}

/// A minimal MVT tile: one layer "roads", one line feature tagged
/// `kind = road`.
fn mvt_line_tile(points: &[(i32, i32)]) -> Vec<u8> {
    use geozero::mvt::{Message, Tile, tile};
    let zigzag = |v: i32| ((v << 1) ^ (v >> 31)) as u32;
    let mut geometry = vec![1 | (1 << 3), zigzag(points[0].0), zigzag(points[0].1)];
    geometry.push(2 | (((points.len() - 1) as u32) << 3));
    for w in points.windows(2) {
        geometry.push(zigzag(w[1].0 - w[0].0));
        geometry.push(zigzag(w[1].1 - w[0].1));
    }
    let layer = tile::Layer {
        version: 2,
        name: "roads".into(),
        features: vec![tile::Feature {
            id: Some(1),
            tags: vec![0, 0],
            r#type: Some(tile::GeomType::Linestring as i32),
            geometry,
        }],
        keys: vec!["kind".into()],
        values: vec![tile::Value {
            string_value: Some("road".into()),
            ..Default::default()
        }],
        extent: Some(4096),
    };
    Tile {
        layers: vec![layer],
    }
    .encode_to_vec()
}

/// Writes `parcel.shp/.shx/.dbf`: one polygon (a 20° square with a hole)
/// with a numeric field `AREA = 42`, in longitude and latitude.
fn write_shapefile(path: &PathBuf) {
    let outer = [
        (100.0, 10.0),
        (100.0, 30.0),
        (120.0, 30.0),
        (120.0, 10.0),
        (100.0, 10.0),
    ]; // clockwise
    let hole = [
        (105.0, 15.0),
        (110.0, 15.0),
        (110.0, 20.0),
        (105.0, 20.0),
        (105.0, 15.0),
    ]; // counter-clockwise
    let points: Vec<(f64, f64)> = outer.iter().chain(hole.iter()).copied().collect();
    let mut content = Vec::new();
    content.extend_from_slice(&5i32.to_le_bytes());
    for v in [100.0f64, 10.0, 120.0, 30.0] {
        content.extend_from_slice(&v.to_le_bytes());
    }
    content.extend_from_slice(&2i32.to_le_bytes());
    content.extend_from_slice(&(points.len() as i32).to_le_bytes());
    content.extend_from_slice(&0i32.to_le_bytes());
    content.extend_from_slice(&5i32.to_le_bytes());
    for (x, y) in &points {
        content.extend_from_slice(&x.to_le_bytes());
        content.extend_from_slice(&y.to_le_bytes());
    }
    let header = |file_words: i32| {
        let mut h = Vec::new();
        h.extend_from_slice(&9994i32.to_be_bytes());
        h.extend_from_slice(&[0u8; 20]);
        h.extend_from_slice(&file_words.to_be_bytes());
        h.extend_from_slice(&1000i32.to_le_bytes());
        h.extend_from_slice(&5i32.to_le_bytes());
        for v in [100.0f64, 10.0, 120.0, 30.0, 0.0, 0.0, 0.0, 0.0] {
            h.extend_from_slice(&v.to_le_bytes());
        }
        h
    };
    let mut shp = header(((100 + 8 + content.len()) / 2) as i32);
    shp.extend_from_slice(&1i32.to_be_bytes());
    shp.extend_from_slice(&((content.len() / 2) as i32).to_be_bytes());
    shp.extend_from_slice(&content);
    std::fs::write(path, shp).unwrap();
    let mut shx = header(((100 + 8) / 2) as i32);
    shx.extend_from_slice(&50i32.to_be_bytes());
    shx.extend_from_slice(&((content.len() / 2) as i32).to_be_bytes());
    std::fs::write(path.with_extension("shx"), shx).unwrap();
    // dBASE III: one numeric field AREA (N, 10.2), one record.
    let mut dbf = vec![0x03, 126, 12, 18];
    dbf.extend_from_slice(&1u32.to_le_bytes());
    dbf.extend_from_slice(&(32u16 + 32 + 1).to_le_bytes());
    dbf.extend_from_slice(&(1u16 + 10).to_le_bytes());
    dbf.extend_from_slice(&[0u8; 20]);
    let mut field = [0u8; 32];
    field[..4].copy_from_slice(b"AREA");
    field[11] = b'N';
    field[16] = 10;
    field[17] = 2;
    dbf.extend_from_slice(&field);
    dbf.push(0x0D);
    dbf.push(b' ');
    dbf.extend_from_slice(b"     42.00");
    dbf.push(0x1A);
    std::fs::write(path.with_extension("dbf"), dbf).unwrap();
    let _ = std::fs::remove_file(path.with_extension("prj"));
}

#[test]
fn the_archive_serves_every_tile_it_holds() {
    use model::map::{MapSource, TileReply};
    let mut importer = Importer::new(ImportOptions {
        max_zoom: Some(8),
        ..ImportOptions::default()
    });
    importer.add_geojson("city", GEOJSON.as_bytes()).unwrap();
    let mut written = Vec::new();
    importer
        .tiles(|t, b| {
            written.push((t, b.to_vec()));
            Ok(())
        })
        .unwrap();
    let mut archive = Cursor::new(Vec::new());
    importer.write_pmtiles(&mut archive).unwrap();
    let source = figgy_geo::PmTilesSource::from_bytes(archive.into_inner()).unwrap();
    assert_eq!(source.levels(), 0..=8);
    assert_eq!(source.max_level(), 8);
    assert_eq!(source.tile_count(), written.len());
    for (id, bytes) in &written {
        assert_eq!(source.tile(*id), TileReply::Ready(bytes), "{id:?}");
    }
    // Far from the data: nothing.
    assert_eq!(source.tile(TileId::new(8, 0, 0).unwrap()), TileReply::Empty);
    // The layer table: the feature count, the name and the attributes a
    // picked feature reads.
    assert_eq!(source.feature_count(0), Some(3));
    assert_eq!(source.feature_count(1), None);
    assert_eq!(source.layer_name(0), Some("city"));
    assert_eq!(
        source.attribute_names(0).collect::<Vec<_>>(),
        ["name", "pop"]
    );
    use figgy_geo::AttributeValue;
    use model::map::MapFeature;
    assert_eq!(
        source.attribute(MapFeature::new(0, 0), "pop"),
        Some(AttributeValue::Number(12.5))
    );
    assert_eq!(
        source.attribute(MapFeature::new(0, 1), "name"),
        Some(AttributeValue::Category("river"))
    );
    assert_eq!(source.attribute(MapFeature::new(0, 2), "pop"), None);
    assert_eq!(source.attribute(MapFeature::new(0, 9), "pop"), None);
    assert!(figgy_geo::PmTilesSource::from_bytes(b"not an archive".to_vec()).is_err());
}

/// Reads tile `id` from `ranges` as a browser host would: fetch each range
/// the reader names from `archive` and hand it in, until it can answer.
/// Returns how many leaf directories it fetched.
#[cfg(feature = "source")]
fn fetch(ranges: &mut figgy_geo::PmTilesRanges, archive: &bytes::Bytes, id: TileId) -> usize {
    use figgy_geo::Fetch;
    let mut leaves = 0;
    while let Some(need) = ranges.request(id) {
        let range = match need {
            Fetch::Leaf(r) | Fetch::Tile(r) => r,
        };
        let bytes = archive.slice(range.offset as usize..(range.offset + range.length) as usize);
        match need {
            Fetch::Leaf(r) => {
                leaves += 1;
                ranges.supply_leaf(r, bytes).unwrap();
            }
            Fetch::Tile(_) => ranges.supply_tile(id, bytes).unwrap(),
        }
    }
    leaves
}

#[cfg(feature = "source")]
#[test]
fn byte_ranges_serve_the_same_tiles_as_the_whole_archive() {
    use figgy_geo::{PmTilesRanges, PmTilesSource};
    use model::map::{MapSource, TileReply};
    // Points on a fine grid over the world: enough distinct tiles that the
    // writer spills its directory into leaves.
    let mut features = String::new();
    for i in 0..160 {
        for j in 0..90 {
            if !features.is_empty() {
                features.push(',');
            }
            let (lon, lat) = (-179.0 + i as f64 * 2.24, -80.0 + j as f64 * 1.79);
            features.push_str(&format!(
                r#"{{"type":"Feature","properties":{{"n":{}}},"geometry":{{"type":"Point","coordinates":[{lon},{lat}]}}}}"#,
                i * 90 + j
            ));
        }
    }
    let geojson = format!(r#"{{"type":"FeatureCollection","features":[{features}]}}"#);
    let mut importer = Importer::new(ImportOptions {
        max_zoom: Some(7),
        ..ImportOptions::default()
    });
    importer.add_geojson("grid", geojson.as_bytes()).unwrap();
    let mut written = Vec::new();
    importer
        .tiles(|t, b| {
            written.push((t, b.to_vec()));
            Ok(())
        })
        .unwrap();
    let mut archive = Cursor::new(Vec::new());
    importer.write_pmtiles(&mut archive).unwrap();
    let archive = bytes::Bytes::from(archive.into_inner());
    let whole = PmTilesSource::from_bytes(archive.to_vec()).unwrap();
    let head = archive.slice(..(PmTilesRanges::HEAD_BYTES as usize).min(archive.len()));
    let mut ranges = PmTilesRanges::new(head).unwrap();
    assert_eq!(ranges.levels(), whole.levels());
    assert_eq!(ranges.max_level(), 7);
    // Before anything is fetched a tile is pending (or empty where the
    // root alone says so), and the metadata is unknown.
    assert_eq!(ranges.feature_count(0), None);
    let first = written[0].0;
    assert_ne!(ranges.tile(first), TileReply::Ready(&written[0].1));
    let mut leaves = 0;
    for (id, bytes) in &written {
        leaves += fetch(&mut ranges, &archive, *id);
        assert_eq!(ranges.tile(*id), TileReply::Ready(bytes), "{id:?}");
        assert_eq!(ranges.tile(*id), whole.tile(*id));
    }
    assert!(leaves > 0, "the archive has leaf directories");
    // A tile not in the archive: empty once its directory is known.
    let far = TileId::new(7, 0, 0).unwrap();
    fetch(&mut ranges, &archive, far);
    assert_eq!(ranges.tile(far), whole.tile(far));
    // The metadata: the same layer table.
    let meta = ranges.metadata_range();
    ranges
        .supply_metadata(archive.slice(meta.offset as usize..(meta.offset + meta.length) as usize))
        .unwrap();
    assert_eq!(ranges.feature_count(0), Some(160 * 90));
    assert_eq!(ranges.layer_name(0), Some("grid"));
    // Released payloads are pending again; held bytes count each payload
    // once.
    let held = ranges.held_bytes();
    assert!(held > 0);
    assert!(ranges.release(first));
    assert_eq!(ranges.tile(first), TileReply::Pending);
    assert!(ranges.held_bytes() < held);
    // Bytes of the wrong length are refused.
    let wrong = archive.slice(0..3);
    assert!(ranges.supply_tile(first, wrong).is_err());
    assert!(PmTilesRanges::new(bytes::Bytes::from_static(b"not an archive")).is_err());
}

/// Every stroked fill edge of a tile, in world units: `[x0, y0, x1, y1]`.
fn stroked_edges(view: &TileView<'_>, tile: TileId) -> Vec<[f64; 4]> {
    let n = (1u64 << tile.z) as f64;
    let world = |(qx, qy): (u16, u16)| {
        [
            (f64::from(tile.x) + fgm::dequantize(qx, view.buffer())) / n,
            (f64::from(tile.y) + fgm::dequantize(qy, view.buffer())) / n,
        ]
    };
    let mut edges = Vec::new();
    for i in 0..view.section_count() {
        let s = view.section(i).unwrap();
        if s.kind != SectionKind::Fill {
            continue;
        }
        for item in 0..s.item_count {
            let (start, end) = (view.item_start(&s, item), view.item_start(&s, item + 1));
            for k in start..end {
                if !view.edge_stroked(&s, k) {
                    continue;
                }
                let next = if k + 1 == end { start } else { k + 1 };
                let ([x0, y0], [x1, y1]) =
                    (world(view.vertex(&s, k)), world(view.vertex(&s, next)));
                edges.push([x0, y0, x1, y1]);
            }
        }
    }
    edges
}

/// Checks that every stroked fill edge of every tile lies on the outline
/// of the rectangle `r` (world units), and that inside each tile's own
/// square the stroked edges cover the outline's four sides.
fn outline_is_the_rectangle(tiles: &[(TileId, Vec<u8>)], r: [f64; 4]) {
    assert!(!tiles.is_empty());
    for (tile, bytes) in tiles {
        let view = TileView::parse(bytes).unwrap();
        let n = (1u64 << tile.z) as f64;
        // Quantization: 1/65535 of the buffered tile.
        let eps = 2.0 / (65_535.0 * n);
        let t = [
            f64::from(tile.x) / n,
            f64::from(tile.y) / n,
            f64::from(tile.x + 1) / n,
            f64::from(tile.y + 1) / n,
        ];
        // Covered length per side (west, east, north, south) inside `t`.
        let mut covered = [0.0f64; 4];
        for [x0, y0, x1, y1] in stroked_edges(&view, *tile) {
            let on = |a: f64, b: f64, v: f64| (a - v).abs() < eps && (b - v).abs() < eps;
            let span =
                |a: f64, b: f64, lo: f64, hi: f64| (a.max(b).min(hi) - a.min(b).max(lo)).max(0.0);
            let side = if on(x0, x1, r[0]) {
                0
            } else if on(x0, x1, r[2]) {
                1
            } else if on(y0, y1, r[1]) {
                2
            } else if on(y0, y1, r[3]) {
                3
            } else {
                panic!(
                    "tile {tile:?}: a stroked edge ({x0}, {y0})..({x1}, {y1}) is not on the outline"
                );
            };
            covered[side] += if side < 2 {
                span(y0, y1, t[1], t[3])
            } else {
                span(x0, x1, t[0], t[2])
            };
        }
        let want = |a: f64, lo: f64, hi: f64, s0: f64, s1: f64| {
            if a > lo - eps && a < hi + eps {
                (s1.min(hi) - s0.max(lo)).max(0.0)
            } else {
                0.0
            }
        };
        let expected = [
            want(r[0], t[0], t[2], r[1].max(t[1]), r[3].min(t[3])),
            want(r[2], t[0], t[2], r[1].max(t[1]), r[3].min(t[3])),
            want(r[1], t[1], t[3], r[0].max(t[0]), r[2].min(t[2])),
            want(r[3], t[1], t[3], r[0].max(t[0]), r[2].min(t[2])),
        ];
        for side in 0..4 {
            assert!(
                covered[side] >= expected[side] - 4.0 * eps,
                "tile {tile:?}: side {side} stroked over {} of {}",
                covered[side],
                expected[side]
            );
        }
    }
}

fn all_tiles(importer: &Importer) -> Vec<(TileId, Vec<u8>)> {
    let mut tiles = Vec::new();
    importer
        .tiles(|t, b| {
            TileView::parse(b).unwrap().validate().unwrap();
            tiles.push((t, b.to_vec()));
            Ok(())
        })
        .unwrap();
    tiles
}

/// The world rectangle of MVT pixels `[x0, y0]..[x1, y1]` of tile
/// `4/x/5`.
fn mvt_world(x: u32, [x0, y0, x1, y1]: [i32; 4]) -> [f64; 4] {
    let w = |t: u32, p: i32| (f64::from(t) + f64::from(p) / 4096.0) / 16.0;
    [w(x, x0), w(5, y0), w(x, x1), w(5, y1)]
}

/// One rectangle crossing from MVT tile 4/8/5 into 4/9/5, as an MVT
/// writer cuts it with `buffer` units beyond each tile.
fn seam_tiles(buffer: i32, max_zoom: u8) -> Vec<(TileId, Vec<u8>)> {
    let mut importer = Importer::new(ImportOptions {
        max_zoom: Some(max_zoom),
        ..ImportOptions::default()
    });
    let rect = |x0: i32, x1: i32| [(x0, 1000), (x1, 1000), (x1, 3000), (x0, 3000)];
    for (x, ring) in [(8, rect(1000, 4096 + buffer)), (9, rect(-buffer, 3000))] {
        importer
            .add_mvt(TileId::new(4, x, 5).unwrap(), &mvt_polygon_tile(&ring))
            .unwrap();
    }
    all_tiles(&importer)
}

#[test]
fn vector_tile_cuts_are_not_stroked() {
    // The outline is the rectangle's: no stroke at the seam between the
    // two MVT tiles (at coarser levels it lies inside a tile) and none from
    // the buffer piece each reaches into the other. Every level, 0 to 6.
    let tiles = seam_tiles(64, 6);
    assert!(tiles.iter().any(|(t, _)| t.z == 0) && tiles.iter().any(|(t, _)| t.z == 6));
    let [x0, y0, ..] = mvt_world(8, [1000, 1000, 0, 0]);
    let [.., x1, y1] = mvt_world(9, [0, 0, 3000, 3000]);
    outline_is_the_rectangle(&tiles, [x0, y0, x1, y1]);
}

#[test]
fn vector_tiles_cut_with_no_buffer_are_not_stroked_at_the_cut() {
    // The same rectangle written with no buffer: the cut edges lie exactly
    // on the MVT tile's border, where an MVT has geometry only if it cut.
    let tiles = seam_tiles(0, 5);
    let [x0, y0, ..] = mvt_world(8, [1000, 1000, 0, 0]);
    let [.., x1, y1] = mvt_world(9, [0, 0, 3000, 3000]);
    outline_is_the_rectangle(&tiles, [x0, y0, x1, y1]);
}

#[test]
fn vector_tile_lines_are_cut_to_their_tile() {
    // A line running through the buffer on both sides keeps only its part
    // over its own tile, so the neighbour's copy is not drawn twice.
    let tile = TileId::new(10, 873, 396).unwrap();
    let mvt = mvt_line_tile(&[(-64, 100), (4160, 100)]);
    let mut importer = Importer::new(ImportOptions {
        max_zoom: Some(10),
        ..ImportOptions::default()
    });
    importer.add_mvt(tile, &mvt).unwrap();
    let mut found = false;
    for (t, bytes) in all_tiles(&importer) {
        if t != tile {
            continue;
        }
        let v = TileView::parse(&bytes).unwrap();
        let s = v.section(0).unwrap();
        assert_eq!((s.kind, s.vertex_count), (SectionKind::Line, 2));
        let xs = [v.vertex(&s, 0).0, v.vertex(&s, 1).0].map(|q| fgm::dequantize(q, v.buffer()));
        assert!(xs[0].abs() < 2e-5 && (xs[1] - 1.0).abs() < 2e-5, "{xs:?}");
        found = true;
    }
    assert!(found);
}

#[test]
fn a_real_edge_on_a_tile_border_is_stroked() {
    // A square from longitude 0 to 10 and latitude -10 to 0: its west and
    // north sides lie exactly on tile borders at every level, and are its
    // own edges, so they are stroked; the clips at the buffered tile
    // edges are not.
    let json = r#"{"type":"FeatureCollection","features":[{"type":"Feature","properties":{},
      "geometry":{"type":"Polygon","coordinates":[[[0,-10],[10,-10],[10,0],[0,0],[0,-10]]]}}]}"#;
    let mut importer = Importer::new(ImportOptions {
        max_zoom: Some(4),
        ..ImportOptions::default()
    });
    importer.add_geojson("land", json.as_bytes()).unwrap();
    let [x0, y1] = mercator::lon_lat_to_world(0.0, -10.0);
    let [x1, y0] = mercator::lon_lat_to_world(10.0, 0.0);
    outline_is_the_rectangle(&all_tiles(&importer), [x0, y0, x1, y1]);
}

/// A minimal MVT tile: one layer "land", one polygon with the given ring
/// (MVT pixel coordinates, clockwise on screen).
fn mvt_polygon_tile(ring: &[(i32, i32)]) -> Vec<u8> {
    use geozero::mvt::{Message, Tile, tile};
    let zigzag = |v: i32| ((v << 1) ^ (v >> 31)) as u32;
    let mut geometry = vec![1 | (1 << 3), zigzag(ring[0].0), zigzag(ring[0].1)];
    geometry.push(2 | (((ring.len() - 1) as u32) << 3));
    for w in ring.windows(2) {
        geometry.push(zigzag(w[1].0 - w[0].0));
        geometry.push(zigzag(w[1].1 - w[0].1));
    }
    geometry.push(7 | (1 << 3));
    let layer = tile::Layer {
        version: 2,
        name: "land".into(),
        features: vec![tile::Feature {
            id: Some(1),
            tags: vec![],
            r#type: Some(tile::GeomType::Polygon as i32),
            geometry,
        }],
        keys: vec![],
        values: vec![],
        extent: Some(4096),
    };
    Tile {
        layers: vec![layer],
    }
    .encode_to_vec()
}

/// Every label of an archive: (level, layer, feature, text, placement,
/// lon/lat, priority).
type LabelRow = (u8, u32, u32, String, fgm::LabelPlacement, [f64; 2], u16);

fn labels_of(tiles: &[(TileId, Vec<u8>)]) -> Vec<LabelRow> {
    let mut out = Vec::new();
    for (tile, bytes) in tiles {
        let view = TileView::parse(bytes).unwrap();
        for i in 0..view.section_count() {
            let s = view.section(i).unwrap();
            if s.kind != SectionKind::Label {
                continue;
            }
            // A tile's string table holds each text once.
            let texts: Vec<&str> = (0..s.string_count)
                .map(|k| view.string(&s, k).unwrap())
                .collect();
            let mut unique = texts.clone();
            unique.sort_unstable();
            unique.dedup();
            assert_eq!(unique.len(), texts.len(), "{tile:?}: {texts:?}");
            for k in 0..s.item_count {
                let l = view.label(&s, k).unwrap();
                let pos = lon_lat(&view, &s, k, *tile);
                // The anchor lies in the tile's own rectangle.
                let [wx, wy] = mercator::lon_lat_to_world(pos[0], pos[1]);
                let n = (1u64 << tile.z) as f64;
                let (tx, ty) = (wx * n - f64::from(tile.x), wy * n - f64::from(tile.y));
                assert!((-1e-4..=1.0 + 1e-4).contains(&tx) && (-1e-4..=1.0 + 1e-4).contains(&ty));
                out.push((
                    tile.z,
                    s.layer,
                    view.item_feature(&s, k),
                    view.string(&s, l.text).unwrap().to_owned(),
                    l.placement,
                    pos,
                    l.priority,
                ));
            }
        }
    }
    out
}

/// Labels: points, areas and lines get anchors with the first present text
/// attribute; a point or area label is written once per level; a label kept
/// at one level is kept at every deeper one; text never reaches the bytes
/// the GPU copies.
#[test]
fn labels_are_anchored_once_per_level_and_nested() {
    let mut importer = Importer::new(ImportOptions {
        max_zoom: Some(10),
        labels: vec![figgy_geo::LabelOptions {
            layer: "city".into(),
            text: vec!["name_ko".into(), "name".into()],
            priority: Some(figgy_geo::LabelPriority {
                attribute: "pop".into(),
                ascending: false,
            }),
        }],
        ..ImportOptions::default()
    });
    let korean = GEOJSON.replace(
        r#""name": "park", "pop": 12.5"#,
        r#""name": "park", "name_ko": "공원", "pop": 12.5"#,
    );
    importer.add_geojson("city", korean.as_bytes()).unwrap();
    let path = temp("labels.pmtiles");
    let stats = importer
        .write_pmtiles(std::fs::File::create(&path).unwrap())
        .unwrap();
    let (_, tiles) = read_archive(&path);
    let labels = labels_of(&tiles);
    assert_eq!(stats.labels as usize, labels.len());
    let mut station_shown = false;
    for z in 0..=10u8 {
        let at = |f: u32| labels.iter().filter(|l| l.0 == z && l.2 == f).count();
        // The park (higher priority) at every level, once. The station
        // shares the park's 64-pixel cell at shallow levels and loses it;
        // once shown, it stays, once per level.
        assert_eq!(at(0), 1, "park at {z}");
        assert!(at(2) <= 1, "station at {z}");
        if station_shown {
            assert_eq!(at(2), 1, "station kept at {z}");
        }
        station_shown |= at(2) == 1;
    }
    assert!(station_shown);
    let park = labels.iter().find(|l| l.2 == 0).unwrap();
    assert_eq!(
        (park.3.as_str(), park.4),
        ("공원", fgm::LabelPlacement::Area)
    );
    // The park's anchor is inside the outer ring and outside the hole.
    let [lon, lat] = park.5;
    assert!((126.90..127.10).contains(&lon) && (37.50..37.60).contains(&lat));
    assert!(!((126.95..127.00).contains(&lon) && (37.52..37.55).contains(&lat)));
    let station = labels.iter().find(|l| l.2 == 2).unwrap();
    assert_eq!(station.3, "station");
    assert!((station.5[0] - 126.9707).abs() < 1e-4);
    // Priority follows `pop` descending; the station has none and is last.
    assert!(park.6 < station.6);
    // The river (0.4° long) has line candidates at the deep levels only.
    let river: Vec<&LabelRow> = labels.iter().filter(|l| l.2 == 1).collect();
    assert!(!river.is_empty());
    assert!(
        river
            .iter()
            .all(|l| l.4 == fgm::LabelPlacement::Line && l.3 == "river")
    );
    let shallowest = river.iter().map(|l| l.0).min().unwrap();
    for z in shallowest..10 {
        let here: Vec<[f64; 2]> = river.iter().filter(|l| l.0 == z).map(|l| l.5).collect();
        let deeper: Vec<[f64; 2]> = river.iter().filter(|l| l.0 == z + 1).map(|l| l.5).collect();
        for p in &here {
            assert!(
                deeper
                    .iter()
                    .any(|q| (p[0] - q[0]).abs() < 1e-4 && (p[1] - q[1]).abs() < 1e-4),
                "candidate {p:?} at {z} missing at {}",
                z + 1
            );
        }
        assert!(deeper.len() >= here.len());
    }
    // Text sits after every stream the GPU reads.
    assert!(stats.label_text_bytes > 0);
    for (_, bytes) in &tiles {
        let view = TileView::parse(bytes).unwrap();
        for i in 0..view.section_count() {
            let s = view.section(i).unwrap();
            for off in [
                s.vertices,
                s.indices,
                s.vertex_items,
                s.item_starts,
                s.item_features,
                s.label_params,
            ] {
                assert!((off as usize) < view.gpu_len() || off == 0);
            }
        }
    }
}

/// Dense labels thin to one per 64-pixel cell below the deepest level, and
/// every label shown at a level stays at the deeper ones (nested), whatever
/// the count (G8: no cap on labels).
#[test]
fn dense_labels_thin_by_cell_and_nest() {
    let mut features = Vec::new();
    for i in 0..3000 {
        let lon = 6.0 + (i % 60) as f64 * 0.07;
        let lat = 46.0 + (i / 60) as f64 * 0.03;
        features.push(format!(
            r#"{{"type":"Feature","properties":{{"n":"p{i}","rank":{}}},"geometry":{{"type":"Point","coordinates":[{lon},{lat}]}}}}"#,
            i % 7
        ));
    }
    let geojson = format!(
        r#"{{"type":"FeatureCollection","features":[{}]}}"#,
        features.join(",")
    );
    let max = 9u8;
    let mut importer = Importer::new(ImportOptions {
        max_zoom: Some(max),
        labels: vec![figgy_geo::LabelOptions {
            layer: "p".into(),
            text: vec!["n".into()],
            priority: Some(figgy_geo::LabelPriority {
                attribute: "rank".into(),
                ascending: true,
            }),
        }],
        ..ImportOptions::default()
    });
    importer.add_geojson("p", geojson.as_bytes()).unwrap();
    let path = temp("dense-labels.pmtiles");
    importer
        .write_pmtiles(std::fs::File::create(&path).unwrap())
        .unwrap();
    let (_, tiles) = read_archive(&path);
    let labels = labels_of(&tiles);
    let at = |z: u8| -> std::collections::HashSet<u32> {
        labels.iter().filter(|l| l.0 == z).map(|l| l.2).collect()
    };
    assert_eq!(at(max).len(), 3000, "the deepest level keeps every label");
    for z in 0..max {
        let cell = 64.0 / (512.0 * (1u64 << z) as f64);
        let mut cells = std::collections::HashSet::new();
        for l in labels.iter().filter(|l| l.0 == z) {
            let [x, y] = mercator::lon_lat_to_world(l.5[0], l.5[1]);
            assert!(
                cells.insert(((x / cell) as u64, (y / cell) as u64)),
                "two in one cell at {z}"
            );
        }
        assert!(
            at(z).is_subset(&at(z + 1)),
            "level {z} not nested in {}",
            z + 1
        );
    }
    // The shallowest level keeps the best-ranked labels it can.
    let top = labels
        .iter()
        .filter(|l| l.0 == 0)
        .map(|l| l.6)
        .max()
        .unwrap();
    assert_eq!(top, 0, "rank 0 wins every cell at level 0");
}

/// An archive attribute lent to the renderer as a column (#1041) colours
/// its features: `pop` by value through the colour bar, `name` by its
/// category index. Nothing is listed between the archive and the pool.
#[cfg(feature = "columns")]
#[test]
fn an_attribute_column_colours_the_map() {
    use renderer::{
        Color, ColorBarOptions, ColorMap, ColumnLanes, ColumnSource, ExportOptions, MapCamera,
        MapConfig, MapLayerStyle, PolygonColor,
    };
    let mut importer = Importer::new(ImportOptions {
        max_zoom: Some(12),
        ..ImportOptions::default()
    });
    importer.add_geojson("city", GEOJSON.as_bytes()).unwrap();
    let mut archive = Cursor::new(Vec::new());
    importer.write_pmtiles(&mut archive).unwrap();
    let source = figgy_geo::PmTilesSource::from_bytes(archive.into_inner()).unwrap();
    let pop = source.attribute_column(0, "pop").unwrap();
    let name = source.attribute_column(0, "name").unwrap();
    assert_eq!((ColumnSource::len(&pop), pop.is_category()), (3, false));
    assert_eq!(pop.lanes(), ColumnLanes::Pair, "numbers stay exact");
    assert_eq!((ColumnSource::len(&name), name.is_category()), (3, true));
    assert_eq!(name.lanes(), ColumnLanes::Single, "indices fit one lane");
    assert!(source.attribute_column(0, "missing").is_none());
    assert!(source.attribute_column(7, "pop").is_none());

    let mut renderer =
        renderer::Renderer::headless_blocking(renderer::HeadlessOptions::new()).unwrap();
    renderer.add_column("pop", &pop).unwrap();
    renderer.add_column("name", &name).unwrap();
    let mut bar = ColorBarOptions::new();
    bar.visible = false;
    bar.colormap = ColorMap::Custom {
        stops: vec![
            Color::new(1.0, 0.0, 0.0, 1.0),
            Color::new(0.0, 0.0, 1.0, 1.0),
        ],
    };
    bar.axis.min = 0.0;
    bar.axis.max = 12.5;
    // The park's fill, away from its hole and the river.
    let camera = MapCamera::new(127.05, 37.575, 12.0);
    let map = renderer
        .register_map_chart(
            MapConfig::new(camera, Color::WHITE)
                .with_layer(MapLayerStyle::new(0).with_fill_by(PolygonColor::Value {
                    column: "pop".into(),
                }))
                .with_colorbar(Some(bar)),
        )
        .unwrap();
    let image = renderer
        .map_chart(map)
        .unwrap()
        .export_rgba_blocking(&source, (200, 200), ExportOptions::panel(1.0))
        .unwrap();
    let centre = ((100 * 200 + 100) * 4) as usize;
    assert_eq!(
        &image.rgba[centre..centre + 4],
        &[0, 0, 255, 255],
        "pop 12.5"
    );
}

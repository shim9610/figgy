//! A map chart fed by an archive read over byte ranges (#699): the host
//! fetches exactly the tiles a frame reports pending, and once nothing is
//! pending the export equals the one drawn from the whole archive in
//! memory.
#![cfg(all(feature = "source", not(target_arch = "wasm32")))]

use std::io::Cursor;

use bytes::Bytes;
use figgy_geo::{Fetch, ImportOptions, Importer, PmTilesRanges, PmTilesSource};
use renderer::{Color, ExportOptions, MapCamera, MapConfig, MapLayerStyle, Renderer};

/// Countries as squares on a grid: fills with outlines over levels 0–6.
fn archive() -> Bytes {
    let mut features = String::new();
    for i in 0..24 {
        for j in 0..12 {
            if !features.is_empty() {
                features.push(',');
            }
            let (x, y) = (-178.0 + i as f64 * 15.0, -70.0 + j as f64 * 12.0);
            features.push_str(&format!(
                r#"{{"type":"Feature","properties":{{}},"geometry":{{"type":"Polygon","coordinates":[[[{x},{y}],[{},{y}],[{},{}],[{x},{}],[{x},{y}]]]}}}}"#,
                x + 10.0,
                x + 10.0,
                y + 8.0,
                y + 8.0
            ));
        }
    }
    let geojson = format!(r#"{{"type":"FeatureCollection","features":[{features}]}}"#);
    let mut importer = Importer::new(ImportOptions {
        max_zoom: Some(6),
        ..ImportOptions::default()
    });
    importer.add_geojson("land", geojson.as_bytes()).unwrap();
    let mut out = Cursor::new(Vec::new());
    importer.write_pmtiles(&mut out).unwrap();
    Bytes::from(out.into_inner())
}

#[test]
fn a_frame_fetches_its_pending_tiles_and_draws_like_the_whole_archive() {
    let archive = archive();
    let whole = PmTilesSource::from_bytes(archive.to_vec()).unwrap();
    let head = archive.slice(..(PmTilesRanges::HEAD_BYTES as usize).min(archive.len()));
    let mut ranges = PmTilesRanges::new(head).unwrap();
    let config = MapConfig::new(MapCamera::new(10.0, 20.0, 3.4), Color::WHITE).with_layer(
        MapLayerStyle::new(0)
            .with_fill(Color::new(0.8, 0.3, 0.2, 1.0))
            .with_line(Color::new(0.1, 0.1, 0.1, 1.0), 1.5),
    );
    let mut renderer =
        Renderer::headless_blocking(renderer::HeadlessOptions::new()).expect("headless renderer");
    let map = renderer.register_map_chart(config).unwrap();
    let size = (640, 400);
    let mut fetched = 0usize;
    let mut rounds = 0;
    loop {
        let frame = renderer
            .map_chart(map)
            .unwrap()
            .prepare(&ranges, size, 1.0)
            .unwrap();
        let pending = frame.pending_tile_ids().to_vec();
        if pending.is_empty() {
            break;
        }
        rounds += 1;
        assert!(rounds < 8, "still pending after {rounds} rounds");
        for id in pending {
            while let Some(need) = ranges.request(id) {
                let (Fetch::Leaf(r) | Fetch::Tile(r)) = need;
                let bytes = archive.slice(r.offset as usize..(r.offset + r.length) as usize);
                fetched += 1;
                match need {
                    Fetch::Leaf(r) => ranges.supply_leaf(r, bytes).unwrap(),
                    Fetch::Tile(_) => ranges.supply_tile(id, bytes).unwrap(),
                }
            }
        }
    }
    assert!(fetched > 0);
    // Only the tiles in view were fetched, not the archive.
    assert!(ranges.held_bytes() < archive.len() as u64 / 2);
    let mut chart = renderer.map_chart(map).unwrap();
    for scale in [1.0f32, 2.0] {
        let from_ranges = chart
            .export_rgba_blocking(&ranges, size, ExportOptions::panel(scale))
            .unwrap();
        let from_whole = chart
            .export_rgba_blocking(&whole, size, ExportOptions::panel(scale))
            .unwrap();
        assert!(from_ranges.rgba == from_whole.rgba, "{scale}x");
    }
}

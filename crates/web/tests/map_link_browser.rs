//! A map chart and a chart linked on a page (#699 phase 4): `linkMap`
//! with either owner and with and without the aspect lock, edits of either
//! side carrying the other, the linked PNG export at 1x and 2x, and the
//! refusals.
#![cfg(all(target_arch = "wasm32", feature = "map"))]

use std::io::Cursor;

use figgy::{FiggyExportStep, FiggyPage};
use renderer::config::AxisScale;
use renderer::data_config::{DataRenderType, DataScatterStyleConfig, ScatterShape, XySeries};
use renderer::layout::RectF;
use renderer::{Color, Config, MapCamera, MapConfig, MapLayerStyle, SeriesConfig};
use wasm_bindgen::JsValue;
use wasm_bindgen_test::*;

mod support;
use support::{canvas_480x360, code};

wasm_bindgen_test_configure!(run_in_browser);

const WIDTH: u32 = 480;
const HEIGHT: u32 = 360;
const PLACES: [(f64, f64); 3] = [(10.0, 50.0), (10.18, 50.1), (9.84, 49.92)];
/// A data area the chart's default margins can take.
const MAP_AREA: RectF = RectF {
    x: 130.0,
    y: 50.0,
    width: 300.0,
    height: 220.0,
};

/// The places as points, imported in the browser.
fn archive() -> Vec<u8> {
    let features: Vec<String> = PLACES
        .iter()
        .map(|(lon, lat)| {
            format!(
                r#"{{"type":"Feature","properties":{{}},"geometry":{{"type":"Point","coordinates":[{lon},{lat}]}}}}"#
            )
        })
        .collect();
    let geojson = format!(
        r#"{{"type":"FeatureCollection","features":[{}]}}"#,
        features.join(",")
    );
    let mut importer = figgy_geo::Importer::new(figgy_geo::ImportOptions {
        max_zoom: Some(10),
        ..figgy_geo::ImportOptions::default()
    });
    importer.add_geojson("places", geojson.as_bytes()).unwrap();
    let mut out = Cursor::new(Vec::new());
    importer.write_pmtiles(&mut out).unwrap();
    out.into_inner()
}

/// The places as green points on white.
fn map_document(camera: MapCamera) -> String {
    let mut config = MapConfig::new(camera, Color::WHITE)
        .with_layer(MapLayerStyle::new(0).with_point(Color::new(0.0, 1.0, 0.0, 1.0), 6.0));
    config.decorations.data_area = Some(MAP_AREA);
    serde_json::to_string(&config).unwrap()
}

/// Longitude on a linear x axis, latitude on a Web Mercator y axis, on a
/// transparent background.
fn chart_document() -> String {
    let mut config: Config = renderer::default::default_config();
    config.chart_area = renderer::layout::ChartArea(renderer::layout::Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    config.legend.visible = false;
    config.chart_title.visible = false;
    config.background = None;
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
    config.left_y.scale = AxisScale::WebMercator;
    config.bottom_x.min = 9.5;
    config.bottom_x.max = 10.5;
    config.left_y.min = 49.7;
    config.left_y.max = 50.3;
    config.bottom_x.major_spacing = 0.2;
    config.left_y.major_spacing = 0.2;
    serde_json::to_string(&config).unwrap()
}

fn series_document() -> String {
    let series = vec![SeriesConfig::new(
        "places",
        "lon",
        "lat",
        DataRenderType::Xy(XySeries::scatter(
            DataScatterStyleConfig::new()
                .with_point_color(Color::new(1.0, 0.0, 0.0, 1.0))
                .with_point_shape(ScatterShape::SquareFilled)
                .with_point_size(4.0)
                .with_point_style_table(None)
                .with_point_style_index_column(None)
                .with_point_style_overrides(None)
                .with_point_color_map(None)
                .with_point_size_map(None),
        )),
    )];
    serde_json::to_string(&series).unwrap()
}

fn bytes(archive: &[u8], offset: f64, length: f64) -> js_sys::Uint8Array {
    let (offset, length) = (offset as usize, length as usize);
    let end = (offset + length).min(archive.len());
    js_sys::Uint8Array::from(&archive[offset..end])
}

/// Fetch map `id`'s pending ranges and draw until none is pending, as the
/// JS page's `mapLoad` does.
fn load(page: &mut FiggyPage, id: &str, archive: &[u8]) {
    for _ in 0..16 {
        if page.map_frame(id).unwrap() == 0 {
            return;
        }
        let requests = page.map_requests(id).unwrap().to_vec();
        for r in requests.chunks_exact(6) {
            page.map_supply(
                id,
                r[0] as u8,
                r[1] as u32,
                r[2] as u32,
                r[3] as u8,
                r[4],
                bytes(archive, r[4], r[5]),
            )
            .unwrap();
        }
    }
    panic!("map {id} still pending");
}

/// A page with map `m` over `archive` (logical `size`) and chart `c`.
async fn page_with(archive: &[u8], size: (u32, u32), camera: MapCamera) -> FiggyPage {
    let mut page = FiggyPage::create(JsValue::UNDEFINED)
        .await
        .expect("create page");
    let head = bytes(archive, 0.0, 16384.0);
    let range = page.add_map_archive("places".into(), head, true).unwrap();
    let (offset, length) = (
        range.get(0).as_f64().unwrap(),
        range.get(1).as_f64().unwrap(),
    );
    page.map_supply_metadata("places", bytes(archive, offset, length))
        .unwrap();
    page.add_map_chart(
        "m".into(),
        canvas_480x360(),
        "places",
        js_sys::JSON::parse(&map_document(camera)).unwrap(),
        size.0,
        size.1,
    )
    .unwrap();
    load(&mut page, "m", archive);
    page.add_chart("c".into(), canvas_480x360()).unwrap();
    let lon: Vec<f64> = PLACES.iter().map(|p| p.0).collect();
    let lat: Vec<f64> = PLACES.iter().map(|p| p.1).collect();
    page.register_column_f64("lon", js_sys::Float64Array::from(&lon[..]))
        .unwrap();
    page.register_column_f64("lat", js_sys::Float64Array::from(&lat[..]))
        .unwrap();
    page.set_config_json("c", &chart_document()).unwrap();
    page.set_series_json("c", &series_document()).unwrap();
    page
}

fn options(owner: &str, aspect: bool) -> JsValue {
    js_sys::JSON::parse(&format!(r#"{{"owner":"{owner}","aspect":{aspect}}}"#)).unwrap()
}

fn chart_config(page: &mut FiggyPage) -> Config {
    serde_json::from_str(&page.get_config_json("c").unwrap()).unwrap()
}

fn map_config(page: &mut FiggyPage) -> MapConfig {
    serde_json::from_str(&page.map_get_document_json("m").unwrap()).unwrap()
}

/// Runs an export to its PNG, beginning it again while pipelines compile.
async fn run(page: &mut FiggyPage, begin: impl Fn(&mut FiggyPage) -> FiggyExportStep) -> Vec<u8> {
    let mut step = begin(page);
    loop {
        match step.next().as_str() {
            "wait" => step.wait().await.unwrap(),
            "begin_again" => step = begin(page),
            "continue" => page.continue_export(&mut step).unwrap(),
            "png" => return js_sys::Uint8Array::from(step.take_png().unwrap()).to_vec(),
            other => panic!("export step {other}"),
        }
    }
}

/// The ink centroids, physical pixels, within `reach` of each of `at`,
/// each pixel weighted by `weight`: antialiased and blended edges count
/// by their coverage, so a hard square edge does not round the centroid
/// to the pixel grid.
fn centroids(
    rgba: &[u8],
    width: u32,
    at: &[[f64; 2]],
    reach: f64,
    weight: impl Fn([f64; 3]) -> f64,
) -> Vec<[f64; 2]> {
    let height = rgba.len() as u32 / 4 / width;
    at.iter()
        .map(|[cx, cy]| {
            let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
            for y in ((cy - reach).max(0.0) as u32)..((cy + reach) as u32).min(height) {
                for x in ((cx - reach).max(0.0) as u32)..((cx + reach) as u32).min(width) {
                    let i = ((y * width + x) * 4) as usize;
                    let w = weight([0, 1, 2].map(|c| f64::from(rgba[i + c]) / 255.0)).max(0.0);
                    sx += (f64::from(x) + 0.5) * w;
                    sy += (f64::from(y) + 0.5) * w;
                    n += w;
                }
            }
            assert!(n > 0.0, "no ink near ({cx}, {cy})");
            [sx / n, sy / n]
        })
        .collect()
}

/// Where the chart's axes put each place, logical pixels.
fn on_chart(config: &Config) -> Vec<[f64; 2]> {
    let area = config.data_area().unwrap().0;
    let merc = |lat: f64| AxisScale::WebMercator.forward(lat).unwrap();
    PLACES
        .iter()
        .map(|&(lon, lat)| {
            let tx = (lon - config.bottom_x.min) / (config.bottom_x.max - config.bottom_x.min);
            let ty = (merc(lat) - merc(config.left_y.min))
                / (merc(config.left_y.max) - merc(config.left_y.min));
            [
                f64::from(area.x) + tx * f64::from(area.width),
                f64::from(area.y + area.height) - ty * f64::from(area.height),
            ]
        })
        .collect()
}

/// In the linked export at 1x and 2x, each place's red square (the
/// chart) lies on its green point (the map).
async fn assert_linked_export(page: &mut FiggyPage, case: &str) {
    let config = chart_config(page);
    for scale in [1.0f32, 2.0] {
        let png = run(page, |page| {
            page.begin_map_export_png_linked("m", scale).unwrap()
        })
        .await;
        let mut reader = png::Decoder::new(Cursor::new(png)).read_info().unwrap();
        let mut rgba = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut rgba).unwrap();
        assert_eq!(
            (info.width, info.height),
            (
                (WIDTH as f32 * scale) as u32,
                (HEIGHT as f32 * scale) as u32
            ),
            "{case} {scale}x"
        );
        let at: Vec<[f64; 2]> = on_chart(&config)
            .iter()
            .map(|[x, y]| [x * f64::from(scale), y * f64::from(scale)])
            .collect();
        let reach = 10.0 * f64::from(scale);
        // Red over green or white, green over white: each colour's
        // excess over the other two channels.
        let red = centroids(&rgba, info.width, &at, reach, |[r, g, b]| r - g.max(b));
        let green = centroids(&rgba, info.width, &at, reach, |[r, g, b]| g - r.max(b));
        for ((r, g), place) in red.iter().zip(&green).zip(PLACES) {
            let gap = (r[0] - g[0]).abs().max((r[1] - g[1]).abs());
            assert!(gap < 0.5, "{case} {scale}x: {place:?} {gap} px apart");
        }
    }
}

#[wasm_bindgen_test(async)]
async fn a_linked_map_and_chart_show_one_place() {
    let archive = archive();
    let mut page = page_with(&archive, (WIDTH, HEIGHT), MapCamera::new(10.0, 50.0, 8.4)).await;

    // The map owns the view: the chart takes the map's data area and the
    // ranges at its edges.
    let link = page.link_map("m", "c", options("map", true)).unwrap();
    let area = chart_config(&mut page).data_area().unwrap().0;
    assert_eq!(
        (area.x as f32, area.width as f32),
        (MAP_AREA.x, MAP_AREA.width),
        "the chart's data area is the map's"
    );
    load(&mut page, "m", &archive);
    page.frame("c").unwrap();
    assert_linked_export(&mut page, "map owner").await;

    // A pan of the map moves the chart's ranges at once.
    let before = chart_config(&mut page).bottom_x;
    page.map_pan("m", 40.0, 0.0).unwrap();
    let after = chart_config(&mut page).bottom_x;
    assert!(after.min < before.min, "the chart followed the pan");
    load(&mut page, "m", &archive);
    assert_linked_export(&mut page, "map panned").await;

    // An edit of the chart moves the map.
    let lon = map_config(&mut page).camera.lon;
    let mut edited = chart_config(&mut page);
    edited.bottom_x.min += 0.05;
    edited.bottom_x.max += 0.05;
    page.set_config_json("c", &serde_json::to_string(&edited).unwrap())
        .unwrap();
    let moved = map_config(&mut page).camera.lon - lon;
    assert!(
        (moved - 0.05).abs() < 1e-6,
        "the map followed the chart: {moved}"
    );
    load(&mut page, "m", &archive);
    assert_linked_export(&mut page, "chart moved").await;

    // One link per plot.
    let again = page.link_map("m", "c", options("chart", true));
    assert_eq!(code(&again.err().unwrap()).as_deref(), Some("map_link"));
    page.unlink_map(&link).unwrap();
    let twice = page.unlink_map(&link);
    assert_eq!(code(&twice.err().unwrap()).as_deref(), Some("map_link"));

    // The chart owns the view, without the aspect lock: the map stretches.
    let mut config = chart_config(&mut page);
    config.left_y.min = 49.8;
    config.left_y.max = 50.2;
    config.bottom_x.min = 9.7;
    config.bottom_x.max = 10.3;
    page.set_config_json("c", &serde_json::to_string(&config).unwrap())
        .unwrap();
    let _stretched = page.link_map("m", "c", options("chart", false)).unwrap();
    let kept = chart_config(&mut page);
    assert_eq!(
        (kept.left_y.min, kept.left_y.max),
        (49.8, 50.2),
        "the chart keeps its ranges"
    );
    load(&mut page, "m", &archive);
    assert_linked_export(&mut page, "chart owner, stretched").await;

    // Removing the chart ends the link; the map draws on alone.
    page.remove_chart("c").unwrap();
    load(&mut page, "m", &archive);
}

#[wasm_bindgen_test(async)]
async fn a_map_of_another_size_or_axes_is_refused() {
    let archive = archive();
    let mut page = page_with(&archive, (440, 330), MapCamera::new(10.0, 50.0, 8.4)).await;
    let error = page.link_map("m", "c", JsValue::UNDEFINED).err().unwrap();
    assert_eq!(
        code(&error).as_deref(),
        Some("map_link"),
        "a map of another size"
    );
    // A linear y axis cannot follow a map.
    let mut config = chart_config(&mut page);
    config.left_y.scale = AxisScale::Linear;
    page.set_config_json("c", &serde_json::to_string(&config).unwrap())
        .unwrap();
    let error = page.link_map("m", "c", JsValue::UNDEFINED).err().unwrap();
    assert_eq!(code(&error).as_deref(), Some("map_link"), "a linear y axis");
    let error = page
        .link_map(
            "m",
            "c",
            js_sys::JSON::parse(r#"{"owner":"both"}"#).unwrap(),
        )
        .err()
        .unwrap();
    assert_eq!(code(&error).as_deref(), Some("invalid_argument"));
}

//! Map labels on a page (#699 phase 5): Korean names drawn with a font the
//! page registers, baked again from tiles fetched once more after the
//! registration (the page released their payloads once resident), picked
//! on their text, exported at 1x and 2x, and kept by the document.
#![cfg(all(target_arch = "wasm32", feature = "map"))]

use std::io::Cursor;

use figgy::FiggyPage;
use renderer::{Color, MapCamera, MapConfig, MapLabelStyle, MapLayerStyle};
use wasm_bindgen::JsValue;
use wasm_bindgen_test::*;

mod support;
use support::{canvas_480x360, js_text, run_export_step, value};

wasm_bindgen_test_configure!(run_in_browser);

/// A subset of Noto Sans KR (SIL OFL 1.1, `tests/fonts`): the Hangul of
/// these names, Latin letters and digits.
const KOREAN_FONT: &[u8] = include_bytes!("fonts/NotoSansKR-Subset.ttf");

/// Three cities, far enough apart at zoom 4 that every label fits.
const CITIES: [(&str, f64, f64); 3] = [
    ("서울", 126.98, 37.57),
    ("부산", 129.08, 35.18),
    ("한국", 127.5, 33.4),
];

fn archive() -> Vec<u8> {
    let features: Vec<String> = CITIES
        .iter()
        .enumerate()
        .map(|(i, (name, lon, lat))| {
            format!(
                r#"{{"type":"Feature","properties":{{"name":"{name}","rank":{i}}},"geometry":{{"type":"Point","coordinates":[{lon},{lat}]}}}}"#
            )
        })
        .collect();
    let geojson = format!(
        r#"{{"type":"FeatureCollection","features":[{}]}}"#,
        features.join(",")
    );
    let mut importer = figgy_geo::Importer::new(figgy_geo::ImportOptions {
        max_zoom: Some(6),
        labels: vec![figgy_geo::LabelOptions {
            layer: "cities".into(),
            text: vec!["name".into()],
            priority: Some(figgy_geo::LabelPriority {
                attribute: "rank".into(),
                ascending: true,
            }),
        }],
        ..figgy_geo::ImportOptions::default()
    });
    importer.add_geojson("cities", geojson.as_bytes()).unwrap();
    let mut out = Cursor::new(Vec::new());
    importer.write_pmtiles(&mut out).unwrap();
    out.into_inner()
}

const LABEL: Color = Color::new(0.8, 0.1, 0.1, 1.0);

/// The map centred on Seoul, its label in `family`, without a halo so the
/// text's own colour is what the image shows.
fn document(family: &str) -> String {
    let (_, lon, lat) = CITIES[0];
    let mut label = MapLabelStyle::new();
    label.font_family = family.into();
    label.font_size = 20.0;
    label.color = LABEL;
    label.halo = None;
    let config = MapConfig::new(MapCamera::new(lon, lat, 6.0), Color::WHITE).with_layer(
        MapLayerStyle::new(0)
            .with_point(Color::new(0.1, 0.1, 0.1, 1.0), 4.0)
            .with_label(label),
    );
    serde_json::to_string(&config).unwrap()
}

fn bytes(archive: &[u8], offset: f64, length: f64) -> js_sys::Uint8Array {
    let (offset, length) = (offset as usize, length as usize);
    let end = (offset + length).min(archive.len());
    js_sys::Uint8Array::from(&archive[offset..end])
}

fn add_archive(page: &mut FiggyPage, id: &str, archive: &[u8]) {
    let head = bytes(archive, 0.0, 16384.0);
    let range = page.add_map_archive(id.into(), head, false).unwrap();
    let (offset, length) = (
        range.get(0).as_f64().unwrap(),
        range.get(1).as_f64().unwrap(),
    );
    page.map_supply_metadata(id, bytes(archive, offset, length))
        .unwrap();
}

/// Fetch chart `id`'s pending ranges and draw again until none is
/// pending. Returns the payloads fetched.
fn load(page: &mut FiggyPage, id: &str, archive: &[u8]) -> usize {
    let mut tiles = 0;
    for _ in 0..16 {
        if page.map_frame(id).unwrap() == 0 {
            return tiles;
        }
        let requests = page.map_requests(id).unwrap().to_vec();
        for r in requests.chunks_exact(6) {
            let kind = r[3] as u8;
            tiles += usize::from(kind == 1);
            page.map_supply(
                id,
                r[0] as u8,
                r[1] as u32,
                r[2] as u32,
                kind,
                r[4],
                bytes(archive, r[4], r[5]),
            )
            .unwrap();
        }
    }
    panic!("chart {id} still pending");
}

async fn png(page: &mut FiggyPage, id: &str, scale: f32) -> Vec<u8> {
    let step = page.begin_export(id, "png", scale).unwrap();
    let png = run_export_step(page, step).await.unwrap();
    js_sys::Uint8Array::new(&png).to_vec()
}

/// The exported image as RGBA8 with its width and height.
fn decode(png: &[u8]) -> (Vec<u8>, u32, u32) {
    let mut reader = png::Decoder::new(Cursor::new(png)).read_info().unwrap();
    let mut rgba = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut rgba).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    rgba.truncate(info.buffer_size());
    (rgba, info.width, info.height)
}

/// Pixels close to the label colour inside `[x0, x1) × [y0, y1)`, given in
/// logical pixels of the image at `scale`.
fn label_ink(image: &(Vec<u8>, u32, u32), scale: f32, area: [f32; 4]) -> usize {
    let (rgba, width, height) = image;
    let [x0, y0, x1, y1] = area.map(|v| (v * scale) as u32);
    let mut ink = 0;
    for y in y0..y1.min(*height) {
        for x in x0..x1.min(*width) {
            let at = ((y * width + x) * 4) as usize;
            let [r, g, b] = [rgba[at], rgba[at + 1], rgba[at + 2]];
            ink += usize::from(r > 150 && g < 90 && b < 90);
        }
    }
    ink
}

/// Seoul's label: right of its marker at the centre of the 480 × 360 canvas.
const SEOUL_TEXT: [f32; 4] = [244.0, 164.0, 300.0, 196.0];

#[wasm_bindgen_test(async)]
async fn korean_map_labels_draw_with_a_registered_font() {
    let archive = archive();
    let mut page = FiggyPage::create(JsValue::UNDEFINED)
        .await
        .expect("create page");
    add_archive(&mut page, "korea", &archive);
    page.add_map_chart(
        "m".into(),
        canvas_480x360(),
        "korea",
        js_text(&document("Noto Sans KR")),
        480,
        360,
    )
    .unwrap();
    assert!(load(&mut page, "m", &archive) > 0);
    assert_eq!(
        page.map_archive_held_bytes("korea").unwrap(),
        0.0,
        "released once resident"
    );
    let before = png(&mut page, "m", 1.0).await;

    // Registering the face bakes the names again. The page released the
    // payloads, so the tiles are fetched once more for their text.
    let families = page.register_font(KOREAN_FONT).unwrap();
    assert!(families.iter().any(|f| f == "Noto Sans KR"), "{families:?}");
    let refetched = load(&mut page, "m", &archive);
    assert!(refetched > 0, "the labelled tiles are read again");
    assert_eq!(page.map_archive_held_bytes("korea").unwrap(), 0.0);
    assert_eq!(page.map_frame("m").unwrap(), 0, "nothing left pending");

    let after = png(&mut page, "m", 1.0).await;
    assert_ne!(before, after, "the registered face changes the labels");
    let image = decode(&after);
    assert_eq!((image.1, image.2), (480, 360));
    let ink = label_ink(&image, 1.0, SEOUL_TEXT);
    assert!(ink > 40, "Seoul's name is drawn: {ink} label pixels");

    // 2x draws the same label at twice the pixels.
    let image2 = decode(&png(&mut page, "m", 2.0).await);
    assert_eq!((image2.1, image2.2), (960, 720));
    let ink2 = label_ink(&image2, 2.0, SEOUL_TEXT);
    assert!(
        ink2 > 3 * ink,
        "2x covers about four times the pixels: {ink2} vs {ink}"
    );

    // The text picks its feature, with the layer's attributes.
    let mut hit = page.map_hit("m", 262.0, 180.0).unwrap();
    hit.wait().await.unwrap();
    let picked = value(&page.map_pick("m", hit, false).unwrap());
    assert_eq!(picked["layerName"], "cities");
    assert_eq!(picked["attributes"]["name"], "서울");
    // The selected label redraws in the highlight colour.
    page.map_frame("m").unwrap();
    let selected = png(&mut page, "m", 1.0).await;
    assert_ne!(selected, after, "the selection shows on the label");
    page.map_clear_selection("m").unwrap();

    // A hover on the text says it is the label; a drag moves it, and the
    // moved text picks as the label at its new place.
    let mut hit = page.map_hit("m", 262.0, 180.0).unwrap();
    hit.wait().await.unwrap();
    let hovered = value(&page.map_hover("m", hit).unwrap());
    assert_eq!(hovered["label"], true);
    let mut hit = page.map_hit("m", 240.0, 180.0).unwrap();
    hit.wait().await.unwrap();
    let marker = value(&page.map_hover("m", hit).unwrap());
    assert_eq!(marker["attributes"]["name"], "서울");
    assert_eq!(marker["label"], false, "the marker is the point");
    let (layer, feature) = (
        hovered["layer"].as_u64().unwrap() as u32,
        hovered["feature"].as_u64().unwrap() as u32,
    );
    assert!(page.map_drag_label("m", layer, feature, 0.0, 60.0).unwrap());
    load(&mut page, "m", &archive);
    let dragged = png(&mut page, "m", 1.0).await;
    let image = decode(&dragged);
    assert!(
        label_ink(&image, 1.0, SEOUL_TEXT) < 5,
        "the text left its place"
    );
    let below = [
        SEOUL_TEXT[0],
        SEOUL_TEXT[1] + 60.0,
        SEOUL_TEXT[2],
        SEOUL_TEXT[3] + 60.0,
    ];
    assert!(label_ink(&image, 1.0, below) > 40, "the text at its offset");
    let mut hit = page.map_hit("m", 262.0, 240.0).unwrap();
    hit.wait().await.unwrap();
    assert_eq!(value(&page.map_hover("m", hit).unwrap())["label"], true);
    let saved = page.map_get_document_json("m").unwrap();
    let json: serde_json::Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        json["layers"][0]["label"]["offsets"],
        serde_json::json!([{ "feature": feature, "dx": 0.0, "dy": 60.0 }])
    );
    // Back where it was for the round trip below.
    assert!(
        page.map_drag_label("m", layer, feature, 0.0, -60.0)
            .unwrap()
    );
    load(&mut page, "m", &archive);

    // The document keeps the label style.
    let saved = page.map_get_document_json("m").unwrap();
    let json: serde_json::Value = serde_json::from_str(&saved).unwrap();
    let label = &json["layers"][0]["label"];
    assert_eq!(label["font_family"], "Noto Sans KR");
    assert_eq!(label["font_size"], 20.0);
    page.map_set_document_json("m", &saved, 480, 360).unwrap();
    load(&mut page, "m", &archive);
    assert_eq!(
        png(&mut page, "m", 1.0).await,
        after,
        "same image after the round trip"
    );
}

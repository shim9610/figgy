//! Map charts on a page (#699, #722): archives read over byte ranges, the
//! charts on one archive sharing its resident tiles, every interaction of
//! the map wrapper, and the first frame for one canvas and for three.
#![cfg(all(target_arch = "wasm32", feature = "map"))]

use std::io::Cursor;

use figgy::FiggyPage;
use renderer::{Color, MapCamera, MapConfig, MapLayerStyle, MapLegend, MapScaleBar};
use wasm_bindgen::JsValue;
use wasm_bindgen_test::*;

mod support;
use support::{canvas_480x360, js_text, run_export_step, value};

wasm_bindgen_test_configure!(run_in_browser);

/// Squares on a grid over levels 0–4, each with a name and a number.
fn archive() -> Vec<u8> {
    let mut features = String::new();
    for i in 0..24 {
        for j in 0..12 {
            if !features.is_empty() {
                features.push(',');
            }
            let (x, y) = (-178.0 + f64::from(i) * 15.0, -70.0 + f64::from(j) * 12.0);
            features.push_str(&format!(
                r#"{{"type":"Feature","properties":{{"name":"s{i}_{j}","rank":{}}},"geometry":{{"type":"Polygon","coordinates":[[[{x},{y}],[{},{y}],[{},{}],[{x},{}],[{x},{y}]]]}}}}"#,
                i * 12 + j,
                x + 10.0,
                x + 10.0,
                y + 8.0,
                y + 8.0
            ));
        }
    }
    let geojson = format!(r#"{{"type":"FeatureCollection","features":[{features}]}}"#);
    let mut importer = figgy_geo::Importer::new(figgy_geo::ImportOptions {
        max_zoom: Some(4),
        ..figgy_geo::ImportOptions::default()
    });
    importer.add_geojson("land", geojson.as_bytes()).unwrap();
    let mut out = Cursor::new(Vec::new());
    importer.write_pmtiles(&mut out).unwrap();
    out.into_inner()
}

/// The centre of square `(i, j)`.
fn centre(i: u32, j: u32) -> (f64, f64) {
    (
        -178.0 + f64::from(i) * 15.0 + 5.0,
        -70.0 + f64::from(j) * 12.0 + 4.0,
    )
}

fn document(lon: f64, lat: f64, zoom: f64) -> String {
    let config = MapConfig::new(MapCamera::new(lon, lat, zoom), Color::WHITE)
        .with_layer(
            MapLayerStyle::new(0)
                .with_fill(Color::new(0.8, 0.3, 0.2, 1.0))
                .with_line(Color::new(0.1, 0.1, 0.1, 1.0), 1.5),
        )
        .with_title("Squares")
        .with_legend(Some(MapLegend::new()))
        .with_scale_bar(Some(MapScaleBar::new()));
    serde_json::to_string(&config).unwrap()
}

fn bytes(archive: &[u8], offset: f64, length: f64) -> js_sys::Uint8Array {
    let (offset, length) = (offset as usize, length as usize);
    let end = (offset + length).min(archive.len());
    js_sys::Uint8Array::from(&archive[offset..end])
}

/// Add archive `id`, as the JS page's `addMapArchive` does.
fn add_archive(page: &mut FiggyPage, id: &str, archive: &[u8], keep: bool) {
    let head = bytes(archive, 0.0, 16384.0);
    let range = page.add_map_archive(id.into(), head, keep).unwrap();
    let (offset, length) = (
        range.get(0).as_f64().unwrap(),
        range.get(1).as_f64().unwrap(),
    );
    page.map_supply_metadata(id, bytes(archive, offset, length))
        .unwrap();
}

/// Fetch chart `id`'s pending ranges and draw again until none is
/// pending, as the JS page's `mapLoad` does. Returns the payloads fetched.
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

async fn page() -> FiggyPage {
    FiggyPage::create(JsValue::UNDEFINED)
        .await
        .expect("create page")
}

async fn png(page: &mut FiggyPage, id: &str, scale: f32) -> Vec<u8> {
    let step = page.begin_export(id, "png", scale).unwrap();
    let png = run_export_step(page, step).await.unwrap();
    js_sys::Uint8Array::new(&png).to_vec()
}

fn png_size(png: &[u8]) -> (u32, u32) {
    assert_eq!(&png[1..4], b"PNG");
    let be = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
    (be(16), be(20))
}

fn now() -> f64 {
    js_sys::eval("performance.now()").unwrap().as_f64().unwrap()
}

/// One map canvas with every call of the wrapper: loading over ranges,
/// camera, hover and pick with attributes, step selection, decorations
/// and their drag, the annotation layer, PNG at 1x and 2x, the document
/// round trip, and removal.
#[wasm_bindgen_test(async)]
async fn a_map_chart_on_a_page_runs_every_call() {
    let archive = archive();
    let mut page = page().await;
    add_archive(&mut page, "world", &archive, false);
    assert_eq!(page.map_archive_ids(), vec!["world".to_owned()]);
    let (lon, lat) = centre(12, 6);
    page.add_map_chart(
        "m".into(),
        canvas_480x360(),
        "world",
        js_text(&document(lon, lat, 3.0)),
        480,
        360,
    )
    .unwrap();
    let fetched = load(&mut page, "m", &archive);
    assert!(fetched > 0);
    assert_eq!(
        page.map_archive_held_bytes("world").unwrap(),
        0.0,
        "released once resident"
    );
    // Drawn again without a payload: nothing pending.
    assert_eq!(page.map_frame("m").unwrap(), 0);

    // Camera.
    let camera = value(&page.map_camera("m").unwrap());
    assert!((camera["zoom"].as_f64().unwrap() - 3.0).abs() < 1e-9);
    page.map_pan("m", 40.0, 0.0).unwrap();
    let panned = value(&page.map_camera("m").unwrap());
    assert!(
        panned["lon"].as_f64().unwrap() < lon,
        "the map follows the pointer"
    );
    page.map_zoom_at("m", 240.0, 180.0, 2.0).unwrap();
    let zoomed = value(&page.map_camera("m").unwrap());
    assert!((zoomed["zoom"].as_f64().unwrap() - 4.0).abs() < 1e-6);
    page.map_set_camera("m", lon, lat, 3.0).unwrap();
    load(&mut page, "m", &archive);

    // Hover changes nothing; a pick selects, with the layer's attributes.
    let mut hit = page.map_hit("m", 240.0, 180.0).unwrap();
    hit.wait().await.unwrap();
    let hovered = value(&page.map_hover("m", hit).unwrap());
    assert_eq!(hovered["layerName"], "land");
    assert_eq!(hovered["attributes"]["name"], "s12_6");
    assert_eq!(hovered["attributes"]["rank"], 150.0);
    assert!(!page.map_has_selection("m").unwrap());
    let mut hit = page.map_hit("m", 240.0, 180.0).unwrap();
    hit.wait().await.unwrap();
    let picked = value(&page.map_pick("m", hit, false).unwrap());
    assert_eq!(picked, hovered);
    assert_eq!(hovered["label"], false, "a square, not a label");
    // The selection is the feature: whether a label was hit belongs to the
    // pick.
    let mut feature = hovered.clone();
    feature.as_object_mut().unwrap().remove("label");
    assert_eq!(value(&page.map_selection("m").unwrap()), feature);
    // A pick on the sea between squares clears nothing with toggle off...
    page.map_frame("m").unwrap();
    // ...and stepping moves to another feature.
    assert!(page.map_step_selection("m", 1, 0).unwrap());
    let stepped = value(&page.map_selection("m").unwrap());
    assert_ne!(stepped["feature"], hovered["feature"]);
    page.map_clear_selection("m").unwrap();
    assert!(!page.map_has_selection("m").unwrap());

    // Decorations: listed, hit, dragged and reset.
    page.map_frame("m").unwrap();
    let decorations = value(&page.map_decorations("m").unwrap());
    let ids: Vec<&str> = decorations
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["id"].as_str().unwrap())
        .collect();
    for wanted in ["chart_title", "legend", "scale_bar"] {
        assert!(
            ids.iter().any(|id| id.starts_with(wanted)),
            "{wanted} in {ids:?}"
        );
    }
    let title = decorations
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == "chart_title")
        .unwrap();
    let (tx, ty) = (
        title["rect"][0].as_f64().unwrap() + title["rect"][2].as_f64().unwrap() / 2.0,
        title["rect"][1].as_f64().unwrap() + title["rect"][3].as_f64().unwrap() / 2.0,
    );
    assert_eq!(
        page.map_hit_test("m", tx as f32, ty as f32)
            .unwrap()
            .as_deref(),
        Some("chart_title")
    );
    let before = page.map_get_document_json("m").unwrap();
    assert!(
        page.map_drag_decoration("m", "chart_title", 12.0, 8.0, None)
            .unwrap()
    );
    assert_ne!(page.map_get_document_json("m").unwrap(), before);
    assert!(
        page.map_reset_decoration_position("m", "chart_title")
            .unwrap()
    );
    assert_eq!(page.map_get_document_json("m").unwrap(), before);
    // A press on a decoration drags it; on the map it pans.
    assert!(page.map_on_press("m", tx as f32, ty as f32).unwrap());
    // Held, the snap modifier lets a small move land off the guides.
    page.map_set_snap_modifier("m", true).unwrap();
    page.map_on_move("m", 5.0, 0.0).unwrap();
    page.map_set_snap_modifier("m", false).unwrap();
    page.map_on_release("m").unwrap();
    assert!(
        page.map_reset_decoration_position("m", "chart_title")
            .unwrap()
    );
    let camera = value(&page.map_camera("m").unwrap());
    page.map_on_press("m", 240.0, 200.0).unwrap();
    page.map_on_move("m", -30.0, 0.0).unwrap();
    page.map_on_release("m").unwrap();
    assert_ne!(value(&page.map_camera("m").unwrap())["lon"], camera["lon"]);
    page.map_set_camera("m", lon, lat, 3.0).unwrap();

    // The annotation layer.
    let item = renderer::Annotation::new(renderer::AnnotationKind::Text {
        anchor: renderer::Anchor::Ratio { x: 0.2, y: 0.8 },
        text: renderer::text::RichText::plain("note", Color::BLACK, 14.0, ""),
        box_style: None,
        align: Default::default(),
        angle_degrees: None,
    });
    let added = page
        .map_add_annotation("m", js_text(&serde_json::to_string(&item).unwrap()))
        .unwrap();
    page.map_frame("m").unwrap();
    let drawn = support::text_of(&page.map_annotations("m").unwrap());
    assert!(drawn.contains("annotation_0"), "{drawn}");
    assert!(
        page.map_drag_annotation("m", &added, 6.0, 4.0, None)
            .unwrap()
    );
    page.map_remove_annotation("m", &added).unwrap();
    page.map_frame("m").unwrap();
    assert!(!support::text_of(&page.map_annotations("m").unwrap()).contains("annotation_0"));

    // PNG at 1x and 2x, through the page's export.
    let one = png(&mut page, "m", 1.0).await;
    let two = png(&mut page, "m", 2.0).await;
    assert_eq!(png_size(&one), (480, 360));
    assert_eq!(png_size(&two), (960, 720));
    assert!(page.begin_export("m", "svg", 1.0).is_err(), "PNG only");

    // The document round trip.
    let text = page.map_get_document_json("m").unwrap();
    page.map_set_document_json("m", &text, 480, 360).unwrap();
    assert_eq!(page.map_get_document_json("m").unwrap(), text);
    assert_eq!(png(&mut page, "m", 1.0).await, one);
    assert!(page.map_set_document_json("m", "{", 480, 360).is_err());
    assert_eq!(
        page.map_get_document_json("m").unwrap(),
        text,
        "rolled back"
    );

    // Removal: the archive is refused while read.
    assert!(page.remove_map_archive("world").is_err());
    assert!(page.remove_chart("m").unwrap());
    assert!(page.remove_map_archive("world").unwrap());
}

/// The selection call made last wins, whichever finishes first (#754): a
/// pick applies only if no later pick was begun, and no selection call or
/// document change other than a camera move came, since it was begun, and
/// only on the chart it was begun on. So a pick that waited (for its GPU
/// read or the archive's metadata) never replaces a newer selection.
#[wasm_bindgen_test(async)]
async fn a_map_pick_overtaken_while_it_waits_changes_nothing() {
    let archive = archive();
    let mut page = page().await;
    add_archive(&mut page, "world", &archive, true);
    let (lon, lat) = centre(12, 6);
    let add = |page: &mut FiggyPage| {
        page.add_map_chart(
            "m".into(),
            canvas_480x360(),
            "world",
            js_text(&document(lon, lat, 3.0)),
            480,
            360,
        )
        .unwrap();
    };
    add(&mut page);
    load(&mut page, "m", &archive);
    let land = (240.0, 180.0);
    let begun = |page: &mut FiggyPage, (x, y): (f32, f32)| page.map_hit("m", x, y).unwrap();
    // A point on the sea between squares: a pick there finds nothing.
    let mut sea = None;
    for step in 1..60 {
        let at = (240.0 + 4.0 * step as f32, 180.0);
        let mut hit = begun(&mut page, at);
        hit.wait().await.unwrap();
        if page.map_hover("m", hit).unwrap().is_null() {
            sea = Some(at);
            break;
        }
    }
    let sea = sea.expect("a point between squares");

    // An uncontested pick selects.
    let mut hit = begun(&mut page, land);
    hit.wait().await.unwrap();
    let picked = value(&page.map_pick("m", hit, false).unwrap());
    assert_eq!(picked["attributes"]["name"], "s12_6");
    page.map_clear_selection("m").unwrap();
    let unselected = page.map_get_document_json("m").unwrap();

    // Two picks: the later one wins in either order of applying.
    let mut first = begun(&mut page, land);
    let mut second = begun(&mut page, sea);
    first.wait().await.unwrap();
    second.wait().await.unwrap();
    assert_eq!(value(&page.map_pick("m", first, false).unwrap()), picked);
    assert!(page.map_pick("m", second, false).unwrap().is_null());
    assert!(!page.map_has_selection("m").unwrap(), "the sea pick won");
    // Applied the other way round, the earlier one changes nothing, even
    // when the later one found nothing and left nothing selected.
    let mut first = begun(&mut page, land);
    let mut second = begun(&mut page, sea);
    first.wait().await.unwrap();
    second.wait().await.unwrap();
    assert!(page.map_pick("m", second, false).unwrap().is_null());
    assert!(page.map_pick("m", first, false).unwrap().is_null());
    assert!(!page.map_has_selection("m").unwrap());

    // A decoration selected after the pick was begun stays selected, also
    // when it was selected already.
    page.map_frame("m").unwrap();
    let title = value(&page.map_decorations("m").unwrap())
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["id"].as_str().unwrap().to_owned())
        .find(|id| id.starts_with("chart_title"))
        .unwrap();
    for _ in 0..2 {
        let mut hit = begun(&mut page, land);
        page.map_select_decoration("m", Some(title.clone()))
            .unwrap();
        hit.wait().await.unwrap();
        assert!(page.map_pick("m", hit, false).unwrap().is_null());
        assert!(page.map_selection("m").unwrap().is_null(), "no feature");
        assert!(
            page.map_has_selection("m").unwrap(),
            "the title stays selected"
        );
    }

    // A press on the selected data area's resize handle keeps it selected,
    // so a pick begun before it changes nothing.
    page.map_select_decoration("m", Some("data_area".into()))
        .unwrap();
    let handle = value(&page.map_decorations("m").unwrap())
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == "data_area")
        .unwrap()["handles"][0]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect::<Vec<_>>();
    let mut hit = begun(&mut page, land);
    assert!(
        page.map_on_press(
            "m",
            (handle[0] + handle[2] / 2.0) as f32,
            (handle[1] + handle[3] / 2.0) as f32
        )
        .unwrap()
    );
    page.map_on_release("m").unwrap();
    hit.wait().await.unwrap();
    assert!(page.map_pick("m", hit, false).unwrap().is_null());
    assert!(
        page.map_has_selection("m").unwrap(),
        "the title stays selected"
    );

    // A clear after the pick was begun wins, even with nothing selected.
    page.map_clear_selection("m").unwrap();
    let mut hit = begun(&mut page, land);
    page.map_clear_selection("m").unwrap();
    hit.wait().await.unwrap();
    assert!(page.map_pick("m", hit, false).unwrap().is_null());
    assert!(!page.map_has_selection("m").unwrap());

    // A step after the pick was begun wins: the pick reports the stepped
    // feature and leaves it selected.
    let mut hit = begun(&mut page, land);
    hit.wait().await.unwrap();
    page.map_pick("m", hit, false).unwrap();
    let mut hit = begun(&mut page, land);
    assert!(page.map_step_selection("m", 1, 0).unwrap());
    let stepped = value(&page.map_selection("m").unwrap());
    assert_ne!(stepped["feature"], picked["feature"]);
    hit.wait().await.unwrap();
    assert_eq!(value(&page.map_pick("m", hit, false).unwrap()), stepped);
    assert_eq!(value(&page.map_selection("m").unwrap()), stepped);

    // A document set after the pick was begun wins, also one with the same
    // selection.
    page.map_set_document_json("m", &unselected, 480, 360)
        .unwrap();
    for _ in 0..2 {
        let mut hit = begun(&mut page, land);
        page.map_set_document_json("m", &unselected, 480, 360)
            .unwrap();
        hit.wait().await.unwrap();
        assert!(page.map_pick("m", hit, false).unwrap().is_null());
        assert!(!page.map_has_selection("m").unwrap());
    }

    // A camera move is no selection: the pick, of the view it was begun
    // on, still applies.
    let mut hit = begun(&mut page, land);
    page.map_pan("m", 10.0, 0.0).unwrap();
    hit.wait().await.unwrap();
    assert_eq!(value(&page.map_pick("m", hit, false).unwrap()), picked);
    page.map_set_camera("m", lon, lat, 3.0).unwrap();
    load(&mut page, "m", &archive);

    // A step begun on a chart that was removed does not reach the new
    // chart under the same id.
    page.map_clear_selection("m").unwrap();
    let mut hit = begun(&mut page, land);
    hit.wait().await.unwrap();
    assert!(page.remove_chart("m").unwrap());
    add(&mut page);
    load(&mut page, "m", &archive);
    assert!(page.map_pick("m", hit, false).unwrap().is_null());
    assert!(!page.map_has_selection("m").unwrap());
}

/// Three canvases on one archive: a tile the first chart fetched is drawn
/// by the others without being fetched again, and the payload is released
/// once resident, so the only copy each tile has is the arena's. The first
/// frame for one canvas and for three is logged.
#[wasm_bindgen_test(async)]
async fn charts_on_one_archive_fetch_each_tile_once() {
    let archive = archive();
    let mut page = page().await;
    add_archive(&mut page, "world", &archive, false);
    let (lon, lat) = centre(12, 6);
    let started = now();
    page.add_map_chart(
        "a".into(),
        canvas_480x360(),
        "world",
        js_text(&document(lon, lat, 3.0)),
        480,
        360,
    )
    .unwrap();
    let fetched = load(&mut page, "a", &archive);
    wasm_bindgen_futures::JsFuture::from(page.submitted_work())
        .await
        .unwrap();
    let first = now() - started;
    assert!(fetched > 0);
    let mut per_canvas = Vec::new();
    for id in ["b", "c"] {
        let started = now();
        page.add_map_chart(
            id.into(),
            canvas_480x360(),
            "world",
            js_text(&document(lon, lat, 3.0)),
            480,
            360,
        )
        .unwrap();
        assert_eq!(
            load(&mut page, id, &archive),
            0,
            "{id}: resident, not fetched"
        );
        wasm_bindgen_futures::JsFuture::from(page.submitted_work())
            .await
            .unwrap();
        per_canvas.push(now() - started);
    }
    assert_eq!(page.map_archive_held_bytes("world").unwrap(), 0.0);
    let a = png(&mut page, "a", 1.0).await;
    for id in ["b", "c"] {
        assert_eq!(png(&mut page, id, 1.0).await, a, "{id}");
    }
    wasm_bindgen_test::console_log!(
        "{}",
        format!(
            "map first frame: one canvas {first:.1} ms; second {:.1} ms, third {:.1} ms; three in total {:.1} ms",
            per_canvas[0],
            per_canvas[1],
            first + per_canvas[0] + per_canvas[1]
        )
    );
}

/// With `keep_tiles` the archive keeps what it was handed; a second archive
/// on the page is its own.
#[wasm_bindgen_test(async)]
async fn an_archive_that_keeps_its_tiles_holds_them() {
    let archive = archive();
    let mut page = page().await;
    add_archive(&mut page, "kept", &archive, true);
    add_archive(&mut page, "other", &archive, false);
    assert!(
        page.add_map_archive("kept".into(), bytes(&archive, 0.0, 16384.0), false)
            .is_err()
    );
    let (lon, lat) = centre(3, 3);
    for (id, on) in [("k", "kept"), ("o", "other")] {
        page.add_map_chart(
            id.into(),
            canvas_480x360(),
            on,
            js_text(&document(lon, lat, 2.0)),
            480,
            360,
        )
        .unwrap();
        assert!(
            load(&mut page, id, &archive) > 0,
            "{id}: archives share nothing"
        );
    }
    assert!(page.map_archive_held_bytes("kept").unwrap() > 0.0);
    assert_eq!(page.map_archive_held_bytes("other").unwrap(), 0.0);
    assert!(
        page.add_map_chart(
            "x".into(),
            canvas_480x360(),
            "nowhere",
            js_text(&document(0.0, 0.0, 1.0)),
            480,
            360
        )
        .is_err()
    );
}

/// A canvas of `width x height` physical pixels.
fn canvas_sized(width: u32, height: u32) -> web_sys::HtmlCanvasElement {
    let canvas = canvas_480x360();
    canvas.set_width(width);
    canvas.set_height(height);
    canvas
}

/// The centre x of decoration `id`, in physical canvas pixels.
fn decoration_centre_x(page: &mut FiggyPage, id: &str) -> f64 {
    page.map_frame("m").unwrap();
    let decorations = value(&page.map_decorations("m").unwrap());
    let rect = &decorations
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == id)
        .unwrap()["rect"];
    rect[0].as_f64().unwrap() + rect[2].as_f64().unwrap() / 2.0
}

/// A decoration drag snaps within 6 px on screen at every surface scale,
/// as on a Cartesian chart (#440): 4 screen px off the canvas centre the
/// title snaps onto it, 8 px off it does not, on a canvas at DPR 1 and at
/// DPR 2. Before the fix the map snapped within 6 logical px, 12 screen px
/// at DPR 2.
#[wasm_bindgen_test(async)]
async fn a_map_decoration_snaps_within_the_same_reach_on_screen_at_every_scale() {
    let archive = archive();
    for dpr in [1u32, 2] {
        let k = f64::from(dpr);
        let mut page = page().await;
        add_archive(&mut page, "world", &archive, false);
        let (lon, lat) = centre(12, 6);
        page.add_map_chart(
            "m".into(),
            canvas_sized(480 * dpr, 360 * dpr),
            "world",
            js_text(&document(lon, lat, 3.0)),
            480,
            360,
        )
        .unwrap();
        load(&mut page, "m", &archive);
        // Move the title well off the centre, outside a gesture.
        assert!(
            page.map_drag_decoration("m", "chart_title", (60.0 * k) as f32, 0.0, None)
                .unwrap()
        );
        let away = page.map_get_document_json("m").unwrap();
        let centre_x = 240.0 * k;
        let start = decoration_centre_x(&mut page, "chart_title");
        let decorations = value(&page.map_decorations("m").unwrap());
        let title = decorations
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["id"] == "chart_title")
            .unwrap()["rect"]
            .clone();
        let press_y = title[1].as_f64().unwrap() + title[3].as_f64().unwrap() / 2.0;
        for (off, snaps) in [(4.0, true), (8.0, false)] {
            page.map_set_document_json("m", &away, 480, 360).unwrap();
            assert!(
                page.map_on_press("m", start as f32, press_y as f32)
                    .unwrap(),
                "dpr {dpr}: the press grabs the title"
            );
            let dx = (centre_x - start - off) as f32;
            page.map_on_move("m", dx, 0.0).unwrap();
            let landed = decoration_centre_x(&mut page, "chart_title");
            page.map_on_release("m").unwrap();
            let want = if snaps { centre_x } else { centre_x - off };
            assert!(
                (landed - want).abs() < 0.05 * k,
                "dpr {dpr}, {off} px off the centre: landed at {landed}, want {want}"
            );
        }
    }
}

/// The rectangle of decoration `id`, in physical canvas pixels.
fn decoration_rect(page: &mut FiggyPage, id: &str) -> [f64; 4] {
    page.map_frame("m").unwrap();
    let decorations = value(&page.map_decorations("m").unwrap());
    let rect = &decorations
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == id)
        .unwrap_or_else(|| panic!("no decoration {id}: {decorations}"))["rect"];
    [0, 1, 2, 3].map(|i| rect[i].as_f64().unwrap())
}

/// A pointer selects the map's data area through a band along the inside
/// of its edges, at DPR 1 and 2: a press 3 screen px inside its left edge
/// selects it, and its handles and a drag then resize and move it, while a press at its centre pans
/// the map and selects nothing. Before the fix no press could select the
/// data area (rule 6): `hitTest` named it only once it was selected.
#[wasm_bindgen_test(async)]
async fn a_press_near_the_map_data_area_edge_selects_it_at_every_scale() {
    let archive = archive();
    for dpr in [1u32, 2] {
        let k = f64::from(dpr);
        let mut page = page().await;
        add_archive(&mut page, "world", &archive, false);
        let (lon, lat) = centre(12, 6);
        page.add_map_chart(
            "m".into(),
            canvas_sized(480 * dpr, 360 * dpr),
            "world",
            js_text(&document(lon, lat, 3.0)),
            480,
            360,
        )
        .unwrap();
        load(&mut page, "m", &archive);
        let area = decoration_rect(&mut page, "data_area");
        let (cx, cy) = (area[0] + area[2] / 2.0, area[1] + area[3] / 2.0);
        let (bx, by) = (area[0] + 3.0 * k, cy);
        let (wx, wy) = (area[0] + 12.0 * k, cy);

        // The centre and a point 12 screen px in pan the map.
        assert_eq!(
            page.map_hit_test("m", cx as f32, cy as f32).unwrap(),
            None,
            "dpr {dpr}"
        );
        assert_eq!(
            page.map_hit_test("m", wx as f32, wy as f32).unwrap(),
            None,
            "dpr {dpr}"
        );
        let camera = value(&page.map_camera("m").unwrap());
        assert!(
            !page.map_on_press("m", cx as f32, cy as f32).unwrap(),
            "dpr {dpr}"
        );
        page.map_on_move("m", (-30.0 * k) as f32, 0.0).unwrap();
        page.map_on_release("m").unwrap();
        assert_ne!(
            value(&page.map_camera("m").unwrap())["lon"],
            camera["lon"],
            "dpr {dpr}"
        );
        assert_eq!(decoration_rect(&mut page, "data_area"), area, "dpr {dpr}");

        // 3 screen px inside the left edge selects the data area and drags it.
        assert_eq!(
            page.map_hit_test("m", bx as f32, by as f32)
                .unwrap()
                .as_deref(),
            Some("data_area"),
            "dpr {dpr}"
        );
        assert!(
            page.map_on_press("m", bx as f32, by as f32).unwrap(),
            "dpr {dpr}"
        );
        page.map_on_release("m").unwrap();
        // Selected, its right handle resizes it and a press inside drags it.
        let decorations = value(&page.map_decorations("m").unwrap());
        let handles = decorations
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["id"] == "data_area")
            .unwrap()["handles"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| [0, 1, 2, 3].map(|i| h[i].as_f64().unwrap()))
            .collect::<Vec<_>>();
        let right = area[0] + area[2];
        let handle = handles
            .iter()
            .map(|h| (h[0] + h[2] / 2.0, h[1] + h[3] / 2.0))
            .min_by(|a, b| {
                let d = |p: &(f64, f64)| (p.0 - right).abs() + (p.1 - cy).abs();
                d(a).total_cmp(&d(b))
            })
            .unwrap();
        assert!(
            page.map_on_press("m", handle.0 as f32, handle.1 as f32)
                .unwrap(),
            "dpr {dpr}"
        );
        page.map_on_move("m", (-80.0 * k) as f32, 0.0).unwrap();
        page.map_on_release("m").unwrap();
        let resized = decoration_rect(&mut page, "data_area");
        assert!(
            resized[2] < area[2] - 40.0 * k,
            "dpr {dpr}: {resized:?} from {area:?}"
        );
        let (rx, ry) = (resized[0] + resized[2] / 2.0, resized[1] + resized[3] / 2.0);
        assert_eq!(
            page.map_hit_test("m", rx as f32, ry as f32)
                .unwrap()
                .as_deref(),
            Some("data_area"),
            "dpr {dpr}: selected, the whole area is the data area's"
        );
        assert!(
            page.map_on_press("m", rx as f32, ry as f32).unwrap(),
            "dpr {dpr}"
        );
        page.map_on_move("m", (30.0 * k) as f32, 0.0).unwrap();
        page.map_on_release("m").unwrap();
        let moved = decoration_rect(&mut page, "data_area");
        assert!(
            moved[0] > resized[0] + 15.0 * k,
            "dpr {dpr}: {moved:?} from {resized:?}"
        );
    }
}

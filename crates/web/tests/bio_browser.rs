//! The page's bio chart calls (#946): each builds its chart from the
//! page's columns, draws, exports at 1x and 2x and round-trips its
//! document; an unknown column leaves the chart as it was.
#![cfg(target_arch = "wasm32")]

use figgy::FiggyPage;
use serde_json::json;
use wasm_bindgen::JsValue;
use wasm_bindgen_test::*;

mod support;
use support::{canvas_320x240, run_export};

wasm_bindgen_test_configure!(run_in_browser);

fn column(page: &mut FiggyPage, id: &str, values: impl IntoIterator<Item = f64>) {
    let values: Vec<f64> = values.into_iter().collect();
    page.register_column_f64(id, js_sys::Float64Array::from(&values[..]))
        .unwrap_or_else(|e| panic!("register {id}: {e:?}"));
}

fn options(value: serde_json::Value) -> JsValue {
    js_sys::JSON::parse(&value.to_string()).unwrap()
}

fn series_ids(page: &mut FiggyPage, chart: &str) -> Vec<String> {
    let series: serde_json::Value =
        serde_json::from_str(&page.get_series_json(chart).unwrap()).unwrap();
    series
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["series_id"].as_str().unwrap().to_owned())
        .collect()
}

fn color(r: f32, g: f32, b: f32) -> serde_json::Value {
    json!({ "r": r, "g": g, "b": b, "a": 1.0 })
}

/// Draws the chart, exports it at 1x and 2x, and reads its saved document
/// back unchanged.
async fn shows(page: &mut FiggyPage, chart: &str) {
    page.frame(chart).unwrap();
    for scale in [1.0f32, 2.0] {
        let png: js_sys::Uint8Array = run_export(page, chart, "png", scale, None)
            .await
            .unwrap_or_else(|e| panic!("{chart} {scale}x: {e:?}"))
            .into();
        assert!(png.length() > 1000, "{chart} {scale}x exports");
    }
    let config = page.get_config_json(chart).unwrap();
    let series = page.get_series_json(chart).unwrap();
    page.set_config_json(chart, &config).unwrap();
    page.set_series_json(chart, &series).unwrap();
    assert_eq!(
        page.get_config_json(chart).unwrap(),
        config,
        "{chart} config"
    );
    assert_eq!(
        page.get_series_json(chart).unwrap(),
        series,
        "{chart} series"
    );
}

#[wasm_bindgen_test(async)]
async fn every_bio_call_builds_its_chart_from_the_page_columns() {
    let mut page = FiggyPage::create(JsValue::UNDEFINED).await.expect("page");
    page.add_chart("c".into(), canvas_320x240()).unwrap();
    let n = 400;
    let t = |i: usize| i as f64 / n as f64;
    column(&mut page, "fold", (0..n).map(|i| 4.0 * t(i) - 2.0));
    column(&mut page, "logp", (0..n).map(|i| 6.0 * t(i)));
    column(&mut page, "class", (0..n).map(|i| (i % 3) as f64));
    column(&mut page, "mean", (0..n).map(|i| 2.0 + 10.0 * t(i)));
    column(&mut page, "seg", (0..n).map(|i| (i % 2) as f64));
    column(&mut page, "pos", (0..n).map(|i| 1.0e6 * t(i)));
    column(&mut page, "row", (0..6).map(f64::from));
    column(&mut page, "est", [0.8, 0.6, 0.9, 0.7, 1.1, 0.95]);
    column(&mut page, "low", [0.6, 0.45, 0.7, 0.5, 0.8, 0.7]);
    column(&mut page, "high", [1.0, 0.8, 1.2, 0.9, 1.5, 1.3]);
    column(&mut page, "time", (0..=24).map(f64::from));
    column(
        &mut page,
        "surv",
        (0..=24).map(|k| (-0.04 * f64::from(k)).exp()),
    );
    column(&mut page, "stem.x", [45.0, 120.0, 250.0, 400.0]);
    column(&mut page, "stem.y", [3.0, 7.0, 25.0, 9.0]);
    column(&mut page, "context", (0..96).map(f64::from));
    column(&mut page, "share", (0..96).map(|i| 1.0 + (i % 7) as f64));

    let blue = color(0.15, 0.4, 0.75);
    type Call = fn(&mut FiggyPage, &str, JsValue) -> Result<(), JsValue>;
    let calls: [(&str, Call, serde_json::Value, &str); 6] = [
        (
            "volcano",
            FiggyPage::set_volcano,
            json!({ "fold": "fold", "log_p": "logp", "class": "class",
                    "names": [{ "name": "TOP", "x": 1.9, "y": 5.8 }] }),
            "genes",
        ),
        (
            "ma",
            FiggyPage::set_ma_plot,
            json!({ "mean": "mean", "fold": "fold", "class": "class" }),
            "genes",
        ),
        (
            "qq",
            FiggyPage::set_qq_plot,
            json!({ "expected": "logp", "observed": "logp" }),
            "variants",
        ),
        (
            "km",
            FiggyPage::set_kaplan_meier,
            json!({ "arms": [{ "label": "Arm", "color": blue, "time": "time", "survival": "surv" }] }),
            "arm.0",
        ),
        (
            "spider",
            FiggyPage::set_spider_plot,
            json!({ "groups": [{ "label": "All", "color": blue, "time": "time", "change": "surv" }] }),
            "group.0",
        ),
        (
            "lollipop",
            FiggyPage::set_mutation_lollipop,
            json!({ "classes": [{ "label": "Missense", "color": blue, "x": "stem.x", "y": "stem.y" }],
                    "length": 500.0 }),
            "class.0",
        ),
    ];
    for (name, call, value, first) in calls {
        call(&mut page, "c", options(value)).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(
            series_ids(&mut page, "c").first().map(String::as_str),
            Some(first),
            "{name}"
        );
        shows(&mut page, "c").await;
    }

    page.set_manhattan(
        "c",
        options(
            json!({ "segment": "seg", "position": "pos", "log_p": "logp",
                        "genome": { "segments": [{ "name": "chr1", "length": 1.0e6 },
                                                 { "name": "chr2", "length": 1.0e6 }] } }),
        ),
    )
    .expect("manhattan");
    shows(&mut page, "c").await;
    page.set_forest_plot(
        "c",
        options(
            json!({ "names": ["S1", "S2", "S3", "S4", "S5", "S6"], "row": "row",
                        "estimate": "est", "low": "low", "high": "high", "log_scale": true,
                        "null_value": 1.0 }),
        ),
    )
    .expect("forest");
    shows(&mut page, "c").await;
    page.set_sbs96(
        "c",
        options(json!({ "position": "context", "value": "share" })),
    )
    .expect("sbs96");
    shows(&mut page, "c").await;

    // An unknown column is refused and the chart keeps what it showed.
    let before = page.get_series_json("c").unwrap();
    let error = page
        .set_volcano("c", options(json!({ "fold": "missing", "log_p": "logp" })))
        .unwrap_err();
    assert!(format!("{error:?}").contains("missing"), "{error:?}");
    assert_eq!(page.get_series_json("c").unwrap(), before);
}

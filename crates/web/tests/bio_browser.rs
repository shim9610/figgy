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

/// The calls the first test leaves out: PAE, pLDDT, swimmer, embedding,
/// ridgeline, biplot, MS/MS mirror and sequence logo.
#[wasm_bindgen_test(async)]
async fn the_other_bio_calls_build_their_charts_too() {
    let mut page = FiggyPage::create(JsValue::UNDEFINED).await.expect("page");
    page.add_chart("c".into(), canvas_320x240()).unwrap();
    let blue = color(0.15, 0.4, 0.75);
    let red = color(0.8, 0.25, 0.2);

    // PAE: 20 residues, one column per aligned residue.
    let n = 20;
    column(&mut page, "residue", (1..=n).map(f64::from));
    let mut pae = Vec::new();
    for i in 0..n {
        let id = format!("pae{i}");
        column(
            &mut page,
            &id,
            (0..n).map(|j| (0.5 + f64::from(i - j).abs()).min(30.0)),
        );
        pae.push(id);
    }
    // A helix then a strand, with pLDDT rising along the chain.
    let (mut x, mut y, mut z, mut ss) = (vec![], vec![], vec![], vec![]);
    for i in 0..40 {
        let t = f64::from(i);
        if i < 28 {
            x.push(2.3 * (t * 1.745).cos());
            y.push(2.3 * (t * 1.745).sin());
            z.push(1.5 * t);
            ss.push(1.0);
        } else {
            x.push(8.0 + (t - 28.0));
            y.push(4.0);
            z.push(42.0 - 3.3 * (t - 28.0));
            ss.push(2.0);
        }
    }
    column(&mut page, "ca.x", x);
    column(&mut page, "ca.y", y);
    column(&mut page, "ca.z", z);
    column(&mut page, "ss", ss);
    column(
        &mut page,
        "plddt",
        (0..40).map(|i| 40.0 + 1.4 * f64::from(i)),
    );
    // Swimmer rows, embedding cells, a ridge, scores, loadings, stems, a logo.
    column(&mut page, "sw.row", (0..6).map(f64::from));
    column(&mut page, "sw.start", [0.0; 6]);
    column(
        &mut page,
        "sw.end",
        (0..6).map(|k| 3.0 + 2.0 * f64::from(k)),
    );
    column(&mut page, "sw.resp", (0..6).map(|k| f64::from(k % 2)));
    column(
        &mut page,
        "cell.x",
        (0..500).map(|i| (f64::from(i) * 0.37).sin() * 5.0),
    );
    column(
        &mut page,
        "cell.y",
        (0..500).map(|i| (f64::from(i) * 0.53).cos() * 5.0),
    );
    column(&mut page, "cell.k", (0..500).map(|i| f64::from(i % 2)));
    column(&mut page, "ridge.x", (0..=60).map(|i| f64::from(i) / 10.0));
    column(
        &mut page,
        "ridge.d",
        (0..=60).map(|i| (-(f64::from(i) / 10.0 - 3.0).powi(2)).exp()),
    );
    column(&mut page, "ms.x", [175.0, 262.0, 375.0, 488.0]);
    column(&mut page, "ms.y", [40.0, 90.0, 25.0, 70.0]);
    column(&mut page, "lx", [3.0, -2.0]);
    column(&mut page, "ly", [1.0, 2.5]);
    column(&mut page, "logo.pos", (0..8).map(f64::from));
    for (base, k) in ["A", "C", "G", "T"].iter().zip(0..) {
        column(
            &mut page,
            &format!("logo.{base}"),
            (0..8).map(|p| if p % 4 == k { 1.6 } else { 0.1 }),
        );
    }
    let letter = |l: &str, c: serde_json::Value| json!({ "letter": l, "color": c, "height": format!("logo.{l}") });

    type Call = fn(&mut FiggyPage, &str, JsValue) -> Result<(), JsValue>;
    let calls: [(&str, Call, serde_json::Value, &str); 8] = [
        (
            "pae",
            FiggyPage::set_pae_matrix,
            json!({ "residue": "residue", "matrix": { "columns": pae, "orientation": "ColumnsAreX", "grid_layout": "Centers" } }),
            "pae",
        ),
        (
            "plddt",
            FiggyPage::set_plddt_structure,
            json!({ "x": "ca.x", "y": "ca.y", "z": "ca.z", "structure": "ss", "plddt": "plddt" }),
            "structure",
        ),
        (
            "swimmer",
            FiggyPage::set_swimmer_plot,
            json!({ "names": ["P1", "P2", "P3", "P4", "P5", "P6"], "row": "sw.row",
                    "start": "sw.start", "end": "sw.end", "response": "sw.resp",
                    "responses": [{ "label": "Partial", "color": blue },
                                  { "label": "Stable", "color": red }] }),
            "bars",
        ),
        (
            "embedding",
            FiggyPage::set_embedding,
            json!({ "x": "cell.x", "y": "cell.y",
                    "color": { "Clusters": { "column": "cell.k",
                               "classes": [{ "label": "T", "color": blue },
                                           { "label": "B", "color": red }] } } }),
            "cells",
        ),
        (
            "ridgeline",
            FiggyPage::set_ridgeline_plot,
            json!({ "ridges": [{ "label": "One", "color": blue, "x": "ridge.x", "density": "ridge.d" },
                               { "label": "Two", "color": red, "x": "ridge.x", "density": "ridge.d" }] }),
            "ridge.0",
        ),
        (
            "biplot",
            FiggyPage::set_biplot,
            json!({ "groups": [{ "label": "Cells", "color": blue, "x": "cell.x", "y": "cell.y" }],
                    "loadings": ["lx", "ly"],
                    "loading_names": [{ "name": "G1", "x": 3.0, "y": 1.0 },
                                      { "name": "G2", "x": -2.0, "y": 2.5 }],
                    "explained": [40.0, 20.0] }),
            "scores.0",
        ),
        (
            "mirror",
            FiggyPage::set_mirror_spectrum,
            json!({ "measured": [{ "label": "b ions", "color": blue, "x": "ms.x", "y": "ms.y" }],
                    "library": [{ "label": "Library", "color": red, "x": "ms.x", "y": "ms.y" }] }),
            "measured.0",
        ),
        (
            "logo",
            FiggyPage::set_sequence_logo,
            json!({ "position": "logo.pos",
                    "letters": [letter("A", blue.clone()), letter("C", red.clone()),
                                letter("G", color(0.9, 0.7, 0.1)), letter("T", color(0.2, 0.6, 0.3))] }),
            "letter.0",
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
}

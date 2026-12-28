#![cfg(target_arch = "wasm32")]
//! First-frame, later-frame and first-pick measurements of the radial chart
//! in a browser (#615), recorded in `ci/shader-compilation.md`. Not a
//! `*_browser` test, so CI does not run it: build it once per scene and run
//! each build in a fresh browser.
//!
//! ```sh
//! for scene in pie donut; do
//!   FIGGY_MEASURE_SCENE=$scene cargo test -p figgy --target wasm32-unknown-unknown \
//!     --test radial_timing --no-run --message-format=json > build.jsonl
//!   for run in 1 2 3; do xvfb-run -a node ci/wasm_browser_test.cjs build.jsonl; done
//! done
//! ```
//!
//! The scenes are those of `crates/renderer/tests/radial_measure.rs`: six
//! slices at 480 × 360 and DPR 1, `pie` with outside labels, a title and
//! the floor shadow, `donut` with inside labels. The first frame counts
//! from the page's creation, the radial pipelines' compile included; the
//! later frame follows a slice value edit; the first pick is the GPU pick
//! right of the centre.

use renderer::{Color, RadialChart, RadialKind, RadialLabels, RadialSlice, RadialStyle};
use support::PageRadial;
use wasm_bindgen::JsCast;
use wasm_bindgen_test::*;
use web_sys::HtmlCanvasElement;

mod support;

wasm_bindgen_test_configure!(run_in_browser);

const SIZE: (u32, u32) = (480, 360);

fn scene(name: &str, first: f64) -> RadialChart {
    let colors = [
        Color::new(0.85, 0.25, 0.2, 1.0),
        Color::new(0.2, 0.45, 0.85, 1.0),
        Color::new(0.3, 0.7, 0.35, 1.0),
        Color::new(0.95, 0.7, 0.2, 1.0),
        Color::new(0.55, 0.35, 0.75, 1.0),
        Color::new(0.3, 0.75, 0.8, 1.0),
    ];
    let slices = ["North", "East", "South", "West", "Centre", "Other"]
        .iter()
        .zip(colors)
        .enumerate()
        .map(|(i, (label, color))| {
            let value = if i == 0 { first } else { 10.0 + 7.0 * i as f64 };
            RadialSlice::new(*label, value, color)
        })
        .collect();
    let mut chart = RadialChart::new()
        .with_slices(slices)
        .with_style(RadialStyle::new().with_shadow(true));
    chart = match name {
        "donut" => chart
            .with_labels(RadialLabels::Inside)
            .with_kind(RadialKind::Donut { inner_radius: 0.45 }),
        _ => chart.with_labels(RadialLabels::Outside),
    };
    chart.set_title_text("Regions");
    chart.format_labels();
    chart
}

fn canvas() -> HtmlCanvasElement {
    let canvas: HtmlCanvasElement = web_sys::window()
        .unwrap()
        .document()
        .unwrap()
        .create_element("canvas")
        .unwrap()
        .dyn_into()
        .unwrap();
    canvas.set_width(SIZE.0);
    canvas.set_height(SIZE.1);
    canvas
}

fn now() -> f64 {
    js_sys::eval("performance.now()").unwrap().as_f64().unwrap()
}

#[wasm_bindgen_test(async)]
async fn first_frame_and_first_pick() {
    let name = option_env!("FIGGY_MEASURE_SCENE").unwrap_or("pie");
    let document = serde_json::to_string(&scene(name, 10.0)).unwrap();
    let started = now();
    let mut chart = PageRadial::create(
        canvas(),
        "radial",
        support::js_text(&document),
        SIZE.0,
        SIZE.1,
    )
    .await
    .unwrap();
    chart.first_frame_ready().await.unwrap();
    let first_frame = now() - started;
    // A later frame: the first slice's value changed, so the sectors and
    // the labels are laid out again with every pipeline compiled.
    let moved = serde_json::to_string(&scene(name, 14.0)).unwrap();
    let started = now();
    chart.set_document_json(&moved, SIZE.0, SIZE.1).unwrap();
    chart.first_frame_ready().await.unwrap();
    let later_frame = now() - started;
    let started = now();
    let picked = chart.pick(290.0, 190.0, false).await.unwrap();
    let first_pick = now() - started;
    let line = format!(
        "MEASURE scene={name} first_frame_ms={first_frame:.1} later_frame_ms={later_frame:.1} first_pick_ms={first_pick:.1} picked={}",
        !picked.is_undefined() && !picked.is_null()
    );
    console_log!("{line}");
    let _ = js_sys::eval(&format!(
        "document.querySelector('#output').textContent += '\\n{line}\\n'"
    ));
}

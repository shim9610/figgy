#![cfg(target_arch = "wasm32")]
//! First-frame, later-frame and first-pick measurements of the cartoon
//! series (#562) in a browser, beside the molecule series and the 3D
//! scatter at the same row count, recorded in `ci/shader-compilation.md`.
//! Not a `*_browser` test, so CI does not run it: build it once per scene
//! and run each build in a fresh browser.
//!
//! ```sh
//! for scene in cartoon-1urn molecule-1urn scatter-1urn \
//!              cartoon-100k molecule-100k scatter-100k; do
//!   FIGGY_MEASURE_SCENE=$scene cargo test -p figgy --target wasm32-unknown-unknown \
//!     --test cartoon_timing --no-run --message-format=json > build.jsonl
//!   for run in 1 2 3; do xvfb-run -a node ci/wasm_browser_test.cjs build.jsonl; done
//! done
//! ```
//!
//! The scenes are those of `crates/renderer/tests/cartoon_measure.rs`.

use figgy::FiggyChart;
use renderer::layout::{ChartArea, Rect};
use renderer::{
    CartoonSeries, Config, DataRenderType, MoleculeBonds, MoleculeSeries, SeriesConfig, View3d,
};
use wasm_bindgen_test::*;

#[path = "../../renderer/tests/support/cartoon_scene.rs"]
mod cartoon_scene;
mod support;
use support::canvas_800x500 as canvas;

wasm_bindgen_test_configure!(run_in_browser);

fn config_for(t: &cartoon_scene::Trace) -> Config {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: 800,
        height: 500,
    });
    config.legend.visible = false;
    let e = cartoon_scene::extent(t);
    let span = e.iter().map(|(lo, hi)| hi - lo).fold(0.0, f64::max) + 8.0;
    for (k, axis) in [
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ]
    .into_iter()
    .enumerate()
    {
        let mid = 0.5 * (e[k].0 + e[k].1);
        axis.min = mid - 0.5 * span;
        axis.max = mid + 0.5 * span;
        axis.major_spacing = span / 4.0;
    }
    config.set_view_3d(Some(View3d::default()));
    config
}

fn now() -> f64 {
    js_sys::eval("performance.now()").unwrap().as_f64().unwrap()
}

#[wasm_bindgen_test(async)]
async fn first_frame_and_first_pick() {
    let scene = option_env!("FIGGY_MEASURE_SCENE").unwrap_or("cartoon-1urn");
    let (kind, size) = scene.split_once('-').expect("kind-size");
    let copies = match size {
        "1urn" => 1,
        "100k" => 893,
        other => panic!("size {other}"),
    };
    let mut chart = FiggyChart::create(canvas()).await.unwrap();
    chart.first_frame_ready().await.unwrap();
    let t = cartoon_scene::lattice(copies);
    let per_copy = t.len() / copies;
    for (id, values) in [
        ("cx", &t.x),
        ("cy", &t.y),
        ("cz", &t.z),
        ("ss", &t.structure),
        ("chain", &t.chain),
    ] {
        chart.register_column_f64(id, values).unwrap();
    }
    chart
        .register_column_f64("el", &vec![6.0; t.len()])
        .unwrap();
    let (mut from, mut to) = (Vec::new(), Vec::new());
    for i in 1..t.len() {
        if t.chain[i] == t.chain[i - 1] {
            from.push((i - 1) as f64);
            to.push(i as f64);
        }
    }
    chart.register_column_f64("from", &from).unwrap();
    chart.register_column_f64("to", &to).unwrap();
    let mut config = config_for(&t);
    let current: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    config.chart_area = current.chart_area;
    let series = match kind {
        "cartoon" => SeriesConfig::cartoon("s", "cx", "cy", "cz", "ss").with_render_type(
            DataRenderType::Cartoon(CartoonSeries::new("ss").with_chain(Some("chain".into()))),
        ),
        "molecule" => SeriesConfig::molecule("s", "cx", "cy", "cz", "el").with_render_type(
            DataRenderType::Molecule(
                MoleculeSeries::new("el").with_bonds(Some(MoleculeBonds::new("from", "to"))),
            ),
        ),
        "scatter" => SeriesConfig::scatter("s", "cx", "cy").with_z_column(Some("cz".into())),
        other => panic!("kind {other}"),
    };
    // The first complete frame: `first_frame_ready` after the series is set.
    let started = now();
    chart
        .set_config_json(&serde_json::to_string(&config).unwrap())
        .unwrap();
    chart
        .set_series_json(&serde_json::to_string(&vec![series]).unwrap())
        .unwrap();
    chart.first_frame_ready().await.unwrap();
    let first_frame = now() - started;
    // A later frame: the camera turned by a degree, so the scene is drawn
    // again with every pipeline compiled.
    let mut turned: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    turned.orbit_view(1.0, 0.0);
    let started = now();
    chart
        .set_config_json(&serde_json::to_string(&turned).unwrap())
        .unwrap();
    chart.frame().unwrap();
    chart.wait_submitted_work().await.unwrap();
    let later_frame = now() - started;
    // The first typed pick of a residue (a strand of the first copy).
    let config: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    let a = t.point(per_copy.min(t.len()) / 8);
    let tf = |v: f64, axis: &renderer::config::AxisOptions| (v - axis.min) / (axis.max - axis.min);
    let p = config
        .project_3d([
            tf(a[0], &config.bottom_x),
            tf(a[1], &config.left_y),
            tf(a[2], &config.right_y),
        ])
        .unwrap();
    let started = now();
    let picked = chart
        .pick_data(p[0] as f32, p[1] as f32, 4.0)
        .await
        .unwrap();
    let first_pick = now() - started;
    let line = format!(
        "MEASURE scene={scene} rows={} first_frame_ms={first_frame:.1} later_frame_ms={later_frame:.1} first_pick_ms={first_pick:.1} picked={}",
        t.len(),
        !picked.is_undefined()
    );
    console_log!("{line}");
    // The runner's page text, which `ci/wasm_browser_test.cjs` prints.
    let _ = js_sys::eval(&format!(
        "document.querySelector('#output').textContent += '\\n{line}\\n'"
    ));
}

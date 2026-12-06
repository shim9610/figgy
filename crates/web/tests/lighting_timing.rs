#![cfg(target_arch = "wasm32")]
//! First-frame, later-frame and first-pick measurements of a 3D panel's
//! lighting (#564) in a browser, each effect off and on, recorded in
//! `ci/shader-compilation.md`. Not a `*_browser` test, so CI does not run
//! it: build it once per scene and run each build in a fresh browser.
//!
//! ```sh
//! for kind in cartoon-1urn molecule-100k cartoon-100k; do
//!   for effect in off cue outline occlusion all; do
//!     FIGGY_MEASURE_SCENE=$kind-$effect cargo test -p figgy --target wasm32-unknown-unknown \
//!       --test lighting_timing --no-run --message-format=json > build.jsonl
//!     for run in 1 2 3; do xvfb-run -a node ci/wasm_browser_test.cjs build.jsonl; done
//!   done
//! done
//! ```
//!
//! The scenes are those of `crates/renderer/tests/lighting_measure.rs`.

use figgy::FiggyChart;
use renderer::layout::{ChartArea, Rect};
use renderer::view3d::{AmbientOcclusion, DepthCue, Outline3d};
use renderer::{
    CartoonColor, CartoonSeries, CartoonStyle, Config, DataRenderType, MoleculeBonds,
    MoleculeRepresentation, MoleculeSeries, MoleculeStyle, SeriesConfig, View3d,
};
use wasm_bindgen_test::*;

#[path = "../../renderer/tests/support/cartoon_scene.rs"]
mod cartoon_scene;
mod support;
use support::canvas_800x500 as canvas;

wasm_bindgen_test_configure!(run_in_browser);

fn config_for(t: &cartoon_scene::Trace, view: View3d) -> Config {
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
    config.set_view_3d(Some(view));
    config
}

/// The camera with the scene's effect: `off`, one effect, or `all`.
fn view_for(effect: &str) -> View3d {
    let view = View3d::new()
        .with_azimuth_degrees(30.0)
        .with_elevation_degrees(16.0);
    let (cue, outline, occlusion) = match effect {
        "off" => (false, false, false),
        "cue" => (true, false, false),
        "outline" => (false, true, false),
        "occlusion" => (false, false, true),
        "all" => (true, true, true),
        other => panic!("effect {other}"),
    };
    view.with_depth_cue(cue.then(DepthCue::new))
        .with_outline(outline.then(Outline3d::new))
        .with_ambient_occlusion(occlusion.then(AmbientOcclusion::new))
}

fn now() -> f64 {
    js_sys::eval("performance.now()").unwrap().as_f64().unwrap()
}

#[wasm_bindgen_test(async)]
async fn first_frame_and_first_pick() {
    let scene = option_env!("FIGGY_MEASURE_SCENE").unwrap_or("cartoon-1urn-all");
    let mut parts = scene.splitn(3, '-');
    let (kind, size, effect) = (
        parts.next().unwrap(),
        parts.next().expect("kind-size-effect"),
        parts.next().expect("kind-size-effect"),
    );
    let copies = match size {
        "1urn" => 1,
        "100k" => 855,
        other => panic!("size {other}"),
    };
    let mut chart = FiggyChart::create(canvas()).await.unwrap();
    chart.first_frame_ready().await.unwrap();
    let (t, bases) = if copies == 1 {
        let (t, bases) = cartoon_scene::complex();
        (t, Some(bases))
    } else {
        (cartoon_scene::lattice(copies), None)
    };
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
    let mut config = config_for(&t, view_for(effect));
    let current: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    config.chart_area = current.chart_area;
    let mut series = match kind {
        "cartoon" => vec![
            SeriesConfig::cartoon("s", "cx", "cy", "cz", "ss").with_render_type(
                DataRenderType::Cartoon(
                    CartoonSeries::new("ss")
                        .with_chain(Some("chain".into()))
                        .with_style(Some(
                            CartoonStyle::new()
                                .with_color(CartoonColor::Structure)
                                .with_material(renderer::Material::Ceramic),
                        )),
                ),
            ),
        ],
        "molecule" => vec![
            SeriesConfig::molecule("s", "cx", "cy", "cz", "el").with_render_type(
                DataRenderType::Molecule(
                    MoleculeSeries::new("el").with_bonds(Some(MoleculeBonds::new("from", "to"))),
                ),
            ),
        ],
        other => panic!("kind {other}"),
    };
    if let Some(bases) = bases {
        for (id, values) in [
            ("bx", bases.x.clone()),
            ("by", bases.y.clone()),
            ("bz", bases.z.clone()),
            ("bel", bases.element.clone()),
            ("bfrom", bases.from.iter().map(|v| f64::from(*v)).collect()),
            ("bto", bases.to.iter().map(|v| f64::from(*v)).collect()),
        ] {
            chart.register_column_f64(id, &values).unwrap();
        }
        series.push(
            SeriesConfig::molecule("bases", "bx", "by", "bz", "bel").with_render_type(
                DataRenderType::Molecule(
                    MoleculeSeries::new("bel")
                        .with_bonds(Some(MoleculeBonds::new("bfrom", "bto")))
                        .with_style(Some(
                            MoleculeStyle::new()
                                .with_representation(MoleculeRepresentation::Licorice),
                        )),
                ),
            ),
        );
    }
    // The first complete frame: `first_frame_ready` after the series is
    // set, which waits for the lighting pass too.
    let started = now();
    chart
        .set_config_json(&serde_json::to_string(&config).unwrap())
        .unwrap();
    chart
        .set_series_json(&serde_json::to_string(&series).unwrap())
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

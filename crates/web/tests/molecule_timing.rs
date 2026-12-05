#![cfg(target_arch = "wasm32")]
//! First-frame and first-pick measurements of the molecule series (#560)
//! in a browser, beside the 3D scatter of the same point count, recorded in
//! `ci/shader-compilation.md`. Not a `*_browser` test, so CI does not run
//! it: build it once per scene and run each build in a fresh browser.
//!
//! ```sh
//! for scene in molecule-500 scatter-500 molecule-100k scatter-100k; do
//!   FIGGY_MEASURE_SCENE=$scene cargo test -p figgy --target wasm32-unknown-unknown \
//!     --test molecule_timing --no-run --message-format=json > build.jsonl
//!   for run in 1 2 3; do xvfb-run -a node ci/wasm_browser_test.cjs build.jsonl; done
//! done
//! ```
//!
//! The scenes are those of `crates/renderer/tests/molecule_measure.rs`.

use figgy::FiggyChart;
use renderer::layout::{ChartArea, Rect};
use renderer::{Config, DataRenderType, MoleculeBonds, MoleculeSeries, SeriesConfig, View3d};
use wasm_bindgen_test::*;

mod support;
use support::canvas_800x500 as canvas;

wasm_bindgen_test_configure!(run_in_browser);

/// One nucleotide's atoms in its own frame: (element, radius from the helix
/// axis in Å, angle offset in degrees, height offset in Å). The backbone
/// sits near 9 Å, the sugar near 7 Å and the base reaches in towards the
/// axis, as in B-DNA.
const NUCLEOTIDE: [(f64, f64, f64, f64); 20] = [
    (15.0, 8.9, 0.0, 0.0),
    (8.0, 9.9, -6.0, 0.6),
    (8.0, 9.6, 7.0, -0.6),
    (8.0, 8.6, -8.0, -1.0),
    (6.0, 8.3, -16.0, -1.5),
    (6.0, 7.6, -22.0, -1.0),
    (8.0, 7.0, -14.0, -0.6),
    (6.0, 6.6, -28.0, -0.4),
    (8.0, 6.8, -36.0, -1.4),
    (6.0, 5.8, -20.0, 0.2),
    (6.0, 5.6, -10.0, 0.4),
    (7.0, 4.6, -12.0, 0.3),
    (6.0, 3.6, -20.0, 0.3),
    (7.0, 2.8, -10.0, 0.3),
    (6.0, 3.2, 6.0, 0.3),
    (6.0, 4.3, 12.0, 0.3),
    (8.0, 2.4, -32.0, 0.3),
    (7.0, 1.8, 18.0, 0.3),
    (6.0, 4.8, -2.0, 0.3),
    (8.0, 5.3, 24.0, 0.3),
];

/// The atoms (x, y, z in Å and atomic number) of `copies` dodecamers, the
/// k-th shifted by 30 Å steps on a square lattice.
fn dna(copies: usize) -> (Vec<[f64; 3]>, Vec<f64>) {
    let per_copy = 24 * NUCLEOTIDE.len() + 6;
    let side = (copies as f64).sqrt().ceil() as usize;
    let mut atoms = Vec::with_capacity(copies * per_copy);
    let mut elements = Vec::with_capacity(copies * per_copy);
    for copy in 0..copies {
        let (ox, oy) = ((copy % side) as f64 * 30.0, (copy / side) as f64 * 30.0);
        for strand in 0..2 {
            for n in 0..12 {
                let step = n as f64;
                let twist = (36.0 * step + if strand == 1 { 180.0 } else { 0.0 }).to_radians();
                let rise = 3.38 * step;
                for &(element, r, angle, dz) in &NUCLEOTIDE {
                    let a = twist + angle.to_radians() * if strand == 1 { -1.0 } else { 1.0 };
                    atoms.push([ox + r * a.cos(), oy + r * a.sin(), rise + dz]);
                    elements.push(element);
                }
            }
        }
        // Six ions along the groove, as 1BNA's few non-water heteroatoms.
        for k in 0..6 {
            let a = (60.0 * k as f64).to_radians();
            atoms.push([ox + 11.0 * a.cos(), oy + 11.0 * a.sin(), 6.0 * k as f64]);
            elements.push(11.0);
        }
    }
    (atoms, elements)
}

/// The host's bonds: every pair of atoms of one copy closer than 1.9 Å.
fn bonds(atoms: &[[f64; 3]], per_copy: usize) -> (Vec<u32>, Vec<u32>) {
    let (mut from, mut to) = (Vec::new(), Vec::new());
    for start in (0..atoms.len()).step_by(per_copy) {
        let end = (start + per_copy).min(atoms.len());
        for i in start..end {
            for j in i + 1..end {
                let d = (0..3)
                    .map(|k| (atoms[i][k] - atoms[j][k]).powi(2))
                    .sum::<f64>();
                if d < 1.9 * 1.9 {
                    from.push(i as u32);
                    to.push(j as u32);
                }
            }
        }
    }
    (from, to)
}

fn config_for(atoms: &[[f64; 3]]) -> Config {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: 800,
        height: 500,
    });
    config.legend.visible = false;
    let extent = |k: usize| {
        atoms
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), a| {
                (lo.min(a[k]), hi.max(a[k]))
            })
    };
    // One span on every axis, so the molecule keeps its shape.
    let spans: Vec<(f64, f64)> = (0..3).map(extent).collect();
    let span = spans.iter().map(|(lo, hi)| hi - lo).fold(0.0, f64::max) + 4.0;
    for (axis, (lo, hi)) in [
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ]
    .into_iter()
    .zip(spans)
    {
        let mid = 0.5 * (lo + hi);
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
    let scene = option_env!("FIGGY_MEASURE_SCENE").unwrap_or("molecule-500");
    let (kind, size) = scene.split_once('-').expect("kind-size");
    let copies = match size {
        "500" => 1,
        "100k" => 206,
        other => panic!("size {other}"),
    };
    let mut chart = FiggyChart::create(canvas()).await.unwrap();
    chart.first_frame_ready().await.unwrap();
    let (atoms, elements) = dna(copies);
    let per_copy = atoms.len() / copies;
    for (k, id) in ["ax", "ay", "az"].into_iter().enumerate() {
        let values: Vec<f64> = atoms.iter().map(|a| a[k]).collect();
        chart.register_column_f64(id, &values).unwrap();
    }
    chart.register_column_f64("el", &elements).unwrap();
    let (from, to) = bonds(&atoms, per_copy);
    let as_f64 = |v: &[u32]| v.iter().map(|&i| f64::from(i)).collect::<Vec<f64>>();
    chart.register_column_f64("from", &as_f64(&from)).unwrap();
    chart.register_column_f64("to", &as_f64(&to)).unwrap();
    let mut config = config_for(&atoms);
    let current: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    config.chart_area = current.chart_area;
    let series = match kind {
        "molecule" => SeriesConfig::new(
            "s",
            "ax",
            "ay",
            DataRenderType::Molecule(
                MoleculeSeries::new("el").with_bonds(Some(MoleculeBonds::new("from", "to"))),
            ),
        )
        .with_z_column(Some("az".into())),
        "scatter" => SeriesConfig::scatter("s", "ax", "ay").with_z_column(Some("az".into())),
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
    // The first typed pick of an atom.
    let config: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    let a = atoms[per_copy / 2];
    let t = |v: f64, axis: &renderer::config::AxisOptions| (v - axis.min) / (axis.max - axis.min);
    let p = config
        .project_3d([
            t(a[0], &config.bottom_x),
            t(a[1], &config.left_y),
            t(a[2], &config.right_y),
        ])
        .unwrap();
    let started = now();
    let picked = chart
        .pick_data(p[0] as f32, p[1] as f32, 4.0)
        .await
        .unwrap();
    let first_pick = now() - started;
    assert!(!picked.is_undefined(), "the pick answers");
    let line = format!(
        "MEASURE scene={scene} atoms={} bonds={} first_frame_ms={first_frame:.1} later_frame_ms={later_frame:.1} first_pick_ms={first_pick:.1}",
        atoms.len(),
        from.len()
    );
    console_log!("{line}");
    // The runner's page text, which `ci/wasm_browser_test.cjs` prints.
    let _ = js_sys::eval(&format!(
        "document.querySelector('#output').textContent += '\\n{line}\\n'"
    ));
}

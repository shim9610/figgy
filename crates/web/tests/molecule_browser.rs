#![cfg(target_arch = "wasm32")]
//! A molecule (#560) through the WASM wrapper on a 3D chart: the draw
//! through the browser's own WGSL compiler, the typed pick of an atom and a
//! bond, `selection_details`, `step_selection`, the PNG export at 1x and 2x
//! and the document round trip.

use renderer::{
    Config, DataRenderType, MoleculeBonds, MoleculeSeries, SeriesConfig, View3d,
    config::{DataSelectionsConfig, PickedDataRef},
};
use support::PageChart;
use wasm_bindgen_test::*;

mod support;
use support::{canvas_480x320 as canvas, details};

wasm_bindgen_test_configure!(run_in_browser);

/// A water and a methane, as `crates/renderer/tests/molecule_render.rs`
/// draws them: atom rows 0 O, 1 H, 2 H, 3 C, 4..8 H.
const ATOMS: [[f64; 3]; 8] = [
    [3.0, 5.0, 5.0],
    [3.76, 5.59, 5.0],
    [2.24, 5.59, 5.0],
    [7.0, 5.0, 5.0],
    [7.63, 5.63, 5.63],
    [6.37, 4.37, 5.63],
    [6.37, 5.63, 4.37],
    [7.63, 4.37, 4.37],
];
const ELEMENTS: [f64; 8] = [8.0, 1.0, 1.0, 6.0, 1.0, 1.0, 1.0, 1.0];
const BONDS: [[u32; 2]; 6] = [[0, 1], [0, 2], [3, 4], [3, 5], [3, 6], [3, 7]];

fn molecule() -> SeriesConfig {
    SeriesConfig::new(
        "mol",
        "ax",
        "ay",
        DataRenderType::Molecule(
            MoleculeSeries::new("el").with_bonds(Some(MoleculeBonds::new("from", "to"))),
        ),
    )
    .with_z_column(Some("az".into()))
    .with_source_id(Some("pdb".into()))
}

/// Where the camera places data point `p` on the canvas.
fn at(config: &Config, p: [f64; 3]) -> (f32, f32) {
    let t = |v: f64, axis: &renderer::config::AxisOptions| (v - axis.min) / (axis.max - axis.min);
    let q = config
        .project_3d([
            t(p[0], &config.bottom_x),
            t(p[1], &config.left_y),
            t(p[2], &config.right_y),
        ])
        .unwrap();
    (q[0] as f32, q[1] as f32)
}

#[wasm_bindgen_test(async)]
async fn a_molecule_draws_picks_reports_steps_and_exports() {
    let mut chart = PageChart::create(canvas()).await.unwrap();
    for k in 0..3 {
        let values: Vec<f64> = ATOMS.iter().map(|a| a[k]).collect();
        chart
            .register_column_f64(["ax", "ay", "az"][k], &values)
            .unwrap();
    }
    chart.register_column_f64("el", &ELEMENTS).unwrap();
    let from: Vec<f64> = BONDS.iter().map(|b| f64::from(b[0])).collect();
    let to: Vec<f64> = BONDS.iter().map(|b| f64::from(b[1])).collect();
    chart.register_column_f64("from", &from).unwrap();
    chart.register_column_f64("to", &to).unwrap();
    let mut config: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    for axis in [
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ] {
        axis.min = 1.5;
        axis.max = 8.5;
    }
    config.set_view_3d(Some(View3d::default()));
    config.picked_data = None;
    chart
        .set_config_json(&serde_json::to_string(&config).unwrap())
        .unwrap();
    chart
        .set_series_json(&serde_json::to_string(&vec![molecule()]).unwrap())
        .unwrap();
    chart.first_frame_ready().await.unwrap();

    // The document round trip: the series reads back as it was set.
    let read: Vec<SeriesConfig> = serde_json::from_str(&chart.get_series_json().unwrap()).unwrap();
    assert_eq!(read, vec![molecule()]);

    // The typed pick: an atom by its row, a bond by its row.
    let config: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    for atom in [0usize, 3] {
        let (px, py) = at(&config, ATOMS[atom]);
        let picked = support::value(&chart.pick_data(px, py, 4.0).await.unwrap());
        assert_eq!(picked["kind"], "point", "{picked}");
        assert_eq!(picked["series_id"], "mol");
        assert_eq!(picked["source_id"], "pdb");
        assert_eq!(picked["point_index"], atom, "{picked}");
    }
    let c = ATOMS[3];
    let h = ATOMS[5];
    let mid = [
        c[0] + (h[0] - c[0]) * 0.55,
        c[1] + (h[1] - c[1]) * 0.55,
        c[2] + (h[2] - c[2]) * 0.55,
    ];
    let (px, py) = at(&config, mid);
    let picked = support::value(&chart.pick_data(px, py, 4.0).await.unwrap());
    assert_eq!(picked["kind"], "molecule_bond", "{picked}");
    assert_eq!(picked["bond_index"], 3, "{picked}");
    assert!(chart.pick_data(4.0, 4.0, 2.0).await.unwrap().is_undefined());

    // The details: an atom's coordinates, a bond's atoms.
    let mut selected = config.clone();
    selected.picked_data =
        Some(
            DataSelectionsConfig::new().with_refs(vec![PickedDataRef::MoleculeBond {
                source_id: Some("pdb".into()),
                series_id: "mol".into(),
                bond_index: 3,
            }]),
        );
    chart
        .set_config_json(&serde_json::to_string(&selected).unwrap())
        .unwrap();
    chart.frame().unwrap();
    let bond = details(&mut chart).await;
    assert_eq!(bond["identity"]["kind"], "molecule_bond", "{bond}");
    assert_eq!(bond["atoms"], serde_json::json!([3, 5]), "{bond}");
    // `dx` walks the bonds and stops at the last.
    assert!(chart.step_selection(2, 0).unwrap());
    assert_eq!(
        details(&mut chart).await["atoms"],
        serde_json::json!([3, 7])
    );
    assert!(!chart.step_selection(1, 0).unwrap());

    selected.picked_data =
        Some(
            DataSelectionsConfig::new().with_refs(vec![PickedDataRef::Point {
                source_id: Some("pdb".into()),
                series_id: "mol".into(),
                point_index: 3,
            }]),
        );
    chart
        .set_config_json(&serde_json::to_string(&selected).unwrap())
        .unwrap();
    chart.frame().unwrap();
    let atom = details(&mut chart).await;
    assert_eq!(atom["x"], 7.0, "{atom}");
    assert_eq!(atom["z"], 5.0, "{atom}");
    assert!(chart.step_selection(1, 0).unwrap());
    let next = details(&mut chart).await["x"].as_f64().unwrap();
    assert!((next - 7.63).abs() < 1e-9, "{next}");

    // The PNG export at 1x and 2x.
    for scale in [1.0f32, 2.0] {
        let png = chart.export_png(scale).await.unwrap();
        assert!(png.length() > 1000, "{scale}x");
    }
}

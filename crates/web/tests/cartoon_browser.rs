#![cfg(target_arch = "wasm32")]
//! A cartoon (#562) through the WASM wrapper on a 3D chart: the draw
//! through the browser's own WGSL compiler, the typed pick of a residue in
//! each chain, `selection_details`, `step_selection`, the picked highlight,
//! the PNG export at 1x and 2x and the document round trip.

use renderer::{
    CartoonSeries, CartoonStyle, Config, DataRenderType, SeriesConfig, View3d,
    config::{DataSelectionsConfig, PickedDataRef},
};
use support::PageChart;
use wasm_bindgen_test::*;

mod support;
use support::{canvas_480x320 as canvas, details};

wasm_bindgen_test_configure!(run_in_browser);

/// Two coil chains along x, the second starting 12 Å after the first ends
/// (rows 0..5 chain 0, rows 5..10 chain 1), as
/// `crates/renderer/tests/cartoon_render.rs` draws them.
fn trace() -> [[f64; 4]; 10] {
    let mut rows = [[0.0; 4]; 10];
    for (k, row) in rows.iter_mut().enumerate() {
        let x = if k < 5 {
            -3.8 * (4 - k) as f64
        } else {
            12.0 + 3.8 * (k - 5) as f64
        };
        let y = if k % 2 == 0 { 0.6 } else { -0.6 };
        *row = [x, y, 0.0, if k < 5 { 0.0 } else { 1.0 }];
    }
    rows
}

fn cartoon() -> SeriesConfig {
    SeriesConfig::cartoon("trace", "cx", "cy", "cz", "ss")
        .with_render_type(DataRenderType::Cartoon(
            CartoonSeries::new("ss")
                .with_chain(Some("chain".into()))
                .with_style(Some(CartoonStyle::new().with_tube_radius(0.8))),
        ))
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
async fn a_cartoon_draws_picks_reports_steps_and_exports() {
    let mut chart = PageChart::create(canvas()).await.unwrap();
    let rows = trace();
    for (k, id) in ["cx", "cy", "cz", "chain"].into_iter().enumerate() {
        let values: Vec<f64> = rows.iter().map(|r| r[k]).collect();
        chart.register_column_f64(id, &values).unwrap();
    }
    chart.register_column_f64("ss", &[0.0; 10]).unwrap();
    let mut config: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    for (axis, lo) in [
        (&mut config.bottom_x, -18.0),
        (&mut config.left_y, -14.0),
        (&mut config.right_y, -14.0),
    ] {
        axis.min = lo;
        axis.max = lo + 46.0;
    }
    config.set_view_3d(Some(View3d::default()));
    config.picked_data = None;
    chart
        .set_config_json(&serde_json::to_string(&config).unwrap())
        .unwrap();
    chart
        .set_series_json(&serde_json::to_string(&vec![cartoon()]).unwrap())
        .unwrap();
    chart.first_frame_ready().await.unwrap();

    // The document round trip: the series reads back as it was set.
    let read: Vec<SeriesConfig> = serde_json::from_str(&chart.get_series_json().unwrap()).unwrap();
    assert_eq!(read, vec![cartoon()]);

    // The typed pick: a residue of each chain by its row, nothing between.
    let config: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    for residue in [2usize, 6] {
        let r = rows[residue];
        let (px, py) = at(&config, [r[0] + 0.6, r[1], r[2]]);
        let picked = support::value(&chart.pick_data(px, py, 4.0).await.unwrap());
        assert_eq!(picked["kind"], "point", "{picked}");
        assert_eq!(picked["series_id"], "trace");
        assert_eq!(picked["source_id"], "pdb");
        assert_eq!(picked["point_index"], residue, "{picked}");
    }
    let (px, py) = at(&config, [6.0, 0.0, 0.0]);
    assert!(chart.pick_data(px, py, 2.0).await.unwrap().is_undefined());

    // The details of a selected residue, and `step_selection` along them.
    let mut selected = config.clone();
    selected.picked_data =
        Some(
            DataSelectionsConfig::new().with_refs(vec![PickedDataRef::Point {
                source_id: Some("pdb".into()),
                series_id: "trace".into(),
                point_index: 4,
            }]),
        );
    chart
        .set_config_json(&serde_json::to_string(&selected).unwrap())
        .unwrap();
    chart.frame().unwrap();
    let residue = details(&mut chart).await;
    assert_eq!(residue["x"], 0.0, "{residue}");
    assert!(chart.step_selection(1, 0).unwrap());
    let next = details(&mut chart).await["x"].as_f64().unwrap();
    assert!((next - 12.0).abs() < 1e-9, "{next}");
    assert!(chart.step_selection(9, 0).unwrap());
    assert!(!chart.step_selection(1, 0).unwrap());

    // The PNG export at 1x and 2x, with the picked residue.
    for scale in [1.0f32, 2.0] {
        let png = chart.export_png(scale).await.unwrap();
        assert!(png.length() > 1000, "{scale}x");
    }
}

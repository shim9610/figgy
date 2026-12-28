#![cfg(target_arch = "wasm32")]
//! A tree series (#646) through the WASM wrapper: `register_tree`, the
//! series as JSON, the typed pick, `selection_details`, `step_selection`
//! and `remove_tree`, through the browser's own WGSL compiler. The layout,
//! the shapes, collapse, the circular form and the other interactions are
//! the renderer's tests (`tree_render.rs`).

use renderer::config::{Config, DataSelectionsConfig, PickedDataRef};
use renderer::data_config::{DataLineStyleConfig, LineInterpolation};
use renderer::hierarchy::TreeSeries;
use renderer::{Color, DataRenderType, SeriesConfig, TREE_ROOT};
use support::PageChart;
use wasm_bindgen_test::*;

mod support;
use support::{canvas_480x320 as canvas, details};

wasm_bindgen_test_configure!(run_in_browser);

/// The root (0), A (1) with leaves 2 and 3, B (4) with leaves 5 and 6: the
/// leaves sit in slots 0..3, A at 0.5, B at 2.5.
const PARENTS: [u32; 7] = [TREE_ROOT, 0, 1, 1, 0, 4, 4];
const DISTANCES: [f64; 7] = [0.0, 1.0, 3.0, 2.0, 2.0, 4.0, 3.0];

fn tree() -> SeriesConfig {
    SeriesConfig::new(
        "tree",
        "distance",
        "nodes",
        DataRenderType::Tree(TreeSeries::new(
            DataLineStyleConfig::new()
                .with_line_style(renderer::line::LineStylePreset::Solid)
                .with_line_color(Color::from_rgb8(200, 40, 40))
                .with_line_width(3.0)
                .with_fill(None)
                .with_interpolation(LineInterpolation::Linear),
        )),
    )
    .with_source_id(Some("phylo".into()))
}

/// Where the chrome of `config` places `(depth, slot)`, in canvas pixels.
fn at(config: &Config, depth: f64, slot: f64) -> (f32, f32) {
    let area = config.data_area().unwrap().0;
    let fx = renderer::layout::axis_fraction(depth, &config.bottom_x, area.width as f32);
    let fy = renderer::layout::axis_fraction(slot, &config.left_y, area.height as f32);
    (
        area.x as f32 + area.width as f32 * fx,
        area.y as f32 + area.height as f32 * (1.0 - fy),
    )
}

#[wasm_bindgen_test(async)]
async fn a_tree_picks_reports_and_steps_its_nodes() {
    let mut chart = PageChart::create(canvas()).await.unwrap();
    chart.register_tree("nodes", &PARENTS).unwrap();
    chart.register_column_f64("distance", &DISTANCES).unwrap();
    // Parents out of pre-order are refused and nothing is registered.
    assert!(chart.register_tree("bad", &[TREE_ROOT, 2, 0]).is_err());
    assert!(!chart.remove_tree("bad").unwrap());

    let mut config: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    config.bottom_x.min = -0.5;
    config.bottom_x.max = 5.0;
    config.left_y.min = -0.5;
    config.left_y.max = 3.5;
    config.picked_data = None;
    chart
        .set_config_json(&serde_json::to_string(&config).unwrap())
        .unwrap();
    chart
        .set_series_json(&serde_json::to_string(&vec![tree()]).unwrap())
        .unwrap();
    chart.frame().unwrap();
    chart.series_ready().await.unwrap();
    chart.frame().unwrap();

    // An edge picks the node it leads to: b1's leg (slot 2, depth 2..4)
    // answers row 5, a2's (slot 1, depth 1..2) row 3.
    let config: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    for ((depth, slot), row) in [((3.0, 2.0), 5), ((1.5, 1.0), 3)] {
        let (px, py) = at(&config, depth, slot);
        let picked = chart.pick_data(px, py, 4.0).await.unwrap();
        let picked: serde_json::Value = support::value(&picked);
        assert_eq!(picked["kind"], "point", "{picked}");
        assert_eq!(picked["series_id"], "tree");
        assert_eq!(picked["source_id"], "phylo");
        assert_eq!(picked["point_index"], row, "{picked}");
    }
    let (px, py) = at(&config, 4.5, 0.5);
    assert!(chart.pick_data(px, py, 4.0).await.unwrap().is_undefined());

    // The details report the row and its distance, read back from the GPU
    // column the draw used.
    let mut selected = config.clone();
    selected.picked_data =
        Some(
            DataSelectionsConfig::new().with_refs(vec![PickedDataRef::Point {
                source_id: Some("phylo".into()),
                series_id: "tree".into(),
                point_index: 4,
            }]),
        );
    chart
        .set_config_json(&serde_json::to_string(&selected).unwrap())
        .unwrap();
    chart.frame().unwrap();
    let node = details(&mut chart).await;
    assert_eq!(node["identity"]["kind"], "point", "{node}");
    assert_eq!(node["index"], 4);
    assert_eq!(node["distance"], 2.0);

    // `dx` walks the rows in pre-order and stops at the last node.
    assert!(chart.step_selection(1, 0).unwrap());
    assert_eq!(details(&mut chart).await["index"], 5);
    assert!(chart.step_selection(1, 0).unwrap());
    let last = details(&mut chart).await;
    assert_eq!(last["index"], 6);
    assert_eq!(last["distance"], 3.0);
    assert!(!chart.step_selection(1, 0).unwrap());

    // The tree column is removed once, as a triangle index column is.
    assert!(chart.remove_tree("nodes").unwrap());
    assert!(!chart.remove_tree("nodes").unwrap());
}

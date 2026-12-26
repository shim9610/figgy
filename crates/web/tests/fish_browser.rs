#![cfg(target_arch = "wasm32")]
//! A fish series (#674) through the WASM wrapper: `register_fish`, the
//! series as JSON, the typed pick, `selection_details`, `step_selection`
//! and `remove_fish`, through the browser's own WGSL compiler. The layout,
//! the smoothing, the outline and the other interactions are the
//! renderer's tests (`fish_render.rs`).

use std::sync::Arc;

use renderer::config::{Config, DataSelectionsConfig, PickedDataRef};
use renderer::{
    Color, DataRenderType, FishLayout, FishSeries, PolygonCategory, PolygonColor, SeriesConfig,
    TREE_ROOT,
};
use support::PageChart;
use wasm_bindgen_test::*;

mod support;
use support::{canvas_480x320 as canvas, details};

wasm_bindgen_test_configure!(run_in_browser);

const ROOT: f64 = TREE_ROOT as f64;

/// A founder (0) with A (1) and B (2) over three times, stacked: at time 2
/// the founder spans 0..1, A 0..0.6 and B 0.6..0.9.
#[rustfmt::skip]
const ROWS: [f64; 12] = [
    ROOT, 1.0, 1.0, 1.0,
    0.0,  0.0, 0.6, 0.6,
    0.0,  0.0, 0.3, 0.3,
];

fn fish() -> SeriesConfig {
    SeriesConfig::new(
        "clones",
        "time",
        "fish",
        DataRenderType::Fish(
            FishSeries::new(Color::from_rgb8(120, 120, 120))
                .with_layout(FishLayout::Stacked)
                .with_color_by(PolygonColor::Category {
                    column: "clone".into(),
                    categories: Arc::from([
                        PolygonCategory::new("founder", Color::from_rgb8(120, 120, 120)),
                        PolygonCategory::new("A", Color::from_rgb8(200, 40, 40)),
                        PolygonCategory::new("B", Color::from_rgb8(40, 40, 200)),
                    ]),
                }),
        ),
    )
    .with_source_id(Some("evolution".into()))
}

/// Where the chrome of `config` places `(time, fraction)`, in canvas pixels.
fn at(config: &Config, x: f64, y: f64) -> (f32, f32) {
    let area = config.data_area().unwrap().0;
    let fx = renderer::layout::axis_fraction(x, &config.bottom_x, area.width as f32);
    let fy = renderer::layout::axis_fraction(y, &config.left_y, area.height as f32);
    (
        area.x as f32 + area.width as f32 * fx,
        area.y as f32 + area.height as f32 * (1.0 - fy),
    )
}

#[wasm_bindgen_test(async)]
async fn a_fish_plot_picks_reports_and_steps_its_clones() {
    let mut chart = PageChart::create(canvas()).await.unwrap();
    chart.register_fish("fish", &ROWS, 3).unwrap();
    chart
        .register_column_f64("time", &[0.0, 5.0, 10.0])
        .unwrap();
    chart
        .register_column_f64("clone", &[0.0, 1.0, 2.0])
        .unwrap();
    // Children that sum to more than their parent are refused and nothing
    // is registered.
    assert!(
        chart
            .register_fish("bad", &[ROOT, 0.5, 0.5, 0.0, 0.6, 0.6], 2)
            .is_err()
    );
    assert!(!chart.remove_fish("bad").unwrap());

    let mut config: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    config.bottom_x.min = 0.0;
    config.bottom_x.max = 10.0;
    config.left_y.min = 0.0;
    config.left_y.max = 1.5;
    config.picked_data = None;
    chart
        .set_config_json(&serde_json::to_string(&config).unwrap())
        .unwrap();
    chart
        .set_series_json(&serde_json::to_string(&vec![fish()]).unwrap())
        .unwrap();
    chart.frame().unwrap();
    chart.series_ready().await.unwrap();
    chart.frame().unwrap();

    // A band picks its clone row as a polygon.
    let config: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    for ((x, y), row) in [((8.0, 0.3), 1), ((8.0, 0.75), 2), ((8.0, 0.95), 0)] {
        let (px, py) = at(&config, x, y);
        let picked = chart.pick_data(px, py, 0.0).await.unwrap();
        let picked: serde_json::Value = support::value(&picked);
        assert_eq!(picked["kind"], "polygon", "{picked}");
        assert_eq!(picked["series_id"], "clones");
        assert_eq!(picked["source_id"], "evolution");
        assert_eq!(picked["polygon_index"], row, "{picked}");
    }
    let (px, py) = at(&config, 8.0, 1.3);
    assert!(chart.pick_data(px, py, 0.0).await.unwrap().is_undefined());

    // The details report the clone row and its category, read back from
    // the GPU column the draw used.
    let mut selected = config.clone();
    selected.picked_data =
        Some(
            DataSelectionsConfig::new().with_refs(vec![PickedDataRef::Polygon {
                source_id: Some("evolution".into()),
                series_id: "clones".into(),
                polygon_index: 1,
            }]),
        );
    chart
        .set_config_json(&serde_json::to_string(&selected).unwrap())
        .unwrap();
    chart.frame().unwrap();
    let clone = details(&mut chart).await;
    assert_eq!(clone["identity"]["kind"], "polygon", "{clone}");
    assert_eq!(clone["index"], 1);
    assert_eq!(clone["category"], "A");

    // `dx` walks the clone rows and stops at the last one.
    assert!(chart.step_selection(1, 0).unwrap());
    let last = details(&mut chart).await;
    assert_eq!(last["index"], 2);
    assert_eq!(last["category"], "B");
    assert!(!chart.step_selection(1, 0).unwrap());

    // The fish column is removed once.
    assert!(chart.remove_fish("fish").unwrap());
    assert!(!chart.remove_fish("fish").unwrap());
}

#![cfg(target_arch = "wasm32")]
#![cfg(feature = "tile_matrix")]
//! A tile matrix (#648) through the WASM wrapper: the draw through the
//! browser's own WGSL compiler (Tint checks the uniform control flow naga
//! does not), the typed pick of an entry, `selection_details`,
//! `step_selection`, the picked highlight, the PNG export at 1x and 2x and
//! the document round trip.

use renderer::config::{Category, DataSelectionsConfig, PickedDataRef};
use renderer::data_config::{TileGlyph, TileMatrixSeries};
use renderer::{Color, Config, DataRenderType, SeriesConfig};
use support::PageChart;
use wasm_bindgen_test::*;

mod support;
use support::{canvas_480x320 as canvas, details};

wasm_bindgen_test_configure!(run_in_browser);

/// An oncoprint of four samples by three genes: sample 0 gene 0 amplified
/// and mutated, sample 1 gene 2 deleted, sample 3 gene 1 mutated.
fn oncoprint() -> SeriesConfig {
    SeriesConfig::new(
        "onco",
        "col",
        "row",
        DataRenderType::TileMatrix(
            TileMatrixSeries::new(vec![
                TileGlyph::new("Amplification", Color::from_rgb8(255, 0, 0)),
                TileGlyph::new("Deletion", Color::from_rgb8(0, 0, 255)),
                TileGlyph::new("Missense", Color::from_rgb8(0, 255, 0)).with_bounds([
                    0.0,
                    1.0 / 3.0,
                    1.0,
                    2.0 / 3.0,
                ]),
            ])
            .with_glyph_column(Some("glyph".into()))
            .with_background(Some(Color::from_rgb8(128, 128, 128)))
            .with_cell_gap([2.0, 2.0]),
        ),
    )
}

fn names(prefix: &str, n: usize) -> std::sync::Arc<[Category]> {
    (0..n)
        .map(|i| Category::new(format!("{prefix}{i}"), format!("{prefix} {i}")))
        .collect()
}

/// The canvas point at the centre of cell `(x, y)`: a categorical axis
/// spans its slots, `-0.5..n - 0.5`.
fn at(config: &Config, x: f64, y: f64) -> (f32, f32) {
    let da = config.data_area().unwrap();
    let nx = config.bottom_x.categories.as_ref().unwrap().len() as f64;
    let ny = config.left_y.categories.as_ref().unwrap().len() as f64;
    let tx = (x + 0.5) / nx;
    let ty = (y + 0.5) / ny;
    (
        (f64::from(da.x) + tx * f64::from(da.width)) as f32,
        (f64::from(da.y + da.height) - ty * f64::from(da.height)) as f32,
    )
}

#[wasm_bindgen_test(async)]
async fn a_tile_matrix_draws_picks_reports_steps_and_exports() {
    let mut chart = PageChart::create(canvas()).await.unwrap();
    for (id, values) in [
        ("col", [0.0, 0.0, 1.0, 3.0]),
        ("row", [0.0, 0.0, 2.0, 1.0]),
        ("glyph", [0.0, 2.0, 1.0, 2.0]),
    ] {
        chart.register_column_f64(id, &values).unwrap();
    }
    let mut config: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    config.bottom_x.categories = Some(names("s", 4));
    config.left_y.categories = Some(names("g", 3));
    config.picked_data = None;
    chart
        .set_config_json(&serde_json::to_string(&config).unwrap())
        .unwrap();
    chart
        .set_series_json(&serde_json::to_string(&vec![oncoprint()]).unwrap())
        .unwrap();
    chart.first_frame_ready().await.unwrap();

    // The document round trip: the series reads back as it was set.
    let read: Vec<SeriesConfig> = serde_json::from_str(&chart.get_series_json().unwrap()).unwrap();
    assert_eq!(read, vec![oncoprint()]);

    // The typed pick: the entry under the cursor, the later of two in one
    // cell, nothing on a background cell.
    let config: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    for (x, y, entry) in [(3.0, 1.0, 3), (1.0, 2.0, 2), (0.0, 0.0, 1)] {
        let (px, py) = at(&config, x, y);
        let picked = support::value(&chart.pick_data(px, py, 4.0).await.unwrap());
        assert_eq!(picked["kind"], "point", "{picked}");
        assert_eq!(picked["series_id"], "onco");
        assert_eq!(picked["point_index"], entry, "{picked}");
    }
    let (px, py) = at(&config, 2.0, 1.0);
    assert!(chart.pick_data(px, py, 2.0).await.unwrap().is_undefined());

    // The details of a selected entry, and `step_selection` along them.
    let mut selected = config.clone();
    selected.picked_data = Some(
        DataSelectionsConfig::new()
            .with_visible(true)
            .with_refs(vec![PickedDataRef::Point {
                source_id: None,
                series_id: "onco".into(),
                point_index: 2,
            }]),
    );
    chart
        .set_config_json(&serde_json::to_string(&selected).unwrap())
        .unwrap();
    chart.frame().unwrap();
    let entry = details(&mut chart).await;
    assert_eq!(entry["column"], 1.0, "{entry}");
    assert_eq!(entry["row"], 2.0, "{entry}");
    assert_eq!(entry["glyph_name"], "Deletion", "{entry}");
    assert_eq!(entry["column_category_id"], "s1", "{entry}");
    assert_eq!(entry["row_category_label"], "g 2", "{entry}");
    assert!(chart.step_selection(1, 0).unwrap());
    assert_eq!(details(&mut chart).await["column"], 3.0);
    assert!(!chart.step_selection(1, 0).unwrap());

    // The PNG export at 1x and 2x, with the picked entry's ring.
    for scale in [1.0f32, 2.0] {
        let png = chart.export_png(scale).await.unwrap();
        assert!(png.length() > 1000, "{scale}x");
    }
}

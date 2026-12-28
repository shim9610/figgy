#![cfg(target_arch = "wasm32")]

//! A raster export too large for a four-sample target in the browser falls
//! back to one sample, as on native (#862).
//!
//! The browser learns that a texture could not be created only when the
//! error scope around it resolves, later than the call that created it.
//! The export used to read the result at once, took the four-sample target
//! as created and drew into an invalid texture. On Chromium's SwiftShader a
//! four-sample target of 6900 x 5175 pixels (571 MB) cannot be created,
//! while one sample (143 MB) can; on a device that can hold both the export
//! keeps four samples and the test checks the same image size.

use renderer::data_config::{DataScatterStyleConfig, ScatterShape, XySeries};
use renderer::{Color, DataRenderType, SeriesConfig};
use support::PageChart;
use wasm_bindgen_test::*;

mod support;
use support::canvas_480x360 as canvas;

wasm_bindgen_test_configure!(run_in_browser);

fn markers() -> SeriesConfig {
    SeriesConfig::new(
        "plot",
        "x",
        "y",
        DataRenderType::Xy(XySeries::scatter(
            DataScatterStyleConfig::new()
                .with_point_color(Color::from_rgb8(200, 40, 40))
                .with_point_shape(ScatterShape::CircleFilled)
                .with_point_size(8.0)
                .with_point_style_table(None)
                .with_point_style_index_column(None)
                .with_point_style_overrides(None)
                .with_point_color_map(None)
                .with_point_size_map(None),
        )),
    )
}

/// The width and height a PNG's header declares.
fn png_size(png: &[u8]) -> (u32, u32) {
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(&png[12..16], b"IHDR");
    let word = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
    (word(16), word(20))
}

#[wasm_bindgen_test(async)]
async fn a_raster_export_too_large_for_four_samples_falls_back_to_one() {
    let mut chart = PageChart::create(canvas()).await.unwrap();
    chart.register_column_f64("x", &[1.0, 2.0, 3.0]).unwrap();
    chart.register_column_f64("y", &[3.0, 1.0, 2.0]).unwrap();
    chart
        .set_series_json(&serde_json::to_string(&vec![markers()]).unwrap())
        .unwrap();
    chart.frame().unwrap();
    chart.series_ready().await.unwrap();

    // 480 x 360 at 14.375: 6900 x 5175 pixels.
    let png = chart.export_png(14.375).await.unwrap();
    assert_eq!(png_size(&png.to_vec()), (6900, 5175));

    // The chart still draws and exports at a small scale afterwards.
    chart.frame().unwrap();
    let png = chart.export_png(1.0).await.unwrap();
    assert_eq!(png_size(&png.to_vec()), (480, 360));
}

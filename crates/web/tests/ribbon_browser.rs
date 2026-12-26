//! Ribbons (#649) through the public WASM API: bands and strokes draw in
//! the browser's WebGPU (whose WGSL compiler is stricter than naga's), the
//! typed pick finds a link where it is drawn, the selection details report
//! its columns' values, `step_selection` walks the links, and the series
//! reads back as it was set.
#![cfg(all(target_arch = "wasm32", feature = "ribbon"))]

use renderer::config::Config;
use renderer::{
    Color, DataRenderType, RibbonEnd, RibbonLane, RibbonMode, RibbonSeries, SeriesConfig,
};
use support::PageChart;
use wasm_bindgen::JsCast;
use wasm_bindgen_test::*;

mod support;
use support::{canvas_320x240 as canvas, details, select};

wasm_bindgen_test_configure!(run_in_browser);

fn ribbons(mode: RibbonMode) -> SeriesConfig {
    SeriesConfig::of_kind(
        "links",
        "",
        "",
        DataRenderType::Ribbon(
            RibbonSeries::new(
                RibbonEnd::new("s0", Some("s1".into()), RibbonLane::Fixed(20.0)),
                RibbonEnd::new("t0", Some("t1".into()), RibbonLane::Fixed(80.0)),
                mode,
                Color::from_rgb8(255, 0, 0),
            )
            .with_width(4.0)
            .with_weight(Some("w".into())),
        ),
    )
}

/// Two links: a wide one over the plot's left half and a narrow one on
/// the right.
fn show(chart: &mut PageChart, mode: RibbonMode) -> Config {
    for (id, data) in [
        ("s0", [10.0, 80.0]),
        ("s1", [30.0, 82.0]),
        ("t0", [20.0, 85.0]),
        ("t1", [40.0, 87.0]),
        ("w", [7.0, 9.0]),
    ] {
        chart.register_column_f64(id, &data).unwrap();
    }
    let mut config: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    config.legend.visible = false;
    for axis in [&mut config.bottom_x, &mut config.left_y] {
        axis.min = 0.0;
        axis.max = 100.0;
    }
    config.picked_data = None;
    chart
        .set_config_json(&serde_json::to_string(&config).unwrap())
        .unwrap();
    chart
        .set_series_json(&serde_json::to_string(&vec![ribbons(mode)]).unwrap())
        .unwrap();
    serde_json::from_str(&chart.get_config_json().unwrap()).unwrap()
}

/// Canvas pixels of a data point.
fn at(config: &Config, x: f64, y: f64) -> (f32, f32) {
    let plot = config.data_area().unwrap().0;
    let tx = (x - config.bottom_x.min) / (config.bottom_x.max - config.bottom_x.min);
    let ty = (y - config.left_y.min) / (config.left_y.max - config.left_y.min);
    (
        (f64::from(plot.x) + tx * f64::from(plot.width)) as f32,
        (f64::from(plot.y) + (1.0 - ty) * f64::from(plot.height)) as f32,
    )
}

/// The RGBA pixels of a PNG, decoded by the browser.
async fn rgba(source: &wasm_bindgen::JsValue) -> Vec<u8> {
    let read: js_sys::Function = js_sys::eval(
        r#"(async (source) => {
  const bitmap = await createImageBitmap(new Blob([source], { type: 'image/png' }),
    { premultiplyAlpha: 'none', colorSpaceConversion: 'none' });
  const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
  const g = canvas.getContext('2d');
  g.drawImage(bitmap, 0, 0);
  return new Uint8Array(g.getImageData(0, 0, bitmap.width, bitmap.height).data.buffer);
})"#,
    )
    .unwrap()
    .dyn_into()
    .unwrap();
    let promise: js_sys::Promise = read
        .call1(&wasm_bindgen::JsValue::NULL, source)
        .unwrap()
        .dyn_into()
        .unwrap();
    let bytes = wasm_bindgen_futures::JsFuture::from(promise).await.unwrap();
    js_sys::Uint8Array::new(&bytes).to_vec()
}

fn red(pixels: &[u8]) -> usize {
    pixels
        .chunks_exact(4)
        .filter(|p| p[3] > 180 && p[0] > 180 && p[1] < 80 && p[2] < 80)
        .count()
}

/// Bands and strokes draw at 1x and 2x, pick where they are drawn, report
/// their columns and step.
#[wasm_bindgen_test(async)]
async fn ribbons_draw_pick_report_and_step() {
    for mode in [RibbonMode::Band, RibbonMode::Stroke] {
        let mut chart = PageChart::create(canvas()).await.unwrap();
        let config = show(&mut chart, mode);
        chart.first_frame_ready().await.unwrap();
        assert!(chart.frame_complete(), "{mode:?}");

        // The document round trip.
        let read: Vec<SeriesConfig> =
            serde_json::from_str(&chart.get_series_json().unwrap()).unwrap();
        assert_eq!(read, vec![ribbons(mode)]);

        let mut inked = [0; 2];
        for (k, scale) in [1.0f32, 2.0].into_iter().enumerate() {
            let png = chart.export_png(scale).await.unwrap();
            inked[k] = red(&rgba(&png.into()).await);
            assert!(inked[k] > 50, "{mode:?} at {scale}x: {}", inked[k]);
        }
        assert!(inked[1] > inked[0] * 3, "{mode:?}: 2x has about 4x the ink");

        // The typed pick at the first link's centre, and between the links.
        let (px, py) = at(&config, 25.0, 50.0);
        let picked = support::value(&chart.pick_data(px, py, 4.0).await.unwrap());
        assert_eq!(picked["kind"], "histogram_bin", "{mode:?}: {picked}");
        assert_eq!(picked["series_id"], "links");
        assert_eq!(picked["bin_index"], 0, "{mode:?}: {picked}");
        let (px, py) = at(&config, 60.0, 50.0);
        assert!(
            chart.pick_data(px, py, 2.0).await.unwrap().is_undefined(),
            "{mode:?}"
        );

        // The details of the second link, and a step back to the first.
        select(&mut chart, "links", 1);
        let selected = details(&mut chart).await;
        assert_eq!(selected["index"], 1, "{selected}");
        assert_eq!(selected["source_start"], 80.0);
        assert_eq!(selected["source_end"], 82.0);
        assert_eq!(selected["target_start"], 85.0);
        assert_eq!(selected["target_end"], 87.0);
        assert_eq!(selected["source_lane"], 20.0);
        assert_eq!(selected["target_lane"], 80.0);
        assert_eq!(selected["weight"], 9.0);
        assert!(chart.step_selection(-1, 0).unwrap());
        assert_eq!(details(&mut chart).await["index"], 0);
    }
}

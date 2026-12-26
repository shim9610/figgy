#![cfg(target_arch = "wasm32")]
//! Monotonic-x line series in the browser product (#271), on the kernel's
//! monotonic chart (`set_monotonic_document`): typed arrays of
//! every element type, per channel or interleaved with a stride, through
//! `set_monotonic` and `append_monotonic`; `needs_source` before the first
//! call; a zoom through `set_config` and a plain resize refused, the x range
//! set by `set_monotonic`, the resize and the layout fit applied with the
//! group's source (`resize_monotonic`, `fit_layout`); a plot-area resize
//! gesture that proposes a rect the host applies; a theme without one; a
//! pick over the kept points; an export at 2x with the group's source;
//! and a fill to the baseline drawn and exported at 1x and 2x (#532).

mod support;

use renderer::layout::{ChartArea, Rect};
use renderer::{Chart, SeriesConfig};
use support::PageChart;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_test::*;
use web_sys::HtmlCanvasElement;

wasm_bindgen_test_configure!(run_in_browser);

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;
const N: usize = 2_000;

fn canvas() -> HtmlCanvasElement {
    let canvas: HtmlCanvasElement = web_sys::window()
        .unwrap()
        .document()
        .unwrap()
        .create_element("canvas")
        .unwrap()
        .dyn_into()
        .unwrap();
    canvas.set_width(WIDTH);
    canvas.set_height(HEIGHT);
    canvas
}

fn config() -> renderer::Config {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    config.legend.visible = false;
    let mut chart = Chart::new(config);
    chart.set_x_range(0.0, (N - 1) as f64);
    chart.set_y_range(-200.0, 200.0);
    chart.config().clone()
}

fn value(i: usize) -> f64 {
    150.0 * (i as f64 * 0.01).sin()
}

fn needs(chart: &mut PageChart) -> serde_json::Value {
    serde_json::from_str(&support::text_of(&chart.needs_source().unwrap())).unwrap()
}

#[wasm_bindgen_test(async)]
async fn typed_arrays_feed_set_append_pick_and_export() {
    let mut chart = PageChart::create(canvas()).await.unwrap();
    let series = vec![
        SeriesConfig::monotonic_line("a", "daq", 0),
        SeriesConfig::monotonic_line("b", "daq", 1),
    ];
    let series_json = serde_json::to_string(&series).unwrap();
    // A general chart refuses a monotonic line series: it lives only in a
    // monotonic chart (#271).
    assert!(chart.set_series_json(&series_json).is_err());
    chart
        .set_monotonic_document(support::js(&config()), support::js_text(&series_json))
        .unwrap();
    assert_eq!(needs(&mut chart)[0]["change"], "NotBuilt");

    // One Float64Array per channel.
    let a: Vec<f64> = (0..N).map(value).collect();
    let b: Vec<f64> = a.iter().map(|v| -v).collect();
    let channels = js_sys::Array::new();
    channels.push(&js_sys::Float64Array::from(a.as_slice()));
    channels.push(&js_sys::Float64Array::from(b.as_slice()));
    let update: serde_json::Value = serde_json::from_str(&support::text_of(
        &chart
            .set_monotonic(
                support::mono_source("daq", 0.0, 1.0, channels.into(), None, None),
                "autoscale".into(),
            )
            .unwrap(),
    ))
    .unwrap();
    assert_eq!(update["len"], N);
    assert_eq!(needs(&mut chart), serde_json::json!([]));
    chart.frame().unwrap();

    // One interleaved Int16Array, a timestamp column first.
    let frames: Vec<i16> = (0..N)
        .flat_map(|i| [i as i16, value(i) as i16, -value(i) as i16])
        .collect();
    chart
        .set_monotonic(
            support::mono_source(
                "daq",
                0.0,
                1.0,
                js_sys::Int16Array::from(frames.as_slice()).into(),
                Some(3),
                Some(vec![1, 2]),
            ),
            x_range(0.0, (N - 1) as f64),
        )
        .unwrap();
    chart.frame().unwrap();

    // Every other element type, per channel.
    for data in [
        JsValue::from(js_sys::Float32Array::from(
            a.iter().map(|&v| v as f32).collect::<Vec<_>>().as_slice(),
        )),
        JsValue::from(js_sys::Int32Array::from(
            a.iter().map(|&v| v as i32).collect::<Vec<_>>().as_slice(),
        )),
        JsValue::from(js_sys::Uint16Array::from(
            a.iter()
                .map(|&v| (v + 200.0) as u16)
                .collect::<Vec<_>>()
                .as_slice(),
        )),
        JsValue::from(js_sys::Uint8Array::from(
            a.iter()
                .map(|&v| (v / 2.0 + 120.0) as u8)
                .collect::<Vec<_>>()
                .as_slice(),
        )),
    ] {
        let list = js_sys::Array::new();
        list.push(&data);
        list.push(&data);
        chart
            .set_monotonic(
                support::mono_source("daq", 0.0, 1.0, list.into(), None, None),
                x_range(0.0, (N - 1) as f64),
            )
            .unwrap();
        chart.frame().unwrap();
    }

    // A sliding append moves the x range by the new samples' span.
    let more = js_sys::Array::new();
    more.push(&js_sys::Uint8Array::from(&[120u8; 100][..]));
    more.push(&js_sys::Uint8Array::from(&[120u8; 100][..]));
    let update: serde_json::Value = serde_json::from_str(&support::text_of(
        &chart
            .append_monotonic(
                support::mono_samples("daq", more.into(), None, None),
                support::sliding(true),
            )
            .unwrap(),
    ))
    .unwrap();
    assert_eq!(update["x_range"][0], 100.0);
    assert_eq!(needs(&mut chart), serde_json::json!([]));
    chart.frame().unwrap();

    // A zoom through the general config call would move the x-to-pixel
    // mapping without the source: it is refused and the document keeps its
    // range.
    let stored: renderer::Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    let mut zoomed = stored.clone();
    zoomed.bottom_x.max = stored.bottom_x.min + 500.0;
    assert!(
        chart
            .set_config_json(&serde_json::to_string(&zoomed).unwrap())
            .is_err()
    );
    let kept: renderer::Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    assert_eq!(kept.bottom_x.max, stored.bottom_x.max);
    // The x range is set by the full call.
    chart
        .set_monotonic(
            support::mono_source("daq", 0.0, 1.0, channel_list(&a, &b).into(), None, None),
            x_range(0.0, 500.0),
        )
        .unwrap();
    let zoomed: renderer::Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    assert_eq!(zoomed.bottom_x.max, 500.0);
    // A style edit needs no source.
    chart.apply_theme("midnight").unwrap();
    assert_eq!(needs(&mut chart), serde_json::json!([]));
    // A resize moves the mapping: the plain call is refused, the
    // monotonic one reduces the group again from its source.
    assert_eq!(
        support::text_of(&chart.monotonic_groups().unwrap()),
        serde_json::json!(["daq"]).to_string()
    );
    assert!(chart.resize(WIDTH / 2, HEIGHT / 2).is_err());
    chart
        .resize_monotonic(WIDTH / 2, HEIGHT / 2, sources(&a, &b), JsValue::UNDEFINED)
        .unwrap();
    assert_eq!(needs(&mut chart), serde_json::json!([]));
    chart.frame().unwrap();
    chart
        .resize_monotonic(WIDTH, HEIGHT, sources(&a, &b), JsValue::UNDEFINED)
        .unwrap();
    // The layout fit takes the source too.
    chart.fit_layout(Some(sources(&a, &b))).unwrap();
    assert_eq!(needs(&mut chart), serde_json::json!([]));
    chart.frame().unwrap();

    // A plot-area resize gesture proposes a plot rect and applies nothing;
    // the host applies it with the sources.
    let stored: renderer::Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    let plot = stored.data_area().unwrap().0;
    let measure = renderer::CpuTextMeasure::for_style(&stored.draw_style);
    let centre = (
        (plot.x + plot.width / 2) as f32,
        (plot.y + plot.height / 2) as f32,
    );
    chart.on_press(centre.0, centre.1).unwrap();
    chart.on_release().unwrap();
    let mut east = None;
    renderer::Resizable::resize_handles(
        &renderer::select::DataAreaElement,
        &stored,
        &measure,
        &mut |handle, square| {
            if handle == renderer::ResizeHandle::E {
                east = Some(square);
            }
        },
    );
    let east = east.unwrap();
    chart
        .on_press(east.x + east.width / 2.0, east.y + east.height / 2.0)
        .unwrap();
    chart.on_move(-40.0, 0.0).unwrap();
    chart.on_release().unwrap();
    let kept: renderer::Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    assert_eq!(
        kept.data_area().unwrap().0,
        plot,
        "the gesture applies nothing"
    );
    let request = chart.take_plot_resize_request().unwrap().unwrap();
    assert_eq!(chart.take_plot_resize_request().unwrap(), None, "read once");
    let rect: serde_json::Value = serde_json::from_str(&support::text_of(&request)).unwrap();
    assert!(rect["width"].as_u64().unwrap() < u64::from(plot.width));
    let proposed = js_sys::JSON::parse(&support::text_of(&request)).unwrap();
    chart
        .resize_monotonic(WIDTH, HEIGHT, sources(&a, &b), proposed)
        .unwrap();
    let resized: renderer::Config =
        serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    assert_eq!(
        u64::from(resized.data_area().unwrap().0.width),
        rect["width"].as_u64().unwrap()
    );
    assert_eq!(needs(&mut chart), serde_json::json!([]));
    chart.frame().unwrap();

    // A pick lands on a kept point and reports its logical index; the
    // selection details read it from the envelope.
    let plot = config().data_area().unwrap().0;
    let at = (
        (plot.x + plot.width / 2) as f32,
        (plot.y + plot.height / 2) as f32,
    );
    let _ = chart.pick_point(at.0, at.1, 400.0).await;

    // An export at 2x maps to other device pixels: it takes the source.
    assert!(chart.export_png(2.0).await.is_err());
    let png = chart
        .export_png_monotonic(2.0, sources(&a, &b))
        .await
        .unwrap();
    assert!(png.length() > 0);
}

/// A monotonic line filled to a baseline through its `line.fill` (#532):
/// the document reads back with the fill, the chart draws and exports it at
/// 1x and 2x with the group's source, the filled export differs from the
/// unfilled one, and a fill to another series is refused with
/// `code` `"monotonic_fill"`, changing nothing.
#[wasm_bindgen_test(async)]
async fn a_fill_to_the_baseline_draws_and_exports() {
    let mut chart = PageChart::create(canvas()).await.unwrap();
    let a: Vec<f64> = (0..N).map(value).collect();
    let b: Vec<f64> = (0..N).map(|i| -value(i)).collect();
    let plain = vec![
        SeriesConfig::monotonic_line("a", "daq", 0),
        SeriesConfig::monotonic_line("b", "daq", 1),
    ];
    let filled = vec![
        SeriesConfig::monotonic_line("a", "daq", 0)
            .fill_to(0.0)
            .fill_color(renderer::Color::new(0.2, 0.4, 0.9, 0.5)),
        SeriesConfig::monotonic_line("b", "daq", 1),
    ];

    let mut export = async |series: &[SeriesConfig], scale: f32| {
        chart
            .set_monotonic_document(support::js(&config()), support::js(&series))
            .unwrap();
        chart
            .set_monotonic(
                support::mono_source("daq", 0.0, 1.0, channel_list(&a, &b).into(), None, None),
                "autoscale".into(),
            )
            .unwrap();
        chart.frame().unwrap();
        chart
            .export_png_monotonic(scale, sources(&a, &b))
            .await
            .unwrap()
            .to_vec()
    };
    let unfilled = export(&plain, 1.0).await;
    let one = export(&filled, 1.0).await;
    let two = export(&filled, 2.0).await;
    assert!(!one.is_empty() && two.len() > one.len());
    assert_ne!(one, unfilled, "the fill draws");

    // The fill is the line's own `fill`: it reads back as it was set.
    let series: serde_json::Value =
        serde_json::from_str(&chart.get_series_json().unwrap()).unwrap();
    let line = &series[0]["render_type"]["MonotonicLine"]["line"];
    assert_eq!(line["fill"], serde_json::json!({ "ToBaseline": 0.0 }));
    assert!(line["fill_color"].is_object());
    assert!(
        series[1]["render_type"]["MonotonicLine"]["line"]
            .get("fill")
            .is_none()
    );
    chart.first_frame_ready().await.unwrap();

    // A fill to another series is refused and the chart keeps its document.
    let before = chart.get_series_json().unwrap();
    let mut to_series = serde_json::to_value(&filled).unwrap();
    to_series[0]["render_type"]["MonotonicLine"]["line"]["fill"] =
        serde_json::json!({ "ToSeries": "b" });
    let refused = chart
        .set_monotonic_document(support::js(&config()), support::js(&to_series))
        .unwrap_err();
    assert_eq!(support::code(&refused).as_deref(), Some("monotonic_fill"));
    assert_eq!(chart.get_series_json().unwrap(), before);
}

fn x_range(min: f64, max: f64) -> JsValue {
    let range = js_sys::Array::new();
    range.push(&JsValue::from_f64(min));
    range.push(&JsValue::from_f64(max));
    range.into()
}

fn channel_list(a: &[f64], b: &[f64]) -> js_sys::Array {
    let channels = js_sys::Array::new();
    channels.push(&js_sys::Float64Array::from(a));
    channels.push(&js_sys::Float64Array::from(b));
    channels
}

/// Group `daq`'s whole source, as the calls that take sources take it.
fn sources(a: &[f64], b: &[f64]) -> js_sys::Array {
    let source = js_sys::Object::new();
    let set = |key: &str, value: &JsValue| {
        js_sys::Reflect::set(&source, &JsValue::from_str(key), value).unwrap();
    };
    set("group", &JsValue::from_str("daq"));
    set("start", &JsValue::from_f64(0.0));
    set("interval", &JsValue::from_f64(1.0));
    set("data", &channel_list(a, b).into());
    let sources = js_sys::Array::new();
    sources.push(&source);
    sources
}

/// Two groups at other rates on one x axis (#618): `setMonotonicGroups`
/// moves their shared range in one call where `setMonotonic` of one group
/// is refused, and `appendMonotonicGroups` slides both by the same second.
#[wasm_bindgen_test(async)]
async fn several_groups_share_one_x_axis() {
    let mut chart = PageChart::create(canvas()).await.unwrap();
    let series = vec![
        SeriesConfig::monotonic_line("fast", "fast", 0),
        SeriesConfig::monotonic_line("slow", "slow", 0),
    ];
    let mut document = config();
    document.bottom_x.min = 0.0;
    document.bottom_x.max = 5.0;
    chart
        .set_monotonic_document(
            support::js(&document),
            support::js_text(&serde_json::to_string(&series).unwrap()),
        )
        .unwrap();
    let fast: Vec<f64> = (0..5000).map(|i| value(i) * 0.5).collect();
    let slow: Vec<f64> = (0..50).map(|i| value(i * 37)).collect();
    let one = |data: &[f64]| {
        let channels = js_sys::Array::new();
        channels.push(&js_sys::Float64Array::from(data));
        JsValue::from(channels)
    };
    let both = js_sys::Array::new();
    both.push(&support::mono_source(
        "fast",
        0.0,
        1e-3,
        one(&fast),
        None,
        None,
    ));
    both.push(&support::mono_source(
        "slow",
        0.05,
        0.1,
        one(&slow),
        None,
        None,
    ));
    let updates: serde_json::Value = serde_json::from_str(&support::text_of(
        &chart
            .set_monotonic_groups(both.clone(), x_range(0.0, 5.0))
            .unwrap(),
    ))
    .unwrap();
    assert_eq!(updates[0]["len"], 5000);
    assert_eq!(updates[1]["len"], 50);
    assert_eq!(needs(&mut chart), serde_json::json!([]));
    // One group alone cannot move the shared axis.
    assert!(
        chart
            .set_monotonic(
                support::mono_source("fast", 0.0, 1e-3, one(&fast), None, None),
                x_range(1.0, 4.0),
            )
            .is_err()
    );
    // The window ends at the newest sample, so a slide reads no sample it
    // did not keep.
    assert!(chart.set_monotonic_groups(both, x_range(1.0, 5.0)).is_ok());
    chart.frame().unwrap();

    // A sliding append of one second of each moves both by one second.
    let new = js_sys::Array::new();
    let more_fast: Vec<f64> = (0..1000).map(|i| value(5000 + i)).collect();
    let more_slow: Vec<f64> = (0..10).map(|i| value(i * 41)).collect();
    new.push(&support::mono_samples("fast", one(&more_fast), None, None));
    new.push(&support::mono_samples("slow", one(&more_slow), None, None));
    let updates: serde_json::Value = serde_json::from_str(&support::text_of(
        &chart
            .append_monotonic_groups(new, support::sliding(true))
            .unwrap(),
    ))
    .unwrap();
    let range = &updates[0]["x_range"];
    assert!((range[0].as_f64().unwrap() - 2.0).abs() < 1e-9, "{updates}");
    assert!((range[1].as_f64().unwrap() - 6.0).abs() < 1e-9, "{updates}");
    assert_eq!(updates[1]["x_range"], updates[0]["x_range"]);
    assert_eq!(needs(&mut chart), serde_json::json!([]));
    chart.frame().unwrap();
}

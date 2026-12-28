//! Helpers the browser tests share: canvas setup, timer turns, JSON
//! readers, the WebGPU renderer and device lookups. Each test binary
//! includes this module with `mod support;` and uses what it needs.
#![allow(dead_code)]

mod page_chart;
mod page_chart_steps;
#[cfg(feature = "radial")]
mod page_radial;
pub use page_chart::PageChart;
#[allow(unused_imports)]
pub use page_chart_steps::*;
#[cfg(feature = "radial")]
#[allow(unused_imports)]
pub use page_radial::*;
use renderer::config::{DataSelectionsConfig, PickedDataRef};
use renderer::gpu::{create_instance, request_adapter, request_device};
use renderer::{Config, DataRenderType, Renderer, RendererDevice, SeriesConfig};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::HtmlCanvasElement;

pub fn canvas_480x320() -> HtmlCanvasElement {
    let canvas: HtmlCanvasElement = web_sys::window()
        .unwrap()
        .document()
        .unwrap()
        .create_element("canvas")
        .unwrap()
        .dyn_into()
        .unwrap();
    canvas.set_width(480);
    canvas.set_height(320);
    canvas
}

pub fn canvas_480x360() -> HtmlCanvasElement {
    let canvas: HtmlCanvasElement = web_sys::window()
        .unwrap()
        .document()
        .unwrap()
        .create_element("canvas")
        .unwrap()
        .dyn_into()
        .unwrap();
    canvas.set_width(480);
    canvas.set_height(360);
    canvas
}

pub fn canvas_800x500() -> web_sys::HtmlCanvasElement {
    let document = web_sys::window()
        .expect("window")
        .document()
        .expect("document");
    let canvas = document
        .create_element("canvas")
        .expect("canvas element")
        .dyn_into::<web_sys::HtmlCanvasElement>()
        .expect("HtmlCanvasElement");
    canvas.set_width(800);
    canvas.set_height(500);
    canvas
}

pub fn canvas_320x240() -> web_sys::HtmlCanvasElement {
    let document = web_sys::window().unwrap().document().unwrap();
    let canvas = document
        .create_element("canvas")
        .unwrap()
        .dyn_into::<web_sys::HtmlCanvasElement>()
        .unwrap();
    canvas.set_width(320);
    canvas.set_height(240);
    canvas
}

/// One timer turn of 20 ms.
pub async fn turn() {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        web_sys::window()
            .unwrap()
            .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 20)
            .unwrap();
    });
    JsFuture::from(promise).await.unwrap();
}

pub fn json(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

/// A value the API returned (#499: an object, an array, `null` or
/// `undefined`) as JSON.
pub fn value(value: &JsValue) -> serde_json::Value {
    if value.is_undefined() {
        return serde_json::Value::Null;
    }
    let text = js_sys::JSON::stringify(value).unwrap().as_string().unwrap();
    serde_json::from_str(&text).unwrap()
}

/// `value` as the object a call takes (#499).
pub fn js(value: &impl serde::Serialize) -> JsValue {
    js_sys::JSON::parse(&serde_json::to_string(value).unwrap()).unwrap()
}

/// The JSON text `text` as the object a call takes.
pub fn js_text(text: &str) -> JsValue {
    js_sys::JSON::parse(text).unwrap()
}

/// Register or replace a line series of `width` over two registered
/// columns, labelled `label` when it is not empty: what the removed
/// `add_line_series` did, through `setSeries` (#499).
pub fn add_line(
    chart: &mut PageChart,
    id: &str,
    x: &str,
    y: &str,
    width: f32,
    label: &str,
) -> Result<(), JsValue> {
    let mut series: Vec<SeriesConfig> = serde_json::from_str(&chart.get_series_json()?).unwrap();
    let mut line = SeriesConfig::line(id, x, y).width(width.max(0.5));
    let index = series.iter().position(|s| s.series_id == id);
    let color = renderer::ColorCycle::Balanced
        .colors()
        .get(index.unwrap_or(series.len()) % 10)
        .copied()
        .unwrap();
    line = line.color(color);
    match index {
        Some(index) => series[index] = line,
        None => series.push(line),
    }
    chart.set_series_json(&serde_json::to_string(&series).unwrap())?;
    if !label.is_empty() {
        chart.set_series_label(id, label)?;
    }
    Ok(())
}

/// A value a call returned as JSON text.
pub fn text_of(value: &JsValue) -> String {
    js_sys::JSON::stringify(value).unwrap().as_string().unwrap()
}

pub fn rect(value: &serde_json::Value) -> [f64; 4] {
    let n = |i: usize| value[i].as_f64().unwrap();
    [n(0), n(1), n(2), n(3)]
}

pub fn code(error: &JsValue) -> Option<String> {
    js_sys::Reflect::get(error, &JsValue::from_str("code"))
        .ok()
        .and_then(|code| code.as_string())
}

pub async fn details(chart: &mut PageChart) -> serde_json::Value {
    value(&chart.selection_details().await.unwrap())
}

pub fn select(chart: &mut PageChart, series_id: &str, bin_index: usize) {
    let mut config: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    config.picked_data =
        Some(
            DataSelectionsConfig::new().with_refs(vec![PickedDataRef::HistogramBin {
                source_id: None,
                series_id: series_id.into(),
                bin_index,
                half: None,
            }]),
        );
    chart
        .set_config_json(&serde_json::to_string(&config).unwrap())
        .unwrap();
}

pub fn series(id: &str, x: &str, y: &str, render_type: DataRenderType) -> SeriesConfig {
    SeriesConfig::new(id, x, y, render_type)
}

pub fn column(data: Vec<f64>) -> Vec<f64> {
    data
}

pub async fn renderer() -> Renderer {
    let instance = create_instance();
    let adapter = request_adapter(&instance)
        .await
        .expect("Chrome/Dawn must expose a WebGPU adapter");
    let (device, queue) = request_device(&adapter)
        .await
        .expect("Chrome/Dawn must create a WebGPU device");
    Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Bgra8Unorm,
        4 * 1024 * 1024,
    )
    .expect("renderer initialization failed")
}

pub fn raw_device_method(device: &wgpu::webgpu::GpuDevice, name: &str) -> js_sys::Function {
    js_sys::Reflect::get(device.as_ref(), &JsValue::from_str(name))
        .expect("GPUDevice method lookup failed")
        .dyn_into()
        .expect("GPUDevice property was not a function")
}

/// The streaming limits object of `configureStreaming` (#499).
pub fn limits(
    max_active_charts: u32,
    max_in_flight_chunks: u32,
    max_columns_per_chunk: u32,
    max_chunk_input_bytes: f64,
    max_in_flight_gpu_bytes: f64,
) -> JsValue {
    js(&serde_json::json!({
        "maxActiveCharts": max_active_charts,
        "maxInFlightChunks": max_in_flight_chunks,
        "maxColumnsPerChunk": max_columns_per_chunk,
        "maxChunkInputBytes": max_chunk_input_bytes,
        "maxInFlightGpuBytes": max_in_flight_gpu_bytes,
    }))
}

/// A monotonic source object (#499): `{ group, start, interval, data,
/// stride?, columns? }`.
pub fn mono_source(
    group: &str,
    start: f64,
    interval: f64,
    data: JsValue,
    stride: Option<u32>,
    columns: Option<Vec<u32>>,
) -> JsValue {
    let source = mono_samples(group, data, stride, columns);
    set(&source, "start", JsValue::from_f64(start));
    set(&source, "interval", JsValue::from_f64(interval));
    source
}

/// The new samples of `appendMonotonic`: `{ group, data, stride?, columns? }`.
pub fn mono_samples(
    group: &str,
    data: JsValue,
    stride: Option<u32>,
    columns: Option<Vec<u32>>,
) -> JsValue {
    let samples: JsValue = js_sys::Object::new().into();
    set(&samples, "group", JsValue::from_str(group));
    set(&samples, "data", data);
    if let Some(stride) = stride {
        set(&samples, "stride", JsValue::from(stride));
    }
    if let Some(columns) = columns {
        set(
            &samples,
            "columns",
            js_sys::Uint32Array::from(columns.as_slice()).into(),
        );
    }
    samples
}

/// `appendMonotonic`'s options.
pub fn sliding(sliding: bool) -> JsValue {
    js(&serde_json::json!({ "sliding": sliding }))
}

fn set(object: &JsValue, key: &str, value: JsValue) {
    js_sys::Reflect::set(object, &JsValue::from_str(key), &value).unwrap();
}

/// `richTextFromTex(tex, { fontSize, font, color })` with the positional
/// arguments of the earlier call.
pub fn tex(
    tex: &str,
    font_size: f32,
    font: &str,
    r: f32,
    g: f32,
    b: f32,
    a: f32,
) -> Result<JsValue, JsValue> {
    figgy::rich_text_from_tex(
        tex,
        js(&serde_json::json!({
            "fontSize": font_size,
            "font": font,
            "color": { "r": r, "g": g, "b": b, "a": a },
        })),
    )
}

/// `beginColumnUpload`'s column object (#499).
pub fn upload_spec(
    id: &str,
    length: f64,
    encoding: &str,
    source_revision: Option<f64>,
    max_chunk_bytes: f64,
) -> JsValue {
    js(&serde_json::json!({
        "id": id,
        "length": length,
        "encoding": encoding,
        "sourceRevision": source_revision,
        "maxChunkBytes": max_chunk_bytes,
    }))
}

/// `ColumnTransaction.stage`'s column object (#499).
pub fn stage_spec(id: &str, length: f64, encoding: &str, source_revision: Option<f64>) -> JsValue {
    js(&serde_json::json!({
        "id": id,
        "length": length,
        "encoding": encoding,
        "sourceRevision": source_revision,
    }))
}

/// A `{ x, y, width, height }` rect object.
pub fn area(x: u32, y: u32, width: u32, height: u32) -> JsValue {
    js(&serde_json::json!({ "x": x, "y": y, "width": width, "height": height }))
}

/// A `{ r, g, b, a }` colour object; a non-finite component stays one.
pub fn color(r: f32, g: f32, b: f32, a: f32) -> JsValue {
    let color: JsValue = js_sys::Object::new().into();
    for (key, value) in [("r", r), ("g", g), ("b", b), ("a", a)] {
        set(&color, key, JsValue::from_f64(f64::from(value)));
    }
    color
}

macro_rules! legacy_text_calls {
    ($($convert:ident, $set:ident => $kernel_convert:ident, $kernel_set:ident;)*) => {
        $(
            /// The converter on JSON text, as tables of the three families
            /// take it: the document and options as text, the result as text.
            pub fn $convert(json: &str, options: Option<String>) -> Result<String, JsValue> {
                figgy::$kernel_convert(js_text(json), options.map(|o| js_text(&o)))
                    .map(|value| text_of(&value))
            }

            /// The chart's document setter on JSON text.
            pub fn $set(
                chart: &mut PageChart,
                json: &str,
                options: Option<String>,
            ) -> Result<String, JsValue> {
                chart
                    .$kernel_set(js_text(json), options.map(|o| js_text(&o)))
                    .map(|value| text_of(&value))
            }
        )*
    };
}

legacy_text_calls! {
    convert_categorical, set_categorical => convert_categorical_document, set_categorical_document;
    convert_boxplot, set_boxplot => convert_boxplot_document, set_boxplot_document;
    convert_radar, set_radar => convert_radar_document, set_radar_document;
}

/// An argument that is either a value or a plain string: `text` read as
/// JSON when it is JSON, the string itself otherwise (a theme scope such as
/// `"base"`, an export background such as `"document"`).
pub fn arg(text: &str) -> JsValue {
    js_sys::JSON::parse(text).unwrap_or_else(|_| JsValue::from_str(text))
}

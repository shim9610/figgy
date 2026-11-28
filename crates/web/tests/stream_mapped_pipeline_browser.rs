#![cfg(target_arch = "wasm32")]

mod support;

use renderer::{
    Chart, Color, DataRenderType, RegisteredChartDrawItem, Renderer, RendererDevice, SeriesConfig,
    data_config::{
        DataErrorBarPointStyleConfig, DataErrorBarPointStyleOverride, DataErrorBarStyleConfig,
        DataScatterPointStyleConfig, DataScatterPointStyleOverride, DataScatterStyleConfig,
        ErrorRef, ScatterShape,
    },
    default,
    gpu::{create_instance, request_adapter, request_device},
    layout::{ChartArea, Rect},
};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_test::*;

wasm_bindgen_test_configure!(run_in_browser);

fn gpu_method(device: &wgpu::webgpu::GpuDevice, name: &str) -> js_sys::Function {
    js_sys::Reflect::get(device.as_ref(), &JsValue::from_str(name))
        .expect("GPUDevice method lookup failed")
        .dyn_into()
        .expect("GPUDevice method is not a function")
}

async fn validation_error(device: &wgpu::Device) -> Option<String> {
    let raw = device.as_webgpu().expect("browser WebGPU backend required");
    let promise = gpu_method(raw, "popErrorScope")
        .call0(raw.as_ref())
        .expect("popErrorScope failed")
        .unchecked_into::<js_sys::Promise>();
    let error = JsFuture::from(promise).await.expect("error scope rejected");
    if error.is_null() || error.is_undefined() {
        None
    } else {
        Some(
            js_sys::Reflect::get(&error, &JsValue::from_str("message"))
                .ok()
                .and_then(|value| value.as_string())
                .unwrap_or_else(|| format!("{error:?}")),
        )
    }
}

#[wasm_bindgen_test(async)]
async fn dawn_accepts_mapped_scatter_and_errorbar_entries() {
    let instance = create_instance();
    let adapter = request_adapter(&instance)
        .await
        .expect("Chrome WebGPU adapter required");
    let (device, queue) = request_device(&adapter)
        .await
        .expect("Chrome WebGPU device required");
    let mut renderer = Renderer::try_new(
        RendererDevice::new(device.clone(), queue.clone()).expect("figgy poll thread"),
        wgpu::TextureFormat::Bgra8Unorm,
        4096,
    )
    .expect("renderer creation failed");
    for (id, values) in [
        ("x", vec![0.2, 0.4, 0.6, 0.8]),
        ("y", vec![0.3, 0.7, 0.5, 0.2]),
        ("e", vec![0.1; 4]),
        ("scatter-index", vec![0.0, 1.0, 0.0, 1.0]),
        ("error-index", vec![1.0, 0.0, 1.0, 0.0]),
    ] {
        renderer
            .add_column(id, &values)
            .expect("browser column upload failed");
    }
    let mut config = default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: 320,
        height: 240,
    });
    let series = SeriesConfig {
        series_id: "browser-mapped".into(),
        source_id: None,
        label: None,
        x_column: "x".into(),
        y_column: "y".into(),
        z_column: None,
        render_type: DataRenderType::Xy(renderer::data_config::XySeries {
            scatter: Some(
                DataScatterStyleConfig::new()
                    .with_point_color(Color::BLACK)
                    .with_point_shape(ScatterShape::CircleFilled)
                    .with_point_size(7.0)
                    .with_point_style_table(Some(vec![DataScatterPointStyleConfig::default()]))
                    .with_point_style_index_column(Some("scatter-index".into()))
                    .with_point_style_overrides(Some(vec![DataScatterPointStyleOverride {
                        index: 2,
                        style: DataScatterPointStyleConfig::default(),
                    }]))
                    .with_point_color_map(None)
                    .with_point_size_map(None),
            ),
            line: None,
            errors: Some(renderer::data_config::ErrorBars {
                x: Some(ErrorRef::Symmetric { column: "e".into() }),
                y: None,
                style: DataErrorBarStyleConfig::new()
                    .with_error_bar_color(Color::BLACK)
                    .with_error_bar_width(2.0)
                    .with_error_bar_cap_size(5.0)
                    .with_cap_width(2.0)
                    .with_error_bar_style_table(Some(vec![DataErrorBarPointStyleConfig::default()]))
                    .with_error_bar_style_index_column(Some("error-index".into()))
                    .with_error_bar_style_overrides(Some(vec![DataErrorBarPointStyleOverride {
                        index: 2,
                        style: DataErrorBarPointStyleConfig::default(),
                    }])),
            }),
            stem: None,
        }),
    };
    let chart_id = renderer
        .register_chart(config.clone(), vec![series])
        .expect("mapped chart registration failed");
    let mut view = renderer
        .create_chart_view(
            &Chart::new(config.clone()),
            config.chart_area.0,
            renderer::ViewOptions::new(),
        )
        .expect("chart view creation failed");
    let raw = device.as_webgpu().expect("browser WebGPU backend required");
    gpu_method(raw, "pushErrorScope")
        .call1(raw.as_ref(), &JsValue::from_str("validation"))
        .expect("pushErrorScope failed");
    renderer
        .prepare_registered(&mut [RegisteredChartDrawItem {
            chart_id,
            view: &mut view,
        }])
        .expect("mapped chart preparation failed");
    let error = validation_error(&device).await;
    assert!(
        error.is_none(),
        "Chrome/Dawn rejected mapped pipelines: {error:?}"
    );
}

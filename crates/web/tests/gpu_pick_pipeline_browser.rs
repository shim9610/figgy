#![cfg(target_arch = "wasm32")]

use renderer::{
    Color, DataRenderType, DataScatterStyleConfig, GpuPickRequest, Renderer, RendererDevice,
    ScatterShape, SeriesConfig, StreamlineSeries,
    config::DrawStyle,
    data::Column,
    default,
    gpu::{create_instance, request_adapter_async, request_device_async},
    layout::{ChartArea, Rect},
};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_test::*;
use web_sys::HtmlCanvasElement;

mod support;
use support::raw_device_method;

wasm_bindgen_test_configure!(run_in_browser);

fn push_validation_scope(device: &wgpu::Device) {
    let raw = device
        .as_webgpu()
        .expect("browser test requires the WebGPU backend");
    raw_device_method(raw, "pushErrorScope")
        .call1(raw.as_ref(), &JsValue::from_str("validation"))
        .expect("GPUDevice.pushErrorScope failed");
}

async fn pop_error_scope(device: &wgpu::Device) -> Option<String> {
    let raw = device
        .as_webgpu()
        .expect("browser test requires the WebGPU backend");
    let promise = raw_device_method(raw, "popErrorScope")
        .call0(raw.as_ref())
        .expect("GPUDevice.popErrorScope failed")
        .unchecked_into::<js_sys::Promise>();
    let error = JsFuture::from(promise)
        .await
        .expect("GPUDevice.popErrorScope rejected");
    if error.is_null() || error.is_undefined() {
        return None;
    }
    let message = js_sys::Reflect::get(&error, &JsValue::from_str("message"))
        .ok()
        .and_then(|value| value.as_string())
        .unwrap_or_else(|| format!("{error:?}"));
    Some(message)
}

fn canvas(width: u32, height: u32) -> HtmlCanvasElement {
    let document = web_sys::window()
        .expect("window")
        .document()
        .expect("document");
    let canvas = document
        .create_element("canvas")
        .expect("canvas element")
        .dyn_into::<HtmlCanvasElement>()
        .expect("HtmlCanvasElement");
    canvas.set_width(width);
    canvas.set_height(height);
    canvas
}

#[wasm_bindgen_test(async)]
async fn raw_figgy_prewarm_is_idempotent_and_pick_reuses_it() {
    let mut chart = figgy::FiggyChart::create(canvas(400, 400))
        .await
        .expect("raw chart creation failed");
    chart
        .register_column_f32("raw-pick-x", &[0.0, 1.0, 2.0])
        .expect("x-column registration failed");
    chart
        .register_column_f32("raw-pick-y", &[0.0, 1.0, 2.0])
        .expect("y-column registration failed");
    chart
        .add_line_series("raw-series", "raw-pick-x", "raw-pick-y", 2.0, "raw")
        .expect("line registration failed");

    let mut config: renderer::Config =
        serde_json::from_str(&chart.get_config().expect("raw config serialization failed"))
            .expect("raw config JSON failed to parse");
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: 100,
        height: 100,
    });
    config.chart_title.top_margin = 0.0;
    for axis in [
        &mut config.top_x,
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ] {
        axis.out_margin = 0.0;
        axis.major_tick_length = 0.0;
    }
    for axis in [&mut config.top_x, &mut config.bottom_x] {
        axis.min = 0.0;
        axis.max = 2.0;
    }
    for axis in [&mut config.left_y, &mut config.right_y] {
        axis.min = 0.0;
        axis.max = 2.0;
    }
    assert_eq!(
        config.data_area().expect("explicit raw data area").0,
        config.chart_area.0
    );
    chart
        .set_config(&serde_json::to_string(&config).expect("raw config serialization failed"))
        .expect("raw config update failed");
    chart.resize(100, 100).expect("raw chart resize failed");
    // A pick hits the ink the chart's frames drew (#381).
    chart.series_ready().await.expect("raw chart draws");

    chart
        .prewarm_gpu_picking()
        .await
        .expect("first raw picker prewarm failed");
    chart
        .prewarm_gpu_picking()
        .await
        .expect("idempotent raw picker prewarm failed");
    // The first draw fits the margins to the tick labels; the line's
    // middle datum is the centre of the data area it drew in.
    let [x, y] = data_area_centre(&chart);
    let picked = chart
        .pick_point(x, y, 2.0)
        .await
        .expect("raw pick failed")
        .as_string()
        .expect("known line point was not picked");
    let picked: serde_json::Value =
        serde_json::from_str(&picked).expect("raw pick payload was not JSON");
    assert_eq!(picked["series_id"], "raw-series");
    assert_eq!(picked["point_index"], 1);

    // Releasing the unused GPU memory keeps the drawn chart's ink masks:
    // after it, a frame (which has nothing to redraw) and the same pick
    // still hit the datum (#381).
    chart
        .release_unused_gpu_memory()
        .await
        .expect("unused memory release failed");
    chart.frame().expect("frame after the release failed");
    let picked = chart
        .pick_point(x, y, 2.0)
        .await
        .expect("pick after the release failed")
        .as_string()
        .expect("a pick after the release resolves to JSON");
    let picked: serde_json::Value =
        serde_json::from_str(&picked).expect("pick payload after the release was not JSON");
    assert_eq!(picked["series_id"], "raw-series", "{picked}");
    assert_eq!(picked["point_index"], 1, "{picked}");
}

/// A streamline series goes through the wrapper whole: `set_series` /
/// `get_series` round-trip it byte for byte, it draws, and `pick_point`
/// on its line names the vertex the GPU pick resolves.
#[wasm_bindgen_test(async)]
async fn streamline_series_round_trip_and_pick_through_the_wrapper() {
    // Created at a size the default layout fits (its margins need 152 px
    // across); the config below shrinks the chart to 100 x 100 without them.
    let mut chart = figgy::FiggyChart::create(canvas(400, 400))
        .await
        .expect("chart creation failed");
    chart
        .register_column_f32("sl-x", &[0.0, 1.0, 2.0, f32::NAN, 0.0, 2.0])
        .expect("x-column registration failed");
    chart
        .register_column_f32("sl-y", &[1.0, 1.0, 1.0, f32::NAN, 0.2, 0.2])
        .expect("y-column registration failed");
    let series = vec![SeriesConfig {
        series_id: "flow".into(),
        source_id: None,
        label: None,
        x_column: "sl-x".into(),
        y_column: "sl-y".into(),
        z_column: None,
        render_type: DataRenderType::Streamlines(StreamlineSeries {
            line: renderer::DataLineStyleConfig::default().with_line_width(2.0),
            arrows: Some(renderer::StreamlineArrows::default()),
            color_map: None,
        }),
    }];
    let json = serde_json::to_string(&series).expect("series serialization failed");
    chart
        .set_series(&json)
        .expect("streamline registration failed");
    assert_eq!(chart.get_series().expect("series read failed"), json);

    let mut config: renderer::Config =
        serde_json::from_str(&chart.get_config().expect("config serialization failed"))
            .expect("config JSON failed to parse");
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: 100,
        height: 100,
    });
    config.chart_title.top_margin = 0.0;
    for axis in [
        &mut config.top_x,
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ] {
        axis.out_margin = 0.0;
        axis.major_tick_length = 0.0;
        axis.min = 0.0;
        axis.max = 2.0;
    }
    chart
        .set_config(&serde_json::to_string(&config).expect("config serialization failed"))
        .expect("config update failed");
    chart.resize(100, 100).expect("chart resize failed");
    // A pick hits the ink the chart's frames drew (#381).
    chart.series_ready().await.expect("chart draws");
    chart
        .prewarm_gpu_picking()
        .await
        .expect("picker prewarm failed");
    // The first streamline runs along y = 1, the middle of the data area
    // the first draw fitted to the tick labels.
    let [x, y] = data_area_centre(&chart);
    let picked = chart
        .pick_point(x, y, 2.0)
        .await
        .expect("pick failed")
        .as_string()
        .expect("the streamline's middle vertex was not picked");
    let picked: serde_json::Value =
        serde_json::from_str(&picked).expect("pick payload was not JSON");
    assert_eq!(picked["series_id"], "flow");
    assert_eq!(picked["point_index"], 1);
}

#[wasm_bindgen_test(async)]
async fn chrome_dawn_creates_and_executes_gpu_pick_pipeline_without_validation_error() {
    let instance = create_instance();
    let adapter = request_adapter_async(&instance)
        .await
        .expect("Chrome/Dawn must expose a WebGPU adapter");
    let (device, queue) = request_device_async(&adapter)
        .await
        .expect("Chrome/Dawn must create a WebGPU device");
    let mut renderer = Renderer::try_new(
        RendererDevice::new(device.clone(), queue.clone()).expect("figgy poll thread"),
        wgpu::TextureFormat::Bgra8Unorm,
        2 * 1024 * 1024,
    )
    .expect("renderer initialization failed");

    let point_count = 65_537usize;
    for id in ["browser-direct-x", "browser-direct-y"] {
        renderer
            .add_column(
                id,
                &Column {
                    data: vec![0.0_f32],
                },
            )
            .expect("browser direct-scan column upload failed");
    }
    renderer
        .add_column(
            "browser-pick-x",
            &Column {
                data: (0..point_count).map(|index| index as f32).collect(),
            },
        )
        .expect("browser pick x-column upload failed");
    renderer
        .add_column(
            "browser-pick-y",
            &Column {
                data: vec![5.0_f32; point_count],
            },
        )
        .expect("browser pick y-column upload failed");

    let scatter = || {
        DataScatterStyleConfig::new()
            .with_point_color(Color::BLACK)
            .with_point_shape(ScatterShape::CircleFilled)
            // The 65,537 points span 100 px. Keep the radius below neighbour
            // spacing so only the exact centre point joins the zero-distance tie.
            .with_point_size(0.0002)
            .with_point_style_table(None)
            .with_point_style_index_column(None)
            .with_point_style_overrides(None)
            .with_point_color_map(None)
            .with_point_size_map(None)
    };
    let series = vec![
        SeriesConfig {
            source_id: Some("browser-direct-source".into()),
            series_id: "browser-direct-series".into(),
            label: None,
            x_column: "browser-direct-x".into(),
            y_column: "browser-direct-y".into(),
            z_column: None,
            render_type: DataRenderType::Xy(renderer::data_config::XySeries {
                scatter: Some(scatter()),
                line: None,
                errors: None,
                stem: None,
            }),
        },
        SeriesConfig {
            source_id: Some("browser-source".into()),
            series_id: "browser-series".into(),
            label: None,
            x_column: "browser-pick-x".into(),
            y_column: "browser-pick-y".into(),
            z_column: None,
            render_type: DataRenderType::Xy(renderer::data_config::XySeries {
                scatter: Some(scatter()),
                line: None,
                errors: None,
                stem: None,
            }),
        },
    ];

    let mut config = default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: 100,
        height: 100,
    });
    config.chart_title.top_margin = 0.0;
    for axis in [
        &mut config.top_x,
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ] {
        axis.out_margin = 0.0;
        axis.major_tick_length = 0.0;
    }
    for axis in [&mut config.top_x, &mut config.bottom_x] {
        axis.min = 0.0;
        axis.max = (point_count - 1) as f64;
    }
    for axis in [&mut config.left_y, &mut config.right_y] {
        axis.min = 0.0;
        axis.max = 10.0;
    }
    config.draw_style = DrawStyle::Precise;
    assert_eq!(
        config.data_area().expect("explicit data area").0,
        config.chart_area.0
    );
    let chart_id = renderer
        .register_chart(config, series)
        .expect("chart registration failed");
    // A pick hits the ink the chart's on-screen prepare drew (#381).
    let stored = renderer.chart_config(chart_id).expect("stored").clone();
    let mut view = renderer
        .create_chart_view(&renderer::Chart::new(stored.clone()), stored.chart_area.0)
        .expect("chart view");
    renderer
        .prepare_registered(&mut [renderer::RegisteredChartDrawItem {
            chart_id,
            view: &mut view,
        }])
        .expect("on-screen prepare");

    push_validation_scope(&device);
    renderer
        .enable_gpu_picking()
        .expect("GPU picker pipeline preparation failed");
    let validation_error = pop_error_scope(&device).await;
    assert!(
        validation_error.is_none(),
        "Chrome/Dawn rejected the GPU pick pipeline: {validation_error:?}"
    );

    push_validation_scope(&device);
    renderer
        .prepare_gpu_picking_for_chart(chart_id)
        .expect("browser chart pick registry preparation failed");
    let picked = renderer
        .pick_chart(
            chart_id,
            GpuPickRequest {
                canvas_position_px: [50.0, 50.0],
                display_panel_px: Rect {
                    x: 0,
                    y: 0,
                    width: 100,
                    height: 100,
                },
                display_scale: 1.0,
                max_distance_px: 0.0,
            },
        )
        .expect("browser pick submission failed")
        .resolve()
        .await
        .expect("browser pick readback failed")
        .expect("known visible point was not picked");
    let execution_error = pop_error_scope(&device).await;

    assert!(
        execution_error.is_none(),
        "Chrome/Dawn rejected GPU pick execution: {execution_error:?}"
    );
    assert_eq!(picked.source_id.as_deref(), Some("browser-source"));
    assert_eq!(picked.series_id, "browser-series");
    assert_eq!(picked.point_index, point_count / 2);
    assert_eq!(picked.distance_px, 0.0);
}

/// The centre of the chart's data area in canvas pixels, as drawn.
fn data_area_centre(chart: &figgy::FiggyChart) -> [f32; 2] {
    let area: serde_json::Value =
        serde_json::from_str(&chart.data_area_rect().expect("data area read failed"))
            .expect("data area JSON failed to parse");
    let rect = &area["canvas"];
    let at = |i: usize| rect[i].as_f64().expect("data area rect") as f32;
    [at(0) + at(2) * 0.5, at(1) + at(3) * 0.5]
}

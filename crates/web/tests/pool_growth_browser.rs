#![cfg(target_arch = "wasm32")]

//! Column pool growths in a browser (#869). The browser learns that a
//! buffer could not be created only when the error scope around it resolves,
//! later than the call. A growth the device could not hold used to be taken
//! as made: the old buffer was dropped with every column in it. The pool now
//! keeps its last confirmed buffer until the growths are known to be valid,
//! returns to it when one is not, and the next call names the columns to
//! register again. Growths that fit, several in one synchronous run, work as
//! before.

use renderer::config::Config;
use renderer::data_config::{DataScatterStyleConfig, ScatterShape, XySeries};
use renderer::{Color, DataRenderType, SeriesConfig};
use support::PageChart;
use wasm_bindgen::JsValue;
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

/// Where the chrome of `config` places `(x, y)`, in canvas pixels.
fn at(config: &Config, x: f64, y: f64) -> (f32, f32) {
    let area = config.data_area().unwrap().0;
    let fx = renderer::layout::axis_fraction(x, &config.bottom_x, area.width as f32);
    let fy = renderer::layout::axis_fraction(y, &config.left_y, area.height as f32);
    (
        area.x as f32 + area.width as f32 * fx,
        area.y as f32 + area.height as f32 * (1.0 - fy),
    )
}

/// The pool's capacity in bytes, from the GPU memory status.
fn pool_capacity(chart: &mut PageChart) -> f64 {
    let status = support::value(&chart.gpu_memory_status().unwrap());
    status["pool"]["capacity_bytes"].as_f64().unwrap()
}

/// Resolve after `ms` milliseconds: the browser's error scopes resolve in
/// the meantime, as they do between a host's calls.
async fn pause(ms: i32) {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        let set_timeout: js_sys::Function =
            js_sys::Reflect::get(&js_sys::global(), &JsValue::from_str("setTimeout"))
                .unwrap()
                .into();
        set_timeout
            .call2(&JsValue::NULL, &resolve, &JsValue::from(ms))
            .unwrap();
    });
    wasm_bindgen_futures::JsFuture::from(promise).await.unwrap();
}

/// A chart of three markers on 0..4 axes, drawn, and where point 1 is.
async fn scatter() -> (PageChart, (f32, f32)) {
    let mut chart = PageChart::create(canvas()).await.unwrap();
    chart.register_column_f64("x", &[1.0, 2.0, 3.0]).unwrap();
    chart.register_column_f64("y", &[3.0, 1.0, 2.0]).unwrap();
    chart
        .set_series_json(&serde_json::to_string(&vec![markers()]).unwrap())
        .unwrap();
    let mut config: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    for axis in [&mut config.bottom_x, &mut config.left_y] {
        axis.min = 0.0;
        axis.max = 4.0;
    }
    config.picked_data = None;
    chart
        .set_config_json(&serde_json::to_string(&config).unwrap())
        .unwrap();
    chart.frame().unwrap();
    chart.series_ready().await.unwrap();
    let config: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    let point = at(&config, 2.0, 1.0);
    (chart, point)
}

async fn picks_point_one(chart: &mut PageChart, (px, py): (f32, f32)) {
    let picked = support::value(&chart.pick_data(px, py, 4.0).await.unwrap());
    assert_eq!(picked["kind"], "point", "{picked}");
    assert_eq!(picked["point_index"], 1, "{picked}");
}

#[wasm_bindgen_test(async)]
async fn two_growths_in_one_synchronous_run_keep_every_column() {
    let (mut chart, point) = scatter().await;
    picks_point_one(&mut chart, point).await;
    let start = pool_capacity(&mut chart);

    // Two growths with no pause between them: the second starts while the
    // first is still being checked.
    let a = vec![0.25f32; 12 << 20];
    chart.register_column_f32("a", &a).unwrap();
    let after_a = pool_capacity(&mut chart);
    let b = vec![0.75f32; 24 << 20];
    chart.register_column_f32("b", &b).unwrap();
    let after_b = pool_capacity(&mut chart);
    assert!(
        start < after_a && after_a < after_b,
        "{start} {after_a} {after_b}"
    );
    chart.frame().unwrap();
    picks_point_one(&mut chart, point).await;

    // Once the checks resolve, the growths are confirmed and nothing is
    // reported.
    pause(200).await;
    chart.frame().unwrap();
    picks_point_one(&mut chart, point).await;
    assert_eq!(pool_capacity(&mut chart), after_b);
}

#[wasm_bindgen_test(async)]
async fn a_growth_the_device_cannot_hold_keeps_the_resident_columns() {
    let (mut chart, point) = scatter().await;
    picks_point_one(&mut chart, point).await;

    // 256 MiB columns until the pool cannot grow: on Chromium's SwiftShader
    // the growth to 1 GiB is accepted by the call and refused by the device.
    let big = vec![0.5f32; 64 << 20];
    let mut registered = Vec::new();
    // The capacity before the newest registration: where a failed growth
    // for it returns.
    let mut before = pool_capacity(&mut chart);
    let mut reported = None;
    for i in 0..8 {
        let id = format!("big{i}");
        let capacity = pool_capacity(&mut chart);
        if let Err(error) = chart.register_column_f32(&id, &big) {
            // The registration after a failed growth settles it and reports
            // it; one past the device's buffer limit is refused at once.
            let error = format!("{error:?}");
            if error.contains("column pool growth") {
                reported = Some(error);
            }
            break;
        }
        registered.push(id);
        before = capacity;
        // A pause lets the growth's checks resolve before the next call,
        // which settles it.
        pause(200).await;
        match chart.frame() {
            Ok(()) => {}
            Err(error) => {
                reported = Some(format!("{error:?}"));
                break;
            }
        }
    }
    assert!(!registered.is_empty());

    // The next call reports the failed growth once, names the columns that
    // are gone, and the pool is back on its last confirmed buffer.
    if reported.is_none() {
        // No call has settled the pool yet: the next one does.
        pause(200).await;
        if let Err(error) = chart.frame() {
            reported = Some(format!("{error:?}"));
        }
    }
    let reported = reported.expect("the failed growth is reported");
    console_log!("{reported}");
    assert!(reported.contains("column pool growth"), "{reported}");
    let lost = registered.last().unwrap();
    // Only the column written into the failed buffer is gone.
    assert!(reported.contains(&format!("[{lost}]")), "{reported}");
    assert_eq!(pool_capacity(&mut chart), before);

    // The columns resident before the failed growth still draw and pick.
    chart.frame().unwrap();
    picks_point_one(&mut chart, point).await;
}

/// Register the flow column `id`: three links between four nodes.
fn register_links(chart: &mut PageChart, id: &str) {
    chart
        .page
        .register_flow(
            id,
            js_sys::Uint32Array::from(&[0u32, 1, 2][..]),
            js_sys::Uint32Array::from(&[1u32, 2, 3][..]),
            js_sys::Float64Array::from(&[1.0, 2.0, 3.0][..]),
        )
        .unwrap();
}

/// Flow columns (#854) take part in the rollback: a flow confirmed before
/// the failed growth stays resident, and one registered into the refused
/// buffer is named with the columns to register again.
#[wasm_bindgen_test(async)]
async fn a_failed_growth_keeps_confirmed_flows_and_names_the_new_one() {
    let (mut chart, point) = scatter().await;
    register_links(&mut chart, "kept");
    pause(200).await;
    chart.frame().unwrap();

    let big = vec![0.5f32; 64 << 20];
    let mut before = pool_capacity(&mut chart);
    let mut reported = None;
    let mut last = None;
    for i in 0..8 {
        let id = format!("big{i}");
        let capacity = pool_capacity(&mut chart);
        if let Err(error) = chart.register_column_f32(&id, &big) {
            let error = format!("{error:?}");
            if error.contains("column pool growth") {
                reported = Some(error);
            }
            break;
        }
        // A flow registered in the same synchronous run as the growth lands
        // in the new buffer: it is lost with it when the growth fails.
        let links = format!("links{i}");
        register_links(&mut chart, &links);
        last = Some((id, links));
        before = capacity;
        pause(200).await;
        if let Err(error) = chart.frame() {
            reported = Some(format!("{error:?}"));
            break;
        }
    }
    if reported.is_none() {
        pause(200).await;
        if let Err(error) = chart.frame() {
            reported = Some(format!("{error:?}"));
        }
    }
    let reported = reported.expect("the failed growth is reported");
    console_log!("{reported}");
    let (lost_column, lost_flow) = last.expect("one growth was accepted");
    assert!(reported.contains("column pool growth"), "{reported}");
    assert!(reported.contains(&lost_column), "{reported}");
    assert!(reported.contains(&lost_flow), "{reported}");
    assert!(!reported.contains("kept"), "{reported}");
    assert_eq!(pool_capacity(&mut chart), before);

    // The confirmed flow is still resident; the lost one is gone.
    chart.frame().unwrap();
    picks_point_one(&mut chart, point).await;
    assert!(!chart.page.remove_flow(&lost_flow).unwrap());
    assert!(chart.page.remove_flow("kept").unwrap());
}

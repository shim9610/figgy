#![cfg(target_arch = "wasm32")]
//! First-frame, later-frame and first-pick measurements of value labels
//! (#626) in a browser, recorded in `ci/shader-compilation.md`. Not a
//! `*_browser` test, so CI does not run it: build it once per scene and run
//! each build in a fresh browser.
//!
//! ```sh
//! for scene in radar-labels bars-labels radar-plain; do
//!   FIGGY_MEASURE_SCENE=$scene cargo test -p figgy --target wasm32-unknown-unknown \
//!     --test value_label_timing --no-run --message-format=json > build.jsonl
//!   for run in 1 2 3; do xvfb-run -a node ci/wasm_browser_test.cjs build.jsonl; done
//! done
//! ```
//!
//! The scenes are those of `crates/renderer/tests/value_label_measure.rs`.

use figgy::FiggyChart;
use renderer::config::{Category, TickVisibility};
use renderer::data_config::{
    BarGroups, CategoryBarDirection, CategoryBarLabels, CategoryBarMode, CategoryBarSeriesLabels,
};
use renderer::{
    CategoryBarSeries, Color, Config, DataRenderType, PolarOptions, RadarLabels,
    RadarPolygonSeries, RadarSeriesLabels, SeriesConfig,
};
use wasm_bindgen_test::*;

mod support;
use support::canvas_800x500 as canvas;

wasm_bindgen_test_configure!(run_in_browser);

fn categories(n: usize) -> std::sync::Arc<[Category]> {
    (0..n)
        .map(|i| Category::new(format!("c{i}"), format!("C{i}")))
        .collect()
}

fn scene(name: &str, mut config: Config) -> (Config, Vec<SeriesConfig>) {
    config.bottom_x.tick = TickVisibility::None;
    let radar = |id: &str, column: &str, values: &[f64], labelled: bool| {
        let mut series = RadarPolygonSeries::new(Color::from_rgb8(200, 40, 40));
        if labelled {
            series = series.with_labels(
                RadarSeriesLabels::new()
                    .with_placement(RadarLabels::Values)
                    .with_text(values.iter().map(|v| format!("{v}")).collect()),
            );
        }
        SeriesConfig::new(id, "cat", column, DataRenderType::Radar(series))
    };
    match name {
        "radar-labels" | "radar-plain" => {
            let labelled = name == "radar-labels";
            config.bottom_x.categories = Some(categories(4));
            config.set_polar(Some(
                PolarOptions::new()
                    .with_zero_angle_degrees(90.0)
                    .with_clockwise(true),
            ));
            for axis in [&mut config.left_y, &mut config.right_y] {
                axis.min = 0.0;
                axis.max = 1.0;
            }
            let series = vec![
                radar("a", "radar.a", &[0.6, 0.5, 0.7, 0.4], labelled),
                radar("b", "radar.b", &[0.3, 0.53, 0.7, 0.405], labelled),
            ];
            (config, series)
        }
        "bars-labels" => {
            config.bottom_x.categories = Some(categories(3));
            config.set_bar_groups(Some(
                BarGroups::new()
                    .with_mode(CategoryBarMode::Grouped)
                    .with_direction(CategoryBarDirection::Vertical)
                    .with_group_width(0.8)
                    .with_bar_gap(4.0),
            ));
            for axis in [&mut config.left_y, &mut config.right_y] {
                axis.min = 0.0;
                axis.max = 25.0;
            }
            let bars = |id: &str, column: &str, text: &[&str]| {
                SeriesConfig::new(
                    id,
                    "pos",
                    column,
                    DataRenderType::CategoryBars(
                        CategoryBarSeries::new(Color::from_rgb8(40, 80, 200))
                            .with_labels(
                                CategoryBarSeriesLabels::new()
                                    .with_placement(CategoryBarLabels::Outside)
                                    .with_text(text.iter().map(|t| t.to_string()).collect()),
                            )
                            .with_label_format(Default::default()),
                    ),
                )
            };
            let series = vec![
                bars("one", "one", &["10", "20", "5"]),
                bars("two", "two", &["20", "10", "15"]),
            ];
            (config, series)
        }
        other => panic!("scene {other}"),
    }
}

fn now() -> f64 {
    js_sys::eval("performance.now()").unwrap().as_f64().unwrap()
}

#[wasm_bindgen_test(async)]
async fn first_frame_and_first_pick() {
    let name = option_env!("FIGGY_MEASURE_SCENE").unwrap_or("radar-labels");
    let mut chart = FiggyChart::create(canvas()).await.unwrap();
    chart.first_frame_ready().await.unwrap();
    for (id, values) in [
        ("cat", vec![0.0, 1.0, 2.0, 3.0]),
        ("radar.a", vec![0.6, 0.5, 0.7, 0.4]),
        ("radar.b", vec![0.3, 0.53, 0.7, 0.405]),
        ("pos", vec![0.0, 1.0, 2.0]),
        ("one", vec![10.0, 20.0, 5.0]),
        ("two", vec![20.0, 10.0, 15.0]),
    ] {
        chart.register_column_f64(id, &values).unwrap();
    }
    let current: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    let mut base = renderer::default::default_config();
    base.chart_area = current.chart_area;
    let (config, series) = scene(name, base);
    // The first complete frame: `first_frame_ready` after the series is set.
    let started = now();
    chart
        .set_config_json(&serde_json::to_string(&config).unwrap())
        .unwrap();
    chart
        .set_series_json(&serde_json::to_string(&series).unwrap())
        .unwrap();
    chart.first_frame_ready().await.unwrap();
    let first_frame = now() - started;
    // A later frame: the value axis' top moved, so the labels and the
    // series are placed again with every pipeline compiled.
    let mut moved: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    for axis in [&mut moved.left_y, &mut moved.right_y] {
        axis.max *= 1.05;
    }
    let started = now();
    chart
        .set_config_json(&serde_json::to_string(&moved).unwrap())
        .unwrap();
    chart.frame().unwrap();
    chart.wait_submitted_work().await.unwrap();
    let later_frame = now() - started;
    // The picker's own pipelines (gate, reduce, nearest datum) first, so
    // the first pick's time is the series' typed kernels: the first frame
    // overlaps the picker's warm-up by a scene-dependent amount.
    let started = now();
    chart.prewarm_gpu_picking().await.unwrap();
    let picker = now() - started;
    // The first typed pick: at the middle of the plot, which runs the
    // series' value label kernel.
    let area = moved.chart_area.0;
    let started = now();
    let picked = chart
        .pick_data(
            area.x as f32 + area.width as f32 * 0.5,
            area.y as f32 + area.height as f32 * 0.4,
            6.0,
        )
        .await
        .unwrap();
    let first_pick = now() - started;
    let line = format!(
        "MEASURE scene={name} first_frame_ms={first_frame:.1} later_frame_ms={later_frame:.1} picker_ms={picker:.1} first_pick_ms={first_pick:.1} picked={}",
        !picked.is_undefined()
    );
    console_log!("{line}");
    let _ = js_sys::eval(&format!(
        "document.querySelector('#output').textContent += '\\n{line}\\n'"
    ));
}

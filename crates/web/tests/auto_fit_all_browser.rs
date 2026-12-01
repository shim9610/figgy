#![cfg(target_arch = "wasm32")]

use figgy::FiggyChart;
use wasm_bindgen_test::*;

mod support;
use support::canvas_800x500 as canvas;

wasm_bindgen_test_configure!(run_in_browser);

fn assert_close(actual: f64, expected: f64, field: &str) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "{field} = {actual}, expected {expected}"
    );
}

#[wasm_bindgen_test(async)]
async fn auto_fit_all_commits_ranges_without_a_pending_frame() {
    let mut chart = FiggyChart::create(canvas())
        .await
        .expect("FiggyChart.create");
    chart
        .register_column_f32("x", &[0.0, 1.0, 2.0, 3.0, 4.0, 5.0])
        .expect("register x");
    chart
        .register_column_f32("y", &[0.0, 1.0, 4.0, 9.0, 16.0, 25.0])
        .expect("register y");
    support::add_line(&mut chart, "s", "x", "y", 2.0, "").expect("add line series");
    chart
        .ensure_extent_engine()
        .await
        .expect("ensure_extent_engine");
    chart.auto_fit_all(0.05).await.expect("auto_fit_all");

    let cfg: serde_json::Value =
        serde_json::from_str(&chart.get_config_json().expect("get_config")).expect("config json");
    assert_close(
        cfg["bottom_x"]["min"].as_f64().unwrap(),
        -0.25,
        "bottom_x.min",
    );
    assert_close(
        cfg["bottom_x"]["max"].as_f64().unwrap(),
        5.25,
        "bottom_x.max",
    );
    assert_close(cfg["left_y"]["min"].as_f64().unwrap(), -1.25, "left_y.min");
    assert_close(cfg["left_y"]["max"].as_f64().unwrap(), 26.25, "left_y.max");

    chart.frame().expect("frame after auto_fit_all");
}

// `fit_ranges()` (#297): the one-call fit of every axis the series use,
// from the registered columns' statistics. Synchronous, needs no extent
// engine, and the next frame draws the new ranges.
#[wasm_bindgen_test(async)]
async fn fit_ranges_fits_the_axes_from_the_registered_columns() {
    let mut chart = FiggyChart::create(canvas())
        .await
        .expect("FiggyChart.create");
    let ranges = |chart: &FiggyChart| -> [f64; 4] {
        let cfg: serde_json::Value =
            serde_json::from_str(&chart.get_config_json().expect("get_config"))
                .expect("config json");
        [
            cfg["bottom_x"]["min"].as_f64().unwrap(),
            cfg["bottom_x"]["max"].as_f64().unwrap(),
            cfg["left_y"]["min"].as_f64().unwrap(),
            cfg["left_y"]["max"].as_f64().unwrap(),
        ]
    };
    let placeholder = ranges(&chart);
    // A new chart has no series: nothing to fit, nothing changes.
    chart.fit_ranges().expect("fit_ranges without series");
    assert_eq!(ranges(&chart), placeholder);

    chart
        .register_column_f32("x", &[0.0, 1.0, 2.0, 3.0, 4.0, 5.0])
        .expect("register x");
    chart
        .register_column_f32("y", &[0.0, 1.0, 4.0, 9.0, 16.0, 25.0])
        .expect("register y");
    support::add_line(&mut chart, "s", "x", "y", 2.0, "").expect("add line series");
    chart.fit_ranges().expect("fit_ranges");
    let fitted = ranges(&chart);
    for (actual, expected, field) in [
        (fitted[0], -0.25, "bottom_x.min"),
        (fitted[1], 5.25, "bottom_x.max"),
        (fitted[2], -1.25, "left_y.min"),
        (fitted[3], 26.25, "left_y.max"),
    ] {
        assert_close(actual, expected, field);
    }
    chart.frame().expect("frame after fit_ranges");
    // A second fit moves nothing.
    chart.fit_ranges().expect("fit_ranges again");
    assert_eq!(ranges(&chart), fitted);
}

#[wasm_bindgen_test(async)]
async fn contour_auto_fit_uses_the_exact_rendered_sample_lattice() {
    let mut chart = FiggyChart::create(canvas())
        .await
        .expect("FiggyChart.create");
    chart
        .register_column_f64("gx", &[-3.1, -2.9, 2.9, 3.1])
        .expect("register gx edges");
    chart
        .register_column_f64("gy", &[-2.5, -2.3, 2.3, 2.5])
        .expect("register gy edges");
    let z_ids = vec!["z0".to_owned(), "z1".to_owned(), "z2".to_owned()];
    chart
        .register_columns_f64(
            z_ids.clone(),
            &[0.0, 1.0, 2.0, 1.0, 2.0, 3.0, 2.0, 3.0, 4.0],
            3,
        )
        .expect("register 3x3 contour matrix");

    let mut config: serde_json::Value =
        serde_json::from_str(&chart.get_config_json().expect("get_config")).expect("config json");
    let mut z_axis = config["left_y"].clone();
    z_axis["min"] = serde_json::json!(0.0);
    z_axis["max"] = serde_json::json!(4.0);
    z_axis["major_spacing"] = serde_json::json!(1.0);
    config["colorbar"] = serde_json::json!({
        "visible": true,
        "side": "Right",
        "thickness_px": 18.0,
        "gap_px": 24.0,
        "length_frac": 0.75,
        "align": "Center",
        "offset_x": 0.0,
        "offset_y": 0.0,
        "colormap": "Viridis",
        "nan_color": {"r": 0.5, "g": 0.5, "b": 0.5, "a": 1.0},
        "border_color": {"r": 0.31, "g": 0.31, "b": 0.31, "a": 1.0},
        "border_width": 1.0,
        "axis": z_axis,
    });
    chart
        .set_config_json(&config.to_string())
        .expect("set contour colorbar");
    let series = serde_json::json!([{
        "series_id": "contour-fit",
        "x_column": "gx",
        "y_column": "gy",
        "render_type": {
            "Contour": {
                "matrix": {
                    "columns": z_ids,
                    "orientation": "ColumnsAreX",
                    "grid_layout": "Edges"
                },
                "contour": {
                    "levels": [2.0],
                    "line": {
                        "line_style": "Solid",
                        "line_color": {"r": 0.0, "g": 0.0, "b": 0.0, "a": 1.0},
                        "line_width": 1.5
                    }
                }
            }
        }
    }]);
    chart
        .set_series_json(&series.to_string())
        .expect("set contour series");
    chart
        .ensure_extent_engine()
        .await
        .expect("ensure extent engine");
    chart.auto_fit_all(0.0).await.expect("fit contour lattice");

    let fitted: serde_json::Value =
        serde_json::from_str(&chart.get_config_json().expect("fitted config"))
            .expect("config json");
    // Edges describe the three cells, but contours interpolate the three sample
    // points at adjacent-edge midpoints. The fit must stop at those same points.
    assert_close(
        fitted["bottom_x"]["min"].as_f64().unwrap(),
        -3.0,
        "bottom_x.min",
    );
    assert_close(
        fitted["bottom_x"]["max"].as_f64().unwrap(),
        3.0,
        "bottom_x.max",
    );
    assert_close(
        fitted["left_y"]["min"].as_f64().unwrap(),
        -2.4,
        "left_y.min",
    );
    assert_close(fitted["left_y"]["max"].as_f64().unwrap(), 2.4, "left_y.max");
}

fn range(axis: &serde_json::Value) -> (f64, f64) {
    (axis["min"].as_f64().unwrap(), axis["max"].as_f64().unwrap())
}

#[wasm_bindgen_test(async)]
async fn auto_fit_all_fits_only_the_active_layer() {
    let mut chart = FiggyChart::create(canvas())
        .await
        .expect("FiggyChart.create");
    for (id, values) in [
        ("x", [0.0, 1.0, 2.0, 3.0, 4.0]),
        ("small", [0.0, 1.0, 2.0, 3.0, 4.0]),
        ("large", [0.0, 100.0, 200.0, 300.0, 400.0]),
        ("far", [10.0, 11.0, 12.0, 13.0, 14.0]),
    ] {
        chart
            .register_column_f32(id, &values)
            .expect("register column");
    }
    support::add_line(&mut chart, "base", "x", "small", 1.0, "").expect("base series");
    support::add_line(&mut chart, "right", "x", "large", 1.0, "").expect("overlay series");
    support::add_line(&mut chart, "cell", "far", "large", 1.0, "").expect("subplot series");
    let mut config: serde_json::Value =
        serde_json::from_str(&chart.get_config_json().expect("get_config")).expect("config json");
    let cell = config.clone();
    config["overlays"] = serde_json::json!([{ "series": ["right"] }]);
    config["subplots"] = serde_json::json!([{ "config": cell, "series": ["cell"] }]);
    chart
        .set_config_json(&config.to_string())
        .expect("add an overlay and a subplot");
    chart
        .ensure_extent_engine()
        .await
        .expect("ensure_extent_engine");
    let fitted = |chart: &FiggyChart| -> serde_json::Value {
        serde_json::from_str(&chart.get_config_json().expect("get_config")).expect("config json")
    };

    // Base: the overlay's and the subplot's series do not widen the base axes.
    chart.auto_fit_all(0.0).await.expect("fit the base layer");
    let base = fitted(&chart);
    assert_eq!(range(&base["bottom_x"]), (0.0, 4.0));
    assert_eq!(range(&base["left_y"]), (0.0, 4.0));
    let overlay_before = range(&base["overlays"][0]["y_axis"]);
    let subplot_before = range(&base["subplots"][0]["config"]["left_y"]);
    assert_ne!(overlay_before, (0.0, 400.0));

    // Overlay: only its Y axis moves.
    chart
        .set_active_layer(support::js_text(
            &serde_json::json!({ "Overlay": 0 }).to_string(),
        ))
        .expect("activate the overlay");
    chart
        .auto_fit_all(0.0)
        .await
        .expect("fit the overlay layer");
    let overlay = fitted(&chart);
    assert_eq!(range(&overlay["overlays"][0]["y_axis"]), (0.0, 400.0));
    assert_eq!(range(&overlay["left_y"]), (0.0, 4.0));
    assert_eq!(range(&overlay["bottom_x"]), (0.0, 4.0));
    assert_eq!(
        range(&overlay["subplots"][0]["config"]["left_y"]),
        subplot_before
    );

    // Subplot: its own X and Y axes, from its own series.
    chart
        .set_active_layer(support::js_text(
            &serde_json::json!({ "Subplot": 0 }).to_string(),
        ))
        .expect("activate the subplot");
    chart
        .auto_fit_all(0.0)
        .await
        .expect("fit the subplot layer");
    let subplot = fitted(&chart);
    assert_eq!(
        range(&subplot["subplots"][0]["config"]["bottom_x"]),
        (10.0, 14.0)
    );
    assert_eq!(
        range(&subplot["subplots"][0]["config"]["left_y"]),
        (0.0, 400.0)
    );
    assert_eq!(range(&subplot["bottom_x"]), (0.0, 4.0));
    assert_eq!(range(&subplot["overlays"][0]["y_axis"]), (0.0, 400.0));
    chart.frame().expect("frame after the layer fits");
}

#[wasm_bindgen_test(async)]
async fn auto_fit_all_fits_a_linked_axis_to_its_whole_link_group() {
    let mut chart = FiggyChart::create(canvas())
        .await
        .expect("FiggyChart.create");
    for (id, values) in [
        ("x", [0.0, 1.0, 2.0, 3.0, 4.0]),
        ("small", [0.0, 1.0, 2.0, 3.0, 4.0]),
        ("large", [0.0, 100.0, 200.0, 300.0, 400.0]),
        ("far", [10.0, 11.0, 12.0, 13.0, 14.0]),
    ] {
        chart
            .register_column_f32(id, &values)
            .expect("register column");
    }
    support::add_line(&mut chart, "base", "x", "small", 1.0, "").expect("base series");
    support::add_line(&mut chart, "cell", "far", "large", 1.0, "").expect("subplot series");
    let mut config: serde_json::Value =
        serde_json::from_str(&chart.get_config_json().expect("get_config")).expect("config json");
    let cell = config.clone();
    // The subplot's X axis follows the parent's; its Y axis is its own.
    config["subplots"] =
        serde_json::json!([{ "config": cell, "series": ["cell"], "link_x": "Parent" }]);
    chart
        .set_config_json(&config.to_string())
        .expect("add a linked subplot");
    chart
        .ensure_extent_engine()
        .await
        .expect("ensure_extent_engine");
    let fitted = |chart: &FiggyChart| -> serde_json::Value {
        serde_json::from_str(&chart.get_config_json().expect("get_config")).expect("config json")
    };

    for layer in [
        serde_json::json!("Base"),
        serde_json::json!({ "Subplot": 0 }),
    ] {
        chart
            .set_active_layer(support::js_text(&layer.to_string()))
            .expect("activate the layer");
        chart.auto_fit_all(0.0).await.expect("fit the layer");
        let config = fitted(&chart);
        // Whichever member is active, the shared X axis spans both charts'
        // series and both charts carry it.
        assert_eq!(range(&config["bottom_x"]), (0.0, 14.0), "{layer}");
        assert_eq!(
            range(&config["subplots"][0]["config"]["bottom_x"]),
            (0.0, 14.0),
            "{layer}"
        );
    }
    // The unlinked Y axes were each fitted from their own chart's series.
    let config = fitted(&chart);
    assert_eq!(range(&config["left_y"]), (0.0, 4.0));
    assert_eq!(
        range(&config["subplots"][0]["config"]["left_y"]),
        (0.0, 400.0)
    );
    chart.frame().expect("frame after the linked fits");
}

// A stacked category-bar chart fits its value axis to the actual
// per-category stacks on the GPU (#466). A = (100, 1) and B = (1, 100) both
// stack to 101: the synchronous document fit has no readback and keeps the
// column statistics' bound (100 + 100), and `auto_fit_all` compiles the
// reduction on its first stacked fit and resolves asynchronously to 0..101.
#[wasm_bindgen_test(async)]
async fn auto_fit_all_fits_stacked_bars_to_their_actual_stacks() {
    const DOCUMENT: &str = r#"{
        "categories": [{"id": "a", "label": "A"}, {"id": "b", "label": "B"}],
        "series": [
            {"id": "first", "label": "First", "values": [100.0, 1.0],
             "color": {"r": 0.33, "g": 0.56, "b": 0.83, "a": 1.0}},
            {"id": "second", "label": "Second", "values": [1.0, 100.0],
             "color": {"r": 1.0, "g": 0.65, "b": 0.41, "a": 1.0}}
        ],
        "mode": "Stacked"
    }"#;
    let mut chart = FiggyChart::create(canvas())
        .await
        .expect("FiggyChart.create");
    chart
        .set_categorical_document(support::js_text(DOCUMENT), None)
        .expect("set_categorical_document");
    let value_axis = |chart: &FiggyChart| -> (f64, f64) {
        let cfg: serde_json::Value =
            serde_json::from_str(&chart.get_config_json().expect("get_config"))
                .expect("config json");
        (
            cfg["left_y"]["min"].as_f64().unwrap(),
            cfg["left_y"]["max"].as_f64().unwrap(),
        )
    };
    let (_, bound) = value_axis(&chart);
    assert!(bound >= 200.0, "the statistics bound, {bound}");
    // A draw compiles no reduction; the fit does.
    chart.frame().expect("frame before the fit");
    chart.auto_fit_all(0.0).await.expect("auto_fit_all");
    let (min, max) = value_axis(&chart);
    assert_close(min, 0.0, "left_y.min");
    assert_close(max, 101.0, "left_y.max");
    // A second fit reuses the reduction.
    chart.auto_fit_all(0.0).await.expect("second auto_fit_all");
    assert_close(value_axis(&chart).1, 101.0, "left_y.max again");
    chart.frame().expect("frame after auto_fit_all");
    for scale in [1.0, 2.0] {
        let png = chart.export_png(scale).await.expect("export_png");
        assert!(png.length() > 0);
    }
}

// #500: an energy-level series reads no column (its X and Y column ids are
// empty); the candidate fits and `auto_fit_all` fit its value axis to the
// energies of the levels it draws, from its SSOT, and keep the break.
#[wasm_bindgen_test(async)]
async fn energy_levels_fit_their_drawn_levels_and_keep_the_break() {
    use renderer::config::{AxisBreak, AxisBreakStyle, AxisBreaks, BreakMark};
    let mut chart = FiggyChart::create(canvas()).await.unwrap();
    let mut config: serde_json::Value =
        serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    config["bottom_x"]["categories"] = serde_json::json!([
        {"id": "S", "label": "S"},
        {"id": "P", "label": "P"}
    ]);
    config["left_y"]["min"] = serde_json::json!(-0.5);
    config["left_y"]["max"] = serde_json::json!(25.0);
    config["left_y"]["breaks"] = serde_json::to_value(
        AxisBreaks::new()
            .with_ranges(vec![AxisBreak::new(0.25, 19.6)])
            .with_style(AxisBreakStyle::Continuous)
            .with_gap_px(12.0)
            .with_mark(BreakMark::default())
            .with_frame_each_panel(false)
            .with_sizing(Default::default()),
    )
    .unwrap();
    chart.set_config_json(&config.to_string()).unwrap();
    chart
        .set_series_json(
            &serde_json::json!([{
                "series_id": "he",
                "x_column": "",
                "y_column": "",
                "render_type": {"EnergyLevels": {
                    "levels": [
                        {"id": "g", "column": "S", "energy": 0.0},
                        {"id": "a", "column": "S", "energy": 20.61577},
                        {"id": "b", "column": "P", "energy": 21.21802},
                        {"id": "c", "column": "P", "energy": 23.73609}
                    ],
                    "transitions": [{"id": "t", "lower": "a", "upper": "b"}],
                    "limits": [{"id": "ion", "energy": 24.587389011}]
                }}
            }])
            .to_string(),
        )
        .unwrap();
    chart.frame().unwrap();
    chart.first_frame_ready().await.unwrap();

    let mut wide: serde_json::Value =
        serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    let breaks = wide["left_y"]["breaks"].clone();
    assert!(breaks.is_object(), "{breaks}");
    wide["left_y"]["min"] = serde_json::json!(-100.0);
    wide["left_y"]["max"] = serde_json::json!(100.0);
    let wide = wide.to_string();
    let check = |name: &str, json: &str| {
        let config: serde_json::Value = serde_json::from_str(json).unwrap();
        let min = config["left_y"]["min"].as_f64().unwrap();
        let max = config["left_y"]["max"].as_f64().unwrap();
        assert!((min, max) != (-100.0, 100.0), "{name}: the range moved");
        assert!(min <= 0.0 && max >= 23.73609, "{name}: {min}..{max}");
        assert!(min > -5.0 && max < 30.0, "{name}: {min}..{max}");
        // Compared as the model reads them: a value that went through
        // JavaScript writes `12` where serde writes `12.0`.
        let read = |value: &serde_json::Value| -> renderer::config::AxisBreaks {
            serde_json::from_value(value.clone()).unwrap()
        };
        assert_eq!(
            read(&config["left_y"]["breaks"]),
            read(&breaks),
            "{name}: the break is kept"
        );
    };
    check(
        "fit_config",
        &support::text_of(&chart.fit_config(support::js_text(&wide), 0.05).unwrap()),
    );
    check(
        "fit_y_axes_config",
        &support::text_of(
            &chart
                .fit_y_axes_config(support::js_text(&wide), 0.05)
                .unwrap(),
        ),
    );
    chart.set_config_json(&wide).unwrap();
    chart.ensure_extent_engine().await.unwrap();
    chart.auto_fit_all(0.05).await.unwrap();
    check("auto_fit_all", &chart.get_config_json().unwrap());
    chart.frame().unwrap();
}

//! `FiggyPage.selectRegion` (#684) in the browser, run in steps the way
//! `figgy-chart.js` runs it: a box and a lasso answer exactly the rows drawn
//! inside them on a 1x and a 2x canvas; the replace, add, subtract and
//! intersect modes join a result into its `base`; a result written to
//! `rowSet` highlights exactly as the same rows uploaded by `upsertRowSet`
//! do; and the refusals (an unknown series, a series that draws no points,
//! an unknown mode, an odd number of coordinates).
#![cfg(target_arch = "wasm32")]

use renderer::layout::{ChartArea, Rect};
use renderer::{DataRenderType, HistogramSeries, SeriesConfig};
use support::PageChart;
use wasm_bindgen::JsCast;
use wasm_bindgen_test::*;

mod support;

wasm_bindgen_test_configure!(run_in_browser);

const ROWS: u32 = 200;

fn canvas(width: u32, height: u32) -> web_sys::HtmlCanvasElement {
    let canvas: web_sys::HtmlCanvasElement = web_sys::window()
        .unwrap()
        .document()
        .unwrap()
        .create_element("canvas")
        .unwrap()
        .dyn_into()
        .unwrap();
    canvas.set_width(width);
    canvas.set_height(height);
    canvas
}

/// Row `row`'s data position: a 20 x 10 grid over x 0..10, y 0..100, kept
/// clear of every region edge below.
fn point(row: u32) -> (f64, f64) {
    (
        f64::from(row % 20) * 0.5 + 0.2,
        f64::from(row / 20) * 10.0 + 4.0,
    )
}

fn rows_where(rule: impl Fn(f64, f64) -> bool) -> Vec<u32> {
    (0..ROWS)
        .filter(|&row| {
            let (x, y) = point(row);
            rule(x, y)
        })
        .collect()
}

/// A 480 x 320 document with the grid as markers (`g`) and a histogram
/// (`h`), drawn into a `width` x `height` canvas, and the map from data to
/// canvas pixels through its displayed data area.
async fn chart(
    width: u32,
    height: u32,
    highlight: Option<&str>,
) -> (PageChart, impl Fn(f64, f64) -> [f32; 2]) {
    let mut chart = PageChart::create(canvas(width, height)).await.unwrap();
    let (xs, ys): (Vec<f64>, Vec<f64>) = (0..ROWS).map(point).unzip();
    chart.register_column_f64("x", &xs).unwrap();
    chart.register_column_f64("y", &ys).unwrap();
    chart
        .register_column_f64("edges", &[0.0, 2.0, 4.0])
        .unwrap();
    chart.register_column_f64("heights", &[30.0, 60.0]).unwrap();
    set_series(&mut chart, highlight);
    let mut config: renderer::Config =
        serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: 480,
        height: 320,
    });
    config.legend.visible = false;
    config.chart_title.visible = false;
    for (axis, max) in [(&mut config.bottom_x, 10.0), (&mut config.left_y, 100.0)] {
        axis.min = 0.0;
        axis.max = max;
    }
    chart
        .set_config_json(&serde_json::to_string(&config).unwrap())
        .unwrap();
    chart.series_ready().await.unwrap();
    let fitted: renderer::Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    let (display, _, _) = renderer::display_config_for_surface(&fitted, (width, height));
    let area = display.data_area().unwrap().0;
    let px = move |x: f64, y: f64| {
        [
            area.x as f32 + (x / 10.0) as f32 * area.width as f32,
            (area.y + area.height) as f32 - (y / 100.0) as f32 * area.height as f32,
        ]
    };
    (chart, px)
}

fn set_series(chart: &mut PageChart, highlight: Option<&str>) {
    let series = vec![
        SeriesConfig::scatter("g", "x", "y").with_highlight_rows(highlight.map(Into::into)),
        SeriesConfig::new(
            "h",
            "edges",
            "heights",
            DataRenderType::Histogram(HistogramSeries::new()),
        ),
    ];
    chart
        .set_series_json(&serde_json::to_string(&series).unwrap())
        .unwrap();
}

fn flat(points: &[[f32; 2]]) -> Vec<f32> {
    points.iter().flatten().copied().collect()
}

/// A base and a result of more rows than one typed array transfer block
/// (4096 values) reach the page and come back whole: 10 000 markers on a
/// 100 x 100 grid, a base of the lower half (5 000 rows) and a box over
/// x 1..9 (8 000 rows), added.
#[wasm_bindgen_test(async)]
async fn a_base_and_a_result_past_one_transfer_block_are_read_and_written_whole() {
    const BIG: u32 = 10_000;
    let point = |row: u32| {
        (
            f64::from(row % 100) * 0.1 + 0.04,
            f64::from(row / 100) + 0.4,
        )
    };
    let rows_where = |rule: &dyn Fn(f64, f64) -> bool| -> Vec<u32> {
        (0..BIG)
            .filter(|&row| {
                let (x, y) = point(row);
                rule(x, y)
            })
            .collect()
    };
    let (mut chart, px) = chart(480, 320, None).await;
    let (xs, ys): (Vec<f64>, Vec<f64>) = (0..BIG).map(point).unzip();
    chart.update_register_column_f64("x", &xs).unwrap();
    chart.update_register_column_f64("y", &ys).unwrap();
    chart.series_ready().await.unwrap();
    let base = rows_where(&|_, y| y < 50.0);
    assert!(base.len() > 4096);
    let corners = flat(&[px(1.0, 0.0), px(9.0, 100.0)]);
    let rows = chart
        .select_region("g", &corners, "add", Some(&base), None)
        .await
        .unwrap();
    let expected = rows_where(&|x, y| (1.0..9.0).contains(&x) || y < 50.0);
    assert!(expected.len() > 2 * 4096);
    assert_eq!(rows, expected);
}

#[wasm_bindgen_test(async)]
async fn a_box_and_a_lasso_select_the_rows_drawn_inside_them_at_1x_and_2x() {
    for (width, height) in [(480, 320), (960, 640)] {
        let (mut chart, px) = chart(width, height, None).await;
        // Corners in either order: (x 2..6, y 30..70) from its lower right.
        let corners = flat(&[px(6.0, 30.0), px(2.0, 70.0)]);
        let rows = chart
            .select_region("g", &corners, "replace", None, None)
            .await
            .unwrap();
        assert_eq!(
            rows,
            rows_where(|x, y| (2.0..6.0).contains(&x) && (30.0..70.0).contains(&y)),
            "{width}x{height} box"
        );
        // A triangle below the line from (10, 0) to (0, 100).
        let triangle = flat(&[px(0.0, 0.0), px(10.0, 0.0), px(0.0, 100.0)]);
        let rows = chart
            .select_region("g", &triangle, "replace", None, None)
            .await
            .unwrap();
        let expected = rows_where(|x, y| x / 10.0 + y / 100.0 < 1.0);
        assert!(!expected.is_empty() && expected.len() < ROWS as usize);
        assert_eq!(rows, expected, "{width}x{height} lasso");
        // A box outside the data area selects nothing.
        let outside = flat(&[px(11.0, 110.0), px(12.0, 120.0)]);
        assert!(
            chart
                .select_region("g", &outside, "replace", None, None)
                .await
                .unwrap()
                .is_empty()
        );
    }
}

#[wasm_bindgen_test(async)]
async fn modes_join_the_result_into_its_base() {
    let (mut chart, px) = chart(480, 320, None).await;
    let left = flat(&[px(0.0, 100.0), px(5.0, 0.0)]);
    let low = flat(&[px(0.0, 50.0), px(10.0, 0.0)]);
    let base = chart
        .select_region("g", &left, "replace", None, None)
        .await
        .unwrap();
    assert_eq!(base, rows_where(|x, _| x < 5.0));
    let is_left = |x: f64| x < 5.0;
    let is_low = |y: f64| y < 50.0;
    for (mode, rule) in [
        (
            "replace",
            &(|_: bool, b: bool| b) as &dyn Fn(bool, bool) -> bool,
        ),
        ("add", &|a, b| a || b),
        ("subtract", &|a, b| a && !b),
        ("intersect", &|a, b| a && b),
    ] {
        let rows = chart
            .select_region("g", &low, mode, Some(&base), None)
            .await
            .unwrap();
        assert_eq!(
            rows,
            rows_where(|x, y| rule(is_left(x), is_low(y))),
            "{mode}"
        );
    }
    // Without a base, every mode answers the region's own rows.
    let rows = chart
        .select_region("g", &low, "add", None, None)
        .await
        .unwrap();
    assert_eq!(rows, rows_where(|_, y| y < 50.0));
}

#[wasm_bindgen_test(async)]
async fn a_result_written_to_a_row_set_highlights_like_the_same_rows_uploaded() {
    let (mut chart, px) = chart(480, 320, None).await;
    let plain = chart.export_png(1.0).await.unwrap().to_vec();
    let left = flat(&[px(0.0, 100.0), px(5.0, 0.0)]);
    let rows = chart
        .select_region("g", &left, "replace", None, Some("region"))
        .await
        .unwrap();
    assert_eq!(rows, rows_where(|x, _| x < 5.0));
    chart
        .page
        .upsert_row_set("uploaded", js_sys::Uint32Array::from(rows.as_slice()))
        .unwrap();
    for scale in [1.0, 2.0] {
        set_series(&mut chart, Some("region"));
        let selected = chart.export_png(scale).await.unwrap().to_vec();
        set_series(&mut chart, Some("uploaded"));
        let uploaded = chart.export_png(scale).await.unwrap().to_vec();
        assert!(selected == uploaded, "{scale}x: the row set holds the rows");
        if scale == 1.0 {
            assert!(selected != plain, "the highlight draws");
        }
    }
    // A later selection into the same row set replaces it.
    let low = flat(&[px(0.0, 50.0), px(10.0, 0.0)]);
    let rows = chart
        .select_region("g", &low, "subtract", Some(&rows), Some("region"))
        .await
        .unwrap();
    chart
        .page
        .upsert_row_set("uploaded", js_sys::Uint32Array::from(rows.as_slice()))
        .unwrap();
    set_series(&mut chart, Some("region"));
    let selected = chart.export_png(1.0).await.unwrap().to_vec();
    set_series(&mut chart, Some("uploaded"));
    let uploaded = chart.export_png(1.0).await.unwrap().to_vec();
    assert!(
        selected == uploaded,
        "the replaced row set holds the new rows"
    );
}

#[wasm_bindgen_test(async)]
async fn refused_series_and_arguments_answer_errors() {
    let (mut chart, px) = chart(480, 320, None).await;
    let all = flat(&[px(0.0, 100.0), px(10.0, 0.0)]);
    for (series, mode, points, says) in [
        ("missing", "replace", all.as_slice(), "missing"),
        ("h", "replace", all.as_slice(), "draws no points"),
        ("g", "toggle", all.as_slice(), "unknown selection mode"),
        ("g", "replace", &all[..3], "x, y pairs"),
    ] {
        let error = chart
            .select_region(series, points, mode, None, Some("refused"))
            .await
            .unwrap_err();
        let message = js_sys::Reflect::get(&error, &"message".into())
            .unwrap()
            .as_string()
            .unwrap_or_default();
        assert!(
            support::code(&error).is_some() && message.contains(says),
            "{series} {mode}: {message}"
        );
    }
    // A refused call writes no row set.
    assert!(!chart.page.remove_row_set("refused").unwrap());
    // The chart still selects after the refusals.
    assert_eq!(
        chart
            .select_region("g", &all, "replace", None, None)
            .await
            .unwrap(),
        (0..ROWS).collect::<Vec<_>>()
    );
}

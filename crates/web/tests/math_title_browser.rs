#![cfg(target_arch = "wasm32")]

//! A math title written with `rich_text_from_tex` (#45) is set through
//! `set_config`, laid out from the bundled math face (no font is
//! registered), drawn, hit and exported; a malformed tree is refused before
//! the chart changes.

use figgy::FiggyChart;
use renderer::Config;
use wasm_bindgen_test::*;

mod support;
use support::canvas_480x360 as canvas;

wasm_bindgen_test_configure!(run_in_browser);

#[wasm_bindgen_test(async)]
async fn a_math_title_draws_hits_and_exports_with_the_bundled_font() {
    let mut chart = FiggyChart::create(canvas()).await.unwrap();
    let mut config: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    let title = support::tex(
        r"$\sum_{i=1}^{n} \frac{x_i^2}{\sigma}$",
        18.0,
        "",
        0.0,
        0.0,
        0.0,
        1.0,
    )
    .unwrap();
    config.chart_title.text = serde_json::from_str(&support::text_of(&title)).unwrap();
    config.chart_title.top_margin = 64.0;
    chart
        .set_config_json(&serde_json::to_string(&config).unwrap())
        .unwrap();
    chart.frame().unwrap();

    let bounds: serde_json::Value = serde_json::from_str(&support::text_of(
        &chart.decoration_bounds("chart_title").unwrap(),
    ))
    .unwrap();
    let rect = |i: usize| bounds["rect"][i].as_f64().unwrap();
    let (x, y, w, h) = (rect(0), rect(1), rect(2), rect(3));
    assert!(w > 20.0 && h > 18.0, "{bounds}");
    let hit = chart
        .hit_test((x + w / 2.0) as f32, (y + h / 2.0) as f32)
        .unwrap();
    assert_eq!(hit.as_deref(), Some("chart_title"));

    let png = chart.export_png(2.0).await.unwrap();
    assert!(png.length() > 0);

    // A malformed tree fails at parse: the chart keeps its title.
    let json = serde_json::to_string(&config).unwrap();
    let broken = json.replacen(
        r#""math_parent":{"id":0,"slot":0}"#,
        r#""math_parent":{"id":9,"slot":0}"#,
        1,
    );
    assert!(chart.set_config_json(&broken).is_err());
    let kept: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    assert_eq!(kept.chart_title.text, config.chart_title.text);
    assert!(support::tex(r"$\frac{a}$", 12.0, "", 0.0, 0.0, 0.0, 1.0).is_err());
}

/// The text setters read their text as matplotlib reads a label (#272):
/// `$…$` spans are TeX, `\$` is a dollar sign and text whose TeX does not
/// parse is shown as written.
#[wasm_bindgen_test(async)]
async fn the_text_setters_read_dollar_spans_as_tex() {
    let mut chart = FiggyChart::create(canvas()).await.unwrap();
    let has_math =
        |text: &renderer::text::RichText| text.segments.iter().any(|s| s.math_node.is_some());
    chart.set_title(r"$\sum_i x_i$").unwrap();
    chart.set_x_title(r"$\sin(2\pi f t)$").unwrap();
    chart.set_y_title(r"Price (\$)").unwrap();
    let config: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    assert!(has_math(&config.chart_title.text));
    assert!(has_math(&config.bottom_x.title_option.text));
    assert_eq!(
        config.left_y.title_option.text.segments,
        renderer::text::rich_segments_from_text("Price ($)")
    );
    chart.frame().unwrap();
    let bounds: serde_json::Value = serde_json::from_str(&support::text_of(
        &chart.decoration_bounds("axis_title_bottom").unwrap(),
    ))
    .unwrap();
    assert!(bounds["rect"][2].as_f64().unwrap() > 10.0, "{bounds}");

    chart.set_x_title(r"$\frac{$").unwrap();
    let config: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    assert_eq!(
        config.bottom_x.title_option.text.segments,
        renderer::text::rich_segments_from_text(r"$\frac{$")
    );
}

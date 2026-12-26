#![cfg(target_arch = "wasm32")]
//! Regression tests for the pre-release sweep of the web wrapper (#468):
//!
//! - `remove_column` and `load_demo` act on the chart the kernel shows, and
//!   keep the hidden general chart's document (item 1);
//! - every streamed call refuses a monotonic chart (item 2);
//! - the general chart is placed on the surface again after a resize made
//!   while a monotonic chart was shown (item 3);
//! - `set_series` takes monotonic series before their first reduction and
//!   refuses them on the general chart with `MonotonicGeneralChart`
//!   (item 4);
//! - a monotonic chart refuses a Feynman series with `MonotonicFeynman`,
//!   so a diagram and its drags stay on the general chart (item 5);
//! - the annotation selection ends with the list it indexed (item 6);
//! - a column upload committed on another chart is closed (item 10);
//! - a non-finite clear colour component reads as 0 (item 11);
//! - a monotonic transfer chunk that cannot be allocated refuses the call
//!   (item 13);
//! - a surface past the device limit is refused and changes nothing, a
//!   non-array `columns` is refused, and a press ends a Feynman drag whose
//!   release never came (suspicions confirmed in #468).

use renderer::layout::{ChartArea, Rect};
use renderer::{Chart, Color, DataRenderType, SeriesConfig};
use renderer::{FeynmanSeries, FeynmanVertex, ParticleLine, Propagator, VertexRole};
use support::PageChart;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_test::*;
use web_sys::HtmlCanvasElement;

mod support;
use support::code;

wasm_bindgen_test_configure!(run_in_browser);

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;
const N: usize = 1_000;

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

/// A document the size of the canvas over 0..1 on both axes.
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
    chart.set_x_range(0.0, 1.0);
    chart.set_y_range(0.0, 1.0);
    chart.config().clone()
}

macro_rules! to_json {
    ($value:expr) => {
        serde_json::to_string($value).unwrap()
    };
}

fn series_of(chart: &mut PageChart) -> Vec<SeriesConfig> {
    serde_json::from_str(&chart.get_series_json().unwrap()).unwrap()
}

fn config_of(chart: &mut PageChart) -> renderer::Config {
    serde_json::from_str(&chart.get_config_json().unwrap()).unwrap()
}

fn message(error: &JsValue) -> String {
    error
        .dyn_ref::<js_sys::Error>()
        .map(|error| String::from(error.message()))
        .or_else(|| error.as_string())
        .unwrap_or_default()
}

/// The shown document as JSON, without its legend.
fn without_legend(chart: &mut PageChart) -> serde_json::Value {
    let mut value: serde_json::Value =
        serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    value.as_object_mut().unwrap().remove("legend");
    value
}

/// Whether the legend has a row whose symbol names series `id`.
fn legend_names(config: &renderer::Config, id: &str) -> bool {
    config
        .legend
        .content
        .segments
        .iter()
        .any(|segment| segment.series_id.as_deref() == Some(id))
}

fn register_xy(chart: &mut PageChart) {
    let xs: Vec<f64> = (0..16).map(|i| i as f64 / 15.0).collect();
    let ys: Vec<f64> = xs.iter().map(|x| x * x).collect();
    chart.register_column_f64("x", &xs).unwrap();
    chart.register_column_f64("y", &ys).unwrap();
}

/// Group `daq`'s whole source, one channel, as the calls that take
/// sources take it.
fn sources(values: &[f64]) -> js_sys::Array {
    let source = js_sys::Object::new();
    let set = |key: &str, value: &JsValue| {
        js_sys::Reflect::set(&source, &JsValue::from_str(key), value).unwrap();
    };
    let channels = js_sys::Array::new();
    channels.push(&js_sys::Float64Array::from(values));
    set("group", &JsValue::from_str("daq"));
    set("start", &JsValue::from_f64(0.0));
    set("interval", &JsValue::from_f64(1.0 / (N - 1) as f64));
    set("data", &channels.into());
    let list = js_sys::Array::new();
    list.push(&source);
    list
}

fn wave() -> Vec<f64> {
    (0..N)
        .map(|i| 0.5 + 0.4 * (i as f64 * 0.02).sin())
        .collect()
}

fn s_channel() -> SeriesConfig {
    let vertex = |id: &str, role| FeynmanVertex::new(id, role);
    SeriesConfig::new(
        "d",
        String::new(),
        String::new(),
        DataRenderType::Feynman(
            FeynmanSeries::new()
                .with_vertices(vec![
                    vertex("e-", VertexRole::Incoming),
                    vertex("e+", VertexRole::Incoming),
                    vertex("v1", VertexRole::Internal),
                    vertex("v2", VertexRole::Internal),
                    vertex("mu-", VertexRole::Outgoing),
                    vertex("mu+", VertexRole::Outgoing),
                ])
                .with_propagators(vec![
                    Propagator::new("p1", "e-", "v1", ParticleLine::Fermion),
                    Propagator::new("p2", "v1", "e+", ParticleLine::Fermion),
                    Propagator::new("g", "v1", "v2", ParticleLine::Photon),
                    Propagator::new("p3", "v2", "mu-", ParticleLine::Fermion),
                    Propagator::new("p4", "mu+", "v2", ParticleLine::Fermion),
                ]),
        ),
    )
}

/// A text note whose id is its text.
fn text_note(text: &str) -> String {
    let mut item = renderer::Annotation::new(renderer::AnnotationKind::Text {
        anchor: renderer::Anchor::Ratio { x: 0.4, y: 0.4 },
        text: renderer::text::RichText::plain(text, Color::BLACK, 14.0, ""),
        box_style: None,
        align: Default::default(),
        angle_degrees: None,
    });
    item.id = text.into();
    to_json!(&item)
}

// ---- item 1 ----

#[wasm_bindgen_test(async)]
async fn remove_column_edits_the_shown_monotonic_chart_and_keeps_the_general_document() {
    let mut chart = PageChart::create(canvas()).await.unwrap();
    register_xy(&mut chart);
    chart.set_config_json(&to_json!(&config())).unwrap();
    chart.set_title("GENERAL").unwrap();
    support::add_line(&mut chart, "g", "x", "y", 1.0, "general").unwrap();
    let general = config_of(&mut chart);
    assert!(legend_names(&general, "g"));
    let general_doc = without_legend(&mut chart);

    let series = vec![
        SeriesConfig::monotonic_line("m", "daq", 0),
        SeriesConfig::line("l", "x", "y"),
    ];
    chart
        .set_monotonic_document(
            support::js_text(&to_json!(&config())),
            support::js_text(&to_json!(&series)),
        )
        .unwrap();
    chart.set_title("MONO").unwrap();
    assert!(chart.set_series_label("l", "line").unwrap());
    assert!(legend_names(&config_of(&mut chart), "l"));
    let shown_doc = without_legend(&mut chart);
    assert_ne!(shown_doc, general_doc);

    // The demo draws on the general chart: refused while it is hidden.
    assert!(message(&chart.load_demo().unwrap_err()).contains("clear_monotonic_document"));

    assert!(chart.remove_column("y").unwrap());
    let shown = config_of(&mut chart);
    assert!(!legend_names(&shown, "l"), "the removed series' row goes");
    assert_eq!(
        without_legend(&mut chart),
        shown_doc,
        "the shown document is kept"
    );
    assert_eq!(
        series_of(&mut chart)
            .iter()
            .map(|s| s.series_id.as_str())
            .collect::<Vec<_>>(),
        ["m"]
    );

    chart.clear_monotonic_document().unwrap();
    let back = config_of(&mut chart);
    assert_eq!(
        without_legend(&mut chart),
        general_doc,
        "the general document is its own"
    );
    assert!(!legend_names(&back, "g"), "its legend followed its cascade");
    assert!(series_of(&mut chart).is_empty());
    chart.frame().unwrap();
    chart.load_demo().unwrap();
}

// ---- item 2 ----

#[wasm_bindgen_test(async)]
async fn every_streamed_call_refuses_a_monotonic_chart() {
    let mut chart = PageChart::create(canvas()).await.unwrap();
    chart
        .set_monotonic_document(
            support::js_text(&to_json!(&config())),
            support::js_text(&to_json!(&vec![SeriesConfig::monotonic_line(
                "m", "daq", 0
            )])),
        )
        .unwrap();
    let streamed = || {
        let list = js_sys::Array::new();
        list.push(&js_sys::Float32Array::from(&[1.0f32, 2.0][..]));
        list
    };
    let refusals: Vec<(&str, Result<(), JsValue>)> = vec![
        ("begin_streaming", chart.begin_streaming(1e6)),
        (
            "stream_step",
            chart
                .stream_step(vec!["s".into()], vec![1.0], streamed())
                .map(drop),
        ),
        (
            "auto_stream_chart_step",
            chart
                .auto_stream_chart_step(vec!["s".into()], vec![1.0], streamed())
                .map(drop),
        ),
        (
            "auto_stream_chart_request_ranges",
            chart.auto_stream_chart_request_ranges().map(drop),
        ),
        (
            "stream_selection_request_ranges",
            chart.stream_selection_request_ranges().map(drop),
        ),
        (
            "set_stream_chunk_budget",
            chart.set_stream_chunk_budget(64.0),
        ),
        (
            "register_streaming_columns",
            chart.register_streaming_columns(vec!["s".into()], vec![1.0], streamed()),
        ),
        (
            "replace_streaming_columns",
            chart.replace_streaming_columns(vec!["s".into()], vec![2.0], streamed()),
        ),
        (
            "register_streaming_column_sources",
            chart.register_streaming_column_sources(
                vec!["s".into()],
                vec![1.0],
                vec![2.0],
                vec!["f32".into()],
            ),
        ),
        (
            "demote_auto_resident_columns",
            chart.demote_auto_resident_columns(vec!["s".into()], vec![1.0], streamed()),
        ),
    ];
    for (name, result) in refusals {
        let error = result.expect_err(name);
        assert!(
            message(&error).contains("monotonic chart is not streamed"),
            "{name}: {}",
            message(&error)
        );
    }
    // Nothing was registered or started.
    assert!(chart.column_revision("s").is_none());
    chart.frame().unwrap();
}

// ---- item 3 ----

#[wasm_bindgen_test(async)]
async fn the_general_chart_is_placed_again_after_a_monotonic_resize() {
    let mut chart = PageChart::create(canvas()).await.unwrap();
    register_xy(&mut chart);
    chart.set_config_json(&to_json!(&config())).unwrap();
    support::add_line(&mut chart, "g", "x", "y", 1.0, "").unwrap();
    chart.frame().unwrap();

    let values = wave();
    chart
        .set_monotonic_document(
            support::js_text(&to_json!(&config())),
            support::js_text(&to_json!(&vec![SeriesConfig::monotonic_line(
                "m", "daq", 0
            )])),
        )
        .unwrap();
    let channels = js_sys::Array::new();
    channels.push(&js_sys::Float64Array::from(values.as_slice()));
    chart
        .set_monotonic(
            support::mono_source(
                "daq",
                0.0,
                1.0 / (N - 1) as f64,
                channels.into(),
                None,
                None,
            ),
            "autoscale".into(),
        )
        .unwrap();
    chart
        .resize_monotonic(2 * WIDTH, 2 * HEIGHT, sources(&values), JsValue::UNDEFINED)
        .unwrap();
    chart.clear_monotonic_document().unwrap();

    // The document is fitted to the 2x surface it is drawn on now.
    let rects: serde_json::Value =
        serde_json::from_str(&support::text_of(&chart.data_area_rect().unwrap())).unwrap();
    let (document, canvas) = (&rects["document"], &rects["canvas"]);
    let width = |rect: &serde_json::Value| rect[2].as_f64().unwrap();
    assert!(
        (width(canvas) - 2.0 * width(document)).abs() < 1.5,
        "{rects}"
    );
    chart.frame().unwrap();
}

// ---- item 4 ----

#[wasm_bindgen_test(async)]
async fn set_series_takes_monotonic_series_before_their_first_reduction() {
    let mut chart = PageChart::create(canvas()).await.unwrap();
    let one = vec![SeriesConfig::monotonic_line("a", "daq", 0)];
    // The general chart names the rule.
    let error = chart.set_series_json(&to_json!(&one)).unwrap_err();
    assert_eq!(code(&error).as_deref(), Some("monotonic_general_chart"));

    chart
        .set_monotonic_document(
            support::js_text(&to_json!(&config())),
            support::js_text(&to_json!(&one)),
        )
        .unwrap();
    let two = vec![
        SeriesConfig::monotonic_line("a", "daq", 0),
        SeriesConfig::monotonic_line("b", "daq", 1),
    ];
    chart.set_series_json(&to_json!(&two)).unwrap();
    assert_eq!(series_of(&mut chart).len(), 2);
    let needs: serde_json::Value =
        serde_json::from_str(&support::text_of(&chart.needs_source().unwrap())).unwrap();
    assert_eq!(needs.as_array().unwrap().len(), 2, "{needs}");
    chart.frame().unwrap();
}

// ---- item 5 and the Feynman press (suspicion) ----

#[wasm_bindgen_test(async)]
async fn a_monotonic_chart_refuses_a_feynman_series() {
    let mut chart = PageChart::create(canvas()).await.unwrap();
    let with_diagram = vec![SeriesConfig::monotonic_line("m", "daq", 0), s_channel()];
    let error = chart
        .set_monotonic_document(
            support::js_text(&to_json!(&config())),
            support::js_text(&to_json!(&with_diagram)),
        )
        .unwrap_err();
    assert_eq!(code(&error).as_deref(), Some("monotonic_feynman"));
    // Nothing was shown: the general chart is still the kernel's.
    assert_eq!(support::text_of(&chart.monotonic_groups().unwrap()), "[]");

    chart
        .set_monotonic_document(
            support::js_text(&to_json!(&config())),
            support::js_text(&to_json!(&vec![SeriesConfig::monotonic_line(
                "m", "daq", 0
            )])),
        )
        .unwrap();
    let error = chart.set_series_json(&to_json!(&with_diagram)).unwrap_err();
    assert_eq!(code(&error).as_deref(), Some("monotonic_feynman"));
    assert_eq!(series_of(&mut chart).len(), 1, "the chart keeps its series");
    chart.frame().unwrap();

    // The general chart takes the diagram.
    chart.clear_monotonic_document().unwrap();
    chart.set_config_json(&to_json!(&config())).unwrap();
    chart
        .set_series_json(&to_json!(&vec![s_channel()]))
        .unwrap();
    chart.frame().unwrap();
}

#[wasm_bindgen_test(async)]
async fn a_press_ends_a_feynman_drag_whose_release_never_came() {
    let mut chart = PageChart::create(canvas()).await.unwrap();
    chart.set_config_json(&to_json!(&config())).unwrap();
    chart
        .set_series_json(&to_json!(&vec![s_channel()]))
        .unwrap();
    chart.frame().unwrap();
    let diagram =
        |chart: &mut PageChart| series_of(chart)[0].render_type.feynman().unwrap().clone();
    // A drag moves the vertex.
    let before = diagram(&mut chart).vertices[2].at;
    assert!(chart.press_feynman("d", "feynman_vertex", 2, None).unwrap());
    chart.on_move(0.0, -20.0).unwrap();
    chart.on_release().unwrap();
    assert_ne!(diagram(&mut chart).vertices[2].at, before);

    // A press without a release, then a press on the plot: the next move
    // belongs to the new gesture.
    assert!(chart.press_feynman("d", "feynman_vertex", 3, None).unwrap());
    let held = diagram(&mut chart).vertices[3].at;
    let plot = config().data_area().unwrap().0;
    chart
        .on_press(
            (plot.x + plot.width / 2) as f32,
            (plot.y + plot.height / 2) as f32,
        )
        .unwrap();
    chart.on_move(0.0, -10.0).unwrap();
    chart.on_release().unwrap();
    assert_eq!(diagram(&mut chart).vertices[3].at, held);
    chart.frame().unwrap();
}

// ---- item 6 ----

#[wasm_bindgen_test(async)]
async fn the_annotation_selection_ends_with_the_list_it_indexed() {
    let mut chart = PageChart::create(canvas()).await.unwrap();
    chart.set_config_json(&to_json!(&config())).unwrap();
    let ids: Vec<String> = ["a", "b", "c"]
        .into_iter()
        .map(|text| {
            chart
                .add_annotation(support::js_text(&text_note(text)))
                .unwrap()
        })
        .collect();
    chart.frame().unwrap();

    // The same list keeps the selection.
    chart.select_annotation(Some(ids[2].clone())).unwrap();
    let config = chart.get_config_json().unwrap();
    chart.set_config_json(&config).unwrap();
    assert_eq!(chart.selected_annotation().unwrap(), Some(ids[2].clone()));

    // Another item at an index ends it.
    let mut swapped = config_of(&mut chart);
    assert_ne!(
        swapped.annotations.items[1].id,
        swapped.annotations.items[2].id
    );
    swapped.annotations.items.swap(1, 2);
    chart.set_config_json(&to_json!(&swapped)).unwrap();
    assert_eq!(chart.selected_annotation().unwrap(), None);
    chart.select_annotation(Some(ids[2].clone())).unwrap();

    // Another list ends it.
    let mut one = config_of(&mut chart);
    one.annotations.items.truncate(1);
    chart.set_config_json(&to_json!(&one)).unwrap();
    assert_eq!(chart.selected_annotation().unwrap(), None);
    assert!(!chart.has_selection().unwrap());
    chart.frame().unwrap();

    // A document load ends it too.
    chart.select_annotation(Some(ids[0].clone())).unwrap();
    chart
        .set_categorical_document(
            support::js_text(
                r#"{"categories": [{"id": "q1", "label": "Q1"}],
                "series": [{"id": "n", "label": "N", "values": [1.0],
                            "color": {"r": 0.3, "g": 0.5, "b": 0.8, "a": 1.0}}],
                "mode": "Grouped"}"#,
            ),
            None,
        )
        .unwrap();
    assert_eq!(chart.selected_annotation().unwrap(), None);
    chart.frame().unwrap();
}

// ---- items 10, 11 and 12 ----

#[wasm_bindgen_test(async)]
async fn an_upload_committed_on_another_chart_is_closed() {
    let mut chart = PageChart::create(canvas()).await.unwrap();
    let mut other = PageChart::create(canvas()).await.unwrap();
    let mut upload = chart
        .begin_column_upload(support::upload_spec("n", 1.0, "f64", None, 64.0))
        .unwrap();
    upload
        .push(0.0, js_sys::Float64Array::from(&[1.0][..]).into())
        .unwrap();
    let error = upload.commit(&mut other.page).unwrap_err();
    assert_eq!(code(&error).as_deref(), Some("stale"));
    assert!(!upload.is_open(), "the handle is closed either way");
    let error = upload.commit(&mut chart.page).unwrap_err();
    assert_eq!(code(&error).as_deref(), Some("upload_closed"));
}

#[wasm_bindgen_test(async)]
async fn a_non_finite_clear_colour_component_reads_as_zero() {
    let mut chart = PageChart::create(canvas()).await.unwrap();
    chart.set_config_json(&to_json!(&config())).unwrap();
    chart
        .set_clear_color(support::color(0.0, 0.0, 0.0, 1.0))
        .unwrap();
    let black = chart.export_png(1.0).await.unwrap().to_vec();
    chart
        .set_clear_color(support::color(
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            1.0,
        ))
        .unwrap();
    let read = chart.export_png(1.0).await.unwrap().to_vec();
    assert_eq!(read, black);
    chart.frame().unwrap();
}

// ---- item 13 and the monotonic `columns` (suspicion) ----

#[wasm_bindgen_test(async)]
async fn monotonic_sources_that_cannot_be_read_refuse_the_call() {
    let mut chart = PageChart::create(canvas()).await.unwrap();
    chart
        .set_monotonic_document(
            support::js_text(&to_json!(&config())),
            support::js_text(&to_json!(&vec![SeriesConfig::monotonic_line(
                "m", "daq", 0
            )])),
        )
        .unwrap();
    // A transfer chunk of 32768 values for each of 100 000 channels does
    // not fit wasm memory: the call is refused instead of lending nothing.
    let channel = js_sys::Float64Array::new_with_length(32_768);
    let channels = js_sys::Array::new();
    for _ in 0..100_000 {
        channels.push(&channel);
    }
    let error = chart
        .set_monotonic(
            support::mono_source("daq", 0.0, 1.0, channels.into(), None, None),
            "autoscale".into(),
        )
        .unwrap_err();
    assert!(
        message(&error).contains("transfer chunk"),
        "{}",
        message(&error)
    );
    let needs: serde_json::Value =
        serde_json::from_str(&support::text_of(&chart.needs_source().unwrap())).unwrap();
    assert_eq!(needs[0]["change"], "NotBuilt", "nothing was reduced");

    // `columns` is an array of frame columns; a number is refused.
    let frames = js_sys::Float64Array::from(&[0.0, 0.5, 1.0, 0.5][..]);
    let source = js_sys::Object::new();
    for (key, value) in [
        ("group", JsValue::from_str("daq")),
        ("start", JsValue::from_f64(0.0)),
        ("interval", JsValue::from_f64(1.0)),
        ("data", frames.into()),
        ("stride", JsValue::from_f64(2.0)),
        ("columns", JsValue::from_f64(1.0)),
    ] {
        js_sys::Reflect::set(&source, &JsValue::from_str(key), &value).unwrap();
    }
    let list = js_sys::Array::new();
    list.push(&source);
    let error = chart.fit_layout(Some(list)).unwrap_err();
    assert!(message(&error).contains("columns"), "{}", message(&error));
}

// ---- resize (suspicions) ----

#[wasm_bindgen_test(async)]
async fn a_surface_past_the_device_limit_is_refused_and_changes_nothing() {
    let mut chart = PageChart::create(canvas()).await.unwrap();
    chart.set_config_json(&to_json!(&config())).unwrap();
    let before = support::text_of(&chart.data_area_rect().unwrap());
    assert!(chart.resize(100_000, 100).is_err());
    // A negative JavaScript number arrives as a huge u32.
    assert!(chart.resize(u32::MAX, 100).is_err());
    assert_eq!(support::text_of(&chart.data_area_rect().unwrap()), before);
    chart.frame().unwrap();

    chart
        .set_monotonic_document(
            support::js_text(&to_json!(&config())),
            support::js_text(&to_json!(&vec![SeriesConfig::monotonic_line(
                "m", "daq", 0
            )])),
        )
        .unwrap();
    let before = support::text_of(&chart.data_area_rect().unwrap());
    assert!(
        chart
            .resize_monotonic(100_000, 100, js_sys::Array::new(), JsValue::UNDEFINED)
            .is_err()
    );
    assert_eq!(support::text_of(&chart.data_area_rect().unwrap()), before);
    chart.frame().unwrap();
}

/// Whether `code` is snake_case: lower-case words joined by underscores.
fn is_snake_case(code: &str) -> bool {
    !code.is_empty()
        && !code.starts_with('_')
        && !code.ends_with('_')
        && !code.contains("__")
        && code
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Every refusal throws an `Error` with a stable snake_case `code` (#499
/// item 1): JSON that does not parse, a rule refusal, a renderer
/// refusal, an unknown id and a malformed argument alike. Nothing throws a
/// bare string, and a rule's code is its variant name in snake case.
#[wasm_bindgen_test(async)]
async fn every_refusal_throws_an_error_with_a_snake_case_code() {
    let mut chart = PageChart::create(canvas()).await.unwrap();
    register_xy(&mut chart);
    chart.set_config_json(&to_json!(&config())).unwrap();
    let mut inverted = config();
    inverted.bottom_x.min = 5.0;
    inverted.bottom_x.max = 5.0;
    let cases = [
        (
            "config JSON",
            chart.set_config_json("not json").unwrap_err(),
            Some("json"),
        ),
        (
            "config rule",
            chart.set_config_json(&to_json!(&inverted)).unwrap_err(),
            Some("axis_bounds_order"),
        ),
        (
            "annotation JSON",
            chart
                .add_annotation(support::js_text(r#"{"kind": 5}"#))
                .unwrap_err(),
            Some("json"),
        ),
        (
            "unknown annotation",
            chart.remove_annotation("no-such-id").unwrap_err(),
            Some("not_found"),
        ),
        (
            "non-finite drag",
            chart.drag_annotation("a", f32::NAN, 0.0, None).unwrap_err(),
            Some("invalid_argument"),
        ),
        (
            "no subplot",
            chart.subplot_area(3).unwrap_err(),
            Some("subplot_index"),
        ),
        (
            "no colorbar",
            chart.set_contour_nice_levels("none", 5, false).unwrap_err(),
            Some("no_colorbar"),
        ),
        (
            "draw style mode",
            figgy::draw_style_param_specs("NoSuchMode").unwrap_err(),
            Some("invalid_argument"),
        ),
        (
            "unknown column",
            chart.auto_fit_x("missing", 0.05).unwrap_err(),
            None,
        ),
        (
            "fit padding",
            chart
                .fit_config(support::js_text(&to_json!(&config())), f64::NAN)
                .unwrap_err(),
            Some("fit_padding"),
        ),
    ];
    for (what, error, expected) in cases {
        assert!(
            error.as_string().is_none(),
            "{what}: a bare string was thrown"
        );
        assert!(
            error.is_instance_of::<js_sys::Error>(),
            "{what}: {error:?} is not an Error"
        );
        let found = code(&error).unwrap_or_else(|| panic!("{what}: the Error has no code"));
        assert!(is_snake_case(&found), "{what}: {found:?} is not snake_case");
        if let Some(expected) = expected {
            assert_eq!(found, expected, "{what}");
        }
        let message = message(&error);
        assert!(!message.is_empty(), "{what}: the Error has no message");
    }
}

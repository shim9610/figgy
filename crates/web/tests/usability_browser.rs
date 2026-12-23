//! Browser API usability (#315): a readiness handle that does not borrow
//! the chart, annotations selected by their stable id, and the families
//! `FiggyBoundedChart` opens.
#![cfg(target_arch = "wasm32")]

use figgy::{FiggyRadialChart, FiggyReadiness};
use support::PageChart;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_test::*;

mod support;
use support::{canvas_320x240 as canvas, turn};

wasm_bindgen_test_configure!(run_in_browser);

/// Make every `createRenderPipelineAsync` from now on a compile that never
/// settles, so a wait on the chart's compiles stays pending for as long as
/// the test needs it; `release_compiles` restores the browser's own.
fn hold_compiles() {
    js_sys::eval(
        r#"(() => {
  const P = GPUDevice.prototype;
  if (!P.__usabilityOriginalAsync) P.__usabilityOriginalAsync = P.createRenderPipelineAsync;
  P.createRenderPipelineAsync = function () { return new Promise(() => {}); };
})()"#,
    )
    .unwrap();
}

fn release_compiles() {
    js_sys::eval(
        r#"(() => {
  const P = GPUDevice.prototype;
  if (P.__usabilityOriginalAsync) P.createRenderPipelineAsync = P.__usabilityOriginalAsync;
})()"#,
    )
    .unwrap();
}

/// The handle's status object, through JSON (it is an object, not JSON
/// text: `stringify` is what makes it text).
fn status(readiness: &FiggyReadiness) -> serde_json::Value {
    let object = readiness.status().unwrap();
    assert!(object.is_object(), "status() is a plain object");
    let text = js_sys::JSON::stringify(&object)
        .unwrap()
        .as_string()
        .unwrap();
    serde_json::from_str(&text).unwrap()
}

/// Whether `promise` has settled, recorded on a global named `flag`.
fn watch(promise: &js_sys::Promise, flag: &str) {
    js_sys::Reflect::set(&js_sys::global(), &flag.into(), &JsValue::FALSE).unwrap();
    let mark = js_sys::Function::new_with_args(
        "p, f",
        "p.then(() => { globalThis[f] = true; }, () => { globalThis[f] = true; });",
    );
    mark.call2(&JsValue::UNDEFINED, promise, &flag.into())
        .unwrap();
}

fn flag(flag: &str) -> bool {
    js_sys::Reflect::get(&js_sys::global(), &flag.into())
        .unwrap()
        .as_bool()
        .unwrap()
}

fn error_message(error: &JsValue) -> String {
    match error.dyn_ref::<js_sys::Error>() {
        Some(error) => error.message().into(),
        None => error.as_string().unwrap_or_default(),
    }
}

/// While a readiness wait is pending the chart is not borrowed: the handle's
/// status and the chart's own calls (status, frame, resize) all work, and
/// freeing the chart ends the pending wait, and every later one, with a
/// "chart disposed" error.
#[wasm_bindgen_test(async)]
async fn a_readiness_wait_leaves_the_chart_free_and_ends_when_it_is_freed() {
    hold_compiles();
    let mut chart = PageChart::create(canvas()).await.unwrap();
    let readiness = chart.readiness();
    let pending = readiness.pipelines_ready();
    watch(&pending, "__usabilityPending");
    turn().await;
    assert!(
        !flag("__usabilityPending"),
        "the wait is pending while every compile is held"
    );

    // The handle's status, read while the wait is pending.
    let during = status(&readiness);
    assert_eq!(during["disposed"], false);
    assert!(
        during["all"]["total"].as_u64().unwrap() > 0,
        "a browser chart compiles in the background: {during}"
    );
    assert!(
        during["all"]["compiling"].as_u64().unwrap() > 0,
        "held compiles count as compiling: {during}"
    );
    assert!(during.get("frame_complete").is_none());

    // The chart itself stays usable meanwhile.
    assert!(chart.pipeline_status().unwrap().is_object());
    chart.frame().unwrap();
    chart.resize(300, 200).unwrap();
    chart.frame().unwrap();
    assert!(
        !flag("__usabilityPending"),
        "drawing and resizing do not end the wait"
    );

    // Free the chart: the pending waits end with an error.
    drop(chart);
    let ended = JsFuture::from(pending)
        .await
        .expect_err("freeing the chart ends the wait with an error");
    assert!(
        error_message(&ended).starts_with("chart disposed"),
        "{}",
        error_message(&ended)
    );
    // A wait begun after the chart was freed rejects the same way.
    let later = JsFuture::from(readiness.series_ready())
        .await
        .expect_err("a later wait rejects");
    assert!(error_message(&later).starts_with("chart disposed"));
    let after = status(&readiness);
    assert_eq!(after["disposed"], true);
    assert_eq!(after["all"]["total"], 0);
    release_compiles();
}

/// A readiness wait on a chart whose compiles run resolves once they have
/// ended; the status then counts every compile ended, and the chart's own
/// waits keep working. Freeing the handle ends nothing on the chart.
#[wasm_bindgen_test(async)]
async fn a_readiness_wait_resolves_once_the_compiles_end() {
    release_compiles();
    let mut chart = PageChart::create(canvas()).await.unwrap();
    let readiness = chart.readiness();
    JsFuture::from(readiness.pipelines_ready())
        .await
        .expect("every compile ends ready");
    let done = status(&readiness);
    assert_eq!(done["disposed"], false);
    assert_eq!(done["all"]["compiling"], 0, "{done}");
    assert_eq!(done["all"]["failed"], 0, "{done}");
    assert_eq!(done["all"]["ready"], done["all"]["total"], "{done}");
    JsFuture::from(readiness.series_ready())
        .await
        .expect("nothing the screen needs is pending");
    drop(readiness);
    chart.series_ready().await.expect("the chart's own wait");
    chart.first_frame_ready().await.expect("the first frame");
}

fn annotation(id: &str) -> String {
    let mut item = renderer::Annotation::new(renderer::AnnotationKind::Text {
        anchor: renderer::Anchor::Ratio { x: 0.4, y: 0.4 },
        text: renderer::text::RichText::plain("note", renderer::Color::BLACK, 14.0, ""),
        box_style: None,
        align: Default::default(),
    });
    item.id = id.into();
    serde_json::to_string(&item).unwrap()
}

fn ids(chart: &mut PageChart) -> Vec<String> {
    chart
        .annotation_ids()
        .unwrap()
        .iter()
        .map(|id| id.as_string().unwrap())
        .collect()
}

/// Every annotation call takes the annotation's id (#499), which stays with
/// it when an earlier item is removed and its index shifts. An item added
/// without an id takes the first free `"annotation-<n>"`; an unknown, empty
/// or shared id is refused, leaving the document and the selection as they
/// were.
#[wasm_bindgen_test(async)]
async fn an_annotation_is_addressed_by_its_stable_id() {
    let mut chart = PageChart::create(canvas()).await.unwrap();
    let added: Vec<String> = ["peak", "", "note"]
        .into_iter()
        .map(|id| {
            chart
                .add_annotation(support::js_text(&annotation(id)))
                .unwrap()
        })
        .collect();
    assert_eq!(added, ["peak", "annotation-1", "note"]);
    assert_eq!(ids(&mut chart), ["peak", "annotation-1", "note"]);

    chart.select_annotation(Some("note".into())).unwrap();
    assert_eq!(
        chart.selected_annotation().unwrap().as_deref(),
        Some("note")
    );

    // Removing an earlier item shifts the index; the id still finds it and
    // the selection follows.
    chart.remove_annotation("peak").unwrap();
    assert_eq!(ids(&mut chart), ["annotation-1", "note"]);
    assert_eq!(
        chart.selected_annotation().unwrap().as_deref(),
        Some("note")
    );

    // A replacement without an id keeps the one it replaces; a replacement
    // that takes another item's id is refused.
    chart
        .set_annotation("annotation-1", support::js_text(&annotation("")))
        .unwrap();
    assert_eq!(ids(&mut chart), ["annotation-1", "note"]);
    let code = |error: JsValue| support::code(&error);
    assert_eq!(
        chart
            .set_annotation("annotation-1", support::js_text(&annotation("note")))
            .map_err(code),
        Err(Some("duplicate_id".into()))
    );
    assert_eq!(
        chart
            .add_annotation(support::js_text(&annotation("note")))
            .map_err(code),
        Err(Some("duplicate_id".into()))
    );

    // Refusals leave the selection unchanged.
    for id in ["missing", ""] {
        assert!(chart.select_annotation(Some(id.into())).is_err(), "{id:?}");
        assert!(chart.remove_annotation(id).is_err(), "{id:?}");
        assert!(chart.drag_annotation(id, 1.0, 1.0, None).is_err(), "{id:?}");
    }
    assert_eq!(
        chart
            .select_annotation(Some("missing".into()))
            .map_err(code),
        Err(Some("not_found".into()))
    );
    assert_eq!(
        chart.selected_annotation().unwrap().as_deref(),
        Some("note")
    );

    // A document can still hold a shared id; the id calls refuse it as
    // ambiguous instead of guessing.
    let mut config: renderer::Config =
        serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    config.annotations.items[0].id = "note".into();
    chart
        .set_config_json(&serde_json::to_string(&config).unwrap())
        .unwrap();
    assert_eq!(
        chart.select_annotation(Some("note".into())).map_err(code),
        Err(Some("duplicate_id".into()))
    );

    // The ids survive a serialization round trip of the config.
    let config = chart.get_config_json().unwrap();
    chart.set_config_json(&config).unwrap();
    assert_eq!(ids(&mut chart), ["note", "note"]);
}

/// `FiggyBoundedChart` opens only the radial family; each family that moved
/// to `PageChart` is refused with the setter that opens it.
#[wasm_bindgen_test(async)]
async fn the_bounded_chart_lists_its_families() {
    let families: Vec<String> = FiggyRadialChart::supported_families()
        .iter()
        .map(|family| family.as_string().unwrap())
        .collect();
    assert_eq!(families, ["radial"]);
    for (family, setter) in [
        ("categorical", "setCategoricalDocument"),
        ("boxplot", "setBoxplotDocument"),
        ("radar", "setRadarDocument"),
    ] {
        let error = match FiggyRadialChart::create(
            canvas(),
            family,
            support::js_text("{}"),
            320,
            240,
        )
        .await
        {
            Ok(_) => panic!("{family} is not a bounded family"),
            Err(error) => error,
        };
        assert!(
            error_message(&error).contains(setter),
            "{family}: {}",
            error_message(&error)
        );
    }
}

/// A document whose annotations carry no id (one saved before ids, or a
/// config built without them) gets ids as it is set (#499), so each item
/// can be selected, dragged and removed; an item that has an id keeps it.
#[wasm_bindgen_test(async)]
async fn a_document_without_annotation_ids_stays_editable() {
    let mut chart = PageChart::create(canvas()).await.unwrap();
    let mut config: renderer::Config =
        serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    for id in ["", "annotation-1", ""] {
        config
            .annotations
            .items
            .push(serde_json::from_str(&annotation(id)).unwrap());
    }
    chart
        .set_config_json(&serde_json::to_string(&config).unwrap())
        .unwrap();
    assert_eq!(
        ids(&mut chart),
        ["annotation-2", "annotation-1", "annotation-3"]
    );

    chart
        .select_annotation(Some("annotation-3".into()))
        .unwrap();
    assert_eq!(
        chart.selected_annotation().unwrap().as_deref(),
        Some("annotation-3")
    );
    // A drag moves a drawn item.
    chart.frame().unwrap();
    chart
        .drag_annotation("annotation-2", 1.0, 1.0, None)
        .unwrap();
    chart.remove_annotation("annotation-2").unwrap();
    assert_eq!(ids(&mut chart), ["annotation-1", "annotation-3"]);

    // The ids are part of the saved document and read back unchanged.
    let saved = chart.get_config_json().unwrap();
    chart.set_config_json(&saved).unwrap();
    assert_eq!(chart.get_config_json().unwrap(), saved);
}

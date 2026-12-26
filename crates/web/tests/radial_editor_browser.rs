#![cfg(target_arch = "wasm32")]

//! The radial chart's editor calls in a real browser (#313): radial charts
//! on a chart's page (#722: one device, one renderer, one ledger, a chart
//! removed during an export and a device loss), the export background override at
//! DPR 1 and 2 and two export scales, the generated slice labels after a
//! value or format edit with a save and reopen, the decoration position
//! reset, the read-only annotation preview at DPR 1 and 2 (#334), and the
//! `dashboard-dark` theme drawn and exported (#530).

use renderer::Color;
use renderer::{RadialChart, RadialLabelFormat, RadialLabels, RadialSlice};
use support::PageChart;
use support::PageRadial;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_test::*;
use web_sys::HtmlCanvasElement;

mod support;
use support::{code, json, rect, turn};

wasm_bindgen_test_configure!(run_in_browser);

/// The document's logical size.
const SIZE: (u32, u32) = (480, 360);

fn canvas(dpr: u32) -> HtmlCanvasElement {
    let canvas: HtmlCanvasElement = web_sys::window()
        .unwrap()
        .document()
        .unwrap()
        .create_element("canvas")
        .unwrap()
        .dyn_into()
        .unwrap();
    canvas.set_width(SIZE.0 * dpr);
    canvas.set_height(SIZE.1 * dpr);
    canvas
}

/// A titled two-slice pie with outside `NamePercent` labels and no drawn
/// text: opening it writes the generated texts.
fn chart() -> RadialChart {
    let mut chart = RadialChart::new()
        .with_slices(vec![
            RadialSlice::new("A", 25.0, Color::new(1.0, 0.0, 0.0, 1.0)),
            RadialSlice::new("B", 75.0, Color::new(0.0, 0.0, 1.0, 1.0)),
        ])
        .with_labels(RadialLabels::Outside)
        .with_label_format(RadialLabelFormat::NamePercent)
        .with_label_decimals(0)
        .with_background(Color::new(0.4, 0.6, 0.8, 1.0));
    chart.set_title_text("Budget");
    chart
}

fn document() -> String {
    serde_json::to_string(&chart()).unwrap()
}

async fn radial(dpr: u32) -> PageRadial {
    PageRadial::create(
        canvas(dpr),
        "radial",
        support::js_text(&document()),
        SIZE.0,
        SIZE.1,
    )
    .await
    .unwrap()
}

fn read(chart: &mut PageRadial) -> RadialChart {
    serde_json::from_str(&chart.get_document_json().unwrap()).unwrap()
}

/// Count every `GPUAdapter.requestDevice` from now on and keep the last
/// device it returned, so a test can lose it.
fn count_devices() {
    js_sys::eval(
        r#"(() => {
  const P = GPUAdapter.prototype;
  if (!P.__figgyRequestDevice) P.__figgyRequestDevice = P.requestDevice;
  const S = globalThis.__devices = { count: 0, last: null };
  P.requestDevice = async function (d) {
    const device = await P.__figgyRequestDevice.call(this, d);
    S.count += 1;
    S.last = device;
    return device;
  };
})()"#,
    )
    .unwrap();
}

fn devices_requested() -> u32 {
    js_sys::eval("globalThis.__devices.count")
        .unwrap()
        .as_f64()
        .unwrap() as u32
}

fn total_bytes(parent: &mut PageChart) -> u64 {
    let status: serde_json::Value =
        serde_json::from_str(&support::text_of(&parent.gpu_memory_status().unwrap())).unwrap();
    status["total_bytes"].as_u64().unwrap()
}

/// The PNG's size and its straight-alpha RGBA at physical pixels `points`,
/// decoded by the browser.
async fn pixels(png: &js_sys::Uint8Array, points: &[(f64, f64)]) -> serde_json::Value {
    let decode: js_sys::Function = js_sys::eval(
        r#"(async (bytes, points) => {
  const bitmap = await createImageBitmap(new Blob([bytes], { type: 'image/png' }),
    { premultiplyAlpha: 'none', colorSpaceConversion: 'none' });
  const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
  const g = canvas.getContext('2d');
  g.drawImage(bitmap, 0, 0);
  const at = ([x, y]) => Array.from(g.getImageData(Math.floor(x * bitmap.width),
    Math.floor(y * bitmap.height), 1, 1).data);
  return JSON.stringify({ width: bitmap.width, height: bitmap.height, at: points.map(at) });
})"#,
    )
    .unwrap()
    .dyn_into()
    .unwrap();
    let points = serde_json::to_string(points).unwrap();
    let points = js_sys::JSON::parse(&points).unwrap();
    let promise: js_sys::Promise = decode
        .call2(&JsValue::NULL, png, &points)
        .unwrap()
        .dyn_into()
        .unwrap();
    let text = JsFuture::from(promise).await.unwrap().as_string().unwrap();
    serde_json::from_str(&text).unwrap()
}

/// The JS error message of a rejected call.
fn message(error: &JsValue) -> String {
    js_sys::Reflect::get(error, &"message".into())
        .ok()
        .and_then(|m| m.as_string())
        .or_else(|| error.as_string())
        .unwrap_or_default()
}

// --- 1. Radial charts on a chart's page ---

/// Radial charts added to a page beside a Cartesian chart (#722) draw
/// through the page's one renderer: no second device, the radial pipelines
/// compiled once for the page, each radial chart on the page's ledger.
/// Removing a radial chart leaves the Cartesian chart drawing and
/// exporting; chart calls and radial calls refuse each other's ids.
#[wasm_bindgen_test(async)]
async fn radial_charts_on_a_chart_page_share_its_renderer_and_ledger() {
    count_devices();
    let mut parent = PageChart::create(canvas(1)).await.unwrap();
    assert_eq!(devices_requested(), 1);
    let alone = total_bytes(&mut parent);
    for round in 0..3 {
        support::add_radial(
            &mut parent.page,
            "child",
            canvas(1),
            "radial",
            support::js_text(&document()),
            SIZE.0,
            SIZE.1,
        )
        .await
        .unwrap();
        support::radial_first_frame_ready(&mut parent.page, "child")
            .await
            .unwrap();
        assert_eq!(devices_requested(), 1, "round {round}: no second device");
        assert!(
            parent
                .page
                .begin_prewarm(None, "radial", None)
                .unwrap()
                .is_done(),
            "round {round}: the radial pipelines stay compiled on the page"
        );
        assert!(
            total_bytes(&mut parent) > alone,
            "round {round}: the radial frame is on the page's ledger"
        );
        let png: js_sys::Uint8Array = support::export_chart(&mut parent.page, "child", "png", 1.0)
            .await
            .unwrap()
            .into();
        assert!(png.length() > 0);
        let error = parent.page.frame("child").err().unwrap();
        assert_eq!(code(&error).as_deref(), Some("wrong_kind"), "{error:?}");
        let error = parent.page.radial_frame(&parent.id).err().unwrap();
        assert_eq!(code(&error).as_deref(), Some("wrong_kind"), "{error:?}");
        assert!(parent.page.remove_chart("child").unwrap());
        parent.frame().unwrap();
        parent.first_frame_ready().await.unwrap();
        assert!(parent.export_png(1.0).await.unwrap().length() > 0);
    }
    // An id on the page, a family that is not radial and an invalid
    // document are refused.
    let id = parent.id.clone();
    let error = parent
        .page
        .add_radial_chart(
            id,
            canvas(1),
            "radial",
            support::js_text(&document()),
            SIZE.0,
            SIZE.1,
        )
        .err()
        .unwrap();
    assert_eq!(code(&error).as_deref(), Some("duplicate_id"), "{error:?}");
    let error = parent
        .page
        .add_radial_chart(
            "child".into(),
            canvas(1),
            "radar",
            support::js_text(&document()),
            SIZE.0,
            SIZE.1,
        )
        .err()
        .unwrap();
    assert!(message(&error).contains("setRadarDocument"), "{error:?}");
    let error = parent
        .page
        .add_radial_chart(
            "child".into(),
            canvas(1),
            "radial",
            support::js_text(&document()),
            100,
            100,
        )
        .err()
        .unwrap();
    assert!(message(&error).contains("160x160"), "{error:?}");
    assert_eq!(parent.page.chart_ids(), vec![parent.id.clone()]);
    assert_eq!(devices_requested(), 1);
}

/// An export step holds no chart (#722): removing the Cartesian chart while
/// a radial export is in flight leaves the export whole, and an export
/// dropped between its steps leaves the page working.
#[wasm_bindgen_test(async)]
async fn removing_a_chart_during_a_pending_export() {
    let mut parent = PageChart::create(canvas(1)).await.unwrap();
    let page = &mut parent.page;
    support::add_radial(
        page,
        "child",
        canvas(1),
        "radial",
        support::js_text(&document()),
        SIZE.0,
        SIZE.1,
    )
    .await
    .unwrap();
    let expected: js_sys::Uint8Array = support::export_chart(page, "child", "png", 1.0)
        .await
        .unwrap()
        .into();
    let mut step = page.begin_export("child", "png", 1.0).unwrap();
    assert_eq!(step.next(), "wait", "the export waits for the GPU");
    assert!(page.remove_chart(&parent.id).unwrap());
    step.wait().await.unwrap();
    assert_eq!(step.next(), "png");
    assert_eq!(
        step.take_png().unwrap().to_vec(),
        expected.to_vec(),
        "the removal left the export whole"
    );
    support::radial_first_frame_ready(page, "child")
        .await
        .unwrap();

    let mut parent = PageChart::create(canvas(1)).await.unwrap();
    support::add_radial(
        &mut parent.page,
        "child",
        canvas(1),
        "radial",
        support::js_text(&document()),
        SIZE.0,
        SIZE.1,
    )
    .await
    .unwrap();
    let step = parent.page.begin_export("child", "png", 2.0).unwrap();
    drop(step);
    assert!(parent.page.remove_chart("child").unwrap());
    parent.frame().unwrap();
    parent.first_frame_ready().await.unwrap();
    assert!(parent.export_png(1.0).await.unwrap().length() > 0);
}

/// A lost device fails the radial chart and the Cartesian chart on the
/// page alike.
#[wasm_bindgen_test(async)]
async fn a_device_loss_reaches_the_radial_chart_and_the_chart() {
    count_devices();
    let mut parent = PageChart::create(canvas(1)).await.unwrap();
    support::add_radial(
        &mut parent.page,
        "child",
        canvas(1),
        "radial",
        support::js_text(&document()),
        SIZE.0,
        SIZE.1,
    )
    .await
    .unwrap();
    support::radial_first_frame_ready(&mut parent.page, "child")
        .await
        .unwrap();
    js_sys::eval("globalThis.__devices.last.destroy()").unwrap();
    // The browser reports the loss asynchronously.
    let start = js_sys::Date::now();
    let error = loop {
        match support::export_chart(&mut parent.page, "child", "png", 1.0).await {
            Err(error) => break error,
            Ok(_) => {
                assert!(
                    js_sys::Date::now() - start < 10_000.0,
                    "the radial chart never saw the loss"
                );
                turn().await;
            }
        }
    };
    assert!(!message(&error).is_empty(), "{error:?}");
    assert!(
        parent.export_png(1.0).await.is_err(),
        "the chart's export fails on the lost device too"
    );
}

// --- 2. Export background override ---

/// Transparent, colour and document backgrounds at DPR 1 and 2 and at two
/// export scales: only the exported background changes; the document, its
/// selection and a later plain export stay as they were.
#[wasm_bindgen_test(async)]
async fn an_export_background_override_changes_only_the_export() {
    for dpr in [1, 2] {
        let mut chart = radial(dpr).await;
        chart.step_selection(1, 0).unwrap();
        chart.frame().unwrap();
        let before = chart.get_document_json().unwrap();
        assert!(read(&mut chart).interaction.selected.is_some());
        let corner = (0.005, 0.005);
        let slice = (0.5, 0.62);
        for scale in [1.0, 2.0] {
            let plain = chart.export_png(scale).await.unwrap();
            let document = chart
                .export_png_with_background(scale, support::arg("document"))
                .await
                .unwrap();
            assert_eq!(plain.to_vec(), document.to_vec(), "{dpr} {scale}");
            let transparent = chart
                .export_png_with_background(scale, support::arg("transparent"))
                .await
                .unwrap();
            let green = chart
                .export_png_with_background(scale, support::arg(r#"{"r":0,"g":1,"b":0,"a":1}"#))
                .await
                .unwrap();
            let [plain, transparent, green] = [
                pixels(&plain, &[corner, slice]).await,
                pixels(&transparent, &[corner, slice]).await,
                pixels(&green, &[corner, slice]).await,
            ];
            let expected = (SIZE.0 as f32 * scale) as u64;
            for image in [&plain, &transparent, &green] {
                assert_eq!(image["width"], expected, "{dpr} {scale}");
            }
            assert_eq!(plain["at"][0], serde_json::json!([102, 153, 204, 255]));
            assert_eq!(transparent["at"][0][3], 0, "{dpr} {scale}");
            assert_eq!(green["at"][0], serde_json::json!([0, 255, 0, 255]));
            assert_eq!(transparent["at"][1], plain["at"][1], "the slices stay");
            assert_eq!(green["at"][1], plain["at"][1], "the slices stay");
            // The document, its selection and the plain export afterwards.
            assert_eq!(chart.get_document_json().unwrap(), before);
            let after = chart.export_png(scale).await.unwrap();
            assert_eq!(
                pixels(&after, &[corner, slice]).await,
                plain,
                "{dpr} {scale}"
            );
            chart.frame().unwrap();
        }
        for bad in ["", "white", r#"{"r":2,"g":0,"b":0,"a":1}"#] {
            let error = chart
                .export_png_with_background(1.0, support::arg(bad))
                .await
                .err()
                .unwrap();
            assert!(!message(&error).is_empty(), "{bad:?}");
        }
        let code = js_sys::Reflect::get(
            &chart
                .export_png_with_background(1.0, support::arg("white"))
                .await
                .err()
                .unwrap(),
            &"code".into(),
        )
        .unwrap();
        assert_eq!(code.as_string().as_deref(), Some("export_background"));
        assert_eq!(chart.get_document_json().unwrap(), before);
    }
}

// --- 3. Generated slice labels ---

fn texts(chart: &RadialChart) -> Vec<Option<String>> {
    chart.slices.iter().map(|s| s.text.clone()).collect()
}

/// Opening a document marks its written labels generated; a value, total,
/// format, precision or suffix edit sent back through `set_document`
/// regenerates them, a host's own text stays, and both survive a save and
/// reopen. `regenerate_labels(true)` rewrites the host's text too.
#[wasm_bindgen_test(async)]
async fn generated_labels_follow_an_edit_and_user_text_stays() {
    let mut chart = radial(1).await;
    let opened = read(&mut chart);
    assert_eq!(
        texts(&opened),
        [Some("A\n25%".into()), Some("B\n75%".into())]
    );
    assert!(opened.slices.iter().all(|s| s.text_generated));

    // A value edit changes the total: both percentages are rewritten.
    let mut edited = opened.clone();
    edited.slices[1].value = 25.0;
    let size = SIZE;
    chart
        .set_document(
            support::js_text(&serde_json::to_string(&edited).unwrap()),
            size.0,
            size.1,
        )
        .unwrap();
    assert_eq!(
        texts(&read(&mut chart)),
        [Some("A\n50%".into()), Some("B\n50%".into())]
    );

    // A host's own text on A, then a format, precision and suffix edit.
    let mut edited = read(&mut chart);
    edited.slices[0].set_text(Some("Mine".into()));
    edited.label_format = RadialLabelFormat::ValuePercent;
    edited.label_decimals = 1;
    edited.value_suffix = " kg".into();
    chart
        .set_document(
            support::js_text(&serde_json::to_string(&edited).unwrap()),
            size.0,
            size.1,
        )
        .unwrap();
    let read_back = read(&mut chart);
    assert_eq!(
        texts(&read_back),
        [Some("Mine".into()), Some("25 kg (50%)".into())]
    );
    assert!(!read_back.slices[0].text_generated);
    assert!(read_back.slices[1].text_generated);

    // Save and reopen: the marker survives, so a later edit still
    // regenerates B and keeps A.
    let saved = chart.get_document_json().unwrap();
    let mut reopened = PageRadial::create(
        canvas(1),
        "radial",
        support::js_text(&saved),
        size.0,
        size.1,
    )
    .await
    .unwrap();
    assert_eq!(reopened.get_document_json().unwrap(), saved);
    let mut edited = read(&mut reopened);
    edited.slices[0].value = 75.0;
    reopened
        .set_document(
            support::js_text(&serde_json::to_string(&edited).unwrap()),
            size.0,
            size.1,
        )
        .unwrap();
    assert_eq!(
        texts(&read(&mut reopened)),
        [Some("Mine".into()), Some("25 kg (25%)".into())]
    );

    // The explicit rewrite replaces the host's text.
    reopened.regenerate_labels(false).unwrap();
    assert_eq!(texts(&read(&mut reopened))[0].as_deref(), Some("Mine"));
    reopened.regenerate_labels(true).unwrap();
    let rewritten = read(&mut reopened);
    assert_eq!(
        texts(&rewritten),
        [Some("75 kg (75%)".into()), Some("25 kg (25%)".into())]
    );
    assert!(rewritten.slices.iter().all(|s| s.text_generated));
    reopened.frame().unwrap();
    assert!(reopened.export_png(1.0).await.unwrap().length() > 0);
}

// --- 4. Decoration position reset ---

/// `reset_decoration_position` removes a dragged decoration's stored
/// offset (not a drag back), reports whether anything changed, and rejects
/// an unknown id and an annotation.
#[wasm_bindgen_test(async)]
async fn a_decoration_position_resets_to_the_layout() {
    let mut chart = radial(1).await;
    let initial = chart.get_document_json().unwrap();
    assert!(
        chart
            .drag_decoration("chart_title", 12.0, 8.0, None)
            .unwrap()
    );
    assert!(
        chart
            .drag_decoration("radial_label_0_1", -6.0, 4.0, None)
            .unwrap()
    );
    assert_eq!(read(&mut chart).decorations.offsets.len(), 2);
    assert!(chart.reset_decoration_position("chart_title").unwrap());
    let offsets = read(&mut chart).decorations.offsets;
    assert_eq!(
        offsets.len(),
        1,
        "the title's offset is removed, not zeroed"
    );
    assert!(!chart.reset_decoration_position("chart_title").unwrap());
    assert!(chart.reset_decoration_position("radial_label_0_1").unwrap());
    assert_eq!(chart.get_document_json().unwrap(), initial);
    assert!(chart.reset_decoration_position("no_such_thing").is_err());
    let item = renderer::Annotation::new(renderer::AnnotationKind::Text {
        anchor: renderer::Anchor::Ratio { x: 0.2, y: 0.8 },
        text: renderer::text::RichText::plain("note", Color::BLACK, 14.0, ""),
        box_style: None,
        align: Default::default(),
        angle_degrees: None,
    });
    let added = chart
        .add_annotation(support::js_text(&serde_json::to_string(&item).unwrap()))
        .unwrap();
    assert_eq!(added, "annotation-1");
    chart.frame().unwrap();
    // The drawn item's hit id is its place in the list.
    let id = "annotation_0";
    assert!(
        support::text_of(&chart.annotations().unwrap()).contains(id),
        "drawn"
    );
    let error = chart.reset_decoration_position(id).err().unwrap();
    assert!(message(&error).contains("dragAnnotation"), "{error:?}");
    chart.frame().unwrap();
}

/// The drawn box of decoration `id`, in physical canvas pixels.
fn decoration_rect(chart: &mut PageRadial, id: &str) -> [f64; 4] {
    let list = json(&support::text_of(&chart.decorations().unwrap()));
    let entry = list
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("{id} is drawn"));
    rect(&entry["rect"])
}

/// Snap guides on the radial chart (#440, #465, #499): inside a pointer
/// gesture (`onPress` .. `onRelease`) a title drag snaps to the canvas
/// centre; a drag outside a gesture, and one with the modifier held, moves
/// by the pointer delta as before; exports at 1x and 2x are the same while
/// the guide shows and after the release, and the document holds no guide.
/// Positions and deltas are physical canvas pixels at DPR 1 and 2.
#[wasm_bindgen_test(async)]
async fn a_radial_decoration_drag_snaps_inside_a_gesture() {
    for dpr in [1, 2] {
        let k = f64::from(dpr);
        let mut chart = radial(dpr).await;
        chart.select_decoration(Some("chart_title".into())).unwrap();
        assert!(
            chart
                .drag_decoration("chart_title", (60.0 * k) as f32, 0.0, None)
                .unwrap()
        );
        let centre = SIZE.0 as f64 * k / 2.0;
        let start = decoration_rect(&mut chart, "chart_title");
        let dx = (centre - (start[0] + start[2] / 2.0) - 3.0 * k) as f32;
        let press = (
            (start[0] + start[2] / 2.0) as f32,
            (start[1] + start[3] / 2.0) as f32,
        );

        // Outside a gesture: the old result.
        let before = chart.get_document_json().unwrap();
        assert!(chart.drag_decoration("chart_title", dx, 0.0, None).unwrap());
        let plain = chart.get_document_json().unwrap();
        let r = decoration_rect(&mut chart, "chart_title");
        assert!(
            ((r[0] + r[2] / 2.0) - (centre - 3.0 * k)).abs() < 1e-2 * k,
            "{r:?}"
        );

        // With the modifier held: the old result too.
        chart.set_document_json(&before, SIZE.0, SIZE.1).unwrap();
        chart.frame().unwrap();
        chart.set_snap_modifier(true).unwrap();
        assert!(chart.on_press(press.0, press.1).await.unwrap());
        assert_eq!(
            read(&mut chart).decorations.selected,
            Some(renderer::DecorationId::ChartTitle)
        );
        chart.on_move(dx, 0.0).unwrap();
        chart.on_release().unwrap();
        chart.set_snap_modifier(false).unwrap();
        assert_eq!(chart.get_document_json().unwrap(), plain);

        // Inside a gesture: the title snaps onto the centre.
        chart.set_document_json(&before, SIZE.0, SIZE.1).unwrap();
        chart.frame().unwrap();
        assert!(chart.on_press(press.0, press.1).await.unwrap());
        chart.on_move(dx, 0.0).unwrap();
        let r = decoration_rect(&mut chart, "chart_title");
        assert!(((r[0] + r[2] / 2.0) - centre).abs() < 1e-2 * k, "{r:?}");
        chart.frame().unwrap();
        let snapped = chart.get_document_json().unwrap();
        assert!(!snapped.contains("guide"), "{snapped}");
        let while_dragging = [
            chart.export_png(1.0).await.unwrap().to_vec(),
            chart.export_png(2.0).await.unwrap().to_vec(),
        ];
        chart.on_release().unwrap();
        chart.frame().unwrap();
        let released = [
            chart.export_png(1.0).await.unwrap().to_vec(),
            chart.export_png(2.0).await.unwrap().to_vec(),
        ];
        assert_eq!(while_dragging, released, "an export drew the guide");
        // The snapped offset round-trips.
        chart.set_document_json(&snapped, SIZE.0, SIZE.1).unwrap();
        assert_eq!(chart.get_document_json().unwrap(), snapped);

        // The reach is 6 px on screen at every DPR, as on a Cartesian
        // chart: 4 screen px off the centre the title snaps, 8 px off it
        // stays where the pointer puts it (it snapped within 12 px at DPR
        // 2 before).
        for (off, snaps) in [(4.0, true), (8.0, false)] {
            chart.set_document_json(&before, SIZE.0, SIZE.1).unwrap();
            chart.frame().unwrap();
            assert!(chart.on_press(press.0, press.1).await.unwrap());
            let dx = (centre - (start[0] + start[2] / 2.0) - off) as f32;
            chart.on_move(dx, 0.0).unwrap();
            let r = decoration_rect(&mut chart, "chart_title");
            chart.on_release().unwrap();
            let want = if snaps { centre } else { centre - off };
            assert!(
                ((r[0] + r[2] / 2.0) - want).abs() < 1e-2 * k,
                "dpr {dpr}, {off} px off: {r:?}"
            );
        }

        // A press on nothing selects nothing and starts no gesture.
        assert!(!chart.on_press(1.0, 1.0).await.unwrap());
        chart.on_move(40.0, 0.0).unwrap();
        chart.on_release().unwrap();
        assert_eq!(chart.get_document_json().unwrap(), {
            let mut unselected = read(&mut chart);
            unselected.decorations.selected = None;
            serde_json::to_string(&unselected).unwrap()
        });
    }
}

// --- 5. Annotation preview (#334) ---

fn close(a: [f64; 4], b: [f64; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 1e-3)
}

fn note(anchor: renderer::Anchor, text: &str) -> renderer::Annotation {
    renderer::Annotation::new(renderer::AnnotationKind::Text {
        anchor,
        text: renderer::text::RichText::plain(text, Color::BLACK, 14.0, ""),
        box_style: Some(Default::default()),
        align: Default::default(),
        angle_degrees: None,
    })
}

/// The preview of a text box and of a shape is where the layer draws the
/// item once it is added, in document and canvas pixels at DPR 1 and 2;
/// previewing changes neither the document nor the selection, and an item
/// the radial raster skips reports the reason its warning gives.
#[wasm_bindgen_test(async)]
async fn an_annotation_preview_is_where_the_layer_draws_the_item() {
    use renderer::{Anchor, AnnotationKind};
    for dpr in [1u32, 2] {
        let mut chart = radial(dpr).await;
        // A selected annotation and a picked slice, which a preview keeps.
        let selected = chart
            .add_annotation(support::js_text(
                &serde_json::to_string(&note(Anchor::Ratio { x: 0.1, y: 0.9 }, "kept")).unwrap(),
            ))
            .unwrap();
        chart.select_annotation(Some(selected.clone())).unwrap();
        chart.frame().unwrap();
        let shape = renderer::Annotation::new(AnnotationKind::Rect {
            from: Anchor::Ratio { x: 0.55, y: 0.6 },
            to: Anchor::Ratio { x: 0.8, y: 0.3 },
            style: Default::default(),
        });
        let text = note(Anchor::Ratio { x: 0.3, y: 0.25 }, "peak");
        for (item, kind, shape_name) in [(&text, "Text", "text"), (&shape, "Rect", "polygon")] {
            let item = serde_json::to_string(item).unwrap();
            let document = chart.get_document_json().unwrap();
            let listed = support::text_of(&chart.annotations().unwrap());
            let preview = json(&support::text_of(
                &chart.annotation_preview(support::js_text(&item)).unwrap(),
            ));
            assert_eq!(chart.get_document_json().unwrap(), document, "{dpr}");
            assert_eq!(
                support::text_of(&chart.annotations().unwrap()),
                listed,
                "{dpr}"
            );
            assert_eq!(chart.selected_annotation(), Some(selected.clone()), "{dpr}");
            assert_eq!(preview["kind"], kind);
            assert_eq!(preview["drawn"], true);
            assert_eq!(preview["visible"], true);
            assert_eq!(preview["canvas"]["shape"], shape_name);
            assert_eq!(preview["document"]["shape"], shape_name);
            let bounds = rect(&preview["document"]["bounds"]);
            assert!(
                close(
                    rect(&preview["canvas"]["bounds"]),
                    bounds.map(|v| v * f64::from(dpr))
                ),
                "{dpr}: {preview}"
            );

            // Added, the drawn item's selection box (physical canvas
            // pixels, #499) is the preview's bounds padded by the selection
            // padding, times the DPR, and the item answers a hit inside
            // them.
            let index = chart.add_annotation(support::js_text(&item)).unwrap();
            chart.frame().unwrap();
            let drawn = json(&support::text_of(&chart.annotations().unwrap()));
            let entry = drawn
                .as_array()
                .unwrap()
                .iter()
                .find(|e| e["id"] == index.as_str())
                .unwrap_or_else(|| panic!("{dpr}: {drawn}"));
            let pad = renderer::select::SELECTION_PADDING as f64;
            let [x, y, w, h] = bounds;
            assert!(
                close(
                    rect(&entry["rect"]),
                    [x - pad, y - pad, w + 2.0 * pad, h + 2.0 * pad].map(|v| v * f64::from(dpr))
                ),
                "{dpr}: {entry} vs {bounds:?}"
            );
            let k = f64::from(dpr);
            let center = (((x + w / 2.0) * k) as f32, ((y + h / 2.0) * k) as f32);
            assert_eq!(
                chart.hit_annotation(center.0, center.1),
                Some(index.clone()),
                "{dpr}"
            );
            // The preview of an item already in the document is unchanged
            // by adding it.
            assert_eq!(
                json(&support::text_of(
                    &chart.annotation_preview(support::js_text(&item)).unwrap()
                )),
                preview,
                "{dpr}"
            );
            chart.remove_annotation(&index).unwrap();
            chart.frame().unwrap();
        }
        assert_eq!(chart.selected_annotation(), Some(selected));

        // The radial chart has no value axes: a reference line is skipped
        // with the reason its warning gives once added.
        let line =
            serde_json::to_string(&renderer::Annotation::new(AnnotationKind::ReferenceLine {
                axis: renderer::AnnotationAxis::X,
                value: 1.0,
                style: Default::default(),
                label: None,
                below: false,
            }))
            .unwrap();
        let skipped = json(&support::text_of(
            &chart.annotation_preview(support::js_text(&line)).unwrap(),
        ));
        assert_eq!(skipped["kind"], "ReferenceLine");
        assert_eq!(skipped["drawn"], false);
        assert_eq!(skipped["reason"], "NoValueAxis");
        assert!(skipped.get("canvas").is_none(), "{skipped}");
        let index: String = chart.add_annotation(support::js_text(&line)).unwrap();
        chart.frame().unwrap();
        let warnings = json(&support::text_of(&chart.annotation_warnings().unwrap()));
        let warning = warnings
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["id"] == index.as_str())
            .unwrap_or_else(|| panic!("{warnings}"));
        assert_eq!(warning["reason"], skipped["reason"], "{warnings}");
        chart.remove_annotation(&index).unwrap();

        // A hidden item is placed as it is drawn once shown.
        let mut hidden = text.clone();
        hidden.visible = false;
        let hidden = json(&support::text_of(
            &chart
                .annotation_preview(support::js_text(&serde_json::to_string(&hidden).unwrap()))
                .unwrap(),
        ));
        assert_eq!(hidden["visible"], false);
        assert_eq!(
            hidden["canvas"],
            json(&support::text_of(
                &chart
                    .annotation_preview(support::js_text(&serde_json::to_string(&text).unwrap()))
                    .unwrap()
            ))["canvas"]
        );

        // Malformed input is refused with a code.
        let error = chart
            .annotation_preview(support::js_text("42"))
            .unwrap_err();
        assert_eq!(code(&error).as_deref(), Some("annotation_json"));
        let mut bad = text.clone();
        bad.id = "a\u{7}b".into();
        let error = chart
            .annotation_preview(support::js_text(&serde_json::to_string(&bad).unwrap()))
            .unwrap_err();
        assert_eq!(code(&error).as_deref(), Some("annotation_invalid"));
        chart.frame().unwrap();
    }
}

/// The palette presets in the browser (#357): a new line series takes the
/// default cycle's next colour, written into the series; a theme takes a
/// preset through `theme_with_palette`; and the radial chart applies a
/// family's radial member with a preset's colours.
#[wasm_bindgen_test(async)]
async fn palette_presets_reach_the_browser() {
    use figgy::ColorCycle;
    let mut parent = PageChart::create(canvas(1)).await.unwrap();
    parent.register_column_f64("px", &[0.0, 1.0, 2.0]).unwrap();
    parent.register_column_f64("py", &[1.0, 2.0, 3.0]).unwrap();
    for id in ["a", "b", "c"] {
        support::add_line(&mut parent, id, "px", "py", 2.0, id).unwrap();
    }
    let series: Vec<renderer::SeriesConfig> =
        serde_json::from_str(&parent.get_series_json().unwrap()).unwrap();
    for (k, item) in series.iter().enumerate() {
        let renderer::DataRenderType::Xy(xy) = &item.render_type else {
            panic!("a line series");
        };
        assert_eq!(
            xy.line.as_ref().unwrap().line_color,
            renderer::ColorCycle::DEFAULT.color(k),
            "series {k}"
        );
    }
    let object = parent
        .theme_with_palette("gallery", ColorCycle::Set2)
        .unwrap();
    let theme = json(&String::from(js_sys::JSON::stringify(&object).unwrap()));
    assert_eq!(
        theme["series"]["palette"].as_array().unwrap().len(),
        renderer::ColorCycle::Set2.len()
    );
    let theme = parent
        .theme_with_palette("gallery", ColorCycle::Set2)
        .unwrap();
    parent.apply_custom_theme(theme).unwrap();
    let themed: Vec<renderer::SeriesConfig> =
        serde_json::from_str(&parent.get_series_json().unwrap()).unwrap();
    let renderer::DataRenderType::Xy(xy) = &themed[2].render_type else {
        panic!("a line series");
    };
    assert_eq!(
        xy.line.as_ref().unwrap().line_color,
        renderer::ColorCycle::Set2.color(2)
    );

    let mut pie = radial(1).await;
    pie.apply_theme_with_palette("gallery", ColorCycle::Dark2)
        .unwrap();
    let document = read(&mut pie);
    assert_eq!(
        document.slices[0].color,
        renderer::ColorCycle::Dark2.color(0)
    );
    assert_eq!(
        document.slices[1].color,
        renderer::ColorCycle::Dark2.color(1)
    );
    assert!(
        pie.apply_theme_with_palette("nope", ColorCycle::Dark2)
            .is_err()
    );
    assert_eq!(read(&mut pie), document, "a refusal changes nothing");
}

/// The browser's `ColorCycle` mirrors every model cycle in order (#357),
/// each passed as the model variant's name (#499).
#[wasm_bindgen_test]
fn color_cycle_mirrors_every_model_cycle() {
    use figgy::ColorCycle as Web;
    let web = [
        Web::Classic,
        Web::Vivid,
        Web::Balanced,
        Web::ColorblindSafe,
        Web::Monochrome,
        Web::Tableau10,
        Web::Set2,
        Web::Dark2,
        Web::Plotly,
        Web::HighContrast,
    ];
    assert_eq!(web.len(), renderer::ColorCycle::ALL.len());
    for (web, model) in web
        .into_iter()
        .zip(renderer::ColorCycle::ALL.iter().copied())
    {
        assert_eq!(
            wasm_bindgen::JsValue::from(web).as_string(),
            Some(format!("{model:?}"))
        );
        assert_eq!(figgy::color_cycle_css(web).unwrap().len(), model.len());
    }
}

/// A radial document whose annotations carry no id gets ids as it is
/// opened (#499), so each item can be selected and removed.
#[wasm_bindgen_test(async)]
async fn a_radial_document_without_annotation_ids_stays_editable() {
    let mut chart = radial(1).await;
    let mut doc = read(&mut chart);
    let item = renderer::Annotation::new(renderer::AnnotationKind::Text {
        anchor: renderer::Anchor::Ratio { x: 0.2, y: 0.8 },
        text: renderer::text::RichText::plain("note", Color::BLACK, 14.0, ""),
        box_style: None,
        align: Default::default(),
        angle_degrees: None,
    });
    doc.annotations.items.push(item.clone());
    doc.annotations.items.push(item);
    chart
        .set_document_json(&serde_json::to_string(&doc).unwrap(), SIZE.0, SIZE.1)
        .unwrap();
    let ids: Vec<String> = chart
        .annotation_ids()
        .iter()
        .map(|id| id.as_string().unwrap())
        .collect();
    assert_eq!(ids, ["annotation-1", "annotation-2"]);
    chart
        .select_annotation(Some("annotation-2".into()))
        .unwrap();
    chart.remove_annotation("annotation-1").unwrap();
    assert_eq!(read(&mut chart).annotations.items.len(), 1);
    chart.frame().unwrap();
}

/// The `dashboard-dark` family (#530) on the radial chart: `themeNames()`
/// lists the six families, `applyTheme("dashboard-dark")` writes the
/// family's radial member (background, label colour, the Figgy Dashboard
/// Sans roles of its typeface on the labels and the title), and the chart
/// draws and exports at 1x and 2x. Without the `font-dashboard` feature the
/// families' texts draw in the default face, so the export succeeds in
/// either build.
#[wasm_bindgen_test(async)]
async fn the_dashboard_dark_theme_draws_and_exports_a_radial_chart() {
    use renderer::theme::ThemeFamily;
    let mut pie = radial(1).await;
    let names: Vec<String> = pie
        .theme_names()
        .iter()
        .filter_map(|name| name.as_string())
        .collect();
    assert_eq!(names, ThemeFamily::NAMES);
    assert!(names.iter().any(|name| name == "dashboard-dark"));

    pie.apply_theme("dashboard-dark").unwrap();
    let theme = ThemeFamily::DashboardDark.radial();
    let face = theme
        .typeface
        .clone()
        .expect("the dashboard families name their faces");
    let document = read(&mut pie);
    assert_eq!(document.background, theme.background);
    assert_eq!(document.label_color, theme.label_color);
    assert_eq!(document.font_family, face.text);
    assert_eq!(
        document.chart_title.as_ref().map(|title| &title.text.font),
        Some(&face.title)
    );

    pie.frame().unwrap();
    pie.first_frame_ready().await.unwrap();
    let one = pie.export_png(1.0).await.unwrap();
    let two = pie.export_png(2.0).await.unwrap();
    assert!(one.length() > 0 && two.length() > one.length());

    // The light family is another look on the same document.
    pie.apply_theme("dashboard").unwrap();
    assert_eq!(
        read(&mut pie).background,
        ThemeFamily::Dashboard.radial().background
    );
    assert_ne!(read(&mut pie).background, document.background);
}

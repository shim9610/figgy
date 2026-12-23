//! A chart's background pipeline compiles in a real browser (#299): at most
//! as many in flight as the browser reports cores, four when it reports
//! none, and what the screen asks for issued before the rest.
#![cfg(target_arch = "wasm32")]

use renderer::data_config::{
    FieldFillConfig, FieldSeries, FillMode, GridLayout, MatrixOrientation, MatrixRef, Shading,
};
use renderer::{DataRenderType, HistogramSeries, SeriesConfig, TernarySeries, VectorSeries};
use support::PageChart;
use wasm_bindgen_test::*;

mod support;
use support::{canvas_320x240 as canvas, series};

wasm_bindgen_test_configure!(run_in_browser);

/// Report `cores` as `navigator.hardwareConcurrency` (`undefined` for
/// `None`), and record every `createRenderPipelineAsync` and
/// `createComputePipelineAsync` from now on: its label in issue order, how
/// many are open and the most ever open. A synchronous creation of either
/// kind before an async compile of it resolved is recorded as cold.
fn hook(cores: Option<u32>) {
    let cores = cores.map_or("undefined".to_owned(), |cores| cores.to_string());
    js_sys::eval(&format!(
        r#"(() => {{
  Object.defineProperty(navigator, 'hardwareConcurrency', {{ configurable: true, get: () => {cores} }});
  const Q = globalThis.__queue = {{ labels: [], open: 0, peak: 0, reject: null, hold: null, device: null, resolved: new Set(), cold: [] }};
  // The devices requested since this hook, and the device each compile is
  // issued on: a chart an earlier test leaked (a wasm panic does not drop
  // its locals) keeps compiling on its own device.
  Q.created = [];
  Q.issuedOn = [];
  Q.inflightOn = [];
  const settledOn = (device) => {{
    const at = Q.inflightOn.indexOf(device);
    if (at >= 0) Q.inflightOn.splice(at, 1);
  }};
  const A = GPUAdapter.prototype;
  if (!A.__figgyOriginalRequestDevice) A.__figgyOriginalRequestDevice = A.requestDevice;
  A.requestDevice = function (...args) {{
    return A.__figgyOriginalRequestDevice.apply(this, args).then((device) => {{
      globalThis.__queue.created.push(device);
      return device;
    }});
  }};
  const P = GPUDevice.prototype;
  if (!P.__figgyOriginalAsync) P.__figgyOriginalAsync = P.createRenderPipelineAsync;
  if (!P.__figgyOriginalSync) P.__figgyOriginalSync = P.createRenderPipeline;
  const original = P.__figgyOriginalAsync;
  // A synchronous creation of a label no async compile has resolved yet is
  // a cold compile on the draw path.
  // A pipeline is told apart by its label and its first target's format.
  const key = (d) => (d.label || '') + '|' + (d.fragment?.targets?.[0]?.format ?? '');
  Q.key = key;
  Q.keys = [];
  P.createRenderPipeline = function (d) {{
    if (!Q.resolved.has(key(d))) Q.cold.push(key(d));
    return P.__figgyOriginalSync.call(this, d);
  }};
  if (!P.__figgyOriginalComputeAsync) P.__figgyOriginalComputeAsync = P.createComputePipelineAsync;
  if (!P.__figgyOriginalCompute) P.__figgyOriginalCompute = P.createComputePipeline;
  P.createComputePipeline = function (d) {{
    if (!Q.resolved.has(key(d))) Q.cold.push(key(d));
    return P.__figgyOriginalCompute.call(this, d);
  }};
  P.createComputePipelineAsync = function (d) {{
    Q.issuedOn.push(this);
    Q.inflightOn.push(this);
    Q.labels.push(d.label || '');
    Q.keys.push(key(d));
    Q.open += 1;
    Q.peak = Math.max(Q.peak, Q.open);
    const p = P.__figgyOriginalComputeAsync.call(this, d);
    const device = this;
    const done = () => {{ Q.open -= 1; settledOn(device); }};
    p.then(() => {{ Q.resolved.add(key(d)); done(); }}, done);
    return p;
  }};
  P.createRenderPipelineAsync = function (d) {{
    Q.device = this;
    Q.issuedOn.push(this);
    Q.inflightOn.push(this);
    Q.labels.push(d.label || '');
    Q.keys.push(key(d));
    Q.open += 1;
    Q.peak = Math.max(Q.peak, Q.open);
    // A label the test makes the browser reject, or holds until the device
    // is lost (then it resolves, as the specification says).
    const p = d.label === Q.reject ? Promise.reject(new Error('rejected by the test'))
      : d.label === Q.hold ? this.lost.then(() => undefined)
      : original.call(this, d);
    const device = this;
    const done = () => {{ Q.open -= 1; settledOn(device); }};
    p.then(() => {{ Q.resolved.add(key(d)); done(); }}, done);
    return p;
  }};
}})()"#
    ))
    .unwrap();
}

fn number(expression: &str) -> u32 {
    js_sys::eval(expression).unwrap().as_f64().unwrap() as u32
}

/// One timer turn of 20 ms. A timer, not an animation frame: a page whose
/// frames stop must still reach the time limits below.
async fn turn() {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        web_sys::window()
            .unwrap()
            .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 20)
            .unwrap();
    });
    wasm_bindgen_futures::JsFuture::from(promise).await.unwrap();
}

/// Wait until `done` holds, at most `seconds`; past that, fail with the
/// chart's compile status, so a regression fails instead of hanging.
async fn within(
    chart: &mut PageChart,
    seconds: f64,
    what: &str,
    mut done: impl FnMut(&mut PageChart) -> bool,
) {
    let start = js_sys::Date::now();
    while !done(chart) {
        assert!(
            js_sys::Date::now() - start < seconds * 1000.0,
            "{what} not within {seconds} s: status {}, {} issued, {} open",
            status_text(chart),
            number("globalThis.__queue.labels.length"),
            number("globalThis.__queue.open"),
        );
        turn().await;
    }
}

/// The chart's compile status as JSON text, for messages.
fn status_text(chart: &mut PageChart) -> String {
    js_sys::JSON::stringify(&chart.pipeline_status().unwrap())
        .unwrap()
        .as_string()
        .unwrap()
}

/// The chart's compile status.
fn status(chart: &mut PageChart) -> serde_json::Value {
    serde_json::from_str(&status_text(chart)).unwrap()
}

/// Draw frames until one draws every series, at most `seconds`: no frame
/// waits on a compile for good.
async fn complete_within(chart: &mut PageChart, seconds: f64, what: &str) {
    let start = js_sys::Date::now();
    loop {
        chart.frame().unwrap();
        if chart.frame_complete() {
            return;
        }
        assert!(
            js_sys::Date::now() - start < seconds * 1000.0,
            "{what}: no complete frame within {seconds} s: status {}",
            status_text(chart)
        );
        turn().await;
    }
}

/// The in-flight count never exceeds the reported core count, and reaches
/// it; with no core count, or a count of zero, it is four.
#[wasm_bindgen_test(async)]
async fn the_in_flight_compiles_never_exceed_the_core_count() {
    for (cores, limit) in [(Some(2), 2), (Some(3), 3), (None, 4), (Some(0), 4)] {
        hook(cores);
        let mut chart = PageChart::create(canvas()).await.unwrap();
        within(&mut chart, 120.0, "21 compiles issued", |_| {
            number("globalThis.__queue.labels.length") > 20
        })
        .await;
        assert_eq!(
            number("globalThis.__queue.peak"),
            limit,
            "{cores:?}: the most compiles in flight at once"
        );
    }
}

/// Show a heatmap, on columns registered here.
fn show_heatmap(chart: &mut PageChart) {
    chart
        .register_column_f32("fx", &[0.0, 1.0, 2.0, 3.0])
        .unwrap();
    chart.register_column_f32("fy", &[0.0, 1.0, 2.0]).unwrap();
    for i in 0..3 {
        chart
            .register_column_f32(&format!("z{i}"), &[i as f32, 1.0 + i as f32])
            .unwrap();
    }
    let mut config: serde_json::Value =
        serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    config["bottom_x"]["min"] = 0.0.into();
    config["bottom_x"]["max"] = 3.0.into();
    config["left_y"]["min"] = 0.0.into();
    config["left_y"]["max"] = 2.0.into();
    let mut bar = renderer::default::default_colorbar_options();
    bar.axis.min = 0.0;
    bar.axis.max = 3.0;
    bar.axis.major_spacing = 1.0;
    config["colorbar"] = serde_json::to_value(&bar).unwrap();
    chart.set_config_json(&config.to_string()).unwrap();
    let field = series(
        "field",
        "fx",
        "fy",
        DataRenderType::Field(
            FieldSeries::new(
                MatrixRef::new(
                    (0..3).map(|i| format!("z{i}")).collect(),
                    MatrixOrientation::ColumnsAreX,
                )
                .with_grid_layout(GridLayout::Edges),
            )
            .with_fill(Some(
                FieldFillConfig::new()
                    .with_mode(FillMode::Continuous)
                    .with_shading(Shading::Flat)
                    .with_opacity(1.0),
            )),
        ),
    );
    chart
        .set_series_json(&serde_json::to_string(&vec![field]).unwrap())
        .unwrap();
}

/// A heatmap shown while the compiles of a new chart run is issued before
/// every background compile that still waits: its pipeline is issued as
/// soon as a slot frees, not in its place in the set (position 51 of 61),
/// and the chart is complete once it has resolved.
#[wasm_bindgen_test(async)]
async fn a_pipeline_the_screen_asks_for_is_issued_first() {
    hook(Some(1));
    let mut chart = PageChart::create(canvas()).await.unwrap();
    show_heatmap(&mut chart);
    // No await since `create`: the compiles issued so far are the ones the
    // screen could not move ahead of.
    let before = number("globalThis.__queue.labels.length");
    chart.frame().unwrap();
    assert!(
        !chart.frame_complete(),
        "the heatmap waits for its pipeline"
    );
    complete_within(&mut chart, 120.0, "the heatmap").await;
    let labels: Vec<String> =
        js_sys::Array::from(&js_sys::eval("globalThis.__queue.labels").unwrap())
            .iter()
            .map(|label| label.as_string().unwrap())
            .collect();
    let field_at = labels
        .iter()
        .position(|label| label == "figgy field columnar pipeline")
        .expect("the heatmap's pipeline was issued");
    assert_eq!(
        field_at as u32, before,
        "the heatmap's pipeline is the next issued after the screen asked for it: {labels:?}"
    );
    assert_eq!(number("globalThis.__queue.peak"), 1);
}

/// An upgrade to the full set while basic compiles are still in flight:
/// the request returns at once, the full set is scheduled, the basic ones
/// in flight run out, and a heatmap shown then completes. A second request
/// schedules nothing more.
#[wasm_bindgen_test(async)]
async fn an_upgrade_while_basic_compiles_are_in_flight_completes() {
    hook(Some(2));
    let mut chart = PageChart::create(canvas()).await.unwrap();
    let basic = status(&mut chart);
    assert!(basic["all"]["compiling"].as_u64().unwrap() > 0, "{basic}");
    assert_eq!(
        number("globalThis.__queue.open"),
        2,
        "basic compiles in flight"
    );
    chart.require_shader_set("full".into()).unwrap();
    let full = status(&mut chart);
    assert_eq!(chart.shader_set(), "full");
    assert!(full["all"]["total"].as_u64().unwrap() > 20, "{full}");
    chart.require_shader_set("full".into()).unwrap();
    assert_eq!(
        status(&mut chart)["all"]["total"],
        full["all"]["total"],
        "a second request schedules nothing"
    );
    show_heatmap(&mut chart);
    complete_within(&mut chart, 180.0, "the heatmap after a mid-compile upgrade").await;
    assert_eq!(status(&mut chart)["all"]["failed"], 0);
}

/// An upgrade once every basic compile has settled schedules the full set,
/// and a heatmap shown then completes.
#[wasm_bindgen_test(async)]
async fn an_upgrade_after_the_basic_compiles_settled_completes() {
    hook(Some(4));
    let mut chart = PageChart::create(canvas()).await.unwrap();
    within(&mut chart, 180.0, "the basic set compiled", |chart| {
        status(chart)["all"]["compiling"] == 0
    })
    .await;
    chart.require_shader_set("full".into()).unwrap();
    let full = status(&mut chart);
    assert!(full["all"]["total"].as_u64().unwrap() > 20, "{full}");
    assert!(full["all"]["compiling"].as_u64().unwrap() > 0, "{full}");
    show_heatmap(&mut chart);
    complete_within(&mut chart, 180.0, "the heatmap after the upgrade").await;
}

/// A compile the browser rejects is counted as failed, blocks no other
/// compile, and the series that needs it is drawn: the draw creates the
/// pipeline itself.
#[wasm_bindgen_test(async)]
async fn a_rejected_compile_blocks_nothing() {
    hook(Some(2));
    js_sys::eval("globalThis.__queue.reject = 'figgy field columnar pipeline'").unwrap();
    let mut chart = PageChart::create(canvas()).await.unwrap();
    show_heatmap(&mut chart);
    complete_within(&mut chart, 120.0, "the heatmap with a rejected compile").await;
    within(&mut chart, 180.0, "the rest of the set compiled", |chart| {
        status(chart)["all"]["compiling"] == 0
    })
    .await;
    let after = status(&mut chart);
    assert!(after["all"]["failed"].as_u64().unwrap() >= 1, "{after}");
    assert_eq!(
        after["all"]["ready"].as_u64().unwrap() + after["all"]["failed"].as_u64().unwrap(),
        after["all"]["total"].as_u64().unwrap()
    );
}

/// A chart waiting in `first_frame_ready` for a compile that settles only
/// when the device is lost: losing the device ends the wait, and every
/// open compile ends as device lost.
#[wasm_bindgen_test(async)]
async fn device_loss_ends_a_wait_on_an_open_compile() {
    hook(Some(1));
    js_sys::eval("globalThis.__queue.hold = 'figgy field columnar pipeline'").unwrap();
    let mut chart = PageChart::create(canvas()).await.unwrap();
    show_heatmap(&mut chart);
    chart.frame().unwrap();
    assert!(
        !chart.frame_complete(),
        "the heatmap waits for its pipeline"
    );
    // Lose the device once the held compile is in flight.
    js_sys::eval(
        "(async () => { const Q = globalThis.__queue; \
          while (!Q.labels.includes(Q.hold)) await new Promise(r => setTimeout(r, 20)); \
          Q.device.destroy(); })()",
    )
    .unwrap();
    // Ends with the device-loss error or with a frame; it must not hang
    // (the runner's time limit fails a hang).
    let _ = chart.first_frame_ready().await;
    let after = status(&mut chart);
    assert_eq!(after["all"]["compiling"], 0, "{after}");
}

/// The compiles issued so far on the devices requested since `hook`, the
/// devices of the charts the test created. Another device on the page (a
/// chart an earlier failed test leaked) is not counted.
fn issued_on_own_devices() -> u32 {
    number("globalThis.__queue.issuedOn.filter(d => globalThis.__queue.created.includes(d)).length")
}

/// A chart dropped while its compiles are in flight issues no further
/// compile: those in flight settle, and the rest are never issued. Counted
/// on the chart's own device: the hook is page-wide, and a chart an earlier
/// test leaked by panicking keeps compiling on its device.
#[wasm_bindgen_test(async)]
async fn a_dropped_chart_issues_no_more_compiles() {
    hook(Some(2));
    let mut chart = PageChart::create(canvas()).await.unwrap();
    assert_eq!(
        number("globalThis.__queue.created.length"),
        1,
        "the chart requested one device"
    );
    // No await between this count and the drop.
    let issued = issued_on_own_devices();
    assert!(issued >= 2, "{issued}");
    assert!(
        status(&mut chart)["all"]["total"].as_u64().unwrap() > issued as u64 + 20,
        "most of the set still waits"
    );
    drop(chart);
    let start = js_sys::Date::now();
    while number(
        "globalThis.__queue.inflightOn.filter(d => globalThis.__queue.created.includes(d)).length",
    ) > 0
    {
        assert!(
            js_sys::Date::now() - start < 60_000.0,
            "the dropped chart's compiles in flight never settled"
        );
        turn().await;
    }
    for _ in 0..30 {
        turn().await;
    }
    assert_eq!(
        issued_on_own_devices(),
        issued,
        "a dropped chart issues nothing more"
    );
}

/// Whether `label` was issued through the async compiler, and whether a
/// draw created it synchronously before its compile resolved.
fn issued_and_cold(label: &str) -> (bool, bool) {
    let issued = js_sys::eval(&format!("globalThis.__queue.labels.includes({label:?})"))
        .unwrap()
        .as_bool()
        .unwrap();
    let cold = js_sys::eval(&format!(
        "globalThis.__queue.cold.some(k => k.startsWith({label:?} + '|'))"
    ))
    .unwrap()
    .as_bool()
    .unwrap();
    (issued, cold)
}

/// A series of a module compiled only on demand: the first frame leaves it
/// out and issues the module's compile, the chart completes once it
/// resolves, and no draw creates `label` cold.
async fn waits_for_its_on_demand_module(chart: &mut PageChart, label: &str, what: &str) {
    assert!(
        !issued_and_cold(label).0,
        "{what}: {label} is not compiled before a chart needs it"
    );
    chart.frame().unwrap();
    assert!(!chart.frame_complete(), "{what}: the series waits at first");
    // Scheduled ahead of every waiting compile; issued when a slot frees.
    complete_within(chart, 120.0, what).await;
    chart.first_frame_ready().await.unwrap();
    let (issued, cold) = issued_and_cold(label);
    assert!(
        issued,
        "{what}: {label} issued on demand; status {}, cold {:?}",
        status_text(chart),
        js_sys::eval("globalThis.__queue.cold.join(' | ')")
            .unwrap()
            .as_string()
    );
    assert!(!cold, "{what}: {label} was created cold");
}

/// A 2D vector series waits for the vector module, compiled on demand.
#[wasm_bindgen_test(async)]
async fn a_vector_series_waits_for_its_module() {
    hook(Some(4));
    let mut chart = PageChart::create(canvas()).await.unwrap();
    for (id, values) in [
        ("vx", [0.0, 1.0, 2.0]),
        ("vy", [0.0, 1.0, 2.0]),
        ("vu", [1.0, 0.5, 0.0]),
        ("vv", [0.0, 0.5, 1.0]),
    ] {
        chart.register_column_f32(id, &values).unwrap();
    }
    use renderer::Color;
    use renderer::data_config::{VectorComponents, VectorPivot, VectorScale, VectorStyle};
    let arrows = series(
        "arrows",
        "vx",
        "vy",
        DataRenderType::Vector(
            VectorSeries::new(VectorComponents::Points {
                u: "vu".into(),
                v: "vv".into(),
                w: None,
            })
            .with_style(
                VectorStyle::new()
                    .with_color(Color::BLACK)
                    .with_width_px(2.0)
                    .with_scale(VectorScale::Data { factor: 1.0 })
                    .with_pivot(VectorPivot::Tail)
                    .with_head_length_px(8.0)
                    .with_head_width_px(8.0)
                    .with_min_length_px(0.0)
                    .with_color_map(None)
                    .with_auto_scale(false),
            ),
        ),
    );
    chart
        .set_series_json(&serde_json::to_string(&vec![arrows]).unwrap())
        .unwrap();
    waits_for_its_on_demand_module(&mut chart, "figgy vector points pipeline", "vector").await;
}

/// A heatmap drawn as a 3D surface waits for the surface module, compiled
/// on demand.
#[wasm_bindgen_test(async)]
async fn a_3d_surface_waits_for_its_module() {
    hook(Some(4));
    let mut chart = PageChart::create(canvas()).await.unwrap();
    show_heatmap(&mut chart);
    let mut series: serde_json::Value =
        serde_json::from_str(&chart.get_series_json().unwrap()).unwrap();
    series[0]["render_type"]["Heatmap"]["surface"] = serde_json::json!({});
    chart.set_series_json(&series.to_string()).unwrap();
    let mut config: renderer::Config =
        serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    config.set_view_3d(Some(renderer::View3d::default()));
    chart
        .set_config_json(&serde_json::to_string(&config).unwrap())
        .unwrap();
    waits_for_its_on_demand_module(&mut chart, "figgy surface pipeline", "3D surface").await;
}

/// A molecule (#560) waits for its impostor module, compiled on demand,
/// and the rest of the chart draws meanwhile; its picked pass is not
/// compiled without a selection.
#[wasm_bindgen_test(async)]
async fn a_molecule_waits_for_its_module() {
    hook(Some(4));
    let mut chart = PageChart::create(canvas()).await.unwrap();
    for (id, values) in [
        ("ax", [3.0, 3.8, 7.0]),
        ("ay", [5.0, 5.6, 5.0]),
        ("az", [5.0, 5.0, 5.0]),
        ("el", [8.0, 1.0, 6.0]),
        ("from", [0.0, 0.0, 0.0]),
        ("to", [1.0, 1.0, 1.0]),
    ] {
        chart.register_column_f32(id, &values).unwrap();
    }
    let mut config: renderer::Config =
        serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    for axis in [
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ] {
        axis.min = 0.0;
        axis.max = 10.0;
    }
    config.set_view_3d(Some(renderer::View3d::default()));
    chart
        .set_config_json(&serde_json::to_string(&config).unwrap())
        .unwrap();
    let molecule = SeriesConfig::molecule("mol", "ax", "ay", "az", "el").with_render_type(
        DataRenderType::Molecule(
            renderer::MoleculeSeries::new("el")
                .with_bonds(Some(renderer::MoleculeBonds::new("from", "to"))),
        ),
    );
    chart
        .set_series_json(&serde_json::to_string(&vec![molecule]).unwrap())
        .unwrap();
    waits_for_its_on_demand_module(&mut chart, "figgy molecule pipeline", "molecule").await;
    let (issued, _) = issued_and_cold("figgy molecule picked pipeline");
    assert!(!issued, "the picked pipeline waits for a selection");
}

/// A cartoon (#562) waits for its module, compiled on demand, and the rest
/// of the chart draws meanwhile; its picked pass is not compiled without a
/// selection.
#[wasm_bindgen_test(async)]
async fn a_cartoon_waits_for_its_module() {
    hook(Some(4));
    let mut chart = PageChart::create(canvas()).await.unwrap();
    for (id, values) in [
        ("cx", [2.0, 5.0, 8.0]),
        ("cy", [5.0, 5.6, 5.0]),
        ("cz", [5.0, 5.0, 5.0]),
        ("ss", [0.0, 0.0, 0.0]),
    ] {
        chart.register_column_f32(id, &values).unwrap();
    }
    let mut config: renderer::Config =
        serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    for axis in [
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ] {
        axis.min = 0.0;
        axis.max = 10.0;
    }
    config.set_view_3d(Some(renderer::View3d::default()));
    chart
        .set_config_json(&serde_json::to_string(&config).unwrap())
        .unwrap();
    let cartoon = SeriesConfig::cartoon("trace", "cx", "cy", "cz", "ss");
    chart
        .set_series_json(&serde_json::to_string(&vec![cartoon]).unwrap())
        .unwrap();
    waits_for_its_on_demand_module(&mut chart, "figgy cartoon pipeline", "cartoon").await;
    let (issued, _) = issued_and_cold("figgy cartoon picked pipeline");
    assert!(!issued, "the picked pipeline waits for a selection");
}

/// A ternary region fill waits for the region module, compiled on demand.
#[wasm_bindgen_test(async)]
async fn a_ternary_region_waits_for_its_module() {
    hook(Some(4));
    let mut chart = PageChart::create(canvas()).await.unwrap();
    for (id, values) in [
        ("ta", [60.0, 20.0, 20.0]),
        ("tb", [20.0, 60.0, 20.0]),
        ("tc", [20.0, 20.0, 60.0]),
    ] {
        chart.register_column_f32(id, &values).unwrap();
    }
    let mut config: renderer::Config =
        serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    config.set_ternary(Some(renderer::TernaryOptions::new()));
    chart
        .set_config_json(&serde_json::to_string(&config).unwrap())
        .unwrap();
    let region = series(
        "region",
        "ta",
        "tb",
        DataRenderType::Ternary(
            TernarySeries::new("tc").with_region(Some(
                renderer::TernaryRegionStyle::new()
                    .with_color(renderer::Color::BLACK)
                    .with_opacity(0.5),
            )),
        ),
    );
    chart
        .set_series_json(&serde_json::to_string(&vec![region]).unwrap())
        .unwrap();
    waits_for_its_on_demand_module(
        &mut chart,
        "figgy ternary region cover pipeline",
        "ternary region",
    )
    .await;
    // The ring-start scan the fill dispatches first was compiled in the
    // background too, never on the page's thread.
    assert_eq!(
        issued_and_cold("figgy ternary ring scan pipeline"),
        (true, false),
        "the ring-start scan compiled in the background"
    );
}

/// The status object splits what the screen needs from everything;
/// `series_ready` resolves when the chart is drawn whole and rejects with
/// the failed compile's label and kind; `pipeline_failures` lists it.
#[wasm_bindgen_test(async)]
async fn the_status_api_reports_the_screen_and_failures() {
    hook(Some(2));
    let mut chart = PageChart::create(canvas()).await.unwrap();
    show_heatmap(&mut chart);
    chart.frame().unwrap();
    let before = status(&mut chart);
    assert_eq!(before["screen"]["total"], 1, "{before}");
    assert!(before["all"]["total"].as_u64().unwrap() > 20, "{before}");
    assert_eq!(before["frame_complete"], false);
    chart.series_ready().await.unwrap();
    let after = status(&mut chart);
    assert_eq!(after["frame_complete"], true, "{after}");
    assert_eq!(after["screen"]["ready"], 1, "{after}");
    assert_eq!(after["screen"]["compiling"], 0, "{after}");
    assert_eq!(chart.pipeline_failures().unwrap().length(), 0);

    // A second chart whose heatmap compile the browser rejects.
    hook(Some(2));
    js_sys::eval("globalThis.__queue.reject = 'figgy field columnar pipeline'").unwrap();
    let mut rejected = PageChart::create(canvas()).await.unwrap();
    show_heatmap(&mut rejected);
    let error = rejected.series_ready().await.unwrap_err();
    let get = |key: &str| {
        js_sys::Reflect::get(&error, &key.into())
            .unwrap()
            .as_string()
            .unwrap()
    };
    assert_eq!(get("label"), "figgy field columnar pipeline");
    assert_eq!(get("kind"), "rejected");
    // The series is drawn all the same: the draw creates the pipeline.
    assert!(rejected.frame_complete());
    let failures = rejected.pipeline_failures().unwrap();
    assert_eq!(failures.length(), 1);
    let failure = failures.get(0);
    assert_eq!(
        js_sys::Reflect::get(&failure, &"kind".into()).unwrap(),
        "rejected"
    );
    assert!(rejected.pipelines_ready().await.is_err());
}

/// An export while the chart's pipelines compile compiles its own (the
/// export target's format) in the background and waits for them, so none
/// is created cold on the main thread, and the picture is the chart.
#[wasm_bindgen_test(async)]
async fn an_export_compiles_its_pipelines_in_the_background() {
    hook(Some(4));
    let mut chart = PageChart::create(canvas()).await.unwrap();
    show_heatmap(&mut chart);
    chart.frame().unwrap();
    let png = chart.export_png(1.0).await.unwrap();
    assert!(png.length() > 0);
    let export_key = "figgy field columnar pipeline|rgba16float";
    let has = |list: &str| {
        js_sys::eval(&format!(
            "globalThis.__queue.{list}.includes({export_key:?})"
        ))
        .unwrap()
        .as_bool()
        .unwrap()
    };
    assert!(
        has("keys"),
        "the export's heatmap pipeline compiled in the background"
    );
    assert!(
        !has("cold"),
        "the export's heatmap pipeline was not created cold"
    );
    // The export drew the heatmap: it differs from an export without it.
    chart.set_series_json("[]").unwrap();
    let empty = chart.export_png(1.0).await.unwrap();
    assert_ne!(png.to_vec(), empty.to_vec());
}

/// A drawn chart queues what its first pick needs (#363, #381): its frames
/// schedule the picker's gate and reduce pipelines and the nearest-datum
/// kernel on the compile queue, and the first pick waits for those compiles
/// instead of starting its own. Each pick pipeline is compiled once through
/// the browser's async API and none is created cold on the page's thread;
/// the pick still answers, and a miss answers the nearest datum.
#[wasm_bindgen_test(async)]
async fn a_drawn_charts_first_pick_compiles_each_pipeline_once() {
    hook(Some(4));
    let mut chart = PageChart::create(canvas()).await.unwrap();
    chart.register_column_f32("px", &[0.0, 1.0, 2.0]).unwrap();
    chart.register_column_f32("py", &[0.0, 1.0, 2.0]).unwrap();
    support::add_line(&mut chart, "line", "px", "py", 2.0, "line").unwrap();
    let mut config: serde_json::Value =
        serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    for axis in ["bottom_x", "left_y"] {
        config[axis]["min"] = 0.0.into();
        config[axis]["max"] = 2.0.into();
    }
    chart.set_config_json(&config.to_string()).unwrap();
    complete_within(&mut chart, 120.0, "the line chart").await;
    // The frames issued pick compiles before any pick: the warm-up, ahead
    // of the draw compiles still waiting.
    let before =
        number("globalThis.__queue.labels.filter(l => l.startsWith('figgy GPU pick ')).length");
    assert!(before >= 1, "the drawn chart queued its pick pipelines");
    let picked = chart.pick_point(160.0, 120.0, 400.0).await.unwrap();
    let report = || {
        js_sys::JSON::stringify(&js_sys::eval("globalThis.__queue").unwrap())
            .unwrap()
            .as_string()
            .unwrap_or_default()
    };
    for label in [
        "figgy GPU pick X gate pipeline",
        "figgy GPU pick Y gate pipeline",
        "figgy GPU pick candidate reduction pipeline",
        "figgy GPU pick nearest-datum pipeline",
    ] {
        let compiled = number(&format!(
            "globalThis.__queue.labels.filter(l => l === '{label}').length"
        ));
        assert_eq!(compiled, 1, "{label} compiled once: {}", report());
    }
    let cold =
        number("globalThis.__queue.cold.filter(k => k.startsWith('figgy GPU pick ')).length");
    assert_eq!(cold, 0, "no pick pipeline was created cold: {}", report());
    let picked: serde_json::Value = support::value(&picked);
    assert_eq!(picked["series_id"], "line");
    // Far from the ink, a miss still names the line's nearest datum.
    let missed = chart.pick_point(2.0, 2.0, 1.0).await.unwrap();
    let missed: serde_json::Value = support::value(&missed);
    assert!(missed["series_id"].is_null(), "{missed}");
    assert_eq!(missed["nearest"][0]["series_id"], "line", "{missed}");
}

/// A dashed line waits for the arc prefix scan, a compute module compiled
/// on demand.
#[wasm_bindgen_test(async)]
async fn a_dashed_line_waits_for_its_arc_scan() {
    hook(Some(4));
    let mut chart = PageChart::create(canvas()).await.unwrap();
    chart.register_column_f32("lx", &[0.0, 1.0, 2.0]).unwrap();
    chart.register_column_f32("ly", &[0.0, 2.0, 1.0]).unwrap();
    support::add_line(&mut chart, "dashed", "lx", "ly", 2.0, "dashed").unwrap();
    let mut series: serde_json::Value =
        serde_json::from_str(&chart.get_series_json().unwrap()).unwrap();
    series[0]["render_type"]["Line"]["line"]["line_style"] = "Dash".into();
    chart.set_series_json(&series.to_string()).unwrap();
    waits_for_its_on_demand_module(&mut chart, "figgy arc scan pipeline", "dashed line").await;
}

/// A histogram waits for its envelope's compute pass, compiled on demand.
#[wasm_bindgen_test(async)]
async fn a_histogram_waits_for_its_envelope_scan() {
    use renderer::data_config::{BarOrientation, DataBarStyleConfig};
    hook(Some(4));
    let mut chart = PageChart::create(canvas()).await.unwrap();
    chart
        .register_column_f32("edges", &[0.0, 1.0, 2.0, 3.0, 4.0])
        .unwrap();
    chart
        .register_column_f32("heights", &[1.0, 3.0, 2.0, 4.0])
        .unwrap();
    let bars = series(
        "bars",
        "edges",
        "heights",
        DataRenderType::Histogram(
            HistogramSeries::new().with_bar(
                DataBarStyleConfig::new()
                    .with_fill_color(renderer::Color::BLACK)
                    .with_border_color(renderer::Color::BLACK)
                    .with_border_width(0.0)
                    .with_baseline(0.0)
                    .with_gap_px(0.0)
                    .with_width_ratio(1.0)
                    .with_orientation(BarOrientation::Vertical)
                    .with_bar_style_overrides(None),
            ),
        ),
    );
    chart
        .set_series_json(&serde_json::to_string(&vec![bars]).unwrap())
        .unwrap();
    chart.fit_ranges().unwrap();
    waits_for_its_on_demand_module(&mut chart, "histogram pixel maxima", "histogram").await;
}

/// Contour labels wait for the label anchor compute module, compiled on
/// demand.
#[wasm_bindgen_test(async)]
async fn contour_labels_wait_for_their_anchor_scan() {
    hook(Some(4));
    let mut chart = PageChart::create(canvas()).await.unwrap();
    for (id, values) in [
        ("gx", [0.0, 1.0, 2.0]),
        ("gy", [0.0, 1.0, 2.0]),
        ("p0", [0.0, 1.0, 2.0]),
        ("p1", [1.0, 2.0, 3.0]),
        ("p2", [2.0, 3.0, 4.0]),
    ] {
        chart.register_column_f32(id, &values).unwrap();
    }
    let mut config: serde_json::Value =
        serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    for axis in ["bottom_x", "left_y"] {
        config[axis]["min"] = 0.0.into();
        config[axis]["max"] = 2.0.into();
    }
    let mut bar = renderer::default::default_colorbar_options();
    bar.axis.min = 0.0;
    bar.axis.max = 4.0;
    bar.axis.major_spacing = 1.0;
    config["colorbar"] = serde_json::to_value(&bar).unwrap();
    chart.set_config_json(&config.to_string()).unwrap();
    let contour = serde_json::json!([{
        "series_id": "contour",
        "x_column": "gx",
        "y_column": "gy",
        "render_type": {
            "Contour": {
                "matrix": {
                    "columns": ["p0", "p1", "p2"],
                    "orientation": "ColumnsAreX",
                    "grid_layout": "Centers"
                },
                "contour": {
                    "levels": [2.0],
                    "line": {
                        "line_style": "Solid",
                        "line_color": {"r": 0.0, "g": 0.0, "b": 0.0, "a": 1.0},
                        "line_width": 1.0
                    },
                    "labels": {
                        "visible": true,
                        "font_size": 10.0,
                        "format": "Decimal",
                        "significant_digits": 2,
                        "spacing_px": 80.0,
                        "anchors": []
                    }
                }
            }
        }
    }]);
    chart.set_series_json(&contour.to_string()).unwrap();
    waits_for_its_on_demand_module(
        &mut chart,
        "figgy contour anchor seed pipeline",
        "contour labels",
    )
    .await;
}

/// Every typed data pick kernel's pipeline label (#327).
const DATA_PICK_KERNELS: [&str; 16] = [
    "figgy histogram data pick pipeline",
    "figgy field contour data pick pipeline",
    "figgy field cell data pick pipeline",
    "figgy vector grid data pick pipeline",
    "figgy category bar data pick pipeline",
    "figgy box plot data pick pipeline",
    "figgy range bar data pick pipeline",
    "figgy violin data pick pipeline",
    "figgy parallel data pick pipeline",
    "figgy triangle mesh data pick pipeline",
    "figgy bar value label data pick pipeline",
    "figgy box plot value label data pick pipeline",
    "figgy radar value label data pick pipeline",
    "figgy range bar value label data pick pipeline",
    "accumulate_data",
    "accumulate_point",
];

/// Whether `label` was created synchronously at any point (`cold` or not).
fn created_sync(label: &str) -> bool {
    js_sys::eval(&format!(
        "globalThis.__queue.cold.some(k => k.startsWith({label:?} + '|'))"
    ))
    .unwrap()
    .as_bool()
    .unwrap()
}

/// #327: a data pick compiles only the kernels its chart dispatches. A
/// line chart's pick compiles no data pick kernel; a heatmap's compiles its
/// two field kernels through the browser's async compiler, so neither is
/// created cold, and none of the other eleven.
#[wasm_bindgen_test(async)]
async fn a_data_pick_compiles_only_its_charts_kernels() {
    hook(Some(4));
    let mut chart = PageChart::create(canvas()).await.unwrap();
    chart.register_column_f32("lx", &[0.0, 1.0, 2.0]).unwrap();
    chart.register_column_f32("ly", &[0.0, 1.0, 2.0]).unwrap();
    support::add_line(&mut chart, "line", "lx", "ly", 2.0, "line").unwrap();
    chart.pick_data(160.0, 120.0, 4.0).await.unwrap();
    for label in DATA_PICK_KERNELS {
        assert!(
            !issued_and_cold(label).0 && !created_sync(label),
            "a line chart's data pick compiled {label}"
        );
    }

    show_heatmap(&mut chart);
    chart.pick_data(160.0, 120.0, 4.0).await.unwrap();
    for label in DATA_PICK_KERNELS {
        let field = matches!(
            label,
            "figgy field contour data pick pipeline" | "figgy field cell data pick pipeline"
        );
        let (issued, cold) = issued_and_cold(label);
        if field {
            assert!(issued, "the heatmap's pick compiled {label} asynchronously");
            assert!(!cold, "{label} was created cold");
        } else {
            assert!(
                !issued && !created_sync(label),
                "a heatmap's data pick compiled {label}"
            );
        }
    }
}

/// A radial chart compiles its pipelines through the browser's
/// asynchronous compiler at registration (#512, #572): the radial surfaces
/// and pick pipelines are issued with `createRenderPipelineAsync` /
/// `createComputePipelineAsync`, and no draw, the first frame included,
/// creates them cold, now that they live in the renderer's target
/// pipeline set and are built for its sample count.
#[wasm_bindgen_test(async)]
async fn a_radial_chart_compiles_its_pipelines_asynchronously() {
    hook(Some(4));
    let document = serde_json::to_string(&renderer::RadialChart::new().with_slices(vec![
        renderer::RadialSlice::new("A", 25.0, renderer::Color::new(1.0, 0.0, 0.0, 1.0)),
        renderer::RadialSlice::new("B", 75.0, renderer::Color::new(0.0, 0.0, 1.0, 1.0)),
    ]))
    .unwrap();
    let chart =
        figgy::FiggyRadialChart::create(canvas(), "radial", support::js_text(&document), 320, 240)
            .await
            .unwrap();
    for label in ["radial surfaces", "radial pick"] {
        let (issued, cold) = issued_and_cold(label);
        assert!(issued, "{label} compiled asynchronously");
        assert!(!cold, "{label} created cold on the draw path");
    }
    drop(chart);
}

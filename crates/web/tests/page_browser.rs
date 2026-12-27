//! One page, several charts (#722): the charts share the page's renderer
//! and columns, a column several charts draw is stored once, and a long
//! call on one chart does not hold the others.
#![cfg(target_arch = "wasm32")]

use figgy::FiggyPage;
use wasm_bindgen::JsValue;
use wasm_bindgen_test::*;

mod support;
use support::{
    canvas_320x240, prepare_export, run_export, run_export_marks, run_export_paper,
    run_export_vector, value,
};

wasm_bindgen_test_configure!(run_in_browser);

async fn page_with(ids: &[&str]) -> FiggyPage {
    let mut page = FiggyPage::create(JsValue::UNDEFINED)
        .await
        .expect("create page");
    for id in ids {
        page.add_chart((*id).into(), canvas_320x240())
            .expect("add chart");
    }
    page
}

fn line_series(series: &str, x: &str, y: &str) -> String {
    serde_json::to_string(&[renderer::SeriesConfig::line(series, x, y)]).unwrap()
}

fn series_ids(page: &mut FiggyPage, chart: &str) -> Vec<String> {
    let series: serde_json::Value =
        serde_json::from_str(&page.get_series_json(chart).unwrap()).unwrap();
    series
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["series_id"].as_str().unwrap().to_owned())
        .collect()
}

fn pool_column_bytes(page: &mut FiggyPage) -> f64 {
    let status = value(&page.gpu_memory_status().unwrap());
    status["sources"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|source| source["encoded_bytes"].as_f64())
        .sum()
}

fn f64_column(len: usize) -> js_sys::Float64Array {
    let values: Vec<f64> = (0..len).map(|i| i as f64).collect();
    js_sys::Float64Array::from(&values[..])
}

/// A column the charts of a page share is registered and stored once,
/// whatever the number of charts that draw it.
#[wasm_bindgen_test(async)]
async fn a_shared_column_is_stored_once_for_every_chart() {
    let ids: Vec<String> = (0..8).map(|i| format!("c{i}")).collect();
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let mut page = page_with(&refs[..1]).await;
    page.register_column_f64("x", f64_column(4096)).unwrap();
    page.register_column_f64("y", f64_column(4096)).unwrap();
    page.set_series_json("c0", &line_series("s", "x", "y"))
        .unwrap();
    let one = pool_column_bytes(&mut page);
    for id in &refs[1..] {
        page.add_chart((*id).into(), canvas_320x240()).unwrap();
        page.set_series_json(id, &line_series("s", "x", "y"))
            .unwrap();
        page.frame(id).unwrap();
    }
    assert_eq!(pool_column_bytes(&mut page), one);
    assert_eq!(page.chart_ids(), ids);
}

/// A duplicate column id is refused; an update shows in every chart; a
/// removed chart leaves its columns to the others, and a removed column
/// takes its series from every chart.
#[wasm_bindgen_test(async)]
async fn columns_are_page_data() {
    let mut page = page_with(&["a", "b"]).await;
    page.register_column_f64("x", f64_column(16)).unwrap();
    page.register_column_f64("y", f64_column(16)).unwrap();
    let error = page.register_column_f64("x", f64_column(8)).unwrap_err();
    assert!(support::code(&error).is_some(), "{error:?}");
    for chart in ["a", "b"] {
        page.set_series_json(chart, &line_series("s", "x", "y"))
            .unwrap();
    }
    let before = page.column_revision("y").unwrap();
    page.update_register_column_f64("y", f64_column(32))
        .unwrap();
    assert!(page.column_revision("y").unwrap() > before);
    for chart in ["a", "b"] {
        page.frame(chart).unwrap();
    }

    assert!(page.remove_chart("a").unwrap());
    assert!(!page.remove_chart("a").unwrap());
    assert!(page.column_revision("x").is_some());
    assert_eq!(series_ids(&mut page, "b"), ["s"]);
    page.frame("b").unwrap();

    page.add_chart("c".into(), canvas_320x240()).unwrap();
    page.set_series_json("c", &line_series("s", "x", "y"))
        .unwrap();
    assert!(page.remove_column("y").unwrap());
    assert!(series_ids(&mut page, "b").is_empty());
    assert!(series_ids(&mut page, "c").is_empty());
    assert!(!page.remove_column("y").unwrap());
    let error = page.frame("a").unwrap_err();
    assert_eq!(support::code(&error).as_deref(), Some("unknown_chart"));
    let error = page.add_chart("b".into(), canvas_320x240()).unwrap_err();
    assert_eq!(support::code(&error).as_deref(), Some("duplicate_id"));
}

/// While one chart's export is in flight, another chart draws and takes
/// edits: the step holds no borrow of the page.
#[wasm_bindgen_test(async)]
async fn an_export_in_flight_holds_no_other_chart() {
    let mut page = page_with(&["a", "b"]).await;
    page.register_column_f64("x", f64_column(64)).unwrap();
    page.register_column_f64("y", f64_column(64)).unwrap();
    for chart in ["a", "b"] {
        page.set_series_json(chart, &line_series("s", "x", "y"))
            .unwrap();
    }
    // Compile what the export draws with first, so the step is submitted.
    let _ = run_export(&mut page, "a", "png", 1.0, None).await.unwrap();
    let mut step = page.begin_export("a", "png", 1.0).unwrap();
    assert_eq!(step.next(), "wait");
    let wait = step.wait();
    page.frame("b").unwrap();
    page.set_series_json("b", &line_series("t", "x", "y"))
        .unwrap();
    page.frame("b").unwrap();
    wait.await.unwrap();
    assert_eq!(step.next(), "png");
    let png = step.take_png().unwrap();
    assert!(png.length() > 8);
    // The same chart's export, awaited whole, is the same image.
    let again: js_sys::Uint8Array = run_export(&mut page, "a", "png", 1.0, None)
        .await
        .unwrap()
        .into();
    assert_eq!(png.to_vec(), again.to_vec());
}
/// `prepareExport` compiles what the export draws with ahead (#795): the
/// export that follows is submitted at once, with no compile to wait for,
/// and draws the image an unprepared export draws. After
/// `releaseExportPipelines` the export still draws it.
#[wasm_bindgen_test(async)]
async fn a_prepared_export_waits_for_no_compile() {
    let mut page = page_with(&["a"]).await;
    page.register_column_f64("x", f64_column(64)).unwrap();
    page.register_column_f64("y", f64_column(64)).unwrap();
    page.set_series_json("a", &line_series("s", "x", "y"))
        .unwrap();
    page.frame("a").unwrap();
    prepare_export(&mut page, "a", 2.0).await.unwrap();
    let mut step = page.begin_export("a", "png", 2.0).unwrap();
    assert_eq!(step.next(), "wait");
    step.wait().await.unwrap();
    assert_eq!(
        step.next(),
        "png",
        "the prepared export waited for compiles"
    );
    let prepared = step.take_png().unwrap().to_vec();
    page.release_export_pipelines();
    let released: js_sys::Uint8Array = run_export(&mut page, "a", "png", 2.0, None)
        .await
        .unwrap()
        .into();
    assert_eq!(prepared, released.to_vec());
    let error = prepare_export(&mut page, "missing", 1.0).await.unwrap_err();
    assert_eq!(support::code(&error).as_deref(), Some("unknown_chart"));
}

/// An SVG or PDF export with vector data marks writes a line series as
/// paths instead of an image of the data (#752); the default still embeds
/// it, and a PNG export has no vector data.
#[wasm_bindgen_test(async)]
async fn a_vector_export_writes_vector_data_marks_on_request() {
    let mut page = page_with(&["a"]).await;
    page.register_column_f64("x", f64_column(64)).unwrap();
    page.register_column_f64("y", f64_column(64)).unwrap();
    page.set_series_json("a", &line_series("s", "x", "y"))
        .unwrap();
    let image = run_export(&mut page, "a", "svg", 1.0, None)
        .await
        .unwrap()
        .as_string()
        .expect("an SVG document");
    assert!(
        image.contains("data:image/png;base64,"),
        "the data is an image"
    );
    let marks = run_export_marks(&mut page, "a", "svg", 1.0)
        .await
        .unwrap()
        .as_string()
        .expect("an SVG document");
    assert!(
        !marks.contains("data:image/png;base64,"),
        "the line is vector content"
    );
    assert!(marks.contains("<path"), "the line is a path");
    let error = run_export_marks(&mut page, "missing", "svg", 1.0)
        .await
        .unwrap_err();
    assert_eq!(support::code(&error).as_deref(), Some("unknown_chart"));
    let has = |bytes: &[u8], needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    let pdf = |value: JsValue| js_sys::Uint8Array::new(&value).to_vec();
    let image = pdf(run_export(&mut page, "a", "pdf", 1.0, None).await.unwrap());
    assert!(
        has(&image, b"/Subtype /Image"),
        "the PDF's data is an image"
    );
    let marks = pdf(run_export_marks(&mut page, "a", "pdf", 1.0).await.unwrap());
    assert!(marks.starts_with(b"%PDF-"), "a PDF document");
    assert!(
        !has(&marks, b"/Subtype /Image"),
        "the PDF's line is vector content"
    );
    let error = run_export_marks(&mut page, "a", "png", 1.0)
        .await
        .unwrap_err();
    assert_eq!(support::code(&error).as_deref(), Some("invalid_argument"));
}

/// The PDF `pdf`'s deflated streams, inflated and joined; streams that do
/// not inflate (embedded font programs are stored as they are) are left out.
fn inflated_streams(pdf: &[u8]) -> Vec<u8> {
    use std::io::Read as _;
    let find = |from: usize, needle: &[u8]| {
        pdf[from..]
            .windows(needle.len())
            .position(|w| w == needle)
            .map(|at| from + at)
    };
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(start) = find(at, b"stream\n") {
        let body = start + b"stream\n".len();
        let Some(end) = find(body, b"\nendstream") else {
            break;
        };
        let mut inflated = Vec::new();
        if flate2::read::ZlibDecoder::new(&pdf[body..end])
            .read_to_end(&mut inflated)
            .is_ok()
        {
            out.extend_from_slice(&inflated);
            out.push(b'\n');
        }
        at = end + b"\nendstream".len();
    }
    out
}

/// An SVG or PDF export with text as text (#793) writes the labels as
/// `<text>` runs or PDF text with embedded subsets and a ToUnicode map;
/// an unknown text mode is refused.
#[wasm_bindgen_test(async)]
async fn a_vector_export_writes_text_as_text_on_request() {
    let mut page = page_with(&["a"]).await;
    page.register_column_f64("x", f64_column(64)).unwrap();
    page.register_column_f64("y", f64_column(64)).unwrap();
    page.set_series_json("a", &line_series("s", "x", "y"))
        .unwrap();
    for (text, embedded) in [("embedded", true), ("text", false)] {
        let svg = run_export_vector(&mut page, "a", "svg", 1.0, false, text)
            .await
            .unwrap()
            .as_string()
            .expect("an SVG document");
        assert!(svg.contains("<text "), "the labels are text");
        assert_eq!(svg.contains("@font-face"), embedded);
    }
    let pdf = js_sys::Uint8Array::new(
        &run_export_vector(&mut page, "a", "pdf", 1.0, true, "embedded")
            .await
            .unwrap(),
    )
    .to_vec();
    let has = |bytes: &[u8], needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    assert!(
        has(&pdf, b"/ToUnicode"),
        "the PDF's faces map their codes to text"
    );
    // The content streams are deflated: the labels' `Tj` text shows are
    // read in the inflated content.
    let content = inflated_streams(&pdf);
    assert!(has(&content, b" Tj"), "the PDF's labels are text");
    assert!(
        !has(&pdf, b"/Subtype /Image"),
        "with the data marks as paths"
    );
    let error = run_export_vector(&mut page, "a", "svg", 1.0, false, "glyphs")
        .await
        .unwrap_err();
    assert_eq!(support::code(&error).as_deref(), Some("invalid_argument"));
}

/// An SVG or PDF export on paper (#904) sets the SVG's size and the PDF's
/// MediaBox in points, millimetres converted; an unknown unit and a side
/// at zero are refused.
#[wasm_bindgen_test(async)]
async fn a_vector_export_takes_a_size_on_paper() {
    let mut page = page_with(&["a"]).await;
    page.register_column_f64("x", f64_column(64)).unwrap();
    page.register_column_f64("y", f64_column(64)).unwrap();
    page.set_series_json("a", &line_series("s", "x", "y"))
        .unwrap();
    let svg = run_export_paper(&mut page, "a", "svg", 1.0, (200.0, 100.0, "pt"))
        .await
        .unwrap()
        .as_string()
        .expect("an SVG document");
    assert!(
        svg.contains("width=\"200pt\" height=\"100pt\""),
        "{}",
        &svg[..300]
    );
    let pdf = js_sys::Uint8Array::new(
        &run_export_paper(&mut page, "a", "pdf", 1.0, (85.0, f64::NAN, "mm"))
            .await
            .unwrap(),
    )
    .to_vec();
    let has = |bytes: &[u8], needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    assert!(has(&pdf, b"/MediaBox [0 0 240.945 "), "85 mm wide");
    let error = run_export_paper(&mut page, "a", "svg", 1.0, (85.0, 40.0, "cm"))
        .await
        .unwrap_err();
    assert_eq!(support::code(&error).as_deref(), Some("invalid_argument"));
    let error = run_export_paper(&mut page, "a", "pdf", 1.0, (0.0, 40.0, "pt"))
        .await
        .unwrap_err();
    assert_eq!(support::code(&error).as_deref(), Some("invalid_paper_size"));
}

/// A radial chart's flat slices are written as paths with vector data
/// marks (#792), in SVG and PDF; slices that are not flat are refused with
/// `vector_data_unsupported`, and the default still embeds an image.
#[wasm_bindgen_test(async)]
async fn a_radial_chart_writes_flat_slices_as_marks() {
    let mut page = page_with(&[]).await;
    let slices = vec![
        renderer::RadialSlice::new("a", 3.0, renderer::Color::new(0.8, 0.2, 0.2, 1.0)),
        renderer::RadialSlice::new("b", 5.0, renderer::Color::new(0.2, 0.3, 0.8, 1.0)),
    ];
    let flat = renderer::RadialChart::new()
        .with_labels(renderer::RadialLabels::None)
        .with_slices(slices.clone())
        .with_style(renderer::RadialStyle::sunburst());
    let document = support::js_text(&serde_json::to_string(&flat).unwrap());
    support::add_radial(
        &mut page,
        "pie",
        canvas_320x240(),
        "radial",
        document,
        320,
        240,
    )
    .await
    .unwrap();
    let svg = run_export_marks(&mut page, "pie", "svg", 2.0)
        .await
        .unwrap()
        .as_string()
        .expect("an SVG document");
    assert!(!svg.contains("<image"), "the slices are vector content");
    assert!(svg.contains("<path"), "the slices are paths");
    let pdf = js_sys::Uint8Array::new(
        &run_export_marks(&mut page, "pie", "pdf", 1.0)
            .await
            .unwrap(),
    )
    .to_vec();
    let has = |needle: &[u8]| pdf.windows(needle.len()).any(|w| w == needle);
    assert!(
        pdf.starts_with(b"%PDF-") && !has(b"/Subtype /Image"),
        "the PDF's slices are paths"
    );
    let image = support::export_chart(&mut page, "pie", "svg", 1.0)
        .await
        .unwrap()
        .as_string()
        .expect("an SVG document");
    assert!(
        image.contains("<image"),
        "the default writes the slices as an image"
    );

    // A lit material is not flat: refused.
    let lit = renderer::RadialChart::new()
        .with_labels(renderer::RadialLabels::None)
        .with_slices(slices)
        .with_style(renderer::RadialStyle::sunburst().with_material(renderer::Material::Ceramic));
    let document = support::js_text(&serde_json::to_string(&lit).unwrap());
    support::add_radial(
        &mut page,
        "lit",
        canvas_320x240(),
        "radial",
        document,
        320,
        240,
    )
    .await
    .unwrap();
    let error = run_export_marks(&mut page, "lit", "svg", 1.0)
        .await
        .unwrap_err();
    assert_eq!(
        support::code(&error).as_deref(),
        Some("vector_data_unsupported")
    );
}

/// A fill pattern (#790) set through the wrapper's JSON draws in the PNG,
/// round-trips through the page's series, writes a tiling pattern in the
/// SVG and PDF data marks, and its legend swatch carries it.
#[wasm_bindgen_test(async)]
async fn a_fill_pattern_draws_and_exports_through_the_page() {
    use renderer::config::{Category, append_legend_entry, series_symbol_segments};
    use renderer::data_config::BarGroups;
    use renderer::{DataRenderType, FillPattern, FillPatternKind};
    let mut page = page_with(&["a"]).await;
    page.register_column_f64("pos", f64_column(3)).unwrap();
    page.register_column_f64("v", f64_column(3)).unwrap();
    let mut bars = renderer::SeriesConfig::category_bars("bars", "pos", "v");
    if let DataRenderType::CategoryBars(b) = &mut bars.render_type {
        b.style.material = renderer::Material::Flat;
        b.style.pattern = Some(FillPattern::new(FillPatternKind::Cross).with_spacing(5.0));
    }
    let mut config = renderer::default::default_config();
    config.bottom_x.categories = Some(
        vec![
            Category::new("a", "A"),
            Category::new("b", "B"),
            Category::new("c", "C"),
        ]
        .into(),
    );
    config.set_bar_groups(Some(BarGroups::new()));
    config.legend.visible = true;
    config.legend.content.segments.clear();
    append_legend_entry(
        &mut config.legend.content,
        series_symbol_segments(&bars, None),
        "bars",
    );
    page.set_config_json("a", &serde_json::to_string(&config).unwrap())
        .unwrap();
    page.set_series_json("a", &serde_json::to_string(&[&bars]).unwrap())
        .unwrap();
    let back: serde_json::Value =
        serde_json::from_str(&page.get_series_json("a").unwrap()).unwrap();
    assert_eq!(
        back[0]["render_type"]["CategoryBars"]["style"]["pattern"]["kind"], "Cross",
        "the pattern round-trips"
    );
    run_export(&mut page, "a", "png", 2.0, None)
        .await
        .expect("a PNG export");
    let svg = run_export_marks(&mut page, "a", "svg", 1.0)
        .await
        .unwrap()
        .as_string()
        .expect("an SVG document");
    assert!(svg.contains("<pattern id=\"p1\""), "a tiling pattern");
    assert!(svg.contains("fill=\"url(#p1)\""), "the bars use it");
    let pdf = js_sys::Uint8Array::new(&run_export_marks(&mut page, "a", "pdf", 1.0).await.unwrap())
        .to_vec();
    assert!(
        pdf.windows(14).any(|w| w == b"/PatternType 1"),
        "a PDF tiling pattern"
    );
}

/// Registering a column reads the typed array in place: wasm memory does
/// not grow by the column's size.
#[wasm_bindgen_test(async)]
async fn a_large_registration_does_not_grow_wasm_memory() {
    use wasm_bindgen::JsCast;
    let mut page = page_with(&["a"]).await;
    // Warm the registration path with a small column first.
    page.register_column_f32("warm", js_sys::Float32Array::new_with_length(1024))
        .unwrap();
    let memory = || {
        wasm_bindgen::memory()
            .unchecked_into::<js_sys::WebAssembly::Memory>()
            .buffer()
            .unchecked_into::<js_sys::ArrayBuffer>()
            .byte_length()
    };
    let column_bytes = 16 * 1024 * 1024;
    let values = js_sys::Float32Array::new_with_length(column_bytes / 4);
    let before = memory();
    page.register_column_f32("big", values).unwrap();
    let grown = memory() - before;
    assert!(
        grown < column_bytes / 4,
        "wasm memory grew by {grown} bytes for a {column_bytes}-byte column"
    );
}

/// The series ids an auto-managed legend lists.
fn legend_series(page: &mut FiggyPage, chart: &str) -> Vec<String> {
    let config: serde_json::Value =
        serde_json::from_str(&page.get_config_json(chart).unwrap()).unwrap();
    let mut ids: Vec<String> = config["legend"]["content"]["segments"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|segment| segment["series_id"].as_str().map(str::to_owned))
        .collect();
    ids.dedup();
    ids
}

/// `removeColumns` (#794) removes several columns at once with
/// `removeColumn`'s cascade: the series that read them leave every chart
/// and the auto-managed legends drop their rows. An id twice refuses the
/// whole call and nothing changes; an id that is not registered is skipped.
#[wasm_bindgen_test(async)]
async fn remove_columns_cascades_once_for_many() {
    let mut page = page_with(&["a", "b"]).await;
    for id in ["x", "y1", "y2", "y3"] {
        page.register_column_f64(id, f64_column(16)).unwrap();
    }
    let labelled = |id: &str, y: &str| {
        let mut series = renderer::SeriesConfig::line(id, "x", y);
        series.label = Some(renderer::text::RichText::plain(
            id,
            renderer::Color::BLACK,
            12.0,
            "",
        ));
        series
    };
    let two = serde_json::to_string(&[labelled("s1", "y1"), labelled("s2", "y2")]).unwrap();
    page.set_series_json("a", &two).unwrap();
    page.set_series_json("b", &line_series("s3", "x", "y3"))
        .unwrap();
    // An auto-managed legend lists the labelled series.
    page.reset_legend_from_series_labels("a").unwrap();
    assert_eq!(legend_series(&mut page, "a"), ["s1", "s2"]);

    let error = page
        .remove_columns(vec!["y1".into(), "y3".into(), "y1".into()])
        .unwrap_err();
    assert!(support::code(&error).is_some(), "{error:?}");
    assert_eq!(series_ids(&mut page, "a"), ["s1", "s2"]);
    assert_eq!(series_ids(&mut page, "b"), ["s3"]);
    assert_eq!(legend_series(&mut page, "a"), ["s1", "s2"]);
    assert!(page.column_revision("y1").is_some());

    assert_eq!(
        page.remove_columns(vec!["missing".into(), "y3".into(), "y1".into()])
            .unwrap(),
        2
    );
    assert_eq!(series_ids(&mut page, "a"), ["s2"]);
    assert!(series_ids(&mut page, "b").is_empty());
    assert_eq!(legend_series(&mut page, "a"), ["s2"]);
    assert!(page.column_revision("y1").is_none());
    assert!(page.column_revision("y3").is_none());
    assert!(page.column_revision("y2").is_some());
    for chart in ["a", "b"] {
        page.frame(chart).unwrap();
    }
    assert_eq!(page.remove_columns(vec!["y1".into()]).unwrap(), 0);
}

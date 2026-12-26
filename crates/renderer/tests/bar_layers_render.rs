//! Bars counted across layers (#770): with `BarGroups::across_layers` on,
//! the category bars, box plots and range bars of a chart's overlays share
//! the slots of its base layer, so bars on the left and the right Y axis
//! stand side by side instead of covering each other. Each bar keeps its
//! own layer's value axis; the pick, the picked highlight and the SVG and
//! PDF exports see the same slots. With the switch off nothing changes.
#![cfg(not(target_arch = "wasm32"))]

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/pdf_raster.rs"]
mod pdf_raster;
#[path = "support/pdf_structure.rs"]
mod pdf_structure;
#[path = "support/svg_parts.rs"]
mod svg_parts;
#[path = "support/svg_raster.rs"]
#[allow(dead_code)]
mod svg_raster;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{
    BLUE, GREEN, MAGENTA, RED, Region, SCALES, bbox, col, flat_style, is_blue, is_green,
    is_magenta, is_red,
};
use test_gpu::shared_device;

use renderer::config::Category;
use renderer::data_config::{BarGroups, CategoryBarMode, CategoryBarSeriesLabels, RangeColor};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    BOX_PLOT_RECORD, BoxSeries, CategoryBarSeries, Chart, Color, ColumnSource, DataRenderType,
    DataSelectionsConfig, ExportOptions, ExportSource, LayerRef, Material, OverlayLayer,
    PickedData, PickedDataRef, RangeBarSeries, RasterImage, RecordSource, Renderer, RendererDevice,
    RuleKind, SeriesConfig,
};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;

fn renderer() -> Renderer {
    let (device, queue) = shared_device();
    let mut r = Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        8 * 1024 * 1024,
    )
    .expect("renderer init");
    r.add_column("pos", &col(vec![0.0, 1.0, 2.0])).unwrap();
    r.add_columns(&[
        ("one", &col(vec![30.0, 25.0, 20.0]) as &dyn ColumnSource),
        ("two", &col(vec![20.0, 30.0, 40.0]) as &dyn ColumnSource),
        ("three", &col(vec![10.0, 15.0, 5.0]) as &dyn ColumnSource),
        ("start", &col(vec![10.0, 20.0, 15.0]) as &dyn ColumnSource),
    ])
    .unwrap();
    for id in ["box_one", "box_two"] {
        let field = |v: f64| col(vec![v, v + 5.0, v + 10.0]);
        let columns = [
            field(40.0),
            field(30.0),
            field(50.0),
            field(20.0),
            field(60.0),
            col(vec![f64::NAN; 3]),
            col(vec![f64::NAN; 3]),
            col(vec![f64::NAN; 3]),
        ];
        let names = [
            "median",
            "q1",
            "q3",
            "whisker_low",
            "whisker_high",
            "mean",
            "ci_low",
            "ci_high",
        ];
        let fields: Vec<(&str, &dyn ColumnSource)> = names
            .iter()
            .zip(&columns)
            .map(|(name, column)| (*name, column as &dyn ColumnSource))
            .collect();
        r.upsert_record(
            id,
            &RecordSource {
                schema: BOX_PLOT_RECORD,
                fields: &fields,
            },
        )
        .unwrap();
    }
    r
}

fn bars(id: &str, color: Color) -> SeriesConfig {
    SeriesConfig::new(
        id,
        "pos",
        id,
        DataRenderType::CategoryBars(
            CategoryBarSeries::new(color)
                .with_style(flat_style())
                .with_labels(Default::default())
                .with_label_format(Default::default()),
        ),
    )
}

fn boxes(id: &str, color: Color) -> SeriesConfig {
    let style = renderer::data_config::BoxPlotStyle::new()
        .with_material(Material::Flat)
        .with_corner_radius(0.0)
        .with_outline(false)
        .with_median_color(color)
        .with_whisker_color(color)
        .with_show_mean(false)
        .with_show_outliers(false);
    SeriesConfig::new(
        id,
        "pos",
        id,
        DataRenderType::BoxPlot(BoxSeries::new(color).with_style(style)),
    )
}

fn ranges(id: &str, color: Color) -> SeriesConfig {
    SeriesConfig::new(
        id,
        "pos",
        "two",
        DataRenderType::RangeBars(
            RangeBarSeries::new(color, "start")
                .with_style(flat_style())
                .with_color_by(RangeColor::Single)
                .with_labels(CategoryBarSeriesLabels::default()),
        ),
    )
}

/// Three categories on `bottom_x`, the left axis over 0..`left`, and one
/// overlay over 0..`right` drawing `overlay`; grid, legend, title and axis
/// lines off.
fn chart(mode: CategoryBarMode, across: bool, left: f64, right: f64, overlay: &[&str]) -> Chart {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    config.legend.visible = false;
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
    config.chart_title.visible = false;
    for axis in [
        &mut config.top_x,
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ] {
        axis.line_visible = false;
    }
    config.bottom_x.categories = Some(
        ["a", "b", "c"]
            .map(|n| Category::new(n, n.to_uppercase()))
            .to_vec()
            .into(),
    );
    config.left_y.min = 0.0;
    config.left_y.max = left;
    config.left_y.major_spacing = left / 5.0;
    config.set_bar_groups(Some(
        BarGroups::new()
            .with_mode(mode)
            .with_group_width(0.8)
            .with_bar_gap(4.0)
            .with_across_layers(across),
    ));
    if !overlay.is_empty() {
        let mut layer = OverlayLayer::default();
        layer.y_axis.min = 0.0;
        layer.y_axis.max = right;
        layer.y_axis.major_spacing = right / 5.0;
        layer.series = overlay.iter().map(|s| s.to_string()).collect();
        config.overlays.push(layer);
    }
    Chart::new(config)
}

fn png(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], scale: f32) -> RasterImage {
    let img = r
        .export_rgba(
            ExportSource::chart(chart, series),
            ExportOptions::document(scale).with_clear(Color::WHITE),
        )
        .block_on()
        .expect("PNG export");
    img
}

fn svg(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], scale: f32) -> RasterImage {
    let text = r
        .export_svg(
            ExportSource::chart(chart, series),
            ExportOptions::document(scale).with_clear(Color::WHITE),
        )
        .block_on()
        .expect("SVG export");
    svg_raster::rasterize(&text)
}

fn pdf(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], scale: f32) -> RasterImage {
    let bytes = r
        .export_pdf(
            ExportSource::chart(chart, series),
            ExportOptions::document(scale).with_clear(Color::WHITE),
        )
        .block_on()
        .expect("PDF export");
    let size = chart.config().scaled(scale).document_area();
    pdf_raster::rasterize(&pdf_structure::read(&bytes), (size.width, size.height))
}

/// The export pixels of category `k`'s slot along x (the whole plot height).
fn slot(chart: &Chart, k: u32, scale: f32) -> Region {
    let area = chart.config().scaled(scale).data_area().unwrap().0;
    let width = area.width / 3;
    (
        area.x + k * width,
        area.y,
        area.x + (k + 1) * width,
        area.y + area.height,
    )
}

fn apart(a: Region, b: Region) -> bool {
    a.2 < b.0
}

/// The issue's case: one series on the left axis, one on an overlay. Off,
/// the overlay's bar takes the whole group and covers the base bar; on, the
/// two stand side by side exactly where two base-layer series stand, and
/// each keeps its own value axis.
#[test]
fn bars_on_two_axes_stand_side_by_side() {
    let mut r = renderer();
    let series = [bars("one", RED), bars("two", BLUE)];
    for scale in SCALES {
        // Both series on the base layer, with an empty overlay for the
        // same right axis band and so the same data area.
        let base = chart(CategoryBarMode::Grouped, false, 50.0, 50.0, &["none"]);
        let covered = chart(CategoryBarMode::Grouped, false, 50.0, 50.0, &["two"]);
        let shared = chart(CategoryBarMode::Grouped, true, 50.0, 50.0, &["two"]);
        let base_img = png(&mut r, &base, &series, scale);
        let covered_img = png(&mut r, &covered, &series, scale);
        for k in 0..3 {
            let region = slot(&base, k, scale);
            let red = bbox(&base_img, region, is_red).expect("base: red bar");
            let blue = bbox(&base_img, region, is_blue).expect("base: blue bar");
            assert!(apart(red, blue), "{scale}x base {k}: {red:?} {blue:?}");
            // Off: the overlay is a group of its own over the whole width.
            let wide = bbox(&covered_img, region, is_blue).expect("overlay bar");
            assert!(
                wide.0 <= red.0 && wide.2 >= blue.2,
                "{scale}x {k}: {wide:?}"
            );
        }
        for (name, img) in [
            ("png", png(&mut r, &shared, &series, scale)),
            ("svg", svg(&mut r, &shared, &series, scale)),
            ("pdf", pdf(&mut r, &shared, &series, scale)),
        ] {
            for k in 0..3 {
                let region = slot(&base, k, scale);
                let want_red = bbox(&base_img, region, is_red).unwrap();
                let want_blue = bbox(&base_img, region, is_blue).unwrap();
                let red = bbox(&img, region, is_red).expect("shared: red bar");
                let blue = bbox(&img, region, is_blue).expect("shared: blue bar");
                let near = |a: Region, b: Region| {
                    [(a.0, b.0), (a.1, b.1), (a.2, b.2), (a.3, b.3)]
                        .iter()
                        .all(|(p, q)| p.abs_diff(*q) <= 1)
                };
                assert!(
                    near(red, want_red) && near(blue, want_blue),
                    "{name} {scale}x {k}: {red:?} {blue:?} want {want_red:?} {want_blue:?}"
                );
            }
        }
        // Each bar keeps its layer's value axis: the overlay over 0..100
        // halves the blue bars and leaves the red ones and every slot.
        let tall = chart(CategoryBarMode::Grouped, true, 50.0, 100.0, &["two"]);
        let img = png(&mut r, &tall, &series, scale);
        for k in 0..3 {
            let region = slot(&base, k, scale);
            let red = bbox(&img, region, is_red).unwrap();
            let blue = bbox(&img, region, is_blue).unwrap();
            let want_red = bbox(&base_img, region, is_red).unwrap();
            let want_blue = bbox(&base_img, region, is_blue).unwrap();
            assert_eq!((red.0, red.2), (want_red.0, want_red.2));
            assert_eq!((blue.0, blue.2), (want_blue.0, want_blue.2));
            assert!(red.1.abs_diff(want_red.1) <= 1, "{scale}x {k}");
            let height = |b: Region| f64::from(b.3 - b.1 + 1);
            let ratio = height(blue) / height(want_blue);
            assert!((ratio - 0.5).abs() < 0.05, "{scale}x {k}: {ratio}");
        }
    }
}

/// Stacked bars take one slot per layer: the base layer stacks its two
/// series in the first slot, the overlay's series stands in the second.
#[test]
fn stacks_on_two_axes_take_one_slot_per_layer() {
    let mut r = renderer();
    let series = [bars("one", RED), bars("two", BLUE), bars("three", GREEN)];
    for scale in SCALES {
        let shared = chart(CategoryBarMode::Stacked, true, 100.0, 50.0, &["three"]);
        let img = png(&mut r, &shared, &series, scale);
        for k in 0..3 {
            let region = slot(&shared, k, scale);
            let red = bbox(&img, region, is_red).expect("red");
            let blue = bbox(&img, region, is_blue).expect("blue");
            let green = bbox(&img, region, is_green).expect("green");
            // The base stack: one column, blue on red.
            assert!(
                red.0.abs_diff(blue.0) <= 1 && red.2.abs_diff(blue.2) <= 1,
                "{scale}x {k}: {red:?} {blue:?}"
            );
            assert!(blue.3 <= red.1 + 1, "{scale}x {k}: {red:?} {blue:?}");
            // The overlay's slot, beside it and as wide.
            assert!(apart(red, green), "{scale}x {k}: {red:?} {green:?}");
            let width = |b: Region| b.2 - b.0;
            assert!(width(red).abs_diff(width(green)) <= 1, "{scale}x {k}");
        }
    }
}

/// Box plots and range bars on two axes stand side by side too, each kind
/// in slots of its own.
#[test]
fn boxes_and_ranges_on_two_axes_stand_side_by_side() {
    let mut r = renderer();
    for scale in SCALES {
        let series = [boxes("box_one", RED), boxes("box_two", BLUE)];
        for across in [false, true] {
            let shared = chart(CategoryBarMode::Grouped, across, 100.0, 100.0, &["box_two"]);
            let img = png(&mut r, &shared, &series, scale);
            for k in 0..3 {
                let region = slot(&shared, k, scale);
                let blue = bbox(&img, region, is_blue).expect("blue box");
                match bbox(&img, region, is_red) {
                    Some(red) => assert_eq!(
                        apart(red, blue),
                        across,
                        "boxes {scale}x {k}: {red:?} {blue:?}"
                    ),
                    None => assert!(!across, "boxes {scale}x {k}: red is covered"),
                }
            }
        }
        let series = [ranges("range_one", RED), ranges("range_two", BLUE)];
        for across in [false, true] {
            let shared = chart(CategoryBarMode::Grouped, across, 50.0, 50.0, &["range_two"]);
            let img = png(&mut r, &shared, &series, scale);
            for k in 0..3 {
                let region = slot(&shared, k, scale);
                let blue = bbox(&img, region, is_blue).expect("blue range");
                match bbox(&img, region, is_red) {
                    Some(red) => {
                        assert!(across, "ranges {scale}x {k}: red shows while covered");
                        assert!(apart(red, blue), "ranges {scale}x {k}: {red:?} {blue:?}");
                    }
                    None => assert!(!across, "ranges {scale}x {k}: red is covered"),
                }
            }
        }
    }
}

/// The data pick and the picked highlight find each bar in its shared
/// slot, on its own layer.
#[test]
fn picks_and_highlights_follow_the_shared_slots() {
    let mut r = renderer();
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let series = [bars("one", RED), bars("two", BLUE)];
    for scale in SCALES {
        let mut shared = chart(CategoryBarMode::Grouped, true, 50.0, 50.0, &["two"]);
        let img = png(&mut r, &shared, &series, scale);
        let (w, h) = (img.width, img.height);
        let id = r
            .register_chart(shared.config().clone(), series.to_vec())
            .unwrap();
        let pick = |r: &mut Renderer, (x, y): (u32, u32)| {
            let request = renderer::GpuPickRequest::new(
                [x as f32 + 0.5, y as f32 + 0.5],
                Rect {
                    x: 0,
                    y: 0,
                    width: w,
                    height: h,
                },
                scale,
                0.0,
            );
            match test_gpu::block_on(
                r.chart_mut(id)
                    .unwrap()
                    .pick_data(request)
                    .unwrap()
                    .resolve(),
            )
            .unwrap()
            {
                Some(PickedData::HistogramBin {
                    series_id,
                    bin_index,
                    ..
                }) => Some((series_id, bin_index)),
                _ => None,
            }
        };
        let centre = |b: Region| ((b.0 + b.2) / 2, b.3 - 2);
        let region = slot(&shared, 1, scale);
        let red = bbox(&img, region, is_red).unwrap();
        let blue = bbox(&img, region, is_blue).unwrap();
        assert_eq!(pick(&mut r, centre(red)), Some(("one".into(), 1)));
        // The blue bar is the overlay's: the base layer has nothing there.
        assert_eq!(pick(&mut r, centre(blue)), None, "{scale}x");
        r.chart_mut(id)
            .unwrap()
            .set_active_layer(LayerRef::Overlay(0))
            .unwrap();
        assert_eq!(pick(&mut r, centre(blue)), Some(("two".into(), 1)));
        assert_eq!(pick(&mut r, centre(red)), None, "{scale}x");
        r.chart_mut(id).unwrap().remove().unwrap();

        // The highlight traces the overlay's bar where it is drawn.
        shared.config_mut().picked_data = Some(
            DataSelectionsConfig::new()
                .with_visible(true)
                .with_refs(vec![PickedDataRef::HistogramBin {
                    source_id: None,
                    series_id: "two".into(),
                    bin_index: 1,
                    half: None,
                }])
                .with_highlight_color(MAGENTA)
                .with_outline_width_px(3.0)
                .with_point_radius_extra_px(0.0)
                .with_contour_width_extra_px(0.0),
        );
        let outlined = png(&mut r, &shared, &series, scale);
        let ring = bbox(&outlined, (0, 0, w, h), is_magenta).expect("the outline");
        assert!(
            [(ring.0, blue.0), (ring.2, blue.2), (ring.1, blue.1)]
                .iter()
                .all(|(a, b)| a.abs_diff(*b) <= 1),
            "{scale}x: the outline {ring:?} does not trace {blue:?}"
        );
    }
}

/// An overlay with an X axis of its own has categories of its own: its
/// bars cannot share the base layer's slots.
#[test]
fn an_overlay_with_its_own_x_axis_is_refused() {
    let mut r = renderer();
    let series = [bars("one", RED), bars("two", BLUE)];
    let mut shared = chart(CategoryBarMode::Grouped, true, 50.0, 50.0, &["two"]);
    let config = shared.config_mut();
    let categories = config.bottom_x.categories.clone();
    config.overlays[0].link_x = false;
    config.overlays[0].x_axis.categories = categories;
    let error = r
        .register_chart(shared.config().clone(), series.to_vec())
        .map(|_| ())
        .expect_err("refused");
    assert!(
        format!("{error:?}").contains("BarLayersOwnX"),
        "expected BarLayersOwnX, got {error:?}"
    );
    assert_eq!(
        error
            .to_string()
            .contains(&RuleKind::BarLayersOwnX.to_string()),
        true,
        "{error}"
    );
}

/// The switch changes nothing on a chart without overlays, and is written
/// to JSON only while on.
#[test]
fn without_overlays_the_switch_changes_nothing() {
    let mut r = renderer();
    let series = [bars("one", RED), bars("two", BLUE), bars("three", GREEN)];
    for mode in [CategoryBarMode::Grouped, CategoryBarMode::Stacked] {
        for scale in SCALES {
            let off = png(
                &mut r,
                &chart(mode, false, 100.0, 100.0, &[]),
                &series,
                scale,
            );
            let on = png(
                &mut r,
                &chart(mode, true, 100.0, 100.0, &[]),
                &series,
                scale,
            );
            assert!(off.rgba == on.rgba, "{mode:?} {scale}x");
        }
    }
    let off = BarGroups::new();
    let json = serde_json::to_value(off).unwrap();
    assert!(json.get("across_layers").is_none(), "{json}");
    let on = BarGroups::new().with_across_layers(true);
    let text = serde_json::to_string(&on).unwrap();
    assert!(text.contains("\"across_layers\":true"), "{text}");
    assert_eq!(serde_json::from_str::<BarGroups>(&text).unwrap(), on);
    // A document written before #770 reads with the switch off.
    let released: BarGroups = serde_json::from_str(
        r#"{"mode":"Grouped","direction":"Vertical","group_width":0.7,"bar_gap":3.0}"#,
    )
    .unwrap();
    assert_eq!(released, off);
}

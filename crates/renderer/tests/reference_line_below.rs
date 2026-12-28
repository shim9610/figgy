//! Reference lines drawn below the data (#771): with `below` on, a symbol
//! or a bar at the line's value covers the line on screen, in the PNG
//! export at 1x and 2x and in the SVG and PDF exports, while the label
//! stays above the data. With `below` off nothing changes.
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
use harness::{SCALES, pixel_at, renderer_with};

use renderer::data_config::{
    BarGroups, CategoryBarSeries, DataScatterStyleConfig, ScatterShape, XySeries,
};
use renderer::layout::{ChartArea, Rect};
use renderer::line::LineStylePreset;
use renderer::{
    Annotation, AnnotationAxis, AnnotationKind, AnnotationLineStyle, Category, Chart, Color,
    DataRenderType, ExportOptions, ExportSource, RasterImage, Renderer, SeriesConfig,
};

const POOL_BYTES: u64 = 64 * 1024 * 1024;
const RED: Color = Color::new(0.9, 0.05, 0.05, 1.0);
const BLUE: Color = Color::new(0.05, 0.2, 0.9, 1.0);

/// Register `name` once; a scene built again reuses the column.
fn upload(r: &mut Renderer, name: &str, values: Vec<f64>) {
    match r.add_columns(&[(name, &values as &dyn renderer::ColumnSource)]) {
        Ok(_) | Err(renderer::FiggyError::Pool(_)) => {}
        Err(e) => panic!("upload: {e:?}"),
    }
}

fn line(value: f64, below: bool, label: Option<&str>) -> Annotation {
    Annotation::new(AnnotationKind::ReferenceLine {
        axis: AnnotationAxis::Y,
        value,
        style: AnnotationLineStyle::new()
            .with_color(RED)
            .with_width(4.0)
            .with_style(LineStylePreset::Solid),
        label: label.map(|t| renderer::text::RichText::plain(t, Color::BLACK, 16.0, "")),
        below,
    })
}

fn base_chart() -> Chart {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: 400,
        height: 300,
    });
    config.legend.visible = false;
    Chart::new(config)
}

/// Big blue squares at y = 5 and a red reference line through them.
fn scatter_scene(r: &mut Renderer, below: bool, label: Option<&str>) -> (Chart, Vec<SeriesConfig>) {
    upload(r, "x", vec![1.0, 3.0, 7.0]);
    upload(r, "y", vec![5.0, 5.0, 5.0]);
    let mut chart = base_chart();
    chart.set_x_range(0.0, 10.0);
    chart.set_y_range(0.0, 10.0);
    chart.config_mut().annotations.items = vec![line(5.0, below, label)];
    let series = vec![SeriesConfig::new(
        "squares",
        "x",
        "y",
        DataRenderType::Xy(XySeries::scatter(
            DataScatterStyleConfig::new()
                .with_point_shape(ScatterShape::SquareFilled)
                .with_point_size(40.0)
                .with_point_color(BLUE),
        )),
    )];
    (chart, series)
}

/// Blue category bars of value 8 and a red reference line at 5.
fn bar_scene(r: &mut Renderer, below: bool) -> (Chart, Vec<SeriesConfig>) {
    upload(r, "at", vec![0.0, 1.0, 2.0]);
    upload(r, "v", vec![8.0, 8.0, 8.0]);
    let mut chart = base_chart();
    chart.set_y_range(0.0, 10.0);
    chart.with_axis_range_change(|c| {
        let names = ["A", "B", "C"].map(|n| Category::new(n, n));
        c.bottom_x.categories = Some(names.to_vec().into());
        c.set_bar_groups(Some(BarGroups::new()));
    });
    chart.config_mut().annotations.items = vec![line(5.0, below, None)];
    let series = vec![SeriesConfig::new(
        "bars",
        "at",
        "v",
        DataRenderType::CategoryBars(
            CategoryBarSeries::new(BLUE).with_style(harness::flat_style()),
        ),
    )];
    (chart, series)
}

/// The pixel of data point `(x, y)` in an export of `chart` at `scale`.
fn at(chart: &Chart, scale: f32, (x, y): (f64, f64)) -> (f64, f64) {
    let config = chart.config().scaled(scale);
    let area = config.data_area().expect("a data area");
    let (x_axis, y_axis) = (&config.bottom_x, &config.left_y);
    let fx = (x - x_axis.min) / (x_axis.max - x_axis.min);
    let fy = (y - y_axis.min) / (y_axis.max - y_axis.min);
    (
        f64::from(area.x) + fx * f64::from(area.width),
        f64::from(area.y) + (1.0 - fy) * f64::from(area.height),
    )
}

fn png(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], scale: f32) -> RasterImage {
    r.export_rgba(
        ExportSource::Chart { chart, series },
        ExportOptions::document(scale).with_clear(Color::WHITE),
    )
    .block_on()
    .expect("PNG export")
}

fn svg_image(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], scale: f32) -> RasterImage {
    let text = r
        .export_svg(
            ExportSource::Chart { chart, series },
            ExportOptions::document(scale).with_clear(Color::WHITE),
        )
        .block_on()
        .expect("SVG export");
    svg_raster::rasterize(&text)
}

fn pdf_image(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], scale: f32) -> RasterImage {
    let bytes = r
        .export_pdf(
            ExportSource::Chart { chart, series },
            ExportOptions::document(scale).with_clear(Color::WHITE),
        )
        .block_on()
        .expect("PDF export");
    let size = chart.config().scaled(scale).document_area();
    pdf_raster::rasterize(&pdf_structure::read(&bytes), (size.width, size.height))
}

fn is_blue(p: [u8; 4]) -> bool {
    p[2] > 150 && p[0] < 80 && p[1] < 120
}

fn is_red(p: [u8; 4]) -> bool {
    p[0] > 150 && p[1] < 80 && p[2] < 80
}

/// Every output of a scene: the PNG, the SVG and the PDF export.
fn outputs(
    r: &mut Renderer,
    chart: &Chart,
    series: &[SeriesConfig],
    scale: f32,
) -> [(&'static str, RasterImage); 3] {
    [
        ("png", png(r, chart, series, scale)),
        ("svg", svg_image(r, chart, series, scale)),
        ("pdf", pdf_image(r, chart, series, scale)),
    ]
}

#[test]
fn a_below_line_lies_under_symbols_in_every_output() {
    let mut r = renderer_with(POOL_BYTES);
    for scale in SCALES {
        for below in [false, true] {
            let (chart, series) = scatter_scene(&mut r, below, None);
            for (name, image) in outputs(&mut r, &chart, &series, scale) {
                let on_symbol = pixel_at(&image, at(&chart, scale, (3.0, 5.0)));
                let between = pixel_at(&image, at(&chart, scale, (5.0, 5.0)));
                assert!(
                    is_red(between),
                    "{name} at {scale}x, below {below}: the line is drawn between the symbols: {between:?}"
                );
                if below {
                    assert!(
                        is_blue(on_symbol),
                        "{name} at {scale}x: a symbol covers a below line: {on_symbol:?}"
                    );
                } else {
                    assert!(
                        is_red(on_symbol),
                        "{name} at {scale}x: a line above the data crosses the symbol: {on_symbol:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_below_line_lies_under_bars_in_every_output() {
    let mut r = renderer_with(POOL_BYTES);
    for scale in SCALES {
        for below in [false, true] {
            let (chart, series) = bar_scene(&mut r, below);
            for (name, image) in outputs(&mut r, &chart, &series, scale) {
                let config = chart.config().scaled(scale);
                let area = config.data_area().expect("a data area");
                // The middle of bar B, and the plot's right edge between
                // the slots' gap and the frame, both at the line's height.
                let y = at(&chart, scale, (0.0, 5.0)).1;
                let on_bar = pixel_at(&image, (f64::from(area.x) + f64::from(area.width) * 0.5, y));
                let beside = pixel_at(
                    &image,
                    (f64::from(area.x + area.width) - 3.0 * f64::from(scale), y),
                );
                assert!(
                    is_red(beside),
                    "{name} at {scale}x: the line beside the bars: {beside:?}"
                );
                if below {
                    assert!(
                        is_blue(on_bar),
                        "{name} at {scale}x: a bar covers a below line: {on_bar:?}"
                    );
                } else {
                    assert!(
                        is_red(on_bar),
                        "{name} at {scale}x: a line above crosses the bar: {on_bar:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_below_lines_label_stays_above_the_data() {
    let mut r = renderer_with(POOL_BYTES);
    for scale in SCALES {
        // The label sits at the line's left end, over the symbol at x = 1.
        let (labelled, series) = scatter_scene(&mut r, true, Some("LOD"));
        let (bare, _) = scatter_scene(&mut r, true, None);
        for ((name, with), (_, without)) in outputs(&mut r, &labelled, &series, scale)
            .into_iter()
            .zip(outputs(&mut r, &bare, &series, scale))
        {
            let (cx, cy) = at(&labelled, scale, (1.0, 5.0));
            let half = 14.0 * f64::from(scale);
            // Dark label ink over the blue square: only drawn above it.
            let mut ink = 0;
            for dy in 0..(2.0 * half) as i64 {
                for dx in 0..(2.0 * half) as i64 {
                    let p = (cx - half + dx as f64, cy - half + dy as f64);
                    let (a, b) = (pixel_at(&with, p), pixel_at(&without, p));
                    if a != b && a[0] < 60 && a[1] < 60 && a[2] < 60 {
                        ink += 1;
                    }
                }
            }
            assert!(
                ink > 0,
                "{name} at {scale}x: the label is drawn over the symbol"
            );
        }
    }
}

#[test]
fn below_round_trips_and_is_omitted_while_off() {
    let off = line(5.0, false, None);
    let on = line(5.0, true, None);
    let off_json = serde_json::to_value(&off).unwrap();
    assert!(
        off_json["kind"]["ReferenceLine"].get("below").is_none(),
        "a line above the data writes no `below`: {off_json}"
    );
    let on_json = serde_json::to_string(&on).unwrap();
    assert!(on_json.contains("\"below\":true"), "{on_json}");
    let back: Annotation = serde_json::from_str(&on_json).unwrap();
    assert_eq!(back, on);
    // A document written before #771 reads as a line above the data.
    let released = serde_json::to_string(&off_json).unwrap();
    let read: Annotation = serde_json::from_str(&released).unwrap();
    assert_eq!(read, off);
}

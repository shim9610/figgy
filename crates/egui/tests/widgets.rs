//! Headless widget tests (#566): egui_kittest's wgpu renderer drives the
//! widgets through egui-wgpu's real paint callbacks, on the device of a
//! render state the figgy context is installed in (lavapipe in CI).

#![cfg(not(target_arch = "wasm32"))]

use std::sync::Arc;

use egui_kittest::Harness;
use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};
use figgy_egui::renderer::config::Category;
use figgy_egui::renderer::data_config::{MatrixOrientation, MatrixRef};
use figgy_egui::renderer::monotonic::{MonotonicAppend, MonotonicSlices};
use figgy_egui::renderer::{
    self, Color, Config, LayoutState, MonotonicGroupRef, MonotonicRange, SeriesConfig,
};
use figgy_egui::{
    Chart, DataIndex, Error, ExportScale, FiggyContext, FiggyOptions, FiggyStyle, MonotonicPlot,
};

const LINE: Color = Color::from_rgb8(230, 40, 40);

fn render_state() -> egui_wgpu::RenderState {
    create_render_state(
        default_wgpu_setup(),
        egui_wgpu::RendererOptions::PREDICTABLE,
    )
}

fn figgy(render_state: &egui_wgpu::RenderState) -> FiggyContext {
    FiggyContext::new(render_state, FiggyOptions::default()).expect("figgy context")
}

/// A harness that renders every step through `render_state`.
fn harness<'a, S>(
    render_state: &egui_wgpu::RenderState,
    size: (f32, f32),
    pixels_per_point: f32,
    app: impl FnMut(&mut egui::Ui, &mut S) + 'a,
    state: S,
) -> Harness<'a, S> {
    Harness::builder()
        .with_size(egui::vec2(size.0, size.1))
        .with_pixels_per_point(pixels_per_point)
        .with_render_every_step(true)
        .renderer(WgpuTestRenderer::from_render_state(render_state.clone()))
        .build_ui_state(app, state)
}

/// A chart with no title or legend, for pixel checks.
fn plain_config() -> Config {
    let mut config = renderer::default::default_config();
    config.layout_state = LayoutState::Fitted;
    config.chart_title.visible = false;
    config.legend.visible = false;
    config
}

/// How many pixels of `image` are within `tolerance` of `color` in every
/// channel.
fn count_color(image: &image::RgbaImage, color: Color, tolerance: i32) -> usize {
    let target = [
        (color.r * 255.0).round() as i32,
        (color.g * 255.0).round() as i32,
        (color.b * 255.0).round() as i32,
    ];
    image
        .pixels()
        .filter(|pixel| {
            (0..3).all(|channel| (i32::from(pixel.0[channel]) - target[channel]).abs() <= tolerance)
        })
        .count()
}

fn close(pixel: image::Rgba<u8>, color: Color, tolerance: i32) -> bool {
    let target = [color.r, color.g, color.b].map(|c| (c * 255.0).round() as i32);
    (0..3).all(|channel| (i32::from(pixel.0[channel]) - target[channel]).abs() <= tolerance)
}

/// The runs of `color` along row `y`, as `(first, last)` columns.
fn color_runs(image: &image::RgbaImage, y: u32, color: Color) -> Vec<(u32, u32)> {
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for x in 0..image.width() {
        if !close(*image.get_pixel(x, y), color, 60) {
            continue;
        }
        match runs.last_mut() {
            Some(run) if run.1 + 1 == x => run.1 = x,
            _ => runs.push((x, x)),
        }
    }
    runs
}

/// The width and height a PNG's header declares.
fn png_size(png: &[u8]) -> (u32, u32) {
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let word = |at: usize| u32::from_be_bytes([png[at], png[at + 1], png[at + 2], png[at + 3]]);
    (word(16), word(20))
}

// ---- monotonic plot ----

struct Live {
    plot: MonotonicPlot,
    samples: Vec<f32>,
    /// The grid's interval, lent with the samples on every call.
    interval: f64,
    response: Option<(Option<DataIndex>, Option<DataIndex>)>,
    error: Option<String>,
}

fn sine(n: usize, phase: usize) -> Vec<f32> {
    (0..n).map(|i| ((i + phase) as f32 * 0.02).sin()).collect()
}

fn live_plot(figgy: &FiggyContext, samples: &[f32]) -> MonotonicPlot {
    let series = vec![
        SeriesConfig::monotonic_line("ch0", "daq", 0)
            .color(LINE)
            .width(2.0),
    ];
    let plot = MonotonicPlot::new(figgy, plain_config(), series).expect("plot");
    let channels = [samples];
    plot.set_monotonic(
        "daq",
        &MonotonicSlices::new(0.0, 1e-3, &channels),
        MonotonicRange::Autoscale,
    )
    .expect("full call");
    plot
}

fn show_live(ui: &mut egui::Ui, live: &mut Live) {
    let channels = [live.samples.as_slice()];
    let source = MonotonicSlices::new(0.0, live.interval, &channels);
    let response = live
        .plot
        .show(ui, &[MonotonicGroupRef::new("daq", &source)]);
    live.response = Some((response.hovered.clone(), response.selected.clone()));
    if let Some(error) = &response.error {
        live.error = Some(error.to_string());
    }
}

fn x_range(figgy: &FiggyContext, plot: &MonotonicPlot) -> (f64, f64) {
    figgy
        .with_renderer(|renderer| {
            let chart = renderer.monotonic_chart_ref(plot.id()).expect("chart");
            let axis = &chart.config().bottom_x;
            (axis.min, axis.max)
        })
        .expect("renderer")
}

#[test]
fn a_monotonic_plot_draws_appends_and_slides() {
    let render_state = render_state();
    let figgy = figgy(&render_state);
    let samples = sine(4000, 0);
    let mut plot = live_plot(&figgy, &samples);
    // A style whose tick lengths move the margins: the restyle keeps the
    // mapping and the layout fit takes the source (M4).
    plot.set_style(FiggyStyle::from_visuals(&egui::Visuals::dark()));
    let live = Live {
        plot,
        samples,
        interval: 1e-3,
        response: None,
        error: None,
    };
    let mut harness = harness(&render_state, (480.0, 320.0), 1.0, show_live, live);
    harness.run_steps(3);
    let first = harness.render().expect("render");
    assert_eq!(harness.state().error, None);
    let drawn = count_color(&first, LINE, 40);
    assert!(drawn > 300, "the line draws ({drawn} pixels)");

    // A sliding append of 1000 new samples scrolls the window by exactly
    // their span; the widget keeps no copy of either buffer.
    let before = x_range(&figgy, &harness.state().plot);
    let fresh = sine(1000, 4000);
    let update = harness
        .state()
        .plot
        .append_monotonic(
            "daq",
            &MonotonicSlices::new(0.0, 1e-3, &[fresh.as_slice()]),
            MonotonicAppend::sliding(),
        )
        .expect("append");
    assert_eq!(update.len, 5000);
    let after = x_range(&figgy, &harness.state().plot);
    assert!(
        (after.0 - before.0 - 1.0).abs() < 1e-9,
        "{before:?} -> {after:?}"
    );
    assert!(
        (after.1 - before.1 - 1.0).abs() < 1e-9,
        "{before:?} -> {after:?}"
    );
    // The host's window moves with it, for the next resize or export.
    let mut window = harness.state().samples[1000..].to_vec();
    window.extend_from_slice(&fresh);
    harness.state_mut().samples = window;
    harness.run_steps(2);
    let slid = harness.render().expect("render");
    assert_eq!(harness.state().error, None);
    assert!(count_color(&slid, LINE, 40) > 300);
    assert_ne!(first.as_raw(), slid.as_raw(), "the slide redraws the plot");

    // A resize of the egui rect reduces again from the lent source.
    harness.set_size(egui::vec2(360.0, 260.0));
    harness.run_steps(2);
    let resized = harness.render().expect("render");
    assert_eq!(harness.state().error, None);
    assert!(count_color(&resized, LINE, 40) > 200);
}

#[test]
fn a_monotonic_plot_reports_hover_click_and_steps() {
    let render_state = render_state();
    let figgy = figgy(&render_state);
    // A flat line in the middle: every column's kept points are on it.
    let samples = vec![0.5_f32; 400];
    let plot = live_plot(&figgy, &samples);
    plot.set_monotonic(
        "daq",
        &MonotonicSlices::new(0.0, 1.0, &[samples.as_slice()]),
        MonotonicRange::X {
            min: 0.0,
            max: 399.0,
        },
    )
    .expect("full call");
    let live = Live {
        plot,
        samples,
        interval: 1.0,
        response: None,
        error: None,
    };
    let mut harness = harness(&render_state, (480.0, 320.0), 1.0, show_live, live);
    harness.run_steps(3);
    // The line where it is drawn, in the plot's middle column.
    let image = harness.render().expect("render");
    let plot_rect = figgy
        .with_renderer(|renderer| {
            let chart = renderer
                .monotonic_chart_ref(harness.state().plot.id())
                .expect("chart");
            chart.config().data_area().expect("plot").0
        })
        .expect("renderer");
    let x = plot_rect.x + plot_rect.width / 2;
    let y = (plot_rect.y..plot_rect.y + plot_rect.height)
        .find(|&y| close(*image.get_pixel(x, y), LINE, 60))
        .expect("the line crosses the middle column");
    let at = egui::pos2(x as f32, y as f32 + 0.5);
    harness.hover_at(at);
    harness.run_steps(4);
    let hovered = harness.state().response.clone().and_then(|r| r.0);
    assert!(
        matches!(&hovered, Some(DataIndex::Point { series_id, .. }) if series_id == "ch0"),
        "{hovered:?}"
    );

    harness.event(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    harness.step();
    harness.event(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(2);
    let selected = harness.state().response.clone().and_then(|r| r.1);
    let Some(DataIndex::Point { index, .. }) = selected else {
        panic!("a click selects the sample: {selected:?}");
    };
    assert!(
        index.abs_diff(200) <= 4,
        "the click picks near sample 200: {index}"
    );

    // The click focused the plot: the arrow keys step the selection.
    harness.key_press(egui::Key::ArrowRight);
    harness.run_steps(2);
    let stepped = harness.state().response.clone().and_then(|r| r.1);
    let Some(DataIndex::Point { index: next, .. }) = stepped else {
        panic!("the step keeps a point selected: {stepped:?}");
    };
    assert!(next > index, "{index} -> {next}");
    assert_eq!(harness.state().error, None);
}

// ---- general charts ----

struct Charts {
    charts: Vec<Chart>,
    rects: Vec<egui::Rect>,
    responses: Vec<(Option<DataIndex>, Option<DataIndex>)>,
    errors: Vec<String>,
}

fn show_charts(ui: &mut egui::Ui, state: &mut Charts) {
    let count = state.charts.len().max(1);
    let height = ui.available_height() / count as f32;
    let width = ui.available_width();
    state.responses.clear();
    state.rects.clear();
    for chart in &mut state.charts {
        let response = ui
            .allocate_ui(egui::vec2(width, height), |ui| chart.show(ui))
            .inner;
        state
            .responses
            .push((response.hovered.clone(), response.selected.clone()));
        state.rects.push(response.rect);
        if let Some(error) = &response.error {
            state.errors.push(error.to_string());
        }
    }
}

fn xy_chart(figgy: &FiggyContext, n: usize) -> Chart {
    let xs: Vec<f64> = (0..n).map(|i| i as f64).collect();
    let ys: Vec<f64> = (0..n).map(|i| (i as f64 * 0.3).sin()).collect();
    figgy.add_column("xy_x", &xs).expect("x");
    figgy.add_column("xy_y", &ys).expect("y");
    let series = vec![
        SeriesConfig::line("xy", "xy_x", "xy_y")
            .color(LINE)
            .width(2.0),
    ];
    Chart::new(figgy, plain_config(), series).expect("xy chart")
}

fn bar_chart(figgy: &FiggyContext) -> Chart {
    let positions = vec![0.0_f64, 1.0, 2.0, 3.0];
    let values = vec![3.0_f64, 5.0, 2.0, 4.0];
    figgy.add_column("bar_pos", &positions).expect("positions");
    figgy.add_column("bar_val", &values).expect("values");
    let mut config = plain_config();
    let categories: Arc<[Category]> = (0..4)
        .map(|i| Category::new(format!("c{i}"), format!("C{i}")))
        .collect();
    config.bottom_x.categories = Some(categories);
    let series = vec![SeriesConfig::category_bars("bars", "bar_pos", "bar_val").color(LINE)];
    Chart::new(figgy, config, series).expect("bar chart")
}

fn heatmap_chart(figgy: &FiggyContext) -> Chart {
    let (nx, ny) = (12, 8);
    let xs: Vec<f64> = (0..nx).map(f64::from).collect();
    let ys: Vec<f64> = (0..ny).map(f64::from).collect();
    figgy.add_column("hm_x", &xs).expect("x");
    figgy.add_column("hm_y", &ys).expect("y");
    let mut columns = Vec::new();
    for i in 0..nx {
        let column: Vec<f64> = (0..ny).map(|j| f64::from(i * j)).collect();
        let id = format!("hm_{i}");
        figgy.add_column(&id, &column).expect("matrix column");
        columns.push(id);
    }
    let series = vec![SeriesConfig::heatmap(
        "heat",
        "hm_x",
        "hm_y",
        MatrixRef::new(columns, MatrixOrientation::ColumnsAreX),
    )];
    let mut config = plain_config();
    config.colorbar = Some(renderer::default::default_colorbar_options());
    Chart::new(figgy, config, series).expect("heatmap")
}

/// The pixels of `image` that differ from its top-left pixel (the panel).
fn ink(image: &image::RgbaImage, rows: std::ops::Range<u32>) -> usize {
    let background = *image.get_pixel(1, rows.start + 1);
    rows.flat_map(|y| (0..image.width()).map(move |x| (x, y)))
        .filter(|&(x, y)| *image.get_pixel(x, y) != background)
        .count()
}

#[test]
fn xy_bars_and_heatmap_draw() {
    let render_state = render_state();
    let figgy = figgy(&render_state);
    let charts = vec![
        xy_chart(&figgy, 200),
        bar_chart(&figgy),
        heatmap_chart(&figgy),
    ];
    let state = Charts {
        charts,
        responses: Vec::new(),
        rects: Vec::new(),
        errors: Vec::new(),
    };
    let mut harness = harness(&render_state, (420.0, 900.0), 1.0, show_charts, state);
    harness.run_steps(3);
    let image = harness.render().expect("render");
    assert!(
        harness.state().errors.is_empty(),
        "{:?}",
        harness.state().errors
    );
    for (k, name) in ["xy", "bars", "heatmap"].iter().enumerate() {
        let rows = (k as u32 * 300)..(k as u32 * 300 + 300);
        let painted = ink(&image, rows);
        assert!(painted > 2000, "{name} draws ({painted} pixels)");
    }
    // The line and the bars draw in the series colour.
    let line = image::imageops::crop_imm(&image, 0, 0, 420, 300).to_image();
    assert!(count_color(&line, LINE, 40) > 200);
    let bars = image::imageops::crop_imm(&image, 0, 300, 420, 300).to_image();
    assert!(count_color(&bars, LINE, 60) > 2000);
}

#[test]
fn a_chart_reports_hover_click_and_steps() {
    let render_state = render_state();
    let figgy = figgy(&render_state);
    let state = Charts {
        charts: vec![bar_chart(&figgy)],
        responses: Vec::new(),
        rects: Vec::new(),
        errors: Vec::new(),
    };
    let mut harness = harness(&render_state, (480.0, 320.0), 1.0, show_charts, state);
    harness.run_steps(3);
    // The middle of bar 1, found where it is drawn: the second run of the
    // series colour along a row near the plot's bottom.
    let image = harness.render().expect("render");
    let rect = harness.state().rects[0];
    let row = (rect.max.y - 60.0) as u32;
    let runs = color_runs(&image, row, LINE);
    assert_eq!(runs.len(), 4, "four bars: {runs:?}");
    let at = egui::pos2((runs[1].0 + runs[1].1) as f32 / 2.0, row as f32);
    harness.hover_at(at);
    harness.run_steps(4);
    let hovered = harness.state().responses[0].0.clone();
    assert_eq!(
        hovered,
        Some(DataIndex::Bin {
            series_id: "bars".into(),
            index: 1
        })
    );
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
    }
    harness.run_steps(2);
    assert_eq!(
        harness.state().responses[0].1,
        Some(DataIndex::Bin {
            series_id: "bars".into(),
            index: 1
        })
    );
    harness.key_press(egui::Key::ArrowRight);
    harness.run_steps(2);
    assert_eq!(
        harness.state().responses[0].1,
        Some(DataIndex::Bin {
            series_id: "bars".into(),
            index: 2
        })
    );
    // Escape clears the selection.
    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);
    assert_eq!(harness.state().responses[0].1, None);
    assert!(
        harness.state().errors.is_empty(),
        "{:?}",
        harness.state().errors
    );
}

#[test]
fn a_visuals_switch_restyles_the_chart() {
    let render_state = render_state();
    let figgy = figgy(&render_state);
    let mut chart = xy_chart(&figgy, 100);
    chart.set_style(FiggyStyle::from_visuals(&egui::Visuals::dark()));
    let state = Charts {
        charts: vec![chart],
        responses: Vec::new(),
        rects: Vec::new(),
        errors: Vec::new(),
    };
    let mut harness = harness(&render_state, (400.0, 300.0), 1.0, show_charts, state);
    harness.run_steps(3);
    let dark = harness.render().expect("render");
    let id = harness.state().charts[0].id();
    let ink_of = |figgy: &FiggyContext| {
        figgy
            .with_renderer(|renderer| {
                renderer
                    .chart(id)
                    .expect("chart")
                    .config()
                    .bottom_x
                    .label_style
                    .color
            })
            .expect("renderer")
    };
    let dark_ink = ink_of(&figgy);

    harness.state_mut().charts[0].set_style(FiggyStyle::from_visuals(&egui::Visuals::light()));
    harness.run_steps(3);
    let light = harness.render().expect("render");
    let light_ink = ink_of(&figgy);
    assert!(
        harness.state().errors.is_empty(),
        "{:?}",
        harness.state().errors
    );
    assert_ne!(
        dark_ink, light_ink,
        "the tick labels follow the text colour"
    );
    // The chart's background follows the panel fill: dark, then light.
    let luma = |image: &image::RgbaImage| {
        let pixel = image.get_pixel(20, 20).0;
        u32::from(pixel[0]) + u32::from(pixel[1]) + u32::from(pixel[2])
    };
    assert!(luma(&dark) < 200, "dark background: {}", luma(&dark));
    assert!(luma(&light) > 500, "light background: {}", luma(&light));

    // A named family is selectable too.
    harness.state_mut().charts[0]
        .set_style(FiggyStyle::named(renderer::theme::ThemeFamily::Midnight));
    harness.run_steps(2);
    assert!(
        harness.state().errors.is_empty(),
        "{:?}",
        harness.state().errors
    );
}

#[test]
fn png_export_at_1x_and_2x() {
    let render_state = render_state();
    let figgy = figgy(&render_state);
    let state = Charts {
        charts: vec![xy_chart(&figgy, 100)],
        responses: Vec::new(),
        rects: Vec::new(),
        errors: Vec::new(),
    };
    // A 2x display: the document is drawn in physical pixels.
    let mut harness = harness(&render_state, (300.0, 200.0), 2.0, show_charts, state);
    harness.run_steps(3);
    let screen = harness.render().expect("render");
    assert_eq!((screen.width(), screen.height()), (600, 400));
    let rect = harness.state().rects[0];
    let chart = &harness.state().charts[0];
    let one = chart.export_png(ExportScale::X1).expect("1x");
    let two = chart.export_png(ExportScale::X2).expect("2x");
    let (w1, h1) = png_size(&one);
    let (w2, h2) = png_size(&two);
    // 1x is the widget's size in points, 2x the screen's pixels.
    let (w, h) = (rect.width().round() as u32, rect.height().round() as u32);
    assert!(
        w1.abs_diff(w) <= 2 && h1.abs_diff(h) <= 2,
        "{w1}x{h1} for {w}x{h}"
    );
    assert!(
        w2.abs_diff(2 * w) <= 2 && h2.abs_diff(2 * h) <= 2,
        "{w2}x{h2} for {w}x{h}"
    );

    // A monotonic plot exports with its sources.
    let samples = sine(2000, 0);
    let plot = live_plot(&figgy, &samples);
    let channels = [samples.as_slice()];
    let source = MonotonicSlices::new(0.0, 1e-3, &channels);
    let groups = [MonotonicGroupRef::new("daq", &source)];
    let one = plot.export_png(ExportScale::X1, &groups).expect("1x");
    let two = plot.export_png(ExportScale::X2, &groups).expect("2x");
    let (w1, _) = png_size(&one);
    let (w2, _) = png_size(&two);
    assert!(w2.abs_diff(2 * w1) <= 2, "{w1} -> {w2}");
}

#[test]
fn streamed_and_unsupported_series_are_refused() {
    let render_state = render_state();
    let figgy = figgy(&render_state);
    figgy
        .with_renderer(|renderer| {
            renderer.register_streamed_columns(vec![renderer::StreamColumn {
                id: "streamed".into(),
                len: 100,
                revision: 1,
                encoding: renderer::StreamEncoding::ScalarF32,
                replay: renderer::StreamReplay::RandomAccess,
                statistics: renderer::StreamStatistics::Unknown,
            }])
        })
        .expect("renderer")
        .expect("streamed column");
    let xs: Vec<f64> = (0..100).map(f64::from).collect();
    figgy.add_column("resident", &xs).expect("column");
    let streamed = Chart::new(
        &figgy,
        plain_config(),
        vec![SeriesConfig::line("s", "resident", "streamed")],
    );
    assert!(
        matches!(&streamed, Err(Error::StreamedSource { series_id, column }) if series_id == "s" && column == "streamed"),
        "{streamed:?}"
    );
    let monotonic = Chart::new(
        &figgy,
        plain_config(),
        vec![SeriesConfig::monotonic_line("m", "daq", 0)],
    );
    assert!(
        matches!(&monotonic, Err(Error::UnsupportedSeries { series_id }) if series_id == "m"),
        "{monotonic:?}"
    );
}

/// Rule 10: no count limit. Many series over many rows register and draw.
#[test]
fn many_series_and_rows_draw() {
    let render_state = render_state();
    let figgy = figgy(&render_state);
    let rows = 50_000;
    let xs: Vec<f64> = (0..rows).map(|i| i as f64).collect();
    figgy.add_column("many_x", &xs).expect("x");
    let mut series = Vec::new();
    for k in 0..80 {
        let ys: Vec<f64> = (0..rows)
            .map(|i| ((i + k * 997) as f64 * 1e-3).sin() + k as f64)
            .collect();
        let id = format!("many_{k}");
        figgy.add_column(&id, &ys).expect("y");
        series.push(SeriesConfig::line(id.clone(), "many_x", id).color(LINE));
    }
    let chart = Chart::new(&figgy, plain_config(), series).expect("chart");
    let state = Charts {
        charts: vec![chart],
        responses: Vec::new(),
        rects: Vec::new(),
        errors: Vec::new(),
    };
    let mut harness = harness(&render_state, (400.0, 300.0), 1.0, show_charts, state);
    harness.run_steps(2);
    let image = harness.render().expect("render");
    assert!(
        harness.state().errors.is_empty(),
        "{:?}",
        harness.state().errors
    );
    assert!(count_color(&image, LINE, 40) > 5000);

    // A monotonic plot of many channels and samples.
    let samples: Vec<Vec<f32>> = (0..64)
        .map(|k| {
            (0..100_000)
                .map(|i| ((i + k * 13) as f32 * 1e-3).sin())
                .collect()
        })
        .collect();
    let channels: Vec<&[f32]> = samples.iter().map(Vec::as_slice).collect();
    let series = (0..64)
        .map(|k| SeriesConfig::monotonic_line(format!("ch{k}"), "daq", k).color(LINE))
        .collect();
    let plot = MonotonicPlot::new(&figgy, plain_config(), series).expect("plot");
    plot.set_monotonic(
        "daq",
        &MonotonicSlices::new(0.0, 1.0, &channels),
        MonotonicRange::Autoscale,
    )
    .expect("full call");
    let png = plot
        .export_png(
            ExportScale::X1,
            &[MonotonicGroupRef::new(
                "daq",
                &MonotonicSlices::new(0.0, 1.0, &channels),
            )],
        )
        .expect("export");
    assert!(png_size(&png).0 > 0);
}

// ---- decorations, the plot area, annotations and the escape hatch ----

/// Presses at `from`, moves to `to` in `steps` moves and releases there.
fn drag_pointer<S>(harness: &mut Harness<'_, S>, from: egui::Pos2, to: egui::Pos2, steps: usize) {
    harness.hover_at(from);
    harness.step();
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    harness.event(button(from, true));
    harness.step();
    for k in 1..=steps {
        let t = k as f32 / steps as f32;
        harness.event(egui::Event::PointerMoved(from + (to - from) * t));
        harness.step();
    }
    harness.event(button(to, false));
    harness.run_steps(2);
}

fn click<S>(harness: &mut Harness<'_, S>, at: egui::Pos2) {
    drag_pointer(harness, at, at, 0);
}

/// The centroid of `color` in `image`.
fn centroid(image: &image::RgbaImage, color: Color) -> egui::Pos2 {
    let (mut sx, mut sy, mut n) = (0.0_f32, 0.0_f32, 0.0_f32);
    for (x, y, pixel) in image.enumerate_pixels() {
        if close(*pixel, color, 30) {
            sx += x as f32;
            sy += y as f32;
            n += 1.0;
        }
    }
    assert!(n > 0.0, "no pixel of {color:?}");
    egui::pos2(sx / n, sy / n)
}

const TITLE: Color = Color::from_rgb8(20, 90, 250);
const NOTE: Color = Color::from_rgb8(30, 200, 60);

#[test]
fn the_title_drags_and_an_annotation_moves_on_its_layer() {
    let render_state = render_state();
    let figgy = figgy(&render_state);
    let chart = xy_chart(&figgy, 50);
    let id = chart.id();
    let mut config = figgy
        .with_renderer(|renderer| renderer.chart(id).expect("chart").config().clone())
        .expect("renderer");
    config.chart_title.visible = true;
    config.chart_title.text =
        renderer::text::RichText::plain("Title text", TITLE, 22.0, "sans-serif");
    chart.set_config(config).expect("config");
    let state = Charts {
        charts: vec![chart],
        responses: Vec::new(),
        rects: Vec::new(),
        errors: Vec::new(),
    };
    let mut harness = harness(&render_state, (480.0, 320.0), 1.0, show_charts, state);
    harness.run_steps(3);
    let image = harness.render().expect("render");
    let title_at = centroid(&image, TITLE);
    let title = |figgy: &FiggyContext| {
        figgy
            .with_renderer(|renderer| {
                renderer
                    .chart(id)
                    .expect("chart")
                    .config()
                    .chart_title
                    .clone()
            })
            .expect("renderer")
    };
    let before = title(&figgy);
    drag_pointer(&mut harness, title_at, title_at + egui::vec2(40.0, 12.0), 4);
    let after = title(&figgy);
    assert!(
        harness.state().errors.is_empty(),
        "{:?}",
        harness.state().errors
    );
    assert!(
        (after.offset_x - before.offset_x - 40.0).abs() < 8.0,
        "the title follows the pointer: {} -> {}",
        before.offset_x,
        after.offset_x
    );

    // An annotation on the active annotation layer moves with the pointer.
    let mut config = figgy
        .with_renderer(|renderer| renderer.chart(id).expect("chart").config().clone())
        .expect("renderer");
    config.chart_title.visible = false;
    config
        .annotations
        .items
        .push(renderer::Annotation::new(renderer::AnnotationKind::Text {
            anchor: renderer::Anchor::Ratio { x: 0.5, y: 0.5 },
            text: renderer::text::RichText::plain("note", NOTE, 18.0, "sans-serif"),
            box_style: Some(
                renderer::BoxStyle::new()
                    .with_fill(NOTE)
                    .with_border_color(NOTE)
                    .with_padding(10.0),
            ),
            align: renderer::NoteAlign::Center,
        }));
    harness.state().charts[0]
        .set_config(config)
        .expect("config");
    figgy
        .with_renderer(|renderer| {
            renderer
                .chart_mut(id)
                .and_then(|mut chart| chart.set_active_layer(renderer::LayerRef::Annotations))
        })
        .expect("renderer")
        .expect("layer");
    harness.run_steps(3);
    let image = harness.render().expect("render");
    let note_at = centroid(&image, NOTE);
    drag_pointer(&mut harness, note_at, note_at + egui::vec2(-50.0, 0.0), 4);
    let anchor = figgy
        .with_renderer(|renderer| {
            match &renderer
                .chart(id)
                .expect("chart")
                .config()
                .annotations
                .items[0]
                .kind
            {
                renderer::AnnotationKind::Text { anchor, .. } => *anchor,
                other => panic!("{other:?}"),
            }
        })
        .expect("renderer");
    let renderer::Anchor::Ratio { x, .. } = anchor else {
        panic!("{anchor:?}");
    };
    assert!(x < 0.45, "the note moved left: {x}");
    assert!(
        harness.state().errors.is_empty(),
        "{:?}",
        harness.state().errors
    );
}

#[test]
fn a_monotonic_plot_area_resizes_with_the_sources() {
    let render_state = render_state();
    let figgy = figgy(&render_state);
    let samples = vec![0.2_f32; 400];
    let plot = live_plot(&figgy, &samples);
    let live = Live {
        plot,
        samples,
        interval: 1e-3,
        response: None,
        error: None,
    };
    let mut harness = harness(&render_state, (480.0, 320.0), 1.0, show_live, live);
    harness.run_steps(3);
    let plot_area = |figgy: &FiggyContext, plot: &MonotonicPlot| {
        figgy
            .with_renderer(|renderer| {
                let chart = renderer.monotonic_chart_ref(plot.id()).expect("chart");
                chart.config().data_area().expect("plot").0
            })
            .expect("renderer")
    };
    let before = plot_area(&figgy, &harness.state().plot);
    // A click on the empty plot (the line runs low) selects it.
    let empty = egui::pos2(
        before.x as f32 + before.width as f32 * 0.5,
        before.y as f32 + 12.0,
    );
    click(&mut harness, empty);
    // Its right edge handle resizes it; the release applies the resize
    // with the source the plot was shown with.
    let edge = egui::pos2(
        (before.x + before.width) as f32,
        before.y as f32 + before.height as f32 * 0.5,
    );
    drag_pointer(&mut harness, edge, edge + egui::vec2(-80.0, 0.0), 4);
    let after = plot_area(&figgy, &harness.state().plot);
    assert_eq!(harness.state().error, None);
    assert!(
        before.width - after.width > 40,
        "the plot area narrowed: {before:?} -> {after:?}"
    );
    // The line still draws over the new plot.
    let image = harness.render().expect("render");
    assert!(count_color(&image, LINE, 40) > 100);
}

/// A chart the host prepares itself: a registered scatter chart it keeps
/// at the widget's rect.
struct OwnChart {
    id: renderer::ChartId,
    view: Option<renderer::ChartView>,
}

impl figgy_egui::PrepareChart for OwnChart {
    fn prepare(
        &mut self,
        frame: &mut renderer::FrameGuard<'_>,
        panel_px: renderer::layout::Rect,
    ) -> renderer::Result<renderer::PreparedFrame> {
        let mut config = frame.chart(self.id)?.config().clone();
        if config.chart_area.0 != panel_px {
            config.chart_area = renderer::layout::ChartArea(panel_px);
            frame.chart_mut(self.id)?.set_config(config.clone())?;
        }
        let view = match self.view.as_mut() {
            Some(view) => view,
            None => self.view.insert(frame.create_chart_view(
                &renderer::Chart::as_given(config),
                panel_px,
                renderer::ViewOptions::new(),
            )?),
        };
        frame.prepare_registered(&mut [renderer::RegisteredChartDrawItem {
            chart_id: self.id,
            view,
        }])
    }
}

#[test]
fn a_prepared_chart_paints_what_the_host_prepares() {
    let render_state = render_state();
    let figgy = figgy(&render_state);
    let xs: Vec<f64> = (0..60).map(f64::from).collect();
    let ys: Vec<f64> = (0..60).map(|i| f64::from(i % 7)).collect();
    figgy.add_column("own_x", &xs).expect("x");
    figgy.add_column("own_y", &ys).expect("y");
    let id = figgy
        .with_renderer(|renderer| {
            renderer.register_chart(
                plain_config(),
                vec![SeriesConfig::scatter("own", "own_x", "own_y").color(LINE)],
            )
        })
        .expect("renderer")
        .expect("chart");
    let prepared =
        figgy_egui::PreparedChart::new(&figgy, OwnChart { id, view: None }).expect("widget");
    let mut harness = harness(
        &render_state,
        (400.0, 300.0),
        1.0,
        |ui, widget: &mut figgy_egui::PreparedChart<OwnChart>| {
            let response = widget.show(ui);
            assert!(response.error.is_none(), "{:?}", response.error);
        },
        prepared,
    );
    harness.run_steps(3);
    let image = harness.render().expect("render");
    assert!(count_color(&image, LINE, 40) > 100, "the scatter draws");
    let has_view = harness
        .state()
        .with(|own, _| own.view.is_some())
        .expect("preparer");
    assert!(has_view);
}

const OVERLAY: Color = Color::from_rgb8(40, 60, 230);

/// An overlay layer's series draws on its own axis, and hover and click
/// pick it through the widget as a base series.
#[test]
fn an_overlay_series_is_picked_and_selected() {
    let render_state = render_state();
    let figgy = figgy(&render_state);
    let xs: Vec<f64> = (0..40).map(f64::from).collect();
    let base: Vec<f64> = (0..40).map(|i| f64::from(i) * 0.1).collect();
    let high: Vec<f64> = (0..40).map(|i| 1000.0 + f64::from(i % 5) * 10.0).collect();
    figgy.add_column("ov_x", &xs).expect("x");
    figgy.add_column("ov_base", &base).expect("base");
    figgy.add_column("ov_high", &high).expect("high");
    let config = renderer::Chart::as_given(plain_config())
        .with_overlay(renderer::default::default_axis_options_y(), &["high"])
        .config()
        .clone();
    let series = vec![
        SeriesConfig::line("base", "ov_x", "ov_base")
            .color(LINE)
            .width(2.0),
        SeriesConfig::scatter("high", "ov_x", "ov_high").color(OVERLAY),
    ];
    let chart = Chart::new(&figgy, config, series).expect("chart");
    let state = Charts {
        charts: vec![chart],
        responses: Vec::new(),
        rects: Vec::new(),
        errors: Vec::new(),
    };
    let mut harness = harness(&render_state, (480.0, 320.0), 1.0, show_charts, state);
    harness.run_steps(3);
    let image = harness.render().expect("render");
    assert!(count_color(&image, LINE, 40) > 100, "the base line draws");
    // The lowest overlay marker, clear of the axis lines at the plot's top.
    let (x, y) = image
        .enumerate_pixels()
        .filter(|(_, _, pixel)| close(**pixel, OVERLAY, 20))
        .map(|(x, y, _)| (x, y))
        .max_by_key(|&(_, y)| y)
        .expect("the overlay series draws");
    click(&mut harness, egui::pos2(x as f32, y as f32 - 3.0));
    let selected = harness.state().responses[0].1.clone();
    assert!(
        matches!(&selected, Some(DataIndex::Point { series_id, .. }) if series_id == "high"),
        "{selected:?}"
    );
    assert!(
        harness.state().errors.is_empty(),
        "{:?}",
        harness.state().errors
    );
}

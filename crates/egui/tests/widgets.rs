//! Headless plot tests (#566): egui_kittest's wgpu renderer drives the
//! plots through egui-wgpu's real paint callbacks, on the device of a
//! render state the figgy context is installed in (lavapipe in CI).

#![cfg(not(target_arch = "wasm32"))]

use std::sync::atomic::{AtomicUsize, Ordering};

use egui_figure::MonotonicSlices;
use egui_figure::{
    Arrows, Band, BoxPlot, Candles, HLine, Line3D, LineStyle, Note, PieChart, Plot3D, Points3D,
    PolarPlot, RadarChart, RadarPolygon, Slice, Span, Surface, Text, VLine,
};
use egui_figure::{
    AutoFit, BarChart, DataIndex, ExportScale, FiggyContext, FiggyOptions, FiggyStyle, Heatmap,
    HostColumn, Legend, Line, MonotonicGroup, MonotonicLine, MonotonicPlot, Plot, PlotBounds,
    Points,
};
use egui_figure::{ColumnPairWriter, ColumnSource};
use egui_figure::{DragAction, InputPolicy, Propagation, ZoomModifiers};
use egui_kittest::Harness;
use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};

const RED: egui::Color32 = egui::Color32::from_rgb(230, 40, 40);
const BLUE: egui::Color32 = egui::Color32::from_rgb(20, 90, 250);
const GREEN: egui::Color32 = egui::Color32::from_rgb(30, 200, 60);

fn render_state() -> egui_wgpu::RenderState {
    create_render_state(
        default_wgpu_setup(),
        egui_wgpu::RendererOptions::PREDICTABLE,
    )
}

/// The result of one plot's `show`, kept for the test to read.
#[derive(Clone, Debug, Default)]
struct Seen {
    id: Option<egui::Id>,
    rect: Option<egui::Rect>,
    plot_rect: Option<egui::Rect>,
    bounds: Option<PlotBounds>,
    hovered: Option<DataIndex>,
    selected: Option<DataIndex>,
    selected_annotation: Option<String>,
    pointer: Option<[f64; 2]>,
    following: Option<bool>,
    selected_in_view: Option<bool>,
    /// Whether any frame since the last clear reported a moved view.
    view_changed: bool,
    errors: Vec<String>,
}

impl Seen {
    fn pointer_is_none(&self) -> bool {
        self.pointer.is_none()
    }

    fn record<R>(&mut self, response: &egui_figure::PlotResponse<R>) {
        self.id = Some(response.id);
        self.rect = Some(response.response.rect);
        self.plot_rect = response.plot_rect;
        self.bounds = response.bounds;
        self.hovered = response.hovered_data.clone();
        self.selected = response.selected_data.clone();
        self.selected_annotation = response.selected_annotation.clone();
        self.pointer = response.pointer;
        self.following = response.following;
        self.selected_in_view = response.selected_in_view;
        self.view_changed |= response.interaction.view_changed;
        if let Some(error) = &response.error {
            self.errors.push(error.to_string());
        }
    }
}

/// A harness whose app installs figgy on its first frame and then runs
/// `app`, rendering every step through `render_state`.
fn harness<'a, S: 'a>(
    render_state: &egui_wgpu::RenderState,
    size: (f32, f32),
    pixels_per_point: f32,
    mut app: impl FnMut(&mut egui::Ui, &mut S) + 'a,
    state: S,
) -> Harness<'a, S> {
    let installed = render_state.clone();
    Harness::builder()
        .with_size(egui::vec2(size.0, size.1))
        .with_pixels_per_point(pixels_per_point)
        .with_step_dt(1.0 / 60.0)
        .with_render_every_step(true)
        .renderer(WgpuTestRenderer::from_render_state(render_state.clone()))
        .build_ui_state(
            move |ui, state| {
                if FiggyContext::get(ui.ctx()).is_none() {
                    FiggyContext::install(ui.ctx(), &installed, FiggyOptions::default())
                        .expect("figgy context");
                }
                app(ui, state);
            },
            state,
        )
}

fn close(pixel: image::Rgba<u8>, color: egui::Color32, tolerance: i32) -> bool {
    let target = [color.r(), color.g(), color.b()];
    (0..3).all(|c| (i32::from(pixel.0[c]) - i32::from(target[c])).abs() <= tolerance)
}

fn count_color(image: &image::RgbaImage, color: egui::Color32, tolerance: i32) -> usize {
    image
        .pixels()
        .filter(|pixel| close(**pixel, color, tolerance))
        .count()
}

/// The runs of `color` along row `y`, as `(first, last)` columns.
fn color_runs(image: &image::RgbaImage, y: u32, color: egui::Color32) -> Vec<(u32, u32)> {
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

fn png_size(png: &[u8]) -> (u32, u32) {
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let word = |at: usize| u32::from_be_bytes([png[at], png[at + 1], png[at + 2], png[at + 3]]);
    (word(16), word(20))
}

fn button(pos: egui::Pos2, button: egui::PointerButton, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

/// Presses `which` at `from`, moves to `to` in `steps` moves and releases.
fn drag<S>(
    harness: &mut Harness<'_, S>,
    which: egui::PointerButton,
    from: egui::Pos2,
    to: egui::Pos2,
    steps: usize,
) {
    harness.hover_at(from);
    harness.step();
    harness.event(button(from, which, true));
    harness.step();
    for k in 1..=steps {
        let t = k as f32 / steps as f32;
        harness.event(egui::Event::PointerMoved(from + (to - from) * t));
        harness.step();
    }
    harness.event(button(to, which, false));
    harness.run_steps(2);
}

fn double_click<S>(harness: &mut Harness<'_, S>, at: egui::Pos2) {
    harness.hover_at(at);
    harness.step();
    for _ in 0..2 {
        harness.event(button(at, egui::PointerButton::Primary, true));
        harness.step();
        harness.event(button(at, egui::PointerButton::Primary, false));
        harness.step();
    }
}

fn click<S>(harness: &mut Harness<'_, S>, at: egui::Pos2) {
    drag(harness, egui::PointerButton::Primary, at, at, 0);
}

// ---- general plots ----

struct Data {
    xs: Vec<f64>,
    ys: Vec<f64>,
    revision: u64,
    seen: Seen,
}

fn sine(n: usize) -> Data {
    Data {
        xs: (0..n).map(|i| i as f64).collect(),
        ys: (0..n).map(|i| (i as f64 * 0.3).sin()).collect(),
        revision: 0,
        seen: Seen::default(),
    }
}

fn show_line(ui: &mut egui::Ui, data: &mut Data) {
    let response = Plot::new("line")
        .legend(Legend::default())
        .show(ui, |plot_ui| {
            plot_ui.line(
                Line::new("signal", data.xs.as_slice(), data.ys.as_slice())
                    .color(RED)
                    .width(2.0)
                    .revision(data.revision),
            );
        });
    data.seen.record(&response);
}

#[test]
fn line_points_bars_and_heatmap_draw() {
    let render_state = render_state();
    struct All {
        xs: Vec<f64>,
        ys: Vec<f64>,
        bars: Vec<f64>,
        hx: Vec<f64>,
        hy: Vec<f64>,
        columns: Vec<Vec<f64>>,
        errors: Vec<String>,
    }
    let all = All {
        xs: (0..200).map(|i| i as f64).collect(),
        ys: (0..200).map(|i| (i as f64 * 0.1).sin()).collect(),
        bars: vec![3.0, 5.0, 2.0, 4.0],
        hx: (0..12).map(f64::from).collect(),
        hy: (0..8).map(f64::from).collect(),
        columns: (0..12)
            .map(|i| (0..8).map(|j| f64::from(i * j)).collect())
            .collect(),
        errors: Vec::new(),
    };
    let mut harness = harness(
        &render_state,
        (420.0, 900.0),
        1.0,
        |ui, all: &mut All| {
            let record = |response: egui_figure::PlotResponse<()>, errors: &mut Vec<String>| {
                if let Some(error) = response.error {
                    errors.push(error.to_string());
                }
            };
            let r = Plot::new("xy").height(300.0).show(ui, |plot_ui| {
                plot_ui.line(Line::new("line", all.xs.as_slice(), all.ys.as_slice()).color(RED));
                plot_ui.points(Points::new("points", &all.xs[..20], &all.ys[..20]).color(BLUE));
            });
            record(r, &mut all.errors);
            let r = Plot::new("bars").height(300.0).show(ui, |plot_ui| {
                plot_ui.bar_chart(
                    BarChart::new("bars", all.bars.as_slice())
                        .categories(["a", "b", "c", "d"])
                        .color(RED),
                );
            });
            record(r, &mut all.errors);
            let r = Plot::new("heat").height(300.0).show(ui, |plot_ui| {
                plot_ui.heatmap(Heatmap::new(
                    "heat",
                    all.hx.as_slice(),
                    all.hy.as_slice(),
                    all.columns.iter().map(Vec::as_slice),
                ));
            });
            record(r, &mut all.errors);
        },
        all,
    );
    harness.run_steps(3);
    let image = harness.render().expect("render");
    assert!(
        harness.state().errors.is_empty(),
        "{:?}",
        harness.state().errors
    );
    let band = |k: u32| image::imageops::crop_imm(&image, 0, k * 300, 420, 300).to_image();
    assert!(count_color(&band(0), RED, 40) > 200, "the line draws");
    assert!(count_color(&band(0), BLUE, 40) > 20, "the points draw");
    assert!(count_color(&band(1), RED, 60) > 2000, "the bars draw");
    let heat = band(2);
    let background = *heat.get_pixel(2, 2);
    let painted = heat.pixels().filter(|pixel| **pixel != background).count();
    assert!(painted > 5000, "the heatmap draws ({painted} pixels)");
}

/// The data is uploaded on first use, again when the revision or the
/// length changes, and never on a frame where neither did.
#[test]
fn columns_upload_only_when_the_revision_or_length_changes() {
    struct Counted {
        values: Vec<f64>,
        writes: AtomicUsize,
    }
    impl ColumnSource for Counted {
        fn len(&self) -> usize {
            self.values.len()
        }
        fn write_pairs(&self, dst: &mut ColumnPairWriter<'_>) {
            self.writes.fetch_add(1, Ordering::Relaxed);
            for (index, value) in self.values.iter().enumerate() {
                dst.write_value(index, *value);
            }
        }
    }
    struct State {
        xs: Counted,
        ys: Counted,
        revision: u64,
        errors: Vec<String>,
    }
    let render_state = render_state();
    let counted = |values: Vec<f64>| Counted {
        values,
        writes: AtomicUsize::new(0),
    };
    let state = State {
        xs: counted((0..100).map(f64::from).collect()),
        ys: counted((0..100).map(|i| f64::from(i % 7)).collect()),
        revision: 0,
        errors: Vec::new(),
    };
    let mut harness = harness(
        &render_state,
        (400.0, 300.0),
        1.0,
        |ui, state: &mut State| {
            let response = Plot::new("counted").show(ui, |plot_ui| {
                plot_ui.line(
                    Line::new("c", HostColumn(&state.xs), HostColumn(&state.ys))
                        .revision(state.revision),
                );
            });
            if let Some(error) = response.error {
                state.errors.push(error.to_string());
            }
        },
        state,
    );
    let writes = |harness: &Harness<'_, State>| {
        (
            harness.state().xs.writes.load(Ordering::Relaxed),
            harness.state().ys.writes.load(Ordering::Relaxed),
        )
    };
    harness.run_steps(5);
    assert!(
        harness.state().errors.is_empty(),
        "{:?}",
        harness.state().errors
    );
    assert_eq!(writes(&harness), (1, 1), "one upload on first use");
    harness.run_steps(5);
    assert_eq!(
        writes(&harness),
        (1, 1),
        "nothing re-uploaded while unchanged"
    );
    harness.state_mut().revision = 1;
    harness.run_steps(2);
    assert_eq!(writes(&harness), (2, 2), "a new revision re-uploads");
    harness.state_mut().ys.values.push(3.0);
    harness.state_mut().xs.values.push(100.0);
    harness.run_steps(2);
    assert_eq!(writes(&harness), (3, 3), "a new length re-uploads");
    harness.run_steps(3);
    assert_eq!(writes(&harness), (3, 3));
}

#[test]
fn drag_pans_ctrl_scroll_zooms_and_a_double_click_resets() {
    let render_state = render_state();
    let mut harness = harness(&render_state, (480.0, 320.0), 1.0, show_line, sine(100));
    harness.run_steps(3);
    let fitted = harness.state().seen.bounds.expect("bounds");
    let rect = harness.state().seen.rect.expect("rect");
    let center = rect.center();

    // A drag right pans the view left: the x bounds decrease.
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        center,
        center + egui::vec2(100.0, 0.0),
        4,
    );
    let panned = harness.state().seen.bounds.expect("bounds");
    let span = fitted.max[0] - fitted.min[0];
    assert!(
        panned.min[0] < fitted.min[0] - 0.1 * span,
        "{fitted:?} -> {panned:?}"
    );
    assert!(
        ((panned.max[0] - panned.min[0]) - span).abs() < 1e-6 * span,
        "a pan keeps the span"
    );

    // A zoom of 2 around the centre halves both spans.
    harness.hover_at(center);
    harness.step();
    harness.event(egui::Event::Zoom(2.0));
    harness.run_steps(2);
    let zoomed = harness.state().seen.bounds.expect("bounds");
    let ratio = (zoomed.max[0] - zoomed.min[0]) / (panned.max[0] - panned.min[0]);
    assert!((ratio - 0.5).abs() < 0.05, "zoom ratio {ratio}");

    // A box zoom with the secondary button shows the box.
    drag(
        &mut harness,
        egui::PointerButton::Secondary,
        center - egui::vec2(60.0, 40.0),
        center + egui::vec2(60.0, 40.0),
        3,
    );
    let boxed = harness.state().seen.bounds.expect("bounds");
    assert!(boxed.max[0] - boxed.min[0] < zoomed.max[0] - zoomed.min[0]);

    // A double click returns to the fitted bounds.
    harness.hover_at(center);
    harness.step();
    double_click(&mut harness, center);
    harness.run_steps(3);
    let reset = harness.state().seen.bounds.expect("bounds");
    assert_eq!(reset, fitted, "the double click resets");
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
}

#[test]
fn a_legend_click_hides_and_shows_an_item() {
    let render_state = render_state();
    // A falling line: the plot's top right holds only the legend.
    let mut data = sine(100);
    data.ys = (0..100).map(|i| -f64::from(i)).collect();
    let mut harness = harness(&render_state, (480.0, 320.0), 1.0, show_line, data);
    harness.run_steps(3);
    let image = harness.render().expect("render");
    let rect = harness.state().seen.rect.expect("rect");
    // The legend's symbol: the line's colour in the plot's top-right part.
    let (x, y) = image
        .enumerate_pixels()
        .filter(|(x, y, pixel)| {
            *x as f32 > rect.center().x
                && (*y as f32) < rect.top() + 80.0
                && close(**pixel, RED, 40)
        })
        .map(|(x, y, _)| (x, y))
        .min_by_key(|&(_, y)| y)
        .expect("the legend symbol");
    let before = count_color(&image, RED, 40);
    click(&mut harness, egui::pos2(x as f32 + 2.0, y as f32));
    harness.run_steps(2);
    let hidden = harness.render().expect("render");
    let after = count_color(&hidden, RED, 40);
    assert!(
        after < before / 4,
        "the line is hidden: {before} -> {after}"
    );
    click(&mut harness, egui::pos2(x as f32 + 2.0, y as f32));
    harness.run_steps(2);
    let shown = harness.render().expect("render");
    assert!(
        count_color(&shown, RED, 40) > before / 2,
        "the line shows again"
    );
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
}

#[test]
fn linked_axes_follow_each_other() {
    struct Two {
        data: Data,
        top: Seen,
        bottom: Seen,
    }
    let render_state = render_state();
    let two = Two {
        data: sine(100),
        top: Seen::default(),
        bottom: Seen::default(),
    };
    let mut harness = harness(
        &render_state,
        (480.0, 600.0),
        1.0,
        |ui, two: &mut Two| {
            let data = &two.data;
            for (name, seen) in [("top", &mut two.top), ("bottom", &mut two.bottom)] {
                let response = Plot::new(name)
                    .height(290.0)
                    .link_axis("group", [true, false])
                    .link_cursor("group", [true, false])
                    .show(ui, |plot_ui| {
                        plot_ui.line(Line::new(name, data.xs.as_slice(), data.ys.as_slice()));
                    });
                seen.record(&response);
            }
        },
        two,
    );
    harness.run_steps(3);
    let top = harness.state().top.rect.expect("rect");
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        top.center(),
        top.center() + egui::vec2(-120.0, 0.0),
        4,
    );
    harness.run_steps(2);
    let (a, b) = (
        harness.state().top.bounds.expect("bounds"),
        harness.state().bottom.bounds.expect("bounds"),
    );
    assert!(
        (a.min[0] - b.min[0]).abs() < 1e-9 && (a.max[0] - b.max[0]).abs() < 1e-9,
        "{a:?} {b:?}"
    );
    let fitted_span = 99.0;
    assert!(
        a.min[0] > 0.0 + 0.05 * fitted_span,
        "the pan moved x: {a:?}"
    );
    assert!(harness.state().top.errors.is_empty() && harness.state().bottom.errors.is_empty());
}

#[test]
fn hover_click_and_arrow_keys_report_bars() {
    struct Bars {
        values: Vec<f64>,
        seen: Seen,
    }
    let render_state = render_state();
    let mut harness = harness(
        &render_state,
        (480.0, 320.0),
        1.0,
        |ui, bars: &mut Bars| {
            let response = Plot::new("bars").allow_drag(false).show(ui, |plot_ui| {
                plot_ui.bar_chart(BarChart::new("bars", bars.values.as_slice()).color(RED));
            });
            bars.seen.record(&response);
        },
        Bars {
            values: vec![3.0, 5.0, 2.0, 4.0],
            seen: Seen::default(),
        },
    );
    harness.run_steps(3);
    let image = harness.render().expect("render");
    let rect = harness.state().seen.rect.expect("rect");
    let row = (rect.max.y - 60.0) as u32;
    let runs = color_runs(&image, row, RED);
    assert_eq!(runs.len(), 4, "four bars: {runs:?}");
    let at = egui::pos2((runs[1].0 + runs[1].1) as f32 / 2.0, row as f32);
    harness.hover_at(at);
    harness.run_steps(4);
    let item = |index| {
        Some(DataIndex::Bin {
            series_id: "item0".into(),
            index,
        })
    };
    let hovered = harness.state().seen.hovered.clone();
    assert!(
        matches!(&hovered, Some(DataIndex::Bin { index: 1, .. })),
        "{hovered:?}"
    );
    click(&mut harness, at);
    assert_eq!(harness.state().seen.selected, item(1));
    harness.key_press(egui::Key::ArrowRight);
    harness.run_steps(2);
    assert_eq!(harness.state().seen.selected, item(2));
    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);
    assert_eq!(harness.state().seen.selected, None);
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
}

#[test]
fn a_visuals_switch_restyles_the_plot() {
    struct Styled {
        data: Data,
        dark: bool,
    }
    let render_state = render_state();
    let mut harness = harness(
        &render_state,
        (400.0, 300.0),
        1.0,
        |ui, styled: &mut Styled| {
            let visuals = if styled.dark {
                egui::Visuals::dark()
            } else {
                egui::Visuals::light()
            };
            let data = &styled.data;
            let response = Plot::new("styled")
                .style(FiggyStyle::from_visuals(&visuals))
                .show(ui, |plot_ui| {
                    plot_ui.line(Line::new("s", data.xs.as_slice(), data.ys.as_slice()));
                });
            styled.data.seen.record(&response);
        },
        Styled {
            data: sine(100),
            dark: true,
        },
    );
    harness.run_steps(3);
    let luma = |image: &image::RgbaImage| {
        let pixel = image.get_pixel(20, 20).0;
        u32::from(pixel[0]) + u32::from(pixel[1]) + u32::from(pixel[2])
    };
    let dark = harness.render().expect("render");
    harness.state_mut().dark = false;
    harness.run_steps(3);
    let light = harness.render().expect("render");
    assert!(luma(&dark) < 200, "dark: {}", luma(&dark));
    assert!(luma(&light) > 500, "light: {}", luma(&light));
    assert!(
        harness.state().data.seen.errors.is_empty(),
        "{:?}",
        harness.state().data.seen.errors
    );
}

#[test]
fn png_export_at_1x_and_2x() {
    let render_state = render_state();
    let mut harness = harness(&render_state, (300.0, 200.0), 2.0, show_line, sine(100));
    harness.run_steps(3);
    let screen = harness.render().expect("render");
    assert_eq!((screen.width(), screen.height()), (600, 400));
    let seen = harness.state().seen.clone();
    let (id, rect) = (seen.id.expect("id"), seen.rect.expect("rect"));
    let ctx = harness.ctx.clone();
    let one = egui_figure::export_png(&ctx, id, ExportScale::X1).expect("1x");
    let two = egui_figure::export_png(&ctx, id, ExportScale::X2).expect("2x");
    let (w, h) = (rect.width().round() as u32, rect.height().round() as u32);
    let (w1, h1) = png_size(&one);
    let (w2, h2) = png_size(&two);
    assert!(
        w1.abs_diff(w) <= 2 && h1.abs_diff(h) <= 2,
        "{w1}x{h1} for {w}x{h}"
    );
    assert!(
        w2.abs_diff(2 * w) <= 2 && h2.abs_diff(2 * h) <= 2,
        "{w2}x{h2} for {w}x{h}"
    );
}

#[test]
fn the_title_drags() {
    struct Titled {
        data: Data,
        seen: Seen,
    }
    let render_state = render_state();
    let mut harness = harness(
        &render_state,
        (480.0, 320.0),
        1.0,
        |ui, titled: &mut Titled| {
            let data = &titled.data;
            let response = Plot::new("titled")
                .title("Title text")
                .edit_decorations(true)
                .show(ui, |plot_ui| {
                    plot_ui.line(Line::new("t", data.xs.as_slice(), data.ys.as_slice()));
                });
            titled.seen.record(&response);
        },
        Titled {
            data: sine(50),
            seen: Seen::default(),
        },
    );
    harness.run_steps(3);
    let before = harness.render().expect("render");
    let rect = harness.state().seen.rect.expect("rect");
    // The title's ink: the darkest row band near the plot's top centre.
    let (cx, cy) = (rect.center().x as u32, (rect.top() + 14.0) as u32);
    let at = (cy.saturating_sub(10)..cy + 14)
        .flat_map(|y| (cx - 40..cx + 40).map(move |x| (x, y)))
        .min_by_key(|&(x, y)| {
            let p = before.get_pixel(x, y).0;
            u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2])
        })
        .expect("title ink");
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        egui::pos2(at.0 as f32, at.1 as f32),
        egui::pos2(at.0 as f32 + 60.0, at.1 as f32 + 20.0),
        4,
    );
    let after = harness.render().expect("render");
    assert_ne!(before.as_raw(), after.as_raw(), "the title moved");
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
}

/// Rule 10: no count limit. Many items of many rows draw.
///
/// The widget has never capped items or rows, so the sizes only need to be
/// many. Every segment is drawn in the first frame (rule 10 leaves that cost
/// to the host), and egui_kittest waits at most 10 s for a frame's
/// submissions: 80 lines of 50,000 rows (4 million segments) took 6.4 s on
/// lavapipe and over 10 s on WARP, both CPU rasterisers. 80 lines of 2,000
/// rows keep the same checks within that wait.
#[test]
fn many_items_and_rows_draw() {
    struct Many {
        xs: Vec<f64>,
        ys: Vec<Vec<f64>>,
        errors: Vec<String>,
    }
    let render_state = render_state();
    let rows = 2_000;
    let many = Many {
        xs: (0..rows).map(|i| i as f64).collect(),
        ys: (0..80)
            .map(|k| {
                (0..rows)
                    .map(|i| ((i + k * 997) as f64 * 1e-3).sin() + k as f64)
                    .collect()
            })
            .collect(),
        errors: Vec::new(),
    };
    let mut harness = harness(
        &render_state,
        (400.0, 300.0),
        1.0,
        |ui, many: &mut Many| {
            let response = Plot::new("many").show(ui, |plot_ui| {
                for (k, ys) in many.ys.iter().enumerate() {
                    plot_ui.line(
                        Line::new(format!("l{k}"), many.xs.as_slice(), ys.as_slice()).color(RED),
                    );
                }
            });
            if let Some(error) = response.error {
                many.errors.push(error.to_string());
            }
        },
        many,
    );
    harness.run_steps(2);
    let image = harness.render().expect("render");
    assert!(
        harness.state().errors.is_empty(),
        "{:?}",
        harness.state().errors
    );
    assert!(count_color(&image, RED, 40) > 5000);
}

// ---- live plots ----

struct Live {
    window: Vec<f32>,
    fresh: Vec<f32>,
    start: f64,
    interval: f64,
    revision: u64,
    seen: Seen,
}

fn wave(n: usize, phase: usize) -> Vec<f32> {
    (0..n).map(|i| ((i + phase) as f32 * 0.02).sin()).collect()
}

fn show_live(ui: &mut egui::Ui, live: &mut Live) {
    let channels = [live.window.as_slice()];
    let source = MonotonicSlices::new(live.start, live.interval, &channels);
    let new = [live.fresh.as_slice()];
    let appended = MonotonicSlices::new(0.0, live.interval, &new);
    let response = MonotonicPlot::new("live")
        .legend(Legend::default())
        .style(FiggyStyle::from_visuals(&egui::Visuals::dark()))
        .show(ui, |plot_ui| {
            plot_ui.group(
                MonotonicGroup::new("daq", &source)
                    .revision(live.revision)
                    .appended(&appended)
                    .line(MonotonicLine::new("ch0").color(RED).width(2.0)),
            );
        });
    live.seen.record(&response);
}

fn live(n: usize) -> Live {
    Live {
        window: wave(n, 0),
        fresh: Vec::new(),
        start: 0.0,
        interval: 1e-3,
        revision: 0,
        seen: Seen::default(),
    }
}

#[test]
fn a_live_plot_draws_appends_slides_and_resizes() {
    let render_state = render_state();
    let mut harness = harness(&render_state, (480.0, 320.0), 1.0, show_live, live(4000));
    harness.run_steps(3);
    let first = harness.render().expect("render");
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
    assert!(count_color(&first, RED, 40) > 300, "the line draws");
    let before = harness.state().seen.bounds.expect("bounds");

    // One revision on, with the new samples: the window slides by exactly
    // their span.
    let fresh = wave(1000, 4000);
    {
        let live = harness.state_mut();
        live.window.drain(..1000);
        live.window.extend_from_slice(&fresh);
        live.fresh = fresh;
        live.start += 1.0;
        live.revision = 1;
    }
    harness.run_steps(2);
    let after = harness.state().seen.bounds.expect("bounds");
    assert!(
        (after.min[0] - before.min[0] - 1.0).abs() < 1e-9,
        "{before:?} -> {after:?}"
    );
    assert!(
        (after.max[0] - before.max[0] - 1.0).abs() < 1e-9,
        "{before:?} -> {after:?}"
    );
    let slid = harness.render().expect("render");
    assert!(count_color(&slid, RED, 40) > 300);
    assert_ne!(first.as_raw(), slid.as_raw());

    // A resize reduces again from the lent source.
    harness.set_size(egui::vec2(360.0, 260.0));
    harness.run_steps(2);
    let resized = harness.render().expect("render");
    assert!(count_color(&resized, RED, 40) > 200);
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
}

#[test]
fn a_live_plot_pans_zooms_and_resets_through_its_source() {
    let render_state = render_state();
    let mut harness = harness(&render_state, (480.0, 320.0), 1.0, show_live, live(4000));
    harness.run_steps(3);
    let fitted = harness.state().seen.bounds.expect("bounds");
    let center = harness.state().seen.rect.expect("rect").center();
    harness.hover_at(center);
    harness.step();
    harness.event(egui::Event::Zoom(4.0));
    harness.run_steps(2);
    let zoomed = harness.state().seen.bounds.expect("bounds");
    let ratio = (zoomed.max[0] - zoomed.min[0]) / (fitted.max[0] - fitted.min[0]);
    assert!((ratio - 0.25).abs() < 0.03, "zoom ratio {ratio}");
    let image = harness.render().expect("render");
    assert!(count_color(&image, RED, 40) > 200, "the zoomed line draws");
    double_click(&mut harness, center);
    harness.run_steps(3);
    let reset = harness.state().seen.bounds.expect("bounds");
    assert!(
        (reset.min[0] - fitted.min[0]).abs() < 1e-9 && (reset.max[0] - fitted.max[0]).abs() < 1e-9
    );
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
}

#[test]
fn a_live_plot_reports_hover_click_and_steps() {
    let render_state = render_state();
    let mut state = live(400);
    state.window = vec![0.5; 400];
    state.interval = 1.0;
    let mut harness = harness(&render_state, (480.0, 320.0), 1.0, show_live, state);
    harness.run_steps(3);
    let image = harness.render().expect("render");
    let rect = harness.state().seen.rect.expect("rect");
    let x = rect.center().x as u32;
    let y = (rect.top() as u32..rect.bottom() as u32)
        .find(|&y| close(*image.get_pixel(x, y), RED, 60))
        .expect("the line crosses the middle");
    let at = egui::pos2(x as f32, y as f32 + 0.5);
    harness.hover_at(at);
    harness.run_steps(4);
    assert!(
        matches!(&harness.state().seen.hovered, Some(DataIndex::Point { .. })),
        "{:?}",
        harness.state().seen.hovered
    );
    click(&mut harness, at);
    let Some(DataIndex::Point { index, .. }) = harness.state().seen.selected.clone() else {
        panic!(
            "a click selects a sample: {:?}",
            harness.state().seen.selected
        );
    };
    harness.key_press(egui::Key::ArrowRight);
    harness.run_steps(2);
    let Some(DataIndex::Point { index: next, .. }) = harness.state().seen.selected.clone() else {
        panic!("the step keeps a sample selected");
    };
    assert!(next > index, "{index} -> {next}");
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
}

/// The host's next frame of a live plot: `count` new samples arrive, the
/// window drops as many from its front, and the revision moves by one.
fn arrive(harness: &mut Harness<'_, Live>, count: usize) {
    let live = harness.state_mut();
    let phase = (live.start / live.interval).round() as usize + live.window.len();
    let fresh = wave(count, phase);
    live.window.drain(..count);
    live.window.extend_from_slice(&fresh);
    live.start += count as f64 * live.interval;
    live.fresh = fresh;
    live.revision += 1;
    harness.step();
}

/// The x of the newest sample of the host's window.
fn newest(live: &Live) -> f64 {
    live.start + (live.window.len() - 1) as f64 * live.interval
}

fn no_errors(harness: &Harness<'_, Live>, when: &str) {
    assert!(
        harness.state().seen.errors.is_empty(),
        "{when}: {:?}",
        harness.state().seen.errors
    );
}

/// A live plot follows its newest samples through a pan of y and a zoom of
/// x: x and y are independent, and a zoom in x keeps the right edge on the
/// newest sample at the new span, wherever the pointer is.
#[test]
fn a_live_plot_keeps_following_through_a_y_pan_and_an_x_zoom() {
    let render_state = render_state();
    let mut harness = harness(&render_state, (480.0, 320.0), 1.0, show_live, live(4000));
    harness.run_steps(3);
    assert_eq!(harness.state().seen.following, Some(true), "it starts live");
    let fitted = harness.state().seen.bounds.expect("bounds");
    let span = fitted.max[0] - fitted.min[0];
    for _ in 0..10 {
        arrive(&mut harness, 40);
    }
    let slid = harness.state().seen.bounds.expect("bounds");
    assert!(
        (slid.max[0] - fitted.max[0] - 0.4).abs() < 1e-6
            && (slid.max[0] - slid.min[0] - span).abs() < 1e-9,
        "ten appends slide the window by 0.4: {fitted:?} -> {slid:?}"
    );

    // A drag along y pans y and leaves the follow alone.
    let rect = harness.state().seen.plot_rect.expect("plot rect");
    let from = rect.center();
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        from,
        from + egui::vec2(3.0, 50.0),
        5,
    );
    let panned = harness.state().seen.bounds.expect("bounds");
    assert!(
        (panned.min[1] - slid.min[1]).abs() > 0.05,
        "the drag pans y: {slid:?} -> {panned:?}"
    );
    assert_eq!(
        harness.state().seen.following,
        Some(true),
        "y leaves it live"
    );
    for _ in 0..10 {
        arrive(&mut harness, 40);
    }
    let after = harness.state().seen.bounds.expect("bounds");
    assert!(
        (after.max[0] - panned.max[0] - 0.4).abs() < 1e-6,
        "the window keeps sliding after a y pan: {panned:?} -> {after:?}"
    );
    assert!(
        (after.min[1] - panned.min[1]).abs() < 1e-9 && (after.max[1] - panned.max[1]).abs() < 1e-9,
        "and keeps the y the user chose"
    );
    assert!(
        (after.max[0] - newest(harness.state())).abs() < 2e-3,
        "the right edge is the newest sample: {} for {}",
        after.max[0],
        newest(harness.state())
    );

    // A zoom in x with the pointer at the left of the plot: the span
    // halves and the right edge stays.
    harness.hover_at(egui::pos2(rect.left() + 20.0, rect.center().y));
    harness.step();
    harness.event(egui::Event::Zoom(2.0));
    harness.run_steps(2);
    let zoomed = harness.state().seen.bounds.expect("bounds");
    let ratio = (zoomed.max[0] - zoomed.min[0]) / span;
    assert!((ratio - 0.5).abs() < 0.03, "the span halves: {ratio}");
    assert!(
        (zoomed.max[0] - after.max[0]).abs() < 2e-3,
        "the right edge stays on the newest sample: {} for {}",
        zoomed.max[0],
        after.max[0]
    );
    assert_eq!(
        harness.state().seen.following,
        Some(true),
        "a zoom leaves it live"
    );
    for _ in 0..25 {
        arrive(&mut harness, 40);
    }
    let live_again = harness.state().seen.bounds.expect("bounds");
    assert!(
        (live_again.max[0] - zoomed.max[0] - 1.0).abs() < 1e-6
            && ((live_again.max[0] - live_again.min[0]) / span - ratio).abs() < 1e-9,
        "it slides at the new span: {zoomed:?} -> {live_again:?}"
    );
    let image = harness.render().expect("render");
    assert!(count_color(&image, RED, 40) > 200, "the line draws");
    no_errors(&harness, "following");
}

/// A pan back in x pauses a live plot where the user put it, while samples
/// keep arriving without an error; panning its right edge forward to the
/// newest sample resumes it; the host pauses and resumes it through
/// `set_following`; and a double click resumes it autoscaled.
#[test]
fn a_live_plot_pauses_on_a_pan_back_and_resumes() {
    let render_state = render_state();
    let mut harness = harness(&render_state, (480.0, 320.0), 1.0, show_live, live(4000));
    harness.run_steps(3);
    for _ in 0..5 {
        arrive(&mut harness, 40);
    }
    // The window shows half of what the host holds, so a pan back has
    // history to reach.
    let rect = harness.state().seen.plot_rect.expect("plot rect");
    harness.hover_at(rect.center());
    harness.step();
    harness.event(egui::Event::Zoom(2.0));
    harness.run_steps(2);
    let live_bounds = harness.state().seen.bounds.expect("bounds");
    let span = live_bounds.max[0] - live_bounds.min[0];
    let id = harness.state().seen.id.expect("id");

    // Dragging the plot to the right looks back in time: paused.
    let from = rect.center();
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        from,
        from + egui::vec2(90.0, 2.0),
        6,
    );
    let paused = harness.state().seen.bounds.expect("bounds");
    assert_eq!(
        harness.state().seen.following,
        Some(false),
        "a pan back pauses"
    );
    assert!(
        paused.max[0] < live_bounds.max[0] - 0.2,
        "the window moved back: {live_bounds:?} -> {paused:?}"
    );
    for _ in 0..40 {
        arrive(&mut harness, 40);
    }
    assert_eq!(
        harness.state().seen.bounds,
        Some(paused),
        "the paused window stays while samples arrive"
    );
    assert_eq!(harness.state().seen.following, Some(false));
    no_errors(&harness, "paused through forty appends");
    let image = harness.render().expect("render");
    assert!(count_color(&image, RED, 40) > 200, "the paused line draws");

    // Dragging the other way until the right edge reaches the newest
    // sample resumes the follow there.
    for _ in 0..8 {
        let at = harness.state().seen.plot_rect.expect("plot rect").center();
        drag(
            &mut harness,
            egui::PointerButton::Primary,
            at + egui::vec2(100.0, 0.0),
            at + egui::vec2(-100.0, 2.0),
            6,
        );
        if harness.state().seen.following == Some(true) {
            break;
        }
    }
    assert_eq!(
        harness.state().seen.following,
        Some(true),
        "panning forward to the newest sample resumes"
    );
    harness.step();
    let resumed = harness.state().seen.bounds.expect("bounds");
    assert!(
        (resumed.max[0] - newest(harness.state())).abs() < 2e-3
            && (resumed.max[0] - resumed.min[0] - span).abs() < 1e-6,
        "it resumes at the newest sample and its span: {resumed:?}, newest {}",
        newest(harness.state())
    );
    for _ in 0..40 {
        arrive(&mut harness, 40);
    }
    let sliding = harness.state().seen.bounds.expect("bounds");
    assert!(
        (sliding.max[0] - resumed.max[0] - 1.6).abs() < 1e-6,
        "it slides again: {resumed:?} -> {sliding:?}"
    );
    no_errors(&harness, "resumed through forty appends");

    // The host's toggle.
    MonotonicPlot::set_following(&harness.ctx.clone(), id, false);
    harness.run_steps(2);
    assert_eq!(
        harness.state().seen.following,
        Some(false),
        "the host pauses"
    );
    let held = harness.state().seen.bounds.expect("bounds");
    for _ in 0..40 {
        arrive(&mut harness, 40);
    }
    assert_eq!(
        harness.state().seen.bounds,
        Some(held),
        "paused by the host"
    );
    MonotonicPlot::set_following(&harness.ctx.clone(), id, true);
    harness.run_steps(2);
    let back = harness.state().seen.bounds.expect("bounds");
    assert_eq!(
        harness.state().seen.following,
        Some(true),
        "the host resumes"
    );
    assert!(
        (back.max[0] - newest(harness.state())).abs() < 2e-3
            && (back.max[0] - back.min[0] - span).abs() < 1e-6,
        "at the newest sample and the same span: {back:?}"
    );
    for _ in 0..40 {
        arrive(&mut harness, 40);
    }
    no_errors(&harness, "resumed by the host through forty appends");

    // A double click resumes with the automatic bounds.
    let at = harness.state().seen.plot_rect.expect("plot rect").center();
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        at,
        at + egui::vec2(90.0, 2.0),
        6,
    );
    assert_eq!(harness.state().seen.following, Some(false));
    double_click(&mut harness, at);
    harness.run_steps(3);
    assert_eq!(
        harness.state().seen.following,
        Some(true),
        "a double click resumes"
    );
    let reset = harness.state().seen.bounds.expect("bounds");
    let state = harness.state();
    assert!(
        (reset.min[0] - state.start).abs() < 2e-3 && (reset.max[0] - newest(state)).abs() < 2e-3,
        "autoscaled to the host's window: {reset:?}, {}..{}",
        state.start,
        newest(state)
    );
    for _ in 0..40 {
        arrive(&mut harness, 40);
    }
    let last = harness.state().seen.bounds.expect("bounds");
    assert!(
        (last.max[0] - reset.max[0] - 1.6).abs() < 1e-6,
        "and slides: {reset:?} -> {last:?}"
    );
    no_errors(&harness, "after the double click");
}

/// A selected sample keeps its logical index when the window slides past
/// it, and the response says it is out of view, so a host can clear it;
/// the plot never clears it itself. An arrow key from an out-of-view
/// selection moves to the oldest sample the plot still keeps, which lies in
/// the margin left of the window, and further steps walk into view.
#[test]
fn a_live_plot_keeps_a_selection_that_slid_out_of_view() {
    let render_state = render_state();
    let mut state = live(400);
    state.window = vec![0.5; 400];
    state.interval = 1.0;
    let mut harness = harness(&render_state, (480.0, 320.0), 1.0, show_live, state);
    harness.run_steps(3);
    assert_eq!(
        harness.state().seen.selected_in_view,
        None,
        "nothing selected"
    );
    let image = harness.render().expect("render");
    let rect = harness.state().seen.rect.expect("rect");
    let x = rect.center().x as u32;
    let y = (rect.top() as u32..rect.bottom() as u32)
        .find(|&y| close(*image.get_pixel(x, y), RED, 60))
        .expect("the line crosses the middle");
    click(&mut harness, egui::pos2(x as f32, y as f32 + 0.5));
    let Some(DataIndex::Point { index, .. }) = harness.state().seen.selected.clone() else {
        panic!("a click selects a sample");
    };
    assert_eq!(harness.state().seen.selected_in_view, Some(true));

    // The window slides until the sample is left of it.
    let mut left_at = None;
    for k in 0..12 {
        let live = harness.state_mut();
        live.window.drain(..25);
        live.window.extend(std::iter::repeat_n(0.5, 25));
        live.start += 25.0;
        live.fresh = vec![0.5; 25];
        live.revision += 1;
        harness.step();
        let seen = &harness.state().seen;
        let shown = seen.bounds.expect("bounds");
        assert_eq!(
            seen.selected,
            Some(DataIndex::Point {
                series_id: "daq/ch0".into(),
                index
            }),
            "the selection keeps its index"
        );
        // The sample's x is its index: the interval is 1 and the first
        // full call started at 0.
        let inside = index as f64 >= shown.min[0];
        assert_eq!(
            seen.selected_in_view,
            Some(inside),
            "after {k} appends: {shown:?}"
        );
        if !inside && left_at.is_none() {
            left_at = Some(k);
        }
    }
    assert!(left_at.is_some(), "the sample slid out of the window");
    let shown = harness.state().seen.bounds.expect("bounds");

    // An arrow key from there: a kept sample newer than the selected one,
    // not yet in view.
    harness.key_press(egui::Key::ArrowRight);
    harness.run_steps(2);
    let Some(DataIndex::Point { index: stepped, .. }) = harness.state().seen.selected.clone()
    else {
        panic!("the step keeps a sample selected");
    };
    assert!(
        stepped > index && (stepped as f64) < shown.min[0],
        "the step lands on a kept sample left of the window: {index} -> {stepped}, {shown:?}"
    );
    assert_eq!(harness.state().seen.selected_in_view, Some(false));
    // Further steps walk one sample at a time into the window.
    let mut presses = 0;
    while harness.state().seen.selected_in_view != Some(true) && presses < 120 {
        harness.key_press(egui::Key::ArrowRight);
        harness.run_steps(2);
        presses += 1;
    }
    let Some(DataIndex::Point { index: reached, .. }) = harness.state().seen.selected.clone()
    else {
        panic!("the steps keep a sample selected");
    };
    assert_eq!(
        harness.state().seen.selected_in_view,
        Some(true),
        "{presses} steps"
    );
    assert_eq!(reached, stepped + presses, "one sample a step");
    no_errors(&harness, "stepping from an out-of-view selection");
}

/// A live plot's appends ask for no fit: the first data is fitted once,
/// and sixty sliding appends, then sixty paused ones, add none.
#[test]
fn a_live_plot_appends_without_a_fit() {
    let render_state = render_state();
    let mut harness = harness(&render_state, (480.0, 320.0), 1.0, show_live, live(4000));
    harness.run_steps(3);
    let id = harness.state().seen.id.expect("id");
    let stats = |harness: &Harness<'_, Live>| {
        FiggyContext::get(&harness.ctx)
            .expect("installed")
            .plot_stats(id)
            .expect("state")
            .expect("a shown plot")
    };
    let fits = |harness: &Harness<'_, Live>| stats(harness).fits;
    assert_eq!(fits(&harness), 1, "one fit on the first data");
    let reductions = stats(&harness).full_reductions;
    for _ in 0..60 {
        arrive(&mut harness, 40);
    }
    assert_eq!(fits(&harness), 1, "sliding appends fit nothing");
    // Each full call reduces the whole visible range from the source: a
    // following plot's appends must make none (they cost a frame's worth
    // of the visible samples each when the follow rewrote the bounds).
    assert_eq!(
        stats(&harness).full_reductions,
        reductions,
        "sliding appends reduce nothing again"
    );
    MonotonicPlot::set_following(&harness.ctx.clone(), id, false);
    harness.run_steps(2);
    for _ in 0..60 {
        arrive(&mut harness, 40);
    }
    assert_eq!(fits(&harness), 1, "paused appends fit nothing");
    no_errors(&harness, "appending");
}

#[test]
fn a_live_plot_area_resizes_with_the_sources() {
    let render_state = render_state();
    let mut state = live(400);
    state.window = vec![0.2; 400];
    let mut harness = harness(
        &render_state,
        (480.0, 320.0),
        1.0,
        |ui, live: &mut Live| {
            let channels = [live.window.as_slice()];
            let source = MonotonicSlices::new(live.start, live.interval, &channels);
            let response = MonotonicPlot::new("edit")
                .allow_plot_area_edit(true)
                .default_y_bounds(0.0, 1.0)
                .show(ui, |plot_ui| {
                    plot_ui.group(
                        MonotonicGroup::new("daq", &source)
                            .line(MonotonicLine::new("c").color(RED)),
                    );
                });
            live.seen.record(&response);
        },
        state,
    );
    harness.run_steps(3);
    let plot = harness.state().seen.plot_rect.expect("plot rect");
    // A click on the empty plot (the line runs low) selects it; its right
    // edge handle resizes it, and the release applies the resize with the
    // source the plot was shown with.
    click(&mut harness, egui::pos2(plot.center().x, plot.top() + 20.0));
    let edge = egui::pos2(plot.right(), plot.center().y);
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        edge,
        edge + egui::vec2(-80.0, 0.0),
        4,
    );
    let after = harness.state().seen.plot_rect.expect("plot rect");
    let (right, right_after) = (plot.right(), after.right());
    let image = harness.render().expect("render");
    assert!(count_color(&image, RED, 60) > 100, "the line still draws");
    assert!(
        right - right_after > 40.0,
        "the plot narrowed: {right} -> {right_after} ({:?})",
        harness.state().seen.errors
    );
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
}

#[test]
fn a_live_plot_exports_with_its_sources() {
    let render_state = render_state();
    let mut harness = harness(&render_state, (300.0, 200.0), 1.0, show_live, live(2000));
    harness.run_steps(3);
    let id = harness.state().seen.id.expect("id");
    let ctx = harness.ctx.clone();
    let live = harness.state();
    let channels = [live.window.as_slice()];
    let source = MonotonicSlices::new(live.start, live.interval, &channels);
    let groups = [MonotonicGroup::new("daq", &source)];
    let one = MonotonicPlot::export_png(&ctx, id, ExportScale::X1, &groups).expect("1x");
    let two = MonotonicPlot::export_png(&ctx, id, ExportScale::X2, &groups).expect("2x");
    let (w1, _) = png_size(&one);
    let (w2, _) = png_size(&two);
    assert!(w2.abs_diff(2 * w1) <= 2, "{w1} -> {w2}");
}

#[test]
fn histogram_and_error_bars_draw() {
    struct Binned {
        edges: Vec<f64>,
        counts: Vec<f64>,
        xs: Vec<f64>,
        ys: Vec<f64>,
        errors: Vec<f64>,
        failures: Vec<String>,
    }
    let render_state = render_state();
    let binned = Binned {
        edges: (0..=10).map(f64::from).collect(),
        counts: vec![1.0, 3.0, 6.0, 9.0, 12.0, 11.0, 8.0, 5.0, 2.0, 1.0],
        xs: (0..10).map(|i| f64::from(i) + 0.5).collect(),
        ys: vec![1.0, 3.0, 6.0, 9.0, 12.0, 11.0, 8.0, 5.0, 2.0, 1.0],
        errors: vec![0.8; 10],
        failures: Vec::new(),
    };
    let mut harness = harness(
        &render_state,
        (480.0, 320.0),
        1.0,
        |ui, b: &mut Binned| {
            let response = Plot::new("binned").show(ui, |plot_ui| {
                plot_ui.histogram(
                    egui_figure::Histogram::new("counts", b.edges.as_slice(), b.counts.as_slice())
                        .color(RED),
                );
                plot_ui.points(
                    Points::new("measured", b.xs.as_slice(), b.ys.as_slice())
                        .color(BLUE)
                        .y_errors(b.errors.as_slice()),
                );
            });
            if let Some(error) = response.error {
                b.failures.push(error.to_string());
            }
        },
        binned,
    );
    harness.run_steps(3);
    let image = harness.render().expect("render");
    assert!(
        harness.state().failures.is_empty(),
        "{:?}",
        harness.state().failures
    );
    assert!(count_color(&image, RED, 60) > 5000, "the bins draw");
    assert!(
        count_color(&image, BLUE, 60) > 100,
        "the points and error bars draw"
    );
}

// ---- annotations ----

struct Marked {
    data: Data,
    /// Unlocks the typesetting (`edit_decorations`).
    edit: bool,
    /// A Visuals style, dark or light; `None` leaves the plot unstyled.
    dark: Option<bool>,
    note_at: [f64; 2],
    origins: Vec<[f64; 2]>,
    tips: Vec<[f64; 2]>,
}

fn show_marked(ui: &mut egui::Ui, marked: &mut Marked) {
    let data = &marked.data;
    let mut plot = Plot::new("marked")
        .include_y(-1.5)
        .include_y(1.5)
        .edit_decorations(marked.edit);
    if let Some(dark) = marked.dark {
        let visuals = if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        plot = plot.style(FiggyStyle::from_visuals(&visuals));
    }
    let response = plot.show(ui, |plot_ui| {
        plot_ui.line(Line::new("signal", data.xs.as_slice(), data.ys.as_slice()));
        plot_ui.span(Span::new("window", 30.0..=36.0).fill(BLUE));
        plot_ui.hline(HLine::new("limit", 1.2).color(RED).width(2.0));
        plot_ui.vline(
            VLine::new("event", 10.0)
                .color(RED)
                .style(LineStyle::Dashed),
        );
        plot_ui.text(Text::new("label", [40.0, -1.0], "valley"));
        plot_ui.arrows(Arrows::new(
            "pointers",
            marked.origins.as_slice(),
            marked.tips.as_slice(),
        ));
        plot_ui.note(
            Note::new("note", marked.note_at, "A boxed note")
                .fill(GREEN)
                .font_size(16.0),
        );
    });
    marked.data.seen.record(&response);
}

/// The screen position of the data point `at` in the plot.
fn to_screen(seen: &Seen, [x, y]: [f64; 2]) -> egui::Pos2 {
    let rect = seen.plot_rect.expect("plot rect");
    let bounds = seen.bounds.expect("bounds");
    let fx = (x - bounds.min[0]) / (bounds.max[0] - bounds.min[0]);
    let fy = (y - bounds.min[1]) / (bounds.max[1] - bounds.min[1]);
    egui::pos2(
        rect.left() + fx as f32 * rect.width(),
        rect.bottom() - fy as f32 * rect.height(),
    )
}

#[test]
fn annotations_draw_select_drag_and_export() {
    let render_state = render_state();
    let mut harness = harness(
        &render_state,
        (640.0, 400.0),
        1.0,
        show_marked,
        Marked {
            data: sine(50),
            edit: true,
            dark: None,
            note_at: [3.0, -0.6],
            origins: vec![[20.0, -1.2], [22.0, -1.2]],
            tips: vec![[24.0, -0.4], [26.0, -0.4]],
        },
    );
    harness.run_steps(3);
    let image = harness.render().expect("render");
    assert!(
        harness.state().data.seen.errors.is_empty(),
        "{:?}",
        harness.state().data.seen.errors
    );
    // The span, the reference lines and the note's box draw.
    assert!(count_color(&image, BLUE, 40) > 2000, "the span draws");
    let limit = to_screen(&harness.state().data.seen, [25.0, 1.2]).y.round() as u32;
    let crosses = (limit - 3..=limit + 3)
        .any(|y| color_runs(&image, y, RED).iter().any(|(a, b)| b - a > 200));
    assert!(crosses, "the horizontal line crosses the plot");
    let note_ink = count_color(&image, GREEN, 40);
    assert!(note_ink > 300, "the note's box draws: {note_ink}");

    // A click on the note selects it; a drag moves it.
    let corner = to_screen(&harness.state().data.seen, harness.state().note_at);
    let inside = corner + egui::vec2(30.0, 10.0);
    click(&mut harness, inside);
    assert_eq!(
        harness.state().data.seen.selected_annotation.as_deref(),
        Some("note")
    );
    let shift = egui::vec2(160.0, -120.0);
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        inside,
        inside + shift,
        6,
    );
    harness.run_steps(2);
    let moved = harness.render().expect("render");
    // The note's fill around `at` (its text and the pointer cover some).
    let green_at = |image: &image::RgbaImage, at: egui::Pos2| {
        let (x, y) = (at.x as i64, at.y as i64);
        let fill = (x - 20..x + 20)
            .flat_map(|px| (y - 6..y + 6).map(move |py| (px, py)))
            .filter(|&(px, py)| {
                px >= 0
                    && py >= 0
                    && (px as u32) < image.width()
                    && (py as u32) < image.height()
                    && close(*image.get_pixel(px as u32, py as u32), GREEN, 40)
            })
            .count();
        fill > 120
    };
    assert!(!green_at(&moved, inside), "the note left its place");
    assert!(
        green_at(&moved, inside + shift),
        "the note is where it was dragged"
    );
    // The drag stays while the host keeps its annotations.
    harness.run_steps(3);
    let kept = harness.render().expect("render");
    assert!(green_at(&kept, inside + shift), "the drag stays");

    // A click elsewhere clears the selection.
    let empty = to_screen(&harness.state().data.seen, [45.0, 1.4]);
    click(&mut harness, empty);
    assert_eq!(harness.state().data.seen.selected_annotation, None);

    // The annotations export at 1x and 2x.
    let id = harness.state().data.seen.id.expect("id");
    let ctx = harness.ctx.clone();
    let one = egui_figure::export_png(&ctx, id, ExportScale::X1).expect("1x");
    let two = egui_figure::export_png(&ctx, id, ExportScale::X2).expect("2x");
    let (w1, h1) = png_size(&one);
    assert_eq!(png_size(&two), (w1 * 2, h1 * 2));

    // The host moving its note rewrites the layer: the note is at the
    // host's position again.
    harness.state_mut().note_at = [3.0, 0.6];
    harness.run_steps(3);
    let rewritten = harness.render().expect("render");
    let corner = to_screen(&harness.state().data.seen, [3.0, 0.6]);
    assert!(green_at(&rewritten, corner + egui::vec2(30.0, 10.0)));
    assert!(!green_at(&rewritten, inside + shift));
    assert!(
        harness.state().data.seen.errors.is_empty(),
        "{:?}",
        harness.state().data.seen.errors
    );
}

#[test]
fn an_arrow_selects_by_its_index() {
    let render_state = render_state();
    let mut harness = harness(
        &render_state,
        (640.0, 400.0),
        1.0,
        show_marked,
        Marked {
            data: sine(50),
            edit: true,
            dark: None,
            note_at: [3.0, -0.6],
            origins: vec![[20.0, -1.2], [30.0, -1.2]],
            tips: vec![[20.0, 0.8], [30.0, 0.8]],
        },
    );
    harness.run_steps(3);
    let mid = to_screen(&harness.state().data.seen, [30.0, -0.2]);
    click(&mut harness, mid);
    assert_eq!(
        harness.state().data.seen.selected_annotation.as_deref(),
        Some("pointers#1")
    );
}

// ---- box plots, candles and bands ----

struct Summaries {
    low: Vec<f64>,
    q1: Vec<f64>,
    median: Vec<f64>,
    q3: Vec<f64>,
    high: Vec<f64>,
    revision: u64,
    seen: Seen,
}

fn summaries(n: usize) -> Summaries {
    let base = |i: usize| 2.0 + (i % 7) as f64;
    Summaries {
        low: (0..n).map(|i| base(i) - 2.0).collect(),
        q1: (0..n).map(|i| base(i) - 1.0).collect(),
        median: (0..n).map(base).collect(),
        q3: (0..n).map(|i| base(i) + 1.0).collect(),
        high: (0..n).map(|i| base(i) + 2.5).collect(),
        revision: 0,
        seen: Seen::default(),
    }
}

fn show_boxes(ui: &mut egui::Ui, s: &mut Summaries) {
    let response = Plot::new("boxes").show(ui, |plot_ui| {
        plot_ui.box_plot(
            BoxPlot::new(
                "groups",
                s.low.as_slice(),
                s.q1.as_slice(),
                s.median.as_slice(),
                s.q3.as_slice(),
                s.high.as_slice(),
            )
            .color(BLUE)
            .revision(s.revision),
        );
    });
    s.seen.record(&response);
}

#[test]
fn box_plots_draw_pick_and_reupload() {
    let render_state = render_state();
    let mut harness = harness(&render_state, (560.0, 360.0), 1.0, show_boxes, summaries(5));
    harness.run_steps(3);
    let image = harness.render().expect("render");
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
    assert!(count_color(&image, BLUE, 70) > 1500, "the boxes draw");
    // A click on box 3's body selects its category row.
    let at = to_screen(
        &harness.state().seen,
        [3.0, harness.state().median[3] + 0.5],
    );
    click(&mut harness, at);
    match &harness.state().seen.selected {
        Some(DataIndex::Bin { index, .. }) => assert_eq!(*index, 3),
        other => panic!("box 3 selected, got {other:?}"),
    }
    // The arrow keys step through the boxes.
    harness.key_press(egui::Key::ArrowRight);
    harness.run_steps(2);
    match &harness.state().seen.selected {
        Some(DataIndex::Bin { index, .. }) => assert_eq!(*index, 4),
        other => panic!("box 4 selected, got {other:?}"),
    }
    // New summaries under a new revision re-upload and redraw.
    {
        let s = harness.state_mut();
        for v in s.median.iter_mut() {
            *v += 3.0;
        }
        for v in
            s.q1.iter_mut()
                .chain(s.q3.iter_mut())
                .chain(s.low.iter_mut())
                .chain(s.high.iter_mut())
        {
            *v += 3.0;
        }
        s.revision += 1;
    }
    harness.run_steps(3);
    let moved = harness.render().expect("render");
    assert_ne!(image.as_raw(), moved.as_raw(), "the boxes moved");
    assert!(harness.state().seen.errors.is_empty());
}

/// Rule 10: box plots of many categories draw.
#[test]
fn many_boxes_draw() {
    let render_state = render_state();
    let mut harness = harness(
        &render_state,
        (900.0, 360.0),
        1.0,
        show_boxes,
        summaries(3000),
    );
    harness.run_steps(3);
    harness.render().expect("render");
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
}

struct Market {
    t: Vec<f64>,
    open: Vec<f64>,
    high: Vec<f64>,
    low: Vec<f64>,
    close: Vec<f64>,
    lower: Vec<f64>,
    upper: Vec<f64>,
    seen: Seen,
}

fn market(n: usize) -> Market {
    let mut m = Market {
        t: Vec::new(),
        open: Vec::new(),
        high: Vec::new(),
        low: Vec::new(),
        close: Vec::new(),
        lower: Vec::new(),
        upper: Vec::new(),
        seen: Seen::default(),
    };
    for i in 0..n {
        let base = 10.0 + 3.0 * (i as f64 * 0.4).sin();
        let up = i % 2 == 0;
        let (o, c) = if up {
            (base - 1.0, base + 1.0)
        } else {
            (base + 1.0, base - 1.0)
        };
        m.t.push(i as f64);
        m.open.push(o);
        m.close.push(c);
        m.low.push(base - 2.0);
        m.high.push(base + 2.0);
        m.lower.push(base - 4.0);
        m.upper.push(base + 4.0);
    }
    m
}

fn show_market(ui: &mut egui::Ui, m: &mut Market) {
    let response = Plot::new("market")
        .legend(Legend::default())
        .show(ui, |plot_ui| {
            plot_ui.band(
                Band::new(
                    "range",
                    m.t.as_slice(),
                    m.lower.as_slice(),
                    m.upper.as_slice(),
                )
                .color(BLUE),
            );
            plot_ui.candles(
                Candles::new(
                    "price",
                    m.t.as_slice(),
                    m.open.as_slice(),
                    m.high.as_slice(),
                    m.low.as_slice(),
                    m.close.as_slice(),
                )
                .up_color(GREEN)
                .down_color(RED),
            );
        });
    m.seen.record(&response);
}

/// A growing candle series (#591, #598 in the demo): the plot's automatic
/// bounds grow to new highs (`AutoFit::Grow`), a user's zoom makes them the
/// user's and stops the fit, and a double click follows the data again.
#[derive(Default)]
struct Ticker {
    t: Vec<f64>,
    open: Vec<f64>,
    high: Vec<f64>,
    low: Vec<f64>,
    close: Vec<f64>,
    seen: Seen,
}

impl Ticker {
    /// `n` more candles, each a step above the last.
    fn grow(&mut self, n: usize) {
        for _ in 0..n {
            let i = self.t.len() as f64;
            let price = 100.0 + 0.5 * i;
            self.t.push(i);
            self.open.push(price);
            self.close.push(price + 0.4);
            self.low.push(price - 0.3);
            self.high.push(price + 0.8);
        }
    }

    fn highest(&self) -> f64 {
        self.high.iter().copied().fold(f64::NEG_INFINITY, f64::max)
    }
}

fn show_ticker(ui: &mut egui::Ui, m: &mut Ticker) {
    let response = Plot::new("ticker").show(ui, |plot_ui| {
        plot_ui.candles(Candles::new(
            "price",
            m.t.as_slice(),
            m.open.as_slice(),
            m.high.as_slice(),
            m.low.as_slice(),
            m.close.as_slice(),
        ));
    });
    m.seen.record(&response);
}

#[test]
fn a_growing_candle_plot_fits_new_highs_until_the_user_zooms() {
    let render_state = render_state();
    let mut ticker = Ticker::default();
    ticker.grow(100);
    let mut harness = harness(&render_state, (640.0, 400.0), 1.0, show_ticker, ticker);
    harness.run_steps(3);
    let top = |harness: &Harness<'_, Ticker>| harness.state().seen.bounds.expect("bounds").max[1];
    assert!(top(&harness) >= harness.state().highest(), "the first fit");

    // New highs: the automatic bounds grow to them.
    harness.state_mut().grow(60);
    harness.run_steps(3);
    assert!(
        top(&harness) >= harness.state().highest(),
        "the bounds grow to the new highs: top {} below {}",
        top(&harness),
        harness.state().highest()
    );

    // A zoom makes the bounds the user's: new highs are not fitted.
    let plot = harness.state().seen.plot_rect.expect("plot rect");
    harness.hover_at(plot.center());
    harness.step();
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 60.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::COMMAND,
    });
    harness.run_steps(30);
    let zoomed = harness.state().seen.bounds.expect("bounds");
    harness.state_mut().grow(60);
    harness.run_steps(3);
    assert_eq!(
        harness.state().seen.bounds.expect("bounds"),
        zoomed,
        "the user's bounds stay"
    );
    assert!(top(&harness) < harness.state().highest());

    // A double click follows the data again.
    harness.run_steps(30);
    double_click(&mut harness, plot.center());
    harness.run_steps(3);
    assert!(
        top(&harness) >= harness.state().highest(),
        "a double click fits the new highs"
    );
}

#[test]
fn candles_and_bands_draw_pick_and_hide() {
    let render_state = render_state();
    let mut harness = harness(&render_state, (640.0, 400.0), 1.0, show_market, market(20));
    harness.run_steps(3);
    let image = harness.render().expect("render");
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
    assert!(count_color(&image, GREEN, 50) > 300, "rising candles draw");
    assert!(count_color(&image, RED, 50) > 300, "falling candles draw");
    // The band's fill: the blue at a quarter alpha over the background.
    let band_px = to_screen(&harness.state().seen, [5.0, harness.state().upper[5] - 0.5]);
    let fill = image.get_pixel(band_px.x as u32, band_px.y as u32).0;
    assert!(fill[2] > fill[0] + 20, "the band fills: {fill:?}");
    // A click on candle 4's body selects its row.
    let m = harness.state();
    let at = to_screen(&m.seen, [4.0, 0.5 * (m.open[4] + m.close[4])]);
    click(&mut harness, at);
    match &harness.state().seen.selected {
        Some(DataIndex::Bin { index, .. }) => assert_eq!(*index, 4),
        other => panic!("candle 4 selected, got {other:?}"),
    }
    // Hiding the band from the legend hides both of its edges and its fill.
    let rect = harness.state().seen.rect.expect("rect");
    let before = harness.render().expect("render");
    let entry = (0..rect.height() as u32 / 2)
        .flat_map(|y| (rect.width() as u32 / 2..rect.width() as u32).map(move |x| (x, y)))
        .find(|&(x, y)| close(*before.get_pixel(x, y), BLUE, 40))
        .map(|(x, y)| egui::pos2(x as f32, y as f32));
    // The band's legend swatch is its first blue pixel in the legend corner.
    let swatch = entry.expect("legend swatch");
    click(&mut harness, swatch);
    harness.run_steps(2);
    let hidden = harness.render().expect("render");
    // Hiding refits the plot to what is shown: the band's place is read
    // again in the new bounds.
    let band_px = to_screen(&harness.state().seen, [5.0, harness.state().upper[5] - 0.5]);
    let fill = hidden.get_pixel(band_px.x as u32, band_px.y as u32).0;
    assert!(fill[2] <= fill[0] + 20, "the band is hidden: {fill:?}");
    assert!(harness.state().seen.errors.is_empty());
}

/// Whether the note's green fill covers the area around `at`.
fn note_at(image: &image::RgbaImage, at: egui::Pos2) -> bool {
    let (x, y) = (at.x as i64, at.y as i64);
    let fill = (x - 20..x + 20)
        .flat_map(|px| (y - 6..y + 6).map(move |py| (px, py)))
        .filter(|&(px, py)| {
            px >= 0
                && py >= 0
                && (px as u32) < image.width()
                && (py as u32) < image.height()
                && close(*image.get_pixel(px as u32, py as u32), GREEN, 40)
        })
        .count();
    fill > 120
}

#[test]
fn a_restyle_keeps_a_dragged_annotation() {
    let render_state = render_state();
    let mut harness = harness(
        &render_state,
        (640.0, 400.0),
        1.0,
        show_marked,
        Marked {
            data: sine(50),
            edit: true,
            dark: Some(true),
            note_at: [3.0, -0.6],
            origins: vec![[20.0, -1.2]],
            tips: vec![[24.0, -0.4]],
        },
    );
    harness.run_steps(3);
    let corner = to_screen(&harness.state().data.seen, harness.state().note_at);
    let inside = corner + egui::vec2(30.0, 10.0);
    click(&mut harness, inside);
    let shift = egui::vec2(160.0, -120.0);
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        inside,
        inside + shift,
        6,
    );
    harness.run_steps(2);
    let dark = harness.render().expect("render");
    assert!(note_at(&dark, inside + shift), "the note was dragged");

    // The theme switch restyles the plot and its annotations' ink; the
    // note stays where the user left it.
    harness.state_mut().dark = Some(false);
    harness.run_steps(3);
    let light = harness.render().expect("render");
    assert_ne!(dark.as_raw(), light.as_raw(), "the plot restyled");
    assert!(note_at(&light, inside + shift), "the note kept its place");
    assert!(!note_at(&light, inside), "the note did not jump back");
    assert!(
        harness.state().data.seen.errors.is_empty(),
        "{:?}",
        harness.state().data.seen.errors
    );
}

// ---- polar plots and radar charts ----

struct Polar {
    theta: Vec<f64>,
    r: Vec<f64>,
    ptheta: Vec<f64>,
    pr: Vec<f64>,
    /// Unlocks the typesetting (`edit_decorations`).
    edit: bool,
    seen: Seen,
}

fn polar_data() -> Polar {
    let theta: Vec<f64> = (0..=360).map(f64::from).collect();
    let r = theta
        .iter()
        .map(|t| 2.0 + (3.0 * t.to_radians()).cos())
        .collect();
    let ptheta: Vec<f64> = (0..12).map(|i| f64::from(i) * 30.0).collect();
    let pr = ptheta.iter().map(|_| 2.0).collect();
    Polar {
        theta,
        r,
        ptheta,
        pr,
        edit: false,
        seen: Seen::default(),
    }
}

fn show_polar(ui: &mut egui::Ui, p: &mut Polar) {
    let response = PolarPlot::new("polar")
        .legend(Legend::default())
        .title("Polar")
        .edit_decorations(p.edit)
        .show(ui, |plot_ui| {
            plot_ui.line(
                Line::new("rose", p.theta.as_slice(), p.r.as_slice())
                    .color(RED)
                    .width(2.0),
            );
            plot_ui.points(
                Points::new("ring", p.ptheta.as_slice(), p.pr.as_slice())
                    .color(BLUE)
                    .radius(5.0),
            );
            plot_ui.note(Note::new("unit", [0.02, 0.02], "unit: m").fill(GREEN));
        });
    p.seen.record(&response);
}

#[test]
fn a_polar_plot_draws_picks_zooms_and_exports() {
    let render_state = render_state();
    let mut harness = harness(&render_state, (560.0, 480.0), 1.0, show_polar, polar_data());
    harness.run_steps(3);
    let image = harness.render().expect("render");
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
    assert!(count_color(&image, RED, 60) > 400, "the line draws");
    assert!(count_color(&image, BLUE, 60) > 200, "the points draw");
    assert!(
        count_color(&image, GREEN, 40) > 200,
        "the ratio-anchored note draws"
    );
    let bounds = harness.state().seen.bounds.expect("bounds");
    assert_eq!(bounds.x(), [0.0, 360.0], "the angle axis shows one turn");
    assert!(bounds.min[1] <= 0.0, "the radius starts at 0: {bounds:?}");

    // The point at angle 0 (radius 2) sits right of the centre.
    let plot = harness.state().seen.plot_rect.expect("plot rect");
    let center = plot.center();
    let radius_px = plot.width().min(plot.height()) / 2.0;
    // Find the blue marker along the 0° spoke.
    let image = harness.render().expect("render");
    let x = (0..radius_px as i32 + 10)
        .map(|d| center.x + d as f32)
        .find(|&x| close(*image.get_pixel(x as u32, center.y as u32), BLUE, 60))
        .expect("the marker at angle 0");
    let at = egui::pos2(x + 4.0, center.y);
    harness.hover_at(at);
    harness.run_steps(4);
    match &harness.state().seen.hovered {
        Some(DataIndex::Point { index, .. }) => assert_eq!(*index, 0),
        other => panic!("point 0 hovered, got {other:?}"),
    }
    click(&mut harness, at);
    match &harness.state().seen.selected {
        Some(DataIndex::Point { index, .. }) => assert_eq!(*index, 0),
        other => panic!("point 0 selected, got {other:?}"),
    }
    harness.key_press(egui::Key::ArrowRight);
    harness.run_steps(2);
    match &harness.state().seen.selected {
        Some(DataIndex::Point { index, .. }) => assert_eq!(*index, 1),
        other => panic!("point 1 selected, got {other:?}"),
    }

    // A zoom acts on the radius only; a double click resets it.
    harness.hover_at(center + egui::vec2(10.0, 10.0));
    harness.step();
    harness.event(egui::Event::Zoom(2.0));
    harness.run_steps(3);
    let zoomed = harness.state().seen.bounds.expect("bounds");
    assert_eq!(zoomed.x(), [0.0, 360.0], "the angle axis does not move");
    assert!(
        zoomed.max[1] < bounds.max[1],
        "the radius zoomed in: {zoomed:?} from {bounds:?}"
    );
    // Half a second on, so the earlier click does not make a triple click.
    harness.run_steps(30);
    double_click(&mut harness, plot.left_bottom() + egui::vec2(8.0, -8.0));
    harness.run_steps(3);
    assert_eq!(
        harness.state().seen.bounds,
        Some(bounds),
        "a double click resets"
    );

    // PNG export at 1x and 2x.
    let id = harness.state().seen.id.expect("id");
    let ctx = harness.ctx.clone();
    let one = egui_figure::export_png(&ctx, id, ExportScale::X1).expect("1x");
    let two = egui_figure::export_png(&ctx, id, ExportScale::X2).expect("2x");
    let (w1, h1) = png_size(&one);
    assert_eq!(png_size(&two), (w1 * 2, h1 * 2));
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
}

#[test]
fn a_polar_plot_hides_items_and_drags_its_note() {
    let render_state = render_state();
    let unlocked = Polar {
        edit: true,
        ..polar_data()
    };
    let mut harness = harness(&render_state, (560.0, 480.0), 1.0, show_polar, unlocked);
    harness.run_steps(3);
    let before = harness.render().expect("render");
    // The legend's "ring" row hides the points.
    let rect = harness.state().seen.rect.expect("rect");
    let swatch = (0..rect.height() as u32 / 3)
        .flat_map(|y| (rect.width() as u32 * 2 / 3..rect.width() as u32).map(move |x| (x, y)))
        .find(|&(x, y)| close(*before.get_pixel(x, y), BLUE, 40))
        .map(|(x, y)| egui::pos2(x as f32, y as f32))
        .expect("the ring's legend swatch");
    click(&mut harness, swatch);
    harness.run_steps(2);
    let hidden = harness.render().expect("render");
    assert!(
        count_color(&hidden, BLUE, 60) < count_color(&before, BLUE, 60) / 4,
        "the points are hidden"
    );
    click(&mut harness, swatch);
    harness.run_steps(2);
    let shown = harness.render().expect("render");
    assert!(count_color(&shown, BLUE, 60) > 200, "the points are back");

    // The note, at a fraction of the plot area, selects and drags.
    let plot = harness.state().seen.plot_rect.expect("plot rect");
    let note = plot.min + egui::vec2(0.02 * plot.width() + 20.0, 0.02 * plot.height() + 8.0);
    click(&mut harness, note);
    assert_eq!(
        harness.state().seen.selected_annotation.as_deref(),
        Some("unit")
    );
    let shift = egui::vec2(60.0, 300.0);
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        note,
        note + shift,
        6,
    );
    harness.run_steps(2);
    let moved = harness.render().expect("render");
    assert!(note_at(&moved, note + shift), "the note moved");
    assert!(!note_at(&moved, note), "the note left its place");
}

/// The radius label ray turns when dragged.
#[test]
fn a_polar_plot_turns_its_radius_labels() {
    let render_state = render_state();
    let unlocked = Polar {
        edit: true,
        ..polar_data()
    };
    let mut harness = harness(&render_state, (560.0, 480.0), 1.0, show_polar, unlocked);
    harness.run_steps(3);
    let before = harness.render().expect("render");
    let plot = harness.state().seen.plot_rect.expect("plot rect");
    let center = plot.center();
    let radius_px = plot.width().min(plot.height()) / 2.0;
    // The radius labels' ink: the darkest pixels near the upward spoke,
    // above the centre.
    let at = (0..(radius_px as i32 * 3 / 4))
        .flat_map(|d| (-12..=12).map(move |dx| (center.x as i32 + dx, center.y as i32 - 20 - d)))
        .min_by_key(|&(x, y)| {
            let p = before.get_pixel(x as u32, y as u32).0;
            u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2])
        })
        .map(|(x, y)| egui::pos2(x as f32, y as f32))
        .expect("radius label ink");
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        at,
        egui::pos2(center.x + radius_px * 0.5, center.y + radius_px * 0.4),
        8,
    );
    harness.run_steps(2);
    let after = harness.render().expect("render");
    assert_ne!(before.as_raw(), after.as_raw(), "the ray turned");
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
}

struct Radar {
    a: Vec<f64>,
    b: Vec<f64>,
    seen: Seen,
}

fn show_radar(ui: &mut egui::Ui, radar: &mut Radar) {
    let labels: Vec<String> = radar.a.iter().map(|v| format!("{v:.0}")).collect();
    let response = RadarChart::new("radar")
        .categories(["Speed", "Power", "Range", "Cost", "Comfort", "Safety"])
        .range(0.0..=10.0)
        .legend(Legend::default())
        .show(ui, |r| {
            r.polygon(
                RadarPolygon::new("A", radar.a.as_slice())
                    .color(RED)
                    .value_labels(&labels, false),
            );
            r.polygon(
                RadarPolygon::new("B", radar.b.as_slice())
                    .color(BLUE)
                    .fill(false),
            );
        });
    radar.seen.record(&response);
}

#[test]
fn a_radar_chart_draws_picks_steps_and_exports() {
    let render_state = render_state();
    let mut harness = harness(
        &render_state,
        (560.0, 480.0),
        1.0,
        show_radar,
        Radar {
            a: vec![8.0, 6.0, 7.0, 4.0, 9.0, 5.0],
            b: vec![5.0, 9.0, 4.0, 8.0, 3.0, 7.0],
            seen: Seen::default(),
        },
    );
    harness.run_steps(3);
    let image = harness.render().expect("render");
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
    assert!(count_color(&image, RED, 70) > 300, "polygon A draws");
    assert!(count_color(&image, BLUE, 70) > 200, "polygon B draws");
    let bounds = harness.state().seen.bounds.expect("bounds");
    assert_eq!(bounds.y(), [0.0, 10.0], "the fixed radius range");

    // Category 1 (Power) points 60° clockwise from up: polygon B's vertex
    // there is at radius 9 of 10 (A's, at 6, carries a value label).
    let plot = harness.state().seen.plot_rect.expect("plot rect");
    let center = plot.center();
    // B's Power vertex is its rightmost ink above the centre.
    // (The legend, in the top-right corner, is left out.)
    let right = (plot.right() - 0.18 * plot.width()) as u32;
    let vertex = (0..center.y as u32)
        .flat_map(|y| (0..right).map(move |x| (x, y)))
        .filter(|&(x, y)| close(*image.get_pixel(x, y), BLUE, 60))
        .max_by_key(|&(x, _)| x)
        .map(|(x, y)| egui::pos2(x as f32 - 2.0, y as f32))
        .expect("B's Power vertex");
    harness.hover_at(vertex);
    harness.run_steps(4);
    match &harness.state().seen.hovered {
        Some(DataIndex::Point { index, .. }) => assert_eq!(*index, 1),
        other => panic!("B's vertex 1 hovered, got {other:?}"),
    }
    click(&mut harness, vertex);
    match &harness.state().seen.selected {
        Some(DataIndex::Point { series_id, index }) => {
            assert_eq!(*index, 1);
            assert_eq!(series_id, "item1");
        }
        other => panic!("B's vertex 1 selected, got {other:?}"),
    }
    // The arrow keys step along the categories and across the polygons.
    harness.key_press(egui::Key::ArrowRight);
    harness.run_steps(2);
    match &harness.state().seen.selected {
        Some(DataIndex::Point { index, .. }) => assert_eq!(*index, 2),
        other => panic!("vertex 2 selected, got {other:?}"),
    }
    harness.key_press(egui::Key::ArrowUp);
    harness.run_steps(2);
    let across = harness.state().seen.selected.clone();
    assert!(
        matches!(&across, Some(DataIndex::Point { series_id, .. }) if series_id == "item0"),
        "the step crossed to polygon A: {across:?}"
    );
    // A's value label at Power drags: it sits by A's vertex, on the
    // spoke between the centre and B's vertex.
    let label = center + (vertex - center) * (6.0 / 9.0);
    harness.key_press(egui::Key::Escape);
    harness.run_steps(30);
    let before = harness.render().expect("render");
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        label,
        label + egui::vec2(40.0, 30.0),
        5,
    );
    harness.run_steps(2);
    let after = harness.render().expect("render");
    assert_ne!(before.as_raw(), after.as_raw(), "the value label moved");
    // PNG export at 1x and 2x.
    let id = harness.state().seen.id.expect("id");
    let ctx = harness.ctx.clone();
    let one = egui_figure::export_png(&ctx, id, ExportScale::X1).expect("1x");
    let two = egui_figure::export_png(&ctx, id, ExportScale::X2).expect("2x");
    let (w1, h1) = png_size(&one);
    assert_eq!(png_size(&two), (w1 * 2, h1 * 2));
    assert!(harness.state().seen.errors.is_empty());
}

// ---- pie charts ----

struct Pie {
    sunburst: bool,
    /// Unlocks the typesetting (`edit_decorations`).
    edit: bool,
    dark: bool,
    seen: Seen,
}

fn show_pie(ui: &mut egui::Ui, pie: &mut Pie) {
    let visuals = if pie.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    let response = PieChart::new("pie")
        .title("Share")
        .donut(0.45)
        .edit_decorations(pie.edit)
        .style(FiggyStyle::from_visuals(&visuals))
        .show(ui, |p| {
            p.slice(Slice::new("Red", 40.0).color(RED));
            if pie.sunburst {
                p.slice(
                    Slice::new("Blue", 35.0)
                        .color(BLUE)
                        .children([Slice::new("Blue 1", 20.0), Slice::new("Blue 2", 15.0)]),
                );
            } else {
                p.slice(Slice::new("Blue", 35.0).color(BLUE));
            }
            p.slice(Slice::new("Green", 25.0).color(GREEN));
            p.note(Note::new("source", [0.02, 0.9], "source: test").fill(GREEN));
        });
    pie.seen.record(&response);
}

#[test]
fn a_pie_chart_draws_picks_steps_and_exports() {
    let render_state = render_state();
    let mut harness = harness(
        &render_state,
        (520.0, 420.0),
        1.0,
        show_pie,
        Pie {
            sunburst: false,
            edit: false,
            dark: true,
            seen: Seen::default(),
        },
    );
    harness.run_steps(3);
    let image = harness.render().expect("render");
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
    let red = count_color(&image, RED, 70);
    let blue = count_color(&image, BLUE, 70);
    assert!(
        red > 2000 && blue > 1500,
        "the slices draw: red {red}, blue {blue}"
    );

    // The red slice runs clockwise from the top: right of the centre.
    let plot = harness.state().seen.plot_rect.expect("rect");
    let red_at = (0..image.width())
        .flat_map(|x| (0..image.height()).map(move |y| (x, y)))
        .filter(|&(x, y)| close(*image.get_pixel(x, y), RED, 70))
        .map(|(x, y)| egui::pos2(x as f32, y as f32))
        .fold((egui::Vec2::ZERO, 0.0), |(sum, n), p| {
            (sum + p.to_vec2(), n + 1.0)
        });
    let red_at = (red_at.0 / red_at.1).to_pos2();
    let blue_at = (0..image.width())
        .flat_map(|x| (0..image.height()).map(move |y| (x, y)))
        .filter(|&(x, y)| close(*image.get_pixel(x, y), BLUE, 70))
        .map(|(x, y)| egui::pos2(x as f32, y as f32))
        .fold((egui::Vec2::ZERO, 0.0), |(sum, n), p| {
            (sum + p.to_vec2(), n + 1.0)
        });
    let blue_at = (blue_at.0 / blue_at.1).to_pos2();
    assert!(plot.contains(red_at));
    harness.hover_at(red_at);
    harness.run_steps(4);
    assert_eq!(
        harness.state().seen.hovered,
        Some(DataIndex::Slice { ring: 0, index: 0 }),
        "the red slice is hovered"
    );
    // The hover lifts the slice: the frame changes while it animates.
    let lifted = harness.render().expect("render");
    assert_ne!(image.as_raw(), lifted.as_raw(), "the hover lift draws");

    click(&mut harness, blue_at);
    assert_eq!(
        harness.state().seen.selected,
        Some(DataIndex::Slice { ring: 0, index: 1 }),
        "a click selects the blue slice"
    );
    harness.key_press(egui::Key::ArrowRight);
    harness.run_steps(2);
    assert_eq!(
        harness.state().seen.selected,
        Some(DataIndex::Slice { ring: 0, index: 2 }),
        "the arrow key steps"
    );
    harness.key_press(egui::Key::ArrowRight);
    harness.run_steps(2);
    assert_eq!(
        harness.state().seen.selected,
        Some(DataIndex::Slice { ring: 0, index: 0 }),
        "the step wraps"
    );
    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);
    assert_eq!(harness.state().seen.selected, None, "Escape clears it");

    // PNG export at 1x and 2x.
    let id = harness.state().seen.id.expect("id");
    let ctx = harness.ctx.clone();
    let one = egui_figure::export_png(&ctx, id, ExportScale::X1).expect("1x");
    let two = egui_figure::export_png(&ctx, id, ExportScale::X2).expect("2x");
    let (w1, h1) = png_size(&one);
    assert_eq!(png_size(&two), (w1 * 2, h1 * 2));
    assert!(w1 >= 160 && h1 >= 160);
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
}

#[test]
fn a_pie_chart_drags_its_title_area_and_note_and_restyles() {
    let render_state = render_state();
    let mut harness = harness(
        &render_state,
        (520.0, 420.0),
        1.0,
        show_pie,
        Pie {
            sunburst: true,
            edit: true,
            dark: true,
            seen: Seen::default(),
        },
    );
    harness.run_steps(3);
    let before = harness.render().expect("render");
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
    // The sunburst's outer ring: a child of the blue slice is hovered.
    let rect = harness.state().seen.rect.expect("rect");

    // The title drags.
    let title = egui::pos2(rect.center().x, rect.top() + 36.0);
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        title,
        title + egui::vec2(-120.0, 10.0),
        5,
    );
    harness.run_steps(2);
    let moved = harness.render().expect("render");
    assert_ne!(before.as_raw(), moved.as_raw(), "the title moved");

    // The note drags: its fill is the green in the chart's lowest fifth.
    let low = (rect.bottom() - 0.2 * rect.height()) as u32;
    let (sum, n) = (0..moved.width())
        .flat_map(|x| (low..moved.height()).map(move |y| (x, y)))
        .filter(|&(x, y)| close(*moved.get_pixel(x, y), GREEN, 40))
        .fold((egui::Vec2::ZERO, 0.0), |(sum, n), (x, y)| {
            (sum + egui::vec2(x as f32, y as f32), n + 1.0)
        });
    assert!(n > 200.0, "the note draws");
    let note = (sum / n).to_pos2();
    assert!(note_at(&moved, note), "the note is where it was placed");
    click(&mut harness, note);
    assert_eq!(
        harness.state().seen.selected_annotation.as_deref(),
        Some("source")
    );
    let shift = egui::vec2(260.0, -40.0);
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        note,
        note + shift,
        6,
    );
    harness.run_steps(2);
    let dragged = harness.render().expect("render");
    assert!(note_at(&dragged, note + shift), "the note moved");

    // The pie area moves: a drag from the donut's hole, where no slice is.
    let hole = rect.center() + egui::vec2(0.0, 10.0);
    let before_area = harness.render().expect("render");
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        hole,
        hole + egui::vec2(-60.0, 0.0),
        5,
    );
    harness.run_steps(2);
    let area_moved = harness.render().expect("render");
    assert_ne!(
        before_area.as_raw(),
        area_moved.as_raw(),
        "the pie area moved"
    );
    assert_eq!(
        harness.state().seen.selected,
        None,
        "the drag selected no slice"
    );

    // A restyle keeps the note where it was dragged.
    harness.state_mut().dark = false;
    harness.run_steps(3);
    let light = harness.render().expect("render");
    assert_ne!(dragged.as_raw(), light.as_raw(), "the chart restyled");
    assert!(note_at(&light, note + shift), "the note kept its place");
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
}

/// A pie beside other widgets, at a size smaller than the window.
fn show_placed_pie(ui: &mut egui::Ui, seen: &mut Seen) {
    ui.add_space(37.0);
    ui.horizontal(|ui| {
        ui.add_space(51.0);
        let response = PieChart::new("placed")
            .donut(0.45)
            .width(300.0)
            .height(260.0)
            .style(FiggyStyle::from_visuals(&egui::Visuals::dark()))
            .show(ui, |p| {
                p.slice(Slice::new("Red", 40.0).color(RED));
                p.slice(Slice::new("Blue", 35.0).color(BLUE));
                p.slice(Slice::new("Green", 25.0).color(GREEN));
                p.note(Note::new("source", [0.02, 0.9], "source: test").fill(GREEN));
            });
        seen.record(&response);
    });
}

/// The pie draws in egui's own pass, in its rectangle (#572): at 2 pixels
/// per point its pixels are those of its 2x export, and nothing outside the
/// rectangle is touched.
#[test]
fn a_pie_chart_draws_in_its_rectangle_of_the_egui_pass() {
    let render_state = render_state();
    let mut harness = harness(
        &render_state,
        (640.0, 480.0),
        2.0,
        show_placed_pie,
        Seen::default(),
    );
    harness.run_steps(3);
    let image = harness.render().expect("render");
    assert!(
        harness.state().errors.is_empty(),
        "{:?}",
        harness.state().errors
    );
    assert_eq!((image.width(), image.height()), (1280, 960));
    // The widget's rectangle (`plot_rect` is the pie's own area in it).
    let rect = harness.state().rect.expect("rect");
    let (x0, y0) = (
        (rect.min.x * 2.0).round() as u32,
        (rect.min.y * 2.0).round() as u32,
    );
    assert!(
        x0 >= 100 && y0 >= 74,
        "the pie is placed away from the corner"
    );

    // The 2x export is the same chart without egui around it.
    let id = harness.state().id.expect("id");
    let png = egui_figure::export_png(&harness.ctx.clone(), id, ExportScale::X2).expect("2x");
    let export = image::load_from_memory(&png).expect("png").to_rgba8();
    assert_eq!((export.width(), export.height()), (600, 520));

    // Inside the rectangle: the export's pixels. A few edge antialiasing
    // pixels may round differently at an odd offset.
    let mut sum = 0u64;
    let mut far = 0u32;
    for (x, y, pixel) in export.enumerate_pixels() {
        let drawn = image.get_pixel(x0 + x, y0 + y);
        let worst = (0..3)
            .map(|c| (i32::from(pixel.0[c]) - i32::from(drawn.0[c])).unsigned_abs())
            .max()
            .unwrap_or(0);
        sum += u64::from(worst);
        far += u32::from(worst > 24);
    }
    let pixels = u64::from(export.width() * export.height());
    assert!(
        sum * 100 < pixels * 20 && far * 200 < export.width() * export.height(),
        "the widget draws its export: summed difference {sum} over {pixels} pixels, {far} far"
    );
    let red = count_color(&image, RED, 70);
    assert!(red > 8000, "the slices draw at 2x: red {red}");

    // Outside the rectangle: egui's panel, with no slice colour.
    let outside = image
        .enumerate_pixels()
        .filter(|(x, y, _)| {
            *x < x0 || *y < y0 || *x >= x0 + export.width() || *y >= y0 + export.height()
        })
        .filter(|(_, _, pixel)| {
            close(**pixel, RED, 70) || close(**pixel, BLUE, 70) || close(**pixel, GREEN, 70)
        })
        .count();
    assert_eq!(outside, 0, "nothing draws outside the pie's rectangle");
}

// ---- the update path: a data change asks for no fit (#566) ----

/// The widget a data revision goes through.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Updated {
    Points,
    Line,
    Bars,
    Heatmap,
    Polar,
    Radar,
    Space,
    /// Points with both default bounds set by the host.
    Fixed,
}

struct Moving {
    kind: Updated,
    policy: AutoFit,
    xs: Vec<f64>,
    ys: Vec<f64>,
    zs: Vec<f64>,
    cells: Vec<Vec<f64>>,
    revision: u64,
    seen: Seen,
}

fn moving(kind: Updated, policy: AutoFit) -> Moving {
    let n = if kind == Updated::Radar { 6 } else { 48 };
    let xs: Vec<f64> = (0..n).map(|i| f64::from(i) * 7.5).collect();
    let ys: Vec<f64> = (0..n).map(|i| 2.0 + f64::from(i * 7 % 11) * 0.6).collect();
    let zs: Vec<f64> = (0..n).map(|i| 1.0 + f64::from(i * 5 % 9) * 0.4).collect();
    let cells = (0..12)
        .map(|i| {
            (0..10)
                .map(|j| 1.0 + f64::from((i * 3 + j * 5) % 13))
                .collect()
        })
        .collect();
    Moving {
        kind,
        policy,
        xs,
        ys,
        zs,
        cells,
        revision: 0,
        seen: Seen::default(),
    }
}

fn show_moving(ui: &mut egui::Ui, m: &mut Moving) {
    let revision = m.revision;
    let style = FiggyStyle::from_visuals(&egui::Visuals::dark());
    let response = match m.kind {
        Updated::Points | Updated::Line | Updated::Bars | Updated::Heatmap | Updated::Fixed => {
            let mut plot = Plot::new("moving").auto_fit(m.policy).style(style);
            if m.kind == Updated::Fixed {
                plot = plot
                    .default_x_bounds(-10.0, 400.0)
                    .default_y_bounds(-5.0, 20.0);
            }
            let centres: Vec<f64> = (0..12).map(f64::from).collect();
            plot.show(ui, |plot_ui| match m.kind {
                Updated::Line => plot_ui
                    .line(Line::new("data", m.xs.as_slice(), m.ys.as_slice()).revision(revision)),
                Updated::Bars => {
                    plot_ui.bar_chart(BarChart::new("data", m.ys.as_slice()).revision(revision));
                }
                Updated::Heatmap => plot_ui.heatmap(
                    Heatmap::new(
                        "data",
                        &centres[..12],
                        &centres[..10],
                        m.cells.iter().map(Vec::as_slice),
                    )
                    .revision(revision),
                ),
                _ => plot_ui.points(
                    Points::new("data", m.xs.as_slice(), m.ys.as_slice()).revision(revision),
                ),
            })
        }
        Updated::Polar => PolarPlot::new("moving")
            .auto_fit(m.policy)
            .style(style)
            .show(ui, |plot_ui| {
                plot_ui
                    .line(Line::new("data", m.xs.as_slice(), m.ys.as_slice()).revision(revision));
            }),
        Updated::Radar => RadarChart::new("moving")
            .categories(["a", "b", "c", "d", "e", "f"])
            .auto_fit(m.policy)
            .style(style)
            .show(ui, |radar| {
                radar.polygon(RadarPolygon::new("data", m.ys.as_slice()).revision(revision));
            }),
        Updated::Space => Plot3D::new("moving")
            .auto_fit(m.policy)
            .style(style)
            .show(ui, |plot| {
                plot.points(
                    Points3D::new("data", m.xs.as_slice(), m.ys.as_slice(), m.zs.as_slice())
                        .revision(revision),
                );
            }),
    };
    m.seen.record(&response);
}

/// One data-only revision: the same values in another order, so the data
/// changes and its extent does not.
fn revise(harness: &mut Harness<'_, Moving>) {
    let m = harness.state_mut();
    m.ys.rotate_left(1);
    m.zs.rotate_left(1);
    m.cells.rotate_left(1);
    m.revision += 1;
    harness.step();
}

fn stats(harness: &Harness<'_, Moving>) -> egui_figure::PlotStats {
    let id = harness.state().seen.id.expect("id");
    FiggyContext::get(&harness.ctx)
        .expect("installed")
        .plot_stats(id)
        .expect("state")
        .expect("a shown plot")
}

/// A data revision that stays inside the bounds shown costs its upload and
/// its draw: across 60 of them no widget asks for a fit, and neither the
/// grid nor the decoration is drawn again. Under the default policy a
/// revision that leaves the bounds fits once, and the bounds then hold
/// while the data moves inside them; they do not shrink back.
#[test]
fn a_data_revision_inside_the_bounds_asks_for_no_fit_and_draws_no_chrome() {
    for kind in [
        Updated::Points,
        Updated::Line,
        Updated::Bars,
        Updated::Heatmap,
        Updated::Polar,
        Updated::Radar,
        Updated::Space,
    ] {
        let render_state = render_state();
        let mut harness = harness(
            &render_state,
            (480.0, 360.0),
            1.0,
            show_moving,
            moving(kind, AutoFit::Grow),
        );
        harness.run_steps(4);
        let first = stats(&harness);
        assert_eq!(first.fits, 1, "{kind:?}: one fit on the first data");
        let fitted = harness.state().seen.bounds;
        for _ in 0..60 {
            revise(&mut harness);
        }
        harness.run_steps(2);
        assert_eq!(
            stats(&harness),
            first,
            "{kind:?}: sixty data revisions fit nothing and draw no grid or decoration"
        );
        assert_eq!(
            harness.state().seen.bounds,
            fitted,
            "{kind:?}: the bounds hold"
        );
        let image = harness.render().expect("render");
        assert!(
            image.pixels().any(|pixel| pixel.0[3] > 0),
            "{kind:?}: the plot draws"
        );

        // The data leaves the bounds: one fit, then they hold again.
        let before = harness.state().ys[0];
        harness.state_mut().ys[0] = 500.0;
        harness.state_mut().cells[0][0] = 500.0;
        revise(&mut harness);
        harness.run_steps(2);
        let grown = stats(&harness);
        if kind == Updated::Heatmap {
            // A heatmap's values are its colours, not its axes: the colour
            // bar takes the new range and the axes are not fitted.
            assert_eq!(grown.fits, 1, "{kind:?}: a colour needs no axis fit");
        } else {
            assert_eq!(grown.fits, 2, "{kind:?}: leaving the bounds fits once");
            assert!(
                grown.decoration_rasters > first.decoration_rasters,
                "{kind:?}: the fitted axes are drawn"
            );
        }
        for _ in 0..60 {
            revise(&mut harness);
        }
        harness.run_steps(2);
        assert_eq!(
            stats(&harness).fits,
            grown.fits,
            "{kind:?}: inside the grown bounds"
        );

        // Back to the first extent: the bounds do not shrink.
        let at = harness
            .state()
            .ys
            .iter()
            .position(|v| *v == 500.0)
            .expect("the peak");
        harness.state_mut().ys[at] = before;
        let held = harness.state().seen.bounds;
        revise(&mut harness);
        harness.run_steps(2);
        assert_eq!(
            stats(&harness).fits,
            grown.fits,
            "{kind:?}: Grow does not shrink"
        );
        assert_eq!(harness.state().seen.bounds, held, "{kind:?}");
        assert!(
            harness.state().seen.errors.is_empty(),
            "{kind:?}: {:?}",
            harness.state().seen.errors
        );
    }
}

/// The other policies and the host's bounds: `Always` fits when the data's
/// extent changes, either way, and not when it stays; `Once` never fits
/// after the first data; bounds the host fixed on both axes are never
/// fitted and stay as given.
#[test]
fn the_fit_policy_and_fixed_bounds_decide_when_a_plot_fits() {
    let grow_then_shrink = |harness: &mut Harness<'_, Moving>| {
        let before = harness.state().ys[0];
        harness.state_mut().ys[0] = 500.0;
        revise(harness);
        harness.run_steps(2);
        let grown = stats(harness).fits;
        for _ in 0..20 {
            revise(harness);
        }
        let steady = stats(harness).fits;
        let at = harness
            .state()
            .ys
            .iter()
            .position(|v| *v == 500.0)
            .expect("the peak");
        harness.state_mut().ys[at] = before;
        revise(harness);
        harness.run_steps(2);
        (grown, steady, stats(harness).fits)
    };
    let start = |kind, policy| {
        let render_state = render_state();
        let mut harness = harness(
            &render_state,
            (480.0, 360.0),
            1.0,
            show_moving,
            moving(kind, policy),
        );
        harness.run_steps(4);
        for _ in 0..20 {
            revise(&mut harness);
        }
        harness
    };

    let mut always = start(Updated::Points, AutoFit::Always);
    assert_eq!(stats(&always).fits, 1, "a steady extent fits once");
    assert_eq!(
        grow_then_shrink(&mut always),
        (2, 2, 3),
        "Always: a fit when the extent grows, none while it holds, one when it shrinks"
    );

    let mut once = start(Updated::Points, AutoFit::Once);
    let bounds = once.state().seen.bounds;
    assert_eq!(
        grow_then_shrink(&mut once),
        (1, 1, 1),
        "Once: only the first data"
    );
    assert_eq!(once.state().seen.bounds, bounds);

    let mut fixed = start(Updated::Fixed, AutoFit::Always);
    assert_eq!(stats(&fixed).fits, 0, "the host's bounds are not fitted");
    assert_eq!(
        grow_then_shrink(&mut fixed),
        (0, 0, 0),
        "whatever the data does"
    );
    let shown = fixed.state().seen.bounds.expect("bounds");
    assert_eq!(
        (shown.x(), shown.y()),
        ([-10.0, 400.0], [-5.0, 20.0]),
        "and stay as the host gave them"
    );
    let first = stats(&fixed);
    for _ in 0..60 {
        revise(&mut fixed);
    }
    fixed.run_steps(2);
    assert_eq!(stats(&fixed), first, "sixty revisions draw no chrome");
    assert!(
        fixed.state().seen.errors.is_empty(),
        "{:?}",
        fixed.state().seen.errors
    );
}

/// A heatmap is fitted tight: the outer edges of its first and last cells
/// are the axis ends, so its cells reach all four edges of the plot area
/// and no band without data is shown.
#[test]
fn a_heatmap_fills_the_plot_area_to_all_four_edges() {
    let render_state = render_state();
    let mut harness = harness(
        &render_state,
        (480.0, 360.0),
        1.0,
        show_moving,
        moving(Updated::Heatmap, AutoFit::Grow),
    );
    harness.run_steps(4);
    let image = harness.render().expect("render");
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
    // Twelve cell centres 0..=11 along x and ten 0..=9 along y: the cells
    // span half a cell beyond them.
    let shown = harness.state().seen.bounds.expect("bounds");
    assert_eq!(
        (shown.x(), shown.y()),
        ([-0.5, 11.5], [-0.5, 9.5]),
        "the axis ends are the outer cell edges"
    );
    let plot = harness.state().seen.plot_rect.expect("plot rect");
    let rect = harness.state().seen.rect.expect("rect");
    // The plot's background, read beside the plot area.
    let background = *image.get_pixel(rect.left() as u32 + 3, rect.top() as u32 + 3);
    let (left, right) = (plot.left() as u32 + 2, plot.right() as u32 - 3);
    let (top, bottom) = (plot.top() as u32 + 2, plot.bottom() as u32 - 3);
    let mut checked = 0;
    for x in (left..=right).step_by(7) {
        for y in [top, bottom] {
            assert_ne!(*image.get_pixel(x, y), background, "a cell at ({x}, {y})");
            checked += 1;
        }
    }
    for y in (top..=bottom).step_by(7) {
        for x in [left, right] {
            assert_ne!(*image.get_pixel(x, y), background, "a cell at ({x}, {y})");
            checked += 1;
        }
    }
    assert!(checked > 100, "the edges were sampled ({checked})");
}

// ---- widgets egui clips (#581) ----

/// The paint path a clipped widget draws through: the plots' callback or
/// the pie's.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Clipped {
    Bars,
    Pie,
}

/// How the widget is cut.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Cut {
    /// Scrolled out through the top of a scroll area below a header.
    Top,
    /// Reaching out through the bottom of a scroll area above a footer.
    Bottom,
    /// Scrolled out through the top of a scroll area that fills the
    /// window: the widget's corner is above the target.
    WindowTop,
    /// Scrolled out through the left of a scroll area that fills the
    /// window: the widget's corner is left of the target.
    WindowLeft,
}

/// What the scroll area holds.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Content {
    /// The widget.
    Widget,
    /// Nothing, in the widget's place: what the clip's surroundings look
    /// like untouched.
    Blank,
    /// The widget at this rectangle, with no scroll area: the reference.
    Placed(egui::Rect),
}

struct Scrolled {
    kind: Clipped,
    cut: Cut,
    content: Content,
    values: Vec<f64>,
    /// The scroll area's clip.
    clip: Option<egui::Rect>,
    seen: Seen,
}

const CLIPPED_SIZE: egui::Vec2 = egui::vec2(360.0, 300.0);

fn show_clipped_widget(ui: &mut egui::Ui, s: &mut Scrolled) {
    if s.content == Content::Blank {
        ui.allocate_exact_size(CLIPPED_SIZE, egui::Sense::hover());
        return;
    }
    let style = FiggyStyle::from_visuals(&egui::Visuals::dark());
    match s.kind {
        Clipped::Bars => {
            let response = Plot::new("clipped")
                .allow_drag(false)
                .width(CLIPPED_SIZE.x)
                .height(CLIPPED_SIZE.y)
                .style(style)
                .show(ui, |plot_ui| {
                    plot_ui.bar_chart(BarChart::new("bars", s.values.as_slice()).color(RED));
                });
            s.seen.record(&response);
        }
        Clipped::Pie => {
            let response = PieChart::new("clipped")
                .width(CLIPPED_SIZE.x)
                .height(CLIPPED_SIZE.y)
                .style(style)
                .show(ui, |p| {
                    p.slice(Slice::new("Red", 60.0).color(RED));
                    p.slice(Slice::new("Blue", 40.0).color(BLUE));
                    p.note(Note::new("top", [0.05, 0.08], "a note above the clip").fill(GREEN));
                });
            s.seen.record(&response);
        }
    }
}

fn show_scrolled(ui: &mut egui::Ui, s: &mut Scrolled) {
    if let Content::Placed(rect) = s.content {
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            show_clipped_widget(ui, s);
        });
        return;
    }
    let (header, area, offset) = match s.cut {
        Cut::Top => (
            170.0,
            egui::ScrollArea::vertical().max_height(180.0),
            egui::vec2(0.0, 140.0),
        ),
        Cut::Bottom => (
            20.0,
            egui::ScrollArea::vertical().max_height(150.0),
            egui::Vec2::ZERO,
        ),
        Cut::WindowTop => (0.0, egui::ScrollArea::vertical(), egui::vec2(0.0, 120.0)),
        Cut::WindowLeft => (0.0, egui::ScrollArea::horizontal(), egui::vec2(100.0, 0.0)),
    };
    // An empty header the scrolled-out part would draw over.
    ui.add_space(header);
    let output = area
        .auto_shrink(false)
        .scroll_offset(offset)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    show_clipped_widget(ui, s);
                    ui.add_space(500.0);
                });
                ui.add_space(700.0);
            });
        });
    s.clip = Some(output.inner_rect);
}

/// A pixel of `color` in `within` whose neighbours three pixels away are
/// `color` too: a point well inside a bar or a slice.
fn inside_color(
    image: &image::RgbaImage,
    within: egui::Rect,
    color: egui::Color32,
) -> Option<egui::Pos2> {
    let is = |x: u32, y: u32| close(*image.get_pixel(x, y), color, 70);
    let within = within.intersect(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(image.width() as f32, image.height() as f32),
    ));
    if within.width() < 10.0 || within.height() < 10.0 {
        return None;
    }
    let (x0, x1) = (within.min.x as u32 + 4, within.max.x as u32 - 4);
    let (y0, y1) = (within.min.y as u32 + 4, within.max.y as u32 - 4);
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .find(|&(x, y)| is(x, y) && is(x - 3, y) && is(x + 3, y) && is(x, y - 3) && is(x, y + 3))
        .map(|(x, y)| egui::pos2(x as f32, y as f32))
}

/// A widget egui clips is cut by egui's clip rectangle and keeps its place
/// and size (#581), on both paint paths: scrolled out through the top of a
/// scroll area, reaching out through its bottom, and scrolled out through
/// the top and the left of a scroll area that fills the window, where the
/// widget's corner is above or left of the target.
///
/// In each case the visible part is the same widget drawn whole in a larger
/// window, pixel for pixel, so it is cut and neither squeezed nor moved;
/// everything outside the clip is what the same layout draws with nothing
/// in the widget's place; the pointer over a part outside the clip hovers
/// nothing; and the visible part answers a hover with the datum the whole
/// widget answers there.
#[test]
fn a_clipped_widget_is_cut_by_the_clip_and_keeps_its_place() {
    // The reference window is this much larger, and its widget this far in.
    let lead = egui::vec2(200.0, 200.0);
    let window = (520.0, 420.0);
    for kind in [Clipped::Bars, Clipped::Pie] {
        for cut in [Cut::Top, Cut::Bottom, Cut::WindowTop, Cut::WindowLeft] {
            let context = format!("{kind:?} cut at {cut:?}");
            let state = |content| Scrolled {
                kind,
                cut,
                content,
                values: vec![3.0, 5.0, 2.0, 4.0],
                clip: None,
                seen: Seen::default(),
            };
            let render = |content, size: (f32, f32)| {
                let render_state = render_state();
                let mut harness = harness(&render_state, size, 1.0, show_scrolled, state(content));
                harness.run_steps(4);
                let image = harness.render().expect("render");
                assert!(
                    harness.state().seen.errors.is_empty(),
                    "{context}: {:?}",
                    harness.state().seen.errors
                );
                (harness, image)
            };
            let (mut scrolled, image) = render(Content::Widget, window);
            let rect = scrolled.state().seen.rect.expect("rect");
            let clip = scrolled.state().clip.expect("clip");
            let visible = rect.intersect(clip);
            assert!(
                visible.width() > 100.0
                    && visible.height() > 100.0
                    && visible.area() + 20_000.0 < rect.area(),
                "{context}: the widget {rect:?} is partly outside the clip {clip:?}"
            );
            match cut {
                Cut::WindowTop => assert!(rect.top() < -50.0, "{context}: {rect:?}"),
                Cut::WindowLeft => assert!(rect.left() < -50.0, "{context}: {rect:?}"),
                Cut::Top | Cut::Bottom => assert!(rect.min.x >= 0.0 && rect.min.y >= 0.0),
            }

            // The same layout with nothing in the widget's place, and the
            // widget whole in a larger window.
            let (_, blank) = render(Content::Blank, window);
            let (mut reference, whole) = render(
                Content::Placed(rect.translate(lead)),
                (window.0 + 2.0 * lead.x, window.1 + 2.0 * lead.y),
            );
            assert_eq!(
                reference.state().seen.rect,
                Some(rect.translate(lead)),
                "{context}"
            );

            // egui fades the content at the edges of a scrolled area along
            // its scroll axis: those strips are not compared.
            let faded = |at: egui::Pos2| match cut {
                Cut::WindowLeft => (at.x - clip.left()).min(clip.right() - at.x) < 24.0,
                _ => (at.y - clip.top()).min(clip.bottom() - at.y) < 24.0,
            };
            let (mut kept, mut cut_ink) = (0usize, 0usize);
            for y in 0..image.height() {
                for x in 0..image.width() {
                    let at = egui::pos2(x as f32 + 0.5, y as f32 + 0.5);
                    let drawn = *image.get_pixel(x, y);
                    if !clip.contains(at) {
                        assert_eq!(
                            drawn,
                            *blank.get_pixel(x, y),
                            "{context}: pixel ({x}, {y}) outside the clip is untouched"
                        );
                        if rect.contains(at) {
                            let unclipped = *whole.get_pixel(x + lead.x as u32, y + lead.y as u32);
                            cut_ink += usize::from(unclipped != drawn);
                        }
                    } else if rect.contains(at) && !faded(at) {
                        let unclipped = *whole.get_pixel(x + lead.x as u32, y + lead.y as u32);
                        assert_eq!(
                            drawn, unclipped,
                            "{context}: pixel ({x}, {y}) in the clip is the whole widget's"
                        );
                        kept += usize::from(drawn != *blank.get_pixel(x, y));
                    }
                }
            }
            assert!(kept > 1000, "{context}: the clip keeps ink ({kept} px)");
            if matches!(cut, Cut::Top | Cut::Bottom) {
                assert!(
                    cut_ink > 1000,
                    "{context}: the clip cuts ink ({cut_ink} px)"
                );
            }

            // The pointer over a part outside the clip hovers nothing,
            // where the whole widget has data.
            let outside = match cut {
                Cut::Top => Some(egui::Rect::from_min_max(
                    rect.min,
                    egui::pos2(rect.right(), clip.top() - 6.0),
                )),
                Cut::Bottom => Some(egui::Rect::from_min_max(
                    egui::pos2(rect.left(), clip.bottom() + 6.0),
                    rect.max,
                )),
                // The rest of the widget is off the window.
                Cut::WindowTop | Cut::WindowLeft => None,
            };
            if let Some(outside) = outside {
                let hidden = inside_color(&whole, outside.translate(lead), RED)
                    .unwrap_or_else(|| panic!("{context}: data outside the clip"));
                reference.hover_at(hidden);
                reference.run_steps(4);
                assert!(
                    reference.state().seen.hovered.is_some(),
                    "{context}: the whole widget hovers at {hidden:?}"
                );
                scrolled.hover_at(hidden - lead);
                scrolled.run_steps(4);
                assert_eq!(
                    scrolled.state().seen.hovered,
                    None,
                    "{context}: no hover at {:?}, outside the clip",
                    hidden - lead
                );
                assert!(scrolled.state().seen.pointer_is_none(), "{context}");
            }

            // The visible part answers with the datum the whole widget
            // answers at the same place.
            let mut inner = visible;
            if cut == Cut::WindowLeft {
                inner = inner.shrink2(egui::vec2(26.0, 0.0));
            } else {
                inner = inner.shrink2(egui::vec2(0.0, 26.0));
            }
            let shown = inside_color(&image, inner, RED)
                .unwrap_or_else(|| panic!("{context}: data in the clip"));
            reference.hover_at(shown + lead);
            reference.run_steps(4);
            let expected = reference.state().seen.hovered.clone();
            assert!(expected.is_some(), "{context}: the whole widget hovers");
            scrolled.hover_at(shown);
            scrolled.run_steps(4);
            assert_eq!(
                scrolled.state().seen.hovered,
                expected,
                "{context}: the visible part hovers at {shown:?}"
            );
            assert!(
                scrolled.state().seen.errors.is_empty(),
                "{context}: {:?}",
                scrolled.state().seen.errors
            );
        }
    }
}

// ---- 3D plots ----

struct Scene {
    gx: Vec<f64>,
    gy: Vec<f64>,
    heights: Vec<Vec<f64>>,
    px: Vec<f64>,
    py: Vec<f64>,
    pz: Vec<f64>,
    publication: bool,
    seen: Seen,
}

fn scene() -> Scene {
    let gx: Vec<f64> = (0..24).map(|i| f64::from(i) / 23.0 * 4.0 - 2.0).collect();
    let gy = gx.clone();
    let heights = gx
        .iter()
        .map(|x| gy.iter().map(|y| (-(x * x + y * y) / 1.5).exp()).collect())
        .collect();
    let px: Vec<f64> = (0..8).map(|i| -1.5 + f64::from(i) * 0.4).collect();
    let py = px.iter().map(|x| -x).collect();
    let pz = px.iter().map(|_| 1.4).collect();
    Scene {
        gx,
        gy,
        heights,
        px,
        py,
        pz,
        publication: false,
        seen: Seen::default(),
    }
}

fn show_scene(ui: &mut egui::Ui, s: &mut Scene) {
    let response = Plot3D::new("scene")
        .legend(Legend::default())
        .publication(s.publication)
        .z_axis_label("height")
        .show(ui, |plot| {
            plot.surface(Surface::new(
                "bump",
                s.gx.as_slice(),
                s.gy.as_slice(),
                s.heights.iter().map(Vec::as_slice),
            ));
            plot.line(
                Line3D::new("ridge", s.px.as_slice(), s.py.as_slice(), s.pz.as_slice())
                    .color(GREEN),
            );
            plot.points(
                Points3D::new("stops", s.px.as_slice(), s.py.as_slice(), s.pz.as_slice())
                    .color(RED)
                    .radius(5.0),
            );
        });
    s.seen.record(&response);
}

#[test]
fn a_3d_plot_draws_picks_orbits_zooms_resets_and_exports() {
    let render_state = render_state();
    let mut harness = harness(&render_state, (560.0, 460.0), 1.0, show_scene, scene());
    harness.run_steps(3);
    let image = harness.render().expect("render");
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
    assert!(count_color(&image, RED, 60) > 200, "the points draw");
    assert!(count_color(&image, GREEN, 60) > 50, "the line draws");
    assert_eq!(harness.state().seen.pointer_is_none(), true);

    // A marker: the centroid of the red ink.
    let red = centroid(&image, RED, 60).expect("red markers");
    harness.hover_at(red);
    harness.run_steps(4);
    assert!(
        matches!(&harness.state().seen.hovered, Some(DataIndex::Point { series_id, .. }) if series_id == "item2"),
        "a marker is hovered: {:?}",
        harness.state().seen.hovered
    );
    click(&mut harness, red);
    let picked = harness.state().seen.selected.clone();
    let Some(DataIndex::Point { index, .. }) = picked else {
        panic!("a marker is selected: {picked:?}");
    };
    harness.key_press(egui::Key::ArrowRight);
    harness.run_steps(2);
    match &harness.state().seen.selected {
        Some(DataIndex::Point { index: next, .. }) => assert_eq!(*next, (index + 1).min(7)),
        other => panic!("the step moved along the markers, got {other:?}"),
    }
    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);

    // A click on the surface's low ground (viridis' deep purple) picks a
    // grid cell.
    let plot = harness.state().seen.plot_rect.expect("plot rect");
    let floor = centroid(&image, egui::Color32::from_rgb(68, 1, 84), 30).expect("the low ground");
    harness.run_steps(30);
    click(&mut harness, floor);
    assert!(
        matches!(&harness.state().seen.selected, Some(DataIndex::Cell { .. })),
        "a surface cell is selected: {:?}",
        harness.state().seen.selected
    );
    harness.key_press(egui::Key::Escape);
    harness.run_steps(30);
    let rest = harness.render().expect("render");

    // A drag orbits; a zoom moves the camera; a double click resets both.
    // Each reports the moved view.
    let start = plot.center() + egui::vec2(-60.0, 80.0);
    harness.state_mut().seen.view_changed = false;
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        start,
        start + egui::vec2(120.0, -30.0),
        6,
    );
    harness.run_steps(2);
    let orbited = harness.render().expect("render");
    assert_ne!(
        rest.as_raw(),
        orbited.as_raw(),
        "the drag orbited the camera"
    );
    assert!(harness.state().seen.view_changed, "the orbit is reported");
    harness.state_mut().seen.view_changed = false;
    harness.hover_at(start);
    harness.step();
    // A pinch out: the box is at its first fit, which a zoom in never
    // passes (#686).
    harness.event(egui::Event::Zoom(1.0 / 1.5));
    harness.run_steps(3);
    let zoomed = harness.render().expect("render");
    assert_ne!(
        orbited.as_raw(),
        zoomed.as_raw(),
        "the zoom moved the camera"
    );
    assert!(harness.state().seen.view_changed, "the zoom is reported");
    harness.run_steps(30);
    double_click(&mut harness, plot.min + egui::vec2(30.0, 40.0));
    // The pointer back where it was for `rest` (the harness draws it).
    harness.hover_at(floor);
    harness.run_steps(4);
    let reset = harness.render().expect("render");
    // The camera is back: the image matches the resting one but for the
    // plot area's selection box (a click on an empty spot selects the plot
    // area, as on a Plot), far closer than the orbit.
    let differing = |a: &image::RgbaImage, b: &image::RgbaImage| {
        a.pixels()
            .zip(b.pixels())
            .filter(|(p, q)| (0..3).any(|c| (i32::from(p.0[c]) - i32::from(q.0[c])).abs() > 24))
            .count()
    };
    let back = differing(&rest, &reset);
    let away = differing(&rest, &orbited);
    assert!(
        back * 5 < away,
        "a double click restores the camera: {back} pixels differ, {away} after the orbit"
    );

    // PNG export at 1x and 2x.
    let id = harness.state().seen.id.expect("id");
    let ctx = harness.ctx.clone();
    let one = egui_figure::export_png(&ctx, id, ExportScale::X1).expect("1x");
    let two = egui_figure::export_png(&ctx, id, ExportScale::X2).expect("2x");
    let (w1, h1) = png_size(&one);
    assert_eq!(png_size(&two), (w1 * 2, h1 * 2));

    // The publication look changes the shading, not the data.
    harness.state_mut().publication = true;
    harness.run_steps(3);
    let published = harness.render().expect("render");
    assert_ne!(
        reset.as_raw(),
        published.as_raw(),
        "the publication look draws"
    );
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
}

#[test]
fn a_3d_plot_hides_items_from_its_legend() {
    let render_state = render_state();
    let mut harness = harness(&render_state, (560.0, 460.0), 1.0, show_scene, scene());
    harness.run_steps(3);
    let before = harness.render().expect("render");
    let rect = harness.state().seen.rect.expect("rect");
    // The "stops" row: the legend's red swatch, the top-most red ink (the
    // legend sits in a top corner, clear of the colour bar).
    let swatch = (0..rect.height() as u32 / 3)
        .flat_map(|y| (0..rect.width() as u32).map(move |x| (x, y)))
        .filter(|&(x, y)| close(*before.get_pixel(x, y), RED, 60))
        .min_by_key(|&(_, y)| y)
        .map(|(x, y)| egui::pos2(x as f32, y as f32 + 1.0));
    // The markers are the red ink outside the legend.
    let markers = count_color(&before, RED, 60);
    let swatch = swatch.expect("the legend swatch");
    click(&mut harness, swatch);
    harness.run_steps(2);
    let hidden = harness.render().expect("render");
    assert!(
        count_color(&hidden, RED, 60) < markers / 4,
        "the markers are hidden"
    );
}

/// The centre of `color`'s ink, if any.
fn centroid(image: &image::RgbaImage, color: egui::Color32, tolerance: i32) -> Option<egui::Pos2> {
    let (sum, n) = image
        .enumerate_pixels()
        .filter(|(_, _, p)| close(**p, color, tolerance))
        .fold((egui::Vec2::ZERO, 0.0), |(sum, n), (x, y, _)| {
            (sum + egui::vec2(x as f32, y as f32), n + 1.0)
        });
    (n > 0.0).then(|| (sum / n).to_pos2())
}

struct Styled3d {
    scene: Scene,
    /// Unlocks the typesetting (`edit_decorations`).
    edit: bool,
    dark: bool,
}

fn show_styled_3d(ui: &mut egui::Ui, s: &mut Styled3d) {
    let visuals = if s.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    let scene = &s.scene;
    let response = Plot3D::new("styled")
        .title("Scene")
        .edit_decorations(s.edit)
        .style(FiggyStyle::from_visuals(&visuals))
        .show(ui, |plot| {
            plot.surface(Surface::new(
                "bump",
                scene.gx.as_slice(),
                scene.gy.as_slice(),
                scene.heights.iter().map(Vec::as_slice),
            ));
            plot.note(Note::new("note", [0.04, 0.85], "a note").fill(GREEN));
        });
    s.scene.seen.record(&response);
}

#[test]
fn a_3d_plot_drags_its_title_and_note_and_keeps_its_camera_across_a_restyle() {
    let render_state = render_state();
    let mut harness = harness(
        &render_state,
        (560.0, 460.0),
        1.0,
        show_styled_3d,
        Styled3d {
            scene: scene(),
            edit: true,
            dark: true,
        },
    );
    harness.run_steps(3);
    let before = harness.render().expect("render");
    assert!(
        harness.state().scene.seen.errors.is_empty(),
        "{:?}",
        harness.state().scene.seen.errors
    );
    let rect = harness.state().scene.seen.rect.expect("rect");

    // The title drags.
    let title = egui::pos2(rect.center().x, rect.top() + 16.0);
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        title,
        title + egui::vec2(-150.0, 0.0),
        5,
    );
    harness.run_steps(2);
    let moved = harness.render().expect("render");
    assert_ne!(before.as_raw(), moved.as_raw(), "the title moved");

    // The note, at a fraction of the plot area, selects and drags.
    let note = centroid(&moved, GREEN, 40).expect("the note");
    click(&mut harness, note);
    assert_eq!(
        harness.state().scene.seen.selected_annotation.as_deref(),
        Some("note")
    );
    let shift = egui::vec2(200.0, -40.0);
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        note,
        note + shift,
        6,
    );
    harness.run_steps(2);
    let dragged = harness.render().expect("render");
    assert!(note_at(&dragged, note + shift), "the note moved");

    // An orbit, then a restyle: the camera and the note stay.
    let plot = harness.state().scene.seen.plot_rect.expect("plot rect");
    let start = plot.center() + egui::vec2(0.0, 60.0);
    harness.key_press(egui::Key::Escape);
    harness.run_steps(30);
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        start,
        start + egui::vec2(90.0, 0.0),
        5,
    );
    harness.run_steps(2);
    let orbited_dark = harness.render().expect("render");
    harness.state_mut().dark = false;
    harness.run_steps(3);
    let light = harness.render().expect("render");
    assert!(note_at(&light, note + shift), "the note kept its place");
    // Back to dark: the same image as before the restyle, camera included
    // (the pointer rests where it was).
    harness.state_mut().dark = true;
    harness.run_steps(3);
    let dark_again = harness.render().expect("render");
    let differing = orbited_dark
        .pixels()
        .zip(dark_again.pixels())
        .filter(|(p, q)| (0..3).any(|c| (i32::from(p.0[c]) - i32::from(q.0[c])).abs() > 24))
        .count();
    assert!(
        differing < 500,
        "the camera kept its orbit: {differing} pixels differ"
    );
    assert!(
        harness.state().scene.seen.errors.is_empty(),
        "{:?}",
        harness.state().scene.seen.errors
    );
}

#[test]
fn a_styled_surface_keeps_its_colour_map_and_its_colour_bar_fits_the_heights() {
    // Heights from 10 to 11: a colour bar left at 0..1 would paint every
    // cell with the map's top colour, and the style's theme would swap the
    // named map for its own.
    let mut data = scene();
    for column in &mut data.heights {
        for z in column.iter_mut() {
            *z += 10.0;
        }
    }
    let render_state = render_state();
    let mut harness = harness(
        &render_state,
        (560.0, 460.0),
        1.0,
        |ui, s: &mut Scene| {
            let style = FiggyStyle::from_visuals(&egui::Visuals::dark());
            Plot3D::new("styled surface").style(style).show(ui, |plot| {
                plot.surface(
                    Surface::new(
                        "raised",
                        s.gx.as_slice(),
                        s.gy.as_slice(),
                        s.heights.iter().map(Vec::as_slice),
                    )
                    .colormap(egui_figure::ColorMap::Viridis),
                );
            });
        },
        data,
    );
    harness.run_steps(3);
    let image = harness.render().expect("render");
    let low = egui::Color32::from_rgb(68, 1, 84);
    let high = egui::Color32::from_rgb(253, 231, 37);
    assert!(
        count_color(&image, low, 40) > 200,
        "the low end of viridis is drawn"
    );
    assert!(
        count_color(&image, high, 40) > 20,
        "the high end of viridis is drawn"
    );
}

/// The gap in pixels between a 3D plot's colour bar strip and the grey ink
/// of its box, axes and labels to the left of it.
fn colour_bar_gap(image: &image::RgbaImage) -> Option<u32> {
    let coloured = |p: &image::Rgba<u8>| {
        let [r, g, b, _] = p.0.map(i32::from);
        (r - g).abs().max((g - b).abs()).max((r - b).abs()) > 40
    };
    let (w, h) = image.dimensions();
    // The strip: the left-most column with a long coloured run.
    let strip =
        (0..w).find(|&x| (0..h).filter(|&y| coloured(image.get_pixel(x, y))).count() > 120)?;
    // The panel's fill, above the plot; colours compare without alpha.
    let background = *image.get_pixel(w / 2, 4);
    // Past the strip's own border.
    let ink = (0..strip.saturating_sub(4)).rev().find(|&x| {
        (0..h).any(|y| {
            let p = image.get_pixel(x, y);
            !coloured(p)
                && p.0[..3]
                    .iter()
                    .zip(&background.0[..3])
                    .any(|(a, b)| a.abs_diff(*b) > 40)
        })
    })?;
    Some(strip - 4 - ink)
}

#[test]
fn a_3d_plot_keeps_its_colour_bar_next_to_the_box_through_an_orbit() {
    let render_state = render_state();
    let mut harness = harness(
        &render_state,
        (760.0, 360.0),
        1.0,
        |ui, s: &mut Scene| {
            // Black text, as `colour_bar_gap` measures the box's lines
            // against the frame's black: the tick labels stay out of it.
            ui.visuals_mut().override_text_color = Some(egui::Color32::BLACK);
            let response = Plot3D::new("wide cloud")
                .x_tick_spacing(1.0)
                .y_tick_spacing(1.0)
                .z_tick_spacing(1.0)
                .show(ui, |plot| {
                    plot.points(
                        Points3D::new(
                            "cloud",
                            s.px.as_slice(),
                            s.py.as_slice(),
                            s.heights[0].as_slice(),
                        )
                        .color_by_z(true)
                        .colormap(egui_figure::ColorMap::Viridis),
                    );
                });
            s.seen.record(&response);
        },
        {
            let mut data = scene();
            data.heights[0].truncate(data.px.len());
            data
        },
    );
    harness.run_steps(3);
    let image = harness.render().expect("render");
    let gap = colour_bar_gap(&image).expect("a colour bar");
    assert!(gap < 50, "the bar sits next to the box ({gap} px)");
    let plot = harness.state().seen.plot_rect.expect("plot rect");
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        plot.center(),
        plot.center() + egui::vec2(60.0, 0.0),
        6,
    );
    harness.run_steps(3);
    let image = harness.render().expect("render");
    let orbited = colour_bar_gap(&image).expect("a colour bar");
    assert!(
        (8..50).contains(&orbited),
        "after an orbit the bar is still next to the box and clear of it ({orbited} px)"
    );
}

#[test]
fn a_3d_plot_takes_the_host_tick_spacing() {
    let draw = |spacing: Option<f64>| {
        let render_state = render_state();
        let mut harness = harness(
            &render_state,
            (480.0, 380.0),
            1.0,
            move |ui, s: &mut Scene| {
                let mut plot = Plot3D::new("ticks");
                if let Some(step) = spacing {
                    plot = plot.x_tick_spacing(step).y_tick_spacing(step);
                }
                plot.show(ui, |plot| {
                    plot.surface(Surface::new(
                        "bump",
                        s.gx.as_slice(),
                        s.gy.as_slice(),
                        s.heights.iter().map(Vec::as_slice),
                    ));
                });
            },
            scene(),
        );
        harness.run_steps(3);
        harness.render().expect("render")
    };
    let fitted = draw(None);
    let host = draw(Some(2.0));
    let ink = |image: &image::RgbaImage| {
        let text = egui::Color32::from_gray(200);
        count_color(image, text, 60)
    };
    // A step of 2 over -2..2 draws three labels on each floor axis, fewer
    // than the fit's 0.5 step.
    assert!(
        ink(&host) < ink(&fitted),
        "fewer tick labels: {} against {}",
        ink(&host),
        ink(&fitted)
    );
}

// ---- the typesetting lock ----

/// Rests the pointer at `at` until the plot settles, so that two renders
/// differ only by what the gestures between them changed.
fn rest<S>(harness: &mut Harness<'_, S>, at: egui::Pos2) {
    harness.hover_at(at);
    harness.run_steps(30);
}

/// The darkest pixel of `image` in the box around `center`: text ink.
fn ink_near(image: &image::RgbaImage, center: egui::Pos2, half: egui::Vec2) -> egui::Pos2 {
    let (x0, x1) = ((center.x - half.x) as u32, (center.x + half.x) as u32);
    let (y0, y1) = ((center.y - half.y) as u32, (center.y + half.y) as u32);
    (y0..=y1.min(image.height() - 1))
        .flat_map(|y| (x0..=x1.min(image.width() - 1)).map(move |x| (x, y)))
        // The pixel farthest from the region's corner: ink on a light or a
        // dark page.
        .max_by_key(|&(x, y)| {
            let p = image.get_pixel(x, y).0;
            let q = image.get_pixel(x0, y0).0;
            (0..3).map(|i| u32::from(p[i].abs_diff(q[i]))).sum::<u32>()
        })
        .map(|(x, y)| egui::pos2(x as f32, y as f32))
        .expect("ink")
}

struct Typeset {
    data: Data,
    edit: bool,
}

fn show_typeset(ui: &mut egui::Ui, t: &mut Typeset) {
    let data = &t.data;
    let response = Plot::new("typeset")
        .title("Title text")
        .x_axis_label("time")
        .y_axis_label("level")
        .legend(Legend::default())
        .include_y(-2.0)
        .include_y(2.0)
        .edit_decorations(t.edit)
        .show(ui, |plot_ui| {
            plot_ui.line(Line::new("signal", data.xs.as_slice(), data.ys.as_slice()).color(RED));
            plot_ui.note(Note::new("note", [3.0, -1.2], "A boxed note").fill(GREEN));
        });
    t.data.seen.record(&response);
}

/// The places a pointer can land on a rectangular plot's typesetting.
struct Places {
    title: egui::Pos2,
    legend: egui::Pos2,
    y_ticks: egui::Pos2,
    x_title: egui::Pos2,
    note: egui::Pos2,
    /// Empty plot area, away from the line.
    empty: egui::Pos2,
    /// Where the pointer rests: the chart's bottom right corner.
    corner: egui::Pos2,
}

fn typeset(edit: bool) -> (Harness<'static, Typeset>, Places, image::RgbaImage) {
    let mut harness = harness(
        &render_state(),
        (640.0, 420.0),
        1.0,
        show_typeset,
        Typeset {
            data: sine(50),
            edit,
        },
    );
    harness.run_steps(3);
    let seen = &harness.state().data.seen;
    let (rect, plot) = (seen.rect.expect("rect"), seen.plot_rect.expect("plot rect"));
    let corner = rect.max - egui::vec2(3.0, 3.0);
    let note = (to_screen(seen, [3.0, -1.2]) + egui::vec2(30.0, 10.0)).round();
    let empty = to_screen(seen, [25.0, 1.6]).round();
    rest(&mut harness, corner);
    let image = harness.render().expect("render");
    // The legend's row: its red swatch in the plot's top band, above the
    // line; the row's text is to the right of it.
    let swatch = (plot.top() as u32..plot.top() as u32 + 40)
        .flat_map(|y| (plot.center().x as u32..plot.right() as u32).map(move |x| (x, y)))
        .find(|&(x, y)| close(*image.get_pixel(x, y), RED, 110))
        .map(|(x, y)| egui::pos2(x as f32, y as f32))
        .expect("the legend's swatch");
    let places = Places {
        title: ink_near(
            &image,
            egui::pos2(rect.center().x, (rect.top() + plot.top()) / 2.0),
            egui::vec2(40.0, (plot.top() - rect.top()) / 2.0 - 2.0),
        ),
        legend: swatch + egui::vec2(30.0, 2.0),
        y_ticks: ink_near(
            &image,
            egui::pos2(plot.left() - 16.0, plot.center().y),
            egui::vec2(12.0, 60.0),
        ),
        x_title: ink_near(
            &image,
            egui::pos2(plot.center().x, rect.bottom() - 12.0),
            egui::vec2(40.0, 9.0),
        ),
        note,
        empty,
        corner,
    };
    (harness, places, image)
}

/// Rule 6, locked by default: a rectangular plot's title, legend, axes,
/// annotations and plot area take no pointer. A click on one selects
/// nothing and a drag from one pans exactly as a drag from the plot does.
#[test]
fn a_plot_locks_its_typesetting_by_default() {
    let shift = egui::vec2(40.0, 24.0);
    let primary = egui::PointerButton::Primary;

    // The reference: the same drag, started on the empty plot.
    let (mut reference, places, _) = typeset(false);
    let before = reference.state().data.seen.bounds.expect("bounds");
    drag(
        &mut reference,
        primary,
        places.empty,
        places.empty + shift,
        4,
    );
    rest(&mut reference, places.corner);
    let panned = reference.render().expect("render");
    let panned_bounds = reference.state().data.seen.bounds.expect("bounds");
    assert_ne!(before, panned_bounds, "the drag pans");
    drop(reference);

    let starts = |p: &Places| {
        [
            ("title", p.title),
            ("legend", p.legend),
            ("y tick labels", p.y_ticks),
            ("x axis title", p.x_title),
            ("note", p.note),
        ]
    };
    for (name, _) in starts(&places) {
        let (mut harness, places, baseline) = typeset(false);
        let at = starts(&places)
            .into_iter()
            .find(|(n, _)| *n == name)
            .expect("place")
            .1;
        // A click selects nothing: no selection box, no selected item.
        click(&mut harness, at);
        rest(&mut harness, places.corner);
        if name != "legend" {
            let clicked = harness.render().expect("render");
            assert!(
                baseline.as_raw() == clicked.as_raw(),
                "a click on the {name} changes nothing"
            );
        } else {
            // The legend's click still hides its item, and shows it again.
            click(&mut harness, at);
            rest(&mut harness, places.corner);
        }
        assert_eq!(harness.state().data.seen.selected_annotation, None);
        // Escape has nothing to clear.
        harness.key_press(egui::Key::Escape);
        rest(&mut harness, places.corner);
        let escaped = harness.render().expect("render");
        assert!(
            baseline.as_raw() == escaped.as_raw(),
            "Escape after a click on the {name} changes nothing"
        );
        // A drag from an axis's labels zooms that axis, as in egui_plot
        // (`allow_axis_zoom_drag`); it moves no label.
        let axis = match name {
            "y tick labels" => Some(1),
            "x axis title" => Some(0),
            _ => None,
        };
        if let Some(axis) = axis {
            let before = harness.state().data.seen.bounds.expect("bounds");
            drag(&mut harness, primary, at, at + shift, 4);
            rest(&mut harness, places.corner);
            let after = harness.state().data.seen.bounds.expect("bounds");
            let span = |b: PlotBounds, k: usize| b.max[k] - b.min[k];
            assert!(
                span(after, axis) < span(before, axis)
                    && (span(after, 1 - axis) - span(before, 1 - axis)).abs() < 1e-9,
                "a drag on the {name} zooms its axis: {before:?} -> {after:?}"
            );
            continue;
        }
        // A drag from it pans the plot as a drag from the plot does.
        drag(&mut harness, primary, at, at + shift, 4);
        rest(&mut harness, places.corner);
        let dragged = harness.render().expect("render");
        assert_eq!(
            harness.state().data.seen.bounds,
            Some(panned_bounds),
            "a drag from the {name} pans"
        );
        assert!(
            panned.as_raw() == dragged.as_raw(),
            "a drag from the {name} moves nothing but the view"
        );
        assert!(
            harness.state().data.seen.errors.is_empty(),
            "{:?}",
            harness.state().data.seen.errors
        );
    }

    // A click on the empty plot selects no plot area.
    let (mut harness, places, baseline) = typeset(false);
    click(&mut harness, places.empty);
    rest(&mut harness, places.corner);
    let clicked = harness.render().expect("render");
    assert!(
        baseline.as_raw() == clicked.as_raw(),
        "a click on the plot shows no selection box"
    );
    drop(harness);

    // The control: unlocked, the same gestures select and move.
    let (mut harness, places, baseline) = typeset(true);
    let bounds = harness.state().data.seen.bounds;
    drag(&mut harness, primary, places.title, places.title + shift, 4);
    harness.key_press(egui::Key::Escape);
    rest(&mut harness, places.corner);
    let moved = harness.render().expect("render");
    assert_eq!(
        harness.state().data.seen.bounds,
        bounds,
        "the title's drag does not pan"
    );
    assert!(baseline.as_raw() != moved.as_raw(), "the title moved");
    click(&mut harness, places.note);
    assert_eq!(
        harness.state().data.seen.selected_annotation.as_deref(),
        Some("note")
    );
    click(&mut harness, places.empty);
    rest(&mut harness, places.corner);
    let selected = harness.render().expect("render");
    assert!(
        moved.as_raw() != selected.as_raw(),
        "the plot area shows its selection"
    );
}

/// A polar plot's title, radius labels, note and plot area stay put.
#[test]
fn a_polar_plot_locks_its_typesetting_by_default() {
    let render_state = render_state();
    let mut harness = harness(&render_state, (560.0, 480.0), 1.0, show_polar, polar_data());
    harness.run_steps(3);
    let rect = harness.state().seen.rect.expect("rect");
    let plot = harness.state().seen.plot_rect.expect("plot rect");
    let corner = rect.max - egui::vec2(3.0, 3.0);
    rest(&mut harness, corner);
    let baseline = harness.render().expect("render");
    let center = plot.center();
    let radius_px = plot.width().min(plot.height()) / 2.0;
    let note = plot.min + egui::vec2(0.02 * plot.width() + 20.0, 0.02 * plot.height() + 8.0);
    assert!(note_at(&baseline, note), "the note draws");
    let places = [
        (
            "title",
            ink_near(
                &baseline,
                egui::pos2(rect.center().x, rect.top() + 14.0),
                egui::vec2(40.0, 12.0),
            ),
        ),
        (
            "radius labels",
            ink_near(
                &baseline,
                egui::pos2(center.x, center.y - 20.0 - radius_px * 0.375),
                egui::vec2(12.0, radius_px * 0.375),
            ),
        ),
        ("note", note),
        ("plot area", center + egui::vec2(6.0, 6.0)),
    ];
    for (name, at) in places {
        click(&mut harness, at);
        assert_eq!(
            harness.state().seen.selected_annotation,
            None,
            "a click on the {name} selects no annotation"
        );
        harness.key_press(egui::Key::Escape);
        drag(
            &mut harness,
            egui::PointerButton::Primary,
            at,
            at + egui::vec2(70.0, 50.0),
            5,
        );
        harness.key_press(egui::Key::Escape);
        rest(&mut harness, corner);
        let after = harness.render().expect("render");
        assert!(
            baseline.as_raw() == after.as_raw(),
            "a click and a drag on the {name} change nothing"
        );
    }
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
}

/// A pie chart's title, note, slice labels and pie area stay put, and its
/// slices still select.
#[test]
fn a_pie_chart_locks_its_typesetting_by_default() {
    let render_state = render_state();
    let mut harness = harness(
        &render_state,
        (520.0, 420.0),
        1.0,
        show_pie,
        Pie {
            sunburst: false,
            edit: false,
            dark: true,
            seen: Seen::default(),
        },
    );
    harness.run_steps(3);
    let rect = harness.state().seen.rect.expect("rect");
    let corner = rect.max - egui::vec2(3.0, 3.0);
    rest(&mut harness, corner);
    let baseline = harness.render().expect("render");
    let low = (rect.bottom() - 0.2 * rect.height()) as u32;
    let (sum, n) = (0..baseline.width())
        .flat_map(|x| (low..baseline.height()).map(move |y| (x, y)))
        .filter(|&(x, y)| close(*baseline.get_pixel(x, y), GREEN, 40))
        .fold((egui::Vec2::ZERO, 0.0), |(sum, n), (x, y)| {
            (sum + egui::vec2(x as f32, y as f32), n + 1.0)
        });
    assert!(n > 200.0, "the note draws");
    let red = centroid(&baseline, RED, 70).expect("the red slice");
    let places = [
        ("title", egui::pos2(rect.center().x, rect.top() + 36.0)),
        ("note", (sum / n).to_pos2()),
        ("pie area", rect.center() + egui::vec2(0.0, 10.0)),
        ("slice label", red),
    ];
    for (name, at) in places {
        if name != "slice label" {
            click(&mut harness, at);
            assert_eq!(harness.state().seen.selected_annotation, None);
            assert_eq!(harness.state().seen.selected, None);
        }
        drag(
            &mut harness,
            egui::PointerButton::Primary,
            at,
            at + egui::vec2(-90.0, 30.0),
            5,
        );
        rest(&mut harness, corner);
        let after = harness.render().expect("render");
        assert!(
            baseline.as_raw() == after.as_raw(),
            "a click and a drag on the {name} change nothing"
        );
    }
    // The data selection stays on.
    click(&mut harness, red);
    assert!(
        harness.state().seen.selected.is_some(),
        "a click still selects a slice"
    );
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
}

fn styled_3d(edit: bool) -> (Harness<'static, Styled3d>, egui::Pos2, image::RgbaImage) {
    let mut harness = harness(
        &render_state(),
        (560.0, 460.0),
        1.0,
        show_styled_3d,
        Styled3d {
            scene: scene(),
            edit,
            dark: true,
        },
    );
    harness.run_steps(3);
    let rect = harness.state().scene.seen.rect.expect("rect");
    let corner = rect.max - egui::vec2(3.0, 3.0);
    rest(&mut harness, corner);
    let image = harness.render().expect("render");
    (harness, corner, image)
}

/// A 3D plot's title, colour bar and note stay put: a click on one selects
/// nothing and shows no selection box, and a drag from one moves neither
/// the title nor the note (it orbits the camera, as a drag from the box
/// does, and the colour bar follows the box).
#[test]
fn a_3d_plot_locks_its_typesetting_by_default() {
    let primary = egui::PointerButton::Primary;
    let coloured = |p: &image::Rgba<u8>| {
        let [r, g, b, _] = p.0.map(i32::from);
        (r - g).abs().max((g - b).abs()).max((r - b).abs()) > 40
    };
    // The colour bar's strip: the right-most column with a long coloured
    // run.
    let strip = |image: &image::RgbaImage| {
        (0..image.width()).rev().find(|&x| {
            (0..image.height())
                .filter(|&y| coloured(image.get_pixel(x, y)))
                .count()
                > 100
        })
    };
    // The title's band: the rows above the box.
    let title_band =
        |image: &image::RgbaImage| image.as_raw()[..(40 * image.width() * 4) as usize].to_vec();
    let places = |harness: &Harness<'_, Styled3d>, image: &image::RgbaImage| {
        let rect = harness.state().scene.seen.rect.expect("rect");
        let plot = harness.state().scene.seen.plot_rect.expect("plot rect");
        [
            ("title", egui::pos2(rect.center().x, rect.top() + 16.0)),
            (
                "colour bar",
                egui::pos2(
                    strip(image).expect("the colour bar") as f32 - 2.0,
                    plot.center().y,
                ),
            ),
            ("note", centroid(image, GREEN, 40).expect("the note")),
        ]
    };
    let (harness, _, baseline) = styled_3d(false);
    let names = places(&harness, &baseline).map(|(name, _)| name);
    drop(harness);
    for name in names {
        let (mut harness, corner, baseline) = styled_3d(false);
        let at = places(&harness, &baseline)
            .into_iter()
            .find(|(n, _)| *n == name)
            .expect("place")
            .1;
        let note = centroid(&baseline, GREEN, 40).expect("the note");
        click(&mut harness, at);
        assert_eq!(
            harness.state().scene.seen.selected_annotation,
            None,
            "a click on the {name} selects no annotation"
        );
        harness.key_press(egui::Key::Escape);
        rest(&mut harness, corner);
        let clicked = harness.render().expect("render");
        assert!(
            baseline.as_raw() == clicked.as_raw(),
            "a click on the {name} changes nothing"
        );
        drag(&mut harness, primary, at, at + egui::vec2(60.0, 30.0), 4);
        rest(&mut harness, corner);
        let after = harness.render().expect("render");
        assert!(
            title_band(&baseline) == title_band(&after),
            "after the {name}: the title stays"
        );
        let moved = centroid(&after, GREEN, 40).expect("the note");
        assert!(
            (moved - note).length() < 1.0,
            "after the {name}: the note stays ({note:?} -> {moved:?})"
        );
        assert!(
            harness.state().scene.seen.errors.is_empty(),
            "{:?}",
            harness.state().scene.seen.errors
        );
    }

    // The control: unlocked, a drag from the title moves it.
    let (mut harness, corner, baseline) = styled_3d(true);
    let title = places(&harness, &baseline)[0].1;
    drag(
        &mut harness,
        primary,
        title,
        title + egui::vec2(-150.0, 0.0),
        5,
    );
    rest(&mut harness, corner);
    let moved = harness.render().expect("render");
    assert!(
        title_band(&baseline) != title_band(&moved),
        "the unlocked title moved"
    );
}

/// A live plot's plot area and tick labels stay put.
#[test]
fn a_live_plot_locks_its_typesetting_by_default() {
    let render_state = render_state();
    let mut state = live(400);
    state.window = vec![0.2; 400];
    let mut harness = harness(&render_state, (480.0, 320.0), 1.0, show_live, state);
    harness.run_steps(3);
    let rect = harness.state().seen.rect.expect("rect");
    let plot = harness.state().seen.plot_rect.expect("plot rect");
    let corner = rect.max - egui::vec2(3.0, 3.0);
    rest(&mut harness, corner);
    let baseline = harness.render().expect("render");
    // A click on the empty plot selects no plot area, and neither does one
    // on the tick labels.
    let ticks = ink_near(
        &baseline,
        egui::pos2(plot.left() - 16.0, plot.center().y),
        egui::vec2(12.0, 60.0),
    );
    for at in [egui::pos2(plot.center().x, plot.top() + 20.0), ticks] {
        click(&mut harness, at);
        harness.key_press(egui::Key::Escape);
        rest(&mut harness, corner);
        let clicked = harness.render().expect("render");
        assert!(
            baseline.as_raw() == clicked.as_raw(),
            "a click at {at:?} changes nothing"
        );
    }
    // A drag on the plot's right edge resizes nothing.
    let edge = egui::pos2(plot.right(), plot.center().y);
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        edge,
        edge + egui::vec2(-80.0, 0.0),
        4,
    );
    assert_eq!(
        harness.state().seen.plot_rect,
        Some(plot),
        "the plot area kept its size"
    );
    assert!(
        harness.state().seen.errors.is_empty(),
        "{:?}",
        harness.state().seen.errors
    );
}

/// A live plot's x navigation stays inside what the host lent: a zoom out
/// stops at the retained history, a pan back at its oldest sample, and a
/// pan back that has nowhere to go leaves the plot following.
#[test]
fn a_live_plot_navigates_only_inside_its_source() {
    let render_state = render_state();
    let mut harness = harness(&render_state, (480.0, 320.0), 1.0, show_live, live(4000));
    harness.run_steps(3);
    let rect = harness.state().seen.plot_rect.expect("plot rect");
    let extent = |live: &Live| {
        let oldest = live.start;
        (
            oldest,
            oldest + (live.window.len() - 1) as f64 * live.interval,
        )
    };

    // The view already shows all of it: a pan back has nowhere to go.
    let fitted = harness.state().seen.bounds.expect("bounds");
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        rect.center(),
        rect.center() + egui::vec2(120.0, 0.0),
        6,
    );
    let (oldest, newest) = extent(harness.state());
    let held = harness.state().seen.bounds.expect("bounds");
    assert!(
        held.min[0] >= oldest - 1e-9 && (held.max[0] - fitted.max[0]).abs() < 1e-9,
        "the window stays on the source: {fitted:?} -> {held:?} for [{oldest}, {newest}]"
    );
    assert_eq!(
        harness.state().seen.following,
        Some(true),
        "a pan back with no history leaves it live"
    );

    // A zoom in, then a far zoom out: the span stops at the source's.
    harness.hover_at(rect.center());
    harness.step();
    harness.event(egui::Event::Zoom(4.0));
    harness.run_steps(2);
    for _ in 0..6 {
        harness.event(egui::Event::Zoom(0.25));
        harness.run_steps(2);
    }
    let (oldest, newest) = extent(harness.state());
    let out = harness.state().seen.bounds.expect("bounds");
    assert!(
        out.min[0] >= oldest - 1e-9 && out.max[0] <= newest + 1e-9,
        "a zoom out stops at the history: {out:?} for [{oldest}, {newest}]"
    );
    assert!(
        out.max[0] - out.min[0] > 0.99 * (newest - oldest),
        "and shows all of it: {out:?}"
    );

    // Zoomed in to a quarter, a far pan back stops at the oldest sample.
    harness.event(egui::Event::Zoom(4.0));
    harness.run_steps(2);
    for _ in 0..8 {
        drag(
            &mut harness,
            egui::PointerButton::Primary,
            rect.center() - egui::vec2(150.0, 0.0),
            rect.center() + egui::vec2(150.0, 0.0),
            6,
        );
    }
    let (oldest, _) = extent(harness.state());
    let back = harness.state().seen.bounds.expect("bounds");
    assert_eq!(harness.state().seen.following, Some(false), "paused");
    assert!(
        (back.min[0] - oldest).abs() < 1e-9,
        "a pan back stops at the oldest sample: {back:?} for {oldest}"
    );
    let image = harness.render().expect("render");
    assert!(count_color(&image, RED, 40) > 100, "the line draws");
    no_errors(&harness, "navigating inside the source");
}

/// The gallery's heatmap and radar chart, set up as the gallery sets them
/// up, stay locked: a click on the heatmap's colour bar or on the radar's
/// plot area shows no selection box, and a drag from where a selected
/// element's resize handle would be resizes nothing.
#[test]
fn the_gallery_heatmap_and_radar_lock_their_typesetting_by_default() {
    struct Gallery {
        radar: bool,
        seen: Seen,
    }
    let hx: Vec<f64> = (0..48).map(f64::from).collect();
    let hy: Vec<f64> = (0..32).map(f64::from).collect();
    let field: Vec<Vec<f64>> = hx
        .iter()
        .map(|x| {
            hy.iter()
                .map(|y| ((x * 0.2).sin() * (y * 0.25).cos() + 0.02 * x).tanh())
                .collect()
        })
        .collect();
    let model_a = [8.0, 6.5, 7.0, 4.5, 9.0, 6.0];
    let model_b = [5.5, 9.0, 4.5, 8.0, 5.0, 7.5];
    let style = FiggyStyle::from_visuals(&egui::Visuals::dark());
    for radar in [false, true] {
        let (hx, hy, field, style) = (hx.clone(), hy.clone(), field.clone(), style.clone());
        let mut harness = harness(
            &render_state(),
            (460.0, 340.0),
            1.0,
            move |ui, g: &mut Gallery| {
                let (width, height) = (440.0, 320.0);
                let response = if g.radar {
                    RadarChart::new("radar")
                        .title("Radar")
                        .radius_label_angle(-60.0)
                        .skip_inner_radius_labels(3)
                        .categories(["Speed", "Power", "Range", "Cost", "Comfort", "Safety"])
                        .range(0.0..=10.0)
                        .legend(Legend::default())
                        .width(width)
                        .height(height)
                        .style(style.clone())
                        .show(ui, |radar| {
                            radar.polygon(RadarPolygon::new("Model A", model_a.as_slice()));
                            radar.polygon(RadarPolygon::new("Model B", model_b.as_slice()));
                        })
                } else {
                    Plot::new("heatmap")
                        .title("Heatmap")
                        .width(width)
                        .height(height)
                        .style(style.clone())
                        .show(ui, |plot_ui| {
                            plot_ui.heatmap(Heatmap::new(
                                "field",
                                hx.as_slice(),
                                hy.as_slice(),
                                field.iter().map(Vec::as_slice),
                            ));
                        })
                };
                g.seen.record(&response);
            },
            Gallery {
                radar,
                seen: Seen::default(),
            },
        );
        harness.run_steps(3);
        let rect = harness.state().seen.rect.expect("rect");
        let plot = harness.state().seen.plot_rect.expect("plot rect");
        let corner = rect.max - egui::vec2(3.0, 3.0);
        rest(&mut harness, corner);
        let baseline = harness.render().expect("render");
        let (name, at, handle) = if radar {
            // The plot area, inside its rectangle and outside the polygons;
            // its bottom right corner is where its handle would be.
            (
                "radar plot area",
                plot.min + egui::vec2(6.0, 6.0),
                plot.max - egui::vec2(1.0, 1.0),
            )
        } else {
            // The colour bar: the right-most column with a long coloured
            // run; its top end is where a handle would be.
            let coloured = |p: &image::Rgba<u8>| {
                let [r, g, b, _] = p.0.map(i32::from);
                (r - g).abs().max((g - b).abs()).max((r - b).abs()) > 40
            };
            let x = (plot.right() as u32..baseline.width())
                .rev()
                .find(|&x| {
                    (0..baseline.height())
                        .filter(|&y| coloured(baseline.get_pixel(x, y)))
                        .count()
                        > 80
                })
                .expect("the colour bar");
            let top = (0..baseline.height())
                .find(|&y| coloured(baseline.get_pixel(x, y)))
                .expect("the colour bar's top");
            (
                "heatmap colour bar",
                egui::pos2(x as f32 - 2.0, plot.center().y),
                egui::pos2(x as f32 - 2.0, top as f32),
            )
        };
        click(&mut harness, at);
        rest(&mut harness, corner);
        let clicked = harness.render().expect("render");
        assert!(
            baseline.as_raw() == clicked.as_raw(),
            "a click on the {name} shows no selection box"
        );
        for (from, shift) in [
            (at, egui::vec2(-80.0, 40.0)),
            (handle, egui::vec2(-60.0, 60.0)),
        ] {
            drag(
                &mut harness,
                egui::PointerButton::Primary,
                from,
                from + shift,
                5,
            );
            harness.key_press(egui::Key::Escape);
            rest(&mut harness, corner);
            assert_eq!(
                harness.state().seen.plot_rect,
                Some(plot),
                "a drag on the {name} resizes nothing"
            );
        }
        if radar {
            let dragged = harness.render().expect("render");
            assert!(
                baseline.as_raw() == dragged.as_raw(),
                "a drag on the radar moves nothing"
            );
        }
        assert!(
            harness.state().seen.errors.is_empty(),
            "{:?}",
            harness.state().seen.errors
        );
    }
}

/// A plot fed by a wrapped `MonotonicBuffer` draws what a plot fed the
/// same samples as plain slices draws: first, after pushes merged as
/// appends past the cap, and zoomed and panned across the ring's wrap
/// point.
#[test]
fn a_buffer_draws_as_its_samples_do_across_the_wrap() {
    struct Fed {
        buffer: egui_figure::MonotonicBuffer<f32>,
        /// The same samples, every one pushed so far.
        all: Vec<f32>,
        slices: bool,
        seen: Seen,
    }
    const CAP: usize = 3000;
    let show = |ui: &mut egui::Ui, fed: &mut Fed| {
        let kept = &fed.all[fed.all.len() - fed.buffer.len()..];
        let channels = [kept];
        let source = MonotonicSlices::new(fed.buffer.start(), 1e-3, &channels);
        let fresh = [&fed.all[fed.all.len() - fed.buffer.fresh()..]];
        let appended = MonotonicSlices::new(0.0, 1e-3, &fresh);
        let group = if fed.slices {
            // The same append the buffer makes, from plain slices.
            let group = MonotonicGroup::new("daq", &source).revision(fed.buffer.revision());
            if fed.buffer.fresh() > 0 {
                group.appended(&appended)
            } else {
                group
            }
        } else {
            MonotonicGroup::from_buffer("daq", &fed.buffer)
        };
        let response = MonotonicPlot::new("fed")
            .style(FiggyStyle::from_visuals(&egui::Visuals::dark()))
            .show(ui, |plot_ui| {
                plot_ui.group(group.line(MonotonicLine::new("ch0").color(RED).width(2.0)));
            });
        fed.seen.record(&response);
    };
    let push = |fed: &mut Fed, n: usize| {
        let from = fed.all.len();
        let chunk = wave(n, from);
        fed.buffer.push(&[chunk.as_slice()]).expect("push");
        fed.all.extend_from_slice(&chunk);
    };
    let mut images = Vec::new();
    for slices in [false, true] {
        let mut fed = Fed {
            buffer: egui_figure::MonotonicBuffer::new(1, 0.0, 1e-3).retain(CAP),
            all: Vec::new(),
            slices,
            seen: Seen::default(),
        };
        push(&mut fed, 2000);
        let mut harness = harness(&render_state(), (480.0, 320.0), 1.0, show, fed);
        harness.run_steps(3);
        let mut shots = vec![harness.render().expect("render")];
        // Pushes one frame each, past the cap: the ring wraps.
        for _ in 0..30 {
            push(harness.state_mut(), 70);
            harness.step();
        }
        assert_eq!(harness.state().buffer.len(), CAP);
        assert!(harness.state().buffer.pushed() > CAP as u64, "wrapped");
        harness.run_steps(2);
        shots.push(harness.render().expect("render"));
        // Zoomed in on the oldest samples and panned across the wrap point.
        let rect = harness.state().seen.plot_rect.expect("plot rect");
        harness.hover_at(rect.center());
        harness.step();
        harness.event(egui::Event::Zoom(3.0));
        harness.run_steps(2);
        for _ in 0..3 {
            drag(
                &mut harness,
                egui::PointerButton::Primary,
                rect.center(),
                rect.center() + egui::vec2(140.0, 0.0),
                4,
            );
        }
        rest(&mut harness, rect.max - egui::vec2(2.0, 2.0));
        shots.push(harness.render().expect("render"));
        no_errors_in(&harness.state().seen);
        images.push(shots);
    }
    for (k, (buffer, slices)) in images[0].iter().zip(&images[1]).enumerate() {
        assert!(
            count_color(buffer, RED, 40) > 100,
            "shot {k}: the line draws"
        );
        assert!(
            buffer.as_raw() == slices.as_raw(),
            "shot {k}: the buffer draws as the slices do"
        );
    }
}

fn no_errors_in(seen: &Seen) {
    assert!(seen.errors.is_empty(), "{:?}", seen.errors);
}

/// Twenty thousand candles in 600 px are summarised: they draw, a click
/// reports the host rows of the period it hit, and a zoom in far enough
/// draws the host's own candles again.
#[test]
fn narrow_candles_are_summarised_into_periods() {
    let mut harness = harness(
        &render_state(),
        (640.0, 400.0),
        1.0,
        |ui, m: &mut Market| {
            let response = Plot::new("candles").show(ui, |plot_ui| {
                plot_ui.candles(
                    Candles::new(
                        "price",
                        m.t.as_slice(),
                        m.open.as_slice(),
                        m.high.as_slice(),
                        m.low.as_slice(),
                        m.close.as_slice(),
                    )
                    .up_color(GREEN)
                    .down_color(RED),
                );
            });
            m.seen.record(&response);
        },
        market(20_000),
    );
    harness.run_steps(4);
    let image = harness.render().expect("render");
    no_errors_in(&harness.state().seen);
    assert!(count_color(&image, GREEN, 60) > 300, "the summary draws");
    if let Ok(dir) = std::env::var("FIGGY_CAPTURE_DIR") {
        image
            .save(format!("{dir}/candles-summary.png"))
            .expect("save");
    }
    let m = harness.state();
    let at = to_screen(&m.seen, [10_000.0, m.open[10_000]]);
    // The level: bodies of at least 3 px out of 0.7 of a period.
    let plot = m.seen.plot_rect.expect("plot rect");
    let bounds = m.seen.bounds.expect("bounds");
    let candle_px = 0.7 * f64::from(plot.width()) / (bounds.max[0] - bounds.min[0]);
    let level = (3.0 / candle_px).log2().ceil();
    let period = 2f64.powf(level) as usize;
    click(&mut harness, at);
    match &harness.state().seen.selected {
        Some(DataIndex::Range { first, last, .. }) => {
            assert_eq!(last - first + 1, period, "a whole period: {first}..={last}");
            assert_eq!(first % period, 0, "aligned to the first candle");
            assert!(
                (first.saturating_sub(2 * period)..last + 2 * period).contains(&10_000),
                "near the click: {first}..={last}"
            );
        }
        other => panic!("a summary candle, got {other:?}"),
    }
    // Zoomed in to a few dozen candles: the host's own again.
    harness.hover_at(at);
    harness.step();
    for _ in 0..2 {
        harness.event(egui::Event::Zoom(16.0));
        harness.run_steps(2);
    }
    let m = harness.state();
    let bounds = m.seen.bounds.expect("bounds");
    assert!(
        bounds.max[0] - bounds.min[0] < 100.0,
        "zoomed in: {bounds:?}"
    );
    // A candle in view whose body crosses the middle of the y range.
    let y = 0.5 * (bounds.min[1] + bounds.max[1]);
    let row = (bounds.min[0].ceil() as usize + 2..bounds.max[0] as usize - 2)
        .find(|&i| m.open[i].min(m.close[i]) < y && y < m.open[i].max(m.close[i]))
        .expect("a candle across the middle");
    let at = to_screen(&m.seen, [row as f64, y]);
    click(&mut harness, at);
    match &harness.state().seen.selected {
        Some(DataIndex::Bin { index, .. }) => assert_eq!(*index, row),
        other => panic!("candle {row}, got {other:?}"),
    }
    no_errors_in(&harness.state().seen);
}

// ---- per-axis zoom and the toolbox ----

struct Tooled {
    data: Data,
    zoom: [bool; 2],
}

fn show_tooled(ui: &mut egui::Ui, t: &mut Tooled) {
    let data = &t.data;
    let response = Plot::new("tooled")
        .title("Tools")
        .x_axis_label("x")
        .y_axis_label("y")
        .toolbox(true)
        .allow_zoom(t.zoom)
        .show(ui, |plot_ui| {
            plot_ui.line(Line::new("signal", data.xs.as_slice(), data.ys.as_slice()).color(RED));
        });
    t.data.seen.record(&response);
}

fn tooled(zoom: [bool; 2]) -> Harness<'static, Tooled> {
    let mut harness = harness(
        &render_state(),
        (560.0, 380.0),
        1.0,
        show_tooled,
        Tooled {
            data: sine(60),
            zoom,
        },
    );
    harness.run_steps(3);
    harness
}

/// Which axes moved from `before` to the bounds shown now.
fn moved(harness: &Harness<'_, Tooled>, before: PlotBounds) -> [bool; 2] {
    let after = harness.state().data.seen.bounds.expect("bounds");
    [
        (after.min[0] - before.min[0]).abs() + (after.max[0] - before.max[0]).abs() > 1e-9,
        (after.min[1] - before.min[1]).abs() + (after.max[1] - before.max[1]).abs() > 1e-9,
    ]
}

/// A zoom with `modifiers` held, at `at`.
fn zoom_at<S>(harness: &mut Harness<'_, S>, at: egui::Pos2, modifiers: egui::Modifiers) {
    harness.hover_at(at);
    harness.step();
    harness.event(egui::Event::ModifiersChanged(modifiers));
    harness.event(egui::Event::Zoom(1.5));
    harness.run_steps(2);
    harness.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    harness.step();
}

/// Ctrl + scroll zooms both axes inside the plot, one over an axis's tick
/// labels, x only with Shift and y only with Alt; `allow_zoom([x, y])`
/// limits it to the axes it names.
#[test]
fn a_zoom_moves_only_the_axes_it_names() {
    let cases = [
        (
            "inside",
            [true, true],
            egui::Modifiers::NONE,
            None,
            [true, true],
        ),
        (
            "Shift",
            [true, true],
            egui::Modifiers::SHIFT,
            None,
            [true, false],
        ),
        (
            "Alt",
            [true, true],
            egui::Modifiers::ALT,
            None,
            [false, true],
        ),
        (
            "x tick labels",
            [true, true],
            egui::Modifiers::NONE,
            Some(0),
            [true, false],
        ),
        (
            "y tick labels",
            [true, true],
            egui::Modifiers::NONE,
            Some(1),
            [false, true],
        ),
        (
            "allow_zoom x",
            [true, false],
            egui::Modifiers::NONE,
            None,
            [true, false],
        ),
        (
            "allow_zoom y",
            [false, true],
            egui::Modifiers::NONE,
            None,
            [false, true],
        ),
    ];
    for (name, allow, modifiers, strip, expected) in cases {
        let mut harness = tooled(allow);
        let plot = harness.state().data.seen.plot_rect.expect("plot rect");
        let at = match strip {
            Some(0) => egui::pos2(plot.center().x, plot.bottom() + 8.0),
            Some(_) => egui::pos2(plot.left() - 10.0, plot.center().y),
            None => plot.center(),
        };
        let before = harness.state().data.seen.bounds.expect("bounds");
        zoom_at(&mut harness, at, modifiers);
        assert_eq!(moved(&harness, before), expected, "{name}");
        no_errors_in(&harness.state().data.seen);
    }
}

/// The toolbox's tools decide what a primary drag does: X and Y zoom one
/// axis to the dragged span, Box both, Pan pans; Fit returns to the
/// automatic bounds.
#[test]
fn the_toolbox_chooses_what_a_drag_does() {
    let mut harness = tooled([true, true]);
    let rect = harness.state().data.seen.rect.expect("rect");
    let plot = harness.state().data.seen.plot_rect.expect("plot rect");
    let fitted = harness.state().data.seen.bounds.expect("bounds");
    let image = harness.render().expect("render");
    if let Ok(dir) = std::env::var("FIGGY_CAPTURE_DIR") {
        image.save(format!("{dir}/toolbox.png")).expect("save");
    }
    // The tools, found by their accessible names.
    let _ = rect;
    let tool = |harness: &Harness<'_, Tooled>, label: &str| {
        use egui_kittest::kittest::Queryable as _;
        harness.get_by_label(label).rect().center()
    };
    let (fit, ytool, xtool, boxtool, pan) = (
        tool(&harness, "Fit"),
        tool(&harness, "Y"),
        tool(&harness, "X"),
        tool(&harness, "Box"),
        tool(&harness, "Pan"),
    );
    let from = plot.center() - egui::vec2(60.0, 40.0);
    let to = plot.center() + egui::vec2(50.0, 30.0);
    let primary = egui::PointerButton::Primary;
    for (name, button, expected) in [
        ("X", xtool, [true, false]),
        ("Y", ytool, [false, true]),
        ("Box", boxtool, [true, true]),
    ] {
        click(&mut harness, fit);
        harness.run_steps(2);
        assert!(
            moved(&harness, fitted) == [false, false],
            "Fit returns to the fitted bounds"
        );
        click(&mut harness, button);
        let before = harness.state().data.seen.bounds.expect("bounds");
        drag(&mut harness, primary, from, to, 5);
        harness.run_steps(2);
        assert_eq!(moved(&harness, before), expected, "{name}");
        let after = harness.state().data.seen.bounds.expect("bounds");
        if expected[0] {
            assert!(
                after.max[0] - after.min[0] < before.max[0] - before.min[0],
                "{name} zooms in x"
            );
        }
    }
    // Pan: a drag pans again.
    click(&mut harness, pan);
    let before = harness.state().data.seen.bounds.expect("bounds");
    drag(&mut harness, primary, from, to, 5);
    harness.run_steps(2);
    let after = harness.state().data.seen.bounds.expect("bounds");
    assert!(
        ((after.max[0] - after.min[0]) - (before.max[0] - before.min[0])).abs() < 1e-9
            && after.min[0] < before.min[0],
        "Pan keeps the span and moves back: {before:?} -> {after:?}"
    );
    no_errors_in(&harness.state().data.seen);
}

/// A live plot keeps following through a y-only zoom (Ctrl + Alt + scroll).
#[test]
fn a_live_plot_keeps_following_through_a_y_only_zoom() {
    let mut harness = harness(&render_state(), (480.0, 320.0), 1.0, show_live, live(4000));
    harness.run_steps(3);
    let plot = harness.state().seen.plot_rect.expect("plot rect");
    let before = harness.state().seen.bounds.expect("bounds");
    zoom_at(&mut harness, plot.center(), egui::Modifiers::ALT);
    let after = harness.state().seen.bounds.expect("bounds");
    assert_eq!(before.x(), after.x(), "x stays");
    assert_ne!(before.y(), after.y(), "y zooms");
    assert_eq!(harness.state().seen.following, Some(true), "still live");
    for _ in 0..5 {
        arrive(&mut harness, 40);
    }
    let slid = harness.state().seen.bounds.expect("bounds");
    assert!(slid.max[0] > after.max[0], "and it slides");
    no_errors(&harness, "y-only zoom");
}

// ---- configurable input (#596) ----

/// A plot whose drag actions, zoom modifiers and input policy the test
/// sets, optionally inside a vertical `ScrollArea` with room above and
/// below it.
struct Configured {
    data: Data,
    primary: DragAction,
    secondary: DragAction,
    modifiers: Option<ZoomModifiers>,
    policy: InputPolicy,
    scroll: [bool; 2],
    in_scroll_area: bool,
    /// The scroll area's offset after the last frame.
    offset: f32,
    primary_drag: Option<DragAction>,
    interaction: Option<egui_figure::Interaction>,
}

fn configured() -> Configured {
    Configured {
        data: sine(60),
        primary: DragAction::Pan,
        secondary: DragAction::BoxZoom,
        modifiers: None,
        policy: InputPolicy::default(),
        scroll: [true, true],
        in_scroll_area: false,
        offset: 0.0,
        primary_drag: None,
        interaction: None,
    }
}

fn show_configured(ui: &mut egui::Ui, c: &mut Configured) {
    let plot = |ui: &mut egui::Ui, c: &mut Configured| {
        let data = &c.data;
        let mut plot = Plot::new("configured")
            .height(260.0)
            .primary_drag(c.primary)
            .secondary_drag(c.secondary)
            .input_policy(c.policy)
            .allow_scroll(c.scroll);
        if let Some(modifiers) = c.modifiers {
            plot = plot.zoom_modifiers(modifiers);
        }
        let response = plot.show(ui, |plot_ui| {
            plot_ui.line(Line::new("signal", data.xs.as_slice(), data.ys.as_slice()).color(RED));
        });
        c.primary_drag = Some(response.primary_drag);
        c.interaction = Some(response.interaction);
        c.data.seen.record(&response);
    };
    if c.in_scroll_area {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add_space(200.0);
            plot(ui, c);
            ui.add_space(800.0);
        });
        // The page's scroll moves the plot on screen.
        c.offset = -c.data.seen.rect.map_or(0.0, |rect| rect.top());
    } else {
        plot(ui, c);
    }
}

fn configured_harness(c: Configured) -> Harness<'static, Configured> {
    let mut harness = harness(&render_state(), (520.0, 420.0), 1.0, show_configured, c);
    harness.run_steps(3);
    harness
}

fn bounds_of(harness: &Harness<'_, Configured>) -> PlotBounds {
    harness.state().data.seen.bounds.expect("bounds")
}

fn axes_moved(before: PlotBounds, after: PlotBounds) -> [bool; 2] {
    [
        (after.min[0] - before.min[0]).abs() + (after.max[0] - before.max[0]).abs() > 1e-9,
        (after.min[1] - before.min[1]).abs() + (after.max[1] - before.max[1]).abs() > 1e-9,
    ]
}

/// A wheel turn with `modifiers` held, at `at`, run until egui's smoothed
/// scroll has spent it.
fn wheel<S>(
    harness: &mut Harness<'_, S>,
    at: egui::Pos2,
    delta: egui::Vec2,
    modifiers: egui::Modifiers,
) {
    harness.hover_at(at);
    harness.step();
    harness.event(egui::Event::ModifiersChanged(modifiers));
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers,
    });
    harness.run_steps(12);
    harness.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    harness.step();
}

/// Every drag action on each button moves exactly the axes it names.
#[test]
fn each_drag_action_on_each_button_moves_only_its_axes() {
    let actions = [
        (DragAction::Pan, [true, true]),
        (DragAction::BoxZoom, [true, true]),
        (DragAction::ZoomX, [true, false]),
        (DragAction::ZoomY, [false, true]),
        (DragAction::None, [false, false]),
    ];
    for button in [egui::PointerButton::Primary, egui::PointerButton::Secondary] {
        for (action, expected) in actions {
            let mut c = configured();
            match button {
                egui::PointerButton::Primary => c.primary = action,
                _ => c.secondary = action,
            }
            let mut harness = configured_harness(c);
            let plot = harness.state().data.seen.plot_rect.expect("plot rect");
            let before = bounds_of(&harness);
            let (from, to) = (
                plot.center() - egui::vec2(60.0, 40.0),
                plot.center() + egui::vec2(50.0, 30.0),
            );
            drag(&mut harness, button, from, to, 5);
            harness.run_steps(2);
            let after = bounds_of(&harness);
            assert_eq!(
                axes_moved(before, after),
                expected,
                "{action:?} on {button:?}: {before:?} -> {after:?}"
            );
            if matches!(action, DragAction::BoxZoom | DragAction::ZoomX) {
                assert!(
                    after.max[0] - after.min[0] < before.max[0] - before.min[0],
                    "{action:?} on {button:?} zooms in"
                );
            }
            if action == DragAction::Pan {
                assert!(
                    ((after.max[0] - after.min[0]) - (before.max[0] - before.min[0])).abs() < 1e-9,
                    "a pan keeps the span"
                );
            }
            no_errors_in(&harness.state().data.seen);
        }
    }
}

/// The widget's own zoom modifiers replace egui's: Alt + wheel zooms,
/// Alt + Shift + wheel zooms x alone, and Ctrl + wheel (egui's zoom) does
/// not zoom.
#[test]
fn a_widgets_zoom_modifiers_override_eguis() {
    let modifiers = ZoomModifiers::new(egui::Modifiers::ALT).x_only(egui::Modifiers::SHIFT);
    let cases = [
        ("Alt", egui::Modifiers::ALT, [true, true]),
        (
            "Alt + Shift",
            egui::Modifiers::ALT | egui::Modifiers::SHIFT,
            [true, false],
        ),
        ("Ctrl", egui::Modifiers::CTRL, [false, false]),
    ];
    for (name, held, expected) in cases {
        let mut c = configured();
        c.modifiers = Some(modifiers);
        // Scroll off: only a zoom may move the view.
        c.policy = InputPolicy::default().scroll(Propagation::PassThrough);
        let mut harness = configured_harness(c);
        let plot = harness.state().data.seen.plot_rect.expect("plot rect");
        let before = bounds_of(&harness);
        wheel(&mut harness, plot.center(), egui::vec2(0.0, 60.0), held);
        assert_eq!(axes_moved(before, bounds_of(&harness)), expected, "{name}");
    }
    // Without them, egui's Ctrl zooms as before.
    let mut c = configured();
    c.policy = InputPolicy::default().scroll(Propagation::PassThrough);
    let mut harness = configured_harness(c);
    let plot = harness.state().data.seen.plot_rect.expect("plot rect");
    let before = bounds_of(&harness);
    wheel(
        &mut harness,
        plot.center(),
        egui::vec2(0.0, 60.0),
        egui::Modifiers::CTRL,
    );
    assert_eq!(
        axes_moved(before, bounds_of(&harness)),
        [true, true],
        "egui's Ctrl"
    );
}

/// The primary drag action set from code takes effect, is reported, and
/// returns to the builder's on reset.
#[test]
fn the_primary_drag_set_from_code_takes_effect() {
    let mut harness = configured_harness(configured());
    assert_eq!(harness.state().primary_drag, Some(DragAction::Pan));
    let id = harness.state().data.seen.id.expect("id");
    let ctx = harness.ctx.clone();
    Plot::set_primary_drag(&ctx, id, DragAction::ZoomX);
    harness.step();
    assert_eq!(harness.state().primary_drag, Some(DragAction::ZoomX));
    assert!(
        harness.state().interaction.expect("reported").tool_changed,
        "the change is reported"
    );
    let plot = harness.state().data.seen.plot_rect.expect("plot rect");
    let before = bounds_of(&harness);
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        plot.center() - egui::vec2(60.0, 40.0),
        plot.center() + egui::vec2(50.0, 30.0),
        5,
    );
    harness.run_steps(2);
    assert_eq!(
        axes_moved(before, bounds_of(&harness)),
        [true, false],
        "x only"
    );
    Plot::reset_primary_drag(&ctx, id);
    harness.step();
    assert_eq!(harness.state().primary_drag, Some(DragAction::Pan));
}

/// Inside a `ScrollArea`: with the scroll passed through the page scrolls
/// and the plot stays; consumed when used, the plot pans and the page
/// stays; and a scroll on an axis the plot cannot move goes to the page.
#[test]
fn a_plot_in_a_scroll_area_takes_the_wheel_only_as_its_policy_says() {
    let cases = [
        (
            "PassThrough",
            Propagation::PassThrough,
            [true, true],
            true,
            false,
        ),
        (
            "ConsumeWhenUsed",
            Propagation::ConsumeWhenUsed,
            [true, true],
            false,
            true,
        ),
        (
            "disabled y",
            Propagation::ConsumeWhenUsed,
            [true, false],
            true,
            false,
        ),
        (
            "AlwaysConsume, disabled y",
            Propagation::AlwaysConsume,
            [true, false],
            false,
            false,
        ),
    ];
    for (name, propagation, scroll, page_scrolls, plot_moves) in cases {
        let mut c = configured();
        c.in_scroll_area = true;
        c.scroll = scroll;
        c.policy = InputPolicy::default().scroll(propagation);
        let mut harness = configured_harness(c);
        // Scroll the page so the plot is in view, then rest.
        let plot = harness.state().data.seen.plot_rect.expect("plot rect");
        let (offset, before) = (harness.state().offset, bounds_of(&harness));
        wheel(
            &mut harness,
            plot.center(),
            egui::vec2(0.0, -80.0),
            egui::Modifiers::NONE,
        );
        let scrolled = harness.state().offset - offset;
        let moved = axes_moved(before, bounds_of(&harness));
        assert_eq!(
            scrolled.abs() > 1.0,
            page_scrolls,
            "{name}: the page scrolled by {scrolled}"
        );
        assert_eq!(moved[1], plot_moves, "{name}: the plot moved {moved:?}");
        no_errors_in(&harness.state().data.seen);
    }
}

// ---- input as a person uses it ----

/// A drag on an axis's tick labels zooms that axis, as in egui_plot: right
/// on the x labels zooms x in, the other axis stays; with
/// `allow_axis_zoom_drag(false)` the drag pans as one on the plot does.
#[test]
fn a_drag_on_an_axiss_tick_labels_zooms_that_axis() {
    let mut harness = configured_harness(configured());
    let plot = harness.state().data.seen.plot_rect.expect("plot rect");
    let before = bounds_of(&harness);
    let from = egui::pos2(plot.center().x, plot.bottom() + 10.0);
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        from,
        from + egui::vec2(80.0, 0.0),
        6,
    );
    let after = bounds_of(&harness);
    assert_eq!(axes_moved(before, after), [true, false], "x only");
    assert!(
        after.max[0] - after.min[0] < before.max[0] - before.min[0],
        "a drag to the right zooms in: {before:?} -> {after:?}"
    );
    // The y labels: a drag down zooms y in.
    double_click(&mut harness, plot.center());
    harness.run_steps(30);
    let before = bounds_of(&harness);
    let from = egui::pos2(plot.left() - 12.0, plot.center().y);
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        from,
        from + egui::vec2(0.0, 60.0),
        6,
    );
    let after = bounds_of(&harness);
    assert_eq!(axes_moved(before, after), [false, true], "y only");
    assert!(after.max[1] - after.min[1] < before.max[1] - before.min[1]);
    no_errors_in(&harness.state().data.seen);
}

/// A zoom on the widget's own modifiers does not pan with the rest of
/// egui's smoothed wheel, during the turn or after the modifier is let go.
#[test]
fn a_custom_modifier_zoom_does_not_pan_with_the_wheels_remainder() {
    let mut c = configured();
    c.modifiers = Some(ZoomModifiers::new(egui::Modifiers::ALT));
    let mut harness = configured_harness(c);
    let plot = harness.state().data.seen.plot_rect.expect("plot rect");
    let before = bounds_of(&harness);
    wheel(
        &mut harness,
        plot.center(),
        egui::vec2(0.0, 60.0),
        egui::Modifiers::ALT,
    );
    let zoomed = bounds_of(&harness);
    harness.run_steps(40);
    let rested = bounds_of(&harness);
    assert_eq!(zoomed, rested, "nothing moves after the zoom");
    // A zoom about the centre: both axes shrink about the pointer, the same
    // share on each side.
    let share = |b: PlotBounds, axis: usize| {
        let c = 0.5 * (before.min[axis] + before.max[axis]);
        (c - b.min[axis]) / (b.max[axis] - c)
    };
    for axis in 0..2 {
        assert!(
            (share(zoomed, axis) - 1.0).abs() < 0.05,
            "axis {axis} zoomed about the pointer without a pan: {before:?} -> {zoomed:?}"
        );
    }
}

/// The built-in toolbox's buttons say what they do on hover.
#[test]
fn the_toolboxs_buttons_have_tooltips() {
    use egui_kittest::kittest::Queryable as _;
    let mut harness = tooled([true, true]);
    let rect = harness.state().data.seen.rect.expect("rect");
    let _ = rect;
    let x_button = {
        use egui_kittest::kittest::Queryable as _;
        harness.get_by_label("X").rect().center()
    };
    harness.hover_at(x_button);
    harness.run_steps(60);
    assert!(
        harness
            .query_all_by_label_contains("the plot zooms x to it")
            .next()
            .is_some(),
        "the X tool's tooltip shows"
    );
}

/// A live plot paused by a pan back keeps the x range the user's zoom and
/// pan set, frame after frame, while samples keep arriving and the ring
/// drops the oldest; only a double click resumes the follow.
#[test]
fn a_paused_live_plot_holds_its_x_range_while_samples_arrive() {
    struct Fed {
        buffer: egui_figure::MonotonicBuffer<f32>,
        pushed: usize,
        seen: Seen,
    }
    const CAP: usize = 200_000;
    const RATE: usize = 4_000;
    let show = |ui: &mut egui::Ui, fed: &mut Fed| {
        let response = MonotonicPlot::new("paused")
            .style(FiggyStyle::from_visuals(&egui::Visuals::dark()))
            .show(ui, |plot_ui| {
                plot_ui.group(
                    MonotonicGroup::from_buffer("daq", &fed.buffer)
                        .line(MonotonicLine::new("ch0").color(RED)),
                );
            });
        fed.seen.record(&response);
    };
    let push = |fed: &mut Fed| {
        let chunk = wave(RATE, fed.pushed);
        fed.buffer.push(&[chunk.as_slice()]).expect("push");
        fed.pushed += RATE;
    };
    let mut fed = Fed {
        buffer: egui_figure::MonotonicBuffer::new(1, 0.0, 1e-3).retain(CAP),
        pushed: 0,
        seen: Seen::default(),
    };
    for _ in 0..25 {
        push(&mut fed);
    }
    let mut harness = harness(&render_state(), (640.0, 360.0), 1.0, show, fed);
    harness.run_steps(3);
    let rect = harness.state().seen.plot_rect.expect("plot rect");
    // Each frame takes new samples.
    let frame = |harness: &mut Harness<'_, Fed>| {
        push(harness.state_mut());
        harness.step();
    };
    let x = |harness: &Harness<'_, Fed>| harness.state().seen.bounds.expect("bounds").x();
    let held = |harness: &mut Harness<'_, Fed>, what: &str| {
        let start = x(harness);
        let span = start[1] - start[0];
        for k in 0..40 {
            frame(harness);
            let now = x(harness);
            assert!(
                (now[0] - start[0]).abs() <= 1e-9 * span
                    && (now[1] - start[1]).abs() <= 1e-9 * span,
                "{what}: frame {k} moved x from {start:?} to {now:?}"
            );
        }
        assert_eq!(
            harness.state().seen.following,
            Some(false),
            "{what}: paused"
        );
    };

    // A pan back pauses the follow.
    harness.hover_at(rect.center());
    frame(&mut harness);
    for k in 1..=6 {
        harness.event(egui::Event::PointerButton {
            pos: rect.center(),
            button: egui::PointerButton::Primary,
            pressed: k == 1,
            modifiers: egui::Modifiers::NONE,
        });
        harness.hover_at(rect.center() + egui::vec2(30.0 * k as f32, 0.0));
        frame(&mut harness);
        if k == 1 {
            harness.event(egui::Event::PointerButton {
                pos: rect.center() + egui::vec2(30.0, 0.0),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            });
        }
    }
    harness.event(egui::Event::PointerButton {
        pos: rect.center() + egui::vec2(180.0, 0.0),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    for _ in 0..3 {
        frame(&mut harness);
    }
    assert_eq!(
        harness.state().seen.following,
        Some(false),
        "the pan paused"
    );
    held(&mut harness, "after the pan");

    // A zoom while paused, anchored at the pointer.
    let at = rect.center() - egui::vec2(120.0, 0.0);
    let before = x(&harness);
    let fraction = f64::from((at.x - rect.left()) / rect.width());
    let anchor = before[0] + fraction * (before[1] - before[0]);
    harness.hover_at(at);
    frame(&mut harness);
    harness.event(egui::Event::Zoom(2.0));
    for _ in 0..3 {
        frame(&mut harness);
    }
    let zoomed = x(&harness);
    assert!(
        zoomed[1] - zoomed[0] < 0.6 * (before[1] - before[0]),
        "zoomed in: {zoomed:?}"
    );
    let under = zoomed[0] + fraction * (zoomed[1] - zoomed[0]);
    assert!(
        (under - anchor).abs() <= 0.01 * (zoomed[1] - zoomed[0]),
        "the zoom is anchored at the pointer: {anchor} became {under}"
    );
    held(&mut harness, "after the zoom");

    // A pan while paused moves by the drag: forward, towards the samples
    // the ring still holds (a pan back stops at the oldest one).
    let before = x(&harness);
    drag(
        &mut harness,
        egui::PointerButton::Primary,
        rect.center(),
        rect.center() - egui::vec2(64.0, 0.0),
        4,
    );
    let panned = x(&harness);
    let moved = panned[0] - before[0];
    let expected = 64.0 / f64::from(rect.width()) * (before[1] - before[0]);
    assert!(
        (moved - expected).abs() <= 0.05 * expected,
        "the pan moves by the drag: {moved} for {expected}"
    );
    held(&mut harness, "after the second pan");
}

/// Two live plots with lines of the same names draw side by side: each
/// plot's envelope columns are its own in the context's pool.
#[test]
fn two_live_plots_with_the_same_line_names_both_draw() {
    struct Two {
        samples: Vec<f32>,
        seen: [Seen; 2],
    }
    let show = |ui: &mut egui::Ui, two: &mut Two| {
        let channels = [two.samples.as_slice()];
        let source = MonotonicSlices::new(0.0, 1e-3, &channels);
        ui.horizontal(|ui| {
            for (k, name) in ["left", "right"].into_iter().enumerate() {
                let response =
                    MonotonicPlot::new(name)
                        .width(300.0)
                        .height(240.0)
                        .show(ui, |plot_ui| {
                            plot_ui.group(
                                MonotonicGroup::new("daq", &source)
                                    .line(MonotonicLine::new("ch0").color(RED)),
                            );
                        });
                two.seen[k].record(&response);
            }
        });
    };
    let two = Two {
        samples: wave(5000, 0),
        seen: [Seen::default(), Seen::default()],
    };
    let mut harness = harness(&render_state(), (640.0, 300.0), 1.0, show, two);
    harness.run_steps(3);
    let image = harness.render().expect("render");
    for seen in &harness.state().seen {
        no_errors_in(seen);
        let rect = seen.plot_rect.expect("plot rect");
        let red = (rect.left() as u32..rect.right() as u32)
            .flat_map(|x| (rect.top() as u32..rect.bottom() as u32).map(move |y| (x, y)))
            .filter(|&(x, y)| close(*image.get_pixel(x, y), RED, 40))
            .count();
        assert!(
            red > 300,
            "each plot draws its line: {red} red pixels in {rect:?}"
        );
    }
}

/// A zoom of a live plot fits its layout to the new tick labels, as a
/// general plot's does: the y labels of a deep zoom (`-0.0025`) are wider
/// than those of the whole data (`0.5`), and the plot's left band grows to
/// hold them instead of cutting them.
#[test]
fn a_live_plot_fits_its_layout_to_the_labels_of_a_zoom() {
    let mut harness = harness(
        &render_state(),
        (640.0, 360.0),
        1.0,
        show_live,
        live(100_000),
    );
    harness.run_steps(3);
    let before = harness.state().seen.plot_rect.expect("plot rect");
    for _ in 0..4 {
        harness.hover_at(before.center());
        harness.step();
        harness.event(egui::Event::Zoom(3.7));
        harness.run_steps(3);
    }
    no_errors_in(&harness.state().seen);
    let after = harness.state().seen.plot_rect.expect("plot rect");
    let bounds = harness.state().seen.bounds.expect("bounds");
    assert!(
        bounds.max[1] - bounds.min[1] < 0.05,
        "zoomed in on y: {bounds:?}"
    );
    assert!(
        after.left() > before.left() + 8.0,
        "the left band grew for the wider labels: {before:?} -> {after:?}"
    );
    // No label ink is cut at the chart's left edge: the leftmost columns
    // of the widget hold only the background.
    let image = harness.render().expect("render");
    let rect = harness.state().seen.rect.expect("rect");
    let bg = *image.get_pixel(rect.left() as u32 + 1, rect.bottom() as u32 - 2);
    let x0 = rect.left() as u32;
    let cut = (x0..x0 + 3)
        .flat_map(|x| (after.top() as u32..after.bottom() as u32).map(move |y| (x, y)))
        .filter(|&(x, y)| {
            let p = image.get_pixel(x, y).0;
            (0..3).any(|c| (i32::from(p[c]) - i32::from(bg.0[c])).abs() > 24)
        })
        .count();
    assert_eq!(cut, 0, "label ink at the left edge");
}

/// The hover pick is asked again when the view moves under a still
/// pointer: after a pan the tooltip's sample is the one under the
/// pointer, not the one the pointer was over before.
#[test]
fn a_live_plot_panned_under_a_still_pointer_picks_the_sample_now_under_it() {
    let mut harness = harness(
        &render_state(),
        (640.0, 360.0),
        1.0,
        show_live,
        live(100_000),
    );
    harness.run_steps(3);
    let rect = harness.state().seen.plot_rect.expect("plot rect");
    // Zoomed in first, so there is history to pan back into.
    harness.hover_at(rect.center());
    harness.step();
    harness.event(egui::Event::Zoom(4.0));
    harness.run_steps(4);
    let at = egui::pos2(rect.left() + rect.width() * 0.8, rect.center().y);
    harness.hover_at(at);
    harness.run_steps(4);
    let index = |harness: &Harness<'_, Live>| match &harness.state().seen.hovered {
        Some(DataIndex::Point { index, .. }) => Some(*index),
        _ => None,
    };
    let first = index(&harness);
    // A scroll along x pans the view back (pausing the follow); the
    // pointer stays where it is.
    let bounds = harness.state().seen.bounds.expect("bounds");
    for _ in 0..3 {
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, 120.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::SHIFT,
        });
        harness.run_steps(4);
    }
    harness.run_steps(20);
    let zoomed = harness.state().seen.bounds.expect("bounds");
    assert_ne!(zoomed, bounds, "the view moved");
    let fraction = f64::from((at.x - rect.left()) / rect.width());
    let x = zoomed.min[0] + fraction * (zoomed.max[0] - zoomed.min[0]);
    let expected = (x / 1e-3).round() as i64;
    let now = index(&harness).expect("a sample is hovered");
    // Within the pick's reach: a few pixel columns of samples.
    let per_px = (zoomed.max[0] - zoomed.min[0]) / 1e-3 / f64::from(rect.width());
    let reach = (4.0 * per_px).ceil() as i64;
    assert!(
        (now as i64 - expected).abs() <= reach,
        "the hovered sample follows the pan: before {first:?}, now {now}, under the pointer {expected}"
    );
}

// ---- scrolling (#586) ----

/// The widget kinds a scroll moves.
#[derive(Clone, Copy, Debug, PartialEq)]
enum ScrolledKind {
    Plot,
    Monotonic,
    Polar,
    Radar,
    Space,
}

struct Scrolling {
    kind: ScrolledKind,
    /// The scroll area's vertical offset, in points.
    offset: f32,
    moving: Moving,
    window: Vec<f32>,
}

const SCROLLED_SIZE: egui::Vec2 = egui::vec2(360.0, 300.0);

fn show_scrolling(ui: &mut egui::Ui, s: &mut Scrolling) {
    let offset = s.offset;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .scroll_offset(egui::vec2(0.0, offset))
        .show(ui, |ui| {
            ui.add_space(200.0);
            show_scrolled_widget(ui, s);
            ui.add_space(800.0);
        });
}

fn show_scrolled_widget(ui: &mut egui::Ui, s: &mut Scrolling) {
    let (w, h) = (SCROLLED_SIZE.x, SCROLLED_SIZE.y);
    let style = FiggyStyle::from_visuals(&egui::Visuals::dark());
    let m = &mut s.moving;
    let response = match s.kind {
        ScrolledKind::Plot => {
            Plot::new("scrolled")
                .width(w)
                .height(h)
                .style(style)
                .show(ui, |plot_ui| {
                    plot_ui.points(Points::new("data", m.xs.as_slice(), m.ys.as_slice()));
                })
        }
        ScrolledKind::Monotonic => {
            let channels = [s.window.as_slice()];
            let source = MonotonicSlices::new(0.0, 1e-3, &channels);
            MonotonicPlot::new("scrolled")
                .width(w)
                .height(h)
                .style(style)
                .show(ui, |plot_ui| {
                    plot_ui.group(
                        MonotonicGroup::new("daq", &source)
                            .line(MonotonicLine::new("ch0").color(RED).width(2.0)),
                    );
                })
        }
        ScrolledKind::Polar => PolarPlot::new("scrolled")
            .width(w)
            .height(h)
            .style(style)
            .show(ui, |plot_ui| {
                plot_ui.line(Line::new("data", m.xs.as_slice(), m.ys.as_slice()));
            }),
        ScrolledKind::Radar => RadarChart::new("scrolled")
            .categories(["a", "b", "c", "d", "e", "f"])
            .width(w)
            .height(h)
            .style(style)
            .show(ui, |radar| {
                radar.polygon(RadarPolygon::new("data", &m.ys[..6]));
            }),
        ScrolledKind::Space => Plot3D::new("scrolled")
            .width(w)
            .height(h)
            .style(style)
            .show(ui, |plot| {
                plot.points(Points3D::new(
                    "data",
                    m.xs.as_slice(),
                    m.ys.as_slice(),
                    m.zs.as_slice(),
                ));
            }),
    };
    m.seen.record(&response);
}

fn scrolled_stats(harness: &Harness<'_, Scrolling>) -> egui_figure::PlotStats {
    let id = harness.state().moving.seen.id.expect("id");
    FiggyContext::get(&harness.ctx)
        .expect("installed")
        .plot_stats(id)
        .expect("state")
        .expect("a shown plot")
}

/// A scroll moves a widget by its paint offset alone (#586): across 60
/// scrolled frames no widget kind fits, reduces or draws its grid or
/// decoration again, at 1x and at a fractional display scale, while the
/// widget's place on the screen follows the scroll and the visible part is
/// the same image, moved by whole pixels.
#[test]
fn a_scroll_moves_the_paint_and_rasters_nothing() {
    for kind in [
        ScrolledKind::Plot,
        ScrolledKind::Monotonic,
        ScrolledKind::Polar,
        ScrolledKind::Radar,
        ScrolledKind::Space,
    ] {
        for pixels_per_point in [1.0, 1.5] {
            let context = format!("{kind:?} at {pixels_per_point}x");
            let render_state = render_state();
            let mut harness = harness(
                &render_state,
                (480.0, 420.0),
                pixels_per_point,
                show_scrolling,
                Scrolling {
                    kind,
                    offset: 0.0,
                    moving: moving(Updated::Points, AutoFit::Grow),
                    window: wave(4000, 0),
                },
            );
            harness.run_steps(4);
            assert!(
                harness.state().moving.seen.errors.is_empty(),
                "{context}: {:?}",
                harness.state().moving.seen.errors
            );
            let first = scrolled_stats(&harness);
            let start = harness.state().moving.seen.rect.expect("rect");
            let before = harness.render().expect("render");
            // 60 scrolled frames of 2 points each, then one at rest.
            for step in 1..=60 {
                harness.state_mut().offset = 2.0 * step as f32;
                harness.step();
            }
            harness.run_steps(2);
            let moved = harness.state().moving.seen.rect.expect("rect");
            assert_eq!(
                moved.min.y,
                start.min.y - 120.0,
                "{context}: the widget follows the scroll"
            );
            assert_eq!(
                scrolled_stats(&harness),
                first,
                "{context}: sixty scrolled frames fit, reduce and draw nothing again"
            );

            // The visible part is the image before the scroll, moved up by
            // the scroll in whole pixels.
            let after = harness.render().expect("render");
            let shift = (120.0 * pixels_per_point).round() as u32;
            let (x0, x1) = (
                (start.min.x * pixels_per_point).ceil() as u32 + 1,
                (start.max.x * pixels_per_point).floor() as u32 - 1,
            );
            // Rows of the widget on screen in both frames, clear of the
            // window's bottom, where egui fades the scrolled content.
            let (y0, y1) = (
                (start.min.y * pixels_per_point).ceil() as u32 + 1,
                ((start.max.y * pixels_per_point).floor() as u32 - 1)
                    .min(((420.0 - 30.0) * pixels_per_point) as u32),
            );
            let mut differing = 0usize;
            let mut inked = 0usize;
            for y in y0..y1 {
                for x in x0..x1 {
                    let was = *before.get_pixel(x, y);
                    let now = *after.get_pixel(x, y - shift);
                    differing += usize::from(was != now);
                    inked += usize::from(was.0[3] > 0);
                }
            }
            assert!(inked > 1000, "{context}: the widget draws ({inked} px)");
            assert_eq!(
                differing, 0,
                "{context}: the scrolled image is the same, moved"
            );
        }
    }
}

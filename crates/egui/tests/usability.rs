//! Tests for the usability review of the egui preview (d1f85d51). Each
//! fails on the code before its fix, where the review found it.
#![cfg(not(target_arch = "wasm32"))]

use egui_figure::{
    Candles, DragAction, FiggyContext, FiggyOptions, HostColumn, Line, Line3D, MonotonicGroup,
    MonotonicLine, MonotonicPlot, MonotonicSlices, PieChart, Plot, Plot3D, PlotBounds, Points3D,
    PolarPlot, Propagation, RadarChart, RadarPolygon, Slice,
};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};

fn render_state() -> egui_wgpu::RenderState {
    create_render_state(
        default_wgpu_setup(),
        egui_wgpu::RendererOptions::PREDICTABLE,
    )
}

fn harness_at<'a, S: 'a>(
    rs: &egui_wgpu::RenderState,
    ppp: f32,
    mut app: impl FnMut(&mut egui::Ui, &mut S) + 'a,
    state: S,
) -> Harness<'a, S> {
    let installed = rs.clone();
    Harness::builder()
        .with_size(egui::vec2(480.0, 320.0))
        .with_pixels_per_point(ppp)
        .with_step_dt(1.0 / 60.0)
        .with_render_every_step(true)
        .renderer(WgpuTestRenderer::from_render_state(rs.clone()))
        .build_ui_state(
            move |ui, state| {
                if FiggyContext::get(ui.ctx()).is_none() {
                    FiggyContext::install(
                        ui.ctx(),
                        &installed,
                        FiggyOptions::default().with_column_pool_bytes(1 << 20),
                    )
                    .expect("context");
                }
                app(ui, state);
            },
            state,
        )
}

fn harness<'a, S: 'a>(
    rs: &egui_wgpu::RenderState,
    app: impl FnMut(&mut egui::Ui, &mut S) + 'a,
    state: S,
) -> Harness<'a, S> {
    harness_at(rs, 1.0, app, state)
}

#[derive(Default)]
struct Shown {
    id: Option<egui::Id>,
    rect: Option<egui::Rect>,
    plot_rect: Option<egui::Rect>,
    bounds: Option<PlotBounds>,
    following: Option<bool>,
    errors: Vec<String>,
}

impl Shown {
    fn record<R>(&mut self, r: &egui_figure::PlotResponse<R>) {
        self.id = Some(r.id);
        self.rect = Some(r.response.rect);
        self.plot_rect = r.plot_rect;
        self.bounds = r.bounds;
        self.following = r.following;
        if let Some(e) = &r.error {
            self.errors.push(e.to_string());
        }
    }
}

fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

/// A primary drag from `from` moving `step` points each frame, `frames`
/// times.
fn drag<S>(h: &mut Harness<'_, S>, from: egui::Pos2, step: egui::Vec2, frames: usize) {
    h.hover_at(from);
    h.step();
    h.event(button(from, true));
    h.step();
    let mut at = from;
    for _ in 0..frames {
        at += step;
        h.hover_at(at);
        h.step();
    }
    h.event(button(at, false));
    h.run_steps(3);
}

/// Pixels that are not grey: the scene's ink.
fn ink(image: &image::RgbaImage) -> usize {
    image
        .pixels()
        .filter(|p| {
            let [r, g, b, _] = p.0;
            let max = r.max(g).max(b);
            let min = r.min(g).min(b);
            max - min > 40
        })
        .count()
}

// ---- 1. A wheel down zooms a 3D plot out (P2) ----

#[test]
fn a_wheel_zooms_a_3d_plot_both_ways() {
    let rs = render_state();
    let xs: Vec<f64> = (0..40).map(|i| f64::from(i) / 39.0).collect();
    let ys: Vec<f64> = xs.iter().map(|x| (x * 6.0).sin()).collect();
    let zs: Vec<f64> = xs.iter().map(|x| (x * 6.0).cos()).collect();
    let mut h = harness(
        &rs,
        move |ui, s: &mut Shown| {
            let r = Plot3D::new("wheel").show(ui, |plot| {
                plot.line(
                    Line3D::new("l", &xs, &ys, &zs)
                        .color(egui::Color32::RED)
                        .width(3.0),
                );
                plot.points(
                    Points3D::new("p", &xs, &ys, &zs)
                        .color(egui::Color32::BLUE)
                        .radius(4.0),
                );
            });
            s.record(&r);
        },
        Shown::default(),
    );
    h.run_steps(3);
    let center = h.state().plot_rect.expect("plot").center();
    let wheel = |h: &mut Harness<'_, Shown>, dy: f32| {
        for _ in 0..3 {
            h.hover_at(center);
            h.event(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, dy),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
            });
            h.step();
        }
        h.run_steps(30);
    };
    let start = ink(&h.render().expect("render"));
    wheel(&mut h, -60.0);
    let out = ink(&h.render().expect("render"));
    assert!(
        out < start * 9 / 10,
        "a wheel down zooms out: {start} -> {out}"
    );
    wheel(&mut h, 60.0);
    wheel(&mut h, 60.0);
    let inward = ink(&h.render().expect("render"));
    assert!(
        inward > out * 11 / 10,
        "a wheel up zooms in: {out} -> {inward}"
    );
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

// ---- 2. A live plot with automatic bounds resumes at once (P2) ----

struct Live {
    samples: Vec<f32>,
    fresh: Vec<f32>,
    revision: u64,
    shown: Shown,
}

#[test]
fn a_live_plot_with_automatic_bounds_resumes_at_the_newest_sample() {
    let rs = render_state();
    let mut h = harness(
        &rs,
        |ui, s: &mut Live| {
            let channels = [s.samples.as_slice()];
            let source = MonotonicSlices::new(0.0, 1.0, &channels);
            let new = [s.fresh.as_slice()];
            let first = (s.samples.len() - s.fresh.len()) as f64;
            let appended = MonotonicSlices::new(first, 1.0, &new);
            let r = MonotonicPlot::new("resume").show(ui, |plot| {
                plot.group(
                    MonotonicGroup::new("g", &source)
                        .revision(s.revision)
                        .appended(&appended)
                        .line(MonotonicLine::new("s")),
                );
            });
            s.shown.record(&r);
        },
        Live {
            samples: (0..8).map(|i| i as f32).collect(),
            fresh: Vec::new(),
            revision: 0,
            shown: Shown::default(),
        },
    );
    h.run_steps(3);
    let id = h.state().shown.id.expect("id");
    MonotonicPlot::set_following(&h.ctx.clone(), id, false);
    h.run_steps(2);
    assert_eq!(h.state().shown.following, Some(false));
    let paused = h.state().shown.bounds.expect("bounds");
    // Four samples arrive as an append while paused.
    h.state_mut().fresh = (8..12).map(|i| i as f32).collect();
    let fresh = h.state().fresh.clone();
    h.state_mut().samples.extend(fresh);
    h.state_mut().revision = 1;
    h.run_steps(2);
    assert_eq!(
        h.state().shown.bounds.expect("bounds").x(),
        paused.x(),
        "paused"
    );
    // The host resumes; no samples arrive.
    MonotonicPlot::set_following(&h.ctx.clone(), id, true);
    h.run_steps(2);
    assert_eq!(h.state().shown.following, Some(true));
    let resumed = h.state().shown.bounds.expect("bounds");
    let span = paused.max[0] - paused.min[0];
    assert!(
        (resumed.max[0] - 11.0).abs() < 1e-9
            && (resumed.max[0] - resumed.min[0] - span).abs() < 1e-9,
        "the window is at the newest sample at its span: {paused:?} -> {resumed:?}"
    );
    assert!(
        h.state().shown.errors.is_empty(),
        "{:?}",
        h.state().shown.errors
    );
}

// ---- 3. Fast scale and tick-label drags keep zooming (P2) ----

fn scaled(
    action: DragAction,
    from: impl Fn(egui::Rect) -> egui::Pos2,
    step: egui::Vec2,
) -> (PlotBounds, PlotBounds) {
    let rs = render_state();
    let xs: Vec<f64> = (0..50).map(f64::from).collect();
    let ys: Vec<f64> = xs.iter().map(|x| (x * 0.2).sin()).collect();
    let mut h = harness(
        &rs,
        move |ui, s: &mut Shown| {
            let r = Plot::new("scale").primary_drag(action).show(ui, |plot| {
                plot.line(Line::new("l", xs.as_slice(), ys.as_slice()))
            });
            s.record(&r);
        },
        Shown::default(),
    );
    h.run_steps(3);
    let before = h.state().bounds.expect("bounds");
    let rect = h.state().plot_rect.expect("plot");
    drag(&mut h, from(rect), step, 2);
    let after = h.state().bounds.expect("bounds");
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    (before, after)
}

fn span(range: [f64; 2]) -> f64 {
    range[1] - range[0]
}

#[test]
fn a_fast_scale_drag_keeps_zooming() {
    // ScaleX: left zooms out, at 20 and at 70 points a frame.
    for step in [20.0, 70.0] {
        let (before, after) = scaled(DragAction::ScaleX, |r| r.center(), egui::vec2(-step, 0.0));
        assert!(
            span(after.x()) > span(before.x()) * 1.2,
            "ScaleX left {step}: {before:?} -> {after:?}"
        );
    }
    // ScaleY: up zooms out.
    for step in [20.0, 70.0] {
        let (before, after) = scaled(DragAction::ScaleY, |r| r.center(), egui::vec2(0.0, -step));
        assert!(
            span(after.y()) > span(before.y()) * 1.2,
            "ScaleY up {step}: {before:?} -> {after:?}"
        );
    }
}

#[test]
fn a_fast_drag_on_the_tick_labels_keeps_zooming() {
    for step in [20.0, 70.0] {
        let (before, after) = scaled(
            DragAction::Pan,
            |r| egui::pos2(r.center().x, r.bottom() + 8.0),
            egui::vec2(-step, 0.0),
        );
        assert!(
            span(after.x()) > span(before.x()) * 1.2,
            "x labels left {step}: {before:?} -> {after:?}"
        );
        let (before, after) = scaled(
            DragAction::Pan,
            |r| egui::pos2(r.left() - 8.0, r.center().y),
            egui::vec2(0.0, -step),
        );
        assert!(
            span(after.y()) > span(before.y()) * 1.2,
            "y labels up {step}: {before:?} -> {after:?}"
        );
    }
}

// ---- 6. Without a style, the chrome follows egui's dark or light mode (P3) ----

struct Moded {
    dark: bool,
    live: bool,
    shown: Shown,
}

fn show_moded(ui: &mut egui::Ui, m: &mut Moded) {
    ui.ctx().set_visuals(if m.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    });
    let xs: Vec<f64> = (0..50).map(f64::from).collect();
    let ys: Vec<f64> = xs.iter().map(|x| (x * 0.2).sin()).collect();
    let r = if m.live {
        let samples: Vec<f32> = ys.iter().map(|y| *y as f32).collect();
        let channels = [samples.as_slice()];
        let source = MonotonicSlices::new(0.0, 1.0, &channels);
        MonotonicPlot::new("moded live")
            .x_axis_label("t [s]")
            .show(ui, |plot| {
                plot.group(MonotonicGroup::new("g", &source).line(MonotonicLine::new("s")));
            })
    } else {
        Plot::new("moded").x_axis_label("t [s]").show(ui, |plot| {
            plot.line(Line::new("l", xs.as_slice(), ys.as_slice()))
        })
    };
    m.shown.record(&r);
}

/// The lightest and darkest pixel under the plot area: the x tick labels
/// and the x axis title, on the panel.
fn label_band(image: &image::RgbaImage, plot: egui::Rect) -> (u32, u32) {
    let luma = |p: &image::Rgba<u8>| u32::from(p.0[0]) + u32::from(p.0[1]) + u32::from(p.0[2]);
    let (x0, x1) = (plot.left() as u32 + 4, plot.right() as u32 - 4);
    let (y0, y1) = (
        plot.bottom() as u32 + 3,
        (plot.bottom() as u32 + 40).min(image.height() - 1),
    );
    let band = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y)));
    let lightest = band
        .clone()
        .map(|(x, y)| luma(image.get_pixel(x, y)))
        .max()
        .unwrap_or(0);
    let darkest = band
        .map(|(x, y)| luma(image.get_pixel(x, y)))
        .min()
        .unwrap_or(0);
    (lightest, darkest)
}

#[test]
fn a_plot_without_a_style_follows_egui_dark_and_light_mode() {
    for live in [false, true] {
        for dark in [true, false] {
            let rs = render_state();
            let mut h = harness(
                &rs,
                show_moded,
                Moded {
                    dark,
                    live,
                    shown: Shown::default(),
                },
            );
            h.run_steps(3);
            let image = h.render().expect("render");
            let plot = h.state().shown.plot_rect.expect("plot");
            let (lightest, darkest) = label_band(&image, plot);
            if dark {
                // Light labels on egui's dark panel.
                assert!(
                    lightest > 3 * 110,
                    "live {live}, dark: labels {lightest} (0..765)"
                );
                assert!(darkest < 3 * 60, "live {live}, dark: the panel {darkest}");
            } else {
                assert!(darkest < 3 * 100, "live {live}, light: labels {darkest}");
                assert!(
                    lightest > 3 * 200,
                    "live {live}, light: the panel {lightest}"
                );
            }
            assert!(
                h.state().shown.errors.is_empty(),
                "{:?}",
                h.state().shown.errors
            );
        }
    }
}

// ---- 5. One id source in one Ui is one id; push_id separates (P3) ----

#[test]
fn one_id_source_in_one_ui_is_one_id_and_push_id_separates_them() {
    let rs = render_state();
    let mut h = harness(
        &rs,
        |ui, ids: &mut Vec<egui::Id>| {
            // egui's clash warning fires here (it paints a glyph the test
            // fonts lack); the ids are what this test reads.
            ui.ctx()
                .options_mut(|options| options.warn_on_id_clash = false);
            ids.clear();
            const X: [f64; 2] = [0.0, 1.0];
            for i in 0..2 {
                let r = Plot::new("x").height(60.0).show(ui, |plot| {
                    plot.line(Line::new("l", &X[..], &X[..]));
                });
                ids.push(r.id);
                let r = ui.push_id(i, |ui| {
                    Plot::new("x").height(60.0).show(ui, |plot| {
                        plot.line(Line::new("l", &X[..], &X[..]));
                    })
                });
                ids.push(r.inner.id);
            }
        },
        Vec::new(),
    );
    h.run_steps(2);
    let ids = h.state();
    assert_eq!(
        ids[0], ids[2],
        "the same source in one Ui: one id (egui reports the clash)"
    );
    assert_ne!(ids[1], ids[3], "push_id gives each its own id");
    assert_ne!(ids[0], ids[1]);
}

// ---- 2.1. Ctrl + wheel on a following live plot keeps it following (high) ----

fn arrive(h: &mut Harness<'_, Live>, n: usize) {
    let start = h.state().samples.len();
    let fresh: Vec<f32> = (start..start + n)
        .map(|i| (i as f32 * 0.05).sin())
        .collect();
    h.state_mut().samples.extend_from_slice(&fresh);
    h.state_mut().fresh = fresh;
    h.state_mut().revision += 1;
    h.step();
}

#[test]
fn a_ctrl_wheel_zoom_keeps_a_live_plot_following() {
    for (unit, delta, at) in [
        (egui::MouseWheelUnit::Line, 6.0, 0.5),
        (egui::MouseWheelUnit::Line, 6.0, 0.1),
        (egui::MouseWheelUnit::Point, 40.0, 0.5),
        (egui::MouseWheelUnit::Line, 1.0, 0.25),
        (egui::MouseWheelUnit::Line, -1.0, 0.25),
        (egui::MouseWheelUnit::Line, 1.0, 0.9),
    ] {
        ctrl_wheel_case(unit, delta, at);
    }
}

fn ctrl_wheel_case(unit: egui::MouseWheelUnit, delta: f32, at: f32) {
    let rs = render_state();
    let mut h = harness(
        &rs,
        |ui, s: &mut Live| {
            let channels = [s.samples.as_slice()];
            let source = MonotonicSlices::new(0.0, 0.01, &channels);
            let new = [s.fresh.as_slice()];
            let first = (s.samples.len() - s.fresh.len()) as f64 * 0.01;
            let appended = MonotonicSlices::new(first, 0.01, &new);
            let r = MonotonicPlot::new("ctrl wheel").show(ui, |plot| {
                plot.group(
                    MonotonicGroup::new("g", &source)
                        .revision(s.revision)
                        .appended(&appended)
                        .line(MonotonicLine::new("s")),
                );
            });
            s.shown.record(&r);
        },
        Live {
            samples: (0..2000).map(|i| (i as f32 * 0.05).sin()).collect(),
            fresh: Vec::new(),
            revision: 0,
            shown: Shown::default(),
        },
    );
    h.run_steps(3);
    for _ in 0..5 {
        arrive(&mut h, 20);
    }
    let plot = h.state().shown.plot_rect.expect("plot");
    let center = egui::pos2(plot.left() + at * plot.width(), plot.center().y);
    h.hover_at(center);
    h.step();
    // Ctrl + wheel over several frames, released mid-smoothing, while
    // samples keep arriving.
    for frame in 0..30 {
        if frame < 20 {
            h.event(egui::Event::ModifiersChanged(egui::Modifiers::COMMAND));
            h.event(egui::Event::MouseWheel {
                unit,
                delta: egui::vec2(0.0, delta),
                modifiers: egui::Modifiers::COMMAND,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
            });
        } else if frame == 20 {
            h.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
        }
        arrive(&mut h, 200);
    }
    for _ in 0..30 {
        arrive(&mut h, 200);
    }
    let newest = (h.state().samples.len() - 1) as f64 * 0.01;
    let shown = h.state().shown.bounds.expect("bounds");
    assert_eq!(
        h.state().shown.following,
        Some(true),
        "still following: {shown:?}"
    );
    assert!(
        (shown.max[0] - newest).abs() < 0.05,
        "the right edge is on the newest sample {newest}: {shown:?}"
    );
    assert!(
        h.state().shown.errors.is_empty(),
        "{:?}",
        h.state().shown.errors
    );
}

// ---- #2. The legend hides an item by its identity ----

const RED: egui::Color32 = egui::Color32::from_rgb(230, 40, 40);
const BLUE: egui::Color32 = egui::Color32::from_rgb(20, 90, 250);

fn near(p: &image::Rgba<u8>, c: egui::Color32, tolerance: i32) -> bool {
    let [r, g, b, _] = p.0.map(i32::from);
    (r - i32::from(c.r())).abs() < tolerance
        && (g - i32::from(c.g())).abs() < tolerance
        && (b - i32::from(c.b())).abs() < tolerance
}

fn count(image: &image::RgbaImage, c: egui::Color32) -> usize {
    image.pixels().filter(|p| near(p, c, 40)).count()
}

/// The first pixel of colour `c` in the image's top-right quarter: the
/// legend swatch.
fn swatch(image: &image::RgbaImage, c: egui::Color32) -> egui::Pos2 {
    let (w, h) = image.dimensions();
    (0..h / 2)
        .flat_map(|y| (w / 2..w).map(move |x| (x, y)))
        .find(|&(x, y)| near(image.get_pixel(x, y), c, 40))
        .map(|(x, y)| egui::pos2(x as f32, y as f32))
        .expect("legend swatch")
}

fn click_at<S>(h: &mut Harness<'_, S>, at: egui::Pos2) {
    h.hover_at(at);
    h.step();
    h.event(button(at, true));
    h.step();
    h.event(button(at, false));
    h.run_steps(3);
}

struct Labelled {
    label: String,
    same_names: bool,
    shown: Shown,
}

fn show_labelled(ui: &mut egui::Ui, s: &mut Labelled) {
    let xs: Vec<f64> = (0..60).map(f64::from).collect();
    let a: Vec<f64> = xs.iter().map(|x| (x * 0.2).sin()).collect();
    let b: Vec<f64> = xs.iter().map(|x| (x * 0.2).cos() + 3.0).collect();
    let (first, second) = if s.same_names {
        ("dup".to_owned(), "dup".to_owned())
    } else {
        (s.label.clone(), "other".to_owned())
    };
    let r = Plot::new("labelled")
        .legend(egui_figure::Legend::default())
        .show(ui, |plot| {
            plot.line(
                Line::new(first, xs.as_slice(), a.as_slice())
                    .id("first")
                    .color(RED)
                    .width(3.0),
            );
            plot.line(
                Line::new(second, xs.as_slice(), b.as_slice())
                    .id("second")
                    .color(BLUE)
                    .width(3.0),
            );
        });
    s.shown.record(&r);
}

#[test]
fn a_hidden_item_stays_hidden_when_its_label_changes_and_hides_alone() {
    for same_names in [false, true] {
        let rs = render_state();
        let mut h = harness(
            &rs,
            show_labelled,
            Labelled {
                label: "signal (60 fps)".to_owned(),
                same_names,
                shown: Shown::default(),
            },
        );
        h.run_steps(3);
        let image = h.render().expect("render");
        let (red, blue) = (count(&image, RED), count(&image, BLUE));
        assert!(red > 200 && blue > 200, "both draw: {red} {blue}");
        let at = swatch(&image, RED);
        click_at(&mut h, at);
        let hidden = h.render().expect("render");
        assert!(count(&hidden, RED) < red / 4, "the first is hidden");
        assert!(
            count(&hidden, BLUE) > blue * 3 / 4,
            "the second stays (same names: {same_names})"
        );
        // The label carries a live value.
        h.state_mut().label = "signal (59 fps)".to_owned();
        h.run_steps(3);
        let relabelled = h.render().expect("render");
        assert!(
            count(&relabelled, RED) < red / 4,
            "still hidden after the label changed"
        );
        assert!(
            h.state().shown.errors.is_empty(),
            "{:?}",
            h.state().shown.errors
        );
    }
}

// ---- #5. Candles are summarised before their first upload ----

#[test]
fn candles_too_many_for_the_device_draw_their_summary_from_the_first_frame() {
    // 3 MiB holds 393,216 values; 200,000 candles are 1,000,000.
    let mut setup = default_wgpu_setup();
    if let egui_wgpu::WgpuSetup::CreateNew(create) = &mut setup {
        let base = create.device_descriptor.clone();
        create.device_descriptor = std::sync::Arc::new(move |adapter| {
            let mut descriptor = base(adapter);
            descriptor.required_limits.max_storage_buffer_binding_size = 3 << 20;
            descriptor.required_limits.max_buffer_size = 3 << 20;
            descriptor
        });
    }
    let rs = create_render_state(setup, egui_wgpu::RendererOptions::PREDICTABLE);
    let n = 200_000;
    let x: Vec<f64> = (0..n).map(f64::from).collect();
    let open: Vec<f64> = x.iter().map(|x| 100.0 + (x * 0.001).sin() * 10.0).collect();
    let close: Vec<f64> = open.iter().map(|o| o + 0.5).collect();
    let high: Vec<f64> = open.iter().map(|o| o + 2.0).collect();
    let low: Vec<f64> = open.iter().map(|o| o - 2.0).collect();
    let mut h = harness(
        &rs,
        move |ui, s: &mut Shown| {
            let r = Plot::new("many candles").show(ui, |plot| {
                plot.candles(Candles::new("price", &x, &open, &high, &low, &close));
            });
            s.record(&r);
        },
        Shown::default(),
    );
    h.run_steps(3);
    assert!(
        h.state().errors.is_empty(),
        "the summary uploads: {:?}",
        h.state().errors
    );
    assert!(
        h.state().bounds.is_some_and(|b| b.max[0] > 190_000.0),
        "{:?}",
        h.state().bounds
    );
}

// ---- #3. Polar, radar and 3D plots respect the scroll settings ----

#[derive(Clone, Copy, Debug, PartialEq)]
enum Scrolled {
    Default,
    PassThrough,
    NoScroll,
}

struct Paged {
    widget: usize,
    mode: Scrolled,
    plot: Option<egui::Rect>,
}

fn show_paged(ui: &mut egui::Ui, p: &mut Paged) {
    let theta: Vec<f64> = (0..=36).map(|i| f64::from(i) * 10.0).collect();
    let r: Vec<f64> = theta
        .iter()
        .map(|t| 1.0 + 0.3 * (t.to_radians() * 3.0).cos())
        .collect();
    let values = [3.0, 4.0, 2.0, 5.0, 3.5];
    let xs: Vec<f64> = (0..20).map(|i| f64::from(i) / 19.0).collect();
    let (widget, mode) = (p.widget, p.mode);
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.add_space(20.0);
        macro_rules! configured {
            ($plot:expr) => {{
                let plot = $plot.width(300.0).height(220.0);
                match mode {
                    Scrolled::Default => plot,
                    Scrolled::PassThrough => plot.scroll_propagation(Propagation::PassThrough),
                    Scrolled::NoScroll => plot.allow_scroll(false),
                }
            }};
        }
        let rect = match widget {
            0 => {
                configured!(PolarPlot::new("paged polar"))
                    .show(ui, |plot| {
                        plot.line(Line::new("r", theta.as_slice(), r.as_slice()))
                    })
                    .plot_rect
            }
            1 => {
                configured!(RadarChart::new("paged radar"))
                    .categories(["a", "b", "c", "d", "e"])
                    .show(ui, |radar| {
                        radar.polygon(RadarPolygon::new("p", &values[..]))
                    })
                    .plot_rect
            }
            _ => {
                configured!(Plot3D::new("paged 3d"))
                    .show(ui, |plot| plot.line(Line3D::new("l", &xs, &xs, &xs)))
                    .plot_rect
            }
        };
        p.plot = rect;
        ui.add_space(1200.0);
    });
}

#[test]
fn polar_radar_and_3d_plots_respect_the_scroll_settings() {
    for widget in 0..3 {
        for mode in [Scrolled::Default, Scrolled::PassThrough, Scrolled::NoScroll] {
            let rs = render_state();
            let mut h = harness(
                &rs,
                show_paged,
                Paged {
                    widget,
                    mode,
                    plot: None,
                },
            );
            h.run_steps(3);
            let before = h.state().plot.expect("plot");
            let at = before.center();
            h.hover_at(at);
            h.step();
            for _ in 0..3 {
                h.event(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -60.0),
                    modifiers: egui::Modifiers::NONE,
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                });
                h.step();
            }
            h.run_steps(30);
            // The page's scroll moves the plot up.
            let offset = before.top() - h.state().plot.expect("plot").top();
            if mode == Scrolled::Default {
                assert!(
                    offset < 1.0,
                    "widget {widget}: the plot takes the wheel ({offset})"
                );
            } else {
                assert!(
                    offset > 20.0,
                    "widget {widget}, {mode:?}: the page scrolls ({offset})"
                );
            }
        }
    }
}

// ---- #4. The toolbox reports its tool on the click frame; Fit is no tool ----

#[derive(Default)]
struct Tooled {
    frames: Vec<(DragAction, bool)>,
    rect: Option<egui::Rect>,
    plot: Option<egui::Rect>,
}

fn show_tooled(ui: &mut egui::Ui, t: &mut Tooled) {
    let xs: Vec<f64> = (0..30).map(f64::from).collect();
    let r = Plot::new("tooled")
        .toolbox(true)
        .legend(egui_figure::Legend::default())
        .show(ui, |plot| {
            plot.line(Line::new("a line", xs.as_slice(), xs.as_slice()))
        });
    t.frames.push((r.primary_drag, r.interaction.tool_changed));
    t.rect = Some(r.response.rect);
    t.plot = r.plot_rect;
}

#[test]
fn the_toolbox_reports_its_tool_on_the_click_frame_and_fit_is_no_tool() {
    let rs = render_state();
    let mut h = harness(&rs, show_tooled, Tooled::default());
    h.run_steps(3);
    // The chart sits below the toolbox's band: a legend in a top corner
    // never sits under a tool.
    let (rect, plot) = (h.state().rect.expect("rect"), h.state().plot.expect("plot"));
    assert!(plot.top() >= rect.top() + 20.0, "{rect:?} {plot:?}");
    h.state_mut().frames.clear();
    h.get_by_label("Box").click();
    h.run_steps(3);
    // The frame of the click reports the change and the new tool together.
    let frames = &h.state().frames;
    let click = frames
        .iter()
        .position(|(_, changed)| *changed)
        .expect("a frame reports the change");
    assert_eq!(
        frames[click].0,
        DragAction::BoxZoom,
        "the click frame reports the new tool: {frames:?}"
    );
    assert_eq!(
        frames.iter().filter(|(_, changed)| *changed).count(),
        1,
        "once: {frames:?}"
    );
    h.state_mut().frames.clear();
    h.get_by_label("Fit").click();
    h.run_steps(3);
    assert!(
        h.state()
            .frames
            .iter()
            .all(|(tool, changed)| *tool == DragAction::BoxZoom && !changed),
        "Fit is not a tool change: {:?}",
        h.state().frames
    );
}

// ---- #7. Escape and arrows are taken only when they act ----

#[derive(Default)]
struct Keyed {
    pie: bool,
    keys: Vec<bool>,
    selected: bool,
    rect: Option<egui::Rect>,
    plot: Option<egui::Rect>,
}

fn show_keyed(ui: &mut egui::Ui, k: &mut Keyed) {
    let xs: Vec<f64> = (0..30).map(f64::from).collect();
    let r = if k.pie {
        PieChart::new("keyed pie").show(ui, |pie| {
            pie.slice(Slice::new("a", 3.0).color(RED));
            pie.slice(Slice::new("b", 2.0).color(BLUE));
        })
    } else {
        Plot::new("keyed").show(ui, |plot| {
            plot.line(Line::new("l", xs.as_slice(), xs.as_slice()).width(4.0))
        })
    };
    k.keys.push(r.interaction.consumed.keys);
    k.selected = r.selected_data.is_some();
    k.rect = Some(r.response.rect);
    k.plot = r.plot_rect;
}

#[test]
fn escape_and_arrows_are_taken_only_when_they_act() {
    for pie in [false, true] {
        let rs = render_state();
        let mut h = harness(
            &rs,
            show_keyed,
            Keyed {
                pie,
                ..Keyed::default()
            },
        );
        h.run_steps(3);
        // Focus without a selection: a click away from the data.
        let rect = h.state().rect.expect("rect");
        let empty = if pie {
            rect.left_top() + egui::vec2(4.0, 4.0)
        } else {
            let plot = h.state().plot.expect("plot");
            egui::pos2(
                plot.left() + 0.8 * plot.width(),
                plot.top() + 0.8 * plot.height(),
            )
        };
        click_at(&mut h, empty);
        assert!(!h.state().selected, "pie {pie}: nothing selected");
        h.state_mut().keys.clear();
        for key in [egui::Key::Escape, egui::Key::ArrowRight] {
            h.key_press(key);
            h.run_steps(2);
        }
        assert!(
            h.state().keys.iter().all(|taken| !taken),
            "pie {pie}: with nothing selected the keys are left to the parent"
        );
        // A selection: the arrows step it and are taken.
        let on_data = if pie {
            // The red slice's centroid.
            let image = h.render().expect("render");
            let (sum, n) = image
                .enumerate_pixels()
                .filter(|(_, _, p)| near(p, RED, 60))
                .fold((egui::Vec2::ZERO, 0.0), |(sum, n), (x, y, _)| {
                    (sum + egui::vec2(x as f32, y as f32), n + 1.0)
                });
            (sum / n).to_pos2()
        } else {
            let plot = h.state().plot.expect("plot");
            // The line y = x from (0, 0) to (29, 29): its middle.
            plot.center()
        };
        click_at(&mut h, on_data);
        assert!(h.state().selected, "pie {pie}: a selection");
        h.state_mut().keys.clear();
        h.key_press(egui::Key::ArrowRight);
        h.run_steps(2);
        assert!(
            h.state().keys.iter().any(|taken| *taken),
            "pie {pie}: the arrow is taken"
        );
    }
}

// ---- #8 (as decided on #621): with both drag actions off, no drag is the plot's ----

#[test]
fn with_both_drag_actions_off_a_tick_label_drag_does_nothing() {
    let rs = render_state();
    let xs: Vec<f64> = (0..50).map(f64::from).collect();
    let ys: Vec<f64> = xs.iter().map(|x| (x * 0.2).sin()).collect();
    let mut h = harness(
        &rs,
        move |ui, s: &mut Shown| {
            let r = Plot::new("no drags")
                .primary_drag(DragAction::None)
                .secondary_drag(DragAction::None)
                .allow_axis_zoom_drag(true)
                .show(ui, |plot| {
                    plot.line(Line::new("l", xs.as_slice(), ys.as_slice()))
                });
            s.record(&r);
        },
        Shown::default(),
    );
    h.run_steps(3);
    let before = h.state().bounds.expect("bounds");
    let plot = h.state().plot_rect.expect("plot");
    drag(
        &mut h,
        egui::pos2(plot.center().x, plot.bottom() + 8.0),
        egui::vec2(-20.0, 0.0),
        3,
    );
    // The user's decision on #621: both drags off, the plot senses no drag
    // at all, the tick-label zoom included.
    let after = h.state().bounds.expect("bounds");
    assert_eq!(after, before, "no zoom: {before:?} -> {after:?}");
}

// ---- #9. A band's explicit colour holds on both edges under a theme ----

#[test]
fn a_bands_explicit_colour_holds_on_both_edges_under_a_named_theme() {
    let rs = render_state();
    let xs: Vec<f64> = (0..40).map(f64::from).collect();
    let lower: Vec<f64> = xs.iter().map(|x| (x * 0.2).sin()).collect();
    let upper: Vec<f64> = lower.iter().map(|y| y + 4.0).collect();
    let mut h = harness(
        &rs,
        move |ui, s: &mut Shown| {
            let r = Plot::new("band colour")
                .style(egui_figure::FiggyStyle::named(
                    egui_figure::ThemeFamily::Gallery,
                ))
                .show(ui, |plot| {
                    plot.band(
                        egui_figure::Band::new(
                            "b",
                            xs.as_slice(),
                            lower.as_slice(),
                            upper.as_slice(),
                        )
                        .color(RED),
                    );
                });
            s.record(&r);
        },
        Shown::default(),
    );
    h.run_steps(3);
    let image = h.render().expect("render");
    let plot = h.state().plot_rect.expect("plot");
    let bounds = h.state().bounds.expect("bounds");
    // Along each edge's own curve: the share of pixel columns with red
    // within two pixels of it (the fill between them is translucent).
    let along = |edge: &dyn Fn(f64) -> f64| {
        let (mut hits, mut columns) = (0, 0);
        for px in (plot.left() as u32 + 6)..(plot.right() as u32 - 6) {
            let fx = (f64::from(px) - f64::from(plot.left())) / f64::from(plot.width());
            let x = bounds.min[0] + fx * (bounds.max[0] - bounds.min[0]);
            if !(0.0..=39.0).contains(&x) {
                continue;
            }
            let fy = (edge(x) - bounds.min[1]) / (bounds.max[1] - bounds.min[1]);
            let py = plot.bottom() - fy as f32 * plot.height();
            columns += 1;
            if (-2..=2).any(|dy| {
                let y = (py as i32 + dy).clamp(0, image.height() as i32 - 1) as u32;
                near(image.get_pixel(px, y), RED, 30)
            }) {
                hits += 1;
            }
        }
        f64::from(hits) / f64::from(columns.max(1))
    };
    let lower_edge = |x: f64| (x * 0.2).sin();
    let upper_edge = |x: f64| (x * 0.2).sin() + 4.0;
    let (upper_ink, lower_ink) = (along(&upper_edge), along(&lower_edge));
    assert!(upper_ink > 0.8, "the upper edge is red: {upper_ink}");
    assert!(lower_ink > 0.8, "the lower edge is red too: {lower_ink}");
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

// ---- 2.4. The hover tooltip shows the datum's values ----

struct Readout {
    bars: bool,
    hosted: bool,
    shown: Shown,
}

#[test]
fn the_tooltip_shows_the_hovered_datums_values() {
    for (bars, hosted) in [(false, false), (true, false), (false, true)] {
        let rs = render_state();
        let mut h = harness(
            &rs,
            |ui, s: &mut Readout| {
                let xs: Vec<f64> = (0..30).map(f64::from).collect();
                let ys: Vec<f64> = xs.iter().map(|x| x * 2.0).collect();
                let values = [3.0, 7.5, 4.0];
                let r = Plot::new("readout").show(ui, |plot| {
                    if s.bars {
                        plot.bar_chart(
                            egui_figure::BarChart::new("sales", &values[..])
                                .categories(["mon", "tue", "wed"]),
                        );
                    } else if s.hosted {
                        // A host's own source: lent through `HostColumn`.
                        plot.line(
                            Line::new(
                                "twice",
                                HostColumn(xs.as_slice()),
                                HostColumn(ys.as_slice()),
                            )
                            .width(4.0),
                        );
                    } else {
                        // `&Vec<f64>` as it is.
                        plot.line(Line::new("twice", &xs, &ys).width(4.0));
                    }
                });
                s.shown.record(&r);
            },
            Readout {
                bars,
                hosted,
                shown: Shown::default(),
            },
        );
        h.run_steps(3);
        let plot = h.state().shown.plot_rect.expect("plot");
        let b = h.state().shown.bounds.expect("bounds");
        let to_screen = |x: f64, y: f64| {
            egui::pos2(
                plot.left() + ((x - b.min[0]) / (b.max[0] - b.min[0])) as f32 * plot.width(),
                plot.bottom() - ((y - b.min[1]) / (b.max[1] - b.min[1])) as f32 * plot.height(),
            )
        };
        // The middle of bar 1 (7.5), or the line's point at x = 10.
        let at = if bars {
            to_screen(1.0, 3.5)
        } else {
            to_screen(10.0, 20.0)
        };
        h.hover_at(at);
        h.run_steps(8);
        if hosted {
            // The datum is named, without values.
            assert!(
                h.query_by_label_contains("twice #10").is_some(),
                "the datum is named"
            );
            assert!(
                h.query_by_label_contains("y = 20").is_none(),
                "without values"
            );
            continue;
        }
        let expected = if bars { "value = 7.5" } else { "y = 20" };
        assert!(
            h.query_by_label_contains(expected).is_some(),
            "bars {bars}: the tooltip names the value ({expected})"
        );
        if bars {
            assert!(
                h.query_by_label_contains("tue").is_some(),
                "and the category"
            );
        } else {
            assert!(h.query_by_label_contains("x = 10").is_some(), "and x");
        }
    }
}

// ---- Review of #619, 1: with no drag action, a data-area drag is the parent's ----

struct Scrolled2 {
    plot: Option<egui::Rect>,
    consumed: Vec<bool>,
    bounds: Option<PlotBounds>,
}

#[test]
fn with_no_drag_action_a_drag_in_the_data_area_reaches_the_parent() {
    let rs = render_state();
    let xs: Vec<f64> = (0..50).map(f64::from).collect();
    let mut h = harness(
        &rs,
        move |ui, s: &mut Scrolled2| {
            // A mouse drag scrolls the page (egui's default is touch only).
            egui::ScrollArea::vertical()
                .scroll_source(egui::scroll_area::ScrollSource::ALL)
                .show(ui, |ui| {
                    ui.add_space(20.0);
                    let r = Plot::new("no drag")
                        .height(200.0)
                        .primary_drag(DragAction::None)
                        .secondary_drag(DragAction::None)
                        .show(ui, |plot| plot.line(Line::new("l", &xs, &xs)));
                    s.plot = r.plot_rect;
                    s.bounds = r.bounds;
                    s.consumed.push(r.interaction.consumed.primary_drag);
                    ui.add_space(1200.0);
                });
        },
        Scrolled2 {
            plot: None,
            consumed: Vec::new(),
            bounds: None,
        },
    );
    h.run_steps(3);
    let before = h.state().plot.expect("plot");
    let bounds = h.state().bounds.expect("bounds");
    h.state_mut().consumed.clear();
    drag(&mut h, before.center(), egui::vec2(0.0, -40.0), 4);
    let after = h.state().plot.expect("plot");
    assert!(
        after.top() < before.top() - 20.0,
        "the page scrolled: {before:?} -> {after:?}"
    );
    assert!(
        h.state().consumed.iter().all(|c| !c),
        "the plot took no drag"
    );
    assert_eq!(
        h.state().bounds.expect("bounds"),
        bounds,
        "and moved nothing"
    );
}

// ---- Review of #619, 2: removing a host style brings back the default chrome ----

struct Restyled {
    styled: bool,
    live: bool,
}

fn show_restyled(ui: &mut egui::Ui, s: &mut Restyled) {
    let xs: Vec<f64> = (0..50).map(f64::from).collect();
    let ys: Vec<f64> = xs.iter().map(|x| (x * 0.2).sin()).collect();
    let style = s
        .styled
        .then(|| egui_figure::FiggyStyle::named(egui_figure::ThemeFamily::Gallery));
    if s.live {
        let samples: Vec<f32> = ys.iter().map(|y| *y as f32).collect();
        let channels = [samples.as_slice()];
        let source = MonotonicSlices::new(0.0, 1.0, &channels);
        let mut plot = MonotonicPlot::new("restyled live").x_axis_label("t");
        if let Some(style) = style {
            plot = plot.style(style);
        }
        plot.show(ui, |plot| {
            plot.group(MonotonicGroup::new("g", &source).line(MonotonicLine::new("s")));
        });
    } else {
        let mut plot = Plot::new("restyled").x_axis_label("t");
        if let Some(style) = style {
            plot = plot.style(style);
        }
        plot.show(ui, |plot| plot.line(Line::new("l", &xs, &ys)));
    }
}

#[test]
fn removing_a_host_style_brings_back_the_default_chrome() {
    for live in [false, true] {
        let rs = render_state();
        let mut h = harness(&rs, show_restyled, Restyled { styled: true, live });
        h.run_steps(3);
        let styled = h.render().expect("render");
        h.state_mut().styled = false;
        h.run_steps(4);
        let unstyled = h.render().expect("render");
        drop(h);
        let rs = render_state();
        let mut fresh = harness(
            &rs,
            show_restyled,
            Restyled {
                styled: false,
                live,
            },
        );
        fresh.run_steps(7);
        let expected = fresh.render().expect("render");
        let differ = |a: &image::RgbaImage, b: &image::RgbaImage| {
            a.pixels()
                .zip(b.pixels())
                .filter(|(p, q)| (0..3).any(|i| p.0[i].abs_diff(q.0[i]) > 24))
                .count()
        };
        let total = (styled.width() * styled.height()) as usize;
        assert!(
            differ(&styled, &expected) > total / 20,
            "live {live}: the theme shows"
        );
        assert!(
            differ(&unstyled, &expected) < total / 200,
            "live {live}: with the style removed the plot draws as an unstyled one ({} px differ)",
            differ(&unstyled, &expected)
        );
    }
}

// ---- Review of #619, 4 (the user's decision): an export is what the screen shows ----

#[test]
fn an_export_is_what_the_screen_shows() {
    let samples: Vec<f32> = (0..50).map(|i| (i as f32 * 0.2).sin()).collect();
    for live in [false, true] {
        for dark in [true, false] {
            let rs = render_state();
            let mut h = harness(
                &rs,
                show_moded,
                Moded {
                    dark,
                    live,
                    shown: Shown::default(),
                },
            );
            // The pointer away from the plot: no hover on screen.
            h.hover_at(egui::pos2(479.0, 319.0));
            h.run_steps(3);
            let screen = h.render().expect("render");
            let id = h.state().shown.id.expect("id");
            let rect = h.state().shown.rect.expect("rect");
            let png = if live {
                let channels = [samples.as_slice()];
                let source = MonotonicSlices::new(0.0, 1.0, &channels);
                let groups = [MonotonicGroup::new("g", &source).line(MonotonicLine::new("s"))];
                MonotonicPlot::export_png(&h.ctx, id, egui_figure::ExportScale::X1, &groups)
                    .expect("export")
            } else {
                egui_figure::export_png(&h.ctx, id, egui_figure::ExportScale::X1).expect("export")
            };
            let export = image::load_from_memory(&png).expect("png").to_rgba8();
            assert_eq!(
                (export.width(), export.height()),
                (rect.width() as u32, rect.height() as u32),
                "the export is the widget's size"
            );
            // Opaque: the panel fill, not transparency.
            assert!(
                export.pixels().all(|p| p.0[3] == 255),
                "live {live}, dark {dark}: opaque"
            );
            let (x0, y0) = (rect.left() as u32, rect.top() as u32);
            let differ = export
                .enumerate_pixels()
                .filter(|(x, y, p)| {
                    let q = screen.get_pixel(x0 + x, y0 + y);
                    (0..3).any(|i| p.0[i].abs_diff(q.0[i]) > 24)
                })
                .count();
            let total = (export.width() * export.height()) as usize;
            assert!(
                differ * 200 < total,
                "live {live}, dark {dark}: the export is the screen ({differ} of {total} px differ)"
            );
        }
    }
}

// ---- Review of #619, 5: a live line with an id stays hidden as its name changes ----

struct LiveLabel {
    label: String,
    shown: Shown,
}

#[test]
fn a_hidden_live_line_with_an_id_stays_hidden_when_its_name_changes() {
    let rs = render_state();
    let mut h = harness(
        &rs,
        |ui, s: &mut LiveLabel| {
            let a: Vec<f32> = (0..200).map(|i| (i as f32 * 0.05).sin()).collect();
            let b: Vec<f32> = a.iter().map(|y| y + 3.0).collect();
            let channels = [a.as_slice(), b.as_slice()];
            let source = MonotonicSlices::new(0.0, 1.0, &channels);
            let r = MonotonicPlot::new("live labels")
                .legend(egui_figure::Legend::default())
                .show(ui, |plot| {
                    plot.group(
                        MonotonicGroup::new("g", &source)
                            .line(
                                MonotonicLine::new(s.label.clone())
                                    .id("signal")
                                    .color(RED)
                                    .width(3.0),
                            )
                            .line(MonotonicLine::new("other").color(BLUE).width(3.0)),
                    );
                });
            s.shown.record(&r);
        },
        LiveLabel {
            label: "sig (60 fps)".to_owned(),
            shown: Shown::default(),
        },
    );
    h.run_steps(3);
    let image = h.render().expect("render");
    let red = count(&image, RED);
    assert!(red > 200, "the line draws: {red}");
    click_at(&mut h, swatch(&image, RED));
    assert!(count(&h.render().expect("render"), RED) < red / 4, "hidden");
    h.state_mut().label = "sig (59 fps)".to_owned();
    h.run_steps(3);
    assert!(
        count(&h.render().expect("render"), RED) < red / 4,
        "still hidden after the name changed"
    );
    assert!(
        h.state().shown.errors.is_empty(),
        "{:?}",
        h.state().shown.errors
    );
}

// ---- Review of #619, 6 and 7: containers, a short toolbox plot, polar readout ----

#[test]
fn boxed_and_shared_slices_draw_and_a_short_toolbox_plot_keeps_its_data_area() {
    let rs = render_state();
    let xs: Box<[f64]> = (0..30).map(f64::from).collect();
    let ys: std::sync::Arc<[f64]> = xs.iter().map(|x| x * 2.0).collect();
    let mut h = harness(
        &rs,
        move |ui, s: &mut Shown| {
            let r = Plot::new("short")
                .toolbox(true)
                .height(60.0)
                .show(ui, |plot| plot.line(Line::new("l", &xs, &ys)));
            s.record(&r);
        },
        Shown::default(),
    );
    h.run_steps(3);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    let plot = h.state().plot_rect.expect("a data area");
    assert!(plot.height() > 10.0, "the toolbox gives way: {plot:?}");
    assert!(
        h.query_by_label("Fit").is_none(),
        "no toolbox on a 60 pt plot"
    );
}

#[test]
fn a_polar_readout_names_angle_and_radius() {
    let rs = render_state();
    let mut h = harness(
        &rs,
        |ui, s: &mut Shown| {
            let theta: Vec<f64> = (0..=36).map(|i| f64::from(i) * 10.0).collect();
            let r: Vec<f64> = theta.iter().map(|_| 1.0).collect();
            let resp = PolarPlot::new("polar readout")
                .width(300.0)
                .height(300.0)
                .show(ui, |plot| {
                    plot.points(
                        egui_figure::Points::new("ring", &theta, &r)
                            .radius(6.0)
                            .color(RED),
                    )
                });
            s.record(&resp);
        },
        Shown::default(),
    );
    h.run_steps(3);
    let image = h.render().expect("render");
    let at = image
        .enumerate_pixels()
        .find(|(_, _, p)| near(p, RED, 40))
        .map(|(x, y, _)| egui::pos2(x as f32 + 3.0, y as f32 + 3.0))
        .expect("a marker");
    h.hover_at(at);
    h.run_steps(8);
    assert!(
        h.query_by_label_contains("radius = 1").is_some(),
        "the radius is named"
    );
    assert!(
        h.query_by_label_contains("angle = ").is_some(),
        "and the angle"
    );
}

//! Tests for the usability review of the egui preview (d1f85d51). Each
//! fails on the code before its fix, where the review found it.
#![cfg(not(target_arch = "wasm32"))]

use egui_figure::{
    Candles, DragAction, FiggyContext, FiggyOptions, Line, Line3D, MonotonicGroup, MonotonicLine,
    MonotonicPlot, MonotonicSlices, Plot, Plot3D, PlotBounds, Points3D,
};
use egui_kittest::Harness;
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
    plot_rect: Option<egui::Rect>,
    bounds: Option<PlotBounds>,
    following: Option<bool>,
    errors: Vec<String>,
}

impl Shown {
    fn record<R>(&mut self, r: &egui_figure::PlotResponse<R>) {
        self.id = Some(r.id);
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
                    .id(egui::Id::new("first"))
                    .color(RED)
                    .width(3.0),
            );
            plot.line(
                Line::new(second, xs.as_slice(), b.as_slice())
                    .id(egui::Id::new("second"))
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

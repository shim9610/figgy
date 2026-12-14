//! Tests for the fixes of the blind usability test (#686). Each fails on
//! the code before its fix.
#![cfg(not(target_arch = "wasm32"))]

use egui_figure::{FiggyContext, FiggyOptions, Line, Plot3D, PolarPlot, Surface};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};

fn render_state() -> egui_wgpu::RenderState {
    create_render_state(
        default_wgpu_setup(),
        egui_wgpu::RendererOptions::PREDICTABLE,
    )
}

fn harness<'a, S: 'a>(
    rs: &egui_wgpu::RenderState,
    size: egui::Vec2,
    mut app: impl FnMut(&mut egui::Ui, &mut S) + 'a,
    state: S,
) -> Harness<'a, S> {
    let installed = rs.clone();
    Harness::builder()
        .with_size(size)
        .with_pixels_per_point(1.0)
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

#[derive(Default)]
struct Shown {
    plot_rect: Option<egui::Rect>,
    view_changed: bool,
    errors: Vec<String>,
}

impl Shown {
    fn record<R>(&mut self, r: &egui_figure::PlotResponse<R>) {
        self.plot_rect = r.plot_rect;
        self.view_changed |= r.interaction.view_changed;
        if let Some(e) = &r.error {
            self.errors.push(e.to_string());
        }
    }
}

/// Three wheel notches at `at`, `dy` points each, with `modifiers`.
fn wheel<S>(h: &mut Harness<'_, S>, at: egui::Pos2, dy: f32, modifiers: egui::Modifiers) {
    for _ in 0..3 {
        h.hover_at(at);
        h.event_modifiers(
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, dy),
                modifiers,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
            },
            modifiers,
        );
        h.step();
    }
    h.run_steps(30);
}

/// Pixels of `a` and `b` that differ, farther than `radius` from `center`.
fn changed_outside(
    a: &image::RgbaImage,
    b: &image::RgbaImage,
    center: egui::Pos2,
    radius: f32,
) -> usize {
    a.enumerate_pixels()
        .filter(|(x, y, p)| {
            let d = egui::pos2(*x as f32 + 0.5, *y as f32 + 0.5).distance(center);
            d > radius && b.get_pixel(*x, *y) != *p
        })
        .count()
}

fn rose() -> (Vec<f64>, Vec<f64>) {
    let theta: Vec<f64> = (0..=360).map(f64::from).collect();
    let r = theta
        .iter()
        .map(|t| 10.0 * (3.0 * t.to_radians()).cos().abs())
        .collect();
    (theta, r)
}

// ---- 1. A polar zoom keeps the angle ticks ----

#[test]
fn a_polar_zoom_moves_the_radius_and_keeps_the_angle_ticks() {
    let rs = render_state();
    let (theta, r) = rose();
    let mut h = harness(
        &rs,
        egui::vec2(420.0, 420.0),
        move |ui, s: &mut Shown| {
            let shown = PolarPlot::new("rose")
                .show_tooltip(false)
                .show(ui, |plot| plot.line(Line::new("gain", &theta, &r)));
            s.record(&shown);
        },
        Shown::default(),
    );
    h.run_steps(3);
    let plot = h.state().plot_rect.expect("plot");
    let away = egui::pos2(2.0, 2.0);
    h.hover_at(away);
    h.run_steps(3);
    let before = h.render().expect("render");
    wheel(&mut h, plot.center(), 60.0, egui::Modifiers::CTRL);
    h.hover_at(away);
    h.run_steps(3);
    let after = h.render().expect("render");
    assert!(h.state().view_changed, "the wheel zoomed the radius");
    // The circle sits inside the panel less a band for the angle labels:
    // its edge is at about 0.78 of the half width at this size, where the
    // zoomed line's stroke now ends. The angle labels, from 0.83 out, stay
    // where they were.
    let radius = plot.width().min(plot.height()) * 0.5 * 0.82;
    let center = plot.center();
    let changed = changed_outside(&before, &after, center, radius);
    assert_eq!(changed, 0, "the angle labels moved ({changed} pixels)");
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

// ---- 1b. A polar plot's pointer readout is an angle and a radius ----

#[test]
fn a_polar_plots_pointer_readout_names_angle_and_radius() {
    let rs = render_state();
    let (theta, r) = rose();
    let mut h = harness(
        &rs,
        egui::vec2(420.0, 420.0),
        move |ui, s: &mut Shown| {
            let shown =
                PolarPlot::new("rose").show(ui, |plot| plot.line(Line::new("gain", &theta, &r)));
            s.record(&shown);
        },
        Shown::default(),
    );
    h.run_steps(3);
    let plot = h.state().plot_rect.expect("plot");
    // Between two petals, away from the line.
    let at = plot.center() + egui::vec2(plot.width() * 0.3, -plot.width() * 0.17);
    h.hover_at(at);
    h.run_steps(8);
    assert!(
        h.query_by_label_contains("angle = ").is_some(),
        "the readout names the angle"
    );
    assert!(h.query_by_label_contains("radius = ").is_some());
    assert!(h.query_by_label_contains("x = ").is_none());
}

// ---- 2. A 3D wheel zoom that moves no pixel is no move ----

fn show_surface(ui: &mut egui::Ui, s: &mut Shown) {
    let x: Vec<f64> = (0..20).map(|i| f64::from(i) * 0.5 - 5.0).collect();
    let heights: Vec<Vec<f64>> = x
        .iter()
        .map(|a| x.iter().map(|b| (-(a * a + b * b) / 8.0).exp()).collect())
        .collect();
    let shown = Plot3D::new("hill").show_tooltip(false).show(ui, |plot| {
        plot.surface(Surface::new(
            "hill",
            &x[..],
            &x[..],
            heights.iter().map(Vec::as_slice),
        ));
    });
    s.record(&shown);
}

#[test]
fn a_3d_wheel_in_from_the_first_fit_moves_nothing_and_reports_no_move() {
    let rs = render_state();
    let mut h = harness(
        &rs,
        egui::vec2(480.0, 360.0),
        show_surface,
        Shown::default(),
    );
    h.run_steps(3);
    let plot = h.state().plot_rect.expect("plot");
    let away = egui::pos2(2.0, 2.0);
    h.hover_at(away);
    h.run_steps(3);
    let before = h.render().expect("render");
    h.state_mut().view_changed = false;
    // A wheel up zooms in: the box is already at its first fit.
    wheel(&mut h, plot.center(), 60.0, egui::Modifiers::NONE);
    h.hover_at(away);
    h.run_steps(3);
    let after = h.render().expect("render");
    assert_eq!(
        changed_outside(&before, &after, egui::Pos2::ZERO, -1.0),
        0,
        "the picture is the same"
    );
    // The wheel stays the zoom's, as at any zoom limit (the input policy
    // takes the wheel the zoom modifiers own while the zoom acts).
    assert!(!h.state().view_changed, "no move is reported");
    // A wheel down still zooms out.
    wheel(&mut h, plot.center(), -60.0, egui::Modifiers::NONE);
    assert!(h.state().view_changed, "a wheel down zooms out");
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

//! Tests for the fixes of the blind usability test (#686). Each fails on
//! the code before its fix.
#![cfg(not(target_arch = "wasm32"))]

use egui_figure::{
    BoxPlot, Error, FiggyContext, FiggyOptions, FiggyStyle, Line, MonotonicBuffer, MonotonicGroup,
    MonotonicLine, MonotonicPlot, Plot, Plot3D, PolarPlot, Surface, ThemeFamily,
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

fn harness<'a, S: 'a>(
    rs: &egui_wgpu::RenderState,
    size: egui::Vec2,
    app: impl FnMut(&mut egui::Ui, &mut S) + 'a,
    state: S,
) -> Harness<'a, S> {
    harness_at(rs, size, 1.0, app, state)
}

fn harness_at<'a, S: 'a>(
    rs: &egui_wgpu::RenderState,
    size: egui::Vec2,
    pixels_per_point: f32,
    app: impl FnMut(&mut egui::Ui, &mut S) + 'a,
    state: S,
) -> Harness<'a, S> {
    build(rs, size, pixels_per_point, true, app, state)
}

/// A harness that never draws: for the pool's accounting, which the
/// uploads in `show` decide. Drawing millions of points each step can
/// outlast the harness's GPU wait on a software adapter (WARP).
fn unrendered<'a, S: 'a>(
    rs: &egui_wgpu::RenderState,
    size: egui::Vec2,
    app: impl FnMut(&mut egui::Ui, &mut S) + 'a,
    state: S,
) -> Harness<'a, S> {
    build(rs, size, 1.0, false, app, state)
}

fn build<'a, S: 'a>(
    rs: &egui_wgpu::RenderState,
    size: egui::Vec2,
    pixels_per_point: f32,
    render_every_step: bool,
    mut app: impl FnMut(&mut egui::Ui, &mut S) + 'a,
    state: S,
) -> Harness<'a, S> {
    let installed = rs.clone();
    Harness::builder()
        .with_size(size)
        .with_pixels_per_point(pixels_per_point)
        .with_step_dt(1.0 / 60.0)
        .with_render_every_step(render_every_step)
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

// ---- 3. A refused upload leaves nothing in the pool ----

struct Two {
    big: Vec<f64>,
    fits: Vec<f64>,
    show_big: bool,
    errors: [Option<String>; 2],
    in_use: u64,
}

#[test]
fn a_plot_refused_at_creation_leaves_no_columns_behind() {
    let rs = render_state();
    // The device holds about 16.7M f64 values: the first plot's x fits, its y
    // does not; the second plot's 16M fit an empty pool.
    let mut h = unrendered(
        &rs,
        egui::vec2(480.0, 360.0),
        |ui, s: &mut Two| {
            if s.show_big {
                let r = Plot::new("big")
                    .height(150.0)
                    .show(ui, |plot| plot.line(Line::new("big", &s.big, &s.big)));
                s.errors[0] = r.error.map(|e| e.to_string());
            }
            let r = Plot::new("fits")
                .height(150.0)
                .show(ui, |plot| plot.line(Line::new("fits", &s.fits, &s.fits)));
            s.errors[1] = r.error.map(|e| e.to_string());
            let figgy = FiggyContext::get(ui.ctx()).expect("context");
            s.in_use = figgy.capacity().expect("capacity").values_in_use;
        },
        Two {
            big: (0..9_000_000).map(f64::from).collect(),
            fits: (0..8_000_000).map(f64::from).collect(),
            show_big: true,
            errors: [None, None],
            in_use: 0,
        },
    );
    h.run_steps(2);
    assert!(
        h.state().errors[0]
            .as_deref()
            .is_some_and(|e| e.contains("could not be uploaded")),
        "the big plot is refused: {:?}",
        h.state().errors
    );
    // The big plot frees what it uploaded before the refusal, so the
    // other plot fits, in the same frame or once the big one is gone.
    h.state_mut().show_big = false;
    h.run_steps(2);
    let figgy = FiggyContext::get(&h.ctx).expect("context");
    figgy.clear_unused().expect("clear");
    h.run_steps(2);
    assert_eq!(h.state().errors[1], None, "the second plot fits");
    // Each resident column region holds a 16-byte header before its
    // values and is padded to the pool's 256-byte alignment (#630), so
    // the two 8M-value columns occupy one aligned block more each. The
    // capacity counts 4-byte `f32` values, two per f64 value (#592).
    let column_values = (8_000_000u64 * 8 + 16).div_ceil(256) * 256 / 4;
    assert_eq!(
        h.state().in_use,
        2 * column_values,
        "only the second plot's columns"
    );
}

struct Growing {
    small: Vec<f64>,
    big: Vec<f64>,
    grown: bool,
    id: Option<egui::Id>,
    error: Option<String>,
    in_use: u64,
}

#[test]
fn columns_uploaded_before_a_refusal_are_freed_with_the_plot() {
    let rs = render_state();
    let mut h = unrendered(
        &rs,
        egui::vec2(480.0, 320.0),
        |ui, s: &mut Growing| {
            let r = Plot::new("growing").show(ui, |plot| {
                plot.line(Line::new("line", &s.small, &s.small));
                // A new item: new columns, the first of which fits.
                if s.grown {
                    plot.line(Line::new("added", &s.big, &s.big));
                }
            });
            s.id = Some(r.id);
            s.error = r.error.map(|e| e.to_string());
            let figgy = FiggyContext::get(ui.ctx()).expect("context");
            s.in_use = figgy.capacity().expect("capacity").values_in_use;
        },
        Growing {
            small: (0..1_000).map(f64::from).collect(),
            big: (0..9_000_000).map(f64::from).collect(),
            grown: false,
            id: None,
            error: None,
            in_use: 0,
        },
    );
    h.run_steps(2);
    assert_eq!(h.state().error, None);
    // The new item's x column fits, its y does not.
    h.state_mut().grown = true;
    h.run_steps(2);
    assert!(h.state().error.is_some(), "the grown data is refused");
    let id = h.state().id.expect("id");
    let figgy = FiggyContext::get(&h.ctx).expect("context");
    figgy.forget(&h.ctx, id).expect("forget");
    let used = figgy.capacity().expect("capacity").values_in_use;
    assert_eq!(
        used, 0,
        "the plot's columns, refused frame's included, are freed"
    );
}

// ---- 2nd round: margins, display scale, duplicate ids, ink ----

struct Sized {
    height: f32,
    xs: Vec<f64>,
    ys: Vec<f64>,
    plot_rect: Option<egui::Rect>,
}

fn sine() -> (Vec<f64>, Vec<f64>) {
    let xs: Vec<f64> = (0..100).map(|i| f64::from(i) * 0.1).collect();
    let ys = xs.iter().map(|x| x.sin()).collect();
    (xs, ys)
}

/// The plot rect of a sine plot shown at each height in turn, at
/// `pixels_per_point`.
fn plot_rects(heights: &[f32], pixels_per_point: f32) -> Vec<egui::Rect> {
    let rs = render_state();
    let (xs, ys) = sine();
    let mut h = harness_at(
        &rs,
        egui::vec2(500.0, 340.0),
        pixels_per_point,
        |ui, s: &mut Sized| {
            let r = Plot::new("sized")
                .width(480.0)
                .height(s.height)
                .show(ui, |plot| plot.line(Line::new("sine", &s.xs, &s.ys)));
            s.plot_rect = r.plot_rect;
        },
        Sized {
            height: heights[0],
            xs,
            ys,
            plot_rect: None,
        },
    );
    heights
        .iter()
        .map(|height| {
            h.state_mut().height = *height;
            h.run_steps(4);
            h.state().plot_rect.expect("plot rect")
        })
        .collect()
}

#[test]
fn a_plot_made_short_takes_its_margins_back_when_it_grows() {
    let roomy = plot_rects(&[300.0], 1.0)[0];
    // Made short, grown; shrunk to a sliver and grown again.
    let rects = plot_rects(&[45.0, 300.0, 300.0, 45.0, 300.0], 1.0);
    for (step, rect) in [(1, rects[1]), (2, rects[2]), (4, rects[4])] {
        assert_eq!(
            rect, roomy,
            "step {step}: the margins of a plot made at 300"
        );
    }
}

#[test]
fn the_default_chrome_keeps_its_size_in_points_on_a_hidpi_display() {
    let one = plot_rects(&[300.0], 1.0)[0];
    let two = plot_rects(&[300.0], 2.0)[0];
    // The margins hold the labels, which are as tall in points at 2x as
    // at 1x: the plot rect, in points, stays within a point or two.
    for (a, b) in [
        (one.min.x, two.min.x),
        (one.min.y, two.min.y),
        (one.max.x, two.max.x),
        (one.max.y, two.max.y),
    ] {
        assert!((a - b).abs() <= 2.0, "1x {one:?} and 2x {two:?}");
    }
}

#[derive(Default)]
struct Twice {
    rects: [Option<egui::Rect>; 2],
    errors: [Option<String>; 2],
    duplicate: bool,
}

#[test]
fn two_plots_with_one_id_report_it_instead_of_drawing_blank() {
    let rs = render_state();
    let (xs, ys) = sine();
    let mut h = harness(
        &rs,
        egui::vec2(480.0, 400.0),
        |ui, s: &mut Twice| {
            // egui's own clash marker paints a glyph the test fonts lack.
            ui.ctx()
                .options_mut(|options| options.warn_on_id_clash = false);
            for index in 0..2 {
                let r = Plot::new("same")
                    .height(150.0)
                    .show(ui, |plot| plot.line(Line::new("sine", &xs, &ys)));
                s.rects[index] = r.plot_rect;
                s.duplicate |= matches!(r.error, Some(Error::DuplicateId { .. }));
                s.errors[index] = r.error.map(|e| e.to_string());
            }
        },
        Twice::default(),
    );
    h.run_steps(4);
    let s = h.state();
    assert!(s.rects[0].is_some(), "the first plot draws: {:?}", s.errors);
    assert_eq!(s.errors[0], None);
    assert!(s.duplicate, "the second names the clash: {:?}", s.errors);
}

#[test]
fn box_whiskers_take_the_visuals_ink_without_a_host_style() {
    let rs = render_state();
    let mut h = harness(
        &rs,
        egui::vec2(400.0, 400.0),
        |ui, s: &mut Shown| {
            ui.ctx().set_visuals(egui::Visuals::dark());
            let r = Plot::new("box").show(ui, |plot| {
                plot.box_plot(BoxPlot::new("b", &[0.0], &[4.0], &[5.0], &[6.0], &[10.0]))
            });
            s.record(&r);
        },
        Shown::default(),
    );
    h.run_steps(4);
    let plot = h.state().plot_rect.expect("plot");
    let image = h.render().expect("render");
    let ink = egui::Visuals::dark().text_color();
    // The whiskers run up and down the box's centre line, which is the
    // plot's: count the pixels there drawn in the text ink.
    let x = plot.center().x as u32;
    let inked = (plot.min.y as u32..plot.max.y as u32)
        .filter(|y| {
            let [r, g, b, _] = image.get_pixel(x, *y).0;
            let [ir, ig, ib, _] = ink.to_array();
            [(r, ir), (g, ig), (b, ib)]
                .iter()
                .all(|(a, b)| a.abs_diff(*b) <= 24)
        })
        .count();
    assert!(inked > 40, "{inked} whisker pixels in the text ink");
}

struct Restyled {
    live: MonotonicBuffer<f32>,
    styled: bool,
    shown: Shown,
}

#[test]
fn a_live_plot_registered_afresh_is_read_from_its_new_chart() {
    let rs = render_state();
    let mut live = MonotonicBuffer::new(1, 0.0, 1e-3);
    let samples: Vec<f32> = (0..2_000).map(|i| (i as f32 * 0.01).sin()).collect();
    live.push(&[samples.as_slice()]).expect("push");
    let mut h = harness(
        &rs,
        egui::vec2(480.0, 360.0),
        |ui, s: &mut Restyled| {
            let mut plot = MonotonicPlot::new("live").width(440.0).height(300.0);
            if s.styled {
                plot = plot.style(FiggyStyle::named(ThemeFamily::Gallery));
            }
            let r = plot.show(ui, |p| {
                p.group(MonotonicGroup::from_buffer("daq", &s.live).line(MonotonicLine::new("a")));
            });
            s.shown.record(&r);
        },
        Restyled {
            live,
            styled: true,
            shown: Shown::default(),
        },
    );
    h.run_steps(3);
    // The user zooms: the plot keeps bounds of its own, read back from the
    // chart every frame.
    let plot = h.state().shown.plot_rect.expect("plot");
    wheel(&mut h, plot.center(), 40.0, egui::Modifiers::NONE);
    assert!(
        h.state().shown.errors.is_empty(),
        "{:?}",
        h.state().shown.errors
    );
    // The style removed: the plot is registered afresh from the default
    // document, and the same frame reads the new chart.
    h.state_mut().styled = false;
    h.run_steps(3);
    assert!(
        h.state().shown.errors.is_empty(),
        "{:?}",
        h.state().shown.errors
    );
}

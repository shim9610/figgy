//! Repros from the independent review before egui_figure 0.1.0 (B1–B7).
//! Each test asserts the expected behaviour; on 2541e6d4 every test but the
//! B2 control fails.
#![cfg(not(target_arch = "wasm32"))]

use egui_figure::{
    AutoFit, DataIndex, FiggyContext, FiggyOptions, Legend, Line, MonotonicBuffer, MonotonicGroup,
    MonotonicLine, MonotonicPlot, Plot, PlotBounds, PlotResponse, Points,
};
use egui_kittest::Harness;
use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};

fn render_state() -> egui_wgpu::RenderState {
    create_render_state(
        default_wgpu_setup(),
        egui_wgpu::RendererOptions::PREDICTABLE,
    )
}

#[derive(Default, Clone, Debug)]
struct Seen {
    id: Option<egui::Id>,
    rect: Option<egui::Rect>,
    plot_rect: Option<egui::Rect>,
    bounds: Option<PlotBounds>,
    hovered: Option<DataIndex>,
    following: Option<bool>,
    errors: Vec<String>,
}
impl Seen {
    fn record<R>(&mut self, r: &PlotResponse<R>) {
        self.id = Some(r.id);
        self.rect = Some(r.response.rect);
        self.plot_rect = r.plot_rect;
        self.bounds = r.bounds;
        self.hovered = r.hovered_data.clone();
        self.following = r.following;
        if let Some(e) = &r.error {
            self.errors.push(e.to_string());
        }
    }
}

fn harness<'a, S: 'a>(
    rs: &egui_wgpu::RenderState,
    mut app: impl FnMut(&mut egui::Ui, &mut S) + 'a,
    state: S,
) -> Harness<'a, S> {
    let installed = rs.clone();
    Harness::builder()
        .with_size(egui::vec2(480.0, 320.0))
        .with_pixels_per_point(1.0)
        .with_step_dt(1.0 / 60.0)
        .with_render_every_step(true)
        .renderer(WgpuTestRenderer::from_render_state(rs.clone()))
        .build_ui_state(
            move |ui, state| {
                if FiggyContext::get(ui.ctx()).is_none() {
                    FiggyContext::install(ui.ctx(), &installed, FiggyOptions::default()).unwrap();
                }
                app(ui, state);
            },
            state,
        )
}

fn button(pos: egui::Pos2, b: egui::PointerButton, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: b,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

fn drag<S>(
    h: &mut Harness<'_, S>,
    which: egui::PointerButton,
    from: egui::Pos2,
    to: egui::Pos2,
    steps: usize,
) {
    h.hover_at(from);
    h.step();
    h.event(button(from, which, true));
    h.step();
    for k in 1..=steps {
        let t = k as f32 / steps as f32;
        h.event(egui::Event::PointerMoved(from + (to - from) * t));
        h.step();
    }
    h.event(button(to, which, false));
    h.run_steps(2);
}

// ---- B1. removing an item shifts indices; the next item keeps the old columns ----
struct Two {
    show_a: bool,
    ax: Vec<f64>,
    ay: Vec<f64>,
    bx: Vec<f64>,
    by: Vec<f64>,
    seen: Seen,
}

#[test]
fn removing_an_item_draws_the_next_with_stale_columns() {
    let rs = render_state();
    let n = 100;
    let state = Two {
        show_a: true,
        ax: (0..n).map(|i| i as f64).collect(),
        ay: vec![0.0; n],
        bx: (0..n).map(|i| i as f64).collect(),
        by: vec![1000.0; n],
        seen: Seen::default(),
    };
    let mut h = harness(
        &rs,
        |ui, s: &mut Two| {
            let r = Plot::new("two").show(ui, |p| {
                if s.show_a {
                    p.line(Line::new("a", s.ax.as_slice(), s.ay.as_slice()));
                }
                p.line(Line::new("b", s.bx.as_slice(), s.by.as_slice()));
            });
            s.seen.record(&r);
        },
        state,
    );
    h.run_steps(3);
    let both = h.state().seen.bounds.unwrap();
    eprintln!("both: {both:?}");
    h.state_mut().show_a = false;
    h.run_steps(3);
    let only_b = h.state().seen.bounds.unwrap();
    eprintln!("only b: {only_b:?}");
    // A constant line fits around its value: 1000 ± a tenth, 900..1100
    // (the zero-span rule). The stale columns put a's y = 0 in the bounds.
    assert!(
        only_b.min[1] >= 900.0,
        "with only b (y = 1000) shown the y bounds should hold 1000: {only_b:?}"
    );
}

// ---- B2. a legend click with an empty item before maps to the wrong item ----
struct Legendy {
    e: Vec<f64>,
    x: Vec<f64>,
    y1: Vec<f64>,
    y2: Vec<f64>,
    seen: Seen,
}

fn legend_case(with_empty: bool) -> (usize, usize) {
    let rs = render_state();
    let red = egui::Color32::from_rgb(230, 40, 40);
    let state = Legendy {
        e: Vec::new(),
        x: (0..100).map(|i| i as f64).collect(),
        y1: (0..100).map(|i| -(i as f64)).collect(),
        y2: (0..100).map(|i| -(i as f64) - 30.0).collect(),
        seen: Seen::default(),
    };
    let mut h = harness(
        &rs,
        move |ui, s: &mut Legendy| {
            let r = Plot::new("legendy")
                .legend(Legend::default())
                .show(ui, |p| {
                    if with_empty {
                        p.line(Line::new("empty", s.e.as_slice(), s.e.as_slice()));
                    }
                    p.line(
                        Line::new("red", s.x.as_slice(), s.y1.as_slice())
                            .color(red)
                            .width(2.0),
                    );
                    p.line(
                        Line::new("blue", s.x.as_slice(), s.y2.as_slice())
                            .color(egui::Color32::BLUE)
                            .width(2.0),
                    );
                });
            s.seen.record(&r);
        },
        state,
    );
    h.run_steps(3);
    let image = h.render().unwrap();
    let rect = h.state().seen.rect.unwrap();
    let close = |p: &image::Rgba<u8>| {
        (p.0[0] as i32 - 230).abs() < 40
            && (p.0[1] as i32 - 40).abs() < 40
            && (p.0[2] as i32 - 40).abs() < 40
    };
    let (x, y) = image
        .enumerate_pixels()
        .filter(|(x, y, p)| {
            *x as f32 > rect.center().x && (*y as f32) < rect.top() + 80.0 && close(p)
        })
        .map(|(x, y, _)| (x, y))
        .min_by_key(|&(_, y)| y)
        .expect("red legend symbol");
    let before = image.pixels().filter(|p| close(p)).count();
    let at = egui::pos2(x as f32 + 2.0, y as f32);
    drag(&mut h, egui::PointerButton::Primary, at, at, 0);
    h.run_steps(2);
    let after = h.render().unwrap().pixels().filter(|p| close(p)).count();
    (before, after)
}

#[test]
fn legend_click_with_an_empty_item_toggles_the_wrong_item() {
    let (before, after) = legend_case(true);
    eprintln!("red pixels {before} -> {after}");
    assert!(
        after < before / 4,
        "clicking red's legend entry should hide red: {before} -> {after}"
    );
}

#[test]
fn legend_click_control_without_empty_item() {
    let (before, after) = legend_case(false);
    eprintln!("control red pixels {before} -> {after}");
    assert!(after < before / 4);
}

// ---- B3. a title that changes every frame refits every frame, even under AutoFit::Once ----
struct Titled {
    frame: u64,
    x: Vec<f64>,
    y: Vec<f64>,
    seen: Seen,
}

#[test]
fn a_changing_title_refits_every_frame_under_once() {
    let rs = render_state();
    let state = Titled {
        frame: 0,
        x: (0..100).map(|i| i as f64).collect(),
        y: (0..100).map(|i| (i as f64 * 0.1).sin()).collect(),
        seen: Seen::default(),
    };
    let mut h = harness(
        &rs,
        |ui, s: &mut Titled| {
            s.frame += 1;
            let r = Plot::new("titled")
                .auto_fit(AutoFit::Once)
                .title(format!("frame {}", s.frame))
                .show(ui, |p| {
                    p.line(Line::new("l", s.x.as_slice(), s.y.as_slice()));
                });
            s.seen.record(&r);
        },
        state,
    );
    h.run_steps(3);
    let id = h.state().seen.id.unwrap();
    let fits = |h: &Harness<'_, Titled>| {
        FiggyContext::get(&h.ctx)
            .unwrap()
            .plot_stats(id)
            .unwrap()
            .unwrap()
            .fits
    };
    let f0 = fits(&h);
    h.run_steps(10);
    let f1 = fits(&h);
    eprintln!("fits {f0} -> {f1} over 10 frames with no data change");
    assert_eq!(
        f0, f1,
        "a title change is not new data: AutoFit::Once must not fit"
    );
}

// ---- B4. hover is not re-picked when the data changes under a still pointer ----
struct Hov {
    x: Vec<f64>,
    y: Vec<f64>,
    rev: u64,
    seen: Seen,
}

#[test]
fn hover_reports_an_index_past_the_data_after_the_data_shrinks() {
    let rs = render_state();
    let state = Hov {
        x: (0..100).map(|i| i as f64).collect(),
        y: vec![0.0; 100],
        rev: 0,
        seen: Seen::default(),
    };
    let mut h = harness(
        &rs,
        |ui, s: &mut Hov| {
            let r = Plot::new("hov").show(ui, |p| {
                p.points(
                    Points::new("p", s.x.as_slice(), s.y.as_slice())
                        .radius(4.0)
                        .revision(s.rev),
                );
            });
            s.seen.record(&r);
        },
        state,
    );
    h.run_steps(3);
    let seen = h.state().seen.clone();
    let rect = seen.plot_rect.unwrap();
    let b = seen.bounds.unwrap();
    let fx = (80.0 - b.min[0]) / (b.max[0] - b.min[0]);
    let fy = (0.0 - b.min[1]) / (b.max[1] - b.min[1]);
    let at = egui::pos2(
        rect.left() + fx as f32 * rect.width(),
        rect.bottom() - fy as f32 * rect.height(),
    );
    h.hover_at(at);
    h.run_steps(5);
    assert!(
        matches!(
            h.state().seen.hovered,
            Some(DataIndex::Point { index: 80, .. })
        ),
        "{:?}",
        h.state().seen.hovered
    );
    // The host keeps 10 points, inside the bounds shown (AutoFit::Grow: no fit).
    {
        let s = h.state_mut();
        s.x.truncate(10);
        s.y.truncate(10);
        s.rev += 1;
    }
    h.run_steps(5);
    assert!(
        !matches!(h.state().seen.hovered, Some(DataIndex::Point { index, .. }) if index >= 10),
        "hover reports a point the data no longer has: {:?}",
        h.state().seen.hovered
    );
}

// ---- B5 / B6. live plots ----
struct Live {
    buffer: MonotonicBuffer<f32>,
    seen: Seen,
    pushes_per_frame: usize,
    t: usize,
}

fn show_live(ui: &mut egui::Ui, s: &mut Live) {
    for _ in 0..s.pushes_per_frame {
        let chunk: Vec<f32> = (s.t..s.t + 20).map(|i| (i as f32 * 0.02).sin()).collect();
        s.t += 20;
        s.buffer.push(&[chunk.as_slice()]).unwrap();
    }
    let r = MonotonicPlot::new("live").show(ui, |p| {
        p.group(MonotonicGroup::from_buffer("daq", &s.buffer).line(MonotonicLine::new("ch0")));
    });
    s.seen.record(&r);
}

fn live(pushes_per_frame: usize) -> Live {
    let mut buffer = MonotonicBuffer::<f32>::new(1, 0.0, 1e-3).retain(100_000);
    let first: Vec<f32> = (0..4000).map(|i| (i as f32 * 0.02).sin()).collect();
    buffer.push(&[first.as_slice()]).unwrap();
    Live {
        buffer,
        seen: Seen::default(),
        pushes_per_frame,
        t: 4000,
    }
}

#[test]
fn a_box_zoom_to_the_newest_samples_while_following() {
    let rs = render_state();
    let mut h = harness(&rs, show_live, live(0));
    h.run_steps(3);
    let seen = h.state().seen.clone();
    let before = seen.bounds.unwrap();
    let plot = seen.plot_rect.unwrap();
    let rect = seen.rect.unwrap();
    assert_eq!(seen.following, Some(true));
    // A secondary-button box from the middle of the plot to past its right
    // edge (inside the widget): "zoom into the newest part".
    let from = egui::pos2(plot.center().x, plot.top() + 10.0);
    let to = egui::pos2((plot.right() + rect.right()) / 2.0, plot.bottom() - 10.0);
    drag(&mut h, egui::PointerButton::Secondary, from, to, 6);
    h.run_steps(2);
    let after = h.state().seen.bounds.unwrap();
    let span_before = before.max[0] - before.min[0];
    let span_after = after.max[0] - after.min[0];
    assert!(
        span_after < 0.75 * span_before,
        "the box should zoom x: {span_before} -> {span_after}"
    );
}

#[test]
fn two_pushes_per_frame_reduce_from_scratch_every_frame() {
    let rs = render_state();
    let mut h = harness(&rs, show_live, live(1));
    h.run_steps(5);
    let id = h.state().seen.id.unwrap();
    let full = |h: &Harness<'_, Live>| {
        FiggyContext::get(&h.ctx)
            .unwrap()
            .plot_stats(id)
            .unwrap()
            .unwrap()
            .full_reductions
    };
    h.state_mut().pushes_per_frame = 2;
    h.run_steps(1);
    let c = full(&h);
    h.run_steps(10);
    let d = full(&h);
    assert!(
        h.state().seen.errors.is_empty(),
        "{:?}",
        h.state().seen.errors
    );
    assert!(
        d - c <= 1,
        "two pushes per frame should still merge: {} full reductions",
        d - c
    );
}

// ---- B7. a double-click reset reaches linked plots ----
struct Linked {
    x: Vec<f64>,
    y: Vec<f64>,
    a: Seen,
    b: Seen,
}

#[test]
fn a_double_click_reset_does_not_reach_linked_plots() {
    let rs = render_state();
    let state = Linked {
        x: (0..100).map(|i| i as f64).collect(),
        y: (0..100).map(|i| (i as f64 * 0.1).sin()).collect(),
        a: Seen::default(),
        b: Seen::default(),
    };
    let group = egui::Id::unique("review linked group");
    let mut h = harness(
        &rs,
        move |ui, s: &mut Linked| {
            ui.horizontal(|ui| {
                let r = Plot::new("la")
                    .width(230.0)
                    .height(300.0)
                    .link_axis(group, [true, true])
                    .show(ui, |p| {
                        p.line(Line::new("l", s.x.as_slice(), s.y.as_slice()));
                    });
                s.a.record(&r);
                let r = Plot::new("lb")
                    .width(230.0)
                    .height(300.0)
                    .link_axis(group, [true, true])
                    .show(ui, |p| {
                        p.line(Line::new("l", s.x.as_slice(), s.y.as_slice()));
                    });
                s.b.record(&r);
            });
        },
        state,
    );
    h.run_steps(3);
    let c = h.state().a.plot_rect.unwrap().center();
    h.hover_at(c);
    h.step();
    h.event(egui::Event::Zoom(4.0));
    h.run_steps(3);
    for _ in 0..2 {
        h.event(button(c, egui::PointerButton::Primary, true));
        h.step();
        h.event(button(c, egui::PointerButton::Primary, false));
        h.step();
    }
    h.run_steps(3);
    let (a, b) = (h.state().a.bounds.unwrap(), h.state().b.bounds.unwrap());
    assert_eq!(a.x(), b.x(), "linked x after a reset");
}
